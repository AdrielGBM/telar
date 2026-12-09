use super::*;

fn selected(args: &[&str]) -> Option<String> {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    selected_package(&args).map(str::to_string)
}

#[test]
fn every_spelling_cargo_accepts_selects_the_package() {
    for spelling in [
        &["-p", "sandbox"][..],
        &["-psandbox"],
        &["-p=sandbox"],
        &["--package", "sandbox"],
        &["--package=sandbox"],
    ] {
        assert_eq!(
            selected(spelling).as_deref(),
            Some("sandbox"),
            "{spelling:?}"
        );
    }
}

#[test]
fn the_package_is_found_among_other_flags() {
    assert_eq!(
        selected(&[
            "--release",
            "--features",
            "a,b",
            "--package=sandbox",
            "--all-features"
        ])
        .as_deref(),
        Some("sandbox")
    );
}

#[test]
fn no_package_flag_selects_none() {
    assert_eq!(
        selected(&["--release", "--profile", "web", "--features=p"]),
        None
    );
}

#[test]
fn arguments_after_a_double_dash_belong_to_the_app() {
    assert_eq!(selected(&["--release", "--", "-p", "sandbox"]), None);
}

#[test]
fn the_manifest_path_is_read_from_cargo_s_own_arguments_in_either_spelling() {
    let read = |args: &[&str]| manifest_path(args.iter().map(OsStr::new));
    assert_eq!(
        read(&["check", "--manifest-path", "app/Cargo.toml"]),
        Some(PathBuf::from("app/Cargo.toml"))
    );
    assert_eq!(
        read(&["check", "--manifest-path=app/Cargo.toml"]),
        Some(PathBuf::from("app/Cargo.toml"))
    );
    assert_eq!(
        read(&["run", "--", "--manifest-path", "app/Cargo.toml"]),
        None
    );
    assert_eq!(
        read(&["apk", "--", "build", "--manifest-path", "app/Cargo.toml"]),
        Some(PathBuf::from("app/Cargo.toml"))
    );
}

#[test]
fn the_app_s_arguments_are_split_off_at_the_first_double_dash() {
    let owned = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    assert_eq!(
        split_app_args(owned(&["-p", "demo", "--", "--verbose", "--", "x"])),
        (owned(&["-p", "demo"]), owned(&["--verbose", "--", "x"]))
    );
    assert_eq!(
        split_app_args(owned(&["-p", "demo"])),
        (owned(&["-p", "demo"]), Vec::new())
    );
}
