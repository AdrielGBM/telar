//! [`Input`]: the text field, of one line or of several.

use std::rc::Rc;

use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::{ConsumedKeys, Event, Key, ModifiersState};
use reactive_core::{Binding, IntoReactive, Reactive, ReactiveSource, RwSignal, effect, untrack};
use renderer_core::{Autofill, Characters, LetterCase, TextKind, TextStyle};
use ui_tree::{Component, EventResult, RenderNode};

use crate::focus;
use crate::layout_item::LeafWidget;
use crate::layout_leaf::LayoutLeaf;
use crate::text_editor::{Caret, Editor, Lines, PasteAnswer, PasteRequest, Scrub, Underline};
use crate::{Handler, KeptHandler};

/// An editable text field bound to a `Binding<String>`, of one line or of several as its [`Lines`] say. A base primitive: unstyled (no border or background — wrap it in a `box` for the look). It requests focus on a press, and edits the bound signal from key events while focused, drawing a caret at the insertion point.
///
/// Of [`Lines::One`], the field is as tall as its one line where its call names no height, and the line never wraps: one longer than the box is cut at its edges and scrolls sideways under it, so the caret and what an input method is composing are always in view. A press puts the caret where it lands, a drag selects from there, a double-click takes a word and a triple-click the whole line, and Shift with a press extends the selection; so do `Shift`+arrows/Home/End and `Mod+A`, with copy, cut and paste on the primary modifier, Command on a Mac and Ctrl elsewhere. Option on a Mac and Ctrl elsewhere with the side arrows move by word (with Shift, select by word), and with Backspace or Delete delete one. An input method composes in place: what it has not decided on yet is drawn at the caret, underlined, and what it commits is typed there (see `docs/keyboard.md`). Enter runs [`on_submit`](Self::on_submit) and Tab moves on.
///
/// Of [`Lines::Several`], Enter breaks the line, Backspace/Delete join lines, the arrows move in all four directions and Home/End go to the ends of the row, and a triple-click takes the line it lands in; Tab moves focus on unless its [`TabKey`](crate::TabKey) makes it indent. Its measured height grows with the rows it is drawn in, so wrapping it in a [`LayoutScrollArea`](crate::LayoutScrollArea) gives a scrolling editor whose view follows the caret.
pub struct Input {
    pub(crate) editor: Editor,
}

impl Input {
    /// A field of `lines` in exactly `style_fn`'s style: the opt-out from the tree above, the surface's family included. [`declaring`](Self::declaring) is the one that follows it.
    pub fn new(
        value: impl Into<Binding<String>>,
        lines: Lines,
        layout_style: LayoutStyle,
        style_fn: impl Fn() -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::build(value.into(), lines, layout_style, Rc::new(style_fn))
    }

    /// A field of `lines` styled by what the tree above it declared, amended by whatever it says for itself — the counterpart of [`Text::declaring`](crate::Text::declaring), and what keeps a field's text the same size as the labels beside it.
    pub fn declaring(
        value: impl Into<Binding<String>>,
        lines: Lines,
        layout_style: LayoutStyle,
        style_fn: impl Fn(TextStyle) -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        let editor = Editor::build(value.into(), layout_style, lines, |node| {
            Rc::new(move || style_fn(crate::inherit::inherited_text_style_at(node.get())))
        })?;
        Ok(Self { editor })
    }

    fn build(
        value: Binding<String>,
        lines: Lines,
        layout_style: LayoutStyle,
        style: Rc<dyn Fn() -> TextStyle>,
    ) -> Result<Self, LayoutError> {
        let editor = Editor::build(value, layout_style, lines, |_| style)?;
        Ok(Self { editor })
    }

    /// Draws `bullet` in place of every character, for a password or a PIN.
    ///
    /// Rendering only — the bound signal keeps the real text, so a submit handler reads what was typed; while masked it cannot be copied or cut out of the field. Worth having as a property of the field rather than as a caller-side transformation: a caller that masked the *signal* would have to keep a second copy of the truth, and the caret would measure the wrong string.
    pub fn masked(self, bullet: char) -> Self {
        self.editor.set_mask(bullet);
        self
    }

    /// Takes only `characters`, read as each arrives: any other typed, pasted, composed by an input method or set by a reader is left out. The keyboard a platform raises follows the field's [`text_kind`](Self::text_kind), not these.
    pub fn characters(self, characters: impl IntoReactive<Characters>) -> Self {
        self.editor.set_characters(characters.into_source().keep());
        self
    }

