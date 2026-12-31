use super::*;
use crate::testing::{by_role, by_text};
use crate::{
    Accessible, Color, Container, Input, LayoutItem, LayoutScrollArea, LayoutStyle, Lines,
    RectStyle, Role, StyledContainer, SurfaceEnv, Text, TextStyle, box_item, run_after, signal,
    spawn_task,
};

/// A tap outside a panel lands in the widest room left around it, and a panel that covers the canvas leaves none.
#[test]
fn the_room_outside_a_node_is_the_widest_strip_beside_it() {
    let canvas = Size::new(400.0, 300.0);
    let drawer = crate::Rect::new(0.0, 0.0, 120.0, 300.0);
    assert_eq!(
        room_outside(drawer, canvas),
        Some(crate::Rect::new(120.0, 0.0, 280.0, 300.0))
    );
    let sheet = crate::Rect::new(0.0, 200.0, 400.0, 100.0);
    assert_eq!(
        room_outside(sheet, canvas),
        Some(crate::Rect::new(0.0, 0.0, 400.0, 200.0))
    );
    assert_eq!(
        room_outside(crate::Rect::new(0.0, 0.0, 400.0, 300.0), canvas),
        None
    );
}

fn ink() -> TextStyle {
    TextStyle::new(14.0, Color::BLACK)
}

fn label(text: impl Fn() -> String + 'static) -> Box<dyn LayoutItem> {
    box_item(Text::new(text, LayoutStyle::new(), ink).unwrap())
}

fn button(name: &'static str, on_press: impl Fn() + 'static) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![label(move || name.to_owned())],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(move |_| on_press()),
    )
}

/// A page with a little of everything a person meets: a count, a field, work in the background, something that puts itself away and a button that reads the keyboard.
fn desk() -> Box<dyn LayoutItem> {
    let presses = signal(0u32);
    let name = signal(String::new());
    let rows = signal(String::from("Nothing loaded"));
    let notice = signal(String::from("No notice"));
    let waiting = RefCell::new(None);
    let held = signal(String::from("Nothing held"));
    let field = Input::new(
        name,
        Lines::One,
        LayoutStyle::new().width(200.0).height(24.0),
        ink,
    )
    .unwrap()
    .a11y_label(|| "Name");
    box_item(
        Container::new(
            LayoutStyle::new().flex_column().gap(8.0),
            vec![
                button("Add", move || presses.update(|count| *count += 1)),
                label(move || format!("Added {}", presses.get())),
                box_item(field),
                label(move || format!("Hello, {}", name.get())),
                button("Load", move || {
                    rows.set(String::from("Loading"));
                    spawn_task(|| 3, move |found| rows.set(format!("Loaded {found}")));
                }),
                label(move || rows.get()),
                button("Notify", move || {
                    notice.set(String::from("Saved"));
                    let put_away = run_after(Duration::from_secs(3), move || {
                        notice.set(String::from("Gone"));
                    });
                    waiting.replace(Some(put_away));
                }),
                label(move || notice.get()),
                button("Choose", move || {
                    let shift = crate::modifiers().is_shift;
                    held.set(format!("Shift {shift}"));
                }),
                label(move || held.get()),
            ],
        )
        .unwrap(),
    )
}

fn on_a_canvas() -> Visitor {
    over_a_canvas(desk)
}

fn over_a_canvas(page: fn() -> Box<dyn LayoutItem>) -> Visitor {
    crate::backend::init_default_text_metrics();
    let size = Size::new(480.0, 600.0);
    let canvas = NestedCanvas::new_in(size, &SurfaceEnv::default(), || Ok(page())).unwrap();
    canvas.resize(size);
    Visitor::over(Rc::new(canvas))
}

fn named(name: &str) -> Query {
    by_role(Role::Button).named(name)
}

