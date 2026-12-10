use telar::{App, Event};

use crate::core::contents::Section;
use crate::core::section_page::{SectionPageProps, section_page};
use crate::core::theme::SandboxTheme;

#[test]
fn app_root_builds_and_lays_out() {
    telar::set_theme(SandboxTheme::modern());
    let mut tree =
        telar::ComponentList::new(telar::WindowRoot::new(crate::core::app::SandboxRoot.root()));
    tree.on_event(&Event::WindowResized {
        width: 1200,
        height: 900,
    });
    let _ = tree.commands();
}

// `app!` installs the catalog it baked as the binary loads, so plain Rust and plugin overrides read it before any runner starts.
#[test]
fn the_baked_catalog_is_installed_without_a_call() {
    let installed = telar::i18n::catalog().expect("the application catalog is installed");
    assert!(std::ptr::eq(installed, &crate::__rsx_i18n::CATALOG));
}

#[test]
fn shell_survives_breakpoint_transition() {
    telar::set_theme(SandboxTheme::modern());
    let mut tree =
        telar::ComponentList::new(telar::WindowRoot::new(crate::core::app::SandboxRoot.root()));
    for (width, height) in [(1200u32, 900u32), (380, 720), (1000, 800), (360, 640)] {
        tree.on_event(&Event::WindowResized { width, height });
        let _ = tree.commands();
    }
}

fn color_page() -> telar::ComponentList {
    telar::reset_layout_runtime();
    let page = section_page(SectionPageProps::props().section(Section::Color).build())
        .expect("the color section builds");
    let mut tree = telar::ComponentList::new(telar::WindowRoot::new(page));
    tree.on_event(&Event::WindowResized {
        width: 1200,
        height: 6000,
    });
    tree
}

#[test]
fn every_theme_draws_the_color_section() {
    for theme in [
        SandboxTheme::modern(),
        SandboxTheme::pastel(),
        SandboxTheme::midnight(),
    ] {
        telar::set_theme(theme);
        assert!(!color_page().commands().is_empty());
    }
}

fn slot_text_colors(tree: &telar::ComponentList) -> Vec<(String, telar::Color)> {
    let mut drawn = Vec::new();
    telar::for_each_with_matrix(&tree.commands(), |command, _| {
        if let telar::DrawCommand::Text { text, style, .. } = command
            && (text.starts_with("Nested at the call site")
                || text.starts_with("and inside the panel"))
        {
            drawn.push((text.to_string(), style.color.solid_color()));
        }
    });
    drawn
}

/// `themed_panel` provides a palette of its own through its root's `theme:`, and a context one box below it. What the color section nests in it is built where `children` stands, so it reads the panel's theme and context rather than the page's, and the global theme no longer reaches it.
#[test]
fn slot_children_are_built_inside_the_scopes_they_are_placed_in() {
    telar::set_theme(SandboxTheme::modern());
    let tree = color_page();

    let midnight = SandboxTheme::midnight();
    let expected = vec![
        (
            "Nested at the call site, drawn in Midnight".to_string(),
            midnight.ink,
        ),
        (
            "and inside the panel's context: midnight".to_string(),
            midnight.muted,
        ),
    ];
    assert_eq!(
        slot_text_colors(&tree),
        expected,
        "the slot children read the panel's theme and context, not the page's"
    );

    telar::set_theme(SandboxTheme::pastel());
    let tree = color_page();
    assert_eq!(
        slot_text_colors(&tree),
        expected,
        "and the global theme reaches them no more than it reaches the panel"
    );
}
