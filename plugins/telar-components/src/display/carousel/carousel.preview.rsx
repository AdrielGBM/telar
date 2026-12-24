[logic]
use crate::CarouselArrows;
use crate::strings;
use std::time::Duration;
use telar::preview::by_role;
use telar::{Axis, ControlSize, Key, NamedKey, Role, SnapAlign};

const PLACES: [&str; 5] = ["Harbor", "Orchard", "Quarry", "Meadow", "Lighthouse"];

fn slide(at: usize) -> String {
    format!("{} of {}", at + 1, PLACES.len())
}

[previews "Display/Carousel" layout:centered]
A row of slides shown a few at a time, with Previous and Next under them and an optional row of dots, one to each position. A finger, a mouse dragging the slides, a touchpad and the wheel slide them along and come to rest at a position; it loops round past the ends when asked, fades in place of sliding, and plays on its own with a button that stops it. A reader hears a carousel named by its label, each slide in view as "2 of 5", and each move the person makes; the slides out of view are out of Tab's reach and unheard.

[preview "Default" values(size:ControlSize::Regular) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
carousel label:"Carousel" size:size per_view:1 gap:0.0 orientation:Axis::Horizontal align:SnapAlign::Start free:false contain:true loops:false dots:false arrows:CarouselArrows::Beside fade:false auto_height:false on_change:(|_| {}) width:360
    carousel_item
        col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
            text "Carousel"
    carousel_item
        col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
            text "Orchard"
    carousel_item
        col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
            text "Quarry"

[play]
let [next, previous] = [strings::NEXT, strings::PREVIOUS]
    .map(|key| by_role(Role::Button).named(canvas.within(|| strings::text(key))));
let [first, second, third] = ["1", "2", "3"].map(|position| {
    by_role(Role::NamedGroup).named(canvas.within(|| {
        strings::text_with(strings::ONE_OF, &[("position", position), ("count", "3")])
    }))
});
let (forward, back) = canvas.line_arrows();
canvas.expect(by_role(Role::Section).named("Carousel"))?;
canvas.expect(first.clone())?;
canvas.expect_absent(second.clone())?;
canvas.expect_disabled(previous.clone(), true)?;
canvas.click(next.clone())?;
canvas.expect(second.clone())?;
canvas.expect_absent(first.clone())?;
canvas.expect_action("on_change", 1)?;
canvas.click(next.clone())?;
canvas.expect(third.clone())?;
canvas.expect_disabled(next, true)?;
canvas.click(previous)?;
canvas.expect(second.clone())?;
canvas.press(Key::Named(back))?;
canvas.expect(first)?;
canvas.press(Key::Named(forward))?;
canvas.expect(second)?;
canvas.expect_accessible()?;

[preview "Several in view" tags:[stateful] matrix:themes]
carousel label:"Places" per_view:3 step:1 gap:12.0 width:520
    for place in PLACES
        carousel_item
            col height:120 pad:12 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
canvas.expect(by_role(Role::NamedGroup).named("3 of 5"))?;
canvas.expect_absent(by_role(Role::NamedGroup).named("4 of 5"))?;
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect(by_role(Role::NamedGroup).named("4 of 5"))?;
canvas.expect_absent(by_role(Role::NamedGroup).named("1 of 5"))?;

[preview "Gap" matrix:themes]
carousel label:"Places" per_view:2 gap:24.0 align:SnapAlign::Center contain:false width:520
    for place in PLACES
        carousel_item
            col height:120 pad:12 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[preview "Vertical" tags:[stateful] matrix:themes]
carousel label:"Places" orientation:Axis::Vertical per_view:2 gap:8.0 dots width:320 height:320
    for place in PLACES
        carousel_item
            col grow:1 pad:12 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect(by_role(Role::NamedGroup).named("3 of 5"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect(by_role(Role::NamedGroup).named("5 of 5"))?;

[preview "Wrapping" tags:[stateful] matrix:themes]
carousel label:"Places" loops dots width:360
    for place in PLACES
        carousel_item
            col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
let previous = by_role(Role::Button).named("Previous");
canvas.expect_disabled(previous.clone(), false)?;
canvas.click(previous)?;
canvas.expect(by_role(Role::NamedGroup).named("5 of 5"))?;
canvas.expect_current(by_role(Role::Button).named("Go to slide 5"), true)?;
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect(by_role(Role::NamedGroup).named("1 of 5"))?;
let toward_end = if canvas.direction().is_rtl() {
    120.0
} else {
    -120.0
};
canvas.fling(by_role(Role::NamedGroup).named("1 of 5"), toward_end, 0.0)?;
canvas.expect(by_role(Role::NamedGroup).named("2 of 5"))?;

[preview "The dots" tags:[stateful] matrix:themes]
carousel label:"Places" dots width:360
    for place in PLACES
        carousel_item
            col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
canvas.click(by_role(Role::Button).named("Go to slide 4"))?;
canvas.expect(by_role(Role::NamedGroup).named("4 of 5"))?;
canvas.expect_current(by_role(Role::Button).named("Go to slide 4"), true)?;
canvas.expect_current(by_role(Role::Button).named("Go to slide 1"), false)?;

[preview "Arrows over the slides" tags:[stateful] matrix:themes]
carousel label:"Places" arrows:CarouselArrows::Over dots width:360
    for place in PLACES
        carousel_item
            col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
let (forward, _) = canvas.line_arrows();
canvas.expect_disabled(by_role(Role::Button).named("Previous"), true)?;
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect(by_role(Role::NamedGroup).named("2 of 5"))?;
canvas.press(Key::Named(forward))?;
canvas.expect(by_role(Role::NamedGroup).named("3 of 5"))?;
canvas.expect_accessible()?;

[preview "Arrows hidden" tags:[stateful] matrix:themes]
carousel label:"Places" arrows:CarouselArrows::Hidden dots width:360
    for place in PLACES
        carousel_item
            col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
canvas.expect_absent(by_role(Role::Button).named("Next"))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Go to slide 1"))?;
let (forward, _) = canvas.line_arrows();
canvas.press(Key::Named(forward))?;
canvas.expect(by_role(Role::NamedGroup).named("2 of 5"))?;
canvas.click(by_role(Role::Button).named("Go to slide 4"))?;
canvas.expect(by_role(Role::NamedGroup).named("4 of 5"))?;
canvas.expect_accessible()?;

[preview "Held from outside" values(at:signal(2usize), count:signal(0usize)) tags:[stateful] matrix:themes]
col gap:12 width:360
    carousel label:"Places" value:at track_count:count
        for place in PLACES
            carousel_item
                col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                    text "{place}"
    row gap:8 align:center
        button label:"First" variant:outline on_press:(move |_| at.set(0))
        button label:"Last" variant:outline on_press:(move |_| at.set(count.get().saturating_sub(1)))
        text "Showing {slide(at.get())}"

[play]
canvas.expect(by_role(Role::NamedGroup).named("3 of 5"))?;
canvas.click(by_role(Role::Button).named("Last"))?;
canvas.expect(by_role(Role::NamedGroup).named("5 of 5"))?;
canvas.expect_text("Showing 5 of 5")?;
canvas.click(by_role(Role::Button).named("Previous"))?;
canvas.expect_text("Showing 4 of 5")?;

[preview "Autoplay" tags:[stateful] matrix:themes]
carousel label:"Places" autoplay:(Duration::from_secs(4)) dots loops width:360
    for place in PLACES
        carousel_item
            col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
canvas.expect(by_role(Role::Button).named("Pause"))?;
canvas.advance(Duration::from_secs(4))?;
canvas.expect(by_role(Role::NamedGroup).named("2 of 5"))?;
canvas.click(by_role(Role::Button).named("Pause"))?;
canvas.expect(by_role(Role::Button).named("Play"))?;
canvas.let_go();
canvas.advance(Duration::from_secs(8))?;
canvas.expect(by_role(Role::NamedGroup).named("2 of 5"))?;

[preview "Fade" tags:[stateful] matrix:themes]
carousel label:"Places" fade auto_height dots width:360
    carousel_item
        col height:120 pad:16 radius:8 fill:$theme.surface_alt justify:end
            text "Harbor"
    carousel_item
        col height:200 pad:16 radius:8 fill:$theme.surface_alt justify:end
            text "Orchard, a taller slide"
    carousel_item
        col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
            text "Quarry"

[play]
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect(by_role(Role::NamedGroup).named("2 of 3"))?;
canvas.expect_absent(by_role(Role::NamedGroup).named("1 of 3"))?;

[preview "A narrow surface" viewport:320x480 tags:[stateful] matrix:themes]
carousel label:"Places" per_view:3 narrow_per_view:1 gap:12.0 dots width:100%
    for place in PLACES
        carousel_item
            col height:160 pad:16 radius:8 fill:$theme.surface_alt justify:end
                text "{place}"

[play]
canvas.expect(by_role(Role::NamedGroup).named("1 of 5"))?;
canvas.expect_absent(by_role(Role::NamedGroup).named("2 of 5"))?;
canvas.expect(by_role(Role::Button).named("Go to slide 5"))?;