/// What can be done to a pad with a mouse or a finger, a list longer than its view, and a panel drawn over a control.
fn bench() -> Box<dyn LayoutItem> {
    let done = signal(String::from("Nothing done"));
    let say = move |what: &str| done.set(what.to_owned());
    let pad = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(60.0),
        |_| RectStyle::default(),
        vec![label(|| "Pad".to_owned())],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(move |_| say("Pressed"))
    .on_double_press(move || say("Pressed twice"))
    .on_long_press(move || say("Held"))
    .on_hover(move |over| {
        if over {
            say("Pointed at")
        }
    });
    let travel = signal(0.0f32);
    let slider = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(40.0),
        |_| RectStyle::default(),
        vec![label(move || format!("Moved {:.0}", travel.get()))],
    )
    .unwrap()
    .role(Role::Group)
    .a11y_label(|| "Rail")
    .on_drag(move |x, _| travel.set(x))
    .on_context_menu(move |_, _| say("Asked for a menu"));
    let rows = (1..=20)
        .map(|row| button(ROWS[row - 1], move || say(ROWS[row - 1])))
        .collect();
    let list = LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(120.0),
        box_item(Container::new(LayoutStyle::new().flex_column(), rows).unwrap()),
    )
    .unwrap();
    let under = Container::new(
        LayoutStyle::new().width(200.0).height(60.0),
        vec![
            button("Under", move || say("Under")),
            box_item(
                StyledContainer::new(
                    LayoutStyle::new().absolute_fill(),
                    |_| RectStyle::default(),
                    vec![label(|| "Cover".to_owned())],
                )
                .unwrap()
                .stop(Role::Button),
            ),
        ],
    )
    .unwrap();
    box_item(
        Container::new(
            LayoutStyle::new().flex_column(),
            vec![
                label(move || done.get()),
                box_item(pad),
                box_item(slider),
                box_item(list),
                button("Delete", move || say("Delete")),
                box_item(under),
            ],
        )
        .unwrap(),
    )
}

const ROWS: [&str; 20] = [
    "Row 1", "Row 2", "Row 3", "Row 4", "Row 5", "Row 6", "Row 7", "Row 8", "Row 9", "Row 10",
    "Row 11", "Row 12", "Row 13", "Row 14", "Row 15", "Row 16", "Row 17", "Row 18", "Row 19",
    "Row 20",
];

/// A clock that counts the seconds, each arming the next, as a countdown does.
fn ticking() -> Box<dyn LayoutItem> {
    fn arm(seconds: crate::RwSignal<u32>, next: Rc<RefCell<Option<crate::Timer>>>) {
        let again = Rc::clone(&next);
        let timer = run_after(Duration::from_secs(1), move || {
            seconds.update(|count| *count += 1);
            arm(seconds, again);
        });
        next.replace(Some(timer));
    }
    let seconds = signal(0);
    arm(seconds, Rc::default());
    let nudged = signal(0);
    box_item(
        Container::new(
            LayoutStyle::new().flex_column(),
            vec![
                label(move || format!("{} s", seconds.get())),
                button("Nudge", move || nudged.update(|count| *count += 1)),
                label(move || format!("Nudged {}", nudged.get())),
            ],
        )
        .unwrap(),
    )
}

/// `page` as an application opens it and as a canvas shows it, for a script that must read the same on both.
fn in_every_place(
    page: fn() -> Box<dyn LayoutItem>,
    script: impl Fn(&mut Visitor) -> PlayResult,
) -> PlayResult {
    script(&mut over_a_canvas(page))?;
    #[cfg(feature = "headless")]
    script(&mut in_a_window::of(page)?)?;
    Ok(())
}

/// What a person does on the page, start to end.
fn use_the_desk(visitor: &mut Visitor) -> PlayResult {
    visitor.click(named("Add"))?;
    visitor.click(named("Add"))?;
    visitor.expect_text("Added 2")?;
    visitor.type_text(by_text("Name"), "Ana")?;
    visitor.expect_text("Hello, Ana")?;
    visitor.press(Key::Named(NamedKey::Backspace))?;
    visitor.expect_text("Hello, An")?;
    visitor.tab()?;
    visitor.expect_focused(named("Load"))?;
    visitor.tab_back()?;
    visitor.expect_focused(by_text("Name"))?;
    visitor.click_with(named("Choose"), "Shift")?;
    visitor.expect_text("Shift true")?;
    visitor.click(named("Choose"))?;
    visitor.expect_text("Shift false")?;
    visitor.click(named("Load"))?;
    visitor.expect_text("Loading")?;
    visitor.finish_tasks()?;
    visitor.expect_text("Loaded 3")?;
    visitor.click(named("Notify"))?;
    visitor.advance(Duration::from_secs(2))?;
    visitor.expect_text("Saved")?;
    visitor.advance(Duration::from_secs(1))?;
    visitor.expect_text("Gone")
}

#[test]
fn one_script_uses_a_mounted_tree() -> PlayResult {
    use_the_desk(&mut on_a_canvas())
}

#[test]
fn what_a_canvas_reads_is_said_where_nothing_matches() {
    let error = on_a_canvas().click(named("Save")).unwrap_err();
    assert!(
        error
            .message
            .contains("found no button \"Save\"; the canvas reads:"),
        "{error}"
    );
}

#[test]
fn a_wheel_turned_over_a_row_scrolls_what_the_row_is_in() -> PlayResult {
    in_every_place(bench, |visitor| {
        let first = visitor.find(&named("Row 1"))?.rect.y;
        visitor.scroll(named("Row 1"), 0.0, 240.0)?;
        assert!(visitor.find(&named("Row 1"))?.rect.y < first);
        visitor.scroll(named("Row 10"), 0.0, -1000.0)?;
        assert_eq!(visitor.find(&named("Row 1"))?.rect.y, first);
        Ok(())
    })
}

