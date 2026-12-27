[logic]
use super::timeline::{Answer, Approval, Request, Work};

pub struct Props {
    pub work: Work,
    #[props(some, default)]
    pub on_answered: Option<Handler>,
}

let (work, on_answered) = (props.work, props.on_answered);
let region = signal(None::<NodeId>);
let requests = memo(move || work.open_requests());
let words = |request: Request| match request {
    Request::Publish => (t!("approval.publish"), t!("approval.publish_detail")),
    Request::Install => (t!("approval.install"), t!("approval.install_detail")),
    Request::Delete => (t!("approval.delete"), t!("approval.delete_detail")),
};
let is_sending = |approval: Approval, answer: Answer| approval == Approval::Sending(answer);
let answered_here = signal(false);
effect(move || {
    let is_over = requests.with(Vec::is_empty);
    after_settle(move || {
        let Some(node) = region.peek().filter(|_| answered_here.peek()) else {
            return;
        };
        let was_left_nowhere = focus::remember().is_none();
        if was_left_nowhere && (is_over || !focus::pass_to_first_in(node)) {
            if let Some(on_answered) = &on_answered {
                on_answered.run();
            }
        }
    });
});
let answer = move |request: Request, answer: Answer| {
    answered_here.set(true);
    work.answer(request, answer);
};

[view]
col track_node_id:region min_width:0
    box role:status
        if !$requests.is_empty()
            box pad_bottom:8
                text "{t!(\"approval.count\", count = $requests.len())}" role:(Role::Heading(HeadingLevel::Two)) font_size:13 color:$theme.muted
    col gap:8 min_width:0
        for asked in $requests key asked.0 as u32
            let request = asked.peek().0
            let words = words
            card title:(words(request).0) description:(words(request).1) heading_level:HeadingLevel::Three size:small
                row slot:"footer" gap:8 justify:end
                    button label:t!("approval.deny") size:small variant:outline tone:ink
                            loading:(is_sending($asked.1, Answer::Denied)) disabled:(is_sending($asked.1, Answer::Allowed))
                            on_press:(move |_| answer(request, Answer::Denied))
                    button label:t!("approval.allow") size:small
                            loading:(is_sending($asked.1, Answer::Allowed)) disabled:(is_sending($asked.1, Answer::Denied))
                            on_press:(move |_| answer(request, Answer::Allowed))
