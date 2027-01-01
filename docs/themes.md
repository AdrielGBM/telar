# Themes for part of a tree

`set_theme` installs the theme every `$theme` read resolves by default. A subtree can have a theme of its own:

```rsx
col theme:(AppTheme::for_act(Act::Web, $scheme)) fill:$theme.background
    text "ACTO I" color:$theme.ink_display
    box fill:$theme.accent
```

`theme:` works on any built-in tag and provides the theme to that box and everything under it, however many
children it has, an overlay or a layer fixed over the page declared inside it included, though either is
drawn over the page; the box's own `$theme` reads resolve it too. The value is a theme, or a `ScopedTheme` the
caller keeps to switch the subtree later. A value worked out rather than named is followed: when what it read changes the
theme is swapped in place and only the readers under it run again. The global `set_theme` does not reach the
subtree.

`$scheme` is the scheme the app is in, read the way `$theme` is: it is `use_resolved_scheme()` as a built-in
name, so a component needs no `let scheme = memo(use_resolved_scheme);` and reads follow a change of the system's
scheme or of `set_scheme_preference`. Its value is a `ColorScheme`, so `$scheme == ColorScheme::Dark` works in any
expression, and inside a closure it is the handle: `|| log($scheme.get())`. A `let scheme` in `[logic]` takes the
name over, and then `$scheme` is that binding, with no built-in injected; rename it to use both. The built-in is
`ResolvedScheme`, a zero-sized `Copy` handle with a `get()`, and it is the same on every target because the
scheme itself is.

In Rust:

| Item | What it is |
| --- | --- |
| `provide_theme(theme, \|\| build)` | Builds `build` with `theme` in force. Adds no layout node. |
| `ScopedTheme::new(theme)`, `.set(theme)` | A theme for one subtree, switchable in place. |
| `follow_theme(\|\| theme)` | A `ScopedTheme` that follows what the closure reads, which is what `theme:` with a worked-out value builds. The closure yields a theme, or a `ScopedTheme` it then follows as that changes. |
| `nearest_theme()` | The theme provided at or above the current owner, if any. |

Every target resolves themes the same way: they are reactive state, read where a style is built.

A plugin's own tokens, the fields a theme marks `#[theme(extension)]` (see [plugins](plugins.md#plugin-specific-tokens)),
belong to the theme that carries them: under a subtree's theme a plugin reads that theme's value, or its own
default when that theme supplies none, never the value of a theme further out.

## Components and their children

A component's `theme:` reaches what a call site nests inside it. The `children props.children` placeholder builds that prop where
it stands, under the node it is placed in, so those children draw in the theme in force there, exactly as a child
written inline would:

<!-- rsx
[logic]
#[derive(Clone)]
struct Context {
    progress: f32,
    calm: bool,
}
pub struct Props {
    #[props(default)]
    pub children: Children,
}
let act = Act::Web;
let progress = 0.0;
let calm = false;
-->
```rsx
[logic]
let palette = follow_theme(move || AppTheme::for_act(act, use_resolved_scheme()));
let ctx = Context { progress, calm };

[view]
col theme:(palette) fill:$theme.background
    col sticky
        children props.children in:ctx
```

The same holds for every scope around the placeholder: a context an owner above provides, a locale, and the value
`in:` hands the children, which stay readable through `use_context` when the children draw or handle an event later,
not only while they are built. Each `children` placement builds its own copy, so a placeholder inside a reactive
`if`/`for` builds its children again whenever the branch is rebuilt.

The value `in:` hands is a context: its type implements `Context`. A `struct Context` declared in `[logic]` that is `Clone` is one
without saying so, and a Rust type derives it, `#[derive(Clone, telar::Context)]`.

In Rust, `Children::build()` and `Children::build_with(context)` build a `Children` prop under the current owner,
and a named one such as `header` is built the same way. A component written in Rust that wants its children inside a
scope builds them inside it.

A context that says which group a box belongs to, rather than what it is drawn or run with, is a membership: a
toolbar, a row of joined controls. Its type derives `Membership` instead of `Context`, the group builds its children
with `Children::build_with_membership(value)` (`member_of:` in a view), and a member reads it with
`use_membership::<T>()`. It reaches everything the group builds except content drawn apart from where it is
declared: every `Overlay` constructor, and `FixedLayer::new`, takes its content as a builder and runs it where no
membership is in force, so a menu, a popover, a dialog or a tooltip opened from a toolbar button, and a `layer`
declared inside a toolbar, hold controls that are not members of that toolbar, while the theme, the locale and every
ordinary context still reach them. A membership shadows an enclosing one of the same type and leaves the others in
force.

