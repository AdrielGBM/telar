//! The first-party widget catalog for Telar: buttons, fields, selects, tabs, sliders, menus, dialogs, accordions and the rest, built on the kernel's primitives through the `telar` facade the way an application's own components are.
//!
//! An application depends on it beside `telar`. Every widget is in every build, and an application links only the ones it calls; a feature brings in a dependency, and none is on by default:
//!
//! - `pictures`: draws a thumbnail of the picture an `attachment` is handed as a file.
//!
//! ```toml
//! # Cargo.toml
//! telar-components = "0.2.7"
//!
//! # telar.toml
//! [telar]
//! prelude = ["telar_components"]
//! ```
//!
//! The prelude entry is what lets `.rsx` call `button` or `dialog` without a `use`: generated code glob-imports it after `telar`'s own items.
//!
//! The marks its widgets draw, a caret, a tick, a cross ([`Mark`]), are icons of the [Lucide](https://lucide.dev) set, baked with the catalog, so they need no icon set of the application's; a theme maps any of them to an icon of its own with [`MarkTokens`]. Their notice is in the one every application built with the catalog ships, and `telar_icons::licenses()` reads.
//!
//! **Keep this crate on the same version as `telar`.** Every kernel type a widget here takes or returns is reached through the facade, so a mismatch resolves two copies of the kernel and a widget built here stops being the `LayoutItem` a tree over there accepts — a type error naming one trait twice. It is the same lockstep `telar` and `telar-macros` already have, and for the same reason.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

telar::rsx_modules!();
telar::library_previews!();