    /// Holds text of `kind`, for which a platform raises the keyboard that types it, as a document raises one with an `@` for [`TextKind::Email`] and the digits for [`TextKind::Digits`]: what may go in is still any character, unless [`characters`](Self::characters) says otherwise. A kind that is written left to right whatever the language ([`TextKind::direction`]) lays the field out and reads it that way on a right-to-left page too, as a box with its own [`dir`](crate::Accessible::dir) does, while its [`placeholder`](Self::placeholder), being words, reads in the direction of its own first letter, as a document's `dir="auto"` field shows one.
    pub fn text_kind(self, kind: impl IntoReactive<TextKind>) -> Self {
        match kind.into_source().settled() {
            ReactiveSource::Constant(kind) => {
                self.editor.set_kind(Rc::new(move || kind));
                crate::Accessible::dir(self, kind.direction())
            }
            ReactiveSource::Reading(kind) => {
                self.editor.set_kind(kind.keep());
                crate::Accessible::dir(self, Reactive::of(move || kind.get().direction()))
            }
        }
    }

    /// Takes no more than `max` characters, read as each arrives, what the field already holds staying as it is: what is typed, pasted, composed or set past it is left out, so the field never holds more. A field that should say it holds too much rather than refuse it counts the characters itself instead. `None` caps nothing.
    pub fn max_chars(self, max: impl IntoReactive<Option<usize>>) -> Self {
        self.editor.set_max_chars(max.into_source().keep());
        self
    }

    /// Keeps letters in `letter_case`: a letter typed, pasted, composed by an input method or set by a reader in another goes in turned into it, so the value holds what the field shows, and a platform raises the keyboard that types it, as a document raises capitals for [`LetterCase::Upper`].
    pub fn letter_case(self, letter_case: impl IntoReactive<LetterCase>) -> Self {
        self.editor
            .set_letter_case(letter_case.into_source().keep());
        self
    }

    /// Lets the platform offer `autofill`, as a one-time code it received, which a document names in the field's `autocomplete`.
    pub fn autofill(self, autofill: impl IntoReactive<Autofill>) -> Self {
        self.editor.set_autofill(autofill.into_source().keep());
        self
    }

    /// Types over the characters after the caret once the field holds its [`max_chars`](Self::max_chars), as a code typed into a row of cells does: while the cap leaves room a key, a paste or an input method's text pushes what follows along as in any field, and what does not fit replaces as many characters after the caret, so a full field still takes a character typed inside it. Without a cap it is any field.
    pub fn overwrites_when_full(self) -> Self {
        self.editor.set_overwrites_when_full();
        self
    }

    /// Selects all it holds on every press, wherever it lands, so what is typed next replaces it whole, as one part of a date typed one after another is: a press never places the caret inside it or starts a selection dragged across it.
    pub fn select_on_press(self) -> Self {
        self.editor.set_select_on_press();
        self
    }

    /// Draws none of what it holds, its caret or its selection, leaving them to what is drawn around it, as a code typed into a row of cells draws each character in its own cell: it still takes keys, presses, the platform's text entry and a reader's requests, and a reader still hears what it holds.
    pub fn content_hidden(self) -> Self {
        self.editor.set_undrawn();
        self
    }

    /// Lifts a [`masked`](Self::masked) field's mask while `revealed` reads true, so the person sees what they typed, re-read as it changes; caret and selection stay where they were. A field shown so is told to the platform and a reader as any other, copied from as any other, and masked again once `revealed` reads false.
    pub fn revealed(self, revealed: impl Fn() -> bool + 'static) -> Self {
        self.editor.set_revealed(revealed);
        self
    }

    /// [`masked`](Self::masked) with the conventional bullet.
    pub fn secret(self) -> Self {
        self.masked('•')
    }

    /// Runs when Enter is pressed while a field of [`Lines::One`] is focused (e.g. submit a form / run a search), and in a field of several whose [`EnterKey`](crate::EnterKey) submits; in any other field of several Enter breaks the line.
    #[track_caller]
    pub fn on_submit(mut self, on_submit: impl Into<KeptHandler>) -> Self {
        self.editor.on_submit = Some(on_submit.into());
        self
    }

    /// [`on_submit`](Self::on_submit) for a handler the caller may not have been handed: `None` leaves Enter to the field.
    #[track_caller]
    pub fn maybe_on_submit(self, on_submit: Option<Handler>) -> Self {
        match on_submit {
            Some(on_submit) => self.on_submit(on_submit),
            None => self,
        }
    }

