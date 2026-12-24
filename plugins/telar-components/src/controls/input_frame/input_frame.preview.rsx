[logic]
use crate::Mark;
use telar::preview::by_role;
use telar::{FocusId, Role};

[previews "Controls/Input frame" layout:centered]
The frame a line is typed into, for a field an application builds itself from an `input`: what it holds stands between what sits at its two edges, a glyph or a button, and it draws the focus ring of the `input` it names with `focus`, passing it a press anywhere on the frame. A `text_input` is one; a search field, a currency or a color typed in are others, built from the same pieces with none of them changed.

[preview "Default" values(query:signal(String::new()), held:signal(None::<FocusId>)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
input_frame focus:held width:280
    glyph slot:"leading" shape:Mark::Search
    input value:query track_focus_id:held placeholder:"Input frame" a11y_label:"Input frame" height:(crate::shared::control_height(telar::ControlSize::Regular)) grow:1 min_width:0
    button slot:"trailing" label:"Clear" icon:Mark::Close variant:ghost size:small on_press:(move |_| query.set(String::new()))

[play]
let input = by_role(Role::TextInput).named("Input frame");
canvas.type_text(input.clone(), "logo")?;
canvas.expect_text("logo")?;
canvas.expect_focused(input.clone())?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.expect_no_text("logo")?;
canvas.expect_accessible()?;
canvas.let_go();