#[cfg(test)]
#[path = "layout/accordion/accordion.test.rs"]
mod accordion_test;
#[cfg(test)]
#[path = "display/activity/activity.test.rs"]
mod activity_test;
#[cfg(test)]
#[path = "display/attachment/attachment.test.rs"]
mod attachment_test;
#[cfg(test)]
#[path = "display/avatar/avatar.test.rs"]
mod avatar_test;
#[cfg(test)]
#[path = "navigation/breadcrumb/breadcrumb.test.rs"]
mod breadcrumb_test;
#[cfg(test)]
#[path = "display/bubble/bubble.test.rs"]
mod bubble_test;
#[cfg(test)]
#[path = "controls/button/button.test.rs"]
mod button_test;
#[cfg(test)]
#[path = "layout/card/card.test.rs"]
mod card_test;
#[cfg(test)]
#[path = "display/carousel/carousel.test.rs"]
mod carousel_test;
#[cfg(test)]
#[path = "controls/checkbox/checkbox.test.rs"]
mod checkbox_test;
#[cfg(test)]
#[path = "clipboard_support.test.rs"]
mod clipboard_support;
#[cfg(test)]
#[path = "controls/code_input/code_input.test.rs"]
mod code_input_test;
#[cfg(test)]
#[path = "display/code_view/code_view.test.rs"]
mod code_view_test;
#[cfg(test)]
#[path = "layout/collapsible/collapsible.motion.test.rs"]
mod collapsible_motion_test;
#[cfg(test)]
#[path = "layout/collapsible/collapsible.test.rs"]
mod collapsible_test;
#[cfg(test)]
#[path = "controls/color_input/color_input.test.rs"]
mod color_input_test;
#[cfg(test)]
#[path = "controls/combobox/combobox.test.rs"]
mod combobox_test;
#[cfg(test)]
#[path = "display/command_help/command_help.test.rs"]
mod command_help_test;
#[cfg(test)]
#[path = "overlays/command_menu/command_menu.test.rs"]
mod command_menu_test;
#[cfg(test)]
#[path = "overlays/command_menu/command_rows.test.rs"]
mod command_rows_test;
#[cfg(test)]
#[path = "consistency.test.rs"]
mod consistency_test;
#[cfg(test)]
#[path = "overlays/menu/context_menu.long_press.test.rs"]
mod context_menu_long_press_test;
#[cfg(test)]
#[path = "control_boundary.test.rs"]
mod control_boundary_test;
#[cfg(test)]
#[path = "forms/control_card/control_card.test.rs"]
mod control_card_test;
#[cfg(test)]
#[path = "controls/date_input/date_input.test.rs"]
mod date_input_test;
#[cfg(test)]
#[path = "controls/date_picker/date_picker.test.rs"]
mod date_picker_test;
#[cfg(test)]
#[path = "overlays/dialog/dialog.motion.test.rs"]
mod dialog_motion_test;
#[cfg(test)]
#[path = "overlays/dialog/dialog.narrow.test.rs"]
mod dialog_narrow_test;
#[cfg(test)]
#[path = "overlays/dialog/dialog.opening.test.rs"]
mod dialog_opening_test;
#[cfg(test)]
#[path = "overlays/dialog/dialog.test.rs"]
mod dialog_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.motion.test.rs"]
mod drawer_motion_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.nesting.test.rs"]
mod drawer_nesting_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.opening.test.rs"]
mod drawer_opening_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.safe_area.test.rs"]
mod drawer_safe_area_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.snaps.test.rs"]
mod drawer_snaps_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.swipe.test.rs"]
mod drawer_swipe_test;
#[cfg(test)]
#[path = "overlays/drawer/drawer.test.rs"]
mod drawer_test;
#[cfg(test)]
#[path = "feedback/empty_state/empty_state.test.rs"]
mod empty_state_test;
#[cfg(test)]
#[path = "forms/field_group/field_group.test.rs"]
mod field_group_test;
#[cfg(test)]
#[path = "forms/field/field.test.rs"]
mod field_test;
#[cfg(test)]
#[path = "controls/file_input/file_input.test.rs"]
mod file_input_test;
#[cfg(test)]
#[path = "focus_ring.test.rs"]
mod focus_ring_test;
#[cfg(test)]
#[path = "forms/form/form.test.rs"]
mod form_test;
#[cfg(test)]
#[path = "layout/heading/heading.test.rs"]
mod heading_test;
#[cfg(test)]
#[path = "overlays/hover_card/hover_card.test.rs"]
mod hover_card_test;
#[cfg(test)]
#[path = "layout/joined/joined.test.rs"]
mod joined_test;
#[cfg(test)]
#[path = "display/kbd/kbd.test.rs"]
mod kbd_test;
#[cfg(test)]
#[path = "controls/key_recorder/key_recorder.test.rs"]
mod key_recorder_test;
#[cfg(test)]
#[path = "last_line.test.rs"]
mod last_line_test;
#[cfg(test)]
#[path = "overlays/leave_dialog/leave_dialog.test.rs"]
mod leave_dialog_test;
#[cfg(test)]
#[path = "display/line_gutter/line_gutter.test.rs"]
mod line_gutter_test;
#[cfg(test)]
#[path = "navigation/link/link.test.rs"]
mod link_test;
mod look;
#[cfg(test)]
#[path = "overlays/menu/menu.motion.test.rs"]
mod menu_motion_test;
#[cfg(test)]
#[path = "overlays/menu/menu.test.rs"]
mod menu_test;
#[cfg(test)]
#[path = "overlays/menu/menubar.test.rs"]
mod menubar_test;
#[cfg(test)]
#[path = "navigation/navigation_menu/navigation_menu.test.rs"]
mod navigation_menu_test;
#[cfg(test)]
#[path = "feedback/notice/notice.test.rs"]
mod notice_test;
#[cfg(test)]
#[path = "controls/number_input/number_input.test.rs"]
mod number_input_test;
#[cfg(test)]
#[path = "shared/openings.closing.test.rs"]
mod openings_closing_test;
#[cfg(test)]
#[path = "overlays/overlays.direction.test.rs"]
mod overlays_direction_test;
#[cfg(test)]
#[path = "navigation/pagination/pagination.test.rs"]
mod pagination_test;
#[cfg(test)]
#[path = "overlays/popover/popover.motion.test.rs"]
mod popover_motion_test;
#[cfg(test)]
#[path = "overlays/popover/popover.test.rs"]
mod popover_test;
#[cfg(test)]
#[path = "feedback/progress/progress.test.rs"]
mod progress_test;
#[cfg(test)]
#[path = "controls/radio_group/radio_group.test.rs"]
mod radio_group_test;
#[cfg(test)]
#[path = "collections/reorderable/reorderable.room.test.rs"]
mod reorderable_room_test;
#[cfg(test)]
#[path = "collections/reorderable/reorderable.test.rs"]
mod reorderable_test;
#[cfg(test)]
#[path = "layout/resizable/resizable.test.rs"]
mod resizable_test;
#[cfg(test)]
#[path = "controls/select/select.test.rs"]
mod select_test;
#[cfg(test)]
#[path = "layout/separator/separator.test.rs"]
mod separator_test;
mod shared;
#[cfg(test)]
#[path = "layout/sidebar/sidebar.test.rs"]
mod sidebar_test;
#[cfg(test)]
#[path = "feedback/skeleton/skeleton.test.rs"]
mod skeleton_test;
#[cfg(test)]
#[path = "controls/slider/slider.test.rs"]
mod slider_test;
#[cfg(test)]
#[path = "feedback/spinner/spinner.test.rs"]
mod spinner_test;
#[cfg(test)]
#[path = "layout/split_pane/split_pane.test.rs"]
mod split_pane_test;
#[cfg(test)]
#[path = "forms/steps/steps.motion.test.rs"]
mod steps_motion_test;
#[cfg(test)]
#[path = "forms/steps/steps.test.rs"]
mod steps_test;
mod strings;
#[cfg(test)]
#[path = "style_scan.test.rs"]
mod style_scan_test;
#[cfg(test)]
#[path = "controls/switch/switch.test.rs"]
mod switch_test;
#[cfg(test)]
#[path = "navigation/tabs/tabs.test.rs"]
mod tabs_test;
#[cfg(test)]
#[path = "display/tag/tag.test.rs"]
mod tag_test;
#[cfg(test)]
mod test_support;
#[cfg(test)]
#[path = "controls/text_input/text_input.clear.test.rs"]
mod text_input_clear_test;
#[cfg(test)]
#[path = "controls/text_input/text_input.field.test.rs"]
mod text_input_field_test;
#[cfg(test)]
#[path = "controls/text_input/text_input.test.rs"]
mod text_input_test;
#[cfg(test)]
#[path = "controls/time_input/time_input.test.rs"]
mod time_input_test;
#[cfg(test)]
#[path = "overlays/toast/toast.motion.test.rs"]
mod toast_motion_test;
#[cfg(test)]
#[path = "overlays/toast/toast.test.rs"]
mod toast_test;
#[cfg(test)]
#[path = "controls/toggle_group/toggle_group.test.rs"]
mod toggle_group_test;
#[cfg(test)]
#[path = "layout/toolbar/toolbar.test.rs"]
mod toolbar_test;
#[cfg(test)]
#[path = "overlays/tooltip/tooltip.test.rs"]
mod tooltip_test;
#[cfg(test)]
#[path = "chrome/window_controls/window_controls.test.rs"]
mod window_controls_test;
#[cfg(test)]
#[path = "chrome/window_frame/window_frame.test.rs"]
mod window_frame_test;