/// Rows named by their number, forty of them in a view that shows a few, under a header that stays at its top as they scroll; the last thing done to one is said above them.
fn scrolled_rows() -> Box<dyn LayoutItem> {
    let done = signal(String::from("Nothing done"));
    let mut rows = vec![box_item(
        StyledContainer::new(
            LayoutStyle::new().height(30.0).sticky().inset_top(0.0),
            |_| RectStyle::default(),
            vec![label(|| String::from("Header"))],
        )
        .unwrap()
        .role(Role::Heading(crate::HeadingLevel::Two)),
    )];
    for at in 0..40 {
        let say = move |what: &str| done.set(format!("{what} {at}"));
        rows.push(box_item(
            StyledContainer::new(
                LayoutStyle::new().height(30.0).shrink(0.0),
                |_| RectStyle::default(),
                vec![label(move || format!("Row {at}"))],
            )
            .unwrap()
            .stop(Role::Button)
            .on_press(move |_| say("Pressed"))
            .on_context_menu(move |_, _| say("Asked"))
            .on_hover(move |over| {
                if over {
                    say("Pointed at");
                }
            })
            .on_drag(move |_, _| say("Dragged")),
        ));
    }
    let list = Container::new(LayoutStyle::new().flex_column(), rows).unwrap();
    let view = LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(150.0),
        box_item(list),
    )
    .unwrap();
    let page = vec![label(move || done.get()), box_item(view)];
    box_item(Container::new(LayoutStyle::new().flex_column(), page).unwrap())
}

#[test]
fn whatever_a_mouse_or_a_finger_does_to_a_node_it_does_once_the_node_is_in_view() -> PlayResult {
    type Verb = fn(&mut Visitor, Query) -> PlayResult;
    let verbs: [(&str, Verb); 9] = [
        ("Pressed 25", |visitor, row| visitor.click(row)),
        ("Pressed 25", |visitor, row| {
            visitor.click_with(row, "Shift")
        }),
        ("Pressed 25", |visitor, row| visitor.double_click(row)),
        ("Asked 25", |visitor, row| visitor.secondary_click(row)),
        ("Asked 25", |visitor, row| visitor.long_press(row)),
        ("Pointed at 25", |visitor, row| visitor.hover(row)),
        ("Dragged 25", |visitor, row| visitor.drag(row, 0.0, 10.0)),
        ("Dragged 25", |visitor, row| visitor.fling(row, 0.0, 10.0)),
        ("Pressed 25", |visitor, row| visitor.type_text(row, "")),
    ];
    for (heard, verb) in verbs {
        in_every_place(scrolled_rows, |visitor| {
            verb(visitor, named("Row 25"))?;
            visitor.expect_text(heard)
        })?;
    }
    Ok(())
}

#[test]
fn a_node_the_pointer_already_reaches_is_not_scrolled() -> PlayResult {
    in_every_place(scrolled_rows, |visitor| {
        let before = visitor.find(&named("Row 2"))?.rect;
        visitor.click(named("Row 2"))?;
        assert_eq!(visitor.find(&named("Row 2"))?.rect, before);
        Ok(())
    })
}

/// The nearest a view scrolls back to a row leaves it at the top, under the header that stays there.
#[test]
fn a_row_under_a_header_that_stays_is_scrolled_clear_of_it() -> PlayResult {
    in_every_place(scrolled_rows, |visitor| {
        type Verb = fn(&mut Visitor, Query) -> PlayResult;
        let verbs: [(&str, Verb); 2] = [
            ("Pressed 10", Visitor::click),
            ("Asked 10", Visitor::long_press),
        ];
        for (heard, verb) in verbs {
            visitor.click(named("Row 39"))?;
            visitor.expect_text("Pressed 39")?;
            verb(visitor, named("Row 10"))?;
            visitor.expect_text(heard)?;
        }
        Ok(())
    })
}

/// What a canvas shows is reached through its own scrolls and through those of the page it is shown in.
#[test]
fn a_node_of_a_canvas_scrolled_out_of_view_is_brought_into_it() -> PlayResult {
    fn page() -> Box<dyn LayoutItem> {
        let size = Size::new(220.0, 200.0);
        let canvas =
            NestedCanvas::new_in(size, &SurfaceEnv::default(), || Ok(scrolled_rows())).unwrap();
        let frame = crate::SurfaceFrame::sized(Rc::new(canvas), LayoutStyle::new()).unwrap();
        let above = Container::new(LayoutStyle::new().height(500.0).shrink(0.0), vec![]).unwrap();
        let both = vec![box_item(above), box_item(frame)];
        let held = Container::new(LayoutStyle::new().flex_column(), both).unwrap();
        let view = LayoutStyle::new().width(300.0).height(250.0);
        box_item(LayoutScrollArea::new(view, box_item(held)).unwrap())
    }
    in_every_place(page, |visitor| {
        visitor.click(named("Row 25"))?;
        visitor.expect_text("Pressed 25")
    })
}

