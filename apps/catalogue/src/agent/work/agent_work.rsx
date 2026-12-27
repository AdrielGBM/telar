[logic]
use crate::agent::parts::reasoning::{ReasoningProps, reasoning};
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};
use crate::agent::work::approvals::{ApprovalsProps, approvals};
use crate::agent::work::changed_files::{ChangedFilesProps, changed_files};
use crate::agent::work::command::{CommandProps, command};
use crate::agent::work::sources::{SourcesProps, sources};
use crate::agent::work::steps::{StepsProps, steps};
use crate::agent::work::subagent::{SubagentProps, subagent};
use crate::agent::work::tasks::{TasksProps, tasks};
use crate::agent::work::test_results::{TestResultsProps, test_results};
use crate::agent::work::todos::{TodosProps, todos};
use crate::agent::work::tool_call::{ToolCallProps, tool_call};
use crate::agent::work::work_plan::{WorkPlanProps, work_plan};

use super::call::Call;
use super::samples::{ARGUMENTS as ARGUMENT_WORDS, REFUSED_ARGUMENTS, RESULT};
use super::timeline::{
    ARGUMENTS, Approval, CALL, REFUSED_CALL, Request, Standing, THINK, Work,
};

pub struct Props {
    pub work: Work,
}

let work = props.work;
let progress = SidebarContext::new();
let panel_width = signal(300.0);
let control = signal(None::<NodeId>);
let thinking = memo(move || work.standing(THINK));
let thought = move || {
    let words = t!("work.thought");
    let letters = (thinking.get().share() * words.chars().count() as f32) as usize;
    words.chars().take(letters).collect::<String>()
};
let call = memo(move || Call::of(work.standing(ARGUMENTS), work.standing(CALL)));
let arguments = move || {
    let letters = work.standing(ARGUMENTS).share() * ARGUMENT_WORDS.len() as f32;
    ARGUMENT_WORDS
        .chars()
        .take(letters as usize)
        .collect::<String>()
};
let answered = memo(move || {
    let approvals =
        work.approvals()
            .into_iter()
            .filter_map(|(request, approval)| match approval {
                Approval::Answered(answer) => Some((request, Call::answered(answer))),
                _ => None,
            });
    approvals.collect::<Vec<_>>()
});
let asked = |request: Request| match request {
    Request::Publish => t!("approval.publish_tool"),
    Request::Install => t!("approval.install_tool"),
    Request::Delete => t!("approval.delete_tool"),
};
let is_whole = memo(move || !work.is_running() && !work.is_stopped());
let to_control = move || {
    after_settle(move || {
        if let Some(control) = control.peek() {
            focus::pass_to_first_in(control);
        }
    });
};

[view]
sidebar label:t!("work.progress") side:Side::End context:progress panel_width:panel_width landmark:(Role::Complementary)
    col gap:16 min_width:0
        work_plan work:work
        separator
        tasks work:work
        separator
        todos
        if $is_whole
            separator
            changed_files
    col slot:"page" height:100% min_width:0
        row align:center gap:8 pad_x:12 pad_y:8 shrink:0 stroke:$theme.border stroke_width_bottom:1
            text "{t!(\"work.title\")}" role:(Role::Heading(HeadingLevel::One)) font_size:16 font_weight:$theme.font_weight_strong() grow:1 min_width:0 max_lines:1 ellipsis
            box track_node_id:control
                if work.is_running()
                    button label:t!("work.stop") icon:"lucide:square" size:small variant:outline tone:ink on_press:(move |_| { work.stop(); to_control() })
                else
                    button label:t!("work.again") icon:Mark::Retry size:small variant:outline tone:ink on_press:(move |_| { work.start_again(); to_control() })
            sidebar_trigger sidebar:progress
        scroll grow:1 min_height:0 follow_end fade_edges open_at:end
            col align:center pad:20
                col width:100% max_width:680 gap:16 min_width:0
                    bubble align:BubbleAlign::End variant:soft tone:neutral
                        text "{t!(\"work.asked\")}"
                    reasoning thought:(thought()) running:($thinking.is_running()) seconds:(THINK.lasts.as_secs() as u32)
                    activity announced
                        steps work:work
                        if work.standing(REFUSED_CALL).has_begun()
                            tool_call tool:"read_file" state:Call::Refused arguments:REFUSED_ARGUMENTS output:t!("call.why_refused")
                        if $call != Call::Pending
                            tool_call tool:"edit_file" state:$call arguments:(arguments()) output:(if $call == Call::Ran { RESULT } else { "" })
                        for one in $answered key one.0 as u32
                            activity_item label:($one.1.words(&asked($one.0))) status:($one.1.status())
                                state_mark slot:"leading" state:($one.1.state())
                        command work:work
                        test_results work:work
                        subagent work:work
                    approvals work:work on_answered:to_control
                    if work.is_stopped()
                        activity_item label:t!("work.stopped")
                            icon slot:"leading" name:"lucide:square" icon_size:14
                    if $is_whole
                        markdown source:t!("work.answer")
                        sources