    /// Runs when Escape is pressed while focused, just before the field hands the keyboard back.
    ///
    /// **The other half of [`on_submit`](Self::on_submit).** A field that can be committed but not abandoned is half a contract, and the missing half is the one a caller cannot write for itself: Escape is a key a focused field eats, so an application watching from outside sees the keyboard leave and has no way to tell «they gave up» from «they clicked somewhere else» — opposite answers wherever losing focus commits.
    #[track_caller]
    pub fn on_cancel(mut self, on_cancel: impl Into<KeptHandler>) -> Self {
        self.editor.on_cancel = Some(on_cancel.into());
        self
    }

    /// [`on_cancel`](Self::on_cancel) for a handler the caller may not have been handed.
    #[track_caller]
    pub fn maybe_on_cancel(self, on_cancel: Option<Handler>) -> Self {
        match on_cancel {
            Some(on_cancel) => self.on_cancel(on_cancel),
            None => self,
        }
    }

    /// Hears every key pressed while the field holds the keyboard, before the field acts on it; answering `true` takes the key from the field.
    ///
    /// What a field with suggestions under it needs: while they show, the arrows walk them and Enter, Tab and Escape choose or close them — keys the field uses itself, which a handler around it never hears because a focused field keeps them.
    pub fn on_key(mut self, f: impl Fn(&Key, ModifiersState) -> bool + 'static) -> Self {
        self.editor.on_key = Some(Box::new(f));
        self
    }

    /// Declares the keys and chords [`on_key`](Self::on_key) answers on top of those the field edits with, as `keys` answers for the state the field is in: the hook is offered no other, so a host sharing the keyboard keeps exactly these from its own commands. A field with suggestions under it keeps Tab while they show, and a number keeps Page Up and Page Down.
    pub fn consumes_keys<K: Into<Option<ConsumedKeys>>>(
        mut self,
        keys: impl Fn() -> K + 'static,
    ) -> Self {
        self.editor.heard = Some(Rc::new(move || {
            keys().into().unwrap_or(ConsumedKeys::EMPTY)
        }));
        self.editor.declare_kept();
        self
    }

    /// [`on_key`](Self::on_key) for a hook the caller may not have been handed: `None` hears nothing.
    pub fn maybe_on_key(self, f: Option<impl Fn(&Key, ModifiersState) -> bool + 'static>) -> Self {
        match f {
            Some(f) => self.on_key(f),
            None => self,
        }
    }

    /// Hears the paste about to happen, however it was asked for: the shortcut or, where the target reports it, a menu or a middle click (see `docs/keyboard.md`). The [`PasteRequest`] carries the pasted text, the field's current text and the byte range of it the paste replaces (empty at the caret). It answers [`PasteAnswer::Insert`] with the text to put in place of the selection, or [`PasteAnswer::HandledByApp`] when it took the paste and nothing is to be inserted. A field with no hook inserts what was pasted.
    ///
    /// What a field that must not take the clipboard as it is needs: a hook on the key could not see a paste that never came through the keyboard. A paste the hook transforms is one change of the bound value.
    pub fn on_paste(mut self, f: impl Fn(PasteRequest) -> PasteAnswer + 'static) -> Self {
        self.editor.on_paste = Some(Box::new(f));
        self
    }

    /// [`on_paste`](Self::on_paste) for a hook the caller may not have been handed: `None` inserts what was pasted.
    pub fn maybe_on_paste(self, f: Option<impl Fn(PasteRequest) -> PasteAnswer + 'static>) -> Self {
        match f {
            Some(f) => self.on_paste(f),
            None => self,
        }
    }

    /// Draws a line under each run `spans` answers, re-read every frame: where a checker found something wrong.
    pub fn underline(mut self, spans: impl Fn() -> Vec<Underline> + 'static) -> Self {
        self.editor.underlines = Some(Box::new(spans));
        self
    }

    /// The insertion point, to read and to move from outside.
    pub fn caret(&self) -> Caret {
        self.editor.caret_handle()
    }

    /// A muted hint shown while the value is empty, re-read as it changes (the field stays tappable/focusable, unlike a swapped-in placeholder widget).
    pub fn placeholder(self, placeholder: impl IntoReactive<String>) -> Self {
        self.editor
            .set_placeholder(placeholder.into_source().keep());
        self
    }

    /// Gives this field keyboard focus as it is built, so the surface it is on is typed into rather than clicked into first.
    ///
    /// A field is otherwise focused only by a tap, which is the right default for a form but wrong for the surface that exists *because* it wants a keystroke — a search overlay opened on a keybind, a password prompt. Registration happens in [`new`](Self::new), so this is a request against an id that is already in the tab order.
    pub fn focus_when_built(self) -> Self {
        focus::request(self.editor.id);
        self
    }