#[test]
fn a_node_nothing_scrolls_into_view_is_refused() -> PlayResult {
    fn page() -> Box<dyn LayoutItem> {
        let past = LayoutStyle::new()
            .absolute()
            .inset_top(700.0)
            .inset_start(0.0);
        let done = signal(String::from("Nothing done"));
        let button = button("Past the edge", move || done.set(String::from("Pressed")));
        let page = vec![
            label(move || done.get()),
            box_item(Container::new(past, vec![button]).unwrap()),
        ];
        box_item(Container::new(LayoutStyle::new(), page).unwrap())
    }
    in_every_place(page, |visitor| {
        let error = visitor.click(named("Past the edge")).unwrap_err();
        assert!(
            error
                .message
                .starts_with("button \"Past the edge\" is out of view"),
            "{error}"
        );
        visitor.expect_text("Nothing done")
    })
}

/// A row shows what can be done to it once the pointer is over it, built again in boxes the pointer was never over.
#[test]
fn what_the_pointer_has_built_again_on_its_way_is_what_is_pressed() -> PlayResult {
    fn page() -> Box<dyn LayoutItem> {
        let over = signal(false);
        let done = signal(String::from("Nothing done"));
        let built = move |over: bool| {
            let say = move || done.set(format!("Pressed, pointed at: {over}"));
            Ok(vec![crate::ChildSlot::stat(button("Open", say))])
        };
        let row = Container::from_slots(
            LayoutStyle::new().width(200.0).height(40.0),
            crate::__markup::branches(move || (over.get(), over.get()), move |on| built(on.peek()))
                .unwrap(),
        )
        .unwrap();
        let row = StyledContainer::new(
            LayoutStyle::new(),
            |_| RectStyle::default(),
            vec![box_item(row)],
        )
        .unwrap()
        .on_hover(move |now| over.set(now));
        let page = vec![label(move || done.get()), box_item(row)];
        box_item(Container::new(LayoutStyle::new().flex_column(), page).unwrap())
    }
    in_every_place(page, |visitor| {
        visitor.click(named("Open"))?;
        visitor.expect_text("Pressed, pointed at: true")
    })
}

#[test]
fn what_something_covers_is_not_pressed_and_what_covers_it_is_named() -> PlayResult {
    in_every_place(bench, |visitor| {
        type Act = fn(&mut Visitor, Query) -> PlayResult;
        let acts: [Act; 7] = [
            Visitor::click,
            Visitor::double_click,
            Visitor::secondary_click,
            Visitor::long_press,
            Visitor::hover,
            |visitor, query| visitor.drag(query, 10.0, 0.0),
            |visitor, query| visitor.type_text(query, "a"),
        ];
        for act in acts {
            let error = act(visitor, named("Under")).unwrap_err();
            assert!(
                error.message.starts_with("button \"Under\" is covered")
                    && error.message.contains("button \"Cover\" takes the pointer"),
                "{error}"
            );
        }
        visitor.expect_text("Nothing done")?;
        visitor.click(named("Delete"))?;
        visitor.expect_text("Delete")
    })
}

/// A code drawn as a cell of its own over the field that holds it, and a field something else is drawn over.
fn codes() -> Box<dyn LayoutItem> {
    let drawn_over = |name: &'static str, hands_on: bool| {
        let typed = signal(String::new());
        let style = LayoutStyle::new().width(80.0).height(30.0);
        let field = Input::new(typed, Lines::One, style.clone(), ink)
            .unwrap()
            .a11y_label(move || name);
        let id = field.focus_id();
        let cell = StyledContainer::new(
            LayoutStyle::new().absolute_fill(),
            |_| RectStyle::default(),
            Vec::new(),
        )
        .unwrap()
        .on_press(move |_| {
            if hands_on {
                crate::focus::request_from_pointer(id)
            }
        });
        let both = Container::new(style, vec![box_item(field), box_item(cell)]).unwrap();
        [
            box_item(both),
            label(move || format!("{name}: {}", typed.get())),
        ]
    };
    let rows = [drawn_over("Code", true), drawn_over("Blocked", false)];
    box_item(
        Container::new(
            LayoutStyle::new().flex_column(),
            rows.into_iter().flatten().collect(),
        )
        .unwrap(),
    )
}

