# Accessibility: names, languages, hiding and state

Most of what a screen reader needs Telar derives on its own: the role of a control comes from what it
does or from `role:`, its state from the widget, and its name from the text it draws. What only
the application knows it says with attributes that any built-in tag takes (`text`, `col`,
`row`, `grid`, `box`, `svg`, `path`, `canvas`, `scroll`, `input`; an `image` takes `alt:` in place of
`a11y_label:`):

| Attribute | Value | Means |
| --- | --- | --- |
| `a11y_label:` | `"text"`, `t!("key")`, or an expression reading `$state` | The name assistive technology reads for the box. Re-read when what it reads changes, so a translated name follows the locale. |
| `lang:` | a BCP 47 tag, `"ja"`, `"es-CL"`, checked when the `.rsx` is transpiled; or an expression that is a `LocaleTag` | The language of the box and everything under it. The nearest one wins. |
| `a11y:hidden` | — | Assistive technology skips the box and its whole subtree. It is still drawn and still answers the pointer. As an expression, `a11y:(…)` yields an `Option<A11y>` read again as it changes. |
| `role_description:` | `"text"` or an expression | The word a reader says for the kind of box in place of its role's own ("carousel", "slide"), re-read when what it reads changes. Only for a box with a role, which still decides what the box does. |

`label` is always text that is seen, never the name a reader hears, so `label:` on a built-in tag is a build
error that points at `a11y_label:`. On a component tag (`button`, `tag`, …) `label` stays the component's own
prop, its visible text, and a call says the same three things about the item the component returns under the
same keys: `a11y_label:`, `lang:` and `a11y:hidden`. Said there, they win over what the component said about
that item itself — a button named by its text can be named for the row it acts on:

```text
button label:"Open" variant:ghost a11y_label:"Open {name} in the canvas"
```

A quoted name or language interpolates `{…}` as text does, wherever it is written.

The language decides how the text under it is shaped, broken and cased, not only what a reader is told, so it
is `lang:` on every tag, `.lang(|| locale_tag!("es"))` from Rust, and never a component's own prop.

### A box's own direction

A `box`, `row`, `col` or `grid` can say the direction it and everything under it is laid out and read in, in place
of the surface's, with `dir:ltr` or `dir:rtl` (`.dir(Direction::Ltr)` from Rust), or an expression it follows. Code, a number or a phone field
keeps reading left to right inside a right-to-left page this way, while everything around it keeps the surface's
direction. An `input` of an email address, a web address, a phone number or a number (`text_kind:`) reads left to
right by itself, its placeholder in the direction of its own first letter as in a document's `dir="auto"` field (an
Arabic hint from the right), and a `text_input` of one lays out the fixed text and buttons at its ends left to right
with it, so `https://` stands at its left. The keys of a shortcut, on a `kbd`'s caps and in a menu's row, run left to right
on every page. The nearest one wins. Beneath the box:

- a `row` runs from its start, and `start`/`end` padding, margins and insets name its left and right;
- `stroke_width_start`, `radius_start` and `transform_origin:start` name the start side of the box they are drawn on;
- the arrows that walk a row (tabs, radios, a toolbar's cursor, a grid's cells, a tree's open and close, a slider,
  a splitter, a resize handle) move the way it reads, as `use_direction_at(node)` reports it;
- a reader is told the direction: `dir` on the element in a document and in the canvas tree, AccessKit's text
  direction on the desktop, and the focus-order check judges each step of Tab in the direction of the innermost box
  holding both stops.

Text inside the box is read in its direction on every target: a paragraph's start is the box's start edge, the right
one right to left, and its runs written in either direction are ordered as the box reads, whatever its first letter
is written in, as a document sets a paragraph by its element's direction.

A box can instead read each text under it in the direction that text's own first strong letter is written in, with
`dir:auto` (`.dir_auto()` from Rust), as a document's `dir="auto"` reads a field: a text with no such letter, digits or
punctuation alone, reads in the direction around it, and the box's rows, edges and arrow keys keep that direction too,
while a box under it saying `dir:ltr` or `dir:rtl` wins. The ends of an input frame read so, so fixed text such as
`https://` beside a field of words is never mirrored into `//:https` on a right-to-left page. A document is told the
direction on the text itself (its `direction`), every other target lays the paragraph out in it.

A call may also say what that item is with `role:`, but only in words that describe the item from outside and
ask nothing of what it holds:

| `role:` on a component call | Why a call may say it |
| --- | --- |
| `banner` (`header`), `navigation` (`nav`), `main` (`content`), `complementary` (`aside`, `sidebar`), `contentinfo` (`footer`), `search`, `form`, `section` | A landmark: where the item sits on the screen, which the call site knows and the component cannot. `form` and `section` are landmarks only once named (`a11y_label:`); said by a call, each is still a node of its own natively. |
| `article` | A self-contained piece, whatever is inside it. |
| `h1` … `h6` | A heading, at the depth of the outline the call sits in — which the component cannot know. Named by what it holds unless `a11y_label:` names it, as a browser names the element: the words drawn in it and the names of the controls and named boxes in it, so a heading around a button is named by the button, but nothing inside a toolbar, a landmark or a group of controls given no name. See [The desktop tree](#the-desktop-tree). |
| `status`, `log` | A live region: what changes in it is announced without taking focus. It is in the tree before it says anything, since a reader announces only what changes in a region it already knows. Named with `a11y_label:` and drawing nothing, it says its name as its words, on the web as the text its element holds, so what it announces need not be drawn: a list that tells where an item the keyboard moved landed. `announces:` names it from an `Announcement`, so the same words said again are announced again. A text in it stays the one it is while it is shown, so one arriving above others is announced alone and one that moves among them is not. |
| `alert` | A live region that interrupts: what changes in it is announced at once, over what a reader is saying, without taking focus. |
| `listitem` (`item`) | One item of the list the call sits in. The list is the call site's own box, so the call is where the pair is kept true. |
| `group` | Says nothing: over a region the component made, it takes the landmark away on every target, and it adds no node of its own on any. |

```text
heading text:"Recent changes" role:h3
card role:article a11y_label:"Release notes"
```

Every other role is a build error on the call's line. A role a person operates (`button`, `switch`, `tab`,
`option`, `slider`, …) decides how the keyboard reaches the box and what pressing it does, which only the component
that wires the press can keep true. A `list`, `grid`, `tree`, `menu`, `menubar`, `listbox`, `tablist`, `radiogroup` or `toolbar` promises what
the boxes inside it are, and a `dialog`, `alertdialog`, `scrollarea` or `drawing` changes how the box is reached or drawn; the
component's insides are not the call's to see. Those stay the component's to say from its own root —
`split_pane`'s `region` takes the landmark its pane is.

The role is laid only over a root the component left a plain box or a region (`Role::annotated`). A root the
component made a control, a heading, a list or anything else keeps its own role on every target, and one the
keyboard reaches keeps it too, so `role:navigation` on a `button` call cannot announce a navigation that answers
Enter. The build cannot see which root a component returns, so this is the runtime's answer rather than an error:
the same rule in the document's element, the snapshot, AccessKit and the terminal's reading.

A call keeps these keys for itself — `a11y_label`, `lang`, `a11y`, `role`, `slot`, `with`, and the state keys
`hover_style`, `active_style`, `disabled_style` and `focus_style` — so none of them ever reaches a prop, and
`#[derive(Props)]` refuses a field named after one, saying what the key does on a call.

From Rust the same are methods of `telar::Accessible`, which every widget with a layout node has:
`.a11y_label(|| …)`, `.lang(|| …)`, `.a11y_hidden()` and `.a11y_role(Role::…)`, which in a debug build panics
on a role a call could not say (`Role::is_annotatable`).

## Pictures

