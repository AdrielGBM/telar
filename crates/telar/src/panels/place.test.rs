use super::*;

#[test]
fn rust_generated_from_a_rsx_is_told_as_that_file() {
    assert_eq!(
        rsx_of("apps/shop/src/.telar/../../.telar/build/__modules/../ui/home.rs").as_deref(),
        Some("ui/home.rsx")
    );
    assert_eq!(
        rsx_of("/home/ada/shop/.telar/build-hot/app.rs").as_deref(),
        Some("app.rsx")
    );
    assert_eq!(
        rsx_of(r"C:\shop\src\.telar\..\..\.telar\build\ui\home.rs").as_deref(),
        Some("ui/home.rsx")
    );
    assert_eq!(rsx_of("apps/shop/src/main.rs"), None);
    assert_eq!(rsx_of("../shop/src/build/main.rs"), None);
}
