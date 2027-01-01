# Keyboard: who consumes a key

A key a control does not use still means something to whatever hosts the surface. In a web page, Tab walks
the page's focus order, and the arrows, Space, Page Up/Down, Home and End scroll it. A surface that swallowed
all of those whenever it had focus would break both. So each focusable control declares which keys it keeps,
given its role and its state, and a target that shares the keyboard with a host hands every other key back.

## The declaration

`ConsumedKeys` (in `telar-semantics-core`, re-exported as `telar::ConsumedKeys`) is a set of the keys some
host acts on by default, and the keys a control answers: `TAB`, `SPACE`, `ENTER`, `BACKSPACE`, `DELETE`,
`ESCAPE`, the four arrows, `PAGE_UP`/`PAGE_DOWN`, `HOME` and `END`, with groups such as `ARROWS`, `ACTIVATION`
(Space and Enter) and `SCROLLING`. It also holds the function keys (`ConsumedKeys::function_key(5)`) and the
printable ASCII characters (`ConsumedKeys::character('k')`, a letter in either case being one key, and
`CHARACTERS` all of them), which a host answers in chords: Ctrl+K searches, Alt+1 switches tabs, Shift+F10
opens its context menu. A box keeps a bare character when it answers one, as a list finds a row by the letters
typed; a chord of one is what an app's shortcuts answer (see [Shortcut tables](#shortcut-tables)). A key the
set has no name for (an arrow on the number pad's own code, a media key) is offered to the focused control
whatever it keeps.

A key of the set is kept pressed alone or with Shift held: Shift varies what the key does (extend a
selection, step further), and Telar's controls answer it. A key held with Ctrl, Alt or Meta (Command on a
Mac) is a chord, and stays the host's (copy, reload, back and forward through the browser's history with
Alt+← and Alt+→) unless the set names that chord. The set holds chords too, made with `chord` and the
`ChordModifiers` held (`SHIFT`, `CTRL`, `ALT`, `META`): `ConsumedKeys::HOME.chord(ChordModifiers::ALT)`
keeps Alt+Home, and neither Home nor Shift+Alt+Home, because a chord is kept only with exactly the modifiers
it names. That is how a box keeps a modified key and leaves the bare one: an item of a `reorder_zone` keeps
Alt with the two arrows along its zone (both arrows of a row, whichever way it is written), Alt+Home and
Alt+End, which move it, while Home, End and the bare arrows still scroll the page and Alt+← and Alt+→ in a
column still go back and forward in the browser's history.

