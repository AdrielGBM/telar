//! The document real widgets render to, audited the way an accessibility review would: axe-core's WCAG A/AA and best-practice rules, run over buttons, links, a field, a checkbox, a switch and a toggle button, a named tab list, a paragraph with a link in it, the boxes an application named, gave a language or hid, a tree, a toolbar, a split pane and a resizable box. Needs a browser and the dev shell's `TELAR_AXE_CORE`, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use telar::HeadingLevel;

use telar::__markup::{MarkupCall, markup};
use telar::backend::RenderBackend;
use telar::testing::{CanvasTextMetrics, DomRenderer};
use telar::{
    Accessible, Align, Children, Color, CommandScope, Commands, ComponentList, Container, Event,
    KeyPress, LayoutError, LayoutItem, LayoutStyle, Location, Reactive, RectStyle, Role, Size,
    StyledContainer, Text, TextRun, TextStyle, Variant, WindowRoot, box_item, commands, external,
    focus,
};
use telar_components::{
    ButtonProps, CheckboxProps, ItemProps, ItemToggle, LinkProps, Mark, MarkProps,
    NumberInputProps, OptionProps, SelectProps, TabProps, TabsProps, TextInputProps, button,
    checkbox, item, link as text_link, mark, number_input, option, select, tab, tabs, text_input,
};
use telar_components::{
    CommandMenuProps, DialogProps, GroupProps, MenuProps, NoKey, Rows, SubmenuProps, command_menu,
    dialog, group, menu, submenu,
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const AXE: &str = include_str!(env!(
    "TELAR_AXE_CORE",
    "TELAR_AXE_CORE names axe-core's script; the repository's dev shell sets it, so run inside `nix develop`"
));

/// What the audit runs: the rules a WCAG 2.2 AA review checks, and the best practices beside them, shared with the audit of the exported workshop (`cargo-telar/src/workshop_audit.test.rs`).
///
/// `region` asks that a whole page sit inside landmarks, and the fixture is one fragment of a page rather than a page. `target-size` lets through a target set among the words of a sentence, which the guideline exempts and the rule recognizes only in a plain inline link.
const AUDIT: &str = include_str!("../../../crates/renderer/renderer-dom/axe.json");

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 900.0;

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

struct Page {
    host: web_sys::HtmlElement,
    tree: ComponentList,
    renderer: DomRenderer,
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn ink() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

fn words(content: &'static str) -> Result<Text, LayoutError> {
    Text::new(move || content.to_string(), LayoutStyle::new(), ink)
}

fn link<D: telar::IntoDestination + 'static>(
    content: &'static str,
    to: impl Fn() -> D + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let label = words(content)?;
    let link = StyledContainer::new(
        LayoutStyle::new().pad_x(4.0),
        |_| RectStyle::default(),
        vec![box_item(label)],
    )?
    .to(to);
    Ok(box_item(link))
}

/// What `box role:<role> toggled:$on a11y_label:"…"` builds in `.rsx`: a box drawing a glyph that is a control with an on/off state.
fn stateful_control(
    role: Role,
    name: &'static str,
    glyph: &'static str,
    on: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let control = StyledContainer::new(
        LayoutStyle::new().flex_row().pad(4.0),
        |_| RectStyle::default(),
        vec![box_item(words(glyph)?)],
    )?
    .on_press(|_| {})
    .stop(role)
    .toggled(move || on)
    .a11y_label(move || name);
    Ok(box_item(control))
}

/// One of everything an application builds most of its screens from.
///
/// `platform-desktop/src/accessibility.test.rs` builds the same screen from `ui-core` primitives standing in for the catalog's button, field and checkbox, so a change here is mirrored there.
/// A number input and a select, each named by a label it keeps for readers alone.
fn labeled_fields() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let speed = number_input(
        NumberInputProps::props()
            .label("Speed")
            .label_hidden(true)
            .build(),
    )?;
    let size = select(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(telar::signal(Some("small")))
            .children(markup(|rows| {
                let small = OptionProps::props().value("small").label("Small").build();
                MarkupCall::call(rows, small, option)?;
                let large = OptionProps::props().value("large").label("Large").build();
                MarkupCall::call(rows, large, option)
            }))
            .build(),
    )?;
    Ok(vec![speed, size])
}

fn controls() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let heading = StyledContainer::new(
        LayoutStyle::new(),
        |_| RectStyle::default(),
        vec![box_item(words("Settings")?)],
    )?
    .role(Role::Heading(HeadingLevel::One));
    let save = button(ButtonProps::props().label("Save").on_press(|_| {}).build())?;
    let cancel = button(
        ButtonProps::props()
            .label("Cancel")
            .variant(Variant::Outline)
            .on_press(|_| {})
            .build(),
    )?;
    let source = link("Source code", || external("https://example.com/telar"))?;
    let about = link("About", || Location::root().segment("about"))?;
    let name = text_input(
        TextInputProps::props()
            .label("Name")
            .placeholder("Ada Lovelace")
            .build(),
    )?;
    let subscribe = checkbox(
        CheckboxProps::props()
            .label("Send me the newsletter")
            .build(),
    )?;
    let calm = stateful_control(Role::Switch, "Reduce motion", "≈", true)?;
    let bold = stateful_control(Role::Button, "Bold", "B", false)?;
    let paragraph = Text::runs(
        vec![
            TextRun::new(|| "Read ".to_string()),
            TextRun::new(|| "the guide".to_string())
                .declaring(|| telar::Declared::default().with_font_weight(700))
                .to(|| Location::root().segment("guide")),
            TextRun::new(|| " before you start.".to_string()),
        ],
        LayoutStyle::new(),
        |_| ink(),
    )?;
    let letters: Vec<Box<dyn LayoutItem>> = ["T", "e", "l", "a", "r"]
        .into_iter()
        .map(|letter| words(letter).map(|text| box_item(text.a11y_hidden())))
        .collect::<Result<_, _>>()?;
    let word = Container::new(LayoutStyle::new().flex_row(), letters)?.a11y_label(|| "Telar");
    let greeting = words("Bonjour tout le monde")?.lang(|| telar::locale_tag!("fr"));
    let decoration = StyledContainer::new(
        LayoutStyle::new().width(24.0).height(24.0),
        |_| RectStyle::filled(Color::from_rgb_u8(30, 90, 200), 12.0),
        vec![],
    )?
    .a11y_hidden();
    let sections = tabs(
        TabsProps::props()
            .value(telar::signal("General"))
            .label("Sections")
            .children(Children::new(|| {
                ["General", "Advanced"]
                    .into_iter()
                    .map(|section| tab(TabProps::props().value(section).label(section).build()))
                    .collect()
            }))
            .build(),
    )?;
    // The lists first, where the surface shows them: a list builds only the rows on screen, and the page has no scroll of its own.
    let mut controls = vec![box_item(heading)];
    controls.extend(data()?);
    controls.push(tree()?);
    controls.extend([
        save,
        cancel,
        source,
        about,
        name,
        subscribe,
        calm,
        bold,
        box_item(paragraph),
        box_item(word),
        box_item(greeting),
        box_item(decoration),
        sections,
    ]);
    controls.extend(labeled_fields()?);
    controls.extend(everyday()?);
    controls.extend([tools()?, split()?, resizable_box()?]);
    controls.extend(overlays()?);
    let column = StyledContainer::new(
        LayoutStyle::new().flex_column().gap(12.0).pad(16.0),
        |_| RectStyle::default(),
        controls,
    )?
    .commands(commands(CommandScope::Surface, |_: Drawing| {}));
    Ok(box_item(column))
}