A service is the third kind: its type derives `Service`, an owner provides it with `provide(value)` to everything
built under it, and what is built there reads it with `use_service::<T>()`. A type is one kind only, so a value handed
to or read by the way of another kind does not compile: a membership handed to `build_with`, `in:` or `use_context`,
a context handed to `member_of:`, `use_membership` or `use_service`, a service read with `use_context`.

Every target behaves the same: children are built when the tree is, before any backend sees it.

## Roles

`ThemeTokens` has two layers. The primitives (`radius`, `radius_sm/md/lg`, `spacing`, `spacing_sm/md/lg/xl`,
`icon_size`) are the numbers a theme moves to restyle everything. The roles say what a value is for, and each
defaults to a primitive or a convention, so a theme that names none of them still moves them through its base:

| Role | For | Default |
| --- | --- | --- |
| `radius_control` | buttons, fields, select triggers, tabs, number inputs | `radius` |
| `radius_surface` | popups and menus, tooltips, toasts, context menus, code blocks | `radius × 1.5` |
| `radius_dialog` | dialogs, the command menu, drawers | `radius × 3` |
| `radius_item` | rows, options and items inside a surface; key caps and tags | `radius_sm` |
| `border_width`, `border_width_strong` | a hairline; a frame that is the control's shape | `1`, `1.5` |
| `control_border` | the boundary that tells a control from the page: a field's frame, an unchecked checkbox, an unselected radio, an off switch's track, a select's trigger, an unpressed toggle button or filter | the first step from `surface` toward `muted` that stands 3:1 from `surface` and from `surface_alt`, `highlight_low` and `highlight_med` over it, the grounds of a field in a hovered or selected row |
| `focus_ring`, `focus_ring_invalid`, `focus_ring_inner`, `focus_ring_width`, `focus_ring_offset` | the keyboard's ring and a list's cursor: its outer band, that band on a control whose value is wrong, the hairline inside it, the band's width (the hairline is half), how far inside the edge it stands | `ink`, `error`, `surface`, `2`, `0` |
| `scrollbar_width`, `scrollbar_inset`, `scrollbar_radius` | the lane a scroll area's bar runs in, along the right edge or, right to left, the left; how much narrower the thumb is than its lane; the corner of its thumb | `8`, `2`, fully rounded (`(width - inset) / 2`) |
| `scroll_fade` | how far in from its edge a scroll that fades its edges (`fade_edges`) fades its content where there is more past that edge | `spacing × 3` |
| `highlight_low/med/high` | the wash of hover, of selected or held open, of pressed | neutral washes |
| `inverse_surface`, `inverse_ink` | a tooltip's bubble and its text | `ink`, `surface` |
| `overlay` | the scrim behind a dialog, a drawer or a sheet | black at 50% |
| `loading_motion` | how a placeholder standing where content is still coming moves: `LoadingMotion::Pulse`, `Shimmer` or `Still` | `Pulse` |
| `loading_period`, `loading_fill`, `loading_highlight` | how long one pulse or one crossing of the shimmer takes; the placeholder's fill; the color it swells toward or the band that crosses it carries | `motion_long × 6`, `ink` at a tenth of its strength, a wash that reads over any surface, `highlight_high` |
| `breakpoint_narrow` | the surface width, in logical px, below which a popover, a color input's picker, a menu, a context menu, a submenu and a select's list open on a sheet from the bottom edge instead of beside their control, a hover card shows only when held and then on such a sheet, and a dialog told `narrow_form:DialogForm::Drawer` instead of centered, and a table whose columns say where they stand there is drawn as a list | `640` |
| `thumb` | a toggle's knob, a slider's thumb | `surface` in light, `ink` in dark |
| `selection` | the band behind text a person selected in a block marked `selectable`, and in a field that has no `tone` | `ink` at a quarter of its strength |
| `font_weight_strong` | titles, headings, matched runs | `600` |
| `font_family_mono` | code: a code block's lines and their numbers | `FontFamily::Monospace`, the platform's |

The sheet those panels open on is a drawer's below: it takes the drawer's `DrawerTokens` (its corners, the lane of
its grab handle, the peek of the page left above it, its inset), the `overlay` scrim, and the drawer's motion; the
panel on it keeps its own fill, border and padding. A panel follows the surface's width while it is open: a window
resized across the breakpoint moves an open menu from beside its button onto a sheet, or back, with each submenu
open, keeping what it holds and the keyboard inside it. A combobox's list, typed into beside its field, and a
tooltip stay beside what they belong to at any width.

A placeholder is a box drawn with `skeleton:` (`StyledContainer::skeleton` in Rust), and the stand-in of an `image` whose
source is still loading is one, as is every `telar-components` `skeleton`. It takes `loading_fill` whatever its
own fill and moves as `loading_motion` says; a text drawn with `shimmer:` moves the same way in its own ink, pulsing
lighter and back or crossed by the band of it lightened. Every one on a surface moves in step. All are held still
while the person asked for less motion, and a `Still` theme holds them still everywhere. A caller paints a placeholder
through its `style`, which shapes its corners and frame; it takes no color of its own.