pub use chrome::window_controls::window_controls::{WindowControlsProps, window_controls};
pub use chrome::window_frame::window_edges::{WindowEdgesProps, window_edges};
pub use chrome::window_frame::window_frame::{MIN_FRAME_SIZE, WindowFrameProps, window_frame};
pub use collections::list::item::{GroupProps, ItemProps, ItemToggle, ListTokens, group, item};
pub use collections::list::list::{ListProps, list};
pub use collections::reorder_zones::reorder_zone::{ReorderZoneProps, reorder_zone};
pub use collections::reorder_zones::reorder_zones::{
    DropPreview, DropReach, ReorderGroup, ReorderItems, ZonePlace, apply_zone_move,
};
pub use collections::reorderable::reorderable::{ReorderableProps, reorderable};
pub use collections::rows_handle::RowsHandle;
pub use collections::table::aggregate::Aggregate;
pub use collections::table::cell_ranges::{CellRange, CellRanges, CellSpan};
pub use collections::table::column_pins::ColumnPins;
pub use collections::table::content::{
    CellProps, CellValue, ColumnWidth, MIN_COLUMN_WIDTH, NarrowPlace, RowContent, TableColumnProps,
    TableContent, TableRowPanelProps, TableRowProps, cell, table_column, table_row,
    table_row_panel,
};
pub use collections::table::groups::GroupPath;
pub use collections::table::table::{TableProps, table};
pub use collections::table::table_state::{ColumnWidths, TableSort, TableTokens};
pub use collections::tree_view::tree::{
    BranchSelection, TreeChildren, TreeKey, TreeLoader, TreeNode, TreeViewTokens,
};
pub use collections::tree_view::tree_drag::{TreeDrag, TreeTarget};
pub use collections::tree_view::tree_label::{TreeLabelProps, tree_label};
pub use collections::tree_view::tree_names::{NamedNode, TreeNames};
pub use collections::tree_view::tree_view::{TreeViewProps, tree_view};
pub use controls::button::button::{ButtonProps, ButtonTokens, button};
pub use controls::checkbox::checkbox::{CheckboxProps, CheckboxTokens, checkbox};
pub use controls::code_input::code_input::{CodeInputProps, CodeInputTokens, code_input};
pub use controls::color_input::color_input::{ColorInputProps, color_input};
pub use controls::color_picker::color_picker::{ColorPickerProps, ColorPickerTokens, color_picker};
pub use controls::combobox::combobox::{ComboboxProps, ComboboxTokens, combobox};
pub use controls::date_input::date_input::{DateInputProps, date_input};
pub use controls::date_picker::date_picker::{DatePickerProps, date_picker};
pub use controls::date_picker::days::{DatePreset, DateRange, today};
pub use controls::file_input::file_input::{FileInputProps, file_input};
pub use controls::input_frame::input_frame::{InputFrameProps, input_frame};
pub use controls::key_recorder::key_recorder::{KeyRecorderProps, key_recorder};
pub use controls::number_input::number_input::{
    NumberButtons, NumberInputProps, NumberInputTokens, number_input,
};
pub use controls::radio_group::radio::{RadioProps, RadioTokens, radio};
pub use controls::radio_group::radio_group::{RadioGroupProps, radio_group};
pub use controls::select::option::{OptionProps, option};
pub use controls::select::select::{SelectProps, SelectTokens, select};
pub use controls::slider::slider::{SliderMark, SliderProps, SliderTokens, SliderValue, slider};
pub use controls::switch::switch::{SwitchProps, SwitchTokens, switch};
pub use controls::text_input::text_input::{
    TextAutofill, TextInputProps, TextInputTokens, text_input,
};
pub use controls::time_input::time_input::{TimeInputProps, time_input};
pub use controls::toggle_group::toggle_group::{ToggleGroupProps, toggle_group};
pub use controls::toggle_group::toggle_item::{ToggleItemProps, toggle_item};
pub use display::activity::activity::{ActivityProps, activity};
pub use display::activity::activity_item::{ActivityItemProps, activity_item};
pub use display::attachment::attachment::{AttachmentProps, AttachmentStatus, attachment};
pub use display::attachment::attachment_group::{AttachmentGroupProps, attachment_group};
pub use display::avatar::avatar::{AvatarProps, AvatarTokens, avatar};
pub use display::avatar::avatar_group::{AvatarGroupProps, avatar_group};
pub use display::bubble::bubble::{
    BubbleAlign, BubbleProps, BubbleTokens, ReactionsAlign, ReactionsSide, bubble,
};
pub use display::bubble::bubble_group::{BubbleGroupProps, bubble_group};
pub use display::carousel::carousel::{CarouselArrows, CarouselProps, carousel};
pub use display::carousel::carousel_item::{CarouselItemProps, carousel_item};
pub use display::code_view::code_view::{CodeViewProps, CodeViewTokens, code_view};
pub use display::code_view::language::{
    CodeLanguage, Grammar, Grammars, Highlighter, Reading, Tokens,
};
pub use display::code_view::listing::{CodeNote, CodeSpan, LineMark, TokenKind};
pub use display::command_help::command_help::{CommandHelpProps, command_help};
pub use display::kbd::kbd::{KbdCaps, KbdProps, KbdTokens, kbd};
pub use display::line_gutter::line_gutter::{LineGutterProps, line_gutter};
pub use display::tag::tag::{TagProps, TagTokens, tag};
pub use feedback::empty_state::empty_state::{EmptyStateProps, EmptyStateTokens, empty_state};
pub use feedback::empty_state::host::EmptyContent;
pub use feedback::meter::meter::{MeterProps, meter};
pub use feedback::notice::notice::{ActionPlacement, NoticeProps, NoticeTokens, notice};
pub use feedback::progress::progress::{ProgressProps, ProgressTokens, progress};
pub use feedback::skeleton::skeleton::{SkeletonProps, SkeletonShape, skeleton};
pub use feedback::spinner::spinner::{SpinnerProps, spinner};
pub use forms::captioned::captioned::{CaptionedProps, LabelPlacement, captioned};
pub use forms::control_card::context::ControlCardContext;
pub use forms::control_card::control_card::{ControlCardProps, control_card};
pub use forms::field::context::{FieldContext, MissingValue};
pub use forms::field::field::{FieldProps, FieldTokens, field};
pub use forms::field_group::context::FieldGroupContext;
pub use forms::field_group::field_group::{FieldGroupProps, field_group};
pub use forms::field_group::label_column::LabelColumn;
pub use forms::form::context::FormContext;
pub use forms::form::form::{FormProps, form};
pub use forms::steps::context::{StepStatus, StepsProgress};
pub use forms::steps::step::{StepProps, step};
pub use forms::steps::steps::{StepsProps, steps};
pub use layout::accordion::accordion::{AccordionProps, accordion};
pub use layout::accordion::accordion_item::{AccordionItemProps, AccordionTokens, accordion_item};
pub use layout::card::card::{CardProps, CardTitle, CardTokens, card};
pub use layout::collapsible::collapsible::{CollapsibleProps, collapsible};
pub use layout::control_part::control_part::{ControlPartContext, PartMember};
pub use layout::framed::framed::FramedContext;
pub use layout::heading::heading::{HeadingProps, HeadingTokens, heading};
pub use layout::joined::joined::{JoinedProps, joined};
pub use layout::resizable::resizable::{ResizableProps, ResizeEdges, resizable};
pub use layout::resizable::resize_handle::{
    ResizableTokens, ResizeCorner, ResizeEdge, ResizeGrowth, ResizeHandleProps, SizeEdit,
    resize_handle,
};
pub use layout::separator::separator::{SeparatorProps, separator};
pub use layout::sidebar::context::{SidebarArrangement, SidebarContext, SidebarFold};
pub use layout::sidebar::sidebar::{SidebarProps, SidebarTokens, sidebar};
pub use layout::sidebar::sidebar_group::{SidebarGroupProps, sidebar_group};
pub use layout::sidebar::sidebar_item::{SidebarItemProps, sidebar_item};
pub use layout::sidebar::sidebar_trigger::{SidebarTriggerProps, sidebar_trigger};
pub use layout::split_pane::split_pane::{
    PaneLimit, PaneSize, SizedPane, SplitPaneProps, SplitPaneTokens, SplitRegion, split_pane,
};
pub use layout::toolbar::toolbar::{ToolbarProps, toolbar};
pub use navigation::breadcrumb::breadcrumb::{BreadcrumbProps, breadcrumb};
pub use navigation::breadcrumb::breadcrumb_item::{BreadcrumbItemProps, breadcrumb_item};
pub use navigation::link::link::{LinkProps, LinkTokens, link};
pub use navigation::navigation_menu::navigation_menu::{
    NavigationMenuProps, NavigationMenuTokens, navigation_menu,
};
pub use navigation::navigation_menu::navigation_menu_item::{
    NavigationMenuItemProps, navigation_menu_item,
};
pub use navigation::navigation_menu::navigation_menu_link::{
    NavigationMenuLinkProps, navigation_menu_link,
};
pub use navigation::pagination::pagination::{PaginationParts, PaginationProps, pagination};
pub use navigation::tabs::tab::{TabProps, tab};
pub use navigation::tabs::tabs::{TabsActivation, TabsAppearance, TabsProps, TabsTokens, tabs};
pub use overlays::command_menu::command_menu::{CommandMenuProps, CommandMenuTokens, command_menu};
pub use overlays::command_menu::command_rows::command_rows;
pub use overlays::dialog::dialog::{
    DialogForm, DialogKind, DialogProps, DialogTokens, InitialFocus, dialog,
};
pub use overlays::drawer::drawer::{DrawerProps, DrawerSnap, DrawerTokens, drawer};
pub use overlays::hover_card::hover_card::{HoverCardProps, HoverCardTokens, hover_card};
pub use overlays::leave_dialog::leave_dialog::{LeaveDialogProps, leave_dialog};
pub use overlays::menu::context_menu::{
    ContextMenuContext, ContextMenuProps, MenuPlace, context_menu,
};
pub use overlays::menu::menu::{MenuProps, MenuTokens, menu};
pub use overlays::menu::menu_panel::{SubmenuProps, submenu};
pub use overlays::menu::menubar::{MenubarProps, menubar};
pub use overlays::popover::popover::{PopoverProps, PopoverTokens, popover};
pub use overlays::toast::toast::{
    Toast, ToastClosed, ToastEnd, ToastId, Toasts, show_toast, toasts,
};
pub use overlays::toast::toaster::{ToastPlacement, ToastTokens, ToasterProps, toaster};
pub use overlays::tooltip::tooltip::{TooltipProps, TooltipTokens, tooltip};
pub use shared::copy::CopyTokens;
pub use shared::declared_rows::{DeclaredRow, ListOnly, NoKey, RowId, RowKind, Rows, Unkeyed};
pub use shared::disclosure_chevron::{DisclosureChevronProps, disclosure_chevron};
pub use shared::field_member::FieldMember;
pub use shared::fuzzy::{FuzzyMatch, fuzzy_match};
pub use shared::hover::{HoverGroup, HoverIntent, HoverNeighbors, HoverTokens};
pub use shared::icon_tile::TileTokens;
pub use shared::naming::{GivenName, NamePart, NameSource};
pub use shared::rows::RowKey;
pub use shared::selection::Selection;
pub use shared::trigger::TriggerMember;
pub use shared::work_status::WorkStatus;
pub use shared::{IconContent, Mark, MarkBeside, MarkProps, MarkTokens, mark};

