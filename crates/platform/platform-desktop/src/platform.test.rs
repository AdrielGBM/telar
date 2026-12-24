use super::*;

fn editor(app_id: Option<&str>) -> WindowConfig {
    WindowConfig {
        title: Some("Untitled".into()),
        app_id: app_id.map(|id| AppId::parse(id).unwrap()),
        ..WindowConfig::default()
    }
}

// winit gives back no class it was asked for, and prints it.
#[cfg(not(any(target_os = "android", target_vendor = "apple")))]
#[test]
fn a_window_is_asked_for_under_the_id_of_its_application() {
    let asked = format!(
        "{:?}",
        window_attributes(&editor(Some("org.example.Editor")))
    );
    assert!(asked.contains("\"org.example.Editor\""), "{asked}");
}

#[test]
fn an_application_id_leaves_the_title_alone() {
    let asked = window_attributes(&editor(Some("org.example.Editor")));
    assert_eq!(asked.title, "Untitled");
}