    /// Selects the whole text each time the field takes focus, so typing replaces it — what a value opened for editing in place wants.
    pub fn select_on_focus(self) -> Self {
        let (id, value, caret, anchor) = (
            self.editor.id,
            self.editor.value,
            self.editor.caret,
            self.editor.anchor,
        );
        let had = std::cell::Cell::new(untrack(|| focus::is_focused(id)));
        effect(move || {
            let now = focus::is_focused(id);
            if now && !had.get() {
                caret.set(value.peek().len());
                anchor.set(Some(0));
            }
            had.set(now);
        });
        self
    }

    /// Declares what a reader says after the field's name, role and state, as help rather than identity: the hint under it, the message saying why what it holds is wrong; `None` says nothing. See [`focus::set_description`].
    pub fn described(self, read: impl Fn() -> Option<String> + 'static) -> Self {
        focus::set_description(self.editor.id, focus::DescriptionPart::Own, read);
        self
    }

    /// Declares how to read whether what the field holds fails its checks; give the reason with [`described`](Self::described). See [`focus::set_invalid`].
    pub fn invalid(self, read: impl Fn() -> bool + 'static) -> Self {
        focus::set_invalid(self.editor.id, read);
        self
    }

    /// Declares how to read whether the field must be filled in before what it belongs to is submitted. See [`focus::set_required`].
    pub fn required(self, read: impl Fn() -> bool + 'static) -> Self {
        focus::set_required(self.editor.id, read);
        self
    }

    /// Declares how to read which suggestion a cursor rests on while the keyboard stays in the field, which a reader announces as the cursor moves; `None` names none. See [`focus::set_active_descendant`].
    pub fn active_descendant(self, read: impl Fn() -> Option<focus::FocusId> + 'static) -> Self {
        focus::set_active_descendant(self.editor.id, read);
        self
    }

    /// Declares the list of suggestions the field opens, and how to read which one it is now; `None` names none. See [`focus::set_controls`].
    pub fn controls(self, read: impl Fn() -> Option<focus::FocusId> + 'static) -> Self {
        focus::set_controls(self.editor.id, read);
        self
    }

    /// Draws the caret and the selection in what `color` reads, re-read as it changes: a field marked in its tone. While it reads `None`, as it does unless this is called, the caret takes the text's own color and the selection the theme's [`selection`](theme_core::ThemeTokens::selection) band, as static text's is.
    pub fn accent(mut self, color: impl Fn() -> Option<renderer_core::Color> + 'static) -> Self {
        self.editor.accent = Box::new(color);
        self
    }

    /// Declares the box whose words a reader hears after the field's own description, and how to read which box that is now: a note drawn beside the field's label. See [`focus::set_described_by`].
    pub fn described_by(self, read: impl Fn() -> Option<NodeId> + 'static) -> Self {
        focus::set_described_by(self.editor.id, read);
        self
    }

    /// Makes the field a spin button: a number typed as text, which a reader hears with the reading `value` gives, a [`NumericValue`](platform_core::NumericValue) or a [`Value`](platform_core::Value) that also says it in words, a unit included (`None` while there is none), steps as `step` answers whether it moved, and sets whole as `assign` answers whether it took the value. A double-click takes the whole number, which is one value however it is written. The keys that step it are the caller's, heard through [`on_key`](Self::on_key) before the field acts on them.
    pub fn spin_button<V: Into<platform_core::Value>>(
        mut self,
        value: impl Fn() -> Option<V> + 'static,
        step: impl Fn(focus::Step) -> bool + 'static,
        assign: impl Fn(&platform_core::Value) -> bool + 'static,
    ) -> Self {
        let id = self.editor.id;
        self.hear_as(focus::Role::SpinButton);
        focus::set_value(id, value);
        focus::set_stepping(id, step);
        focus::set_assignment(id, assign);
        self
    }

