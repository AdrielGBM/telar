//! What a box of each role may say, has to say and may hold, as ARIA defines the roles: one table, read by every target and by the accessibility check.

use crate::Role;

/// Something a box says of itself that a reader takes only from some roles. Every other field of [`Semantics`](crate::Semantics) is one any role can say, or is read through a question of its own, as [`Role::toggle_kind`] and [`Role::positioning`] are.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fact {
    /// The box its keyboard cursor rests on while focus stays on it.
    Cursor,
    /// Whether what it opens or holds is showing.
    Expanded,
    /// That more than one of its items can be chosen at once.
    Multiselectable,
    /// The axis it runs along.
    Orientation,
    /// Which way the rows are sorted by the column it names.
    Sort,
    /// That it has to be filled in or chosen from.
    Required,
    /// That its value can be read and not changed.
    ReadOnly,
    /// The number it stands at between bounds.
    Range,
}

impl Fact {
    /// Every fact, in declaration order.
    pub const ALL: [Fact; 8] = [
        Self::Cursor,
        Self::Expanded,
        Self::Multiselectable,
        Self::Orientation,
        Self::Sort,
        Self::Required,
        Self::ReadOnly,
        Self::Range,
    ];
}

/// What a control has to say for a reader to be told anything of use, by its role: see [`Role::has_to_say`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Needed {
    /// Whether it is ticked, chosen or on.
    Checked,
    /// Whether the list it opens is showing, and while it is, which list that is.
    Popup,
    /// Where between its bounds it stands.
    Reading,
}

impl Role {
    /// Whether a box of this role may say `fact`. One said on a role that does not take it reaches no reader on any target: a document that carried it would be wrong, and what a reader makes of it on the desktop is anyone's guess.
    pub fn takes(&self, fact: Fact) -> bool {
        match fact {
            Fact::Cursor => matches!(
                self,
                Self::Group
                    | Self::NamedGroup
                    | Self::ListBox
                    | Self::Tree
                    | Self::Grid
                    | Self::TreeGrid
                    | Self::Row
                    | Self::TreeRow
                    | Self::Menu
                    | Self::MenuBar
                    | Self::TabList
                    | Self::RadioGroup
                    | Self::Toolbar
                    | Self::SpinButton
                    | Self::TextInput
                    | Self::MultilineTextInput
                    | Self::ComboBox
                    | Self::EditableComboBox
            ),
            Fact::Expanded => matches!(
                self,
                Self::Button
                    | Self::Link(_)
                    | Self::CheckBox
                    | Self::Switch
                    | Self::Tab
                    | Self::MenuItem
                    | Self::MenuItemCheckBox
                    | Self::MenuItemRadio
                    | Self::ComboBox
                    | Self::EditableComboBox
                    | Self::Disclosure
                    | Self::TreeItem
                    | Self::Row
                    | Self::TreeRow
                    | Self::GridCell
                    | Self::ColumnHeader
                    | Self::RowHeader
            ),
            Fact::Multiselectable => matches!(
                self,
                Self::ListBox | Self::Tree | Self::Grid | Self::TreeGrid | Self::TabList
            ),
            Fact::Orientation => matches!(
                self,
                Self::ListBox
                    | Self::Tree
                    | Self::TreeGrid
                    | Self::Menu
                    | Self::MenuBar
                    | Self::TabList
                    | Self::RadioGroup
                    | Self::Toolbar
                    | Self::Slider
                    | Self::Splitter
                    | Self::Separator
            ),
            Fact::Sort => *self == Self::ColumnHeader,
            Fact::Required => matches!(
                self,
                Self::CheckBox
                    | Self::Switch
                    | Self::RadioGroup
                    | Self::ListBox
                    | Self::Tree
                    | Self::TreeGrid
                    | Self::GridCell
                    | Self::SpinButton
                    | Self::TextInput
                    | Self::MultilineTextInput
                    | Self::ComboBox
                    | Self::EditableComboBox
            ),
            Fact::ReadOnly => matches!(
                self,
                Self::CheckBox
                    | Self::Switch
                    | Self::MenuItemCheckBox
                    | Self::MenuItemRadio
                    | Self::RadioGroup
                    | Self::ListBox
                    | Self::Grid
                    | Self::TreeGrid
                    | Self::GridCell
                    | Self::Slider
                    | Self::SpinButton
                    | Self::TextInput
                    | Self::MultilineTextInput
                    | Self::ComboBox
                    | Self::EditableComboBox
            ),
            Fact::Range => self.is_range(),
        }
    }