Whether a picture says something or only decorates is for whoever places it to say. An `image` says it
through its `alt:`, which it cannot be written without: the words name it, and `alt:""` makes it decoration,
skipped by assistive technology; where the picture cannot be had, its box shows the same words. An `svg`
says it with `a11y_label:`, an image by that name, or `a11y:hidden`, decoration. An `svg` that says neither
is not read out either, since no reader is helped by "image" with no name, but the
[accessibility check](previews.md#accessibility-checks) reports it as `unnamed-picture` until it says which.

```text
svg src:icon a11y:hidden                // decoration
svg src:icon a11y_label:"Telar logo"    // "Telar logo, image"
svg src:icon                            // reported: unnamed-picture
```

`telar-icons`' `icon` says it already: an icon is decoration until its call names it with `a11y_label:`, which
makes it a picture by that name. It has no `label` of its own, since `label` is always text that is seen.

```text
icon name:"lucide:x"                         // decoration
icon name:"lucide:x" a11y_label:"Remove"     // "Remove, image"
```

`telar-components`' `avatar` is a picture named by its required `label`, whether it shows the picture, the
initials or an icon in their place: the initials are not read, so "Ada Lovelace" is heard once, never "AL" beside
it. Its `indicator` is a colored dot that says nothing to a reader by itself, so its words join the name:
`avatar label:"Ada Lovelace" indicator:"Online"` is "Ada Lovelace, Online, image". Set in a `trigger` it is a
button by that name instead. An `avatar_group` is named by its `label` and read as its avatars in turn, then the
count of those it leaves out as "3 more", never "+3".

A `bubble` is heard as what it holds, as its words would be without it; pressed as a whole (`to:` or `on_press`)
it is one link or button named by those words, "Color guidelines (external link)" for one that leaves the
application. What its tone means is never its color alone: a `danger` bubble says what went wrong in its words.
Reactions a reader cannot press take a `reactions_label` and are heard once, as one picture, "Reactions: heart,
plus one and 8 more", in the reader's language, never each glyph and count in turn; reactions that are buttons
are each heard by their own name, each its own Tab stop. A `bubble_group` adds nothing a reader hears.

A placeholder standing where content is still coming, a box drawn with `skeleton:` or a `telar-components`
`skeleton`, is told to no reader, nor is anything it holds, so a reader does not walk a page of empty boxes. The
region that is loading says so once, in a `status` box of its own that is there before it speaks ("Loading
profile"), and shows its content once it arrives.

From Rust, a component that draws artwork only to decorate unless its caller names it marks its root
`.a11y_decorative()`, as `icon` does: hidden from assistive technology while it goes by no name, a picture once
`.a11y_label(…)` gives it one. Artwork that only decorates whatever its caller says is `.a11y_hidden()`.

## Split letters

A word drawn one box per letter — for a stagger, a per-letter color — would otherwise be read as five
letters. The parent names the word and each letter is hidden:

```text
row a11y_label:"Telar" role:h2
    for letter in letters.clone()
        text "{letter}" a11y:hidden
```

On a box with a role of its own, such as this heading, a name does not replace the box's content: a reader
that walks into the box still finds what is drawn there, which is why the letters are hidden rather than left
for the name to cover.

On a box with no role of its own, the name does replace the words it draws: a counter
`tag label:"3" a11y_label:"3 unread comments"` is read as "3 unread comments" once, and the "3" is not read
again beside it. A control inside such a box keeps its own name and stays reachable; only the text no control
owns is left out, and a paragraph holding a link is kept to be read around the link.

A named box never names a control inside it, whatever it holds: a box with no role of its own around one
control is read under its own name, as any named box is, and the control is named as it would be without
the box. A control of the catalog is named by its required `label`; a built-in control tag, such as an `input`, by
an `a11y_label:` of its own. The accessibility check reports a control left with no name as `unnamed-control`,
but for a cell of a grid, which may be blank.

## Ruby

A reading set above its base (see [ruby.md](ruby.md)) is read after it, in parentheses: `span "漢字" ruby:"かんじ"`
followed by `span "を"` reads as `漢字(かんじ)を`, and a link run with a reading is named the same way. The snapshot,
AccessKit, Android, the canvas tree and the terminal's reading all take that text; a document writes `<ruby>` with
`<rp>` parentheses around its `<rt>`, which a browser's reader reads the same way.

## Boxes among the words

A box set among a paragraph's words (see [inline-boxes.md](inline-boxes.md)) is read where it stands in the
sentence, the words before it and after it read as runs of their own around it, whatever lines they land on: on
every target the snapshot reads it so, and a document holds it as an inline element of the paragraph's own.

## Controls and their state

`role:` on a `box`, `col`, `row` or `grid` says what the box is. A region or a heading (`role:navigation`,
`role:h2`) only describes it. A role a person operates — `button`, `switch`, `checkbox`,
`radio`, `tab`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `option`, `combobox`, `slider`, `spinbutton`,
`link` —
also makes the box a control, as `StyledContainer::stop` does from Rust: a Tab stop that wears the
theme's focus ring when the keyboard reaches it, pressed by the Enter and Space its role keeps the way a tap
presses it (Enter only for a link, neither for a slider), and announced with that role. A plain `col` or `row`
with such a role becomes a styled box, since only a styled box can be one.

An `input` is a text field, and takes two roles in its place: `role:spinbutton`, a number typed as text, with its
`valued:`, `on_step:` and `on_assign:`, and `role:combobox`, a field whose text filters the list it opens, with
`expanded:` for whether that list shows and `on_open:` for what opens it, pointing at the list with `controls:` and at
the choice its cursor rests on with `active_descendant:`.

A role a component works out from its props is written as an expression, `role:(Role::Heading(level))`, yielding a
`Role` or an `Option` of one, and is decided when the box is built (`StyledContainer::maybe_role`, through
`IntoRole`): a role a person operates makes the box a control just as its name does, any other describes it, and
`None` leaves the box with no role and nothing to operate. A `$` in it is refused, since a box does not turn into a
control: write one box for each role, in an `if` or a `match`. The role that only describes a `text` or what a
component returns is followed instead. One markup is then a static label or a button as its
caller says: `row role:(props.filter.then_some(Role::Button)) toggled:props.selected`.

Only what a box declares to answer the pointer belongs to the control and applies only while it is one: pointer
handlers other than `on_press`, state styles, `cursor:` and `hit_outset:`. So do `toggled:`, `busy:`,
`command:` and `track_focus_id:`, which a box with no control role has nothing to carry. Everything else applies
either way: what the box paints and lays out, so a `fill:` or `radius:` survives a role that is `None`, and
`on_press:`, `on_key:`, `on_focus:`, `consumes_keys:`, `valued:`, `inert:`, `disabled:`, `keyboard_cursor:` and
`input_opaque`. `to:`, `reached_by:` and `input_transparent` are build errors with such a role: a destination makes a
link whatever the role says, a presented item is announced with a role known when the box is built, and a box that
lets the pointer through cannot be one that answers it.

`toggled:` gives the control an on/off state, re-read whenever what it reads changes. One flag, and the role
says what it means, the way AccessKit models it:

| Role | `toggled:` is |
| --- | --- |
| `switch`, `checkbox`, `radio`, `menuitemcheckbox`, `menuitemradio` | checked |
| `button` | pressed: a toggle button, such as bold in a toolbar |
| `tab`, `option` | selected |

What it reads is a `bool` or a `Toggled`: `Off`, `On`, or `Mixed` for a checkbox standing for a set of which some are
ticked, or a toggle button whose selection is partly bold. Only checked and pressed can be mixed; a tab or an option
that reads `Mixed` is said as not selected.

```text
box role:button a11y_label:"Add one" on_press:(|_| $count += 1)
    text "+1"
box role:switch toggled:$calm a11y_label:"Reduce motion" on_press:(|_| calm.set(!calm.get()))
    text "≈"
box role:button toggled:$bold a11y_label:"Bold" on_press:(|_| bold.set(!bold.get()))
    text "B"
```

A component that toggles only when it is handed a state writes the handle bare: `toggled:selected`, where
`selected` is an `Option<Binding<bool>>` (or a signal, a `Binding`, a `Reactive<bool>`, or an `Option` of one). `Some` is
followed as `toggled:$x` is; `None` leaves the box with no on/off state at all, decided when it is built
(`StyledContainer::maybe_toggled`, through `IntoToggled`). So one markup is a plain button or a toggle button as
its caller says.

A component that is a link only when it is handed a destination writes that handle bare too:
`role:button to:props.to`, where `props.to` is an `Option<LinkTarget>` (or a `LinkTarget`). `Some` makes the box
a link over its role, announced and followed as one and re-reading where it goes as any `to:` does; `None` leaves
the box the control its role makes it, decided when it is built (`StyledContainer::maybe_to`, through
`IntoLinkTarget`). So one markup is a button or a link as its caller says. A handle is a binding or a `props` place with no `$`, in redundant parentheses or not. Any other `to:`, such as a
call, a method, a path, an operator expression or one that reads `$state`, is read as it changes and is a
destination the box always has. With a role that is statically a control, the bare `to:` leaves the role unless the
handle holds a target, and a plain `LinkTarget` handle always makes a link.

Two combinations are build errors: `toggled:` on a box whose role carries no on/off state (no role, a region,
a slider), and an operated role other than `link` together with a `to:` destination the box always has, since a
box with a destination is a link whatever else it said. `busy:` and `command:` (see
[Shortcuts](#shortcuts)) need a role a person operates. A box that also has `on_key:` hears its keys first: an
Enter or Space the handler takes is the handler's, and one it leaves presses the box. A box with
`consumes_keys:` is pressed only by the Enter or Space it declares.

From Rust, the same box is `StyledContainer::stop(role)` followed by `.toggled(|| …)`. A disclosure's flag is
whether it is expanded, so `focus::set_expanded` on one sets that flag rather than a second state: the header of
the catalog's accordion, the trigger of a `collapsible`, is said expanded the way a button opening a menu is, and
read as a disclosure's own state.

A tree row or an option is chosen by its own flag and can carry a check besides, ticked, unticked or partly
ticked: `.checked(|| …)` (`focus::set_checked`), kept apart from `toggled` as `expanded` is, so a row is selected
and checked at once. Only those two roles take one (`Role::checks_apart`); a checkbox's check is its own flag. A
document writes it as `aria-checked` beside `aria-selected`, the desktop and Android as AccessKit `toggled` beside
`selected`, and the terminal says `checked`, `not checked` or `partially checked` after `selected`. A play reads
either kind of check with `expect_checked`.

A control inside a box that is disabled (`StyledContainer::disabled`) is disabled with it, the way a form's
fields are inside a disabled fieldset: it is no Tab stop, a reader cannot activate it, and every target says it
is unavailable, as `aria-disabled` in a document, AccessKit's disabled state on the desktop and in the snapshot
the lint reads. Disabled while it holds the keyboard, it lets it go, so a reader hears it unavailable and not
focused, and Tab goes on from there. An owner that knows where the keyboard is wanted next moves it in the same
batch (`focus::pass_to`), as a `pagination` and a `carousel` do for an arrow that has nowhere left to go.

| Target | Role | State |
| --- | --- | --- |
| Browser, document (`web-dom`) | A button is a `<button>` that submits no form, since the app answers the press, a link an `<a>`; any other control is a `div` with the ARIA `role`. `tabindex="0"`, and the platform keeps Space and Enter from the page while the box holds focus. | `aria-checked` on a switch, checkbox or radio, `aria-pressed` on a button (either one `mixed` when partly on), `aria-selected` on a tab or an option, `aria-expanded` on a disclosure; only the one the role carries, so a box whose role changes drops the old one. |
| Desktop | The AccessKit role (`Switch`, `Button`, `CheckBox`…), with `Focus`, `Click` and `ScrollIntoView` actions, and `Increment` and `Decrement`, `SetValue` and `SetTextSelection` on a control that answers them. | AccessKit `toggled` for checked and pressed, `Mixed` included (it reads the flag through the role, as Telar does), `selected` for a tab or an option, `expanded` for a disclosure. |
| Terminal | In the plain-text reading (`Reduce motion, switch`). | `checked`/`not checked`/`partially checked`, `pressed`/`not pressed`/`partially pressed`, `selected` (an unselected tab says nothing), `expanded`/`collapsed`. |
| Android | The same AccessKit tree as the desktop, read as the widget class its role maps to (`Button`, `CheckBox`, `RadioButton`, `ToggleButton` for a switch, `SeekBar` for a slider, `EditText` for a field…). A control is clickable and focusable; one that steps is adjustable, the reader's scroll forward and backward reaching it as `Increment` and `Decrement`, and a slider that takes a number whole is also set to one directly. See [The Android tree](#the-android-tree). | `checked` for checked and pressed, a mixed state read as checked, and `selected` for a tab or an option. Expanded is not carried. |
| Browser, canvas (`web`) | Focus and keyboard activation as on the desktop, and the role as the document says it, on the control's element in the [canvas tree](#the-canvas-tree): `tabindex="-1"`, since the app walks its own Tab order. A reader's activation of the element reaches the control as `Activate`. | As the document says it. |
| Headless | Focus and keyboard activation as on the desktop. The snapshot carries role and state for tests; there is no reader to hand them to. | — |

A reader's request reaches a control through the focus order, not through the keyboard, as one of a closed set
of `AccessAction`s carried out by `focus::perform`: `Focus` moves the keyboard to it; `Activate` (a desktop
reader's `Click`) runs the control's activation, the code a tap on it runs, which the control registered as it
was built (`focus::set_activation`), so a control whose key handler answers Enter its own way is still
pressed, and one that is disabled, by itself or by a box around it, or out of reach is not; `ScrollIntoView` brings it into view in every scroll
it sits in. A value control steps by `Increment` and `Decrement` through the same code as its arrow keys
(`focus::set_stepping`, `StyledContainer::on_step`), as the catalog's `slider` and `number_input` do,
and one that takes a value whole registers `SetValue` (`focus::set_assignment`, `StyledContainer::on_assign`),
as the `slider` and the `number_input` do for a number. A field takes `SetValue` for its text and `SetSelection` for its caret or
selection, counted in the characters it shows. A row that a list, tree, table, menu or toolbar walks
with a cursor while it keeps the keyboard (`StyledContainer::presented`) never takes focus: `Focus` on it moves
its owner's cursor onto it and the owner keeps the keyboard, and `Activate` runs the row's press, so the next
arrow key carries on from that row.

A document (`web-dom`) is asked for no `AccessAction`: the browser answers the reader and says only what came of it.
Focus arrives as `Event::BoxFocused`, and a press as a `click` no pointer and no key was behind, which is reported as
`Event::BoxActivated` with `ActivatedBy::Reader` and does what `Activate` does. So `Press::by` is
`PressedBy::Reader` there as well, with two limits a document cannot see past: a reader that moves the pointer to the
control and presses, or taps the screen in the person's place, is that pointer (`PressedBy::Mouse` or
`PressedBy::Touch`), and a script that clicks the element is a reader.

In a view, `reached_by:` on a `box`, `col`, `row` or `grid` with a `role:` makes it such a row. It takes the way
its owner reaches it, as an event takes its handler: a closure, a `Handler`, or an `Option<Handler>` a caller may
leave unset, decided when the box is built. `Some` presents the box with its role, the handler being what `Focus`
on it runs; `None` leaves it what its role makes it, a control and its own Tab stop, or a box its role only
describes. So one markup serves a button that is an item of a toolbar inside one and a Tab stop of its own
anywhere else. `toggled:`, `busy:`, `disabled:` and `command:` apply either way. A row with `to:` is a
link its owner presents: no Tab stop of its own, walked to with the owner's keys, announced as a link, and
followed when it is activated, as a link that is its own Tab stop is on Enter; from Rust, `presented` and `to`
make it in either order. An owner must press the row under its cursor through that same activation, Enter as
`focus::perform(id, AccessAction::Activate)`, and let Space press it only where `focus::consumes(id, ConsumedKeys::SPACE)`,
so a row that is a link is followed on Enter alone, as an `ItemCursor` does. The owner draws its cursor on a row it reached with `keyboard_cursor:`, an
`Option<FocusRing>` re-read when what it reads changes (`StyledContainer::keyboard_cursor`); on a control it reached, it
shows the cursor through `focus::show_cursor_on(held, shown)`, and the control wears it as its own focus ring, in its own
shape, as an `ItemCursor` does for its items and a grid for the controls in a row's cells. It learns the row's
id with `track_focus_id:`, which writes the `Option<FocusId>` the box holds focus by into a signal each time the box is
built and withdraws it with the box, as `track_focus_id:` on an `input` does; a box built again, as a tooltip builds
what it wraps, writes its new id. `reached_by:` without a `role:`, and `track_focus_id:` on a box that never takes
focus (no role a person operates, no `reached_by:`, `to:` or `focus_style`), are build errors.

```text
box role:button reached_by:(props.reach.clone()) track_focus_id:held on_press:(move |_| press())
    icon name:"lucide:bold"
```

The owner of items that join it as members, rather than rows declared to a list, is an `ItemCursor`: `walks:`
on a `box`, `row` or `col` makes the box the one stop, under the `role:` it is written with, and gives the cursor
its keys, its active descendant and its presses as above; the items join with `member_of:` on the children
that build them and claim their place through the cursor (`ItemCursor::claim`, `reach` and
`select`), as every `button` does on its own, the cursor then drawn as the item's own focus ring. A `separator` written among them runs across the way
they run.

```text
box role:toolbar walks:bar a11y_label:"Formatting"
    children props.children member_of:bar
```

A box can say it is the current one of its set: `current:` marks a link as the page being shown or the place on
the page the reader is at, as its destination says, and a control or a row (`role:row`, `role:listitem`) as plainly
the current one, as the chosen row of a list in a menu's trigger is. A box that is none of these, a plain box, a
region or a group, is the current one of nothing: `current:` on it is a build error naming why, and from Rust
`StyledContainer::current` on it says nothing to any reader (`Role::takes_current`). It is `aria-current` in a document, AccessKit's `aria_current` on the
desktop and `, current` in the terminal's reading, and a play reads it with `expect_current`; see
[docs/links.md](links.md#the-current-link).

A control can also say what it shows and how it stands. Its value is a `Value`: `Number` for a slider, a spin
button or a splitter, with the words a reader says for it where the bare number would not ("Medium" for 2 of 3),
or `Text` for what a field holds and the choice a select has made. A box the keyboard never stops at carries
one the same way (`valued:` in a view, `StyledContainer::valued` from Rust): the catalog's `progress` is a progress bar standing at its
share of the way out of 100, or at the words its `format` gives, and one with no value, which says the work is under way and not
how far along it is, while it is handed none, as its `spinner` always is; its `meter` says the same way how full something stands with no work going on, as a `meter`; each is named by its required `label`, drawn unless `label_hidden` keeps it for readers alone. A `description` is what a reader says after
the name, role and state, as help rather than identity: a field's description, why it is invalid, a tooltip's text.
`invalid`, `required` and `readonly` say that what a field holds fails its checks, that it must be filled in,
and that it can be read but not changed. A control declares them with `focus::set_description`,
`set_invalid`, `set_required` and `set_readonly` (or `StyledContainer::described`, `invalid`, `required` and
`readonly`; `described:`, `invalid:`, `required:` and `readonly:` in a view), each read again whenever what it reads changes, and every target reads them from there. A box that is no control says a description and `invalid` the same way, as a group of controls does; `required` is a control's alone. A control's description is made of parts, one per source, each declared with its `focus::DescriptionPart`: what the control says of itself (`Own`, which `described:` declares), then what a box wrapped around it says (`Wrapper`, a tooltip's text), read in that order and joined by a space whichever was declared first; a source declaring again replaces only its own part. A control, or a group of controls, may also be described by a box drawn elsewhere, such as a note beside a field's label: `StyledContainer::described_by` (`described_by:` on an `input` or any box, `focus::set_described_by` for a control) names that box, and the words drawn inside it are read after the rest of the description, on every target, in the one description a target carries (`aria-description` in a document, where `aria-describedby` would take the place of the rest). The box is still read where it stands. A
control inside a `field`, a `checkbox` or a `text_input`, sets them from the field's `description`, `error` and `required` (see [Fields and field groups](#fields-and-field-groups)), and a `tooltip` describes the controls in its
trigger by what it says, showing for the keyboard as it does for the pointer and put away with Escape. `busy`
says a control is at work on what it was last asked and takes no other press until it is done; it keeps focus,
unlike a disabled one. It is declared with `focus::set_busy` (`StyledContainer::busy`, `busy:` in a view), and a
`button` sets it from its `loading`.

| Target | Value | Description and validity |
| --- | --- | --- |
| Browser, document (`web-dom`) | `aria-valuenow`, `aria-valuemin`, `aria-valuemax`, and `aria-valuetext` for its words on a slider, spin button, progress bar, meter or splitter. A text value writes no attribute: the text the element holds is its value. | `aria-description`, `aria-invalid`, `aria-required`, `aria-readonly`, `aria-busy`. |
| Desktop | AccessKit's numeric value and bounds, and its `value` for the words or the text; a field's text is also a text run a line under it, and the caret and the selection of the field holding the keyboard are its text selection in those runs. | AccessKit's `description`, `invalid`, `required`, `read_only` and `busy`. |
| Terminal | After the role: the words where it has them, the number otherwise (`Volume, slider, 40`). | `, required`, `, invalid`, `, read only`, `, busy`, then the description. |
| Android | The node's range where the value is a number with no words, its text otherwise: the words, or what a field holds, whose caret and selection are the field's text selection, which a reader moves by character, word, line and paragraph. | A read-only field is not editable; description, invalid, required and busy are not carried. |

## Fields and field groups

A `field` wraps one control and never names it: the control names itself. The control is described by the
field's description and then each of its errors in order, as its own part, before what a tooltip around it says, separated by a space as the texts a description is made of are,
announced invalid while there is any error and required while the field is; there is no `invalid` of a
control's own, so invalid always comes with its reason. The errors are drawn a line each in a `status` region that is there
before any error is, so a reader hears an error as it appears without focus moving. `error` holds a list of
messages; one written alone, or an `Option` of one, is a list of that one or of none. A control that draws its
name marks a required field after it, a `checkbox` after its label and a `text_input` after its caption, with a
mark a reader skips: the control is announced required instead. A `text_input` keeps its count of what was typed
at the end of the field's line, which a reader hears as the count's own words ("12 of 40 characters").

A `field_group` is a `namedgroup`: a set of controls under one name. Its `label` is its
legend and its name; the legend is drawn and hidden from readers, who hear the name on the group. A reader
entering it hears its name and whether it is invalid, then what describes it: that a choice in it is required
(the catalog's "Required.", in the reader's locale), its description and its error. A group is not filled in
itself and no one of its members is required on its own, so required is no state of the group: a document has
no `aria-required` for a `group`, and every target says it the same way, in the description. Its members are
read inside it. Unlike a named plain box, its name never replaces the words it holds. While it is `disabled` so is every control in it, a `button` included, but for a `button` that is a link, which goes where it goes. A member wrapped in a `field` of its own is described by that field.

| Target | A field group |
| --- | --- |
| Browser, document (`web-dom`) | A `div` with `role="group"`, `aria-label`, and `aria-description` and `aria-invalid` as it says them. |
| Desktop | AccessKit's `Group`, with its label, description and `invalid`, holding its members. |
| Terminal | `Export, group, invalid, Required. Choose at least one layer to export`, its members inside it. |
| Android | A group holding its members; description and invalid are not carried. |

## Steps

A `steps` is a `form` named by its `label`, a landmark a reader moves to, that shows one `step` at a time. Each
step is a `namedgroup` named by its title, which it also draws as a heading read inside it; it is described by its
description and then each error of its own it shows, and announced invalid while anything in it shows an error.
Like a field group, its name never replaces what it holds. A step out of view is out of layout flow, so it is out of
Tab's reach and a reader hears nothing of it, its name included. The actions are real buttons, Previous, Skip,
Next and Submit, with the catalog's words in the reader's locale unless the caller gives its own, and the progress
over the steps is a progress bar named "Step 2 of 5" in the same way.

The keyboard follows the person through the steps: as a step comes into view it takes the keyboard itself, so a
reader hears its name and description, and Tab goes on to what it holds. Next that finds the step in view wrong
leaves it in view and moves the keyboard onto its first control in error instead, as a form's submit does; Submit
that finds an earlier step still wrong, or an error the application found once it was sent, brings that step back
into view the same way.

## Carousels

A `carousel` is a region named by its `label` that a reader calls a carousel (`role_description:`), and each
`carousel_item` in it a group called a slide, named by its own `label` or by where it sits, "2 of 5". A slide out
of view is `inert:`, which takes it out of input and out of what a reader hears, as a document's `inert` does, so
Tab and a reader meet only the slides in view. Previous and Next are real buttons, unavailable at either end
unless the carousel loops, their arrows turned with the line; the optional dots are buttons named "Go to slide
3", the one in view current; autoplay adds a Pause and Play button drawn with its word. Previous and Next stand under the slides or over them
at their edges (`arrows`), and are left out only where the dots are drawn, so the keyboard always has a control to
walk the carousel from. The arrow keys walk the carousel while the keyboard is on those controls, turned with the line as well, and leave the keys of what a
slide holds to it. An arrow that turns unavailable under the keyboard hands it to the dot of the slide in view, or
to the other arrow where no dots are drawn, so they go on walking it.

Each move the person makes is announced through a status, "Slide 2 of 5" or "Slides 3 to 4 of 5"; a move
autoplay makes by itself is not, so a reader is not talked over. Autoplay holds while the pointer is over the
carousel or the keyboard or a finger is on it, stops for good under Pause, and starts stopped under reduced
motion. The words are the catalog's in the reader's locale unless the caller gives its own.

## Separators

A `separator` with nothing in its middle is a `separator` to a reader: no control and holding nothing, it tells a reader that one
part of what is shown ends there, and which way it runs (`oriented:` in a view, `StyledContainer::oriented` from
Rust, on a box that is no control as on one that is). A reader never stops on it, and inside a list, as a menu's,
the keyboard passes straight over it. With words in its middle it is no separator to a reader: the words are
read as they are. A `splitter` is the separator a person drags: a control, holding the share it divides as its value.

| Target | A separator |
| --- | --- |
| Browser, document (`web-dom`) | A `div` with `role="separator"`, and `aria-orientation` as it runs. |
| Desktop | AccessKit's `Splitter` with no actions, which a platform announces as a separator, and its orientation; a splitter is the same role with its actions and value. |
| Terminal | `separator`; a splitter reads `splitter`. |
| Android | A separator; its orientation is not carried. |

## The smallest pointer target

Every box a person operates with the pointer is found across at least `MIN_TARGET`, 24 px, each way: a control,
a link, and any box with a press, a long press or a drag. The runtime grows the area the pointer finds it in, never
its layout: a 16 px mark stays 16 px where it is drawn and takes the room it took, and the pointer finds it across
24 px centered on it, 4 px past each edge. A window that lets the pointer through to what is beneath it, as a shell's
bar does, takes only what is laid out and what `hit_outset:` adds, so the added px are never taken from another window. A box that only watches the pointer, as a hover, a cursor, the wheel or a
scroll area does, grows nothing, and neither does a box laid out with no area. `hit_outset:` is for a grab area
deliberately larger than that, such as a splitter reaching half a gap over the panes beside it or a slider's
track taken hold of across the smallest target; it adds to the minimum edge by edge, and an outset on one side alone is
`hit_outset_start:` or `hit_outset_end:`, the side the box reads from or to.

A grown area never takes a point from a box that holds it in its own laid-out rect:

- A point inside the laid-out rect of a box a person operates, or of an `input_opaque` box, is that box's, in the
  order boxes are stacked. A box that only watches the pointer does not hold a point against a grown area.
- A point in no such rect falls to the grown areas that hold it, and the box drawn nearest the point wins. Two drawn
  equally near go to the one stacked on top.
- A grown area still takes a point inside the boxes its box is drawn in, since it is drawn in front of them: a
  disclosure mark is pressed in the row it toggles, around the mark, and the row everywhere else.
- A box that is inert, hidden or out of the flow grows nothing. A disabled control keeps its grown area, as it keeps
  its rect, and takes the press there without acting on it.
- A clip around the box, a scroll viewport's included, cuts the grown area as it cuts the box, and so does the
  edge of the surface: a window hears nothing past it, and a frame showing a nested surface or an embedded
  application passes in only what falls inside it, so a control at the edge is not found, nor told it stands,
  beyond it.
- Grown areas compete only within one layer. An overlay, or a layer fixed over the page, takes the pointer before
  the page beneath is asked, so its boxes cover a grown area beneath them rather than share it; where it lets a
  point through, the page answers as though it were not there.

The wheel is not grown: it reaches the box under it by laid-out rects alone, so a pane still scrolls under the grab
area lying over it.

What a reader and a target-size check (`--a11y`, `expect_accessible`) are told a control's rect is, is where the
pointer reaches it: the box as drawn, and around it the part of its grown area it wins under the rule above, which
the runtime works out with the same function a press is dispatched by. Two 16 px buttons 2 px apart are each told
21 px across, their own side of the gap, and a splitter between buttons that fill the panes is told the gap alone,
so the check reports both as crowded. What a control wins need not be a rectangle; the rect it is told spans, on
each axis, as far as the pointer keeps reaching it along the line through its center, so a neighbor taking only a
corner of the area leaves it told its full size, as the 24 px circle the check centers on it would not reach that
neighbor either. A control a list or a panel is drawn over, as a select's long list opens over its trigger, is told
what it wins in its own layer: it is covered while the list is open, not crowded by it.

A surface that carves its input region from what answers the pointer carves every grown area whole. Every
target routes the pointer through this one rule, a document's included, whose pointer events reach the same hit
test; a browser still measures each element at its laid-out rect for its own accessibility tree, and activates a
link's `<a>` where it is drawn, while a press in the grown area around it is followed by Telar (see
[docs/links.md](links.md#the-document-target)).

## Controls drawn only when wanted

A box whose `opacity:` reaches zero is gone for every way in: the pointer passes through it to what is beneath,
Tab passes it by, focus inside it is let go, and a reader is told nothing of it. A control drawn only while it is
wanted, such as a copy button shown while the pointer is over a code block, still has to be found by the keyboard
and a reader, so its box says `reachable_when_faded` (`StyledContainer::reachable_when_faded` from Rust): at any
opacity, it and what it holds are hit by the pointer, reached by Tab and in the reader's tree. When it is wanted
is the region's to say: a box that says `track_revealed:shown` (`StyledContainer::track_revealed` from Rust) writes into the
`bool` signal `shown` whether it is revealed, and what it holds fades by that:

```text
[logic]
let shown = signal(false);

[view]
col track_revealed:shown
    text "{code}"
    row opacity:(if $shown { 1.0 } else { 0.0 }) reachable_when_faded
        button icon:"lucide:copy" label:"Copy" on_press:copy
```

A box is revealed while it is engaged, someone being at it, or while the pointer cannot hover. It is engaged while
any of these holds:

- The mouse is over it, what it holds included. A finger moving over a touchscreen hovers nothing.
- Focus inside it is shown, as after Tab (`focus::shows_focus_within`). A press that takes focus shows none, and
  comes with the pointer over the box, which engages it already.
- A finger pressed in it. It stays engaged until a mouse moves, or
  until a later press lands elsewhere while focus is not inside it, or focus leaves it after such a press.

Where the surface's pointer cannot hover at all (`use_pointer_hover()` reads `PointerHover::Unavailable`), as on
a phone, the pointer could never bring the control into view, so the box is always revealed and the control
always drawn.

A box says `track_engaged:held` (`StyledContainer::track_engaged` from Rust) for the engagement alone, without that last rule:
what keeps something from moving on while it is being read, as a toaster holds its notices' clocks while someone
is at its stack. Both are worked out once per box, from the same reading.

`reachable_when_faded` needs `opacity:` on the same box, a build error otherwise. A toast's dismiss button and the
actions a code view with no header sets in its corner are drawn this way.

## Lists that open from a control

A list that drops from a control is one of two things, and the catalog says which. A `menu` and a
`context_menu` open one panel, a `menu` of `menuitem`s: actions, run when chosen, and the list takes the keyboard
as it opens. A `menu` is called what the control opening it is, its button or a menu bar's item; a `context_menu`, opened by no control, is unnamed. A row with a tick is a `menuitemcheckbox`, one of a set of choices (`toggle:ItemToggle::Radio`) a `menuitemradio`, each
`checked` while the state it is `selected` by is on. A row for a setting that is on or off is given a switch, `toggle:ItemToggle::Switch`, instead of a tick: the same `menuitemcheckbox` with the same state, the switch drawn at its end hidden from readers, and no tick column reserved for the other rows. Committing it leaves the menu open. A `group` with a label is a `group` named by it around its rows, its heading not read a second time. A `submenu` row is a `menuitem` that has a menu and is `expanded` while it shows it, and
the submenu is a `menu` of its own, called what that row is; the deepest panel open holds the keyboard and is the menu's one Tab stop, so Tab never leaves it for a panel the arrows do not walk. The arrow toward where a line reads on (rightward, leftward in a right-to-left surface, whichever side the submenu opened on for room), Enter or Space
open a submenu with its cursor on its first row; the arrow back or Escape shut it and hand the keyboard back to
the panel it opened from; Escape on the first panel closes the menu and gives the keyboard back to what held it
before, the menu's button or, for a context menu, whatever had it. A mouse opens any of them, a `select` too, as its button goes down, so one press chooses: drag to a row and let go. Let go where it was pressed, or within a third of a second, it was a click and the list stays open for another. A finger opens one as it lifts. A context menu asked for from the keyboard —
the context-menu key or Shift+F10 while the keyboard is inside its target — opens under the focused control, or where a widget in the target says (a tree, under its cursor row), with
its cursor on its first row. One asked for with the pointer opens where it pressed with its cursor on no row: a
secondary press, as the button goes down, or on a touch screen a long press, a finger or a pen held still on the target for the theme's
`motion_long_press` (half a second by default) without moving past the tap slop, which a screen has no other
way to ask with. Lifting that finger activates nothing under it, a scroll or a drag started instead never opens
the menu, and the primary button of a mouse held still is a click like any other. What the finger pressed is drawn at rest as the menu
opens, and in a browser neither its own context menu, its long-press callout nor a selection shows over the app's.
The header of a `table`'s sortable, `movable`, `pinnable` or `groupable` column answers each of those ways with a menu of its own,
which sorts by the column either way, adds it to those the rows are sorted by and stops sorting by it, moves it past the
column on either side, as dragging its header does for a pointer, pins it at either edge of the table or lets go of
it, and groups the rows by it or stops, a `status` saying where it stands then or what the rows are grouped by, whatever `context_menu` is around the table. A
`select` is a `combobox` whose list is a `listbox` of `option`s, the select-only combobox of WAI-ARIA: the
keyboard stays on the combobox, and each option is `selected` while it is the bound choice, not while the
cursor is on it. It is named by its label and says the choice it holds as its value. Shut, Down, Up, Enter and Space open the list on that choice, Home and End on the first and last, and a character on the first choice it starts; open, the arrows move the cursor without choosing, Enter, Space, Alt+Up and Tab choose (Tab then moves on, as a field keeps what was typed when it is left), and Escape shuts it with the choice unchanged. A `menu` or a `select` with `search` on, and the `command_menu`,
open with the keyboard in a search field (`textbox`) over their rows, which controls the `menu` or `listbox` of rows
and points at the row the cursor is on as the keyboard stays in it; while nothing matches there is no list, so the
field controls nothing and points at nothing, and the `status` saying so is all there is under it.
A `combobox` is the field typed into itself: an editable `combobox` (`Role::EditableComboBox`, from Rust
`Input::combo_box`) that holds what was typed as its value, opens a `listbox` of its `option`s narrowed to it,
and points at the row the cursor is on while the keyboard stays in it. The list is `multiselectable` when it
keeps several choices, each drawn as a tag with a button named for the choice it removes. While the options
are being fetched, a `status` under the rows says so. It is `role="combobox"` in a document, typed into as a
`textbox` is, and AccessKit's editable combo box on the desktop.

Two relations carry the rest, from Rust `StyledContainer::controls(|| …)` and `active_descendant(|| …)`
(a scroll area takes the second, a `text_input` both as props, and a box in `.rsx` writes them as `controls:` and
`active_descendant:`, as a `scroll` with a `role:` does the second; it makes the box the control, and a `role:listbox` or `role:grid` without it only describes a group of items that are Tab stops of their own): the list a control opened, or the panel a
chosen tab shows (see [Tabs and radio groups](#tabs-and-radio-groups)), or what an open `collapsible` holds, a `group`
its trigger points at, and the row its cursor rests on while
focus stays where it is. The row may sit inside the control or inside the list it controls.

| Target | `controls` | `active_descendant` |
| --- | --- | --- |
| Browser, document (`web-dom`) | `aria-controls`, naming the list by its anchor or by an `id` Telar gives it. | `aria-activedescendant`, naming the row the same way. |
| Desktop | AccessKit `controls`. | AccessKit `active_descendant`. |
| Terminal | Not in the reading. | The reading says `, focused` on the row rather than on the control (`Large, option, selected, focused`). |

Either names nothing when the box it names is not drawn: a shut select controls no list.

A box with no name of its own is called what the control controlling it is when that control is a `combobox` or opens a menu (`HasPopup::Menu`, below): the list a select opens is the select's choices, the menu a menu button or a submenu row opens is that control's. It is `aria-labelledby` naming the control in a document, and the control's name on the desktop and in the terminal's reading.

A control that opens a list also says which kind, so a reader names it before it is pressed: from Rust
`StyledContainer::has_popup(HasPopup::Menu)` on a menu button or a submenu row, `HasPopup::ListBox` on a
select's combobox, `has_popup:menu` and `has_popup:listbox` in a view. It never changes; whether the list is open
now is `expanded(|| …)`, `expanded:$open` in a view. It is
`aria-haspopup="menu"` or `"listbox"` in a document, AccessKit `has_popup` on the desktop, and `, has menu` or
`, has listbox` in the terminal's reading (`File, button, has menu, collapsed`).

## Tabs and radio groups

A set of tabs and a `radio_group` are each read as one set and reached as one Tab stop, on
the chosen item or the first while none is chosen; the arrows move focus from item to item and choose the one
they reach, or in a `tabs` whose `activation` is `Manual` leave that to Enter and Space, so a reader announces each as it is reached (see
[keyboard.md](keyboard.md#groups-that-are-one-tab-stop)). Every item is a control of its own that holds focus,
unlike the rows a cursor walks, and a reader moving to an item gives it focus without choosing it.

| Set | Its box | Its items |
| --- | --- | --- |
| `tabs` | `tablist`, named by `label` | each `tab`, named by its `label`, `selected` while chosen |
| `radio_group` | `radiogroup`, named by `label`, described by its `field` after "Required" while the field is required | each `radio`, named by its `label`, `checked` while chosen, described by the `control_card` it stands in; in a toolbar walked by the toolbar's cursor, so the arrows move it without choosing |
| `toggle_group` | `group`, named by `label` | each `toggle_item`, a `button` named by its `label`, `pressed` while pressed; walked by a cursor, as a toolbar's items are, or by the cursor of the toolbar it stands in, so the arrows move it without pressing |

What a tab shows is its own children, its panel, which `tabs` draws after the bar. The panel shown is a
`tabpanel` called by its tab's name, holding what it shows, and the chosen tab `controls` it, so a reader can go
from the tab to what it shows; a tab not chosen controls nothing, since its panel is hidden or not built yet. The
panel is no Tab stop: Tab goes from the chosen tab, past what stands in the bar's `trailing`, to the first control
inside it, and a reader asking to move to the panel takes the keyboard there too.

| Target | The tab and its panel |
| --- | --- |
| Browser, document (`web-dom`) | `aria-controls` on the chosen tab naming the panel's `id`; the panel a `role="tabpanel"` element with `aria-label` and `tabindex="-1"`. |
| Desktop | AccessKit `controls` on the chosen tab; the panel a `TabPanel` node holding its content. |
| Terminal | The panel is read as `Pricing, tabpanel`, its content inside it; the relation is not in the reading. |

## Navigation menus

A `navigation_menu` is a site's links, not a menu of actions, so a reader meets a `navigation` region named by
its `label` holding a `list` of its items, and nothing of a `menu`'s roles. An item with somewhere to go is a
`link`, `current` while it is the page shown; an item that opens a panel is a `button` named by its label,
`expanded` while its panel shows and then pointing at it (`controls`), with no popup said, as the button of a
disclosure is. Every item is a Tab stop of its own, and the arrows of the bar move between them too.

The panel is a `group` named by its item's label, holding what it shows: the links in it, each a
`navigation_menu_link` called by its label and described by its description, and the headings and regions it holds.
It is drawn over the page and walked right after the item it belongs to, before the next item, as a disclosure's
content follows its button (see [keyboard.md](keyboard.md#where-tab-goes-at-the-ends)): Tab from the item enters it,
Tab from its last control goes on to the next item, Down hands the keyboard to its first control while it shows,
and Escape gives the keyboard back to the item.

## Sidebars

A `sidebar` is a landmark beside the page's, a `navigation` region named by its `label` unless its `landmark:` says it
is a `complementary` one, and the page it stands beside is the `main` region. Its rail, the splitter that resizes and
folds it, is the last thing in it, so nothing lies between the two. On a narrow surface a modal `dialog` of the same
name holds the region instead, and the page behind it is not read. Folded away it is out of the tree, and folded to a
strip of icons it stays, every item still named by its words, which its tooltip shows and a reader is not told a
second time.

A `sidebar_trigger` is a button `expanded` while the sidebar is open, which `controls` it. Folding the sidebar away
with the keyboard inside it takes the keyboard to its trigger.

A `sidebar_item` is a link, or a button where it goes nowhere, `current` on the page shown. A `sidebar_group` is a
`group` named by its heading, which is not read a second time, or is a button `expanded` or not over a collapsible
one. An item with a level under it is `expanded` or not and points at a `group` of the same name: the item itself
where it goes nowhere, and where it is a link a button of its own after it, called by the item's name. Each item is a
Tab stop, as a page's links are, and the up and down arrows, Home and End walk them as well; the arrow toward where a
line reads on opens the level under an item, and the one back shuts it. A count at an item's end says what it counts
through its own name (`tag label:"3" a11y_label:"3 unread"`), and its action is drawn only when wanted and reached all
along (see [Controls drawn only when wanted](#controls-drawn-only-when-wanted)).

## Menu bars

A `menubar` is a bar of `menu`s, an application's File, Edit and View: a `menubar` named by its `label`, one Tab
stop, whose items are the menus' triggers, each a `menuitem` that has a menu and is `expanded` while it shows it,
rather than a button. The bar keeps focus and points a reader at the item its cursor rests on, as a toolbar does:
the arrows along the bar (Left and Right, swapped in a right-to-left surface, where the bar is laid out from the
right) move the cursor and wrap at the ends, Home and End go to the first and last, passing over a disabled item.
Down, Enter or Space open the item's menu, Down with its cursor on the first row, and Escape shuts it and hands
the keyboard back to the bar, its cursor on that item. Inside an open menu the arrows along the line open and shut
a submenu where a row has one, and otherwise shut the menu and open the one beside it, taking the keyboard there.
F10, from anywhere on the surface, brings the keyboard to the bar's first item and shuts a menu open. With one
menu open, the pointer reaching another item opens that one at once in its place; one menu shows at a time.

A bar's menu is the one menu that shuts nothing out: the bar beside it has to stay reachable for the arrows and
the pointer to move between menus, so the page stays heard and reached by the pointer while it shows, and Tab goes
on from it past the bar, shutting it as the keyboard leaves. A press anywhere but on the menu or its item shuts it.

| Target | A menu bar |
| --- | --- |
| Browser, document (`web-dom`) | `role="menubar"` with `aria-label` and `aria-activedescendant` on the item its cursor rests on, each item `role="menuitem"` with `aria-haspopup="menu"` and `aria-expanded`. |
| Desktop | AccessKit `MenuBar`, holding `MenuItem`s that have a menu popup. |
| Terminal | `Editor, menubar`, holding `File, menuitem, has menu, collapsed`. |

## Hover cards

A `hover_card` is extra content about its trigger, a person behind a link or an avatar, shown while the pointer or
the keyboard rests on the trigger or while a long press or its `held_open` holds it. The trigger is read as itself
alone: nothing the card says describes it, and it is told of no popup and no expanded state, since a press on it
does what it does without the card. The card is a `dialog` called by its `label` that shuts nothing out and leaves
the keyboard where it is: a disclosed layer (see [keyboard.md](keyboard.md)), so while it shows its controls come
right after the trigger's in the Tab order and in the reading, it stays while the keyboard is inside it or in a layer opened from
a control it holds, such as a menu, and Escape puts it away and gives the keyboard back to the trigger.

A reader or a keyboard that never waits on the trigger never meets it, and neither does a finger that never holds
it, so everything a card holds has to be reachable another way, on the page its link leads to above all. On a
surface narrower than the theme's `breakpoint_narrow` it shows only while held, on a sheet over a scrim, and is
still the same dialog.

| Target | A hover card |
| --- | --- |
| Browser, document (`web-dom`) | `role="dialog"` with `aria-label`, not `aria-modal`, placed right after the trigger's element; the trigger carries no `aria-describedby`, `aria-haspopup` or `aria-expanded` for it. |
| Desktop | AccessKit `Dialog`, not modal, holding what it shows. |
| Terminal | `Mira Okafor, dialog`, holding what it shows, read after its trigger. |

## Pagination

A `pagination` is a way through pages of results, so a reader meets a `navigation` region called by its `label`,
"Pagination" in the reader's locale unless the call names it, holding a `list` of its controls: Previous and Next,
named "Go to previous page" and "Go to next page" while they draw "Previous" and "Next", or both
by `previous_label` and `next_label` where those are given, and each page by its number, "Page 3", the page shown heard as the current page.
With `to` they are links to their pages, and buttons otherwise. The ellipsis standing for pages left out is drawn
alone and not heard. Every control is a Tab stop of its own; Previous is disabled on the first page and Next on the
last, and one that turns disabled under the keyboard hands it to the page shown, or to the other arrow where no
numbers are drawn, so the keyboard stays in the pagination. On a narrow surface Previous
and Next draw their arrows alone and keep their names.

## Breadcrumbs

A `breadcrumb` is the path to the page shown, so a reader meets a `navigation` region called by its `label`,
"Breadcrumb" in the reader's locale unless the call names it, holding a `list` of its crumbs from the top of the
path down. A crumb with `to` is a link to the page of its level, one with only `on_press` a button, and one with
neither its words. The last crumb is the page shown: a list item named by its words and heard as the current one,
never a Tab stop, whatever it was handed, so Tab goes from the first level to the last one above it and out. The
separators between crumbs are drawn alone and never heard. Where the crumbs do not all fit, the ones left out stand
behind a button named "Show path" in the reader's locale, heard as opening a menu, whose rows are those crumbs in
order, a crumb that goes nowhere a disabled row; choosing one follows it and hands the keyboard back to the button.
The page shown cut short with an ellipsis keeps its whole words as its name, and shows them in a hint as the
pointer rests on it. A crumb set in a menu's `trigger` is the button that opens it, heard as one that opens a menu,
and the page shown set there is that button marked current.

## What a modal layer shuts out

A layer that holds the keyboard inside itself shuts the rest of its surface out for a reader as it does for Tab:
the catalog's `dialog`, `drawer` (but for a modeless one, below) and `command_menu`, and also a `menu` (but for one in a `menubar`, above), a `context_menu`, a submenu and the list a
`select` opens. From Rust it is an `Overlay::new`, or an `Overlay::dismissable` of `Modality::Modal`, and its rule
is the one `focus` already walks Tab by: only the topmost layer that is up is reachable, and a layer opened from a field inside a
dialog shuts the dialog out too.

The page behind it stays still as well: the wheel, and on a touch screen a finger, scrolls what scrolls under it
inside the layer and nothing behind the layer, at the end of its travel too, and a file dragged over the window
lands on what the layer holds or on nothing. In a document each box of the layer says so to the browser, which would
otherwise go on to scroll the page.

Menus are included on purpose. WAI-ARIA's menu button does not make the page inert, and a browser's own menus do
not, but a Telar menu holds the keyboard until it closes, as Tab closes it, and its backdrop takes every press
outside it. What the
keyboard and the pointer cannot reach while it is open, a reader is not offered either: one rule for every layer
that traps, rather than a page a reader can wander through and nothing else can.

A dialog that asks for an answer before work goes on is an `alertdialog`, as the catalog's `dialog` of kind
`DialogKind::Alert` is: it is a dialog in every other way, and a press outside it does not put it away
(`PressAway::Holds`), while Escape and Back still do. Whoever opened a dialog may hold it open as any of these asks it to close (see
[navigation.md](navigation.md#asking-before-an-overlay-closes)): a reader is told of the question asked over it, and
is back on the control it left once that is answered.

The control a layer was opened from stays (`Overlay::owned_by`): a menu button keeps saying its menu is expanded,
and a select's combobox keeps the keyboard and points at the option its cursor is on. A tooltip, a toast and a
layer fixed over the page hold nothing and shut nothing out.

On a surface narrower than the theme's `breakpoint_narrow` a `popover` (and so a `color_input`'s picker), a `menu`,
a `context_menu`, each submenu and the list a `select` opens stand on a sheet pinned to the bottom of the window
rather than beside their control (see [themes.md](themes.md)). The sheet adds nothing a reader hears: the panel is
the same dialog, menu or listbox by the same name, the keyboard lands where it lands beside the control, and the
layer is the same modal one, so nothing is announced twice. Its grab handle is hidden from a reader and is no Tab
stop: it is a grip for the pointer, and Escape and the panel's own controls do everything it does. A submenu opens
on a sheet of its own stacked over its menu's, and closing it leaves the menu's sheet and the keyboard on its row.
A window resized across the breakpoint while a panel is open moves the panel between the sheet and its place beside
the control without building it again: its controls keep their identities, the keyboard stays on the control that
held it, a select's search and cursor and a submenu open stay as they were, and a reader is told of no new dialog or
menu, only of the panel's new place. A `dialog` told `narrow_form:DialogForm::Drawer` does the same between its centered card and its sheet: the same dialog by the same name, the keyboard where it was.

A live region stays too: a box whose role is `status`, `log` or `alert`, and what it says, are read whatever layer
is up, so a notice arriving while a dialog is open is still announced. Only what it says stays: the controls
inside it, a notice's action and dismiss buttons among them, are out of reach with the rest of the page, as Tab
already has them.

| Target | While a modal layer is up |
| --- | --- |
| Browser, document (`web-dom`) | `inert` on every box of the surface beside the layer, the control it was opened from and the live regions, written as high up as it can go: the page's outermost box, or the boxes beside the path down to them. Inside a live region only its controls go inert. A scrolling box on that path, which cannot be inert, stops scrolling where it is (`overflow:hidden`). A `dialog` or an `alertdialog` inside the layer says `aria-modal="true"`. Both go when it closes. A layer in a surface drawn inside a frame shuts out only that surface, since each surface holds its own keyboard. |
| Desktop | The controls behind it were already left out of the AccessKit tree; the text and the named boxes behind it are left out too, but for those inside a live region, and a dialog inside it, an alert dialog (AccessKit `AlertDialog`) as much as any other, is AccessKit `modal`. |
| Terminal | The reading is the same snapshot, so what is behind it is not in the reading, but for what a live region says. |

## A layer that leaves the page usable

A layer can take the keyboard without holding it: a panel worked on beside the page, such as the catalog's `drawer`
or `popover` with `modality:Modality::Modeless`. From Rust it is an `Overlay::dismissable` of `Modality::Modeless`, `overlay
modality:modeless` in `.rsx`. It takes the keyboard as it opens and gives it back as it goes, as a modal layer does,
and Escape and Back close it while the keyboard is inside it or on the control it was opened from, which keeps the
keyboard, leaving them to the page while the keyboard is anywhere else on it. Escape in a field inside it hands the
keyboard to its dialog, which a reader hears focused, so a second Escape closes it.
It shuts nothing out: a reader still hears the page beside it, and a dialog inside
it is a dialog that is not modal. Only a press on its own boxes is its own, and so are the wheel, a finger and a file
dragged over them, which neither scroll the page nor land on it; a press anywhere else reaches the page,
and puts the layer away too only where it asks to be (`PressAway::DismissesOnPress` or `DismissesOnRelease`), a press
on the control it was opened from excepted, which closes it with its own press. Tab walks out of it into the page and back, its controls coming
after the page's (see [keyboard.md](keyboard.md#where-tab-goes-at-the-ends)).

| Target | While a modeless layer is up |
| --- | --- |
| Browser, document (`web-dom`) | Nothing is inert, and a `dialog` inside the layer carries no `aria-modal`. The layer comes after the page in the document, where the browser's Tab and a reader's browse order meet it. |
| Desktop | The page stays in the AccessKit tree, and a dialog inside the layer is not `modal`. |
| Terminal | The reading holds the page and the layer, the dialog read as a dialog. |

## Notices

A `toaster`'s stack is a `status`, named by the localized `Notifications`, there before any notice arrives so a
reader hears each one as it comes. A notice's tone is the shared `Tone`, and what it says beyond its color is one
rule for every component that tells the person something: `Info` and `Success` are heard when the reader is next
quiet, as part of the stack; `Warning` and `Danger` make the notice an `alert`, heard at once over what the reader is
saying (`Role::live` reads assertive). The tone is part of what is heard, not only the color and shape of the sign
before the notice: the notice is read as its name, the tone's localized word then its title and message, as in
`Error: Export failed. The PNG could not be written.` Every other tone names no intent: `Neutral`, a new notice's, for
one with nothing to say beyond its words, `Accent`, `Ink` or a color of the caller's draw no sign and are heard with no
tone's word, when the reader is next quiet; an `Accent` or a caller's color is drawn as a stripe along the notice's
start edge, a color and nothing a reader must hear. A notice changed with `Toasts::update` says what it says now in a node built
afresh, so a reader hears it as a notice just posted, a status or an alert by its new tone. A loading notice
(`ToastEnd::Loading`) is neutral, whatever its tone: it is heard in the stack's status with no tone's word, its title
and message alone, and its spinner is drawn in the ink of its text.

A notice with an action (`ToastEnd::Action`) never puts itself away: reaching its control can take a reader longer
than any timeout, and neither does one loading (`ToastEnd::Loading`), which waits for the update that says how the
work went. The action is a control of the caller's, built with the handler that puts the notice away, so it brings
its own name and is a Tab stop of its own. One on a clock (`ToastEnd::After`) holds it while the pointer rests on the
stack, while the keyboard is on one of its buttons, while a modal layer is up (`focus::modal_layer_up`), so a
notice that arrives behind a dialog is still there when the dialog closes, and while nobody can see the application, its window minimized or its page in another tab.

F8 brings the keyboard to the newest notice from anywhere on the surface while no modal holds it, and back to where it was when it is on a notice
already. As the notice the keyboard is on goes, the keyboard moves on to the one after it, or the one before, and once
none is left back to where it was before it came to the stack, so clearing the stack by keyboard never strands it. A notice put
away with a press gives the keyboard back at once, since the next one would hold its clock with nobody at it. A notice is
also swiped away to either side, which its dismiss button does for whoever does not swipe. What took a notice down is told to its
`on_close` (`Toast::on_close`).

The newest notice always shows at once. Past the toaster's `max_visible`, the oldest shown steps out of view without
being dismissed: it is out of the tree, a reader hears none of it and Tab passes it by, and its clock is stopped. It
comes back in its place, with the time it had left, once a newer one goes.

A notice's dismiss button is drawn only while the pointer is over the notice or the keyboard is inside it, its room
kept while it is not. It is a Tab stop, in the reader's tree and pressed where it stands all the while: its box is
faded rather than taken away (see [Controls drawn only when wanted](#controls-drawn-only-when-wanted)).

In a play the page behind a modal layer is not in the tree either; a tap that puts the layer away is
`click_outside` (see [previews.md](previews.md#play)).

A `notice` stands in the page rather than in a stack, and follows the same rule for its tone and its words: read as
one run of words, the tone's word first, its icon or the tone's mark hidden, so what a tone means is never its color
alone. One already in the page is a note: it has no live role, is read in its place and says nothing on its own,
however urgent its tone, since a page that opens on a warning should not interrupt a reader with it. One shown in
answer to something the person did (`announced`) is a live region from the moment it appears: a `status` for
`Neutral`, `Info`, `Success` and the colors that name no intent, an `alert` for `Warning` and `Danger`, heard again
each time what it says changes; a tone changed while it is shown rebuilds its words, so a notice turned to a warning
interrupts a reader as a new alert would. Its `action` and its Close are controls of their own after its words, outside
the region, so what is announced is the words alone; the Close is named by the localized `Close` and hides the notice,
writing false to its bound `open` as a dialog's Close does to its `open`, then runs `on_close`. One handed
`on_press` is pressed anywhere on it, as a `card` is, and read as one button named by those same words, inside the
region of one that is announced. Cut to a few lines by `title_max_lines` or `message_max_lines`, it is still heard
whole.

A `telar-components` `empty_state`, what stands where there is nothing yet, is read in place: its title as a
heading of its `heading_level` where it is a whole page, and as words otherwise, then what it describes and the
controls that fill it. One that appears in answer to something the person did, a filter that left nothing, sets
`announced`: its title alone is a `status` from the moment it appears, so what is announced is the title and never
its controls. A list, a tree or a table says the title of the one it shows in a status of its own that is there all
along instead, and a search that finds nothing shows one announced, so the title is heard once either way.

What a row of a `tree_view` draws is not heard beside its name, but for the field its name is edited in: a text field named by
the node's label, "Name" for a node proposed with none, inside the row. A name refused marks it invalid, describes it by the
reason and announces the reason. A box that only repeats the control around it until it holds a control of its own
says so with `a11y:((!$editing).then_some(A11y::Hidden))`, and `.a11y(…)` in Rust says the same.

A `telar-components` `activity_item`, one step of work on a line, is read as its `label`, described by its
`detail`; the icons in its slots and the words it draws are not heard beside it, and one drawn as an `icon` alone is a
picture named by its label. On its own it is words and no Tab stop; with `to` it is a link named by its label, "…
(external link)" where it leaves the application, with `on_press` a button, and in a `trigger` the button that opens
what the component shows; such a control is heard disabled, and takes no press, while it is `disabled`. Its `status` is never its color alone: its words say how the work went ("Failed to run
tests"). A running item is a `status`, so a reader hears it as it appears and each time its label changes with
nothing round it, and it stays one once it has run, so the words it ends on ("Ran 42 tests") are heard too; its
detail, a duration counting up, is left out of what is announced. A control is held inside a `status` of its own
instead, a region with no name that says nothing of its own, so a reader hears the control once and its new name as
it changes, as a change inside the region; the region stands from the start wherever the status can ever read
running, since a region is known to a reader before it changes and rebuilding the control would take the keyboard from
it, and a control whose status is fixed and not running stands in none. An `activity` adds nothing a reader hears, unless it
is `announced`: it is then a `log`, whose new items a reader hears once each as they are added.

A `telar-components` `attachment` is a `card` named by the file's name, which is never a heading, since a file is no
part of the page's outline: standing alone, a group named by it; in an `attachment_group` or a `file_input`'s list of
files, an item of that list named by it; pressed as a whole (`to`, `on_press`, a `trigger`), one link or button
described by what is said under the name. Its picture is not heard.
Its status is never its color alone: "Uploading…" or "Processing…" stands under a name that shimmers, and a failure
says why there, its `error` or "Upload failed", beside the danger tone. While it uploads with a `progress`, a
`progressbar` named "Uploading sales.pdf" says how far. An attachment whose status is bound stands from the start in a
`status` with no name, so a reader hears what is said under it change. Its remove and retry buttons are named for the
file, "Remove sales.pdf" and "Retry sales.pdf", the retry button there only while it has failed. An
`attachment_group` is a list named by its label; where nothing in it takes the keyboard and it runs past its end, its row is a Tab
stop named by the same label, which the arrow keys scroll.

## A part of a live region kept quiet

What changes in a `log` is announced, which suits a message that arrives whole. An answer still being written would
be read piece by piece, each word it gains said over the last. `silent:` on a box keeps what changes inside it from
being announced for as long as it reads true, though the box sits in a live region:

<!-- rsx
[logic]
#[derive(Clone, PartialEq)]
struct Reply {
    id: u32,
    text: String,
    writing: bool,
}
let replies = signal(Vec::<Reply>::new());
-->
```rsx
col role:log
    for reply in $replies key reply.id
        col silent:(reply.get().writing)
            text "{$reply.text}"
```

What the box holds is still read where it stands, by whoever goes to it. When `silent:` reads false what was written
meanwhile is not said, and what changes from then on is announced as before; to have an answer read once it is whole,
say it through a `status`. It only silences: a box that announces is one whose role does, and a live region inside a
silent box, a `status` saying the answer is done, still speaks, since the nearest setting decides. From Rust it is
`Accessible::silent(|| …)`.

| Target | A silent box |
| --- | --- |
| Browser, document (`web-dom`) and canvas (`web`) | `aria-live="off"` on its element, which wins over the region around it. |
| Desktop, Android | AccessKit's `Live::Off` on its node, or on the nodes of the text in it when it has none of its own. |
| Terminal | Nothing to keep quiet: the plain-text reading announces nothing. |

## Where an item sits

A list or a tree that builds only the rows on screen leaves a reader counting a screenful, so each row it builds
says where it sits among them all: from Rust `StyledContainer::positioned(SetPosition { level, position, size })`,
the first two each a `NonZeroU32` counted from one, or `positioned_by(|| …)` for a box that is no control and whose place
changes, such as the header row of a table; in a view, `positioned:` reads it as it changes, on a row of a `virtual` loop. A target says only the numbers the row's role takes (`Role::positioning`):

| Role | Browser, document (`web-dom`) | Desktop | Terminal reading |
| --- | --- | --- | --- |
| `treeitem`, `listitem`, a `treegrid`'s `row` | `aria-level`, `aria-posinset`, `aria-setsize` | AccessKit level and position in set, from zero | `level 2, 3 of 7` |
| `option`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `radio`, `tab`, `article` | `aria-posinset`, `aria-setsize` | Position in set, and the set's size on the node holding it | `3 of 7` |
| `row` of a `grid` or a `table` | `aria-rowindex`, and the `grid` or `table` it is in `aria-rowcount`: the row's `size`, its header row included | Row index, and the grid or table it is in its row count | `1 of 501` |

A `size` of `None` is a set nobody counted, as the rows of a server that only says whether there are more: a document
writes `-1`, the desktop leaves the count out, and the terminal says the place alone (`42`). A `table` holding a page of
rows is told so with `rows_before` and `rows_total`.

Any other role says none of them. `tree_view` says it for its rows, `list` for its options or its grid's rows, `table`
for its rows, its header row first, and `code_view` for its lines, a list whose items are its rows.

A `table` whose rows hold others is a `treegrid` once a cursor walks it: each row says how deep it is, its place among
the rows beside it and whether it is open, and its header row, which is none of them, says no place. Read with a
reader's own table commands it stays a `table`, every row shown counted among them all, and the mark that opens a row is
a button named as its row is that says `aria-expanded`. What a row holds to show under it, a `table_row_panel`, is a
row of one cell inside it, which the arrows go through and whose controls are worked as those of any cell are. The row
over a group of a table's rows is a row that opens, named by what those hold and how many they are (`Music, 3 rows`),
its first cell a `rowheader`, which Enter, Space or a press shuts and no choice takes. The
row of a table's `totals` is its last, a row like the others named `Total`, counted after them on every page.

A `group` with a `label` in a `list`, a `select`, a `combobox`, a `menu`, a `context_menu` or the `command_menu` is
a group named by its label around its rows, and each row counts its place among the group's rows alone (`2 of 3`
inside `Darken, group`). The heading drawn over the rows is not read a second time, and no row is described by it.
The group is a box of its own around the rows of it that are built (`VirtualList::grouped` from Rust), so it is
there however far the view has scrolled from its heading, and a group none of whose rows is built is not there:

| Target | A group of rows |
| --- | --- |
| Browser, document (`web-dom`) | A `div` with `role="group"` and `aria-label`, holding its options or menu items. |
| Desktop | AccessKit's `Group`, with its label, holding its rows, and the size of their set. |
| Terminal | `Darken, group`, its rows inside it. |
| Android | A group holding its rows. |

A group with no `label` draws no heading and is no group a reader hears: its rows are only counted apart from the
ones around them. A `group` holds rows, never another `group`, which is refused where it is written.

A box that says where it sits is a node of the desktop tree and the terminal's reading even when it is no control
and has no name, such as a table's header row: its place is something only it can tell a reader, so it is read as
its role and its place (`row, 1 of 501`), with an empty name. The controls and the text inside it are read inside
it and keep their own names; none of their words becomes its name. Only a place its role takes earns that: an
unnamed box with no place, or with a place its role does not take (`Group`), says nothing a reader would hear and
is left out, so a list of plain `listitem` wrappers does not fill the tree with empty items (a structure such as
a `list` or a `grid` is the exception: see [The desktop tree](#the-desktop-tree)). On a raster frame the place travels on
the box's element beside its role, as the snapshot reads both along the frame's nesting.

## Lists that take several rows

A `list`, a `tree_view` or a `table` bound to a `Selection::Many`, or a signal of a `Vec` of keys, takes any
number of rows and says so, `multiselectable` in a view, from Rust `StyledContainer::multiselectable()` or `LayoutScrollArea::multiselectable()` on
the list box, tree or grid. Every option or row still says whether it is chosen with `toggled`, the ones left out
included.

| Target | A control that takes several rows |
| --- | --- |
| Browser, document (`web-dom`) | `aria-multiselectable="true"` on the `listbox` or `grid`, beside `aria-selected` on each `option` or `row`. |
| Desktop | AccessKit `multiselectable`. |
| Terminal | `, multiselectable` after the role (`Recipients, listbox, multiselectable`). |

A press or Enter chooses a row on its own; Ctrl with a press (Command on a Mac) or Space adds the row or takes it
away; Shift with a press, an arrow, Home, End, Page Up, Page Down or Space chooses the run from the active row, the
one last pressed, toggled or walked to without Shift, which the bound `active` signal holds; Ctrl+A (Command+A)
chooses every row, or none once all are.

Choosing a row is not acting on it. Enter on a row, or a second press on it soon after a first, each choosing it
alone, activates it as well, which the component tells its `on_activate`; Space and every press with a modifier only
choose. A disabled row, a table's header and a branch of a tree that does not choose branches are never activated: a
press or Enter opens or shuts such a branch instead. A row's `detail`, the quiet text at its end, is read as its
description, after its name.

A list, a tree or a table with no rows shows a `telar-components` `empty_state` beside the list box, the tree or the
grid rather than inside it, which holds nothing but its rows: the one written in its `empty` slot, which holds an
`empty_state` and nothing else, else one titled by the localized "Nothing to show". A search that finds nothing, in a
menu, a select, a combobox or the command menu, likewise shows the one written in its `empty` slot, else one titled by
the localized "No results". It says that title in a `status` of its own that is there all
along, holding nothing but those words, so a reader hears it as the last row goes, and reads what the empty state
describes and offers in place after it; the list and
the tree keep a row's height, the table its header, so the control still has a box to hold focus in. With no row for the keyboard's cursor to rest
on, a list or a tree wears the ring on its own box, and a table on its header, so the keyboard still shows where it is.
A menu marks the row its cursor is on with the keyboard's ring as well as the pointer's wash while the keyboard shows
focus there; a menu a press opened shows no ring, as a press that hands focus on shows none. Where the keyboard stays
in a control beside the rows, a select's combobox, a combobox's field or the search field of a menu, a select or the
command menu, that control keeps its ring and caret and points at the row as its active descendant, and the row wears
only the pointer's wash. The list a select opens is called what the select is called.

A `table` column that is `resizable` holds a splitter on its header's inline-end edge, or on its inline-start one while
the column is pinned at the end of the view, the catalog's `resize_handle`, named for the column ("Resize Name column")
and reading its width and its narrowest: a Tab stop after the table's own, stepped with the arrow keys and taken to its
narrowest with Home. The header is named by its column alone, so a document does not read the splitter's name into it.

A `drawer` with `handle:true` holds a splitter on its panel's open edge, named by the localized `Resize` unless
`handle_label` names it, lying across the way the panel moves and reading how much of the window the panel covers,
out of 100. It is the panel's first Tab stop, its last for a drawer above, whose open edge is at the bottom. The
arrows along the way the panel moves step it between the drawer's `snaps`, the one pointing away from the drawer's
edge showing more; Home takes it to the least shown and End to the most, a reader's increment and decrement step it
the same way, and Escape on it closes the drawer as anywhere inside it. The panel moves with a pointer or a finger
too: a swipe toward the drawer's edge, on the handle or anywhere on the panel, follows the hand and, let go of,
settles at the nearest snap point or puts the drawer away (see [animations.md](animations.md)). A swipe that starts
on content that can still scroll that way scrolls it instead, so the panel moves only once the content is at its
end.

## Tables read and tables walked

A `table` is one of two things to a reader, decided by what its caller hands it. Handed a `selection`, an
`on_change` or an `on_activate`, its rows are things a person chooses or acts on, and handed a `cell_selection` or an
`on_cell_selection_change` its cells are, so it is a `grid`: one Tab stop
whose cursor walks from cell to cell, each a `gridcell`, building only the rows on screen and the cursor's. Handed
none of them, it is a `table` a reader walks with its own table commands: no Tab stop of its own, each cell a `cell`
read as the words it shows, and every row built, since those commands reach only rows that exist and a reader moving
through a table tells the application nothing. A sortable column's header there holds a button named by the column, a Tab stop of
its own, and the header says which way the rows are sorted (`aria-sort`, `sorted:` in a view) though it is no control.

In either one, the column whose cells say what each row is about takes `heads_rows`: its cells are `rowheader`s, which
a reader going down another column reads before each value, and the row is named by them. A table with no such column
names no row, and a reader hears each value under its column alone.

Where cells are chosen, each says whether it is, a row's header included, and no row does; the grid says several can be.
A reader is told how large a range is once it settles, "3 rows by 2 columns", and not at each cell it grows by. What a
pointer does to them the keyboard and a finger do too:

| | Mouse | Keyboard | Finger |
| --- | --- | --- | --- |
| One cell | A press | The arrows, or Space | A tap |
| A range | A drag, or Shift with a press | Shift with the arrows, Home, End, Page Up and Page Down; with the primary modifier too, to an edge | Held on a cell, then dragged; one that moves at once scrolls |
| Another range, or one taken away | The primary modifier with a press or a drag | | |
| A column | "Select column" in its header's menu | Ctrl+Space, or that menu | That menu, from the header held |
| A row | | Shift+Space | |
| Every cell | | The primary modifier with A | |
| The cursor's cell alone | A press | Escape | A tap |
| Copying them | A menu's `EditCommand::Copy` | The primary modifier with C | That menu, from a cell held and let go of |

A reader is told once they are copied.

| Target | A table read rather than walked |
| --- | --- |
| Browser, document (`web-dom`) | `role="table"` holding `row`s of `columnheader`s, `rowheader`s and `cell`s, with `aria-rowcount` and each row's `aria-rowindex`. |
| Desktop | AccessKit `Table`, its rows, `RowHeader`s and `Cell`s, with the row and column counts and indexes a grid has. |
| Terminal | `Plans, table`, then each row's cells by their words. |

On a surface narrower than the theme's `breakpoint_narrow`, a `table` whose columns take a `narrow:` place, or whose
rows draw themselves in a `narrow` slot, is drawn as a list and is still the table or the grid it was. Each row holds a
cell for each column, those drawn first and then the others, which are heard and not seen, and the `columnheader`s are
there in the same order, saying which way the rows are sorted, though no header is drawn. Since there is none to press,
a button before the rows opens the menu of every column the rows can be sorted or grouped by; it is named by the first
they are sorted by ("Sort: Size") and described by all of them and which way each goes. The cursor of a grid walks the
cells that are drawn, never one that is not, nor the headers. The keyboard stays in the table as the surface crosses
the breakpoint: on the same row and cell, on the row's first where the list does not draw that one, and from a control
of the header on the button, and back.

## Rows that hold an action or a link

A row a person chooses holds nothing else a reader can press: an `option` or a `treeitem` takes no control inside
it. So a `list` any of whose items holds an `action` or goes somewhere with a `to`, and a `tree_view` handed an
`action`, are grids instead, decided by what the caller hands them as a `table`'s role is. A list's grid is a `grid`
of `row`s, a tree's a `treegrid` of `row`s that say their level, their place and whether they are open, as its items
would. Each row holds a `gridcell` named by the row's label, which the cursor chooses the row from (holding the link
of an item with a `to`, and a tree's checkbox, a `checkbox` there since a grid's row carries no check), then a
`gridcell` for each control of the action, named by it as a `<td>` is by what it holds: each control written in the
`action` slot is a cell of its own, and one box holding two controls is refused as the row builds, the error naming
the fix. Every control a person presses joins the grid this way, a `button`, a `switch`, a `checkbox`, a `link` or a
filter `tag` alike (`PartMember`, see docs/plugins.md), and so does a control that types or walks keys of its own, a
text field, a number input, a slider, a select, a combobox, a radio group, a toggle group or a date, time or color
input: none is a Tab stop beside the grid.

The grid stays the one Tab stop: the cursor walks onto each control itself, so a reader hears it by its own role and
name, and Enter or Space presses it without choosing the row, as a press anywhere on its cell does. Left and Right
walk across a row that holds actions, a list's going on to the next row or back to the one before at either end and
a tree's opening and shutting its branches from the node's cell first; Up and Down keep the column, resting on the
nearest control a row has there; Home and End go to the row's first and last cell, and with Ctrl or Command to the
first and last row, as in a table walked as a grid. A disabled row's content cell is passed over, and heard
disabled, while the controls of its action stay as they are, so the cursor stops on those that are not disabled; a
disabled control is passed over wherever it stands. A reader that moves to a control itself, as a desktop reader's
own navigation does, moves the grid's cursor onto its cell and the keyboard onto the grid, as a toolbar's item does,
and a hint around a control shows while the cursor rests on it, as it shows for a focused control. A list's groups
are `rowgroup`s named by their headings, the rows inside them keeping their places among all the grid's.

A control that keeps the keyboard is a cell the grid enters, as an editable cell of a grid is. While the cursor rests
on it a reader hears the control it would enter, by its role, name and value: a radio group's checked radio, a
field's text. Enter or F2 hands that control the keyboard (Space does nothing there), and so does a press anywhere on
the cell or on the control, and a reader moving to it; the cursor stays on the cell while the control has the
keyboard, which then works the control's own keys, the arrows included. Escape hands the keyboard back to the grid
with the cursor on that cell, once whatever the control opened, a select's list or a date's calendar, has closed
first. Tab walks the cell's controls in place and goes on past the last to whatever follows the grid, and Shift+Tab
before the first comes back to the grid, so nothing traps the keyboard there; outside, those controls are no Tab
stops (`tabindex="-1"` in a document). A row rebuilt or taken away while its cell has the keyboard leaves the
keyboard with the grid, its cursor on the row that took that one's place. One box of an action holding a control
the grid presses beside one that keeps the keyboard is refused as the row builds, as two pressed controls are, and
so is a `date_picker`, a whole calendar, which does not fit in a row: a `date_input` does.

The cells of a `table` walked as a grid hold controls the same way, whatever a `cell` draws: its one button, switch or
link is pressed from the grid with the cursor on it, and a field in it is entered with Enter or F2 and left with Escape.
A cell holding several controls is entered too, Tab going from one to the next, rather than refused, since a table has a
cell for each of its columns and no other place for them. In a table that is only read they stay Tab stops of their own.

A toolbar walks its items with a cursor the same way, and a hint around an item shows while that cursor rests on it,
as in a grid; the cursor moving on hides a hint the pointer raised on another item, as focus moving does. A control
that keeps the keyboard, a field or a thumb of a `slider`, is an item the toolbar enters as a grid enters such a cell:
Enter or a press hands it the keyboard, Escape hands it back, and Tab from it leaves the toolbar. A `date_picker` is
refused there as it is in a row.

| Target | A list holding an action, a tree handed one |
| --- | --- |
| Browser, document (`web-dom`) | `role="grid"` or `role="treegrid"`, rows `role="row"` (a tree grid's with `aria-level`, `aria-posinset`, `aria-setsize` and `aria-expanded`), a list's groups `role="rowgroup"` with `aria-label`, cells `role="gridcell"`, and `aria-activedescendant` on the control the cursor rests on. |
| Desktop | AccessKit `Grid` or `TreeGrid`, its `RowGroup`s, `Row`s and `GridCell`s, the grid counting the rows inside its row groups. |
| Terminal | `Libraries, grid`, then `Brand kit, row`, holding `Brand kit, gridcell`, `Sync Brand kit, gridcell` around `Sync Brand kit, switch` and `Remove Brand kit, gridcell` around `Remove Brand kit, button`. |

## Cards pressed whole

A `telar-components` `card` handed `to` or `on_press`, or set in a `trigger`, is pressed anywhere on it, yet a
reader hears one control: its title, a link where it goes somewhere (named an external link where that is outside
the application) and a button otherwise, described by the card's description, which is drawn and not read again.
It is no section and its title no heading, since a control does not hold the parts of a page. A control holding
other controls is no structure any target can say, so the card's title is the control, and the card rings it and
passes it every press that nothing inside the card takes; the controls in its `action`, its body and its footer
are pressed on their own and are Tab stops of their own after it. A card pressed whole cannot be built without a
`title`, the only name it has. `disabled` makes the title control unavailable, heard so and passed by Tab, and no
press anywhere on the card reaches it; `loading` keeps it a Tab stop that is heard busy and takes no press, a spinner
in place of its icon. A call's `role:listitem` sets such cards in a list of the caller's, each the item it is.

```text
card title:"Summer fair poster" description:"Edited 2 hours ago." to:poster
    button slot:"action" label:"Share"
// "Summer fair poster, link, Edited 2 hours ago." then "Share, button"
```

## Rows that open what a trigger shows

A `list` set in the `trigger` slot of a `menu`, a `popover`, a `dialog` or another component that opens something
makes each of its rows a control that opens it, and neither an `option` nor a `listbox` can say what it opens or
whether that is open. So there the list is a `group` named by its label, of a `button` per row, each named by its
label and described by its detail, saying what it opens (`aria-haspopup`), whether that is open and which box it
is while it is. Choosing stays what it is in a list box: the group is the one Tab stop, its cursor walks the
buttons with the arrows, Home, End, Page Up, Page Down and type-ahead, and a press, Enter or Space chooses the row
and opens or shuts what the trigger opens. The chosen row is the current one of its set (`aria-current="true"`),
not a pressed toggle, since pressing it again does not take it back; the list chooses one row at a time, so one
bound to several rows is refused as it builds, and an item with a `to` is refused where it is written, since its
row opens rather than goes. A list in a trigger whose rows hold an action is a grid as any other: the cell named
by a row's label is the control that opens, saying what it opens and whether that is open, which a grid cell may,
and the row says whether it is chosen.

| Target | A list in a trigger |
| --- | --- |
| Browser, document (`web-dom`) | `role="group"` with `aria-label` and `aria-activedescendant`, rows `role="button"` with `aria-haspopup`, `aria-expanded`, `aria-controls` while open, and `aria-current="true"` on the chosen one. |
| Desktop | An AccessKit group of `Button`s, each with its `HasPopup`, `Expanded` and, chosen, `aria_current`. |
| Terminal | `Project, group`, then `Brand refresh, button, has menu, collapsed, current, Draft`. |

## Regions that scroll

A scroll area whose content overflows and holds nothing the keyboard can stop on (a dialog's long text, a log,
a code block wider than its frame) is a Tab stop of its own, or no key could ever move it. It is one exactly
while its content overflows along an axis it scrolls and no Tab stop inside it is reachable, and it stays one
while it holds focus, so content that grows a control or shrinks to fit never takes focus from under the
keyboard. It follows its content: a control that is built into it, shown or hidden in it, or a resize, is
reflected the next frame, without moving focus. A region that holds controls is scrolled by moving through
them and adds no stop. Rows a cursor walks while focus stays on another control are not Tab stops and do not
count. The keys it scrolls with are in [keyboard.md](keyboard.md#scroll-areas).

The page's own scroll is never one: it scrolls with nothing focused. A scroll area that is a control
(`LayoutScrollArea::control`, a tree or a list box) is a stop whether or not it overflows, and one that is
only presented (`LayoutScrollArea::presented`, the list a select opens) never is.

A reader landing on it has to hear what it scrolls. `a11y_label:` on `scroll` (`LayoutScrollArea::stop_label(|| …)`
from Rust) names it while it is a stop and leaves it nameless otherwise, so a region that fits is not announced
a second time inside the box that already names it. The catalog's `dialog` and `drawer` name their body after their
title. A scroll area that is a control is named the way any box is, with `.a11y_label`; markup
has no way to make a `scroll` one, so there `a11y_label:` always means the stop's name.

| Target | A scroll area that is a stop |
| --- | --- |
| Browser, document (`web-dom`) | `tabindex="0"`, with `role="group"` and `aria-label` once it is named, and `data-telar-keys` holding only the keys for the axes it overflows. The browser scrolls the element itself, the way Telar asks it to. |
| Desktop | An AccessKit `ScrollView` with `Focus`, named by its name, with the text it draws read inside it, or, without one, named by that text. |
| Browser, canvas (`web`) | A stop in Telar's own Tab order, ringed when focused, and in the [canvas tree](#the-canvas-tree) an element with `role="group"` and `aria-label` once it is named, which takes the document's focus while the app's is on it. |
| Android | A stop in Telar's own Tab order, ringed when focused; to a reader, the desktop's `ScrollView` read as a list (`ListView`) named by its name, which the reader does not stop on itself. |
| Terminal and headless | A stop in Telar's own Tab order, ringed when focused, and a scroll area with its name in the snapshot. |

## Shortcuts

A control that runs a [command](keyboard.md#controls-that-run-a-command) says the keys that run it too, so a reader can
tell them before they are used: from Rust `StyledContainer::command(Edit::Redo)` on the control
(never on a tooltip, which only describes it), and in a view `command:Edit::Redo` on a box
whose role a person operates (on any other box it is a build error). The reader is told
`Chord::aria` of the first of the command's keys under the keyboard convention in force: the ARIA `aria-keyshortcuts` grammar with every
key spelled as UI Events names it, so `Mod+Shift+Z` is `Control+Shift+Z` on a PC and `Shift+Meta+Z` on a
Mac, and `Ctrl++` is `Control+Plus`. It is `aria-keyshortcuts` in a document, AccessKit `keyboard_shortcut`
on the desktop, and `, shortcut Control+Z` in the terminal's reading; a command no key runs says nothing.
The catalog's menu row, button and tab take it as their `command`. A command's keys may be a sequence (`"Mod+K S"`), which is shown; a reader
is told the keys only of a sequence of one chord, since `aria-keyshortcuts` has no form for a sequence.

The visible shortcut stays in the control's name (`Undo, Ctrl+Z`; a menu row is `Open file Ctrl+O`).
`aria-keyshortcuts` is a hint on top of the name, not a replacement for it: VoiceOver and TalkBack do not
speak it, and WAI-ARIA gives no way to ask a reader to, so dropping the drawn keys from the name would take
the only announcement away from them. A reader that does speak the attribute says the keys twice; that
redundancy is the price of not leaving the others without. A tooltip's shortcut is neither: it is drawn for
the pointer and belongs to the control, not to the bubble.

## What each target does with them

| Target | `a11y_label` | `lang` | `a11y:hidden` |
| --- | --- | --- | --- |
| Browser, document (`web-dom`) | `aria-label`. A named box with no role of its own that draws words outside its controls says its name instead as visually hidden text, its first child (`<span data-telar-spoken>`), and its words are `aria-hidden`, its controls left as they are; one that draws none, such as a group of radios, gets `role="group"`, since a plain `div` may not carry a name. A picture is an `<svg role="img">`, where `aria-label` is its `alt`. | `lang` | `aria-hidden="true"` |
| Desktop | AccessKit node label. A named control is called that instead of by the text it draws; a named box that is not a control is a label, or an image when it draws only artwork, and a label's name replaces the text drawn in it outside its controls. | AccessKit `language` | The subtree, controls included, is left out of the tree. |
| Terminal | Used in the plain-text reading (below). | Not in the reading: plain text has no voice to switch. | Left out of the reading. |
| Android | The node's `contentDescription`, from the same tree as the desktop, so a control, a label and an image are called what they are on the desktop. | Not carried: the adapter sets no locale on a node, so the reader speaks it in the device's language. | The subtree, controls included, is left out of the tree, as on the desktop. |
| Browser, canvas (`web`) | The name of the node's element in the [canvas tree](#the-canvas-tree): its `aria-label`, or its own text where it is static text. | `lang` on the node's element | Left out of the snapshot, so no element stands for it. |
| Headless | No reader. The snapshot (`ui_core::accessibility::snapshot`) still resolves them, which is what the tests read. | — | — |

`lang:` is per subtree. The surface's own language — the root the subtrees differ from — is the active
locale's (`use_locale()`), and each target says it in its own idiom:

| Target | The surface's own language |
| --- | --- |
| Browser, document and canvas (`web-dom`, `web`) | `<html lang>`, kept in sync with the active locale at runtime; `<html dir>` follows it the same way `i18n_core::Direction::for_locale` resolves the writing direction, and both start from `[telar.web]`'s packaged page (see [web-packaging.md](web-packaging.md)). |
| Desktop | The AccessKit root node's language. A node under it that carries no `lang:` of its own inherits this — the nearest one wins, root included. |
| Terminal | Nothing to set: the reading is plain text, and a reading has no voice to switch (as above). |
| Android | Not carried, as for `lang:` itself: the root's language is in the tree, and the adapter gives a reader no locale to read it in, so the device's language is spoken. |
| Headless | No reader, so nothing to carry it to. |

## The terminal's plain-text reading

A terminal screen reader reads the cells, and cells carry neither a name the application gave nor what it
hid. Set `TELAR_TUI_READING` to a file path (or `TuiPlatformConfig::reading`) and the terminal frontend
keeps that file as a reading of the screen, rewritten whenever it changes: one line per thing on screen,
in reading order, named the way a screen reader would name it (`Close, button`, `Telar logo, image`), and
indented two spaces for every node it sits in, so a grid's rows read under the grid and a row's cells under the row
(see [The desktop tree](#the-desktop-tree)).
Following it from a second terminal gives a reader what the cells cannot. Off by default, so a frame costs
nothing when nobody reads it.

```sh
TELAR_TUI_READING=/tmp/reading.txt cargo telar dev --target tui
tail -F /tmp/reading.txt
```

The reading ends the line of whatever holds the keyboard with `, focused` (`Save, button, focused`), since a
reader following the file has no ring to look at. A link marked `current:` says so after its role (`Web, link, current`).
An item that says where it sits says it after its role, in the numbers its role takes (`src, treeitem, level 2, 3 of 7`;
see [Where an item sits](#where-an-item-sits)), a heading says its level after its role (`Settings, heading, level 1`),
and a node with no name reads as its role alone (`row, 1 of 501`).

## Names the catalog gives

Every control of the catalog that holds a value — a `text_input`, `number_input`, `select`, `combobox`, `slider`,
`color_picker`, a date, time, color, file or code input — is named by its required `label`, drawn as its caption, or
with `label_hidden` kept for readers only: the caption drawn above the box is not inside the line a reader lands
on, so without the name a field is announced as an edit box with no name. Neither its placeholder nor a box around
it names it. `a11y_label:` with an empty string is no name at all: the box goes by what it draws, as if
nothing had been said. A press on the caption, above the control or beside it, takes the keyboard to the control as
Tab into it would, opening nothing: a field's line past any button in its header, a group's checked radio, a slider's
first thumb, a select left shut.

The clear button of a `text_input` given `on_clear` is a `button` named "Clear" in the reader's locale, the Tab
stop after the line; Escape in the input does the same, and either hands the keyboard back to the line once the
text and the button are gone. A text input for a query is announced as an edit box named by its hidden label, "Search" where the
catalog's own places put one; a region that holds such a query and what it finds is the place for `role:search`.

In the document, a combobox, a slider, a spin button or a splitter that nothing named is named by the text
drawn inside it, the name every other target gives it. A browser takes that text as the value of those roles
and their name only from a label, so a `select` showing "Small" was nameless there; every target reads the
choice a select shows as its value too. A field is not named by what it draws on any target: what it draws is
what was typed into it, which is its value, so a field nothing named stays unnamed.

## The document's text entry

A field is typed into through an element the document renderer parks, invisible, at the field's caret: an
`<input>` for a field of one line (`type="password"` for a secret one) and a `<textarea>` for a text area. It
holds the keyboard, so it is the element a screen reader reads, and it mirrors the field: its value is what the
field shows (the mask, for a secret field, never the value) and its selection is the field's selection, both
written again after every change to the field. It goes by the field's own name, and by none when the app gave
the field none. Every edit the browser reports on it is prevented and handed to the field as the keys that
make it, so the field's next frame is what changes the element; a composition is the one thing the browser
writes into it, over the field's selection, and it reaches the field as `Ime` steps and one commit. A caret or
a selection a screen reader or a selection handle moves in it reaches the field as `Event::SelectionMoved`,
which the field takes as it takes a reader's `SetSelection`. A field asks for the keyboard of the kind of text it holds (`TextKind::Email` as `inputmode="email"`, `Url` as `url`, `Phone` as `tel`, `Digits` as `numeric`, `Decimal` as `decimal`), one that keeps capitals (`LetterCase::Upper`) asks for capitals (`autocapitalize="characters"`), and what a platform may fill it with (`Autofill::OneTimeCode`, `Email`, `Url`, `Phone`, `CurrentPassword`, `NewPassword`) is named in `autocomplete` (`one-time-code`, `email`, `url`, `tel`, `current-password`, `new-password`); every other field asks for no capitals and no suggestions (`autocapitalize="off"`, `autocomplete="off"`). A secret field revealed is a text field showing its value.

## Contrast of the defaults

The tokens a theme leaves to `ThemeTokens` meet WCAG AA (4.5:1) for the text the catalog draws with them, and
3:1 (WCAG 1.4.11) for what tells a control from the page. `primary` and `on_primary` follow the light/dark mode,
since one blue cannot carry white text and also read as text on a dark surface; `muted` and the status colors
(`success`, `warning`, `info`, `error`) are opaque and mode-following, so a caption, a hint, a code token or a
counter over its limit reads on `surface` and on `surface_alt` over it; and a field's placeholder keeps 70% of the
field's ink rather than half.

`border` is the decorative hairline, a divider or a panel's edge, and may stay faint. What identifies a control at
rest — a field's frame, an unchecked checkbox, an unselected radio or filter, an off switch's track, a select's
trigger, an unpressed toggle button — is drawn in `control_border`, which by default is the first step from `surface`
toward `muted` that stands 3:1 from `surface` and from `surface_alt`, a hovered row's `highlight_low` and a selected
row's `highlight_med` over it, where a field in a row's action sits, so a theme that sets its own surfaces
and `muted` gets control boundaries that follow them. A theme that overrides a token owns its contrast: theme-core
holds the defaults to every pair the catalog draws, and `contrast_shortfalls(theme)` checks a theme of one's own
against the same table, at the regular contrast and at the high contrast derived from it (see
[themes](themes.md#high-contrast)); the audit below checks what a screen actually draws.

## Forced colors

A browser in `forced-colors: active` replaces the colors a page sets with the user's palette, and it drops what it
cannot recolor: a `box-shadow`, and a background that says a control is on. The document renderer therefore draws
every frame as a real CSS line. An even frame is an `outline` pulled inward by its own width, so it follows the
radius and takes no room from the box; an uneven one, such as a rule on one side, is a `border` of those widths. A
frame the theme wants invisible is still declared, in a transparent color, so forced colors has a line to paint,
and a gradient frame stays a background layer with a transparent line beside it. Only the drop shadow remains a
`box-shadow`.

The document's stylesheet then says what each part becomes under `forced-colors: active`:

| Part | Painted as |
| --- | --- |
| A frame | `CanvasText` |
| A box that is pressed, checked (or mixed) or selected | a `Highlight` fill with `HighlightText` for the text in it |
| The focus ring, both bands | `Highlight`: the focused element's own outline, and the paint inside it |
| A picture (`image`, `svg`) | its own colors |
| A box with `color_content`, and what it holds | its own colors: a swatch, the area a color is picked on |

Nothing else opts out of forced colors, so no part of the page keeps a color the user did not choose.

## Audits

Two tests hold every target to the same fixture: a heading, a button, a link to an external address and one
to a route, a labeled field, a checkbox, a switch and a toggle button built the way `role:` boxes are, a
paragraph with a link run, a word named with `a11y_label:` over hidden letters, a quotation in another `lang:` and
a box under `a11y:hidden`.

| Test | What it checks |
| --- | --- |
| `plugins/telar-components/src/audit.test.rs` | The document those widgets render to, audited by [axe-core](https://github.com/dequelabs/axe-core) with its WCAG 2.2 A/AA and best-practice rules (`region` off: the fixture is a fragment of a page). Run with nothing focused, with the field focused and with the button focused, and any violation fails the test with the rule, the element and the reason. It also checks that the keyboard's box wears Telar's ring in the document, and that a dialog whose body scrolls makes the body a named Tab stop that Page Down scrolls. The page holds a list and a table with more rows than they show, which say where each built row sits, and an open menu leaves them and the rest of the page inert until it closes. |
| `crates/platform/platform-accesskit/src/lib.test.rs` (`from_a_screen`) | The AccessKit tree a desktop or Android window publishes for the same screen, built from `ui-core` primitives in place of the catalog's button, field and checkbox: each control's role and name, that it takes `Focus` and `Click`, the URL of each link and link run, the state of the checkbox, the switch and the toggle button, that Space and Enter press the last two, that a link to the section under a bar is the current location as the page scrolls, the language and the hidden boxes, that the heading is a heading named by its text at its level, that a role said from outside a widget is published over a plain box and never over a control, and that the tree's focus follows the Tab order. |
| `crates/renderer/renderer-dom/src/submissions.test.rs` | A form in the document: a press on a button inside it submits nothing, and a submission an extension or a password manager asks the browser for leaves the page where it is. |
| `crates/renderer/renderer-dom/src/controls.test.rs` | A switch and a toggle button in the document: their role, `aria-checked` and `aria-pressed`, that each is a Tab stop, and that Space or Enter sent to the element is kept from the page, reaches the box through the platform and flips the state the next frame writes. `semantics.test.rs` checks that a box whose role changes drops the state attribute of the old one, and that a heading comes out named as the snapshot names it: no name of its own and nothing in it hidden, so a button's words or the name it was given name it, a named box read in place of its words lets the controls inside it through, and a toolbar, a landmark or a group of controls given no name adds nothing of what it holds. |
| `crates/renderer/renderer-dom/src/mirror.test.rs` | The canvas tree: that a snapshot's roles, names, values and states are said on the elements standing for its nodes, nested as the snapshot nests them and none a Tab stop; that a click on a control's element activates the control through the platform; and that focus follows between the elements and the app both ways. |
| `crates/tools/cargo-telar/src/workshop_audit.test.rs` | The exported `apps/catalogue` workshop in headless Chrome: axe-core over the canvas of every preview and matrix page, with the same rules (`crates/renderer/renderer-dom/axe.json`), and over the workshop's chrome once with `region` on. See [previews.md](previews.md#auditing-the-exported-workshop). |

axe-core is MPL-2.0 and is not vendored into the repository. The flake fetches the published npm tarball by its
integrity hash and puts `axe.min.js` and its `LICENSE` in the store, and the dev shell names the script in
`TELAR_AXE_CORE`, which the test reads at compile time. Moving to another release is a change to the URL and the
hash in `flake.nix`. Run it in Firefox:

```sh
nix develop -c nix shell nixpkgs#firefox nixpkgs#geckodriver -c sh -c \
  'export GECKODRIVER=$(which geckodriver); unset CHROMEDRIVER; cargo test -p telar-components --target wasm32-unknown-unknown --test audit'
```

Where the keyboard is shown on each target is in [keyboard.md](keyboard.md#what-shows-where-the-keyboard-is).

## The desktop tree

The desktop tree has the structure a reader steps into. The snapshot (`ui_core::accessibility::snapshot`) is a
tree listed in reading order: each `AccessNode` names the node it sits in by `parent`, and comes after it and
before that node's next sibling, so reading the list in order is reading the tree depth first. A node sits in the
nearest box around it, along the frame's element nesting, that is a node itself: a control, a box the application
named, a box that says where it sits, or a box given no name whose role is a structure — a `tablist`, `tabpanel`, `radiogroup`,
`menu`, `listbox`, `tree`, `grid`, `treegrid`, `table`, `row`, `rowgroup`, `toolbar`, `menubar`, `list`, `dialog`, `alertdialog`, `status`, `log`, `alert`, `article` or a landmark
(`banner`, `navigation`, `main`, `complementary`, `contentinfo`, `search`) — as long as it holds a node; holding
none, it is left out. A box whose role an application said with `role:` on a call (`a11y_role`) is such a node for any role a call may say but `group` — a `listitem`, an unnamed `section` or `form` included — since a role said on purpose is never scaffolding; one a widget gave its own wrapper is a node only as above. The boxes between them, plain groups and scroll areas, are not nodes. AccessKit gets each landmark as its own role (`search` as `Search`), `status` and `log` as polite live regions and `alert` as an assertive one. A box named as a group
reads as a label beside what it groups rather than around it. A heading given no name is a node too, as the
document's `<h2>` is: a heading of its level named by what it holds, in draw order, as a browser names the element
a document makes of it, and so is a table's `cell`, `gridcell`, `columnheader` or `rowheader` that is no control, as a `<td>` is. Its words count as they are; a control counts by its own name, its words or the name it was
given, except a field, a select or a range, which counts by its value, as a document reads a control inside a name;
and a heading inside it counts by that heading's name. A box named inside it counts by its name in place of
everything inside that box, a progress bar by its reading instead. A box with no role of its own that draws words of its own is read as its name in place of those
words, though, and the controls and named boxes inside it still count after its name, as a document says that name
as text there and keeps the controls. A box given no name that a browser does not look into while naming a heading
adds nothing of what it holds: a `banner`, `navigation`, `main`, `complementary`, `search`, `form`, `article`,
`namedgroup`, `dialog`, `alertdialog`, `tablist`, `tabpanel`, `radiogroup`, `menu`, `listbox`, `tree`, `grid`, `treegrid`,
`table`, `row`, `rowgroup`, `toolbar`, `menubar`, `status`, `log`, `alert`, `progressbar`, `meter` or `separator` (a progress bar or a meter with a reading still
says it), while a `contentinfo`, which a document writes as `<footer>`, an unnamed `section`, a `list` and its items
are looked into. Such a box is still a node inside the heading, with what it holds. The heading holds the link runs,
the controls and the named boxes with a role among them, each under its own name and role; its words, and the names
of the boxes with no role of their own, name it and are not read again as text of their own. AccessKit gets its
level (`level`, counted from zero) and the terminal says it (`Settings, heading, level 1`). A surface nested in the frame joins the tree inside the node it is drawn in.

What a control draws names it, its words and its named boxes in the order they are drawn, as a button is named by
its label and its words are read as nothing else, except
where the control holds them as content: a heading inside it stays a heading at its level, each run of text a
node of its own, and the controls inside it keep their own names. A list item a person focuses, such as an item
of a `ReorderGroup`, does both: it holds what it draws and is named by the words drawn outside the controls
inside it, which is what a reader hears as it takes focus, unless `a11y_label:` names it. A structure a person
operates (`listbox`, `tree`, `grid`, `treegrid`, `menu`, `toolbar`, `menubar`, `tablist`, `radiogroup`, `list`, `dialog`, `alertdialog`), a `table` and a
`tabpanel` hold what they draw and are never named by it, and so does a scroll area that is a stop and was
given a name.

AccessKit gets the same tree: every node is a child of the one it sits in, and the window holds the rest. A node is named by its label, except a line of text (`Label`), whose words are its value, where every AccessKit adapter reads them. A grid
holds its rows and each row its cells, as an AccessKit `TreeGrid` does, saying its column count too; the grid says its row count — from the `size` its rows say, so a reader
hears every row of a table that builds a screenful — and its column count, each row its index, and each cell its
column and its row's index. A set whose items agree on its size, such as the options of a list box, says it on the
list, where AccessKit reads it; a tree whose rows sit at several levels leaves each row's level and place to say it.
A control is named by its `AccessId` wherever it sits — its focus id, with the key of the nested surface that holds
it, if any — and AccessKit is handed the one integer `AccessId::to_bits` makes of it, so focus and the row a tree's
cursor rests on stay the same nodes between updates.

Siblings are in reading order, by where they show — line by line, each line from the start edge of the box holding
them, the left in left-to-right content and the right in right-to-left, and of two at the same corner the larger
first — except that a box held at the edge of a scrolled view (`sticky`) is read where the flow puts it rather than
where it shows. A box said to read in another direction than the box around it (`dir:`) is read as one piece where
it stands among its siblings, and what it holds along its own direction. The cells of a row are read in the order of
its columns however many lines they are drawn on, which is how a reader tells the column of each. A table's header row is read before the
rows built above the view and the rows scrolled under it, as the document reads it.

The snapshot is laid out in logical pixels and a reader works in the screen's own, so the window node scales the
whole tree by the window's scale factor: on a dense screen the reader's highlight sits on the control and a touch
to explore lands on the one drawn under it.

## The Android tree

Android publishes the desktop's tree: one mapping, `telar-platform-accesskit`, turns the snapshot into an
AccessKit tree for both, and a request coming back is the same `AccessAction` either way, so a control reads and
answers alike on both. On Android the tree hangs on the activity's decor view as its virtual views, through
AccessKit's Android adapter, whose view delegate is loaded from the dex the adapter embeds.

The adapter is attached each time the activity's window comes back and dropped when it goes, so it always hangs on
the activity that is showing. Nothing is built until a service first asks for the tree; from then on the tree is
published after every frame, since Android never says the service stopped listening; while accessibility is off
the adapter keeps the tree and raises no event. A request arrives on Android's UI thread and is carried to the
thread the UI lives on, where it takes the same path a tap or a key does.

What the adapter hands a reader is a subset of the tree: each node's role as a widget class, its name, its text or
range, checked and selected, enabled, focusable and focused, editable, the text selection of a field, its link,
its live region, whose changes are announced, and click, focus and text navigation. A control that steps is
adjustable: the reader's scroll forward and backward, the gesture it adjusts with, reach it as `Increment` and
`Decrement`, and one whose value is a number with no words, and that takes a value whole, is also set to a value
directly (set progress), as `SetValue`. Expanded, description, validity, required, busy, a heading and its level, the
language, `controls`, the active descendant, a node's place in its set and a grid's counts are in the tree and not
carried on.

Touch to explore does not reach the tree yet. The system sends it as hover events through the activity's input
queue, and the event loop takes them there without passing them on to the view, so they never reach the adapter.
Swiping from node to node, a double tap to activate, and adjusting a slider all go through the tree and work.

## The canvas tree

A canvas is pixels, so the browser has nothing in it to read. After each frame the canvas runner hands the same
snapshot the desktop publishes to `CanvasSurface::describe`, which keeps a document nobody sees beside the canvas
(`renderer_dom::AccessMirror`): an element for each node, nested as the snapshot nests them and placed on the rect
the node is drawn on, so a reader that outlines what it reads, or finds what is under a finger, finds the drawing.
The mirror is transparent and takes no pointer; the canvas under it gets every click and touch.

Each element says what its node is in the document renderer's words, through the same mapping (`Described` in
`renderer-dom`): the same tag or `role`, `aria-label` for the name, the same state attributes, `aria-valuenow`,
`-valuemin`, `-valuemax` and `-valuetext` on a range, `aria-invalid`, `aria-required`, `aria-readonly`,
`aria-busy`, `aria-disabled`, `aria-description`, `lang`, `aria-level`/`-posinset`/`-setsize`, a grid's `aria-rowcount` and the
`id`s `aria-activedescendant` and `aria-controls` point at. Static text is the element's own text, and a field or a
select holds the text it shows as its value, as a document's would. A control keeps its element between frames,
so a reader resting on it stays there.

What a reader does to an element comes back as the platform's own event, `Event::AccessAction`, which the runner
carries out through `focus::perform` as it does a desktop reader's request: focus landing on an element asks its
control to take focus, and a click on one (a reader's activation) activates it, giving it focus first as a tap
does. The other way, while the keyboard is in the surface, the element of the control holding the app's focus holds
the document's, which is what a reader announces as the app's Tab moves. No element is a Tab stop
(`tabindex="-1"`): the app walks its own Tab order, and a Tab it releases at an end of that order (see
[keyboard.md](keyboard.md#where-tab-goes-at-the-ends)) moves the browser's focus out of the surface rather than
onto the next element. Enter and Space on an element reach the app as keys, never also as a click of the
element's own.

A prerendered page stays what a reader reads until the mirror has something to say. From then on the page the
host was served with is `inert` and `aria-hidden`, and it is taken away once the first frame is drawn over it.

A link run is read as a link where it stands among the words and is focused and followed from the mirror, as on the
desktop, exactly as a link on a box is.
