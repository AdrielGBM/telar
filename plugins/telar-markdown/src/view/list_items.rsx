[logic]
use crate::document::{Item, TaskMarker};
use crate::strings;
use crate::view::blocks::{BlocksProps, blocks};
use crate::view::drawing::{Drawing, MarkdownTokens, first_words, place};
use std::rc::Rc;
use telar::{Binding, BorderRadius, ControlSize};
use telar_components::{CheckboxProps, checkbox, metrics};

/// The items of a list, each after its mark: a number, a bullet, or the box to tick of a task, whose item then stands as tall as the box's control, so one is never pressed for the next.
pub(crate) struct Props {
    /// The number of the first, for a list that is numbered.
    #[props(into)]
    pub first: Reactive<Option<u64>>,
    #[props(into)]
    pub loose: Reactive<bool>,
    #[props(into)]
    pub items: Reactive<Rc<[Item]>>,
    /// How many lists this one is inside of.
    pub depth: usize,
    pub drawing: Drawing,
}

/// How wide a figure and the point after a number are, as shares of the text's size: the widest number of the list decides how far its items are set in.
const FIGURE: f32 = 0.62;
const POINT: f32 = 0.35;
/// The side of a bullet, as a share of the text's size.
const BULLET: f32 = 0.34;

/// Whether `task` is ticked, which is the text's to say: a press writes nothing here.
fn ticked(task: impl Fn() -> Option<TaskMarker> + 'static) -> Binding<bool> {
    signal(()).bind(
        move |()| task().is_some_and(|task| task.checked),
        |(), _| {},
    )
}

fn figures(last: u64) -> f32 {
    last.max(1).ilog10() as f32 + 1.0
}

let tokens = memo(MarkdownTokens::current);
let drawing = props.drawing.clone();
let depth = props.depth;
let (first, loose) = (props.first.clone(), props.loose.clone());
let items = {
    let items = props.items.clone();
    memo(move || items.get().iter().cloned().enumerate().collect::<Vec<_>>())
};
let mark_width = {
    let first = first.clone();
    memo(move || match first.get() {
        Some(first) => figures(first + items.with(Vec::len) as u64) * FIGURE + POINT,
        None => FIGURE + POINT,
    })
};
let ticks = drawing.on_task.is_some();
let tick = {
    let on_task = drawing.on_task;
    move |task: Option<TaskMarker>| {
        if let (Some(on_task), Some(task)) = (on_task, task) {
            on_task.run(task);
        }
    }
};

[view]
col role:list copied_as:($first.map(|first| CopiedAs::NumberedList { first })) align:stretch min_width:0 gap:(if $loose { $tokens.gap() } else { $tokens.item_gap() })
    for (index, item) in $items key item.id
        row role:listitem min_height:(if $item.task.is_some() && ticks { metrics::control_height(ControlSize::Regular) } else { 0.0 }) positioned:(place(depth, $index, items.with(Vec::len))) align:start min_width:0 gap:(metrics::gap_md(ControlSize::Regular))
            if $item.task.is_some()
                row height:1lh align:center shrink:0
                    checkbox label:(first_words(&$item.blocks).unwrap_or_else(|| strings::text(strings::TASK))) label_hidden:true
                            selected:(ticked(move || item.get().task)) disabled:(!ticks)
                            on_toggle:(move |_| tick(item.peek().task))
            else if let Some(first) = $first
                row min_width:($mark_width)em justify:end shrink:0 a11y:hidden selectable:false
                    text "{$first + $index as u64}." text_wrap:nowrap font_features:(tnum)
            else
                row height:1lh min_width:($mark_width)em align:center justify:end shrink:0 a11y:hidden
                    box width:(BULLET)em height:(BULLET)em
                            radius:(if depth < 2 { BorderRadius::FULL } else { 0.0 })
                            fill:(if depth == 1 { Color::TRANSPARENT } else { $text.ink })
                            stroke:$text.ink stroke_width:(metrics::border_width())
            col grow:1 shrink:1 min_width:0 align:stretch
                blocks blocks:$item.blocks tight:(!$loose) depth:(depth + 1) drawing:(drawing.clone())
