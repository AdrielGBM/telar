{
  description = "Telar — a modular Rust UI framework";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs?ref=nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      devShells = forAllSystems (
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
            config.android_sdk.accept_license = true;
            config.allowUnfree = true;
          };
          androidSdkArgs = {
            buildToolsVersions = [ "35.0.0" ];
            platformVersions = [
              "35"
              "36"
            ];
            includeNDK = true;
            ndkVersions = [ "27.2.12479018" ];
          };
          androidSdk = (pkgs.androidenv.composeAndroidPackages androidSdkArgs).androidsdk;
          # Only API 35 gets an image: each google_apis image is a multi-gigabyte download.
          emulatorSdk =
            (pkgs.androidenv.composeAndroidPackages (
              androidSdkArgs
              // {
                platformVersions = [ "35" ];
                includeEmulator = true;
                includeSystemImages = true;
                systemImageTypes = [ "google_apis" ];
                abiVersions = [ "x86_64" ];
              }
            )).androidsdk;
          # Miri only ships on nightly, so it gets a shell of its own rather than moving every build off stable.
          miriToolchain = pkgs.rust-bin.selectLatestNightlyWith (
            toolchain:
            toolchain.minimal.override {
              extensions = [
                "miri"
                "rust-src"
              ];
            }
          );
          rustToolchainFor =
            androidTargets:
            pkgs.rust-bin.stable.latest.default.override {
              targets = androidTargets ++ [ "wasm32-unknown-unknown" ];
              extensions = [
                "rust-src"
                "rust-analyzer"
                "rustfmt"
                "clippy"
              ];
            };
          # The rules the browser tests audit the document with (MPL-2.0, `LICENSE` beside the script), fetched from npm by its published integrity so the version is pinned here and nowhere else.
          axeCore =
            pkgs.runCommand "axe-core-4.13.0"
              {
                src = pkgs.fetchurl {
                  url = "https://registry.npmjs.org/axe-core/-/axe-core-4.13.0.tgz";
                  hash = "sha512-UzGt8zg7Ny8djbYMhxl2zuEevVa7r2gJjYY5Lwr1xM7+XU2nd6CkIWFTVcCIbAP63vSz71NaVyyuSk9lHKcy0A==";
                };
              }
              ''
                mkdir -p $out
                tar -xzf $src --strip-components=1 -C $out package/axe.min.js package/LICENSE
              '';
          # `cargo telar` from any folder. Run from the working tree rather than built as a package: the CLI has to match the library it transpiles for, and here that library is whatever is being edited, in the checkout the caller stands in or else the one the shell was entered from. Built in that checkout and only run here, since `cargo` takes its settings (`[build] target`, for one) from the folder it runs in.
          cargo-telar = pkgs.writeShellScriptBin "cargo-telar" ''
            for dir in "$PWD" "''${TELAR_DEV_SHELL_DIR:-}"; do
              while [ -n "$dir" ]; do
                if [ -f "$dir/crates/tools/cargo-telar/Cargo.toml" ]; then
                  executable=$(
                    set -o pipefail
                    cd "$dir" &&
                      env --unset=CARGO_BUILD_TARGET cargo build --quiet --package cargo-telar --message-format json-render-diagnostics |
                      ${pkgs.jq}/bin/jq --raw-output 'select(.reason == "compiler-artifact" and .target.name == "cargo-telar") | .executable // empty'
                  ) || exit
                  exec "$executable" "$@"
                fi
                dir=''${dir%/*}
              done
            done
            echo "error: neither this folder nor the one the dev shell was entered from is inside the telar repository, so there is no checkout to run \`cargo telar\` from: enter the shell from inside the repository, then change to any folder" >&2
            exit 1
          '';
          # In buildInputs so pkg-config finds their .pc files at build time, and on LD_LIBRARY_PATH for what winit, wgpu and the file picker's portal client dlopen() at runtime.
          desktopDeps = [
            pkgs.dbus
            pkgs.wayland
            pkgs.libxkbcommon
            pkgs.vulkan-loader
            pkgs.libglvnd
            pkgs.libx11
            pkgs.libxcursor
            pkgs.libxi
            pkgs.libxrandr
          ];
          mkDevShell =
            { sdk, androidTargets }:
            let
              rustToolchain = rustToolchainFor androidTargets;
            in
            pkgs.mkShell {
              packages = [
                rustToolchain
                cargo-telar
                pkgs.mold
                pkgs.cargo-apk
                sdk
                pkgs.jdk17
                pkgs.nodejs
                pkgs.pnpm
                pkgs.pkg-config
                # Must match the pinned `wasm-bindgen` crate version, or the generated glue is rejected.
                pkgs.wasm-bindgen-cli_0_2_130
                pkgs.binaryen
                # What `wasm-bindgen-test-runner` drives: the browser tests are the only place Taffy is held to what CSS actually lays out, and without a driver `cargo test --target wasm32-unknown-unknown` has nowhere to run the module.
                pkgs.chromedriver
                pkgs.ungoogled-chromium
                # Page Down is only drivable from wasm through Firefox's `scrollByPages`, so the arrival margin's page-down test runs there.
                pkgs.geckodriver
                pkgs.firefox
                pkgs.jq
                pkgs.cargo-audit
                pkgs.cargo-deny
              ];
              buildInputs = desktopDeps;
              ANDROID_HOME = "${sdk}/libexec/android-sdk";
              ANDROID_NDK_ROOT = "${sdk}/libexec/android-sdk/ndk/27.2.12479018";
              RUST_SRC_PATH = "${rustToolchain}/lib/rustlib/src/rust/library";
              # Host-target-scoped rather than RUSTFLAGS so the aarch64-linux-android build keeps the NDK's own linker.
              "CARGO_TARGET_${pkgs.stdenv.hostPlatform.rust.cargoEnvVarTarget}_RUSTFLAGS" =
                "-C link-arg=-fuse-ld=mold";
              CHROMEDRIVER = "${pkgs.chromedriver}/bin/chromedriver";
              GECKODRIVER = "${pkgs.geckodriver}/bin/geckodriver";
              # Read at compile time by the browser tests that audit with axe (`include_str!`), so the script reaches the page without a server.
              TELAR_AXE_CORE = "${axeCore}/axe.min.js";
              LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath desktopDeps;
              # A flake is evaluated from a copy in the store, so only the folder the shell is entered from says which working tree it serves.
              shellHook = "export TELAR_DEV_SHELL_DIR=$PWD";
            };
        in
        {
          default = mkDevShell {
            sdk = androidSdk;
            androidTargets = [ "aarch64-linux-android" ];
          };
          # `cargo-apk` builds for the processor of the device it finds, which here is the emulator's own.
          emulator = mkDevShell {
            sdk = emulatorSdk;
            androidTargets = [
              "aarch64-linux-android"
              "x86_64-linux-android"
            ];
          };
          miri = pkgs.mkShell {
            packages = [ miriToolchain ];
            MIRIFLAGS = "-Zmiri-ignore-leaks -Zmiri-disable-isolation";
          };
        }
      );
    };
}