    /// Makes the field of [`Lines::One`] a combobox typed into: its text filters a list of choices it opens, which a reader hears it name as a list box while the keyboard stays in the field, and the list shows while `expanded` reads true. `open` runs on a primary press on the field, once the press has put the caret, and when the field is [activated](focus::AccessAction::Activate) without a pointer, by a reader or a tap a box around it passes on, once the field has taken the keyboard: what opens the list.
    ///
    /// Point a reader at the list with [`controls`](Self::controls) and at the row its cursor rests on with [`active_descendant`](Self::active_descendant); the keys that walk it are the caller's, heard through [`on_key`](Self::on_key) before the field acts on them.
    #[track_caller]
    pub fn combo_box(
        mut self,
        expanded: impl Fn() -> bool + 'static,
        open: impl Into<KeptHandler>,
    ) -> Self {
        debug_assert!(
            self.editor.role == focus::Role::TextInput,
            "a combobox is a field of one line typed into"
        );
        let (id, open) = (self.editor.id, open.into());
        self.hear_as(focus::Role::EditableComboBox);
        focus::set_has_popup(id, focus::HasPopup::ListBox);
        focus::set_expanded(id, expanded);
        let activated = open.clone();
        focus::set_activation(id, move |_| {
            focus::request(id);
            activated.run();
            true
        });
        self.editor.on_press = Some(open);
        self
    }

    /// Registers the field again as `role`, the kind that takes keys as text still, so a reader hears it as that.
    fn hear_as(&mut self, role: focus::Role) {
        focus::register_with_role(
            self.editor.id,
            focus::FocusKind::TextEntry,
            self.editor.leaf.node,
            role.clone(),
        );
        self.editor.role = role;
    }

    /// Hands a drag on the field to `scrub` while the field does not hold the keyboard, once the pointer has gone past the slop of a click either way: each move as the travel across and up since the press and the modifiers held, and then how it ended, let go or given up ([`Scrub`]). A press that never moved is a click, which focuses the field with its whole text selected; once the field holds the keyboard the pointer puts the caret and selects as in any field, and a finger still drags the page. The pointer shows it can drag the field while it can. What a number scrubbed by dragging it needs.
    pub fn on_scrub(mut self, scrub: impl Fn(Scrub) + 'static) -> Self {
        self.editor.on_scrub = Some(Rc::new(scrub));
        let (id, claim) = (self.editor.id, self.editor.cursor.id());
        effect(move || {
            claim.set_shape(match focus::is_focused(id) {
                true => platform_core::Cursor::Text,
                false => platform_core::Cursor::EwResize,
            });
        });
        self
    }

    /// [`on_scrub`](Self::on_scrub) for a hook the caller may not have been handed.
    pub fn maybe_on_scrub(self, scrub: Option<impl Fn(Scrub) + 'static>) -> Self {
        match scrub {
            Some(scrub) => self.on_scrub(scrub),
            None => self,
        }
    }

    /// Keeps `text` at the text the field draws, its own amendment included: the size and line heights a box around it sizes itself from, as [`StyledContainer::track_text`](crate::StyledContainer::track_text) keeps a box's.
    pub fn track_text(self, text: RwSignal<crate::BoxText>) -> Self {
        let style = Rc::clone(&self.editor.style);
        effect(move || {
            let _ = crate::text_metrics::use_text_metrics_generation();
            let now = crate::BoxText::drawn_in(&style());
            if text.peek() != now {
                text.set(now);
            }
        });
        self
    }

    /// Gives keyboard focus to this field (as a tap would), leaving the caret where it was. For programmatic focus — e.g. a container autofocusing the editor when its tab or window becomes active.
    pub fn request_focus(&self) {
        focus::request(self.editor.id);
    }

    /// Whether this field currently holds keyboard focus.
    pub fn focused(&self) -> bool {
        focus::is_focused(self.editor.id)
    }

    /// A `Copy` [`focus::FocusHandle`] to this field, so a caller that has moved it into a container can still focus it later (e.g. autofocus on tab activation) without keeping a reference to the field itself.
    pub fn focus_handle(&self) -> focus::FocusHandle {
        focus::handle(self.editor.id)
    }

    /// The id this field holds in the tab order.
    ///
    /// For the caller that has to answer «who has the keyboard» about a field it did not build — a tab that turns into one, a cell edited in place — and cannot ask [`focus::current`] instead: that says who holds it now, which is the same answer for every field on the surface. `track_focus_id:$sig` in a `[view]` is this, mirrored into a signal and withdrawn when the field goes.
    pub fn focus_id(&self) -> focus::FocusId {
        self.editor.id
    }
}

impl Component for Input {
    fn view(&self) -> RenderNode {
        self.editor.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.editor.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        "Input"
    }
}

impl LeafWidget for Input {
    fn layout_leaf(&self) -> &LayoutLeaf {
        &self.editor.leaf
    }
}

#[cfg(test)]
#[path = "input.test.rs"]
mod tests;

#[cfg(test)]
#[path = "input.several.test.rs"]
mod several_tests;
