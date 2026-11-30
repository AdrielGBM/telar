//! What the catalog says by itself, with no application catalog installed.

#[path = "strings_support.test.rs"]
mod strings_support;

use strings_support::*;
use telar::set_locale;

#[test]
fn the_select_placeholder_is_english_by_default() {
    set_locale(telar::locale_tag!("en"));
    assert!(select_placeholder().contains(&"Select".to_string()));
}

#[test]
fn the_select_placeholder_follows_the_locale() {
    set_locale(telar::locale_tag!("es"));
    assert!(select_placeholder().contains(&"Seleccionar".to_string()));
    set_locale(telar::locale_tag!("ar"));
    assert!(select_placeholder().contains(&"اختر".to_string()));
}

mod dialog {
    use super::*;
    use telar::signal;
    use telar_components::DialogProps;

    fn props() -> DialogProps {
        DialogProps::props()
            .control(signal(true))
            .title("Confirm")
            .build()
    }

    #[test]
    fn close_is_english_by_default() {
        set_locale(telar::locale_tag!("en"));
        assert!(open_dialog(props()).contains(&"Close".to_string()));
    }

    #[test]
    fn close_follows_the_locale() {
        set_locale(telar::locale_tag!("es"));
        assert!(open_dialog(props()).contains(&"Cerrar".to_string()));
        set_locale(telar::locale_tag!("ar"));
        assert!(open_dialog(props()).contains(&"إغلاق".to_string()));
    }

    #[test]
    fn the_close_label_prop_wins() {
        set_locale(telar::locale_tag!("es"));
        let props = DialogProps::props()
            .control(signal(true))
            .title("Confirm")
            .close_label("Done")
            .build();
        let drawn = open_dialog(props);
        assert!(drawn.contains(&"Done".to_string()));
        assert!(!drawn.contains(&"Cerrar".to_string()));
    }
}