#[test]
fn a_field_is_pressed_through_what_hands_it_the_keyboard_and_through_nothing_else() -> PlayResult {
    in_every_place(codes, |visitor| {
        let field = |name: &str| by_role(Role::TextInput).named(name);
        visitor.type_text(field("Code"), "42")?;
        visitor.expect_text("Code: 42")?;
        let error = visitor.type_text(field("Blocked"), "42").unwrap_err();
        assert!(error.message.contains("is covered"), "{error}");
        visitor.expect_no_text("Blocked: 42")
    })
}

#[test]
fn each_thing_a_mouse_or_a_finger_does_reaches_what_it_is_done_to() -> PlayResult {
    in_every_place(bench, |visitor| {
        visitor.hover(named("Pad"))?;
        visitor.expect_text("Pointed at")?;
        visitor.double_click(named("Pad"))?;
        visitor.expect_text("Pressed twice")?;
        visitor.long_press(named("Pad"))?;
        visitor.expect_text("Held")?;
        visitor.click(named("Pad"))?;
        visitor.expect_text("Pressed")?;
        let rail = || by_text("Rail");
        visitor.drag(rail(), 40.0, 0.0)?;
        visitor.expect_text("Moved 140")?;
        visitor.fling(rail(), -60.0, 0.0)?;
        visitor.expect_text("Moved 40")?;
        visitor.secondary_click(rail())?;
        visitor.expect_text("Asked for a menu")
    })
}

#[test]
fn time_that_passes_runs_each_timer_at_its_own_moment() -> PlayResult {
    in_every_place(ticking, |visitor| {
        visitor.advance(Duration::from_secs(5))?;
        visitor.expect_text("5 s")?;
        visitor.advance(Duration::from_millis(999))?;
        visitor.expect_text("5 s")?;
        visitor.advance(Duration::from_millis(1))?;
        visitor.expect_text("6 s")
    })
}

#[test]
fn no_time_passes_while_something_is_done() -> PlayResult {
    in_every_place(ticking, |visitor| {
        let before = visitor.within(crate::clock_now);
        for _ in 0..70 {
            visitor.click(named("Nudge"))?;
        }
        visitor.expect_text("Nudged 70")?;
        visitor.expect_text("0 s")?;
        assert_eq!(visitor.within(crate::clock_now), before);
        Ok(())
    })
}

/// A page that asks to run something for ever at once is not waited on for ever.
#[test]
fn a_timer_that_always_schedules_itself_for_at_once_lets_time_pass() -> PlayResult {
    fn page() -> Box<dyn LayoutItem> {
        fn arm(next: Rc<RefCell<Option<crate::Timer>>>) {
            let again = Rc::clone(&next);
            next.replace(Some(run_after(Duration::ZERO, move || arm(again))));
        }
        arm(Rc::default());
        desk()
    }
    in_every_place(page, |visitor| {
        visitor.click(named("Notify"))?;
        visitor.advance(Duration::from_secs(3))?;
        visitor.expect_text("Gone")
    })
}

#[cfg(feature = "headless")]
mod in_a_window {
    use super::*;
    use crate::testing::{HeadlessPlatform, HeadlessSeat};
    use crate::{App, AppConfig, Application};

    struct Desk;

    impl App for Desk {
        fn root(&self) -> Box<dyn LayoutItem> {
            desk()
        }
    }

    struct Status;

    impl App for Status {
        fn root(&self) -> Box<dyn LayoutItem> {
            status()
        }
    }

    struct Page(fn() -> Box<dyn LayoutItem>);

    impl App for Page {
        fn root(&self) -> Box<dyn LayoutItem> {
            (self.0)()
        }
    }

    pub(super) fn of(page: fn() -> Box<dyn LayoutItem>) -> Result<Visitor, PlayError> {
        Visitor::on(HeadlessPlatform::new(480, 600), Page(page))
    }

    fn named_app(name: &str) -> crate::AppIdentity {
        crate::AppIdentity::new(name, crate::AppId::for_package(name))
    }

    #[test]
    fn each_window_keeps_its_own_time() -> PlayResult {
        let (mut one, mut other) = (of(ticking)?, of(ticking)?);
        one.advance(Duration::from_secs(5))?;
        other.settle()?;
        other.expect_text("0 s")?;
        other.advance(Duration::from_secs(1))?;
        other.expect_text("1 s")?;
        one.expect_text("5 s")
    }

    /// What a canvas inside a window waits for comes due as the window's time passes.
    #[test]
    fn a_canvas_in_a_window_follows_the_window_s_time() -> PlayResult {
        fn holding() -> Box<dyn LayoutItem> {
            let size = Size::new(200.0, 120.0);
            let canvas =
                NestedCanvas::new_in(size, &SurfaceEnv::default(), || Ok(ticking())).unwrap();
            box_item(crate::SurfaceFrame::sized(Rc::new(canvas), LayoutStyle::new()).unwrap())
        }
        let mut visitor = of(holding)?;
        visitor.advance(Duration::from_secs(3))?;
        visitor.expect_text("3 s")?;
        visitor.click(named("Nudge"))?;
        visitor.expect_text("Nudged 1")
    }