    /// What a box of this role has to say, or `None` for one its role and its name say enough of. A progress bar is among those: one with no reading says work is under way.
    pub fn has_to_say(&self) -> Option<Needed> {
        match self {
            Self::CheckBox
            | Self::Radio
            | Self::Switch
            | Self::MenuItemCheckBox
            | Self::MenuItemRadio => Some(Needed::Checked),
            Self::ComboBox | Self::EditableComboBox => Some(Needed::Popup),
            Self::Slider | Self::Splitter => Some(Needed::Reading),
            _ => None,
        }
    }

    /// The roles a box of this one is made of, or `None` for one that may hold anything. A reader counts the items of a set and walks the cells of a grid by these, so anything else inside, other than text, is counted wrong or not reached; a [plain box](Self::Group) between them says nothing and stands in no one's way.
    pub fn is_made_of(&self) -> Option<&'static [Role]> {
        Some(match self {
            Self::List => &[Self::ListItem],
            Self::ListBox => &[Self::Option, Self::NamedGroup],
            Self::Tree => &[Self::TreeItem, Self::NamedGroup],
            Self::Grid | Self::Table => &[Self::Row, Self::RowGroup],
            Self::TreeGrid => &[Self::TreeRow, Self::RowGroup],
            Self::RowGroup => &[Self::Row, Self::TreeRow],
            Self::Row | Self::TreeRow => &[
                Self::Cell,
                Self::GridCell,
                Self::ColumnHeader,
                Self::RowHeader,
            ],
            Self::Menu | Self::MenuBar => &[
                Self::MenuItem,
                Self::MenuItemCheckBox,
                Self::MenuItemRadio,
                Self::NamedGroup,
                Self::Menu,
                Self::Separator,
            ],
            Self::TabList => &[Self::Tab],
            _ => return None,
        })
    }

    /// The roles a box of this one stands in, or `None` for one that stands anywhere: a row is a row of something, and an option with no list box around it is one of no set. A [set under a name](Self::NamedGroup) stands between the two where a list groups its items, so an item may be in one, which then stands in the set itself.
    pub fn stands_in(&self) -> Option<&'static [Role]> {
        Some(match self {
            Self::ListItem => &[Self::List],
            Self::Option => &[Self::ListBox, Self::NamedGroup],
            Self::TreeItem => &[Self::Tree, Self::NamedGroup],
            Self::Row => &[Self::Grid, Self::Table, Self::RowGroup],
            Self::TreeRow => &[Self::TreeGrid, Self::RowGroup],
            Self::RowGroup => &[Self::Grid, Self::Table, Self::TreeGrid],
            Self::Cell | Self::GridCell | Self::ColumnHeader | Self::RowHeader => {
                &[Self::Row, Self::TreeRow]
            }
            Self::MenuItem | Self::MenuItemCheckBox | Self::MenuItemRadio => {
                &[Self::Menu, Self::MenuBar, Self::NamedGroup]
            }
            Self::Tab => &[Self::TabList],
            _ => return None,
        })
    }

    /// The role a box of a surface drawn inside another's frame is read as there: a screen has one main region, one banner and one closing region, and those of a screen shown inside another, as a preview is in the workshop, are parts of it: each a [`Section`](Self::Section), a region a reader jumps to where it has a name.
    pub fn inside_another_screen(self) -> Role {
        match self {
            Self::Main | Self::Banner | Self::ContentInfo => Self::Section,
            role => role,
        }
    }
}

#[cfg(test)]
#[path = "facts.test.rs"]
mod tests;
