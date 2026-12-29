//! A view follows what it reads, which holds only if every ambient value a view can read is a signal: one held anywhere else would be read once and never again, with nothing to say so.

use std::collections::BTreeSet;

use super::root_exports::root_exports;
use crate::__markup::reads_state;
use crate::backend::set_surface_size;
use crate::testing::reset_runtime;
use crate::testing::scoped;
use crate::{
    AvailableSpace, Direction, LayoutStyle, NodeId, Reactive, compute_layout, new_container,
    reset_layout_runtime, set_direction, set_locale, set_reduced_motion_override, set_theme,
};

/// What these find is decided by where the code asking runs, and never changes for it.
const FOUND_BY_PLACE: [&str; 4] = [
    "use_context",
    "use_membership",
    "use_scroll_viewport",
    "use_service",
];

#[derive(Clone)]
struct Plain;

impl crate::ThemeTokens for Plain {}

#[derive(Clone, Copy, PartialEq, crate::Commands)]
#[commands(name = "ambient")]
enum Command {
    #[command(label = "Unbound")]
    Unbound,
}

use Command::Unbound;

fn read<T>(hook: impl FnOnce() -> T) -> bool {
    reads_state(hook).1
}

fn laid_out() -> NodeId {
    let node = new_container(LayoutStyle::new(), &[]).expect("a container");
    let room = AvailableSpace::Definite(100.0);
    compute_layout(node, room, room).expect("a layout");
    node
}

fn subscribing(node: NodeId) -> Vec<(&'static str, bool)> {
    vec![
        ("use_theme_tokens", read(crate::use_theme_tokens)),
        (
            "use_command",
            read(|| crate::use_command(&Unbound.into(), Some(node))),
        ),
        ("use_mode", read(crate::use_mode)),
        ("use_resolved_scheme", read(crate::use_resolved_scheme)),
        ("use_scheme_preference", read(crate::use_scheme_preference)),
        ("use_dark", read(crate::use_dark)),
        ("use_direction", read(crate::use_direction)),
        ("use_locale", read(crate::use_locale)),
        ("use_surface_size", read(crate::use_surface_size)),
        ("use_surface_width", read(crate::use_surface_width)),
        ("use_surface_height", read(crate::use_surface_height)),
        (
            "use_surface_scale_factor",
            read(crate::use_surface_scale_factor),
        ),
        ("use_surface_title", read(crate::use_surface_title)),
        ("use_safe_area_insets", read(crate::use_safe_area_insets)),
        (
            "use_system_preferences",
            read(crate::use_system_preferences),
        ),
        (
            "use_system_reduced_motion",
            read(crate::use_system_reduced_motion),
        ),
        (
            "use_system_high_contrast",
            read(crate::use_system_high_contrast),
        ),
        ("use_color_scheme", read(crate::use_color_scheme)),
        ("use_reduced_motion", read(crate::use_reduced_motion)),
        (
            "use_reduced_motion_override",
            read(crate::use_reduced_motion_override),
        ),
        (
            "use_regional_preferences",
            read(crate::use_regional_preferences),
        ),
        (
            "use_regional_preferences_override",
            read(crate::use_regional_preferences_override),
        ),
        (
            "use_system_regional_preferences",
            read(crate::use_system_regional_preferences),
        ),
        ("use_high_contrast", read(crate::use_high_contrast)),
        ("use_preferred_locales", read(crate::use_preferred_locales)),
        ("use_text_scale", read(crate::use_text_scale)),
        ("use_today", read(crate::use_today)),
        ("use_pointer_hover", read(crate::use_pointer_hover)),
        ("use_app_attention", read(crate::use_app_attention)),
        ("use_font_family", read(crate::use_font_family)),
        (
            "use_text_metrics_generation",
            read(crate::use_text_metrics_generation),
        ),
        ("use_text_selected", read(crate::use_text_selected)),
        ("use_pending_keys", read(crate::use_pending_keys)),
        ("use_rebound_keys", read(crate::use_rebound_keys)),
        (
            "use_character_shortcuts",
            read(crate::use_character_shortcuts),
        ),
        ("use_sequence_timeout", read(crate::use_sequence_timeout)),
        ("use_dismiss_depth", read(crate::use_dismiss_depth)),
        ("use_primary_scroll", read(crate::use_primary_scroll)),
        ("use_theme", read(crate::use_theme::<Plain>)),
        (
            "use_theme_extension",
            read(crate::use_theme_extension::<u8>),
        ),
        (
            "use_page_anchor_at",
            read(|| crate::use_page_anchor_at(0.0)),
        ),
        ("use_hidden", read(|| crate::use_hidden(node))),
        ("use_inside", read(|| crate::use_inside(node, node))),
        ("use_absolute_rect", read(|| crate::use_absolute_rect(node))),
        ("use_direction_at", read(|| crate::use_direction_at(node))),
        (
            "use_inherited_text_style",
            read(|| crate::use_inherited_text_style(node)),
        ),
    ]
}