    /// The date an application asks for as it is set up and as it runs is one no machine and no other run moves.
    #[test]
    fn every_application_opens_on_the_same_date() -> PlayResult {
        fn dated() -> Box<dyn LayoutItem> {
            let built = crate::wall_now();
            label(move || format!("{built:?}"))
        }
        let shown = |visitor: Visitor| visitor.frame().texts().next().map(str::to_owned);
        let first = shown(of(dated)?);
        crate::backend::start_clock();
        assert_eq!(shown(of(dated)?), first);
        Ok(())
    }

    /// What a person chose is there as the application is opened again, as it is the next time it runs.
    #[test]
    fn an_application_opened_again_finds_what_the_last_one_kept() -> PlayResult {
        const COUNT: crate::Stored<u32> = crate::Stored::new("visitor_test.count", 1);
        fn counting() -> Box<dyn LayoutItem> {
            let count = COUNT.signal(0);
            let add = button("Add", move || count.update(|count| *count += 1));
            let said = label(move || format!("Counted {}", count.get()));
            box_item(Container::new(LayoutStyle::new(), vec![add, said]).unwrap())
        }
        of(counting)?.click(named("Add"))?;
        let mut next = of(counting)?;
        next.expect_text("Counted 1")?;
        next.click(named("Add"))?;
        next.expect_text("Counted 2")
    }

    #[cfg(feature = "remote-storage")]
    mod left_for_the_next {
        use std::convert::Infallible;

        use serde::{Deserialize, Serialize};

        use super::*;
        use crate::remote::{
            Changed, Connection, Drafts, Keep, MutationPolicy, Outbox, Policy, RunId,
        };
        use crate::{Fetch, Mutate, mutation, remote, remote_cache};

        #[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        struct Rows;

        impl Fetch for Rows {
            type Data = Vec<String>;
            type Error = Infallible;

            async fn fetch(self) -> Result<Vec<String>, Infallible> {
                Ok(vec!["Milk".to_owned()])
            }

            fn policy() -> Policy<Self> {
                let day = Duration::from_secs(24 * 60 * 60);
                Policy::new().keep(Keep::named("visitor-test-rows", 1).across_runs(day))
            }
        }

        #[derive(Clone, Serialize, Deserialize)]
        struct Add(String);

        impl Mutate for Add {
            type Output = ();
            type Error = Infallible;

            async fn send(self, _: RunId) -> Result<(), Infallible> {
                Ok(())
            }

            fn changes(&self, _: Result<&(), &Infallible>, _: &mut Changed) {}

            fn draft(&self, drafts: &mut Drafts) {
                let row = format!("{}, on its way", self.0);
                drafts.edit(Rows, move |rows| rows.push(row.clone()));
            }

            fn policy() -> MutationPolicy<Self> {
                MutationPolicy::new().outbox(Outbox::named("visitor-test-add", 1))
            }
        }

        fn list() -> Box<dyn LayoutItem> {
            remote_cache().resume::<Add>();
            let (rows, add) = (remote(|| Rows), mutation::<Add>());
            let said = move || {
                rows.data()
                    .map_or("Loading".to_owned(), |rows| rows.join("; "))
            };
            let press = button("Add", move || add.run(Add("Bread".to_owned())));
            box_item(Container::new(LayoutStyle::new(), vec![press, label(said)]).unwrap())
        }

        #[test]
        fn an_application_opened_again_shows_what_arrived_and_sends_what_was_not() -> PlayResult {
            let mut first = of(list)?;
            first.expect_text("Loading")?;
            first.finish_tasks()?;
            first.expect_text("Milk")?;
            first.set_connection(Connection::Offline)?;
            first.click(named("Add"))?;
            first.finish_tasks()?;
            drop(first);

            let mut next = of(list)?;
            next.set_connection(Connection::Offline)?;
            next.finish_tasks()?;
            next.expect_text("Milk; Bread, on its way")?;
            next.set_connection(Connection::Online)?;
            next.finish_tasks()?;
            next.expect_no_text("on its way")
        }
    }

    #[test]
    fn a_seat_two_windows_wait_on_each_other_at_fails_the_step() -> PlayResult {
        let seat = HeadlessSeat::new();
        let window = |id| {
            let platform = HeadlessPlatform::new(480, 600)
                .with_seat(seat.clone())
                .with_surface_id(crate::backend::SurfaceId(id));
            Visitor::on(platform, Page(bench))
        };
        let (mut one, mut other) = (window(1)?, window(2)?);
        one.hover(named("Pad"))?;
        let error = other.hover(named("Pad")).unwrap_err();
        assert_eq!(
            error.message,
            "the seat still has steps for a surface that never took them"
        );
        Ok(())
    }