/// What the markup of a list, a menu, a table or an empty slot is written into, and the traits saying what each takes: reached by generated code through the type of the prop it fills, and by none of it by name.
#[doc(hidden)]
pub mod markup {
    pub use crate::collections::reorder_zones::reorder_zones::{ReorderPart, ReorderSink};
    pub use crate::collections::table::content::{
        LoopBranch, LoopBranchPart, LoopPart, LoopRows, RowPart, RowSink, TablePart, TableSink,
    };
    pub use crate::feedback::empty_state::host::EmptySink;
    pub use crate::shared::declared_rows::{
        BranchRows, NamedRow, RowDecl, RowEntry, RowMade, RowsSink,
    };
}

/// The geometry, washes, type and marks every catalog control is drawn from, for an application drawing controls of its own that have to sit beside the catalog's.
///
/// Each one reads the theme in force — a role such as `radius_control` or `highlight_low`, never a literal — and every length is scaled by the [`ControlSize`](telar::ControlSize) it is handed, the size the control being drawn is written at, so a control built from these matches the catalog's of that size at any theme:
///
/// ```ignore
/// use telar::ControlSize;
/// use telar_components::metrics;
///
/// let shell = LayoutStyle::new()
///     .min_height(metrics::control_height(ControlSize::Regular))
///     .pad_x(metrics::control_pad_x(ControlSize::Regular));
/// let paint = |_r| RectStyle::default()
///     .with_border(Border::uniform(use_theme_tokens().control_border(), metrics::border_width()))
///     .with_radius(BorderRadius::all(metrics::radius_control()));
/// ```
///
/// Read them inside the closure that builds the style, so a theme switch re-runs it. Every control height is at least [`MIN_TARGET`](telar::MIN_TARGET), and the runtime finds anything a pointer operates across at least that much each way, however small it is drawn.
pub mod metrics {
    pub use crate::shared::{
        border_width, border_width_strong, control_height, control_pad_x, control_text,
        control_width, drawn_mark, focus_ring, gap_lg, gap_md, gap_sm, gap_xl, gap_xs,
        heading_scale, held_wash, hover_wash, hovered_fill, icon_pad, icon_size, ink_on, measure,
        panel_pad, pill, pill_radius, popup_offset, pressed_fill, pressed_wash, radius_control,
        radius_dialog, radius_item, radius_surface, readable_on, row_height, spacing,
        strong_weight, thumb_on,
    };
}
telar::__previews! {
    mod previews;
}
