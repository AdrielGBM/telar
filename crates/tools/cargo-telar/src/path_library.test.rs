//! The end-to-end proof that a `[telar] library` taken by path from another workspace builds with nothing run in its own: an application and a library, neither ever transpiled, checked with `cargo telar check` alone, then again after the library is edited, and what a plain `cargo check` and a library that does not transpile are told. Beside it, that a project scaffolded with `--telar` builds on the checkout it names.
//!
//! It compiles the crates `telar` is built with into its own target directory under `target/tmp`, so it is ignored by default: run it with `cargo test -p cargo-telar --test path_library -- --ignored`. Every cargo it starts runs offline, so the registry has to hold what `Cargo.lock` names first (`cargo fetch`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[test]
#[ignore = "builds a generated application: run it with `cargo test -p cargo-telar --test path_library -- --ignored`"]
fn a_library_taken_by_path_builds_with_nothing_run_in_its_own_workspace() {
    let checkout = Checkout::new();

    let refused = checkout.cargo_check();
    assert!(!refused.status.success());
    let said = text(&refused);
    assert!(
        said.contains("`kit` is a telar library, and it has no transpiled `.rsx`"),
        "{said}"
    );
    assert!(
        said.contains("dependency by path: run `cargo telar transpile`"),
        "{said}"
    );

    let clean = checkout.telar_check();
    assert!(clean.status.success(), "{}", text(&clean));

    checkout.write(
        "kit/src/badge.rsx",
        "[logic]\n#[derive(Default)]\npub struct Props {\n    pub label: &'static str,\n}\n\n[view]\ntext \"{props.label}\"\n",
    );
    checkout.write("app/src/home.rsx", "[view]\ncol\n    badge label:\"new\"\n");
    let edited = checkout.telar_check();
    assert!(edited.status.success(), "{}", text(&edited));

    checkout.write("kit/src/badge.rsx", "[view]\ntext \"open\n");
    let broken = checkout.telar_check();
    assert!(!broken.status.success());
    let said = text(&broken);
    assert!(said.contains("badge.rsx:2:"), "{said}");
    assert!(
        !said.contains("unresolved import"),
        "what follows from the library's own error is not reported beside it: {said}"
    );
}

/// Nothing is published, patched or edited: the project a checkout scaffolds builds on that checkout as written, plugins included.
#[test]
#[ignore = "builds a generated application: run it with `cargo test -p cargo-telar --test path_library -- --ignored`"]
fn a_project_scaffolded_on_a_checkout_builds_as_written() {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("path-library");
    let project = work.join("scaffolded");
    if project.exists() {
        std::fs::remove_dir_all(&project).expect("remove the previous run");
    }
    std::fs::create_dir_all(&work).expect("create the work directory");
    let repo = repo_root();

    let scaffolded = Command::new(env!("CARGO_BIN_EXE_cargo-telar"))
        .args(["new", "scaffolded", "--telar"])
        .arg(&repo)
        .current_dir(&work)
        .output()
        .expect("start the scaffold");
    assert!(scaffolded.status.success(), "{}", text(&scaffolded));
    std::fs::copy(repo.join("Cargo.lock"), project.join("Cargo.lock")).expect("copy Cargo.lock");

    // The project stands inside this repository's target directory, so the workspace above it would claim it as a member.
    let manifest = project.join("Cargo.toml");
    let written = std::fs::read_to_string(&manifest).expect("read the manifest");
    std::fs::write(&manifest, format!("{written}\n[workspace]\n")).expect("write the manifest");

    let checked = check(
        Command::new(env!("CARGO_BIN_EXE_cargo-telar")),
        &project,
        &work.join("target"),
    );
    assert!(checked.status.success(), "{}", text(&checked));
}

/// The two workspaces side by side, as a fresh clone leaves them.
struct Checkout {
    root: PathBuf,
    target_dir: PathBuf,
}

impl Checkout {
    fn new() -> Self {
        let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("path-library");
        let root = work.join("run");
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("remove the previous run");
        }
        let checkout = Self {
            root,
            target_dir: work.join("target"),
        };
        let repo = repo_root();
        let telar = toml::Value::String(repo.join("crates/telar").display().to_string());
        let manifest = |name: &str, features: &str, dependencies: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\ntelar = {{ version = \"={VERSION}\", path = {telar}, default-features = false{features} }}\n{dependencies}\n[workspace]\n"
            )
        };
        checkout.write("kit/Cargo.toml", &manifest("kit", "", ""));
        checkout.write("kit/telar.toml", "[telar]\nlibrary = true\n");
        checkout.write(
            "kit/src/lib.rs",
            "telar::rsx_modules!();\n\npub use badge::{BadgeProps, badge};\n",
        );
        checkout.write("kit/src/badge.rsx", "[view]\ntext \"kit\"\n");
        checkout.write(
            "app/Cargo.toml",
            &manifest(
                "app",
                ", features = [\"runtime\"]",
                "kit = { path = \"../kit\" }\n",
            ),
        );
        checkout.write("app/telar.toml", "[telar]\nprelude = [\"kit\"]\n");
        checkout.write("app/src/lib.rs", "telar::rsx_modules!();\n");
        checkout.write("app/src/home.rsx", "[view]\ncol\n    badge\n");
        // Offline, the versions the workspace already fetched are the only ones the application can resolve to.
        std::fs::copy(
            repo.join("Cargo.lock"),
            checkout.root.join("app/Cargo.lock"),
        )
        .expect("copy Cargo.lock");
        checkout
    }

    fn write(&self, file: &str, contents: &str) {
        let path = self.root.join(file);
        std::fs::create_dir_all(path.parent().expect("a file has a parent"))
            .expect("create a directory");
        std::fs::write(path, contents).expect("write a file");
    }

    fn telar_check(&self) -> Output {
        self.check(Command::new(env!("CARGO_BIN_EXE_cargo-telar")))
    }

    fn cargo_check(&self) -> Output {
        self.check(Command::new(
            std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()),
        ))
    }

    fn check(&self, command: Command) -> Output {
        check(command, &self.root.join("app"), &self.target_dir)
    }
}

/// Runs `command check` in `project` against a target directory that is never the workspace's own: the `cargo test` running this holds that one's lock until it returns.
fn check(mut command: Command, project: &Path, target_dir: &Path) -> Output {
    command
        .arg("check")
        .current_dir(project)
        .env("CARGO_TARGET_DIR", target_dir)
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .expect("start the check")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("cargo-telar sits three levels below the repository root")
        .to_path_buf()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
