[logic]
use telar::Role;
use telar::preview::by_role;

use crate::agent::work::tool_call::{ToolCallProps, tool_call};

use super::call::Call;
use super::samples::{ARGUMENTS, REFUSED_ARGUMENTS, RESULT};

const STATES: [Call; 10] = [
    Call::Pending,
    Call::Arriving,
    Call::Refused,
    Call::Running,
    Call::Ran,
    Call::Failed,
    Call::Denied,
    Call::Expired,
    Call::AllowedElsewhere,
    Call::Stopped,
];

const LISTED: &str = "{ \"path\": \"src\" }";

fn long_result() -> String {
    let files = (1..=24).map(|at| format!("src/panels/panel_{at:02}.rs"));
    files.collect::<Vec<_>>().join("\n")
}

[previews "Screens/A call of a tool" layout:centered]
A call of one of an agent's tools, in every way it can stand. What it is called with is shown as it arrives, as plain text, and is never judged before it is whole.

[preview "Every state" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
activity width:360
    for state in STATES
        tool_call tool:"edit_file" state:state

[preview "Arguments still arriving" matrix:themes]
box width:420
    tool_call tool:"edit_file" state:Call::Arriving arguments:(ARGUMENTS[..46].to_owned()) open:true

[play]
canvas.expect(by_role(Role::Button).named("Preparing edit_file…"))?;
canvas.expect_no_text("Could not read")?;
canvas.expect_accessible()?;

[preview "Arguments refused" matrix:themes]
box width:420
    tool_call tool:"read_file" state:Call::Refused arguments:REFUSED_ARGUMENTS output:t!("call.why_refused") open:true

[play]
canvas.expect_text("two")?;
canvas.expect_text("is a number")?;
canvas.expect_accessible()?;

[preview "With its result" matrix:themes]
box width:420
    tool_call tool:"edit_file" state:Call::Ran arguments:ARGUMENTS output:RESULT open:true

[preview "A long result" viewport:760x560 matrix:themes]
box width:420
    tool_call tool:"list_files" state:Call::Ran arguments:LISTED output:(long_result()) open:true

[play]
canvas.expect(by_role(Role::Button).named("Show the whole output"))?;
canvas.click(by_role(Role::Button).named("Show the whole output"))?;
canvas.settle()?;
canvas.expect(by_role(Role::Dialog).named("Ran list_files"))?;
canvas.expect_text("src/panels/panel_24.rs")?;
canvas.expect_accessible()?;