A pill (a radio, a toggle's track, a progress bar) is fully rounded at whatever size it is laid out, which no
number can say, so it is not a role: a component rounds it with `metrics::pill(rect)`. The focus ring's offset
is measured inward: `0` draws the ring on the box's edge in place of its border, more keeps the border and leaves
a gap. On a control whose value is wrong the band is in `focus_ring_invalid`, since a ring on the edge covers the frame
that says so; a theme that wants one ring everywhere answers its `focus_ring`. The ring is two bands because no one color stands out from every fill and every surface: the band in
`focus_ring` fades into a dark fill, where the `focus_ring_inner` hairline between it and the
fill shows, and on the surface around a control the band shows. A theme that moves either color keeps the two
apart. A `[telar] library`'s `$theme` reads every role like any other token.

## High contrast

Where the person asked for more contrast (`use_high_contrast()` is `Some(true)`: the system's preference, the
app's override or a surface's own, see [system preferences](system-preferences.md#choosing-high-contrast)),
`use_theme_tokens()` answers a high-contrast set derived from the theme in force, so a theme needs no second
variant for it and every catalog component follows:

| Tokens | Under high contrast |
| --- | --- |
| `ink`, `muted`, `primary`, `success`, `warning`, `info`, `error` | the theme's color, or the first step from it toward black or white that stands 7:1 from `surface` and from `surface_alt` |
| `on_primary`, `on_error`, `inverse_ink` | the same, 7:1 from the color they are drawn on |
| `control_border`, `focus_ring`, `focus_ring_invalid` | 4.5:1 from what they sit on |
| `border` | 3:1 from the surfaces |
| `surface`, `surface_alt`, `inverse_surface`, `focus_ring_inner` | opaque, a translucent one laid over `surface` |
| `focus_ring_width` | half as wide again |

A color that already stands far enough apart stays the theme's own, and every other token (metrics, washes, a
plugin's own tokens) is the theme's answer. The set is derived on the `ThemeTokens` view: `use_theme::<AppTheme>()`
and an application's `$theme.field` read the theme as it was written, so an application that draws in its own
fields and should follow high contrast reads the tokens instead, or registers a variant of its own and picks it
under `use_high_contrast()`.

### The contrast table

`contrast_shortfalls(theme)` checks a theme on every pair the catalog draws one color token on another, by what it
draws it as: text, held to 4.5:1 and to 7:1 under high contrast, or a control's boundary, held to 3:1 and to 4.5:1.
`surface_alt` is judged laid over `surface`. It reads the theme as it is and as its high-contrast set, in the mode
in force where it is called, so an application tests its theme once per mode:

```rust
#[test]
fn both_variants_read_well() {
    let [light, dark] = register_modes();
    for (mode, theme) in [(light, AppTheme::light()), (dark, AppTheme::dark())] {
        set_mode(&mode);
        let shortfalls = contrast_shortfalls(theme);
        assert!(shortfalls.is_empty(), "{mode}: {shortfalls:?}");
    }
}
```

theme-core holds the defaults to it, and the catalog's and the scaffolded app's themes are tested against it in
both modes.

## The reader's text size

A theme sets the document's text at `ThemeTokens::root`; the reader's text scale (`use_text_scale()`, see
[system preferences](system-preferences.md#what-follows-them)) multiplies it and every other size the text
cascade resolves, so a theme designs its type at a scale of 1 and needs no token for the setting. What a
component sizes from the text around it, a `measure` width or a caption, grows with it.

## A component's size

A catalog component with metrics of its own — a control, a `tag`, a field — takes `size`, a
`telar::ControlSize`: `small`, `regular` (the default) or `large`. It scales every length the component
derives from the theme and steps its text, and it is decided where the component is written:

```rsx
row gap:8
    button label:"Save" size:large
    button label:"Cancel"
```

Nothing inherits a size. A box, a theme or a surface has none to hand down, and a control inside another, such as a
`button` in a `tag`'s `action`, is sized where it is written, so a form of `large` controls beside a toolbar of
`regular` ones is each control saying so. A piece of one group, a `toggle_item` in its `toggle_group` or an `avatar` in
its `avatar_group`, is drawn at its group's size and takes none of its own. A text-like component (`heading`, `text`)
takes no `size`: its size is its text's.

Whoever places a component still sizes its box, and an `avatar` draws itself to it: `avatar width:96` is a disc 96 px
across, for a profile or a lock screen, its corner, initials, icon and indicator grown with it.

## Drawing like the catalog

`telar_components::metrics` is what the catalog draws from, public for an application's own controls:
`control_height`, `control_width`, `control_pad_x`, `row_height`, `panel_pad`, `popup_offset`, `gap_xs/sm/md/lg/xl`, `spacing`, `icon_size`,
`icon_pad`, `measure`, the radius roles and `pill`, `border_width(_strong)`, `focus_ring`, `hover_wash`/`held_wash`/
`pressed_wash`, `hovered_fill`/`pressed_fill`, `thumb_on`, `strong_weight`, `heading_scale`, `control_text`, `ink_on`,
`readable_on` and `drawn_mark`, which draws a `telar_components::Mark`. Each length takes the `ControlSize` it is for, and the heights and `measure` are in whole pixels. `focus_ring` is the
theme's `FocusRing`, which a control of an application's own draws on the item its keyboard cursor rests on with
`StyledContainer::keyboard_cursor` (`keyboard_cursor:` in a view), the way a list, a tree and a toolbar do; a list or a tree that scrolls wears the
same ring itself with `LayoutScrollArea::focus_ring` while it has no row for the cursor to rest on. A control of an
application's own draws its boundary at rest in the theme's `control_border`. Every single-line control is
`control_height` tall and centers its line in it, so a button, a field, a select, a tab and a number input stand level
in one row, and a control that shows an icon alone is `control_width` across, which is the same length everywhere but in
[a terminal](targets.md#terminal), where a control is one row; every row of a list, a menu, a select, a tree or a context menu is `row_height` tall; and a panel that drops
from a control — a menu's, a select's — stands `popup_offset` away from it, on whichever side it opens.

The rules every catalog component follows, and a control of an application's own should too:

| Rule | What it says |
| --- | --- |
| Widths | A box not sized by what it holds — a field, a slider, a trigger and its list, a tooltip, a dialog, a notice — defaults to `measure(ems)`: `ems` of the document's text at the component's size, so it keeps as many characters to a line at any text size. A token width wins, at the regular size and scaled with the component's. |
| Frames | A frame that is the control's shape — a checkbox's box, a radio's ring, an off switch's track, an outline button or a thumb — is `border_width_strong`; the frame of a field — a text input's, a number input's, a select's — is `border_width`. Whatever tells a control from the page while it is at rest — a field's frame, an unchecked box, an unselected radio or filter, an off switch, an unpressed toggle button — is drawn in `control_border`, which WCAG holds to 3:1, and a selection control takes its own color once it is on. A decorative hairline — a chip, a key cap, a panel's edge, a divider — is `border_width` in `border`, which nothing has to be seen through and may stay faint. |
| Thumbs | A knob, a thumb or the ring round one is `thumb_on(fill)` over what it sits on: the theme's `thumb` wherever that stands out from the fill at 3:1, else the ink that reads on it. A toggle's knob, a slider's thumb, a handle and a color picker's thumbs all take it. |
| Washes | A pointer resting on a control or a row lays `hover_wash` over it, the selected row or a control held open `held_wash`, a press `pressed_wash`. A filled control cannot take a wash over its own fill, so it darkens instead: `hovered_fill`, `pressed_fill`. A soft surface is its color at a wash's strength. |
| Marks | A caret, a disclosure, a sort, a close, a tick, a magnifying glass, an external link's arrow or a window control is a `mark`, an icon sized from `icon_size`, never a text glyph a face may not carry. A theme may draw any of them as an icon or a drawing of its own instead (see [marks](#a-components-marks)). |

## A component's own tokens

A knob worth changing on one component and not on the rest is that component's `XTokens`, supplied by the
application's theme as a `#[theme(extension)]` field. Each field is an `Option`, and `None` follows the role named
beside it, resolved when the component paints, so a theme that moves `radius_control` still moves every button
it gave no radius of its own:

```rust
#[derive(Clone, ThemeTokens)]
pub struct AppTheme {
    // …
    #[theme(extension)]
    pub buttons: ButtonTokens,
}

let theme = AppTheme { buttons: ButtonTokens { radius: Some(999.0), ..Default::default() }, /* … */ };
```

A component's tokens are a struct deriving `telar::ComponentTokens`, which writes `XTokens::current()` (the tokens of the theme in force) and a getter for each field that declares its fallback:

```rust
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TagTokens {
    /// Corner radius. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
    /// Space between the edge and the label at the regular size. `None` is `gap_md`.
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
}
```

`or = f` makes `radius(&self) -> f32`: the field's value, or `f()` when it is `None`. Adding `scaled` makes `pad_x(&self, size: ControlSize) -> f32`: a set value times `size.scale()`, or `f(size)`. `f` is a path or a closure (`or = |size| shared::icon_size(size) + shared::gap_sm(size), scaled`). A getter carries its field's doc comment. A token with logic of its own (a width measured in ems, a row height rounded to whole pixels) has no attribute and a hand-written method beside the derive's.

A component reads its tokens with `XTokens::current()` inside the closure that builds its style, and resolves each
through the getter of the same name. Every length is at the regular size, and a getter that resolves one takes the
component's `ControlSize` and scales it to that.

A `.rsx` view reads them once in `[logic]` instead of repeating `XTokens::current()` on every attribute. `current()` subscribes its caller, so a memo of it re-runs on a theme switch or a mode change, and `$tokens` reads that memo the way it reads any other:

```rust
[logic]
let tokens = memo(TagTokens::current);

[view]
box radius:$tokens.radius() { … }
```
 Each field and what `None` falls back to (roles in `code`, `metrics` helpers by name):

| Tokens | Fields → fallback |
| --- | --- |
| `AccordionTokens` | `pad_x` → `control_pad_x`; `radius` → `radius_control` |
| `AvatarTokens` | an `avatar`'s and an `avatar_group`'s: `radius` (an avatar's, and a group's count) → round; `ring` (round each avatar of a group, and round an indicator) → `border_width_strong`; `overlap` (how far each avatar of a group lies over the one before it) → `gap_md`; `name_hues` (an avatar with no picture filled with a hue worked out from its label, rather than `muted`) → on; `stand_in_delay` (how long a picture still loading is waited for before the initials stand in) → 600 ms |
| `BubbleTokens` | a `bubble`'s and a `bubble_group`'s: `radius` → `radius_surface`; `joined_radius` (the corners on a bubble's own side where it meets the one before or after it in a group) → `radius_item`; `pad_x` → `gap_lg` and `pad_y` → `gap_sm`, both scaled with its size (its reactions are set in by `pad_x` and lie over its edge by `pad_y`); `max_share` (the share of the width it is placed in that it grows to at most) → three quarters; `group_gap` (between the bubbles of a group) → `gap_xs`; `border_width` → `border_width` |
| `ButtonTokens` | `radius` → `radius_control`; `pad_x` → `control_pad_x`; `border_width` → `border_width_strong`; `label_weight` → the weight of the text around it |
| `CardTokens` | `radius` → `radius_surface`; `pad` (a card's own `pad` wins) → `gap_lg` (none on a `ghost` card, unless it is pressed as a whole); `border_width` → `border_width`. A `control_card` is drawn from them too, its frame at `border_width_strong` while its control is chosen |
| `CheckboxTokens` | `size` → `icon_size`; `radius` → `radius_item`; `border_width` → `border_width_strong` |
| `CodeInputTokens` | its cells are framed as a text input is (`TextInputTokens`): `text_scale` (a character in its cell, times the input's text) → `1.25` |
| `CodeViewTokens` | `radius` → `radius_surface`; `pad` → `gap_md`; `text_scale` (the code, times the text around it) → `0.92`; and a color for each `TokenKind`, by its name in lower case (`type_name` for `Type`): `function`, `variable`, `emphasis` and `strong` → `ink`; `punctuation` → `muted`; the rest → a hue of the mode in force; and the sixteen colors a terminal names, `terminal_black` to `terminal_white` and `terminal_bright_black` to `terminal_bright_white` → a color of the mode in force |
| `CopyTokens` | every control that copies words to the clipboard: `code_view`'s Copy, the devtools failure panel's, and a plugin's own. `feedback` (how long it says it has copied, by its label and its tick, before it goes back) → 1.5 s |
| `ColorPickerTokens` | `width` → `measure(16)`; `radius` → `radius_control`; `ring` → `border_width_strong` |
| `CommandMenuTokens` | `width` → `measure(40)`; `radius` → `radius_dialog`; `inset_top` → six `gap_xl`; its rows are a menu's, drawn with `MenuTokens` |
| `TableTokens` | `row_height` (the header's too) → `row_height`; `pad_x` → `gap_md`; `radius` (a row's wash and the cursor's ring) → `radius_item` |
| `DialogTokens` | `radius` → `radius_dialog`; `pad` → `gap_xl`; `min_width` → `measure(24)`; `max_width` → `measure(32)`; `title_scale` (a dialog's title and a drawer's, times its text) → a `heading`'s of its level |
| `DrawerTokens` | `radius` → `radius_dialog`; `pad` → `gap_xl`; `extent` (its width at the start or the end; above or below it is as tall as what it holds; at a snap point that is a share of the window, it is laid out at that share) → `measure(20)`; `peek` (the page left in view past its far edge) → `measure(4)`; `inset` (space off the window's edges, floating it rounded on every corner) → none; `handle` (the bar of the grab handle on its open edge) → `muted` |
| `EmptyStateTokens` | `radius` (an `outline`, `soft` or `solid` one) → `radius_surface`; `pad` → `gap_xl`; `measure` (the widest its description runs) → `measure(28)`; its icon's tile is a control's height square, as a `card`'s |
| `FieldTokens` | what a `field`, a `field_group` and a `step` say under what they hold: `error_mark_hidden` (no mark before each error) → `false` |
| `HandleTokens` | `size` → a slider's thumb less `gap_sm`; `ring` → `border_width_strong` |
| `HeadingTokens` | how large a title of each level is, times the text around it, in a `heading`, a `card`, a `dialog`, a group's legend and `telar_markdown`: `one` → `2`; `two` → `1.5`; `three` → `1.25`; `four` → `1`; `five` → `0.875`; `six` → `0.75` |
| `HoverCardTokens` | `radius` → `radius_surface`; `pad` → `gap_lg`; `offset` (from its trigger) → `popup_offset`; `max_width` (the widest it gets beside its trigger before what it holds wraps; on a sheet it takes the sheet's width) → `measure(20)` |
| `HoverTokens` | every hover that opens or lights something: a `tooltip`'s hint, a `hover_card`, a menu's submenu, the rule of a resize handle and of a `split_pane`'s splitter, and a plugin's own `HoverIntent`. `open_delay` (how long the pointer rests on a hint's or a hover card's trigger before it opens; a `tooltip`'s or a `hover_card`'s own `open_delay` wins) → 500 ms; `close_delay` (how long it stays while the pointer, off its trigger, heads into what it opened, as long again each time it has drawn nearer) → 150 ms; `pass_on` (how long after the last hint, or the last hover card, on a surface goes the next shows the moment the pointer reaches it) → 300 ms; `light_delay` (how long the pointer rests on a resize handle or a splitter before its rule lights; a handle has no neighbors and waits every time) → 300 ms; `submenu_delay` (how long the pointer rests on a menu's branch before its submenu opens; the row takes the cursor at once, the menu being open already) → 100 ms; `panel_delay` (how long the pointer rests on a `navigation_menu`'s item before its panel opens; the menu's own `open_delay` wins) → 200 ms; `leave_delay` (how long a panel the pointer opened, a navigation menu's or a hover card, stays once the pointer has left it and its trigger for anywhere else) → 300 ms |
| `IconTokens` | of `telar_icons`, every `icon` that does not set its own: `stroke_width` (of every stroke, in the units the icon is drawn in, or in px where `stroke_in_pixels` says so) → the width each was drawn with; `stroke_in_pixels` (whether that width is kept at any size the icon is drawn at) → `false`, so a stroke grows with its icon. An icon drawn in filled shapes has no stroke and is drawn as it is |
| `ImageTokens` | `radius` (the picture and its placeholder; an image's own `radius` wins) → `radius_item` |
| `KbdTokens` | `radius` → `radius_item`; `border_width` → `border_width` |
| `LinkTokens` | `radius` (the wash under the pointer) → `radius_item` |
| `ListTokens` | the rows of a `list`, a `select`, a menu and the command menu, and the corner and padding of an `activity_item`: `row_height` → `row_height`; `radius` → `radius_item`; `pad_x` → `gap_md` |
| `MarkdownTokens` | of `telar_markdown`: `gap` (between two blocks) → `gap_lg`; `title_gap` (above a title, past that) → `gap_md`; `item_gap` (between the items of a tight list) → `gap_xs`; `quote_pad` (between a quote's bar and its words) → `gap_lg`; `quote_bar` → twice `border_width_strong`; and how large, times the text around each, `code_scale` (a code among words) → `0.9`, `notes_scale` (the footnotes) → `0.875`, `reference_scale` (the number that refers to one) → `0.75`, `address_scale` (the address after a link whose words read as another) → `0.85` |
| `MenuTokens` | a `menu`'s and a `context_menu`'s panels alike, and the rows of the `command_menu`: `radius` → `radius_surface`; `row_height` → `ListTokens::row_height`; `pad` → `panel_pad`; `width` (the least; a panel widens to its widest row) → `measure(13)`; `offset` → `popup_offset` |
| `NavigationMenuTokens` | `radius` (the panel) → `radius_surface`; `pad` (inside the panel) → `gap_lg`; `offset` (between the bar and the panel) → `popup_offset`; `line_width` (the line under the item whose panel shows) → `border_width_strong`; `slide` (how far what the panel holds travels in as the panel moves to another item) → `gap_xl` |
| `NoticeTokens` | every `notice` and every notice of a `toaster`: `radius` → `radius_surface`; `pad` → `gap_lg`; `stripe_width` (along the start edge of one in the accent or a color of the caller's) → twice `border_width_strong`; `title_scale` (its title, times its text) → `1`; `tile_hidden` (its icon alone, with no `TileTokens` tile under it) → `false`; `action_placement` (`ActionPlacement::Under` keeps its action under what it says) → `Beside`, at the end of the line while there is room |
| `NumberInputTokens` | `width` (where what holds it leaves the room) → `measure(12)`; its frame is a `text_input`'s |
| `PopoverTokens` | `radius` → `radius_surface`; `pad` → `gap_lg`; `offset` (from its trigger) → `popup_offset` |
| `ProgressTokens` | every `progress` and `meter`: `radius` → a pill; `width` (where what holds it leaves the room) → `measure(16)`; `height` → `gap_md` |
| `RadioTokens` | `size` → `icon_size`; `border_width` → `border_width_strong` |
| `ResizableTokens` | every handle that resizes: a `resizable`'s and a `resize_handle`'s, a `table`'s column splitters and a `window_frame`'s edges among them, and the colors of a `split_pane`'s splitter: `thickness` → `spacing`; `rule` (the rule an edge or a splitter draws at rest where it also divides) → `border`; `rule_width` (that rule's width, at rest and lit) → half of `gap_sm`; `active` (under the pointer or dragged) → `ink` |
| `SelectTokens` | its frame is a text input's (`TextInputTokens`): `width` → `measure(13)`, the least its list takes too; `offset` → `popup_offset` |
| `SidebarTokens` | a `sidebar`'s geometry, its colors being the theme's roles: `width` (until something resizes it) → `measure(16)`; `min_width` and `max_width` (what its rail resizes it between) → `measure(12)` and `measure(24)`; `drawer_width` (on a narrow surface) → `measure(18)`; `pad` → `gap_md`; `margin` (round a floating one, or the page beside an inset one) → `gap_md`; `radius` (of that card) → `radius_surface`; `breakpoint` (the narrowest surface it stands beside the page on) → `breakpoint_narrow` |
| `SliderTokens` | `width` → `measure(16)`; `track` → `spacing`; `thumb` → `icon_size`; `ring` → `border_width_strong` |
| `SplitPaneTokens` | `thickness` (the gap between the panes) → `gap_sm`; the rule drawn in it is a pill in `ResizableTokens`' colors and width |
| `TabsTokens` | `radius` (a segmented bar's tabs, its track rounded to match) → `radius_control`; `pad_x` → `control_pad_x`; `inset` (between a segmented track and its tabs) → `gap_xs`; `line_width` (the line under a line bar's chosen tab) → `border_width_strong` |
| `TagTokens` | `radius` → `radius_item` (a pill is `radius:full` in a class); `pad_x` → `gap_md`; `border_width` (an outline's frame, and an unselected filter's) → `border_width` |
| `TextInputTokens` | a `text_input`'s frame, of one line or several, and every `input_frame`'s, a `number_input`'s and a `select`'s included: `radius` → `radius_control`; `pad_x` → `control_pad_x`; `border_width` → `border_width`; `width` → `measure(21.5)` |
| `TileTokens` | the tile an icon stands on before a title, one for every component that draws one (`card`, `control_card`, `dialog` and `drawer`, `empty_state`, `notice` and each toast): `side` → `control_width` |
| `ToastTokens` | `width` → `measure(26)`; `close_always_shown` (rather than while the pointer or the keyboard is on the notice) → `false`; each notice is drawn from `NoticeTokens` |
| `SwitchTokens` | `knob` → `icon_size`; `inset` → `gap_xs`; `radius` → a pill. A menu row's switch draws the same track as tall as `icon_size`, its knob what the inset leaves |
| `TooltipTokens` | `radius` → `radius_surface`; `pad_x` → `gap_md`; `pad_y` → `gap_sm`; `max_width` → `measure(17)`; `text_scale` (its name line, times the text around it) → `0.85` |
| `TreeViewTokens` | `row_height` → `row_height`; `indent` → `gap_xl`; `radius` → `radius_item`; `pad_x` → `gap_md`; `inset` → `panel_pad` |

## A component's marks

The marks the catalog draws — a check, a dash, the chevrons of a select, a menu, an accordion or a tree, a close, a
magnifying glass, an external link's arrow, the window controls, a spinner's arc, the sign before a notice of
each tone — are icons of the [Lucide](https://lucide.dev) set, baked with the catalog. A theme draws any of them as an
icon or a drawing of its own instead with `telar_components::MarkTokens`, a map from the closed set of
`telar_components::Mark` to what stands for each, supplied as a `#[theme(extension)]` field. Every component showing a
mark it maps changes together, and every mark it leaves out stays the catalog's:

```rust
use telar_components::{Mark, MarkTokens};

#[derive(Clone, ThemeTokens)]
pub struct AppTheme {
    // …
    #[theme(extension)]
    pub marks: MarkTokens,
}

let marks = MarkTokens::from([
    (Mark::Check, telar::icon!("app:tick")),
    (Mark::ChevronDown, telar::icon!("app:caret")),
    (Mark::Close, telar::icon!("app:cross")),
]);
```

A mark is mapped to anything a control takes as its `icon`, an `IconContent`: an icon, another of the catalog's marks,
or content of the application's own, for drawings that change as it runs, such as ones its user edits:

```rust
let marks = MarkTokens::from([
    (Mark::Close, telar::icon!("app:cross").into()),
    (Mark::Retry, Mark::Arc.into()),
    (Mark::Check, IconContent::drawn(Children::one(move || pixels(tick)))),
]);
```

- **Baked with the theme.** Name each icon with `telar::icon!`: `cargo telar bake` finds it in the theme's Rust and
  bakes it through the crate's `[telar.icons]`, so an id it cannot resolve is a compile error on the literal. An
  id handed over any other way is left to a runtime source, and the mark stays the catalog's until one answers for it.
- **In the mark's place.** Whatever stands for a mark stands where the catalog's own would, centered in the same square,
  so mapping a mark moves nothing around it. An icon is inked as the mark is, a silhouette in the color the component
  works out for it: a checkbox's check reads on its fill.
- **Drawn as it runs.** Content is built wherever the mark stands and follows what it reads, a signal of the pixels a
  person paints included. The mark's ink is the ink of the text around it (`$text.ink`), for content that is to be inked
  as the mark is, and `width:100% height:100%` fills its square, at whatever size the control draws it. It takes no
  press, and it draws no mark mapped to itself.
- **Left to right.** Name an icon, and draw content, as it reads left to right. `ChevronForward`, `ChevronBack`,
  `External`, `PanelStart` and `PanelEnd` point along the line and are shown mirrored in a right-to-left region.
- **Still a mark.** A spinner turns whatever its arc maps to, and a reader hears no more of it than of a mark: the
  control it sits in has the name.

A mark's strokes, the catalog's own or an icon's, are drawn a whole number of the surface's pixels wide, and where they
run level or upright they rest on those pixels, so a mark is as sharp on a display at a scale of 1 as at 2. How wide is
what the icon's own weight comes to at the size it is drawn, or what `IconTokens` says for every icon, rounded, and never
less than a pixel. An icon placed with the `icon` tag is drawn at exactly its size and weight instead.

One control draws the mark that says it opens something as something else, or draws none, through its `open_mark` slot
(see [plugins](plugins.md#controls-that-open-what-a-component-shows)).

The theme is read where the mark is drawn, so switching to a theme that maps a mark, or to one that does not,
redraws it in place.

## One instance: `style`

A single call site restyles a component's principal surface with `@class` or the `style` prop (a part such as a header takes `header_style:@class`), an
`Option<Handler<fn(RectStyle, Rect) -> RectStyle>>`: a closure over the paint the component worked out and the rect it is drawn in, run in every state, hover and press
included, after the component's own paint. What every instance should agree on belongs in a role or in the
component's tokens instead. See [plugins](plugins.md#class-and-the-style-prop) for how a component accepts it.

`button` is the reference for all three: it reads the roles through `metrics`, its `ButtonTokens`, and `style`;
its `variant` (`solid`, `outline`, `soft`, `ghost`) says how its `tone` (`accent`, the theme's primary, by default) is carried:

```rsx
button label:"Save"
button label:"Cancel" variant:outline tone:danger
button label:"Undo" variant:ghost tone:ink
```

## The words a component call writes bare

`size`, `variant`, `tone` and `side` take a word in place of a Rust path: `size:small`, `variant:ghost`,
`tone:danger`, `side:end`. The words are one closed vocabulary every component shares:

| Prop | Words |
| --- | --- |
| `size` | `small`, `regular`, `large` |
| `variant` | `solid`, `soft`, `outline`, `ghost` |
| `tone` | `accent`, `neutral`, `info`, `success`, `warning`, `danger` |
| `side` | `above`, `below`, `start`, `end` |

A `.rsx` cannot see a prop's type, so a bare lowercase word on a component call that names no binding of the file
is that value itself: `size:small` hands the prop `telar::ControlSize::Small`. A word no axis has, or a word of
another axis (`size:ghost`), is the compiler's error on the line that wrote it. A binding of the same name wins:
with `let small = …` in `[logic]`, `size:small` hands that binding over. A path (`size:(ControlSize::Small)`)
still works.
The same word is the arg's text form in a preview matrix, a link and stored state (see [previews](previews.md)).
A component of your own takes the words by declaring the prop with one of these types, `telar::ControlSize`,
`telar::Variant`, `telar::Tone` or `telar::Side`, as every catalog component does. `start` and `end` are the
leading and trailing sides of a line, so they swap in a right-to-left surface.
