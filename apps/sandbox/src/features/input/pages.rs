//! The pages of the Input area.

use crate::core::contents::{Page, concepts};

pub const PRESS_AND_HOVER: Page = Page {
    intro: "Any box can answer the pointer: be pressed, restyle while the pointer is over it or while it is held, and say which cursor it shows.",
    concepts: concepts![
        input/press_and_hover/pressable_box(PressableBoxProps) "A box that is pressed" =>
            "on_press works on any container, not only on buttons: the whole box runs the closure, while a button inside it still takes its own presses.";
        input/press_and_hover/hover_style(HoverStyleProps) "A style while hovered" =>
            "hover_style(…) swaps the box's paint while a mouse is over it, each box with its own, and no signal to write.";
        input/press_and_hover/hover_state(HoverStateProps) "Hovering, as a value" =>
            "on_hover runs with true as the pointer enters the box and false as it leaves.";
        input/press_and_hover/cursor(CursorProps) "The cursor over a box" =>
            "cursor says what the pointer becomes over the box: pointer, crosshair, grab, grabbing, col_resize, row_resize, text, wait or not_allowed.";
        input/press_and_hover/active_style(ActiveStyleProps) "A style while held" =>
            "active_style(…) paints the box while a press on it is held, as hover_style does while it is hovered: fill, stroke and radius.";
    ],
};

pub const DRAG: Page = Page {
    intro: "A drag is a press that moves: the box that took the press keeps hearing the pointer, in its own coordinates, until the press is let go.",
    concepts: concepts![
        input/drag/drag_to_value(DragToValueProps) "A drag mapped to a value" =>
            "on_drag reports the pointer in the box's coordinates for as long as the press is held, even off the box, so a track maps it to a value.";
        input/drag/drag_end(DragEndProps) "Where a drag ended" =>
            "on_drag_end runs once, with where the gesture let go; active_style marks the box while it is held.";
        input/drag/drag_button(DragButtonProps) "Dragging with other buttons" =>
            "drag_button lets the secondary or the auxiliary button start the box's drag too; the primary one always does.";
    ],
};

pub const POINTER_EVENTS: Page = Page {
    intro: "Beyond presses and drags, a box can follow every move of the pointer, the wheel and a click of another button, and can hand its laid-out rect to the boxes around it.",
    concepts: concepts![
        input/pointer_events/pointer_move(PointerMoveProps) "Every move over a box" =>
            "on_pointer_move runs on each move over the box, in its own coordinates, whether or not a button is down.";
        input/pointer_events/scroll_and_alt_press(ScrollAndAltPressProps) "The wheel and other buttons" =>
            "on_scroll hears the wheel or a trackpad's deltas over the box; on_non_primary_press hears a press of a button other than the primary one.";
        input/pointer_events/track_rect(TrackRectProps) "A rect kept in a signal" =>
            "track_rect writes the box's laid-out rect into a signal after every layout pass, so the underline is placed and sized from the tab it marks without measuring anything by hand.";
    ],
};

pub const KEYBOARD: Page = Page {
    intro: "Each focusable control says which keys it keeps while it holds focus; on a web page the rest go back to the browser, so Tab walks the page and the arrows and Space scroll it.",
    concepts: concepts![
        input/keyboard/focusable_box(FocusableBoxProps) "A box that takes focus" =>
            "on_focus makes any box a stop in the Tab order and tells it when it gains and loses focus; focus_style draws its ring.";
        input/keyboard/consumes_keys(ConsumesKeysProps) "Keys a control keeps" =>
            "consumes_keys names the keys a custom control keeps while focused, and the only ones its on_key is offered: with the level focused the arrows change it and the page does not scroll, while on a button they still scroll it. Keys are named alone (arrows, space, enter, home, a letter) or as chords such as alt+up.";
        input/keyboard/command_table(CommandTableProps) "Commands wherever focus is" =>
            "commands binds a set of commands to a box, and the keys of each run it wherever focus is, once the focused control has left them alone. K counts, and Ctrl+K, or Command+K on a Mac, starts again while there is something to clear. Their keys are kept from the browser, those of a command that cannot run now among them, so Ctrl+K never opens its search.";
        input/keyboard/rebind(RebindProps) "Keys a person chooses" =>
            "Press a field and then the keys the command should run on: a key_recorder keeps every key until a shortcut of up to two chords is in, and rebind_command gives it to the command everywhere at once. The page refuses keys another command has, which AnyCommand::conflicts names, and keep_rebound_keys brings back what was chosen on the next run.";
    ],
};

pub const TEXT_ENTRY: Page = Page {
    intro: "input is the editable text primitive: it binds a signal both ways and takes the keyboard, the caret and the selection, and the box around it gives it its look.",
    concepts: concepts![
        input/text_entry/text_fields(TextFieldsProps) "Fields bound to signals" =>
            "Each input writes what is typed into its signal and shows what the signal holds; Tab moves between them, the arrows, Home, End and Backspace edit, and Escape lets go of focus.";
        input/text_entry/follows_state(FollowsStateProps) "A field that follows state" =>
            "What a field takes, its case, its cap and its hint all read state: the button turns the same field from a name into a code of four digits.";
    ],
};
