//! The pages of the Accessibility area.

use crate::core::contents::{Page, concepts};

pub const NAMES: Page = Page {
    intro: "a11y_label, lang and a11y:hidden say what a box is called, what language it is in and whether a reader skips it; every target reads the same words.",
    concepts: concepts![
        accessibility/names/split_letters(SplitLettersProps) "Letters read as one word" =>
            "The row is named Telar and each letter is hidden, so a reader says one word instead of spelling five.";
        accessibility/names/named_picture(NamedPictureProps) "A picture named or hidden" =>
            "An image or an svg takes an a11y_label, or a11y:hidden where it only decorates; a hidden box is still drawn and still pressable.";
        accessibility/names/subtree_language(SubtreeLanguageProps) "The language of a subtree" =>
            "lang takes a language tag for the box and everything under it, the nearest one winning, so a reader speaks each quotation in its own voice.";
        accessibility/names/name_from_state(NameFromStateProps) "A name that follows state" =>
            "a11y_label takes an expression reading state, and a reader hears the new name as soon as the state changes.";
        accessibility/names/component_role(ComponentRoleProps) "What a component's item is" =>
            "role at a component's call says what the item it returns is, where the component left it a plain box or a region: an article, a landmark, a heading. A role a person operates stays the component's own, so role:button on a card is a build error.";
        accessibility/names/reply_being_written(ReplyBeingWrittenProps) "A reply being written" =>
            "silent keeps what changes inside a box from being announced while it reads true, though the box sits in a log: a reader hears that a reply is being written and that it is ready, not each word as it lands, and reads the words where they stand.";
    ],
};

pub const ROLES: Page = Page {
    intro: "A role a person operates makes a pressable box a control: Tab stops on it, Enter and Space press it as a tap does, and the theme's ring shows where the keyboard is. toggled gives it an on or off state, which its role says how to announce.",
    concepts: concepts![
        accessibility/roles/button_role(ButtonRoleProps) "A box that is a button" =>
            "role:button makes the box a Tab stop that Enter and Space press; regions and other roles only describe a box.";
        accessibility/roles/switch_role(SwitchRoleProps) "A switch, read as checked" =>
            "toggled on a switch is read as checked or not; it is read again whenever the state it reads changes.";
        accessibility/roles/toggle_button(ToggleButtonProps) "A toggle button, read as pressed" =>
            "toggled on a button makes it a toggle button, read as pressed or not, as on a checkbox or a radio it is checked and on a tab selected; a role with no such state is a build error.";
    ],
};