fn peeking(node: NodeId) -> Vec<(&'static str, bool)> {
    vec![
        ("peek_mode", read(crate::peek_mode)),
        ("peek_thread_mode", read(crate::peek_thread_mode)),
        (
            "peek_scheme_preference",
            read(crate::peek_scheme_preference),
        ),
        ("peek_direction", read(crate::peek_direction)),
        ("peek_locale", read(crate::peek_locale)),
        ("peek_surface_size", read(crate::peek_surface_size)),
        ("peek_surface_title", read(crate::peek_surface_title)),
        (
            "peek_system_preferences",
            read(crate::peek_system_preferences),
        ),
        (
            "peek_reduced_motion_override",
            read(crate::peek_reduced_motion_override),
        ),
        (
            "peek_regional_preferences_override",
            read(crate::peek_regional_preferences_override),
        ),
        (
            "peek_high_contrast_override",
            read(crate::peek_high_contrast_override),
        ),
        ("peek_command_keys", read(crate::peek_command_keys)),
        ("peek_rebound_keys", read(crate::peek_rebound_keys)),
        (
            "peek_character_shortcuts",
            read(crate::peek_character_shortcuts),
        ),
        ("peek_key_press", read(crate::peek_key_press)),
        ("peek_pointer_hover", read(crate::peek_pointer_hover)),
        ("peek_app_attention", read(crate::peek_app_attention)),
        (
            "peek_text_metrics_generation",
            read(crate::peek_text_metrics_generation),
        ),
        ("peek_dismiss_depth", read(crate::peek_dismiss_depth)),
        ("peek_hidden", read(|| crate::peek_hidden(node))),
    ]
}

fn names(reads: Vec<(&'static str, bool)>, followed: bool) -> Vec<&'static str> {
    reads
        .into_iter()
        .filter_map(|(name, reads)| (reads == followed).then_some(name))
        .collect()
}

#[test]
fn every_use_the_root_exports_follows_what_it_reads_and_no_peek_does() {
    reset_runtime();
    reset_layout_runtime();
    set_theme(Plain);
    let tree = scoped(laid_out);
    let node = *tree;
    let unfollowed = names(subscribing(node), false);
    assert!(
        unfollowed.is_empty(),
        "read without following: {unfollowed:?}"
    );
    let followed = names(peeking(node), true);
    assert!(followed.is_empty(), "peeked at and followed: {followed:?}");

    let checked: BTreeSet<String> = subscribing(node)
        .into_iter()
        .chain(peeking(node))
        .map(|(name, _)| name)
        .chain(FOUND_BY_PLACE)
        .map(str::to_owned)
        .collect();
    let exported: BTreeSet<String> = root_exports()
        .into_iter()
        .filter(|name| name.starts_with("use_") || name.starts_with("peek_"))
        .collect();
    assert_eq!(checked, exported, "each has a row above");
}

/// `use_` and `peek_` say whether a reading is followed; any other prefix leaves it to be guessed. The owner a piece of code runs in is where it is, and has no reading that follows it.
#[test]
fn no_ambient_reading_is_named_any_other_way() {
    let named_otherwise: Vec<String> = root_exports()
        .into_iter()
        .filter(|name| {
            ["current_", "active_", "track_", "is_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
        .filter(|name| name != "current_owner" && name != "is_following_location_history")
        .collect();
    assert!(named_otherwise.is_empty(), "{named_otherwise:?}");
}

#[test]
fn a_reading_of_an_ambient_value_follows_it_through_a_plain_function() {
    reset_runtime();
    fn mirrored() -> bool {
        crate::use_direction() == Direction::Rtl
    }
    let direction = Reactive::follow(mirrored);
    let locale: Reactive<Option<String>> =
        Reactive::follow(|| crate::use_locale().map(|tag| tag.to_string()));
    let width: Reactive<f32> = Reactive::follow(crate::use_surface_width);
    let reduced = Reactive::follow(crate::use_reduced_motion);

    set_direction(Direction::Rtl);
    set_locale(crate::locale_tag!("es"));
    set_surface_size(crate::Size::new(321.0, 100.0));
    set_reduced_motion_override(Some(true));

    assert!(direction.get());
    assert_eq!(locale.get().as_deref(), Some("es"));
    assert_eq!(width.get(), 321.0);
    assert_eq!(reduced.get(), Some(true));
    set_direction(Direction::Ltr);
    set_reduced_motion_override(None);
}
