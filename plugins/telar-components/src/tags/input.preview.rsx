[logic]
use telar::preview::by_role;
use telar::{EnterKey, Lines, Role, TabKey, TextWrap};

const PARAGRAPH: Lines = Lines::Several {
    wrap: TextWrap::Wrap,
    tab_key: TabKey::MovesFocus,
    enter_key: EnterKey::BreaksLine,
};

[previews "Built-in tags/input" layout:centered]

[preview "Default" signals(name:String::new()) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
box width:240 pad_x:12 pad_y:8 radius:8 stroke:$theme.control_border stroke_width:1
    input value:name placeholder:"Input" a11y_label:"Input"

[play]
canvas.type_text(by_role(Role::TextInput).named("Input"), "Frame 1")?;

[preview "Committed and given up" signals(name:String::from("Frame 1"))]
let renamed = actions.clone()
let given_up = actions.clone()
col gap:8 width:240
    box pad_x:12 pad_y:8 radius:8 stroke:$theme.control_border stroke_width:1
        input value:name a11y_label:"Layer name" on_submit:(move || renamed.log("rename", Vec::new())) on_cancel:(move || given_up.log("give up", Vec::new()))
    text "Named {$name}" color:$theme.muted

[preview "Several lines" signals(note:String::from("Logo resized.\n3 layers renamed."))]
box width:240 pad_x:12 pad_y:8 radius:8 stroke:$theme.control_border stroke_width:1
    input value:note a11y_label:"What changed" lines:PARAGRAPH

[preview "Hidden as it is typed" signals(password:String::from("frame") shown:false)]
col gap:8 width:240
    box pad_x:12 pad_y:8 radius:8 stroke:$theme.control_border stroke_width:1
        input value:password a11y_label:"Password" secret:(!$shown)
    checkbox selected:shown label:"Show the password"