    #[test]
    fn a_window_asked_to_close_ends_the_run_unless_its_application_asks_first() -> PlayResult {
        fn plain() -> Box<dyn LayoutItem> {
            label(|| String::from("Nothing to lose"))
        }
        let mut visitor = of(plain)?;
        visitor.request_close()?;
        visitor.settle().expect_err("the window closed");

        fn editor() -> Box<dyn LayoutItem> {
            let asked = signal(None);
            crate::hold_leave(|| true, move |leave| asked.set(Some(leave)));
            button("Discard", move || {
                asked.with(|leave: &Option<crate::Leave>| leave.iter().for_each(crate::Leave::go))
            })
        }
        let mut visitor = of(editor)?;
        visitor.request_close()?;
        visitor.click(named("Discard"))?;
        visitor.settle().expect_err("the window closed");
        Ok(())
    }

    #[test]
    fn nothing_is_done_in_a_window_its_application_closed() -> PlayResult {
        fn page() -> Box<dyn LayoutItem> {
            button("Quit", crate::window::close)
        }
        let mut visitor = of(page)?;
        visitor.click(named("Quit"))?;
        for later in [
            visitor.click(named("Quit")),
            visitor.advance(Duration::from_secs(1)),
            visitor.expect_text("Quit"),
        ] {
            assert_eq!(
                later.unwrap_err().message,
                "the application closed its window, which ended its run"
            );
        }
        Ok(())
    }

    #[derive(Clone, PartialEq, Eq, Hash)]
    struct Notes;

    impl crate::Fetch for Notes {
        type Data = String;
        type Error = std::convert::Infallible;

        async fn fetch(self) -> Result<String, std::convert::Infallible> {
            Ok(String::from("Nobody asks this in a test"))
        }
    }