A control answers a chord only where it keeps it, on every target alike, so what a document hands back to
the browser reaches the app's shortcuts everywhere else. The walking keys of a list, a tree, a table, a menu, a
toolbar and a group that is one Tab stop move it only pressed alone or with Shift, and a scroll area only alone,
or with Shift for Space: Alt+← on a focused tab bar is the browser's back, and on the desktop an app's
shortcut, not a step to the previous tab. A text field keeps the chords of its caret keys and Backspace it answers under the keyboard convention in
force (see [Moving and deleting by word](#moving-and-deleting-by-word)) and leaves every other: on a PC, Alt
with an arrow is still the browser's back and forward. Of the rest it keeps only what it types or leaves with: a character, Space and Enter
with Shift, Alt or neither, and Escape and Tab alone or with Shift. So `Mod+Enter` sends from the field it is bound around, and a field whose own
`on_key` answers a press outside those declares it (`consumes_keys:(ctrl+enter)`). The chords a role keeps
are the ones its controls answer on purpose: Alt with the arrows of a slider or a splitter, which steps it a
tenth as far (with Shift too, which cancels out), and Alt+↓ and Alt+↑ on a combobox, which open and shut its
list.

Each role has a default, `Role::consumed_keys()`:

| Role | Keeps |
| --- | --- |
| button, checkbox, radio, switch, tab, disclosure | Space, Enter |
| link | nothing: a document follows it on Enter by itself and scrolls on Space |
| menu item, list box, option | Space, Enter, Up/Down, Home/End |
| combobox | Space, Enter, Up/Down, Home/End, Alt+Up/Down (open and shut its list) |
| slider | the arrows, Home/End, PageUp/PageDown (a tenth of the range); Alt and Shift+Alt with the arrows (a finer step) |
| splitter | the arrows, Home/End, Enter; Alt and Shift+Alt with the arrows (a finer step) |
| toolbar, menu bar | the arrows |
| tree, tree item | the arrows (Up/Down walk the rows, Right/Left expand, collapse or step between parent and child), Home/End, Space, Enter. Typeahead is characters, which are never in the set |
| status, log, alert | nothing |
| spin button | the arrows, Enter; a `number_input` adds PageUp/PageDown (ten steps) and Alt and Shift+Alt with Up/Down (a finer step) |
| text field | the arrows, Home/End, Space, Enter, Backspace, Delete, Escape; the field adds the chords of them it answers under the keyboard convention (see [Moving and deleting by word](#moving-and-deleting-by-word)), and select-all, copy, cut and paste on the primary modifier alone |
| editable combobox | a text field's keys, Alt+Up/Down |
| multi-line editor | a text field's keys; Tab too when it indents (see [Tab in a field of several lines](#tab-in-a-field-of-several-lines)) |
| scroll area | everything that scrolls; a plain one only the keys for the axes it overflows (see [Scroll areas](#scroll-areas)) |
| everything else | nothing |

State adjusts it (`ui_core::focus::focusable_of`):

- A control that is disabled, hidden or outside an open modal keeps nothing and is not a Tab stop. One that turns
  disabled, inert or hidden while it holds the keyboard lets it go, as in a browser: it hears no more keys, an app's
  shortcuts hear them again, and the next Tab goes on from where it stands. Enabled again, it does not take the
  keyboard back, and focus asked for a disabled control leaves the keyboard where it is. A control that has only to
  wait says `busy:` (`loading` on a `button`) instead, which keeps it.
- A control inside a modal that holds focus also keeps Tab, because stepping inside the trap is Telar's.
- A widget whose keys depend on its own state declares them with `StyledContainer::consumes_keys(|| ...)`,
  re-read every render. A menu button keeps only Down, Space and Enter, which open its menu; the open menu
  takes focus, and its list keeps the arrows, Home, End, Space, Enter, Escape, the characters it finds a
  row by, and Tab, which closes the menu and moves on from its button. A select keeps Up/Down, Home, End, Space, Enter and the characters it finds a row by, with Alt+Down
  while its list is shut, which opens it, and Alt+Up, Escape and Tab while it is open, which choose or shut it.
  Its trigger keeps those while the open list holds the keyboard in a trap, since the trap was opened from it.
  The toolbar keeps Enter for every item and Space only while its cursor
  rests on an item whose role keeps it (`focus::consumes`), so on an item that is a link Space scrolls the page.
  An item also keeps the keys it answers itself while the cursor rests on it (`ItemCursor::hears`): a menu
  button keeps Down, which opens its menu. A `menubar` is walked the same way, its items the buttons its menus drop
  from, Down, Enter and Space opening the menu under the cursor; F10, pressed anywhere on the surface, brings the
  keyboard to its first item, while Shift+F10 stays a context menu's.
  An item that holds the keyboard itself, a field, a `select` or a `slider`'s thumb in the toolbar, is handed it by Enter or a press; the
  arrows it uses are its own from then on, those it leaves walk on from it, and Escape brings the keyboard back.
  It presses an item with `focus::press_with_key`, through the item's own activation, as a tap and a reader
  press it; a list, a tree, a table, a menu, a select and a combobox press the row under their cursor the same
  way, Enter in a list, a tree or a table then activating a row that press chose alone. A `toggle_group` is walked the same way: one stop, the arrows of its orientation and Home and End moving its cursor without pressing, Enter and Space pressing the option it rests on, and the radios of a `radio_group` in a toolbar are walked by the toolbar's cursor so too, chosen by Enter or Space alone.
- A `toaster` answers F8 from anywhere on the surface no modal holds while it shows a notice, bringing the keyboard to the newest one
  and, pressed again, back to where it was (see [accessibility.md](accessibility.md#notices)).
- A drawer's handle (`handle:true`), a splitter, keeps only the two arrows along the way its panel moves, Home
  and End: the arrow pointing away from the drawer's edge steps it to the next snap point showing more, the other
  to the next showing less, Home to the least shown and End to the most, and an arrow at the last point does
  nothing. Enter and the other arrows go on to the page's shortcuts, and Escape closes the drawer as anywhere
  inside it (see [accessibility.md](accessibility.md#lists-that-take-several-rows)).
- A panel that opens on a sheet on a narrow surface (a popover, a menu, a submenu, a select's list, a dialog told `narrow_form:DialogForm::Drawer`; see
  [themes.md](themes.md)) keeps exactly the keys it keeps beside its control, and the sheet's grab handle is no
  stop and keeps nothing. Escape puts the top sheet away, a submenu's alone, and the keyboard goes back to where
  it was before that sheet opened.

A control that answered a key it did not declare would fight the host for that key on web-dom, so it is
never offered one, on every target alike: a focused control's `on_key` hears only the keys and chords it
keeps, its role's or the ones it declares, and every other press goes on to the app's
[shortcut tables](#shortcut-tables) and then to the host. A custom control that answers Escape, Delete or a
letter declares it. The press keeps to the same rule: a control is pressed only by the Space or Enter it keeps,
with the modifiers it keeps them with, so a `role:slider` with `on_press` leaves both to the host, and a
button declaring `consumes_keys:enter` is pressed by Enter alone. A link keeps neither and is still followed
on Enter where no document does it.

The focused control answers first, before any shortcut table, wherever it sits: on a page, in a side panel,
in a dialog or inside a surface drawn in a frame. So Alt+← on a focused slider steps it finer even where a
table answers Alt+← (the workshop's previous preview), and the table hears Alt+← everywhere the focused
control does not keep it. A control's own `on_key` hears its keys first, and the press answers only what the handler leaves. An item of
a [group that is one Tab stop](#groups-that-are-one-tab-stop) is walked with the arrows its handler leaves, and
a tab or a radio a reader moved to is chosen by Enter and Space; a dropdown trigger takes Enter and Space to
confirm its highlighted row while its list is open, and leaves them to the press, which opens it, while it is
shut.

In `.rsx`, a box becomes a control by its role: `role:button`, `role:switch`, `role:checkbox`, `role:tab`,
`role:slider` and the other roles a person operates make it a Tab stop that keeps that role's keys, wears the
theme's ring, and is pressed by the Space and Enter it keeps as by a tap (see
[accessibility.md](accessibility.md#controls-and-their-state)). A region (`role:navigation`) stays out of the
Tab order. A box with `on_press` and no role still answers only the pointer: a scrim or a drag surface takes
presses without being a place the keyboard should stop.

A box declares its keys with `consumes_keys:`, in place of what its role keeps. Beside a role that only
describes it, `role:listitem`, naming keys makes the box a Tab stop. It takes key names separated
by commas or spaces (`up`, `down`, `left`, `right`, `space`, `enter`, `tab`, `backspace`, `delete`, `escape`,
`pageup`, `pagedown`, `home`, `end`, a letter such as `k`, a digit as `digit1`, a function key as `f1` to `f12`, and punctuation by
its word: `exclamation`, `quote`, `hash`, `dollar`, `percent`, `ampersand`, `apostrophe`, `paren_left`,
`paren_right`, `asterisk`, `plus`, `comma`, `minus`, `period`, `slash`, `colon`, `semicolon`, `less`,
`equals`, `greater`, `question`, `at`, `bracket_left`, `backslash`, `bracket_right`, `caret`, `underscore`,
`backquote`, `brace_left`, `bar`, `brace_right` and `tilde`) or groups (`arrows`, `vertical_arrows`,
`horizontal_arrows`, `activation`, `paging`, `edges`, `scrolling`, `characters`, `all_but_tab`, `none`), and chords of either after the
modifiers held with them, joined by `+` (`alt+up`, `ctrl+shift+home`, `alt+vertical_arrows`, `ctrl+k`; the
modifiers are `ctrl`, `alt`, `shift` and `meta`). These are the
same names `ConsumedKeys::named` reads, and the ones `data-telar-keys` holds. A misspelled name is a compile
error. A `$`-reading expression that yields a `ConsumedKeys` is re-read every render:

```text
box role:slider focus_style(stroke:$theme.primary) consumes_keys:arrows on_key:(|key| …)
box focus_style(…) consumes_keys:(up down home end)
box focus_style(…) consumes_keys:(alt+vertical_arrows alt+edges) on_key:(|key| …)
box focus_style(…) consumes_keys:(if $open { ConsumedKeys::ARROWS } else { ConsumedKeys::EMPTY })
```

A field declares the keys its `on_key` answers beyond a field's own the same way, `consumes_keys:` on `input`
and `text_input` (`Input::consumes_keys` in Rust): a search field whose hook moves on with Tab declares `tab`.
A `tree_view` takes `consumes_keys` for the keys its `on_key` answers on a row, such as Delete or F2. While a node's name
is edited in its row ([`TreeNames`](plugins.md)), every key is the field's: the arrows move in the text, letters are typed rather
than sought, Enter gives the name and Escape does not, and the tree's keys and its `on_key` hear none of them.

The sandbox's Keyboard section (`apps/sandbox/src/features/input/keyboard/consumes_keys.rsx`) shows a custom
control that keeps the arrows next to plain buttons, and its Roles and states section
(`apps/sandbox/src/features/accessibility/roles/`) a button, a switch and toggle buttons written as boxes with
a role.

The result reaches the renderer as `Semantics::focusable`: whether Tab stops on the box right now, and the
set it keeps. A box that cannot hold focus has `None`.

## What a press can stand for

A chord names what a key prints, not where it sits: `Mod+K` is the key that prints K, wherever a French or a
Dvorak keyboard keeps it. A press says more than the character it typed, since that one depends on the layout and on
the modifiers held: `Event::KeyPressed` carries a `KeyPress` with the key typed, the modifiers, what the key types
alone (`unmodified`), which key of the keyboard it was (`position`, a `KeyPosition` named after what a US keyboard
prints there, or `Numpad7` for one of the keypad), whether the system is repeating it (`is_repeat`) and whether AltGr was held (`is_alt_graph`).

`KeyPress::readings(convention)` lists the ways the press can be read as a shortcut, the surest first:

1. For [a key of the keypad](#the-keypad), that key, which only a chord naming it is.
2. What the key typed. A symbol typed with Shift is that symbol, so `?` is not `Shift+/` unless the chord names Shift,
   and `Mod+?` and `Mod+/` are two chords. With Alt held the key without modifiers comes first, since Option+T
   types `†` on a Mac; with Shift held it comes after, so `Ctrl+Shift+1` is found where Shift types `!`. A Mac
   reports Command+Shift+/ as `/`, and there it is read as the `?` it stands for.
3. The key's position on a US keyboard, only where the layout prints nothing there a chord can name: a letter of
   another script (`Ctrl+K` on a Russian keyboard is the key that prints Л); a digit's key that types no digit, as a
   French one without Shift; an accented letter on a punctuation key, with Ctrl or Command held; and a character Alt
   composed where nothing says from what. A key that types a Latin letter is only ever that letter.

A character typed with AltGr is read as that character alone, so `@` on a German keyboard runs no `Ctrl+Alt+Q`, and
nothing is read where AltGr changed nothing.

Everything that asks whether a press is a chord asks these readings: `Chord::matches(&press, convention)`,
`consumes(keys, &press, convention)` for a declared set, and `telar::chord_pressed(&chord)` for the press being
dispatched, inside an `on_key`. `KeyPress::first_match` takes several chords with what each is bound to and tries them all
on one reading before the next, so a chord the key prints wins over one it only stands for.
`telar::peek_key_press()` gives the press being dispatched itself.

Not every target can tell all of it, and a press holds only what its target knows:

| | desktop | Android | web | TUI |
| --- | --- | --- | --- | --- |
| `unmodified` | yes | no | on a Mac with Option held, for a letter | no |
| `position` | yes | yes | yes, but for a key with no keyboard behind it, as an on-screen one's | of a key of the keypad, from a terminal that speaks the extended keyboard protocol |
| `is_repeat` | yes | yes | yes | from a terminal that tells key events apart; from any other, every repeat is a press |
| `is_alt_graph` | from the key itself, where the layout has one | no | from the browser, but on a Mac, where Option is no AltGr | no |
| a modifier alone | yes | yes | yes | no: a change shows with the next key or mouse event |

Windows reports AltGr as Ctrl and Alt; where AltGr is known to be held those two are taken out of `modifiers`, and a
Ctrl held alone with it stays. A terminal sends the character alone, so there a chord is only what the terminal
could write: Ctrl+K on a Russian keyboard reaches the app only if the terminal sends it, and Command never does.

Some releases never reach a page: a Mac sends none for a key let go while Command is held, a page that is hidden hears
nothing, and the browser's own context menu takes the keyboard while it is open. The web platform reports the keys down
as released when Command comes up on a Mac, when the page is hidden and when that menu opens, so `telar::key_held` does
not stay true. On every target with a physical key, one that goes down twice without a repeat is released first as what
it was (`KeyPairing`).

### The keypad

A key of the keypad is what it types, as any other key is: with Num Lock on a digit, a sign, the character the locale writes
decimals with or Enter, and with it off an arrow, Home, End, Page Up, Page Down, Insert or Delete. So it types into a field,
presses a button, chooses a row and runs a shortcut on `Mod+7` or `Enter` with nothing said of it. Where it was struck is
the `position` of the press.

A shortcut for a key of the keypad alone names it: `Num0` to `Num9`, `NumAdd`, `NumSubtract`, `NumMultiply`, `NumDivide`,
`NumDecimal` and `NumEnter`. It wins over one on what the key types, so an application can turn a view with `Num7` and pick a
tool with `7`; like any other character, neither runs while a field takes it as text. It answers only while Num Lock is on, and
only where the target tells the keypad apart (`position` above). `key_recorder` records a key of the keypad by that name. The
host is asked to leave the chord of what the key types, since that is all it knows a key by: with `Mod+NumAdd` bound, a browser
zooms with neither plus.

A layout that prints an ASCII symbol where a US keyboard has a letter runs the symbol's chord there: Q's key on a
Hebrew keyboard is `/`, and on a Greek one `;`.

## Shortcut tables

A box binds [commands](#declaring-commands) to what runs them with `StyledContainer::commands`, `commands:` in
`.rsx`, and the keys of each run it:

```rsx
[logic]
use telar::{CommandScope, Commands, commands};

#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "editor")]
enum Edit {
    #[command(label = "Save", keys("Mod+S"))]
    Save,
    #[command(label = "Rename", keys("F2"))]
    Rename,
}

let changed = signal(false);
let table = commands(CommandScope::Surface, move |edit| match edit {
    Edit::Save => changed.set(false),
    Edit::Rename => changed.set(true),
})
.enabled(move |edit| edit != Edit::Save || changed.get());

[view]
col commands:table
    text "Changed: {$changed}"
```

The scope is always said: `CommandScope::Surface` answers wherever focus is, for the commands of an application or
a page, and `CommandScope::Within` only while focus is inside the box, for a panel whose keys another panel uses
too. A box takes one table, or several in an array, `commands:([CommandTable::from(files), CommandTable::from(edits)])`,
which may be of different kinds. `commands_from` takes a list read as the program runs instead of a declared set, for the
commands of a plugin or a script: what the list leaves out answers nothing.

A key asks, and stops at the first that takes it:

1. The focused control, which hears every key it [keeps](#the-declaration), so Alt+← steps a slider finer rather than going back.
2. The tables of the boxes focus is inside, the innermost first. An overlay is inside the box it is owned by.
3. The other tables that answer anywhere on the surface, in the order the page reads.

A surface drawn behind a focus stop (a frame, a canvas, a foreign or guest surface) asks its own controls and tables before the
ones around it. A command nearer the focus hides a farther one on the same key. Two in the same place, on one box or both in the
third group, are a mistake: the first runs, and a build with debug assertions logs the names of both, once.

A table is live while Tab could reach its box: not while the box is hidden, disabled or inert, nor while a modal
it is not in is up. Under a modal, then, only the commands bound inside it run. None runs on a press a focused text entry takes as
text or as a caret move (`/` and Alt+1 are typed, Ctrl+K and Alt+← are not).

A key held down runs its command once, however often the keyboard repeats it, unless the command
[`repeats`](#declaring-commands), as zooming in or walking a list does; the repeats of any other are kept from the host all the same. A
focused control hears every one.

A shortcut can be a sequence of chords, `Mod+K S`: Mod+K, then S. Its first chord is found as any shortcut is, and the next
key belongs to the sequence before any control hears it, a text field with the caret among them. It runs the command, goes a
step further, or, going on from nothing, ends the sequence and does nothing else. Escape, a press of the pointer and the
focus or the window's keyboard moving away end it too; the repeats of a key held down and a modifier or a lock key alone do
not count. While one is being pressed, what is kept from the host is what goes on from it and what types or edits text, so a
key that misses scrolls no page. A second without the next key ends it: `set_sequence_timeout` gives the surface another
time, or `None` for a person who needs longer than any an application could guess. `use_pending_keys()` is what was pressed
of it so far, for an application to show.

A chord that begins a sequence of the same set is an error as it is compiled. Bound by two sets in one place, it runs at
once and the sequence can never be pressed, which a build with debug assertions logs, once, and the devtools
[list](#seeing-what-each-key-does-while-the-app-runs); nearer the focus, either hides the other.

The keys of the live tables are kept from the host, with nothing more to declare. So are those of a command that cannot run
now: Save with nothing to save does nothing, rather than opening the browser's dialog. `telar::peek_command_keys()` is
that set, less what a focused text entry types. The runner reports it after every frame, with what the focused control keeps
and with the devtools' chords (`Window::set_consumed_keys`); a platform that must decide in the key event whether a
key is the host's keeps them on top of what the focused element keeps, and a canvas, which has no element per control, keeps what
the focused control does from the report.

Some chords no application is ever given. A browser keeps the ones that open, close or change a tab and those that quit it
from a page in a tab (Ctrl+T, Ctrl+N, Ctrl+W, Ctrl+Tab, their twins with Shift; Command on a Mac), and hands them to an
installed app in a window of its own. A terminal sends Ctrl+I, Ctrl+M and Ctrl+[ as Tab, Enter and Escape and Ctrl+Shift
with a letter as Ctrl with it, unless it speaks the extended keyboard protocol, and never sends Command; Ctrl+C asks the
application to close, unless it was run with `quit_on_ctrl_c` off.
`SurfaceConventions::reserved_keys` holds what the surface at hand keeps so, `telar::host_reserves(&keys)` asks it of a
shortcut, and a build with debug assertions logs, once, a command whose every shortcut is one of them.

Binding a chord takes it from the host for as long as its table is live, so bind only the chords the application means to
take: the workshop's Alt+← and Alt+→ walk its previews instead of the browser's history, and a `context_menu` keeps
Shift+F10 only while focus is inside its target. The context-menu key and Shift+F10
are the keyboard's way of asking for that menu, opening it under the focused control; the pointer asks with a
secondary click or, by a finger or a pen, a long press, and opens it where it pressed. All three end in the
same request, so the menu, its rows, focus and dismissal are the same whichever asked.

## Groups that are one Tab stop

A set of tabs and a radio group are each one control made of several, and Tab treats each
as one: it lands on the chosen item, or on the first while none is chosen, and the next Tab leaves the set.
Inside, the arrows move focus from item to item and choose the item they reach, wrapping at either end, and
Home and End go to the first and the last. A `tabs` with `activation:TabsActivation::Manual` moves focus alone, and
Enter or Space chooses the tab it is on, for panels that take a while to show:

| Group | Arrows |
| --- | --- |
| `tabs` | Left and Right along a horizontal bar, Up and Down along a vertical one, passing over a disabled tab |
| `radio_group` | all four: Right and Down toward the last item, Left and Up toward the first, passing over a disabled radio |

Left and Right follow the writing direction the items sit in (`use_direction_at`): the surface's, unless a box around
them says one of its own with `dir:`. So in a right-to-left surface, where the first item is laid out on the right,
Right moves toward the first item and Left toward the last, and inside a `dir:ltr` box the other way round.

Each item is a control that holds focus itself, so a reader follows the arrows as it follows Tab. That is what
sets these apart from a toolbar or a tree, which keep focus on themselves while a cursor walks items that never
hold it. Only one item is a Tab stop at a time, and the stop moves with focus: the item holding focus is the
stop, and while focus is outside the set the chosen item is. A press, or a reader moving to an item, gives
that item focus directly. On web-dom only the stop has `tabindex="0"` and the other items `-1`, so the
browser's own Tab walk enters and leaves the set the same way.

A group of one's own is a `RovingGroup` (re-exported as `telar::RovingGroup`), made with the `RovingAxis` its
arrows walk and where the group's box is. Each item claims its place where it is built, `group.claim(focus_id,
chosen, choose, value)`, saying whether it is the item chosen and how to choose it, and its control joins with
`StyledContainer::roving(&group, member)`, before or after `stop`; the arrows walk the items in the order they are drawn. The item keeps the axis's arrows, Home and End on top
of the keys it declares.

## Scroll areas

Tab leaves whatever holds focus unless that keeps the key, as an editor that indents does: the window moves focus
itself, so no control has to answer Tab to let a person out.

A scroll area that is not a control is a Tab stop while its content overflows and no Tab stop inside it is
reachable, and for as long as it holds focus (see [accessibility.md](accessibility.md#regions-that-scroll)).
Focused, it scrolls the way a page does, by a line for an arrow and by the view less a line for a page:

| Key | Scrolls |
| --- | --- |
| Up, Down | a line, while the content is taller than the view |
| Left, Right | a line, while the content is wider than the view. The arrows move the view the way they point, in a right-to-left layout too, as a browser scrolls |
| Page Up, Page Down | a page up or down |
| Space, Shift+Space | a page down or up |
| Home, End | to the top or the bottom |

A scroll that comes to rest at snap points (see [primary-scroll.md](primary-scroll.md#snap-points)) lands each
of them on a point: an arrow on the next one the way it points, a page key on the one nearest a page on, and
Home and End on the first and the last.

It keeps only the keys for the axes its content overflows, so a block that only scrolls sideways leaves Up,
Down, the paging keys and Space to the page around it, and a key held with Ctrl, Alt or Command is left to the
app's shortcuts, as one held with Shift, but for Space, is to the text selected in it. A press inside it focuses it as a tap does, without a ring, which is also what a browser does
with the element, and Tab or the app focusing it shows the ring. A control scroll area (a tree, a list box)
keeps its role's keys and the ones it declares with `consumes_keys` (a list box adds the paging keys and the
characters it finds a row by), answers them with `on_key` first, and scrolls with the keys it leaves. In a view it is
the `scroll` itself that has the `role:`, with `consumes_keys:`, `on_key:`, `active_descendant:` and the rest of what a
control says:

<!-- rsx
[logic]
#[derive(Clone, PartialEq)]
struct Fruit {
    id: u32,
    name: String,
}
fn walk(_key: &Key) -> bool {
    false
}
let fruits = signal(Vec::<Fruit>::new());
let cursor = signal(None::<FocusId>);
-->
```rsx
scroll role:listbox a11y_label:"Fruit" on_key:(|key| walk(key)) active_descendant:$cursor multiselectable
    for fruit in $fruits key fruit.id
        text "{$fruit.name}"
```

## Per target

| Target | Behavior |
| --- | --- |
| web-dom | The browser owns Tab and scrolling. The reconciler writes each focusable box's set to `data-telar-keys`, its identity to `data-telar-focus`, and `tabindex="0"` for Tab stops (`-1` for other focusables). The platform's `keydown` listener reads the set from the element the key was sent to and calls `preventDefault` only for a key or chord that element keeps or the app's [shortcut tables](#shortcut-tables) answer, read with the modifiers held as [the declaration](#the-declaration) says and by the [readings](#what-a-press-can-stand-for) a table matches it by. Otherwise the browser's default runs. |
| web (canvas) | Nothing on a canvas is a native control, so the platform keeps Tab, Space, the arrows, Page Up/Down, Home, End and Backspace whenever the surface has focus (`WebPlatformConfig::owns_keyboard`), read as a declaration is, so a key held with Ctrl or Meta stays the browser's; the same keys with Alt, and with Shift and Alt, are kept too. On top of those it keeps what the focused control keeps and what the app's [shortcut tables](#shortcut-tables) answer, as the runner reported them after the last frame (`Window::set_consumed_keys`), so Command+← in a focused field on a Mac moves its caret rather than going back in the history, so a Ctrl or Alt chord with a letter is the browser's unless a table takes it. Telar walks its own Tab order, except at its ends: see [Where Tab goes at the ends](#where-tab-goes-at-the-ends). |
| desktop, Android, TUI, headless | Unchanged. No native default action competes for the keys, so every key reaches the app and Telar walks its own Tab order, wrapping at its ends. The declaration is still built, so a future backend with native focus can read it. |

## Where Tab goes at the ends

Each platform states a `FocusBoundary` (`telar::FocusBoundary`, the `focus_boundary` of the `SurfaceConventions` from `Platform::surface_conventions`) for what Tab does past the last focusable and Shift+Tab past the first:

- `Wrap` carries focus on at the other end, so the order is a loop. Desktop, Android, TUI and headless state it.
- `Release` clears focus and lets the surroundings take the key. The web states it on both renderers, so a keyboard user is never trapped in the app (WCAG 2.1.2).

A modal layer that holds focus traps Tab under either boundary: Tab wraps inside it. A control that keeps Tab, such as a text area that indents, keeps it at an end too.

A modeless layer (`Modality::Modeless`, such as a `drawer` or a `popover` with `modality:Modality::Modeless`) traps nothing: its controls come after every control of the page, wherever the layer was declared, and Tab walks out of it and back under the surface's boundary. That is where the document holds it: an overlay is drawn over the page and a document renderer places it after the page, where the browser's own Tab meets it on web-dom, so every target walks the same order. Shift+Tab from its first control goes to the page's last; Tab past its last control is past the end of the order, which wraps to the page's first control under `Wrap` and leaves the app under `Release`, from where Shift+Tab comes back. Escape and Back close it only while the keyboard is inside it, giving the keyboard back to where it was as a modal layer does, or on the control it was opened from (`owned_by:`), where the keyboard stays: the opener speaks for the layer it opened. With the keyboard anywhere else on the page they are the page's, a shortcut table of the page hears Escape, and the layer stays open. Escape in a field inside the layer hands the keyboard to the layer's dialog (see [Editing text](#editing-text)), so a second Escape closes it, as in a modal layer.

A disclosed layer (`overlay disclosed`, from Rust `Overlay::disclosed`, such as a `navigation_menu`'s panel or a `hover_card`) is a modeless layer that leaves the keyboard where it is as it opens, since the pointer resting on what opened it opens it too and the keyboard was not asked for: the control it is owned by hands the keyboard in when the person asks, as a navigation menu's item does on Down. Its controls come right after the control it is owned by, before whatever follows that control, as a disclosure's content follows its button: Tab from that control enters it, Tab from its last control goes on to what follows the control, and Shift+Tab walks back the same way. A document renderer places it right after that control's element, where the browser's own Tab meets it on web-dom, and the owner is read as it changes, so one panel a menu moves from item to item follows each item; while it names no owner it is walked after the page as every modeless layer is. It closes on Escape and gives the keyboard back as every modeless layer does, and a press outside it closes it and still reaches what it lands on.

A layer that takes the keyboard as it opens puts it, in this order of preference: on a box inside the layer marked `autofocus` whose condition reads true, the innermost where one holds another and else the first in reading order, landing on it if it takes the keyboard itself and else where it would start the keyboard by the rest of this rule; on the first control inside the first box marked `autofocus:fallback` that holds one; where boxes are so marked and none holds a control, on the first box inside the layer marked `takes_focus`, and where none is so marked, on its first control; on whichever of those two there is. One exception keeps a phone's on-screen keyboard from rising unasked: when the press that opened the layer was a finger's and the control chosen is one that types text, the `takes_focus` box takes the keyboard instead, unless that control is itself marked `autofocus`. The Tab order stays the order the layer reads in. `autofocus` takes a condition, `autofocus:(expr)`, or none, which always holds; from Rust it is `Accessible::autofocus`, and `autofocus:fallback` is `Accessible::autofocus_fallback`. A field built with `input focus_when_built` is another thing: it takes the keyboard the moment it is built, wherever it stands, as an editor opened in place on a page does. A box marked `takes_focus` holds the keyboard without being a Tab stop: it draws no ring, a reader hears it focused with its content inside it, and Tab from it goes on to the first control inside it. The catalog's `dialog` marks its body and its footer `autofocus:fallback` and its dialog `takes_focus`, so a dialog opens on its first field or its first action rather than on the Close beside its title, and on the dialog itself where neither holds a control, so the Close shows no tooltip and the first Escape closes the dialog. Its `initial_focus:InitialFocus::Panel` marks the dialog itself `autofocus`, so it opens on the dialog whatever it holds, and a control inside marked `autofocus` is inner to it and wins over it, as a deletion's Cancel does. A `date_picker` marks the day it shows `autofocus:fallback`, so a popover holding one opens on that day. A `popover` marks nothing and its panel `takes_focus`, so it opens on its first control, and on the panel itself where it holds none.


## Focus brings a control into view

Focus that arrives from the keyboard or from the application brings the box it lands on into view in every scroll it sits in, moving each no further than it has to, as Tab does in a document: Tab past the bottom of a long list follows the list down. A box larger than a view that already shows part of it is left where it is, since what of it the keyboard is on, an editor's caret, is the box's own to bring into view. Focus a press gives is not moved: the box is under the pointer. A box not yet laid out is left where it is. The same on every target; on web-dom the browser scrolls the element it focuses as well, to the same place.

Whether one control holds focus (`focus::is_focused`) is a signal of its own for each control: what reads it runs again when that control gains or loses focus, not whenever focus moves between two others, so a move of focus on a page of thousands of controls redraws the two it moved between.

On web-dom the browser already walks past the last box, so `Release` only decides what the app does with a Tab it is handed. On a canvas the platform has to decide about a Tab before the app has heard it, so after each frame the runner tells the window, through `Window::set_tab_leaves`, which of Tab and Shift+Tab would run off an end. For those the platform leaves the default action alone, so the browser moves focus out of the surface, and does not deliver the key. A canvas drawn inside another tree (`NestedCanvas`) always releases, to the tree around it. A hot-reloaded build's window follows the boundary of the platform that shows it, like any window.

## Focus on web-dom

The browser walks Tab natively through the `tabindex="0"` boxes, in document order, which is the order Telar
registers them in. It leaves the app past the last one. Telar's focus follows the document:

- The reconciler listens for `focusin` on the host and posts `Event::BoxFocused { box_id }` for a box with
  `data-telar-focus`. The runner answers with `focus::follow_box`, which focuses that box as keyboard focus,
  so the ring shows. A box that already holds focus is left alone, so the echo of a tap keeps its ring off.
- A Tab the focused box does not keep is not delivered to the app as a key. The browser already moved focus,
  and the app hears where it landed through `BoxFocused` instead of stepping a second time. Every other key is
  still delivered, so app-level shortcuts keep working while the page scrolls.
- A text field is typed into through a hidden editable element that sits at the end of the host and carries
  the field's keys. On a Tab the field does not keep, that element hands focus to the field's own box before
  the browser's default runs, so the walk starts where the caret is.
- Focus that leaves the app for content beside it, or for the browser's own interface, posts
  `Event::FocusLeftBoxes`, and the runner clears Telar's focus. No box stays focused and no ring stays drawn.
  When Tab or Shift+Tab brings focus back, `BoxFocused` picks up the box it lands on. A window that only
  loses focus is different: the focused element stays focused, and nothing is cleared.
- Focus that lands on a link inside a paragraph, whose `<a>` the browser puts in its own Tab order, posts
  `Event::RunFocused` with the paragraph's box and the span the link is, and the link holds Telar's focus as it does
  on every other target (see [links.md](links.md#links-inside-a-paragraph)). While the app's focus is on one, its `<a>`
  holds the document's, and inside a modal it keeps Tab for the app.
- Focus that lands inside the app on something that is neither posts `Event::FocusLeftBoxes` too: a scroll area
  Firefox makes focusable. Without it the box Telar had focused kept its ring and kept answering keys. The host itself and the hidden entry a field types through are Telar's own places to
  park focus, and focus on them changes nothing.
- The reconciler only takes focus back when it is inside the app or has fallen to `<body>`. Focus a person
  moved elsewhere on the page stays there.

## What shows where the keyboard is

Every element that can hold focus shows it, on every target:

| Target | Indicator |
| --- | --- |
| desktop, Android, web (canvas) | Telar's ring: the focused control's `focus_style`, or for a `stop`/`to:` box that named none the theme's ring, a band in `focus_ring` (the text color, 2 px) with a hairline in `focus_ring_inner` (the surface color, half as wide) just inside it, so the ring shows on a filled control as well as on the surface around one. On a control whose value is wrong the band is in `focus_ring_invalid` (the error color), since the ring covers the frame that says so. A list, a tree or a toolbar draws the same ring on the item its cursor rests on, and a list or a tree with no such item on its own box. It shows when the keyboard (Tab, an arrow, the app focusing something) reached the control, not after a tap, the way `:focus-visible` does. A text entry shows it however it was reached, since a tap on a field is the start of typing. A link inside a paragraph wears the theme's ring around its words, one on each line they are broken over. |
| web-dom | The same ring, both bands painted as outlines: the band on the focused box, the hairline on a frame just inside it. The document's own outline is removed only from the boxes Telar rings (`data-telar-focus`), so there is one ring and not two. Anything else the browser focuses inside the app (a link inside a paragraph, a scroll area Firefox makes focusable) keeps the browser's `:focus-visible` outline. In forced-colors mode both bands are `Highlight`. |
| TUI | The ring becomes a box-drawing frame in the cells around the content. A cell has one color behind one glyph, so there is no room for a hairline beside the band: the frame is drawn in whichever of the two ring colors stands out more from the box's fill. A box one row tall keeps only the uprights, and a box a cell or two wide recolors its mark. A box its content fills, such as a link with no padding, has no such cells and its words are drawn over the frame, so the theme's ring also tints the background of a box that has no fill of its own; a cell keeps its background under a glyph. A link inside a paragraph is shown by that tint alone, on its words. The plain-text reading (`TELAR_TUI_READING`, see [accessibility.md](accessibility.md)) ends the focused line with `, focused`. |
| headless | Nothing is shown. The snapshot's `AccessNode::focused` still says which node holds focus. |

A box that frames a control without being one, such as a field's border around the line it types into,
draws the ring for it with `StyledContainer::frames_focus_of`, `frames_focus_of:` in `.rsx`, which reads the control
as the box is drawn. `input_frame` does, and so `text_input` and `number_input`. A control that draws a ring of its own, such as a box made a control, says it is ringed by its frame while it is with `StyledContainer::ringed_by_frame`, `ringed_by_frame:` in `.rsx`, so its focus shows once: a radio, checkbox or switch does inside a `control_card`, which rings it and passes it every press on the card, and the title of a `card` pressed as a whole does, the card ringing it and passing it every press the controls the card holds do not take; an `input` draws none. It also passes a tap on itself that no control inside it handles to that control, with `StyledContainer::presses`, `presses:` in `.rsx`, as a label passes one to the control it names: a tap on the frame's padding or on a glyph at its edge activates the control, or focuses it when activating does nothing, as for a field. `select` sets its combobox in an `input_frame`, so a tap anywhere on its frame opens the list. A box that only focuses the control, opening nothing, takes `StyledContainer::focuses`, `focuses:` in `.rsx`: a `captioned` caption does, so a tap on a `select`'s caption focuses the select and leaves it shut, and the control shows its ring, since the tap landed somewhere else. A bare `input` in `.rsx` is the
unstyled kernel primitive and shows only its caret, so the box around it should frame it.

## Shortcuts

A shortcut is written once, portably, and shown and matched the way the platform it runs on does. `Chord`
(in `telar-platform-core`, re-exported as `telar::Chord`) reads it from text: `"Mod+Z"`, `"Mod+Shift+Z"`,
`"Alt+↑"`, `"F5"`, `"Ctrl++"` (a key that is itself `+` comes last, or is written `Plus`), and `"Num7"` for [the keypad's](#the-keypad) alone. `Mod` is the primary modifier: Command
on a Mac, Ctrl elsewhere. `Ctrl`, `Cmd` (or `Meta`, `Super`), `Alt` (or `Option`) and `Shift` name one key
everywhere. A Mac's own symbols read back too, so `"⇧⌘Z"` is Shift+Command+Z.

| Written | On a Mac | Elsewhere |
| --- | --- | --- |
| `Mod+Z` | ⌘Z | Ctrl+Z |
| `Mod+Shift+Z` | ⇧⌘Z | Ctrl+Shift+Z |
| `Alt+S` | ⌥S | Alt+S |
| `Ctrl+Shift+D` | ⌃⇧D | Ctrl+Shift+D |
| `Mod+Enter` | ⌘⏎ | Ctrl+Enter |

`Chord::text(convention)` writes it the platform's way: a Mac's symbols in its order (⌃⌥⇧⌘) with nothing
between them, and elsewhere words joined with `+` in the order Ctrl, Alt, Shift, Meta. `keys(convention)`
gives the same one key at a time, which is what `kbd` puts on its caps. Both take the convention rather than
reading one, so what a chord shows is always the convention its caller names: the active surface's is
`telar::keyboard_convention()`.

Matching follows the same rule. `Chord::matches(&press, convention)` asks for exactly the chord's
Ctrl, Alt and Command; a letter matches in either case with exactly the chord's Shift, and any other character matches
whatever Shift it took to type it, so `?` needs no `Shift+`. `telar::chord_pressed(&chord)` asks it of the press
a key handler is being run for, under the active surface's convention. What a press counts as on a layout that prints
something else on the key is in [What a press can stand for](#what-a-press-can-stand-for).
`ModifiersState::is_primary(convention)` says whether the primary modifier of `convention` is held, for a
handler that asks without a chord.

The convention is the `keyboard` of the `SurfaceConventions` the platform reports
(`Platform::surface_conventions`), which the runner puts each surface on before the app's tree is built
there, and is read back for the active surface with `telar::keyboard_convention()`:

| Target | Convention |
| --- | --- |
| desktop | the operating system it was built for: Mac on macOS, PC elsewhere |
| web | the system the browser says it runs on (`navigator.userAgentData.platform`, else `navigator.platform`), so a page shows ⌘ on a Mac and Ctrl+ on Windows. PC when the browser says neither |
| TUI | PC: a terminal keeps Command for itself, so what reaches the app is Ctrl |
| headless, snapshots | PC, so a frame does not depend on the machine that drew it |

A hot-reloaded build and an embedded guest each carry their own copy of every surface's convention, so the
host hands over the conventions of the surface the guest draws in: a hot-reloaded build's window is put on
them before its tree is mounted, and an embedded guest's surface is built on those of the host's surface it
is drawn inside. A guest shows a shortcut the way its host matches it.

A command can also take chords pressed one after another. `KeySequence` reads them from text whose steps are
parted by whitespace, each read as `Chord` reads it: `"Mod+K S"` is Mod+K, then S, and a `+` joins the keys
of one step however it is spaced, so `"Ctrl + +"` is one step. A single chord is a sequence of one step, and
`KeySequence::chord()` gives it back. `KeySequence::text(convention)` writes each step the platform's way,
parted by a space.

`kbd` and `tooltip` show a `KeySequence` handed as `shortcut` the platform's way, and the controls that
[run a command](#controls-that-run-a-command) show its keys so. A
reader hears the same text that is shown, a sequence step after step (`Ctrl+K, then S`). `keys!("Mod+Z")`
writes one in the source, and text that names no sequence is a compile error there, naming the step that names
no chord; text read at run time goes through `KeySequence::parse`. A test pins what a shortcut shows by putting its surface on conventions of its own with
`telar::backend::set_surface_conventions`, which hold for the surface active when it is called.

### Declaring commands

What an application does is declared once, as an enum: what each command is called, what it is shown by and
the keys that run it.

```rust
#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "editor")]
enum Edit {
    #[command(label = "Save", group = "File", keys("Mod+S"))]
    Save,
    #[command(label = "Zoom in", group = "View", keys("Mod+="), unlisted("Mod+NumAdd"), repeats)]
    ZoomIn,
}
```

| Written | Says |
| --- | --- |
| `#[commands(name = "editor")]` | the set's name, which begins each command's own: `editor.zoom_in`, the same in every language, for a file of settings, a log or a test |
| `label = …`, `group = …` | what the command is shown and announced by, and the heading it is listed under: expressions giving a `String` or a `&str`, worked out at each read, so `label = t!("save")` follows the language |
| `keys("…", "…")` | the shortcuts that run it, the first the one a control shows |
| `unlisted("…")` | shortcuts that run it too and are shown nowhere, as the keypad's twin of a key |
| `repeats` | runs again while its key is held; any other command runs once for each press |

The keys are read as the program is compiled, on a Mac's convention and on the others'. Text that names no key,
a shortcut two commands of the set have, and one that begins another's sequence, which could then never be
pressed whole, are each an error on the line that wrote it.

The derive implements `DeclaredCommand`, which answers for one command, and `CommandSet`, whose `all()` lists
them. A command only known as the program runs, one of a plugin or a script, implements `DeclaredCommand` by
hand on the type that holds it.

### Giving commands other keys

A person can be let change the keys of a command, or take them away. `rebind_command` gives a command the shortcuts it runs on
in place of its own, none for a command left without any, and `restore_command_keys` gives it back those it is declared with.
What was given is one map for the application, read reactively, so the shortcut, a menu's row, a tooltip, `command_help` and
what a reader hears change at once in every window. `AnyCommand::keys` says what is in force and `declared_keys` what was
declared; a command given other keys loses its `unlisted` ones too.

```text
for command in AnyCommand::all_of::<Edit>()
    key_recorder label:(command.label()) value:(command.shown_keys()) steps:2 on_record:(record(&command))
```

`key_recorder` is the field a shortcut is pressed into. Pressed, it keeps every key until a chord, or a sequence of up to
`steps` of them, is in; Escape gives up and Tab goes on. It hands what it recorded to `on_record` and shows what `value`
reads, so the application decides: `command.conflicts(&keys, &all)` lists the commands among `all` that have the same keys,
or ones that begin them or go on from them, for it to refuse, to ask, or to take them away from the other. What it records means
the same everywhere (`KeyPress::chord`): the primary modifier is `Mod`, and a letter of another script is the Latin one of its
key. It refuses a character typed with `AltGr` and [a chord the host never gives](#shortcut-tables).

`telar::keep_rebound_keys("editor.keys")` keeps the map between runs under that [preference](user-preferences.md), only what
differs from the declarations, a line for each command: its name, then each shortcut after a tab, written portably (`Chord` and
`KeySequence` implement `Display`: `Mod+Shift+Z`, `Mod+K S`). The keys of a command nothing declares are kept, since a plugin
that does may load later. Call it in the setup block of `app!` or as the application builds. `ReboundKeys` reads and writes the same text for a file of settings of the application's own.

`set_character_shortcuts(false)` turns off every shortcut that begins with a character alone, `/` or `G I`. Offer it as a
setting where the application has any: a person who dictates runs one with each word said outside a field.
`keep_rebound_keys` keeps it too.

The [commands of an Edit menu](#the-commands-of-an-edit-menu) are answered by a focused field on the platform's own keys whatever
they are given: only the tables that bind them follow.

### Controls that run a command

A `button`, a menu's `item` and a `tab` take a `command`, which some box [binds](#shortcut-tables):

```text
menu
    button slot:"trigger" label:"Edit" variant:ghost
    item command:Edit::Undo
    item command:Edit::Redo
```

The command gives the control its label, unless the call writes one; the keys it shows, in the row of a menu and in the
tooltip of a button and a tab, and says to a reader; and whether it can be used, since the control is disabled while the
command cannot run, in addition to its own `disabled`. A press runs the control's own `on_press`, if it has one, then the
command; a press on a `tab` chooses the tab as on any other, choosing it being what the command does. A `selected` beside a `command` says whether what the
command turns on is on, and only the command changes it. A control of one's own is a box: `box role:button command:Edit::Undo`,
or `StyledContainer::command`, whose press runs the command unless the box has an `on_press`, which then calls
`telar::run_command` itself.

A control in a toolbar or in a menu acts on what held the keyboard before the control took it, so Copy acts on the field
being typed into, and gives the keyboard back to it: a menu always, and a control pressed with a pointer. The command is looked up

1. on the boxes around the control, the nearest first, up to those that hold what it acts on as well;
2. on the boxes around what it acts on, the nearest first;
3. among the other tables of `CommandScope::Surface` on the surface, as the page reads.

The first box that binds the command answers, whether or not it can run it now. A control inside a modal finds only what is
bound inside that modal, as its keys do. A command nothing binds where the control looks leaves the control disabled, and a build
with debug assertions logs it once: bind the commands of an application at its root. A `menubar` binds nothing: the commands its
menus name are bound on a box as any other, so their keys run them with every menu shut.

### Listing commands

A command menu and a page of shortcuts are written from the declarations, so neither repeats a label or a key:

```text
command_menu label:"Commands" open:(COMMANDS) children:(command_rows(AnyCommand::all_of::<Edit>()))

dialog open:(SHORTCUTS) title:"Keyboard shortcuts"
    command_help commands:(AnyCommand::all_of::<Edit>())
```

`command_rows` makes a row for each command under its group's heading, disabled while the command cannot run from where
the keyboard was, and `command_help` lists the commands that some key runs with their shortcuts. Both take a list of
`AnyCommand`, which `AnyCommand::all_of` makes from a set and the lists of several sets are joined into; a command that
opens the menu itself is left out of the list as from any other. Among rows of the application's own, the rows of
`command_rows` are one more part of what is collected into `Rows`.

### Seeing what each key does while the app runs

The **State** tab of the devtools has a **Shortcuts** panel for each surface a command is bound on, with nothing to
register. It lists the live commands in the order a key asks them, with the keys in force, the scope, the box they are
bound to and whether they can run now, each with a button that runs it. Under them come the conflicts: two commands bound
in the same place, where one takes the keys of the other or begins its sequence.

Over that it says which keys are held, and its history says what became of the last presses: every way the key was read,
the surest first, and who took it, as the press itself went. That is the command it ran, or the focused control, a sequence,
the layer on top or a field it was typed in. When nobody took it, the history says why: the command is behind a modal, on a
box hidden or disabled, or answers only with the focus in its box, or none is bound on those keys. A command that cannot
run now and one a held key does not run again say so too.

What is typed in a field is private: the panel says that a key was typed as text and never which.

### The commands of an Edit menu

`EditCommand` is a set the framework answers: `Undo`, `Redo`, `Cut`, `Copy`, `Paste` and `SelectAll`, labeled in the
languages the framework ships. An Edit menu names them and binds nothing:

```text
menu
    button slot:"trigger" label:"Edit" variant:ghost
    item command:EditCommand::Cut
    item command:EditCommand::Copy
    item command:EditCommand::Paste
    separator
    item command:EditCommand::SelectAll
```

The field that had the keyboard before the menu answers the last four, and has it back once one ran. `Cut` and `Copy` are
disabled while nothing is selected in it, and in a masked field; `Copy` and `SelectAll` then act on the
[text selected outside a field](#selecting-text-outside-a-field). `Paste` is disabled where the clipboard can only be read as the
person pastes, in a browser and in a terminal, whose own paste reaches the field as ever; a platform says which it is with
`Clipboard::reads_on_demand`.

A field keeps no history, so `Undo` and `Redo` are disabled until a box binds them. An application with a history of its
own binds them at its root, and a canvas whose shapes are cut and copied binds those as well, within itself:

```text
let undoing = commands_from(CommandScope::Surface, || vec![EditCommand::Undo, EditCommand::Redo], move |command| …);
let shapes = commands_from(CommandScope::Within, || vec![EditCommand::Cut, EditCommand::Copy], move |command| …);
```

### Ctrl+C in a terminal

A terminal app reads Ctrl+C as a key, and by default takes it for a request to close: the app closes, unless a page
[holds unsaved work](navigation.md#leaving) and asks first. Pressed again with nothing else in between, it closes the
app without asking, and it ends one that hangs, so there is always a way out. An app that wants the chord for itself
sets `TuiOptions::quit_on_ctrl_c` to `false` and has to offer another way to leave.

## Editing text

`Input` is the editor of every field, of one line or of several as its `Lines` say, so every field edits
alike. Of `Lines::One`, Enter runs `on_submit`; of `Lines::Several`, Enter breaks the line, or runs `on_submit`
with Shift+Enter and Alt+Enter breaking it where its `EnterKey` is `Submits`, and the vertical arrows move by the rows on
screen. A field that sends on Enter breaks the line instead where a finger is what a person points with
(`PointerHover::Unavailable`), since an on-screen keyboard has no Shift+Enter, leaving the sending to a control
beside it. Enter with Ctrl or Command is no field's: bind a command to `Mod+Enter` to send with it. While an input method composes, Enter is the input method's, confirming what it composed: the field
neither sends nor breaks the line. In both, Tab moves focus on and Shift+Tab back, unless the field indents
(below). In both, Escape runs `on_cancel` and hands the keyboard to the nearest box around the field marked
`takes_focus`, such as the catalog's `dialog` and `drawer`, which draws no ring, so a second Escape closes the
layer the field is in, modal or modeless alike; with no such box around it, as on a page, the keyboard is left
nowhere. In both, a press puts the caret beside the
letter under it, a drag selects from there (on a mouse; a finger drags the page), a double-click takes a word
(a number with its separators, `1.25` or `1,000`, is one), a triple-click takes the line in a field of several
and the whole value in a field of one, and Shift with a press extends the
selection. A drag after a double- or triple-click goes on by whole words or lines. `Shift` with the arrows,
Home and End, and `Mod+A`, select from the keyboard; copy, cut and paste are on the primary modifier. The field answers `Mod+A`, `Mod+C`, `Mod+X` and `Mod+V` with nothing else held, so `Mod+Shift+V` and the like stay the app's shortcuts and the host's while a field has the caret.

A line never wraps in a field of one line, nor in one of several whose `Lines::Several` says
`TextWrap::NoWrap`: one longer than the box is cut at
the box's edges and scrolls sideways under it to keep the caret in view, as a horizontal wheel or swipe over it
does too, and a field the keyboard leaves shows the start of its value again. A field of several lines in a scroll
area brings the caret's row into view of it as the caret moves, rows typed past the bottom of the view included.

### Selecting text outside a field

Text a person reads is not selected unless the app says so: `selectable` on a `text`, `box`, `row`, `col`,
`grid` or `scroll` (`.selectable(|| true)` in Rust, through `telar::Selectable`) makes the text of the box and of
everything inside it one block, a block inside another being part of it. In a block a mouse press starts a
selection where it lands and a drag stretches it, from one paragraph into the next and across every `span`
of each; a double-click takes a word and a third click the whole paragraph, and a drag after either goes on
by words or paragraphs; Shift with a press stretches what is selected. A finger held still on a word selects
it, unless a box at or above it answers a long press or a context menu itself. The pointer shows the text cursor
over text a block selects.

A block may sit in a box that is pressed or dragged, a card or a notification, and each stroke is one's or the
other's, the same on every target:

- **A stroke that selects is the text's.** Once a stroke that began on the text selects something there, it
  presses no box around it, drags none, and shows none pressed. The second click of a double-click selects a word,
  so it is neither a press nor a double press of the box; its first click pressed it as any click does.
- **A click that selects nothing is the box's**, so a card made of selectable text keeps its press and a link
  is followed. The one click that is not is the one that lets go of what was selected in that text: it does only
  that, and the next one presses.
- **The mouse drags no box by its text**, nor scrolls by it an area with `drag_scrolls:`: a stroke from the
  text selects. The rest of the box is where the mouse drags it, and from there nothing is selected.
- **A finger or a pen dragged from the text drags the box or scrolls**, as over any page, and selects nothing. Held
  still until it selects a word, it drags, scrolls and taps nothing from then on.
- **The keyboard presses the box as ever**, whatever is selected in it.

What a finger selected gets a handle at each end and a bar beside it, on every target that draws its own selection.
Dragging a handle stretches the selection from that end, past the other one too, into the paragraphs around and into
what a scroll area shows as the finger rests near its edge; Escape mid-drag puts the selection back. The bar offers
Copy, which lets the selection go once it is on the clipboard, and Select all, which takes the block. It takes no
focus, a reader finds its two buttons after the block, and it stands on the theme's `surface`, `border` and
`radius_surface`, the handles in its `primary`. Escape, Back and a tap elsewhere put all of it away; a finger that
scrolls does not. Its words are `copy` and `select_all` under `[telar]` in the application's catalog, which carries
English, Spanish and Arabic already. A mouse dragged past the edge of a scroll area scrolls it as it selects.

Once something is selected, keys nothing focused took act on it: Shift with the arrows, the word chords,
Home and End and the edge chords of the keyboard convention stretch it as they would a field's selection,
from one paragraph into the next at their ends; `Mod+A` takes all of the block the selection is in, or the
block the focused control is in when nothing is selected; `Mod+C` copies it, the paragraphs on lines of their
own, each as it was written, a box set among a paragraph's words copied as the words it shows (see
[inline-boxes.md](inline-boxes.md)). A focused field answers its own copy and its own Shift with the arrows first.

`use_text_selected()` reads whether any of it is selected on the surface, so there is something to copy, and is heard only as
that starts and as it ends. A window that takes no keyboard, a panel of a desktop shell, asks for it while it reads
true, so that `Mod+C` reaches it, and lets it go after. What is selected in a field is not counted: the field has the
keyboard already.

`selectable:false` on a box inside a block leaves its text out: a selection passes over it, no copy takes it
and no text cursor shows over it, as the numbers beside the lines of code are. The nearest box that says either
wins, and `selectable:(…)` follows what it reads. `copies:"…"` on a box or a picture (`.copies(|| …)` in Rust)
is what it copies in place of what it shows, a mention the name it stands for and a picture its words: a
selection takes the box whole or not at all, and a control that says it is copied; while it reads `None` the box
copies what it shows. The cells of a `row` are copied with a tab between them, those with no words of their own
included, and the paragraphs of one cell with a space, so a table pastes into a sheet.

The rows of a `virtual` loop are part of the block while they are built. Say what each copies, `copies:"…"` on the
loop (`VirtualRows::copies` in Rust), and all of them are, built or not: a selection dragged from a row and
stretched with Shift to one a thousand below takes every row between, and `Mod+A` all there are, without building
any. A row taken from its first word to its last copies what the loop says of it, and one a selection starts or ends
inside copies what it shows from there; one whose words are `None` copies nothing, not even an empty line. The
rows a selection starts and ends in stay built while it lasts, however far they are scrolled away.

A copy carries what its words are beside their plain text, on every target whose clipboard takes it, so what is
pasted into a document, a message or a sheet is a heading, a list, a table or a link there, in the look of where it
lands: no color, face or size of the application goes with it. The parts are told by their roles, `h1`,
`list` and `listitem`, `table`, `row` and `cell`, the marks by the style of the words (strong, italic, struck
through, the theme's `font_family_mono`), and a link by where it goes, with its whole address: one inside the
application has one where its [`LocationFormat`](location.md) says the origin it is served at, and is plain words
where it does not. `copied_as:(…)` (`.copied_as(|| …)` in Rust) says what no role does: `CopiedAs::Code`,
`CopiedAs::Quote`, `CopiedAs::NumberedList { first: 1 }` on a `role:list`, and `CopiedAs::Link(destination)` on a box
that stands for a link's words. Words taken out of one paragraph go as words, and what the whole selection is inside
of, one item of a list, is left out. A row of a `virtual` loop taken whole is an item, a row of cells or a line of
code as the list it is in is; in Rust, one that holds more hands `VirtualRows::copies` a `ClipboardContent` with a
`FormattedText` of its own.

| Target | A copy carries |
| --- | --- |
| desktop | Plain text and HTML |
| web | Plain text and HTML, or plain text alone in a browser whose clipboard takes no other |
| TUI | Plain text: the terminal's sequence for it takes no other |
| Android | Nothing: there is no clipboard service there yet |

An application's own copy says the same: `copy_to_clipboard("words")`, or a `ClipboardContent` with its formatted
version. What a field copies is plain text.

A block is no Tab stop. The surface holds one selection: a new one replaces it, and a primary press anywhere
but on the text of a block lets it go. The text of a control inside a block (a button's label, a field's
value) is the control's and takes no part.

A selection outlives what changes around it. Text that grows keeps what was selected of it, a paragraph
arriving between the two ends is selected with the rest, and one arriving past them is reached by a drag
already begun, by Shift and by `Mod+A`. A paragraph that leaves with an end in it hands that end to the
nearest edge of the one beside it, toward the other end, so what stays selected was selected before; the
selection goes once none of the paragraphs it knew is left. In a document the browser holds the selection,
and the text under it is changed in place, so it does the same. The browser says what it selected as the selection
moves, which is what keeps the rows it ends in.

The band behind what is selected is the theme's `selection`. A document selects with its own selection
instead, in the browser's colors: the host keeps the document's selection off everything but a block, and a
block lets it in for all it holds but its controls and the boxes left out of it, so a page selects exactly what
every other target does. A copy there, from the keyboard or the browser's own menu, takes the words it takes on
every other target, as plain text. A selection that also takes text of the page around the app, or that runs from
one surface of it into another, is the browser's to copy, which knows only what the document holds.

### Moving and deleting by word

The caret keys and the deletion keys follow the keyboard convention of the surface
(`platform_core::keyboard_convention()`, `KeyboardConvention::Mac` or `Pc`), on every target alike:

| What | Mac | PC |
| --- | --- | --- |
| Move to the start of the word before, or the end of the word after | Option+←, Option+→ | Ctrl+←, Ctrl+→ |
| Select by word | Option+Shift+←, Option+Shift+→ | Ctrl+Shift+←, Ctrl+Shift+→ |
| Delete back to the start of the word before | Option+Backspace | Ctrl+Backspace |
| Delete on to the end of the word after | Option+Delete (fn+Option+Backspace) | Ctrl+Delete |
| Move to the start or the end of the row | Home, End, Command+←, Command+→ | Home, End |
| Move to the start or the end of the text | Command+↑, Command+↓, Command+Home, Command+End | Ctrl+Home, Ctrl+End |
| Delete back to the start of the row | Command+Backspace | none |

Words are drawn by Unicode word segmentation, the one a double-click uses, so a number with its separators
(`1.25`) and a contraction (`don't`) are one word. A move or a deletion by word goes past the spaces, the
punctuation and the line breaks between, to the end of the next word or the start of the previous one, and
from inside a word to that word's own end or start; with no word that way, to the end of the text. Without
Shift, a move by word with a selection goes from the selection's edge the way it points, and a deletion by word
deletes only the selection. A secret field does not tell its words apart: a move or a deletion by word goes to
the end of its text that way.

Any other chord of a caret key or Backspace is not the field's: Alt with an arrow on a PC, Ctrl with one on a Mac,
and Option with the vertical arrows, Home or End on a Mac move nothing and stay the host's and the app's
shortcuts'. The field declares the chords it answers, so a document keeps exactly those from the browser and the
browser's own editing of the text entry never moves or deletes a second time.

A deletion that arrives with no key, from a soft keyboard, a menu or a chord the browser answers itself, is
reported by the text entry as the browser's edit (`beforeinput`), and goes to the field as a deletion
(`Event::Delete` with a `TextDeletion`) rather than as keys: a cluster or a word back or on
(`deleteContentBackward`, `deleteContentForward`, `deleteWordBackward`, `deleteWordForward`), the row back to
its start (`deleteSoftLineBackward`), or the selection a cut took (`deleteByCut`). The field's own deletion keys
resolve to the same deletions, so both delete alike, and with a selection every deletion takes exactly the
selection.

### Pasting

Every paste reaches an editor as one piece of text, whichever gesture asked for it, and `on_paste` on `Input` and
`text_input` hears it before anything is inserted. The hook takes a `PasteRequest` and answers a
`PasteAnswer`. The request carries `pasted`, the text arriving as the gesture brought it; `text`, the field's
current value; and `selection`, the byte range of `text` the paste replaces (empty at the caret). An application
that spreads a paste over several fields reads the last two to tell, for instance, whether it lands mid-line:

- `PasteAnswer::Insert(text)` inserts `text` in place of the selection, or at the caret when nothing is selected.
  A field of one line still flattens line breaks in it, as it does for a paste with no hook.
- `PasteAnswer::HandledByApp` inserts nothing: the application took the paste and has updated what it keeps. The
  selection stays where it was.

A field with no hook inserts what was pasted. What a hook transforms goes in as one change of the bound value, so
whatever keeps a step per change of it, an undo, finds one.

A hook on `on_key` would not do this: it sees `Mod+V` only, never a paste from a menu or a middle click.

| Target | A paste is reported as |
| --- | --- |
| web-dom | The `paste` event of the hidden element the browser types into, so a menu, `Shift+Insert`, a middle click and `Mod+V` reach the hook alike: `Mod+V` is left to the browser, which pastes through that event |
| desktop | The primary modifier with `V`, read from the system clipboard. A middle-click paste from the primary selection is not reported: the window system gives the program no such event |
| TUI | The terminal's bracketed paste, whole |

On web-dom the field declares the clipboard chords as it does everywhere, yet its hidden element lets the
browser run `Mod+C`, `Mod+X` and `Mod+V` rather than handing them to the app: the browser copies and cuts the
element's selection, which is the field's, reports a cut as the deletion it makes, and hands a paste over as
above, which is the one way a page is given the clipboard without asking for it. What the browser copies or cuts the
element hands to the app's clipboard service too (`copy_to_clipboard`), so an app reading it finds the same
text on every target; the element of a secret field holds only its mask, and nothing is copied from it. On
every target a secret field keeps `Mod+C` and `Mod+X` and does nothing with them while it is masked, so what
was typed never reaches the clipboard; one revealed (`Input::revealed`) is copied from as any field. `Mod+A`
is the field's, which selects all, and kept from the browser.

### Tab in a field of several lines

A field that kept Tab for itself would trap a keyboard user: nothing after it could be reached without a
pointer (WCAG 2.1.2, No Keyboard Trap). So every field of several lines leaves Tab to move focus by default
(`TabKey::MovesFocus`), as a text box of several lines does by default on the platforms Telar runs on, and it
does not declare Tab among its keys, so a browser walks past it natively on web-dom.

An area whose text is indented, a code editor's, opts in with `tab_key: TabKey::Indents` in its
`Lines::Several`:

| Key | In an area that indents |
| --- | --- |
| Tab | inserts four spaces |
| Shift+Tab | moves focus back |
| Ctrl+Tab | moves focus on |
| Ctrl+Shift+Tab | moves focus back |
| Escape | hands the keyboard back, as in any field |

Ctrl+Tab is the way out the platforms' own text views that take Tab offer, Control-Tab on a Mac included, and
Ctrl is read on every platform rather than the primary modifier. Such an area declares Tab among its keys. A
browser keeps Ctrl+Tab for switching its own tabs and never delivers it to a page, so on the web the way out
of an area that indents is Shift+Tab or Escape. An application with an area that indents says how to leave it
where a person learns its keys.

## Input methods

An input method (Japanese, Chinese or Korean input, dead keys on some layouts, a phone's predictive keyboard,
dictation) composes text before it commits it. `Input` shows a composition where it will land:
inline at the caret, drawn with the field's text, underlined, and wrapped with the text in a wrapping area. The
part the input method is converting gets a heavier line, and the caret stands where the input method puts it
(none while a part is being converted). The bound value is not touched until the commit, so an application
reading it mid-word never sees half a word. The commit is typed once at the caret, in place of a selection; a
selection also gives way as soon as a composition starts, as typing over it would. A field of one line keeps the
first line of a commit, a field of several keeps its line breaks. While a composition is open the field ignores keys that reach
it anyway, because the input method owns them. If the keyboard leaves the field mid-composition, the field
types in what it was showing, as a browser's field does, and the next field starts with no composition.

The platform speaks to the field with `Event::Ime` (`telar-platform-core`'s `Ime`): `Preedit` for each step,
with the input method's cursor in bytes (`None` for no cursor), `Commit` for the end, and `Enabled`/`Disabled`.
The field tells the platform where its caret is. `ui_core::peek_ime_target()` answers for the field that holds the
keyboard with an `ImeTarget`: the caret's rect in surface coordinates, placed through every scroll and transform
above the field and through a `SurfaceFrame`'s placement for a field inside one, whether the field is secret
(a masked `Input` not revealed), the kind of text it holds (`TextKind`), whether it holds several lines, an
opaque id for the field, and how many times the person asked for the keyboard again (`asks`). The runner reads it
after every frame and calls
`Window::set_ime_target` when it changes. When the id changes, it passes `None` first, so a composition is not
carried from one field to the next.

An on-screen keyboard is raised apart from that, by `Window::raise_keyboard`: as a field takes the keyboard, and
each time the person taps the field that holds it already, or activates it with a screen reader, which is what
changes `asks`. The person may have put the keyboard away in between, which the app is not told, so a caret that
moves and a frame that is drawn never raise it, and neither does a finger that lands on the field to scroll the
page. A document target reads the caret off the field's element instead
(`Element::caret`), because there the browser decides where the element is.

| Target | What happens |
| --- | --- |
| desktop (winit) | The input method is turned on only while a field holds the keyboard (`set_ime_allowed`), so every key stays a plain key for shortcuts anywhere else. Its candidate window opens at the caret (`set_ime_cursor_area`). A secret field asks for `ImePurpose::Password`, which Wayland passes on to the input method; X11, Windows and macOS ignore it. `WindowEvent::Ime` becomes `Event::Ime`, with the cursor held to the composition's char boundaries. |
| Android | `raise_keyboard` shows the soft keyboard, and a surface where no field takes text hides it. Before it is shown the activity is told the field's input type (the class and variation of its `TextKind`, a password's variation while it is secret, several lines for an area) and an Enter that finishes a field of one line and breaks the line of an area (`set_ime_editor_info`). The native activity the backend runs on ignores that call, so its keyboard stays the full one until the backend runs on an activity that takes it. winit sends no composition events on Android, so text arrives as keys. |
| web-dom | The hidden element the browser types into stands on the caret's line, as tall as the line and running to the field's far edge, so the browser opens the candidate window at the caret and a phone scrolls the caret into view. The entry reports `compositionupdate` and the `input` events during a composition as `Preedit` (the cursor read from the element's selection, in UTF-16 units), and `compositionend` as one `Commit`. It swallows the text some browsers insert again once a composition is over (Safari's `insertFromComposition`, a late `input`), and the key Safari reports with `keyCode` 229 for the Enter that confirms a composition. A composition belongs to the field it began in: if the keyboard moves to another field, nothing more of it is reported, and a press that ends it by moving the browser's focus reports no commit, because the field typed the text in itself. A field asks for the keyboard of its `TextKind` (`inputmode`: `email`, `url`, `tel`, `numeric` for `Digits`, `decimal` for `Decimal`, and none for `Text` and `Number`, whose minus a pad of digits may lack), one that keeps capitals asks for them (`autocapitalize="characters"`), and its `Autofill` names what the browser may offer (`autocomplete`: `one-time-code`, `email`, `url`, `tel`, `current-password`, `new-password`). |
| web (canvas) | No input method yet. A canvas has no editable element for a browser to compose into, so text arrives as keys only. The window seam (`Window::set_ime_target`) is where a hidden element for the canvas would be placed. |
| TUI | Nothing to do. The terminal runs the input method itself and sends the committed text as keys. The terminal draws its own composition at the terminal's cursor, which Telar keeps hidden and does not move to the caret. |
| headless | `HeadlessWindow::ime_target()` returns what the window was last told, for tests. |

## Tests

`crates/renderer/renderer-dom/src/keyboard.test.rs` checks this contract in a browser: which keys are
prevented where, which boxes are Tab stops, that an unconsumed Tab never reaches the app, that a native focus
move is reported, that focus leaving for the page clears the app's, that a link inside a paragraph is reported as the run it is, and which
focused elements keep the browser's outline. `crates/platform/platform-web/src/shortcut_keys.test.rs` and `shortcut_keys.canvas.test.rs` check that a chord the app's commands answer is prevented wherever focus is, on a document and on a canvas, that one nobody answers is not, and that the focused element still keeps its own; `ui-core`'s `commands.test.rs` covers which tables count, and the workshop's `keymap.test.rs` that the host keeps every chord of its keymap. `plugins/telar-components/src/audit.test.rs` checks that a
keyboard-focused control wears Telar's ring in the document (see [accessibility.md](accessibility.md#audits)).
`crates/renderer/renderer-dom/src/controls.test.rs` sends Space and Enter to a switch and a toggle button
written as boxes with a role, and checks that the page keeps neither, that the platform hands each to the
box, and that its state attribute follows. `crates/renderer/renderer-dom/src/composition.test.rs` replays the
composition events each browser sends and checks where the entry stands, that a composed word reaches the
field as steps and one commit, that it stays with the field it began in, that what an input method writes
straight into the entry is typed, and that the entry is an `input` or a `textarea` as the field is.
`crates/renderer/renderer-dom/src/editor.test.rs` checks that the focused entry holds the field's text and
selection after typing, is a password showing the mask for a secret field and a field showing its text once revealed, asks for a numeric keyboard, capitals and a received code for a code field, the keyboard of each kind of text and the suggestions of each autofill, and for none of them otherwise, and goes by the field's name or
none. `crates/renderer/renderer-dom/src/entry_edits.test.rs` checks that each deletion a browser reports
deletes as much as its keys and with a selection exactly the selection, that the clipboard chords are left to
the browser while a paste reaches the field, and that a copy or a cut reaches the app's clipboard. `crates/renderer/renderer-dom/src/text_area_entry.test.rs` checks the entry stands on the row a wrapped area
has its caret on. `ui-core`'s `input.test.rs`, `text_area.test.rs`, `composition.test.rs` and
`ime_target.test.rs` cover what a field does with each `Ime` event and the caret it reports.

None of these press a real key. A synthetic `KeyboardEvent` is untrusted, so the browser runs no default
action for it: no Tab walk, no scroll, no activation. Trusted input in an automated browser comes only from
the WebDriver session (`POST /session/{id}/actions`), and `wasm-bindgen-test` gives a test no way to reach the
session it runs in. The runner keeps the session id and the driver's port to itself, and geckodriver turns
away a request that carries an `Origin` header, which every `fetch` from the test page does. Covering it needs
a host-side test instead: build a small document fixture to wasm, serve it, start geckodriver, and drive the
page with WebDriver key actions (Tab, Shift+Tab, Space, Page Down, Enter) through a WebDriver client, reading
`document.activeElement`, `scrollY` and the app's own state back with `execute/sync`. That harness is not
part of the workspace yet.
