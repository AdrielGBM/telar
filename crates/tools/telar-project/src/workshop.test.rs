use super::*;

#[test]
fn a_package_names_its_workshop_files_by_its_package_name_under_its_workspace() {
    let root = std::env::temp_dir().join(format!("telar-workshop-{}", std::process::id()));
    let member = root.join("apps").join("demo");
    std::fs::create_dir_all(&member).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"apps/*\"]\n",
    )
    .unwrap();
    std::fs::write(
        member.join("Cargo.toml"),
        "[package]\nname = \"demo-app\"\nversion = \"0.1.0\"\n\n[lib]\nname = \"demo_lib\"\n",
    )
    .unwrap();

    assert_eq!(
        package_workshop_files(&member),
        Some(WorkshopFiles {
            channel: root.join(".telar/workshop/demo-app.channel"),
            server: root.join(".telar/workshop/demo-app.server"),
        })
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_package_outside_a_workspace_keeps_its_workshop_files_under_itself() {
    let root = std::env::temp_dir().join(format!("telar-workshop-alone-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"solo\"\n").unwrap();

    assert_eq!(
        package_workshop_files(&root).map(|files| files.channel),
        Some(root.join(".telar/workshop/solo.channel"))
    );
    let _ = std::fs::remove_dir_all(&root);
}