    #[test]
    fn a_visitor_answers_for_the_server_of_its_own_application_alone() -> PlayResult {
        fn page() -> Box<dyn LayoutItem> {
            let notes = crate::remote(|| Notes);
            label(move || match notes.get() {
                crate::RemoteState::Ready(notes) => notes.to_string(),
                _ => String::from("Loading"),
            })
        }
        let answering = |visitor: &Visitor, notes: &'static str| {
            visitor.within(|| {
                crate::remote_cache().answer_with(move |_: Notes| async { Ok(notes.to_owned()) })
            });
        };
        let (mut one, mut other) = (of(page)?, of(page)?);
        answering(&one, "Buy milk");
        answering(&other, "Call home");
        one.expect_text("Loading")?;
        one.finish_tasks()?;
        one.expect_text("Buy milk")?;
        other.expect_text("Loading")?;
        other.finish_tasks()?;
        other.expect_text("Call home")
    }

    #[test]
    fn an_application_hears_of_its_network_and_of_whoever_leaves_it() -> PlayResult {
        let mut visitor = Visitor::of(Status)?;
        visitor.expect_text("Focused, Unknown")?;
        visitor.set_connection(Connection::Offline)?;
        visitor.set_app_attention(AppAttention::Visible)?;
        visitor.expect_text("Visible, Offline")?;
        visitor.set_connection(Connection::Online)?;
        visitor.expect_text("Visible, Online")
    }

    #[test]
    fn the_same_script_uses_the_whole_application() -> PlayResult {
        use_the_desk(&mut Visitor::of(Desk)?)
    }

    /// The page is laid out before the first search and in the first picture.
    #[test]
    fn a_visitor_finds_the_page_laid_out_as_soon_as_it_arrives() -> PlayResult {
        let visitor = Visitor::of(Desk)?;
        let add = visitor.find(&named("Add"))?;
        assert!(add.rect.width > 0.0 && add.rect.height > 0.0, "{add:?}");
        Ok(())
    }

    #[test]
    fn one_visitor_after_another_starts_at_the_beginning() -> PlayResult {
        let mut first = Visitor::of(Desk)?;
        first.click(named("Notify"))?;
        first.advance(Duration::from_secs(60))?;
        first.expect_text("Gone")?;
        drop(first);
        use_the_desk(&mut Visitor::of(Desk)?)
    }

    #[test]
    fn two_visitors_at_once_each_see_their_own_application() -> PlayResult {
        let (mut one, mut other) = (Visitor::of(Desk)?, Visitor::of(Desk)?);
        one.click(named("Add"))?;
        one.advance(Duration::from_secs(5))?;
        other.expect_text("Added 0")?;
        use_the_desk(&mut other)?;
        one.expect_text("Added 1")
    }

    #[test]
    fn the_window_opens_at_the_size_the_application_asks_for_and_takes_a_new_one() -> PlayResult {
        let application = Application::new(named_app("desk"), || {
            let mut config = AppConfig::default();
            (config.window.width, config.window.height) = (300, 200);
            (config, Desk)
        });
        let mut visitor = Visitor::of(application)?;
        assert_eq!(visitor.frame().size, Size::new(300.0, 200.0));
        visitor.resize(640.0, 480.0)?;
        assert_eq!(visitor.frame().size, Size::new(640.0, 480.0));
        assert_eq!(
            visitor.within(crate::use_surface_size),
            Size::new(640.0, 480.0)
        );
        Ok(())
    }

    #[test]
    fn what_sets_the_application_up_runs_once_and_before_its_root() -> PlayResult {
        struct Greeting;
        impl App for Greeting {
            fn root(&self) -> Box<dyn LayoutItem> {
                let locale = crate::peek_locale().map(|locale| locale.to_string());
                label(move || format!("Read in {locale:?}"))
            }
        }
        let runs = Rc::new(std::cell::Cell::new(0));
        let counted = Rc::clone(&runs);
        let mut visitor = Visitor::of(Application::new(named_app("greeting"), move || {
            counted.set(counted.get() + 1);
            crate::set_locale(crate::locale_tag!("es"));
            (AppConfig::default(), Greeting)
        }))?;
        visitor.expect_text("Read in Some(\"es\")")?;
        assert_eq!(runs.get(), 1);
        Ok(())
    }

    /// A lamp in the corner of a gray wall, red until it is pressed and green after.
    fn lamp() -> Box<dyn LayoutItem> {
        let lit = signal(false);
        let lamp = StyledContainer::new(
            LayoutStyle::new().width(40.0).height(40.0),
            move |_| RectStyle::filled(if lit.get() { GREEN } else { RED }, 0.0),
            Vec::new(),
        )
        .unwrap()
        .stop(Role::Button)
        .a11y_label(|| "Lamp")
        .on_press(move |_| lit.set(true));
        let wall = LayoutStyle::new().width(120.0).height(80.0);
        box_item(
            StyledContainer::new(wall, |_| RectStyle::filled(GRAY, 0.0), vec![box_item(lamp)])
                .unwrap(),
        )
    }

    const RED: Color = Color::rgb(1.0, 0.0, 0.0);
    const GREEN: Color = Color::rgb(0.0, 1.0, 0.0);
    const GRAY: Color = Color::rgb(0.4, 0.4, 0.4);

    #[test]
    fn a_picture_is_what_the_window_draws_and_is_written_where_it_is_asked() -> PlayResult {
        let mut visitor = Visitor::on(HeadlessPlatform::new(120, 80), Page(lamp))?;
        let before = visitor.picture()?;
        visitor.click(named("Lamp"))?;
        let after = visitor.picture()?;
        for (picture, lamp) in [(&before, [255, 0, 0]), (&after, [0, 255, 0])] {
            let drawn = tiny_skia::Pixmap::decode_png(picture.png()).unwrap();
            assert_eq!((drawn.width(), drawn.height()), (120, 80));
            let at = |x, y| {
                let pixel = drawn.pixel(x, y).expect("inside the picture");
                [pixel.red(), pixel.green(), pixel.blue()]
            };
            assert_eq!([at(1, 1), at(20, 20), at(38, 38)], [lamp; 3]);
            assert_eq!([at(42, 20), at(20, 42), at(118, 78)], [[102; 3]; 3]);
        }

        let folder = std::env::temp_dir().join(format!("telar-picture-{}", std::process::id()));
        let path = folder.join("shots").join("lamp.png");
        after.save(&path)?;
        let written = std::fs::read(&path);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(written.unwrap(), after.png());
        Ok(())
    }
}

/// A page that says who looks at it and whether it has a network.
fn status() -> Box<dyn LayoutItem> {
    label(|| {
        format!(
            "{:?}, {:?}",
            crate::use_app_attention(),
            crate::remote::use_connection()
        )
    })
}

#[test]
fn a_canvas_goes_offline_and_out_of_sight_beside_an_application_that_does_not() {
    let around = (
        crate::peek_app_attention(),
        crate::remote::peek_connection(),
    );
    let mut visitor = over_a_canvas(status);
    visitor.set_connection(Connection::Offline).unwrap();
    visitor.expect_text("Focused, Offline").unwrap();
    visitor.set_app_attention(AppAttention::Hidden).unwrap();
    visitor.expect_text("Hidden, Offline").unwrap();
    assert_eq!(
        around,
        (
            crate::peek_app_attention(),
            crate::remote::peek_connection()
        )
    );
}
