use super::*;
use crate::__markup::Int;

fn converted<S>(value: impl PropOption<String, prop_kind::Converted, S>) -> Option<String> {
    value.into_option()
}

fn numeric<S>(value: impl PropOption<f32, prop_kind::Numeric, S>) -> Option<f32> {
    value.into_option()
}

fn exact<S>(value: impl PropOption<bool, prop_kind::Exact, S>) -> Option<bool> {
    value.into_option()
}

#[test]
fn a_value_sets_the_prop_as_its_setter_would() {
    assert_eq!(converted("Mod+S").as_deref(), Some("Mod+S"));
    assert_eq!(numeric(Int(3)), Some(3.0));
    assert_eq!(exact(true), Some(true));
}

#[test]
fn an_option_is_handed_on_as_it_is() {
    assert_eq!(
        converted(Some("Mod+S".to_string())).as_deref(),
        Some("Mod+S")
    );
    assert_eq!(converted(None::<String>), None);
    assert_eq!(numeric(Some(2.5f32)), Some(2.5));
    assert_eq!(exact(None::<bool>), None);
}

#[cfg(feature = "runtime")]
#[test]
fn a_reading_prop_takes_anything_that_reads_or_an_option_of_its_reading() {
    fn reading<S>(
        value: impl PropOption<Reactive<String>, prop_kind::Reading, S>,
    ) -> Option<String> {
        value.into_option().map(|text| text.get())
    }
    assert_eq!(reading("Find").as_deref(), Some("Find"));
    assert_eq!(
        reading(Some("Find".into_reactive())).as_deref(),
        Some("Find")
    );
    assert_eq!(reading(None::<Reactive<String>>), None);
}