/// A tree with an open branch, a selected row, checks with a mixed branch and a detail, in a box of its own height: a tree fills the height it is given and scrolls inside it.
fn tree() -> Result<Box<dyn LayoutItem>, LayoutError> {
    use telar_components::{TreeNode, TreeViewProps, tree_view};
    let items = vec![
        TreeNode::new("inputs", "Inputs").with_children([
            TreeNode::new("button", "Button").with_detail("3"),
            TreeNode::new("checkbox", "Checkbox"),
        ]),
        TreeNode::new("about", "About"),
    ];
    let tree = tree_view(
        TreeViewProps::props()
            .items(items)
            .expanded(telar::signal(["inputs"].into_iter().collect()))
            .selection(telar::signal(Some("button")))
            .checked(telar::signal(["button"].into_iter().collect()))
            .label("Components")
            .build(),
    )?;
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column().height(140.0),
        vec![tree],
    )?))
}

/// What the fixture's controls run.
#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "drawing")]
enum Drawing {
    #[command(label = "Find", keys("Mod+F"))]
    Find,
    #[command(label = "Rulers", keys("Mod+Shift+R"))]
    Rulers,
}

/// A toolbar of two buttons drawn as icons, one of them a toggle.
fn tools() -> Result<Box<dyn LayoutItem>, LayoutError> {
    use telar_components::{ButtonProps, ToolbarProps, button, toolbar};
    let children = Children::new(|| {
        Ok(vec![
            button(
                ButtonProps::props()
                    .variant(telar::Variant::Ghost)
                    .tone(telar::Tone::Ink)
                    .icon("lucide:bold")
                    .label("Bold")
                    .selected(telar::signal(true))
                    .build(),
            )?,
            button(
                ButtonProps::props()
                    .variant(telar::Variant::Ghost)
                    .tone(telar::Tone::Ink)
                    .icon("lucide:search")
                    .command(Drawing::Find)
                    .build(),
            )?,
        ])
    });
    toolbar(
        ToolbarProps::props()
            .label("Formatting")
            .children(children)
            .build(),
    )
}

/// Two panes and the splitter between them, in a box of their own size.
fn split() -> Result<Box<dyn LayoutItem>, LayoutError> {
    use telar_components::{SplitPaneProps, split_pane};
    let split = split_pane(
        SplitPaneProps::props()
            .pane_size(telar_components::PaneSize::Px(telar::signal(120.0).into()))
            .first(Children::one(|| Ok(box_item(words("Outline")?))))
            .second(Children::one(|| Ok(box_item(words("Preview")?))))
            .build(),
    )?;
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_row().height(60.0),
        vec![split],
    )?))
}

/// A box of words with handles on its end edge, its bottom edge and the corner between them.
fn resizable_box() -> Result<Box<dyn LayoutItem>, LayoutError> {
    use telar_components::{ResizableProps, resizable};
    resizable(
        ResizableProps::props()
            .content_size(telar::signal(Size::new(160.0, 48.0)))
            .min(Size::new(80.0, 32.0))
            .max(Size::new(400.0, f32::INFINITY))
            .children(Children::one(|| Ok(box_item(words("Notes")?))))
            .build(),
    )
}

fn mount() {
    if PAGE.with(|page| page.borrow().is_some()) {
        return;
    }
    telar::backend::init_surface_text_metrics(std::sync::Arc::new(CanvasTextMetrics));
    telar::backend::set_surface_conventions(telar::SurfaceConventions::default().as_document());
    telar::backend::set_surface_size(Size::new(WIDTH, HEIGHT));
    let page = page_of(controls().expect("the page builds"));
    PAGE.with(|kept| *kept.borrow_mut() = Some(page));
}

/// `content` as a page of its own in the document, not drawn yet.
fn page_of(content: Box<dyn LayoutItem>) -> Page {
    let mut tree = ComponentList::new(WindowRoot::new(content));
    tree.on_event(&Event::WindowResized {
        width: WIDTH as u32,
        height: HEIGHT as u32,
    });
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    Page {
        host,
        tree,
        renderer,
    }
}

/// Draws the page as it stands now, with whatever focus the test gave it.
fn render() -> web_sys::HtmlElement {
    mount();
    telar::relayout_if_dirty();
    PAGE.with(|page| page.borrow_mut().as_mut().expect("mounted").draw())
}

impl Page {
    fn draw(&mut self) -> web_sys::HtmlElement {
        let frame = self.tree.commands().clone();
        self.renderer
            .render_frame(&frame, None)
            .expect("the frame reconciled");
        self.host.clone()
    }
}

fn focusable(role: Role) -> focus::Exposed {
    mount();
    focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .unwrap_or_else(|| panic!("a {role:?} is on the page"))
}

fn axe() -> JsValue {
    let window = web_sys::window().expect("a window");
    let loaded = js_sys::Reflect::get(&window, &"axe".into()).expect("a window property");
    if !loaded.is_undefined() {
        return loaded;
    }
    let script = document().create_element("script").expect("a script");
    script.set_text_content(Some(AXE));
    document()
        .head()
        .expect("a head")
        .append_child(&script)
        .expect("axe went into the page");
    let axe = js_sys::Reflect::get(&window, &"axe".into()).expect("axe defined itself");
    method(&axe, "configure")
        .call1(&axe, &audit_part("configure"))
        .expect("axe took its configuration");
    axe
}

fn method(axe: &JsValue, name: &str) -> js_sys::Function {
    js_sys::Reflect::get(axe, &name.into())
        .expect("a member of axe")
        .dyn_into()
        .unwrap_or_else(|_| panic!("axe.{name} is a function"))
}

fn audit_part(name: &str) -> JsValue {
    let audit = js_sys::JSON::parse(AUDIT).expect("renderer-dom/axe.json is JSON");
    js_sys::Reflect::get(&audit, &name.into()).expect("a part of the audit")
}

/// Every violation axe finds under `host`, one paragraph each, naming the rule, the element and what is wrong with it.
async fn violations(host: &web_sys::HtmlElement) -> String {
    let axe = axe();
    let promise: js_sys::Promise = method(&axe, "run")
        .call2(&axe, host, &audit_part("run"))
        .expect("axe ran")
        .dyn_into()
        .expect("axe.run answers with a promise");
    let results = wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .expect("axe finished");
    let summary = js_sys::Function::new_with_args(
        "results",
        r#"return results.violations.map(v => `${v.id} (${v.impact}): ${v.help}\n` + v.nodes.map(n => `  ${n.target.join(" ")}: ${n.html}\n    ${(n.failureSummary || "").replace(/\n/g, " ")}`).join("\n")).join("\n\n");"#,
    );
    summary
        .call1(&JsValue::NULL, &results)
        .expect("the summary ran")
        .as_string()
        .expect("the summary is a string")
}

async fn assert_clean(host: &web_sys::HtmlElement, what: &str) {
    let found = violations(host).await;
    assert!(found.is_empty(), "axe found violations {what}:\n\n{found}");
}

fn element_of(node: telar::NodeId) -> web_sys::Element {
    let id = u64::from(node);
    document()
        .query_selector(&format!("[data-telar-focus=\"{id}\"]"))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("box {id} is in the document"))
}

#[wasm_bindgen_test]
async fn a_screen_of_controls_has_no_violations() {
    focus::clear();
    let host = render();
    assert_clean(&host, "with nothing focused").await;
}

#[wasm_bindgen_test]
async fn focus_on_a_field_or_a_button_adds_no_violations() {
    focus::request(focusable(Role::TextInput).id);
    let host = render();
    assert_clean(&host, "with the field focused").await;
    focus::request(focusable(Role::Button).id);
    let host = render();
    assert_clean(&host, "with the button focused").await;
    focus::clear();
}

/// A text of 16 px whose words are `said`, each followed by a link in a box of its own, shorter than a pointer needs.
fn sentence(said: &[&'static str]) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let mut runs = Vec::new();
    for &words in said {
        runs.push(TextRun::new(move || words.to_string()));
        runs.push(TextRun::holding(link("source", || {
            Location::root().segment("source")
        })?));
    }
    let text = Text::runs(runs, LayoutStyle::new(), |_| ink())?;
    Ok(box_item(text))
}

/// What the audit finds in `content` alone, on a page of its own.
async fn found_in(content: Vec<Box<dyn LayoutItem>>) -> String {
    mount();
    let content = Container::new(LayoutStyle::new().flex_column(), content).expect("a column");
    let mut page = page_of(box_item(content));
    telar::relayout_if_dirty();
    let host = page.draw();
    let found = violations(&host).await;
    host.remove();
    found
}

/// The guideline exempts a target in a sentence, whose size the height of the line constrains, and nothing else that is small: links one under the other, whether each is a box or the whole of a text, have to be as large as any target, and so have two in one box among the words.
#[wasm_bindgen_test]
async fn only_a_target_in_a_sentence_may_be_smaller_than_a_pointer_needs() {
    let small = |name| link(name, || Location::root().segment("source")).expect("a link");
    let spoken = ["The bridge opened in 1931 ", " and the road in 1930 "];

    let in_a_sentence = found_in(vec![
        sentence(&spoken).expect("a sentence"),
        sentence(&spoken).expect("a sentence"),
    ]);
    assert_eq!(in_a_sentence.await, "");

    let stacked = found_in(vec![small("One"), small("Two")]).await;
    assert!(stacked.contains("target-size"), "{stacked}");

    let wordless = found_in(vec![
        sentence(&[""]).expect("a text"),
        sentence(&[""]).expect("a text"),
    ]);
    let wordless = wordless.await;
    assert!(wordless.contains("target-size"), "{wordless}");

    let pair = Container::new(
        LayoutStyle::new().flex_column(),
        vec![small("One"), small("Two")],
    )
    .expect("a column");
    let text = Text::runs(
        vec![
            TextRun::new(|| "The bridge opened in 1931 ".to_string()),
            TextRun::holding(pair),
        ],
        LayoutStyle::new(),
        |_| ink(),
    );
    let paired = found_in(vec![box_item(text.expect("a sentence"))]).await;
    assert!(paired.contains("target-size"), "{paired}");
}

fn computed(element: &web_sys::Element, property: &str) -> String {
    web_sys::window()
        .expect("a window")
        .get_computed_style(element)
        .expect("a computed style")
        .expect("styles for an element in the document")
        .get_property_value(property)
        .expect("a computed property")
}

/// Every `rgb(…)`/`rgba(…)` color a computed value names, in order.
fn colors_in(css: &str) -> Vec<Color> {
    css.match_indices("rgb")
        .filter_map(|(at, _)| {
            let open = at + css[at..].find('(')?;
            let close = open + css[open..].find(')')?;
            let channels: Vec<f32> = css[open + 1..close]
                .split([',', ' ', '/'])
                .filter(|part| !part.is_empty())
                .map(|part| part.parse().ok())
                .collect::<Option<_>>()?;
            match channels[..] {
                [r, g, b] => Some(Color::rgba(r / 255.0, g / 255.0, b / 255.0, 1.0)),
                [r, g, b, a] => Some(Color::rgba(r / 255.0, g / 255.0, b / 255.0, a)),
                _ => None,
            }
        })
        .collect()
}

fn frame_colors(element: &web_sys::Element) -> Vec<Color> {
    ["outline", "border"]
        .into_iter()
        .filter(|kind| computed(element, &format!("{kind}-style")) != "none")
        .flat_map(|kind| colors_in(&computed(element, &format!("{kind}-color"))))
        .collect()
}

fn in_scheme(scheme: telar::ColorScheme) {
    let id = format!("{scheme:?}");
    let id = telar::register_mode(id, || {});
    telar::set_mode_scheme(&id, scheme);
    telar::set_mode(&id);
}

/// The control's fill as it shows on `surface`, and the colors of every band of the ring the document paints on it and inside it.
fn ring_as_painted(element: &web_sys::Element, surface: Color) -> (Color, Vec<Color>) {
    let fill = colors_in(&computed(element, "background-color"))
        .first()
        .map_or(surface, |fill| fill.over(surface));
    let inside = element.query_selector_all("*").expect("a valid selector");
    let bands = std::iter::once(element.clone())
        .chain((0..inside.length()).filter_map(|i| inside.item(i)?.dyn_into().ok()))
        .flat_map(|painted| frame_colors(&painted))
        .collect();
    (fill, bands)
}

/// The ring a keyboard user follows is Telar's own, its two bands painted as outlines, and one of them stands out from whatever the ring lands on: the accent filling a button and the selected tab, and the surface around an outline button, in either scheme.
#[wasm_bindgen_test]
fn the_keyboard_s_ring_stands_out_from_the_control_and_the_surface() {
    let named = |role: Role, text: &str| {
        render();
        focus::exposed()
            .into_iter()
            .find(|exposed| {
                exposed.role == role
                    && document()
                        .query_selector(&format!(
                            "[data-telar-focus=\"{}\"]",
                            u64::from(exposed.node)
                        ))
                        .ok()
                        .flatten()
                        .and_then(|element| element.text_content())
                        .as_deref()
                        == Some(text)
            })
            .unwrap_or_else(|| panic!("a {role:?} named {text} is on the page"))
    };
    for scheme in [telar::ColorScheme::Light, telar::ColorScheme::Dark] {
        in_scheme(scheme);
        let surface = telar::use_theme_tokens().surface();
        for (what, control) in [
            ("solid button", named(Role::Button, "Save")),
            ("outline button", named(Role::Button, "Cancel")),
            ("selected tab", named(Role::Tab, "General")),
        ] {
            focus::request(control.id);
            render();
            let (fill, bands) = ring_as_painted(&element_of(control.node), surface);
            assert!(
                bands.len() >= 2,
                "{scheme:?} {what}: both bands reach the document, got {bands:?}"
            );
            for (against, color) in [("its fill", fill), ("the surface", surface)] {
                let best = bands
                    .iter()
                    .map(|band| band.contrast_ratio(color))
                    .fold(0.0f32, f32::max);
                assert!(
                    best >= telar::NON_TEXT_CONTRAST,
                    "{scheme:?} {what}: the ring's better band reaches {best:.2}:1 against {against}"
                );
            }
        }
    }
    in_scheme(telar::ColorScheme::Light);
    focus::clear();
    render();
}

/// The frame around a field wears the ring for the line inside it.
#[wasm_bindgen_test]
fn a_field_s_frame_wears_the_ring_of_the_line_inside_it() {
    let field = focusable(Role::TextInput);
    focus::request_from_pointer(field.id);
    render();
    let line = element_of(field.node);
    let framed = std::iter::successors(line.parent_element(), |node| node.parent_element())
        .take(3)
        .any(|frame| {
            computed(&frame, "outline-width") == "2px"
                && computed(&frame, "outline-style") != "none"
        });
    assert!(
        framed,
        "a field tapped into shows it is the one being typed into"
    );
    focus::clear();
    render();
}

/// The rows reach the document as tree items that say they are chosen, open and where they sit, and a focused tree adds no violations.
#[wasm_bindgen_test]
async fn a_tree_s_rows_carry_their_state_into_the_document() {
    focus::request(focusable(Role::Tree).id);
    let host = render();
    let chosen = host
        .query_selector(r#"[role="treeitem"][aria-selected="true"]"#)
        .expect("a valid selector")
        .expect("the selected row is in the document");
    assert_eq!(chosen.get_attribute("aria-level").as_deref(), Some("2"));
    assert_eq!(chosen.get_attribute("aria-posinset").as_deref(), Some("1"));
    assert_eq!(chosen.get_attribute("aria-setsize").as_deref(), Some("2"));
    assert!(
        host.query_selector(r#"[role="treeitem"][aria-expanded="true"]"#)
            .expect("a valid selector")
            .is_some(),
        "the open branch says so"
    );
    assert_clean(&host, "with the tree focused").await;
    focus::clear();
}

/// The element the box of `role` that has a cursor points a reader at with `aria-activedescendant`, which has to be inside it. Only a focused list, tree or table has one: the page holds several of each.
fn pointed_at(host: &web_sys::HtmlElement, role: &str) -> web_sys::Element {
    let container = host
        .query_selector(&format!(r#"[role="{role}"][aria-activedescendant]"#))
        .expect("a valid selector")
        .unwrap_or_else(|| panic!("a {role} is in the document"));
    let id = container
        .get_attribute("aria-activedescendant")
        .unwrap_or_else(|| panic!("the focused {role} points at its cursor"));
    let item = document()
        .get_element_by_id(&id)
        .unwrap_or_else(|| panic!("`{id}` names an element"));
    assert!(
        container.contains(Some(item.as_ref())),
        "the {role} points inside itself"
    );
    item
}

/// A focused tree keeps the document's focus and points a reader at the row its cursor is on, and moving the cursor moves what it points at.
#[wasm_bindgen_test]
async fn a_focused_tree_points_a_reader_at_its_cursor_row() {
    let tree = focusable(Role::Tree);
    focus::request(tree.id);
    let host = render();
    let row = pointed_at(&host, "tree");
    assert_eq!(row.get_attribute("role").as_deref(), Some("treeitem"));
    assert_eq!(row.get_attribute("aria-selected").as_deref(), Some("true"));

    PAGE.with(|page| {
        let mut page = page.borrow_mut();
        let page = page.as_mut().expect("mounted");
        page.tree.on_event(&Event::KeyPressed(
            KeyPress::typed(telar::Key::Named(telar::NamedKey::ArrowDown))
                .with_delivery(telar::Delivery::Document),
        ));
    });
    let host = render();
    let next = pointed_at(&host, "tree");
    assert_ne!(
        next.id(),
        row.id(),
        "the arrow moved what the tree points at"
    );
    assert!(
        row.get_attribute("id").is_none(),
        "and the row it left has no id to point at"
    );
    assert_clean(&host, "with the tree's cursor on a row").await;
    focus::clear();
}

/// A focused toolbar points a reader at the item its cursor is on, and its toggle says it is pressed.
#[wasm_bindgen_test]
async fn a_focused_toolbar_points_a_reader_at_its_cursor_item() {
    focus::request(focusable(Role::Toolbar).id);
    let host = render();
    let item = pointed_at(&host, "toolbar");
    assert_eq!(item.get_attribute("aria-label").as_deref(), Some("Bold"));
    assert_eq!(item.get_attribute("aria-pressed").as_deref(), Some("true"));
    assert_clean(&host, "with the toolbar focused").await;
    focus::clear();
}

/// The splitter is named even when the application gave it no name.
#[wasm_bindgen_test]
fn the_splitter_has_a_name() {
    focus::clear();
    let host = render();
    let separators = host
        .query_selector_all(r#"[role="separator"]"#)
        .expect("a valid selector");
    let splitter = (0..separators.length())
        .filter_map(|i| separators.item(i)?.dyn_into::<web_sys::Element>().ok())
        .find(|separator| {
            separator
                .closest(r#"[role="columnheader"]"#)
                .expect("a valid selector")
                .is_none()
        })
        .expect("the splitter is in the document");
    assert_eq!(
        splitter.get_attribute("aria-label").as_deref(),
        Some("Resize")
    );
}

/// The tabs sit in a tab list, named as the application named it.
#[wasm_bindgen_test]
fn the_tabs_sit_in_a_named_tab_list() {
    focus::clear();
    let host = render();
    let list = host
        .query_selector(r#"[role="tablist"]"#)
        .expect("a valid selector")
        .expect("the tab list is in the document");
    assert_eq!(
        list.get_attribute("aria-label").as_deref(),
        Some("Sections")
    );
    assert_eq!(
        list.query_selector_all(r#"[role="tab"]"#)
            .expect("a valid selector")
            .length(),
        2
    );
}

/// A scrub field and a select whose labels are kept for readers alone are still named by them, on the control, which is where a reader looks for its name.
#[wasm_bindgen_test]
fn a_field_with_a_hidden_label_is_named_by_it() {
    focus::clear();
    let host = render();
    for (role, name) in [("spinbutton", "Speed"), ("combobox", "Size")] {
        let control = host
            .query_selector(&format!(r#"[role="{role}"]"#))
            .expect("a valid selector")
            .unwrap_or_else(|| panic!("the {role} is in the document"));
        assert_eq!(control.get_attribute("aria-label").as_deref(), Some(name));
    }
}

fn key(key: telar::NamedKey) {
    PAGE.with(|page| {
        let mut page = page.borrow_mut();
        let page = page.as_mut().expect("mounted");
        page.tree.on_event(&Event::KeyPressed(
            KeyPress::typed(telar::Key::Named(key)).with_delivery(telar::Delivery::Document),
        ));
    });
}

/// A menu of more rows than the page holds and a command menu, both shut until a test opens them.
fn overlays() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let rows = markup(|rows| {
        for n in 1..=40 {
            let row = ItemProps::props()
                .label(Reactive::of(move || format!("Action {n}")))
                .build();
            MarkupCall::call(rows, row, item)?;
        }
        Ok(())
    });
    let actions = menu(
        MenuProps::props()
            .trigger(menu_trigger("Actions"))
            .children(rows)
            .build(),
    )?;
    let view = menu(
        MenuProps::props()
            .trigger(menu_trigger("View"))
            .children(view_rows())
            .build(),
    )?;
    let commands = markup(|rows| {
        let view = markup(|rows| {
            MarkupCall::call(rows, ItemProps::props().label("Zoom in").build(), item)
        });
        let view = GroupProps::props().label("View").children(view).build();
        MarkupCall::call(rows, view, group)?;
        for n in 1..=20 {
            let row = ItemProps::props()
                .label(Reactive::of(move || format!("Command {n}")))
                .build();
            MarkupCall::call(rows, row, item)?;
        }
        Ok(())
    });
    let commands = command_menu(
        CommandMenuProps::props()
            .label("Commands")
            .open(COMMANDS)
            .children(commands)
            .build(),
    )?;
    let terms = Children::new(|| {
        let mut items = Vec::new();
        for n in 1..=40 {
            let clause = Text::new(
                move || format!("Clause {n} of the terms."),
                LayoutStyle::new(),
                ink,
            )?;
            items.push(box_item(clause));
        }
        Ok(items)
    });
    let notice = dialog(
        DialogProps::props()
            .open(NOTICE)
            .title("Terms")
            .children(terms)
            .build(),
    )?;
    Ok(vec![actions, view, commands, notice])
}

/// A submenu of choices, one of them on, and a row beside it.
fn view_rows() -> Rows<NoKey> {
    let (system, light, dark) = (
        telar::signal(true),
        telar::signal(false),
        telar::signal(false),
    );
    markup(move |rows| {
        let choices = markup(move |rows| {
            for (label, on) in [("System", system), ("Light", light), ("Dark", dark)] {
                let row = ItemProps::props()
                    .label(label)
                    .selected(on)
                    .toggle(ItemToggle::Radio)
                    .build();
                MarkupCall::call(rows, row, item)?;
            }
            Ok(())
        });
        let theme = SubmenuProps::props()
            .label("Theme")
            .detail("System")
            .children(choices)
            .build();
        MarkupCall::call(rows, theme, submenu)?;
        let rulers = ItemProps::props().command(Drawing::Rulers).build();
        MarkupCall::call(rows, rulers, item)?;
        let motion = ItemProps::props()
            .label("Reduce motion")
            .toggle(ItemToggle::Switch)
            .build();
        MarkupCall::call(rows, motion, item)
    })
}

const COMMANDS: telar::OverlayName = telar::OverlayName::new("commands");

/// A list that scrolls is one control that takes focus, drawn where it opened; focused, it points a reader at the row its cursor is on, a `menuitem` of a menu or an `option` of a list box.
async fn assert_list_points_at_its_cursor(list: Role, row_role: &str, what: &str) {
    focus::request(focusable(list.clone()).id);
    key(telar::NamedKey::ArrowDown);
    let host = render();
    let row = pointed_at(&host, list.as_str());
    assert_eq!(row.get_attribute("role").as_deref(), Some(row_role));
    assert_clean(&host, what).await;
}

#[wasm_bindgen_test]
async fn an_open_menu_too_long_for_the_page_adds_no_violations() {
    let trigger = focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Button && exposed.expanded.is_some())
        .expect("the menu's trigger is on the page");
    focus::request(trigger.id);
    key(telar::NamedKey::Enter);
    let host = render();
    let list = focusable(Role::Menu);
    assert_eq!(
        focus::current(),
        Some(list.id),
        "the menu took the keyboard"
    );
    let (named, _) = controlled(&element_of(trigger.node));
    assert!(named.is_same_node(Some(element_of(list.node).as_ref())));
    assert_clean(&host, "with a long menu open").await;
    assert_list_points_at_its_cursor(Role::Menu, "menuitem", "with the menu's list focused").await;
    key(telar::NamedKey::Escape);
    assert_eq!(
        focus::current(),
        Some(trigger.id),
        "Escape gives the keyboard back to the trigger"
    );
    focus::clear();
    render();
}

fn inert_within(element: &web_sys::Element) -> bool {
    std::iter::successors(Some(element.clone()), |node| node.parent_element())
        .any(|node| node.has_attribute("inert"))
}

/// An open menu holds the keyboard, and the page behind it, the list and the table that overflow it included, is inert while it is open: out of reach of a reader as of Tab, not a scroll region left in the tree with no way to focus it. The menu's button stays, saying its menu is open; closing the menu gives the page back.
#[wasm_bindgen_test]
async fn an_open_menu_makes_the_page_behind_it_inert() {
    let trigger = focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Button && exposed.expanded.is_some())
        .expect("the menu's trigger is on the page");
    focus::request(trigger.id);
    key(telar::NamedKey::Enter);
    let host = render();
    let behind = |role: &str| {
        host.query_selector(&format!(r#"[role="{role}"]"#))
            .expect("a valid selector")
            .unwrap_or_else(|| panic!("a {role} is on the page"))
    };
    for role in ["listbox", "grid", "tablist"] {
        assert!(
            inert_within(&behind(role)),
            "the {role} behind the menu is inert"
        );
    }
    assert!(!inert_within(&element_of(focusable(Role::Menu).node)));
    let button = element_of(trigger.node);
    assert!(!inert_within(&button), "the menu's button stays");
    assert_eq!(
        button.get_attribute("aria-expanded").as_deref(),
        Some("true")
    );
    assert_clean(
        &host,
        "with a menu open over a list and a table that overflow",
    )
    .await;

    key(telar::NamedKey::Escape);
    let host = render();
    assert_eq!(
        host.query_selector_all("[inert]")
            .expect("a valid selector")
            .length(),
        0,
        "closing the menu gives the page back"
    );
    focus::clear();
    render();
}

/// A row with a switch is a checkbox of the menu that says whether it is on; the switch drawn at its end is for the eye only, and the menu with it open adds no violations.
#[wasm_bindgen_test]
async fn an_open_menu_with_a_switch_row_adds_no_violations() {
    let trigger = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Button && exposed.expanded.is_some())
        .nth(1)
        .expect("the View menu's trigger is on the page");
    focus::request(trigger.id);
    key(telar::NamedKey::ArrowDown);
    let host = render();
    let row = host
        .query_selector(r#"[role="menuitemcheckbox"][aria-checked="false"]"#)
        .expect("a valid selector")
        .expect("the switch row says it is a checkbox that is off");
    assert_eq!(
        row.text_content().as_deref().map(str::trim),
        Some("Reduce motion")
    );
    assert!(
        row.query_selector(r#"[role="switch"]"#)
            .expect("a valid selector")
            .is_none(),
        "the drawn switch is not offered to a reader"
    );
    assert_clean(&host, "with a switch row in an open menu").await;
    key(telar::NamedKey::Escape);
    focus::clear();
    render();
}

/// A command that has keys says them as `aria-keyshortcuts` on the control that runs it, in the form UI Events names the keys, and keeps them in the row's name: the row of an open menu and an icon button.
#[wasm_bindgen_test]
async fn a_shortcut_is_written_on_the_control_it_runs() {
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        keyboard: telar::KeyboardConvention::Pc,
        ..telar::surface_conventions()
    });
    let host = render();
    let find = host
        .query_selector(r#"[role="toolbar"] [aria-label="Find"]"#)
        .expect("a valid selector")
        .expect("the icon button is in the document");
    assert_eq!(
        find.get_attribute("aria-keyshortcuts").as_deref(),
        Some("Control+F")
    );
    let bold = host
        .query_selector(r#"[role="toolbar"] [aria-label="Bold"]"#)
        .expect("a valid selector")
        .expect("the icon button without keys is in the document");
    assert_eq!(bold.get_attribute("aria-keyshortcuts"), None);

    let trigger = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Button && exposed.expanded.is_some())
        .nth(1)
        .expect("the View menu's trigger is on the page");
    focus::request(trigger.id);
    key(telar::NamedKey::ArrowDown);
    let host = render();
    let row = host
        .query_selector(r#"[role="menuitem"][aria-keyshortcuts]"#)
        .expect("a valid selector")
        .expect("the row that has keys writes them");
    assert_eq!(
        row.get_attribute("aria-keyshortcuts").as_deref(),
        Some("Control+Shift+R")
    );
    assert!(
        row.text_content()
            .is_some_and(|text| text.contains("Rulers") && text.contains("Ctrl+Shift+R")),
        "the keys are still part of what the row says for readers that skip the attribute"
    );
    assert_clean(&host, "with a shortcut on a menu row").await;
    key(telar::NamedKey::Escape);
    focus::clear();
    render();
}

/// A menu button and the row of its menu that opens a submenu each say what they open and whether it is open; the submenu is a menu of its own whose choices say which one is on, and the keyboard goes into it, back out of it and back to the button.
#[wasm_bindgen_test]
async fn an_open_submenu_says_what_opened_it_and_adds_no_violations() {
    let trigger = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Button && exposed.expanded.is_some())
        .nth(1)
        .expect("the View menu's trigger is on the page");
    let button = element_of(trigger.node);
    assert_eq!(
        button.get_attribute("aria-haspopup").as_deref(),
        Some("menu")
    );
    focus::request(trigger.id);
    key(telar::NamedKey::ArrowDown);
    key(telar::NamedKey::ArrowRight);
    let host = render();
    let menus = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Menu)
        .collect::<Vec<_>>();
    assert_eq!(menus.len(), 2, "the submenu opened beside the menu");
    assert_eq!(focus::current(), Some(menus[1].id), "and took the keyboard");
    let row = host
        .query_selector(r#"[role="menuitem"][aria-haspopup="menu"]"#)
        .expect("a valid selector")
        .expect("the submenu's row says it opens a menu");
    assert_eq!(row.get_attribute("aria-expanded").as_deref(), Some("true"));
    let choices = host
        .query_selector_all(r#"[role="menuitemradio"]"#)
        .expect("a valid selector");
    assert_eq!(choices.length(), 3);
    let on = host
        .query_selector(r#"[role="menuitemradio"][aria-checked="true"]"#)
        .expect("a valid selector")
        .expect("the choice that is on says so");
    assert_eq!(on.text_content().as_deref().map(str::trim), Some("System"));
    assert_clean(&host, "with a submenu open").await;

    key(telar::NamedKey::ArrowLeft);
    let host = render();
    assert_eq!(focus::current(), Some(menus[0].id), "back to the menu");
    let row = host
        .query_selector(r#"[role="menuitem"][aria-haspopup="menu"]"#)
        .expect("a valid selector")
        .expect("the row is still there");
    assert_eq!(row.get_attribute("aria-expanded").as_deref(), Some("false"));
    key(telar::NamedKey::Escape);
    render();
    assert_eq!(focus::current(), Some(trigger.id), "and back to the button");
    focus::clear();
    render();
}

#[wasm_bindgen_test]
async fn an_open_command_menu_adds_no_violations() {
    telar::open_overlay(COMMANDS);
    let host = render();
    let field = focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::TextInput && focus::current() == Some(exposed.id))
        .expect("the command menu's field holds the keyboard");
    let (list, row) = controlled(&element_of(field.node));
    assert_eq!(list.get_attribute("role").as_deref(), Some("menu"));
    let row = row.expect("the field points at the row its cursor is on");
    assert_eq!(row.get_attribute("role").as_deref(), Some("menuitem"));
    assert_clean(&host, "with the command menu open").await;
    assert_list_points_at_its_cursor(
        Role::Menu,
        "menuitem",
        "with the command menu's list focused",
    )
    .await;
    telar::close_overlay(COMMANDS);
    focus::clear();
    render();
}

/// An open select keeps the document's focus on its combobox, which names the list it opened with `aria-controls` and points at the row its cursor is on inside that list; shut again, the keyboard is still on it.
#[wasm_bindgen_test]
async fn an_open_select_names_its_list_and_adds_no_violations() {
    let combobox = focusable(Role::ComboBox);
    focus::request(combobox.id);
    key(telar::NamedKey::Enter);
    let host = render();
    let trigger = element_of(combobox.node);
    assert_eq!(
        trigger.get_attribute("aria-expanded").as_deref(),
        Some("true")
    );
    let (list, row) = controlled(&trigger);
    assert!(
        !trigger.contains(Some(list.as_ref())),
        "the list is laid over the page, not inside the combobox"
    );
    assert_eq!(list.get_attribute("role").as_deref(), Some("listbox"));
    let row = row.expect("the combobox points at the row its cursor is on");
    assert_eq!(row.get_attribute("role").as_deref(), Some("option"));
    let row_id = row.id();
    let selected: Vec<Option<String>> = {
        let options = list
            .query_selector_all(r#"[role="option"]"#)
            .expect("a valid selector");
        (0..options.length())
            .filter_map(|i| options.item(i)?.dyn_into::<web_sys::Element>().ok())
            .map(|option| option.get_attribute("aria-selected"))
            .collect()
    };
    assert_eq!(
        selected,
        [Some("true".to_string()), Some("false".to_string())],
        "each option says whether it is the choice"
    );
    assert_ne!(
        list.get_attribute("tabindex").as_deref(),
        Some("0"),
        "the list is no Tab stop"
    );
    assert_clean(&host, "with a select open").await;

    key(telar::NamedKey::ArrowDown);
    let host = render();
    assert_ne!(
        element_of(combobox.node)
            .get_attribute("aria-activedescendant")
            .as_deref(),
        Some(row_id.as_str()),
        "the arrow moved what the combobox points at"
    );
    assert_clean(&host, "with the select's cursor moved").await;

    key(telar::NamedKey::Escape);
    let host = render();
    assert_eq!(
        focus::current(),
        Some(combobox.id),
        "Escape leaves it focused"
    );
    assert!(
        element_of(combobox.node)
            .get_attribute("aria-controls")
            .is_none(),
        "and a shut select names no list"
    );
    assert_clean(&host, "with the select shut again").await;
    focus::clear();
    render();
}

/// The element `control` names with `aria-controls`, and the row inside it that `control` points at with `aria-activedescendant`, if it points at one.
fn controlled(control: &web_sys::Element) -> (web_sys::Element, Option<web_sys::Element>) {
    let id = control
        .get_attribute("aria-controls")
        .expect("the control names what it controls");
    let list = document()
        .get_element_by_id(&id)
        .unwrap_or_else(|| panic!("`{id}` names an element"));
    let row = control.get_attribute("aria-activedescendant").map(|id| {
        let row = document()
            .get_element_by_id(&id)
            .unwrap_or_else(|| panic!("`{id}` names an element"));
        assert!(
            list.contains(Some(row.as_ref())),
            "the row pointed at is one of the list it controls"
        );
        row
    });
    (list, row)
}

const NOTICE: telar::OverlayName = telar::OverlayName::new("notice");

/// A dialog whose body holds more than it shows makes the body a Tab stop the keyboard scrolls, named after the dialog, and adds no violations.
#[wasm_bindgen_test]
async fn an_open_dialog_whose_body_scrolls_adds_no_violations() {
    telar::open_overlay(NOTICE);
    // The card is sized to the room the first layout finds, so its body only overflows from the second.
    render();
    let host = render();
    let dialog = host
        .query_selector("[role=dialog][aria-label=Terms]")
        .expect("a valid selector")
        .expect("the dialog is open");
    let body = dialog
        .query_selector("[tabindex='0'][aria-label=Terms]")
        .expect("a valid selector")
        .expect("the body is a named Tab stop");
    assert!(
        body.scroll_height() > body.client_height(),
        "and it scrolls"
    );
    assert_eq!(body.get_attribute("role").as_deref(), Some("group"));
    assert_clean(&host, "with a dialog whose body scrolls open").await;

    let stop = focus::tab_order()
        .into_iter()
        .find(|stop| stop.role == Role::ScrollArea)
        .expect("Tab stops on the body");
    focus::request(stop.id);
    key(telar::NamedKey::PageDown);
    let host = render();
    assert!(body.scroll_top() > 0, "Page Down scrolled it");
    assert_clean(&host, "with the dialog's body focused").await;
    telar::close_overlay(NOTICE);
    focus::clear();
    render();
}

/// Each edge of a resizable box reaches the document as a named separator with its axis and its range, and an edge with no largest size writes none.
#[wasm_bindgen_test]
async fn a_resizable_box_s_edges_carry_their_axis_and_range() {
    focus::clear();
    let host = render();
    let edge = |name: &str| {
        host.query_selector(&format!(r#"[role="separator"][aria-label="{name}"]"#))
            .expect("a valid selector")
            .unwrap_or_else(|| panic!("the {name} edge is in the document"))
    };
    let width = edge("Resize width");
    assert_eq!(
        width.get_attribute("aria-orientation").as_deref(),
        Some("vertical")
    );
    assert_eq!(width.get_attribute("aria-valuenow").as_deref(), Some("160"));
    assert_eq!(width.get_attribute("aria-valuemin").as_deref(), Some("80"));
    assert_eq!(width.get_attribute("aria-valuemax").as_deref(), Some("400"));
    let height = edge("Resize height");
    assert_eq!(
        height.get_attribute("aria-orientation").as_deref(),
        Some("horizontal")
    );
    assert_eq!(height.get_attribute("aria-valuenow").as_deref(), Some("48"));
    assert_eq!(height.get_attribute("aria-valuemax"), None);
    assert_clean(&host, "with a resizable box").await;
}

/// A picture worked out rather than loaded: a band of color, which is all a reader is told about through its name.
fn swatch_picture() -> std::sync::Arc<telar::ImageData> {
    let pixels = (0..16 * 8)
        .flat_map(|i: u32| [(i * 2) as u8, 90, 160, 255])
        .collect();
    std::sync::Arc::new(telar::ImageData::new(pixels, 16, 8).expect("the pixels fill the image"))
}

/// `item` as a call placing it with `place` would leave it.
fn placed(
    item: Box<dyn LayoutItem>,
    place: impl Fn(LayoutStyle) -> LayoutStyle + 'static,
) -> Box<dyn LayoutItem> {
    telar::place_item(item.layout_node(), place).unwrap();
    item
}

/// A link inside the application and one out of it, a picture and one that only decorates, a text area with its count, and a search field holding a query.
fn everyday() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let links = Container::new(
        LayoutStyle::new().flex_row().gap(16.0),
        vec![
            text_link(
                LinkProps::props()
                    .label("Changelog")
                    .to(Location::root().segment("changelog"))
                    .current(true)
                    .build(),
            )?,
            text_link(
                LinkProps::props()
                    .label("Sponsor")
                    .to(external("https://example.com/sponsor"))
                    .build(),
            )?,
        ],
    )?;
    let picture = |source: telar::ImageSource, alt: &'static str, style: LayoutStyle| {
        telar::Image::new(
            style,
            move || source.clone(),
            move || alt,
            || telar::ObjectFit::Contain,
        )
        .map(box_item)
    };
    let pictures = Container::new(
        LayoutStyle::new().flex_row().gap(16.0),
        vec![
            picture(
                telar::ImageSource::Ready(swatch_picture()),
                "A blue gradient",
                LayoutStyle::new().width(48.0),
            )?,
            picture(
                telar::ImageSource::Ready(swatch_picture()),
                "",
                LayoutStyle::new().width(24.0),
            )?,
            picture(
                telar::ImageSource::Failed,
                "Team photo",
                LayoutStyle::new().width(96.0).height(32.0),
            )?,
        ],
    )?;
    let notes = text_input(
        TextInputProps::props()
            .label("Notes")
            .multiline(true)
            .rows(2)
            .counter(true)
            .max_length(80)
            .build(),
    )?;
    let search = text_input(
        TextInputProps::props()
            .label("Search")
            .label_hidden(true)
            .placeholder("Search")
            .leading(telar::Children::one(|| {
                mark(MarkProps::props().name(Mark::Search).build())
            }))
            .on_clear(|| {})
            .value(telar::signal("buttons".to_string()))
            .build(),
    )?;
    Ok(vec![box_item(links), box_item(pictures), notes, search])
}

/// A list to choose several from and a sortable table with resizable columns, each with more rows than the box it fills shows, as a real one has: both build only the rows on screen and say where each sits among them all. And a table with no rows, which says so.
fn data() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    use telar::__markup::MarkupEach;
    use telar_components::{
        CellProps, ItemProps, ListProps, Selection, TableColumnProps, TableContent, TableProps,
        TableRowProps, cell, item, list, table, table_column, table_row,
    };
    let rows = markup(|rows| {
        MarkupEach::each(
            rows,
            || (0..40).collect::<Vec<usize>>(),
            |i| format!("c{i}"),
            |rows, i| {
                let i = i.peek();
                let row = ItemProps::props()
                    .label(format!("Contact {i}"))
                    .disabled(i == 3)
                    .build();
                MarkupCall::call(rows, row, item)
            },
            0.0,
        )
    });
    let list = list(
        ListProps::props()
            .children(rows)
            .selection(Selection::Many {
                rows: telar::signal(vec!["c1".to_string()]).into(),
                active: None,
            })
            .label("Contacts")
            .build(),
    )?;
    let files: TableContent<String, &'static str> = markup(|table| {
        let name = TableColumnProps::props()
            .key("name")
            .label("Name")
            .sortable(true)
            .resizable(true)
            .build();
        MarkupCall::call(table, name, table_column)?;
        let size = TableColumnProps::props()
            .key("size")
            .label("Size")
            .fixed(80.0)
            .align(Align::End)
            .sortable(true)
            .resizable(true)
            .build();
        MarkupCall::call(table, size, table_column)?;
        MarkupEach::each(
            table,
            || (0..40).collect::<Vec<usize>>(),
            |i| format!("f{i}"),
            |rows, i| {
                let i = i.peek();
                let cells = markup(move |cells| {
                    let name = CellProps::props()
                        .column("name")
                        .text(format!("file_{i}.rs"))
                        .build();
                    MarkupCall::call(cells, name, cell)?;
                    let size = CellProps::props()
                        .column("size")
                        .text(format!("{}", i * 3))
                        .build();
                    MarkupCall::call(cells, size, cell)
                });
                MarkupCall::call(
                    rows,
                    TableRowProps::props().children(cells).build(),
                    table_row,
                )
            },
            0.0,
        )
    });
    let grid = table(
        TableProps::props()
            .children(files)
            .selection(telar::signal(Some("f2".to_string())))
            .label("Files")
            .build(),
    )?;
    let names: TableContent<String, &'static str> = markup(|table| {
        let name = TableColumnProps::props().key("name").label("Name").build();
        MarkupCall::call(table, name, table_column)
    });
    let downloads = table(
        TableProps::props()
            .children(names)
            .label("Downloads")
            .build(),
    )?;
    Ok(vec![
        box_item(Container::new(
            LayoutStyle::new().flex_column().height(176.0),
            vec![list],
        )?),
        box_item(Container::new(
            LayoutStyle::new().flex_column().height(200.0),
            vec![grid],
        )?),
        box_item(Container::new(
            LayoutStyle::new().flex_column().height(96.0),
            vec![downloads],
        )?),
    ])
}

/// A picture reaches the document named by its words, and one that only decorates is hidden from a reader.
#[wasm_bindgen_test]
fn a_picture_is_named_and_a_decoration_is_hidden() {
    focus::clear();
    let host = render();
    assert!(
        host.query_selector(r#"[role="img"][aria-label="A blue gradient"]"#)
            .expect("a valid selector")
            .is_some(),
        "the picture is an image named by its words"
    );
    let hidden = host
        .query_selector_all(r#"[role="img"]:not([aria-label])"#)
        .expect("a valid selector");
    for i in 0..hidden.length() {
        let picture: web_sys::Element = hidden
            .item(i)
            .expect("a node")
            .dyn_into()
            .expect("an element");
        let hidden_above = std::iter::successors(Some(picture), |node| node.parent_element())
            .any(|node| node.get_attribute("aria-hidden").as_deref() == Some("true"));
        assert!(hidden_above, "an unnamed picture is hidden from a reader");
    }
}

/// A link out of the application says so in its name, and is written as a link a page cannot reach back from.
#[wasm_bindgen_test]
fn a_link_out_of_the_application_says_where_it_goes() {
    focus::clear();
    let host = render();
    let out = host
        .query_selector(r#"a[aria-label="Sponsor (external link)"]"#)
        .expect("a valid selector")
        .expect("the external link is in the document");
    assert_eq!(
        out.get_attribute("href").as_deref(),
        Some("https://example.com/sponsor")
    );
    assert_eq!(out.get_attribute("rel").as_deref(), Some("noopener"));
    let current = host
        .query_selector(r#"a[aria-current]"#)
        .expect("a valid selector")
        .expect("the current link says so");
    assert_eq!(
        current.get_attribute("aria-current").as_deref(),
        Some("page")
    );
}

/// The text area and the text input for a query are named, and the clear button of the one for a query is named for a reader to find and no Tab stop, since Escape in the input clears it from the keyboard.
#[wasm_bindgen_test]
async fn a_text_area_and_a_query_input_are_named_and_add_no_violations() {
    focus::clear();
    let host = render();
    assert!(
        host.query_selector(r#"[role="textbox"][aria-label="Notes"]"#)
            .expect("a valid selector")
            .is_some()
    );
    let clear = host
        .query_selector(r#"button[aria-label="Clear"]"#)
        .expect("a valid selector")
        .expect("a query brings a clear button");
    assert_eq!(
        clear.get_attribute("tabindex").as_deref(),
        Some("-1"),
        "a part of the input, no Tab stop of its own"
    );
    focus::request(
        focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::MultilineTextInput)
            .expect("a text area")
            .id,
    );
    let host = render();
    assert_clean(&host, "with the text area focused").await;
    focus::clear();
}

/// A focused list points a reader at the option its cursor is on, inside itself.
#[wasm_bindgen_test]
async fn a_focused_list_points_a_reader_at_its_cursor_option() {
    mount();
    let list = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::ListBox)
        .find(|exposed| {
            render();
            element_of(exposed.node)
                .get_attribute("aria-label")
                .as_deref()
                == Some("Contacts")
        })
        .expect("the contacts list is on the page");
    focus::request(list.id);
    key(telar::NamedKey::ArrowDown);
    let host = render();
    let contacts = element_of(list.node);
    assert_eq!(
        contacts.get_attribute("aria-multiselectable").as_deref(),
        Some("true"),
        "the list takes several rows"
    );
    let chosen = contacts
        .query_selector(r#"[role="option"][aria-posinset="2"]"#)
        .expect("a valid selector")
        .expect("the chosen option is built");
    assert_eq!(
        chosen.get_attribute("aria-selected").as_deref(),
        Some("true")
    );
    let id = contacts
        .get_attribute("aria-activedescendant")
        .expect("the focused list points at its cursor");
    let option = document()
        .get_element_by_id(&id)
        .unwrap_or_else(|| panic!("`{id}` names an element"));
    assert!(contacts.contains(Some(option.as_ref())));
    assert_eq!(option.get_attribute("role").as_deref(), Some("option"));
    assert_eq!(
        option.get_attribute("aria-selected").as_deref(),
        Some("false")
    );
    assert_eq!(option.get_attribute("aria-posinset").as_deref(), Some("3"));
    assert_eq!(option.get_attribute("aria-setsize").as_deref(), Some("40"));
    assert_eq!(
        option.get_attribute("aria-level"),
        None,
        "an option has no level"
    );
    assert_clean(&host, "with the list focused").await;
    focus::clear();
}

/// A focused table points a reader at the cell its cursor is on, the header of the column it is sorted by says which way, and the chosen row says it is chosen.
#[wasm_bindgen_test]
async fn a_focused_grid_points_a_reader_at_its_cursor_cell() {
    focus::request(focusable(Role::Grid).id);
    let host = render();
    let cell = pointed_at(&host, "grid");
    assert_eq!(cell.get_attribute("role").as_deref(), Some("gridcell"));
    let row = cell
        .closest(r#"[role="row"]"#)
        .expect("a valid selector")
        .expect("a cell sits in a row");
    assert_eq!(row.get_attribute("aria-selected").as_deref(), Some("true"));
    assert_eq!(row.get_attribute("aria-rowindex").as_deref(), Some("4"));
    assert_eq!(
        row.get_attribute("aria-level"),
        None,
        "a grid's row has no level"
    );
    let grid = row
        .closest(r#"[role="grid"]"#)
        .expect("a valid selector")
        .expect("a row sits in a grid");
    assert_eq!(grid.get_attribute("aria-rowcount").as_deref(), Some("41"));
    assert_eq!(
        grid.get_attribute("aria-multiselectable"),
        None,
        "a table of one choice does not say it takes several"
    );
    let header = grid
        .query_selector(r#"[role="row"]"#)
        .expect("a valid selector")
        .expect("the header is the first row");
    assert_eq!(header.get_attribute("aria-rowindex").as_deref(), Some("1"));

    for _ in 0..3 {
        key(telar::NamedKey::ArrowUp);
    }
    key(telar::NamedKey::Enter);
    let host = render();
    let header = pointed_at(&host, "grid");
    assert_eq!(
        header.get_attribute("role").as_deref(),
        Some("columnheader")
    );
    assert_eq!(
        header.get_attribute("aria-sort").as_deref(),
        Some("ascending")
    );
    assert_eq!(
        host.query_selector_all("[aria-sort]")
            .expect("a valid selector")
            .length(),
        1,
        "only the column the rows are sorted by says so"
    );
    assert_clean(&host, "with the table focused and sorted").await;
    focus::clear();
}

/// Each resizable column's header holds a named separator that reads the column's width and its narrowest, and the header is named by its column alone.
#[wasm_bindgen_test]
async fn a_grid_s_resizable_columns_hold_named_separators() {
    focus::clear();
    let host = render();
    let separator = host
        .query_selector(
            r#"[role="columnheader"] [role="separator"][aria-label="Resize Size column"]"#,
        )
        .expect("a valid selector")
        .expect("the size column's header holds its separator");
    assert_eq!(
        separator.get_attribute("aria-orientation").as_deref(),
        Some("vertical")
    );
    assert_eq!(
        separator.get_attribute("aria-valuenow").as_deref(),
        Some("80")
    );
    assert_eq!(
        separator.get_attribute("aria-valuemin").as_deref(),
        Some("48")
    );
    assert_eq!(separator.get_attribute("aria-valuemax"), None);
    assert_eq!(separator.get_attribute("tabindex").as_deref(), Some("0"));
    let header = separator
        .closest(r#"[role="columnheader"]"#)
        .expect("a valid selector")
        .expect("inside its header");
    assert_eq!(header.get_attribute("aria-label").as_deref(), Some("Size"));
    focus::request(
        focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::Splitter)
            .expect("a separator to focus")
            .id,
    );
    let host = render();
    assert_clean(&host, "with a column's separator focused").await;
    focus::clear();
}

/// A table with no rows, read rather than walked, keeps its header, and says so in a status beside the table rather than inside it.
#[wasm_bindgen_test]
async fn an_empty_table_says_so_in_a_status_beside_it() {
    focus::clear();
    let host = render();
    let table = host
        .query_selector(r#"[role="table"][aria-label="Downloads"]"#)
        .expect("a valid selector")
        .expect("the empty table is in the document");
    assert_eq!(table.get_attribute("aria-rowcount").as_deref(), Some("1"));
    let statuses = host
        .query_selector_all(r#"[role="status"]"#)
        .expect("a valid selector");
    let status = (0..statuses.length())
        .filter_map(|i| statuses.item(i)?.dyn_into::<web_sys::Element>().ok())
        .find(|status| {
            status
                .text_content()
                .unwrap_or_default()
                .contains("Nothing to show")
        })
        .expect("the empty table says so in a status");
    assert!(
        status
            .closest(r#"[role="table"]"#)
            .expect("a valid selector")
            .is_none(),
        "the message is no part of the table"
    );
    assert_clean(&host, "with an empty table").await;
}

fn labeled_code(code: String, label: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(placed(
        telar_components::code_view(
            telar_components::CodeViewProps::props()
                .code(code)
                .copyable(false)
                .label(Reactive::of(move || label.to_string()))
                .build(),
        )?,
        |style| style.max_height(100.0),
    ))
}

/// A labeled code block is named by its label and still holds its code where a reader finds it, whether it fits or scrolls.
#[wasm_bindgen_test]
async fn a_labeled_code_block_keeps_its_code_readable() {
    mount();
    let column = Container::new(
        LayoutStyle::new().flex_column().width(WIDTH),
        vec![
            labeled_code("let short = 1;".to_string(), "Short snippet").expect("the block builds"),
            labeled_code("let tall = 1;\n".repeat(40), "Tall snippet").expect("the block builds"),
        ],
    )
    .expect("the column builds");
    let mut tree = ComponentList::new(WindowRoot::new(box_item(column)));
    tree.on_event(&Event::WindowResized {
        width: WIDTH as u32,
        height: HEIGHT as u32,
    });
    for _ in 0..3 {
        telar::relayout_if_dirty();
        let _ = tree.commands();
    }
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    renderer
        .render_frame(&tree.commands(), None)
        .expect("the frame reconciled");

    for (label, code) in [
        ("Short snippet", "let short = 1;"),
        ("Tall snippet", "let tall = 1;"),
    ] {
        let block = host
            .query_selector(&format!(r#"section[aria-label="{label}"]"#))
            .expect("a valid selector")
            .unwrap_or_else(|| {
                panic!(
                    "the block named {label} is a section: {}",
                    host.inner_html()
                )
            });
        assert!(
            block.text_content().unwrap_or_default().contains(code),
            "{label} holds its code"
        );
        let hidden = block
            .query_selector_all("[aria-hidden]")
            .expect("a valid selector");
        assert!(
            (0..hidden.length())
                .filter_map(|i| hidden.item(i))
                .all(|hidden| !hidden.text_content().unwrap_or_default().contains(code)),
            "the code under {label} is not hidden from readers: {}",
            block.inner_html()
        );
        assert!(
            block
                .query_selector("[data-telar-spoken]")
                .ok()
                .flatten()
                .is_none()
        );
    }
    assert_clean(&host, "around labeled code blocks").await;
    drop(renderer);
    host.remove();
}

/// The button a menu drops from: a ghost button called `label`.
fn menu_trigger(label: &'static str) -> Children {
    Children::one(move || {
        button(
            ButtonProps::props()
                .label(label)
                .variant(Variant::Ghost)
                .build(),
        )
    })
}
