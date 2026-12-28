# Animations

How a value in telar changes over time, and where the framework refuses to let it.

The code cites this page by its section labels: `telar-transpiler/src/transition.rs` names **F5** and the
`.rsx` syntax below.

## Design

### D1. One ticker, not one per animation

Every in-flight animation advances from a single frame ticker in `motion-core`. A widget does not own a timer,
and nothing schedules a wake-up per value. What an animation costs is therefore a function of how many frames
are drawn, not of how many things are moving.

The consequence is a rule the runner must hold to: **an animation in flight need not dirty the tree.** A spring
approaching its target produces values that round to the same pixels, so a frame budget that paces off "when did
content last change" starves the animation and then never recovers. The tick clock advances every turn of the
loop for this reason.

### D2. `motion` is always on

`telar` re-exports `motion_core` with no feature gate. The transpiler emits `motion::Animated` /
`motion::tween` / `motion::spring` / `motion::Easing` paths against that re-export, so gating it would make
`transition(…)` compile or not depending on a feature the author never mentions. It is kernel functionality, not
an opt-in module.

### D3. Colors interpolate in Oklch

A fade between two colors goes through Oklch, not sRGB, so a blue-to-yellow transition does not pass through
gray. `Lerp` is implemented per type; anything that can name a midpoint can be animated.

### D4. `Timeline<T>` is progress-driven; `Keyframes<T>` is time-driven on top of it

`motion::Timeline<T: Lerp>` is a sequence of legs (`TimelineBuilder::then`/`hold`, same shape as
`Keyframes`) sampled by `sample(p)` for a progress `p ∈ [0, 1]` — `p=0` is the first step's start, `p=1`
the last step's end, and the sampling itself is the same `value_at` interpolation `Keyframes` uses per
frame. A `Timeline` owns no clock and registers with nothing: it is what something that already has a
progress value — a scroll or view range, a drag gesture, a scrubber — samples directly.

`Keyframes<T>` is a `Timeline<T>` driven by the ticker: it converts time elapsed on the clock (D8) into a
progress fraction of the sequence's total duration and samples the same machinery every frame. The two
are not a parallel pair of interpolators; `KeyframesBuilder` builds a `Timeline` internally and
`Keyframes` never re-implements `value_at`.

```rust
let tl = motion::Timeline::builder(0.0f32)
    .then(1.0, Duration::from_millis(200), motion::Easing::EaseInOut)
    .build();
tl.sample(0.5); // the value halfway through the sequence, no clock involved
```

### D5. One time scale, and reduced motion zeroes it

`motion::set_scale` is the global time scale every registered animation advances by: `1.0` is normal, values in
between are slow motion, and `0.0` makes every animation jump straight to its end. A looping `Keyframes` has no
end to jump to, so it holds instead: `Repeat::Loop` and `Repeat::PingPong` snap to the end of whichever step is
in flight (the start of it, if `PingPong` is on its way back) and go quiet there, rather than freezing an
indefinite repeat that keeps reporting itself active forever and spins the frame loop at zero scale for
nothing. That pause is not permanent: it clears the moment a tick sees a positive scale again, and playback
picks back up from exactly where it paused (re-establishing its own clock first, same as a fresh start, so the
paused gap is never integrated as elapsed time). `Repeat::Once` is unaffected — it already has an end, and
`0.0` simply jumps it there for good, same as `Animated` snapping to target.

The registry reflects this: something that is merely paused, not permanently done, stays registered through it
(`Tickable::resumable`) instead of being pruned like a settled `Animated` or a finished `Once`. `has_active()`
still reports it inactive while paused — nothing schedules frames on its account — but it is still there to
notice the scale move again, on whatever later frame happens for some other reason (an OS preference flipping
back, for instance, always forces one via `Event::SystemPreferencesChanged`).

**An indeterminate spinner is a `Repeat::Loop` too** (`telar_components::spinner`, driven by
`motion_core::Keyframes` under `Repeat::Loop`), and it gets the same pause: reduced motion holds it at rest rather than spinning it
forever off-screen-invisible-but-costly. This is a deliberate choice, not an oversight — unlike momentum, an
indeterminate spinner's motion is decorative *as motion* (its job is "work is happening," which a still ring
still says, just less insistently), so it does not opt out of the preference the way momentum (below) does.
An application that finds a frozen spinner reads as hung is free to build its own with
`Tickable::reducible() -> false`, the same escape hatch a fling and a glide use; the default stays reducible
because most spinners are decorative enough that "less motion" should mean less motion.

When the user asks for less motion (`use_reduced_motion() == Some(true)`: their system's preference, or the
app's override, see [system-preferences.md](system-preferences.md#choosing-reduced-motion)), the ticker
hands every animation a scale of `0.0` without touching the one the application set, so turning the preference
off restores it. It is read on every tick, so the change applies from the next frame: on every target that
reports the preference, and on every target for an override. Where the preference is unknown and the app sets
no override (a terminal, a headless run that did not declare it) nothing changes.

Two things are exempt:

- **Momentum.** A scroll that carries on after the finger lifts is the content following the hand, and every
  platform keeps it when motion is reduced. It answers `false` to `Tickable::reducible`. A wheel notch's easing
  is an animation and does jump.
- **An application that opts out.** `motion::follow_reduced_motion(false)` stops the ticker applying the
  preference. Use it only when the application tones its motion down itself, by reading `use_reduced_motion()`
  and choosing gentler animations; an application that simply prefers its animations is overriding the user.

The switch belongs to each runtime: a hot-reloaded library or an embedded guest reads its own copy of the preferences and
keeps its own switch.

### D6. Scroll and view timelines are progress, not time

A scroll-driven animation is a [`Timeline`](#d4-timelinet-is-progress-driven-keyframest-is-time-driven-on-top-of-it)
sampled by how far something has scrolled, so it needs no ticker, no clock and no reduced-motion scale: it moves
exactly as far as the reader scrolls, and stops when they do.

| Item | What it is |
| --- | --- |
| `scroll_progress_signal(node, range)` | A `ReadSignal<f32>`, `0.0..=1.0`: how far `node` is through `range` of its passage through the view of the scroll it sits in. `scroll_progress_signal_along` takes an `Axis`; across, a box enters at the edge a line runs toward, the left right to left. |
| `ViewRange` | `Cover` (start edge entering to end edge leaving), `Contain` (wholly in view, or filling it when taller), `Entry`, `Exit`: CSS's view-timeline ranges. `range_progress` is the arithmetic, for code that has the numbers already. |
| `ScrollViewport::progress(axis)` | The scroll timeline: how far through its whole range a scroll is, from its start: across, the side a line starts from, so right to left the right. |
| `use_scroll_viewport()` | The scroll whose content is being built, by context. A node that already exists finds its scroll with `enclosing_scroll_viewport(node)`, whatever order the tree was built in. |
| `track_view_progress:p view_range:contain` | The `.rsx` spelling on any built-in tag: the box's progress written into a signal of `f32` the author owns, like `track_rect:`. `ScrollLinked::view_progress` in Rust. |

The progress is computed from Telar's own layout and the scroll's offset, which every target keeps, so it is the
same number everywhere: the document's scroll on web-dom, a scroll area drawn at its offset on a canvas, the
desktop, Android and a terminal. Nothing here scroll-jacks: the scroll stays native and the progress follows it.

A scene is a tall track with a sticky stage, the track's `contain` progress driving what the stage shows:

<!-- rsx
[logic]
use telar::motion::{Easing, Timeline};
let palette = Timeline::builder(Color::BLACK)
    .then(Color::WHITE, std::time::Duration::from_secs(1), Easing::Linear)
    .build();
-->
```rsx
[logic]
let p = signal(0.0f32);
let tint = memo(move || palette.sample(p.get()));

[view]
col height:800 track_view_progress:p view_range:contain
    box sticky inset_top:0 fill:$tint
```

On web-dom the page's offset reaches the app with the document's `scroll` event, so the progress trails the
compositor by at most one frame. Handing a declarative timeline to the compositor (`animation-timeline`) is a
separate optimization, kept for when a measurement asks for it.

### D7. A frame clock is time that runs only while it is read

Some motion is a function of time rather than a transition toward a target: an idle sway, a shimmer, a procedural drift. `motion::FrameClock` is that clock as a primitive, driven by the same ticker as everything else (D1), so the author never restarts or stops it by hand.

```rust
let time = motion::frame_time_signal_while(move || scene_active.get());
let sway = memo(move || (time.get().as_secs_f32() * TAU / 0.9).sin() * 0.04);
```

| Question | Answer |
| --- | --- |
| Units | A `Duration` from `get()`; `millis()` and `secs()` give `f32`. |
| Zero | The moment the clock was made. It is not wall-clock time and not time since the app started. |
| What counts | Only frames in which the clock ran. Time with no reader, under reduced motion, or while the surface delivered no frames is not added, so the reading is continuous across those gaps and resumes where it stopped. |
| Hidden or stalled surface | No target delivers frames to a hidden surface (web `requestAnimationFrame` stops in a background tab, a suspended desktop or Android window gets none), and the first frame back would otherwise carry the whole absence. One frame adds at most `MAX_FRAME_STEP` (100 ms), so the clock pauses across it. |
| Who keeps it running | A reactive reader: an effect, memo or view segment that calls `get()` (or reads `read()`). The runtime knows who is subscribed, so a read that is conditional on a signal stops the clock the moment the condition is false, and a reader that is disposed releases it. `peek()` and reads outside any reactive scope are not readers. |
| Scoping | Gate the read, or use `frame_time_signal_while(f)`, which reads the clock only while `f()` is true and holds the last reading otherwise. `frame_time_signal()` ties the clock to the calling scope; `FrameClock::new()` is the handle for code that owns it. |
| Time scale | A frame's step is multiplied by `motion::scale()`, so slow motion applies. |
| Reduced motion | The ticker hands it a scale of `0.0`. It **freezes at its current reading** and stops requesting frames: the same pause a looping `Keyframes` takes, except it holds the reading where a loop snaps to the end of its step, because a clock has no end to jump to. Whatever is derived from it stays at the pose it had. When the preference clears it resumes from the same reading, without the paused gap. |

**Frames.** The clock registers with the ticker like any animation and reports itself unsettled only while it has a reader and is not paused. That is the one signal every runner already uses to keep scheduling frames (`about_to_wait` → `motion_has_active`), so there is nothing per target to implement: web `requestAnimationFrame`, the desktop and Android frame callbacks (Choreographer on Android), the terminal's tick and the headless loop all take their next frame from it, and all go to sleep when the last reader leaves. Each tick writes the signal, which re-runs only its readers and dirties the tree through the usual path.

**Headless and tests.** Nothing ticks by itself: the test moves the clock (D8) and calls `motion::tick()`, as for `Keyframes`. The first tick after a clock gains a reader only sets its origin.

**Terminal.** Frames are paced by the terminal loop's tick, so a clock reads smoothly only as fast as that loop redraws; the readings stay correct because they come from timestamps, not from counting frames.

**What is still loading.** Every box drawn with `skeleton:` and every text drawn with `shimmer:` on a surface move by one clock, the surface's, read only while one of them is loading, the theme's `loading_motion` moves it and motion is not reduced, so placeholders that started at different moments move in step: a pulse of the fill toward `loading_highlight` and of the text's ink lighter and back, or a band crossing from the side the text starts at, once each `loading_period`. Under reduced motion, or a `Still` theme, the box rests in `loading_fill` and the text in its ink, rather than frozen mid-round, and none asks for frames; see [themes](themes.md#roles).

### D8. One clock, moved only by whoever drives the thread

Animations, timers and gesture timing all read one clock per UI thread, `reactive_core`'s (`telar::clock_now`). Nothing in the runtime reads the machine: the clock stands still until its driver moves it.

The same drivers move a second clock beside it, the time of day (`telar::wall_now`), which is for what is written down to be read in another run and for what has to count a night the machine slept through: the monotonic time of some systems stands still meanwhile. It goes wherever the user sets the machine's, back included, so nothing waits or animates on it. A test, a run without a window and a page written ahead of time all start at one fixed date.

| Driver | How it moves the clock |
| --- | --- |
| A running application | Before it hands the app an event, a frame, a resume or a back gesture, the runner moves the clock to the times its platform reads (`Window::now` and `Window::wall_now`): the machine's monotonic time on the desktop, Android and the terminal, the page's on the web. It then sleeps until the deadline `about_to_wait` returns, on that same time. |
| The headless runner | Its own scripted time (`HeadlessClock`), which a run moves by one frame budget before each frame instead of sleeping, so a headless run takes no wall time and every surface of a multi-surface run reads the same time. |
| A prerender | To the fixed date first, so the page is the same whenever it is written, then one frame budget before each frame it runs to settle the page. |
| A test | `telar::testing::advance_time` (the clock, then the timers that came due), `play_motion` (the clock across one stretch of animation) and `settle_motion` (a frame at a time until every animation rests). Scheduling something and checking it at the exact moment it is due holds, since nothing else moves the clock. |
| A preview's play, or a `Visitor`, over a canvas or an application | Each step of a scripted stroke, the hold of a `long_press`, and `advance`, on the clock of the canvas or the window alone, from one due timer to the next. Every other step settles, its animations at their end, with no time passing. |
| A hot-reloaded or embedded guest | Its own copy, which the host moves to the host's time before every call that runs the guest's code; an event goes over with its stamp. |

The motion engine integrates over the thread's clock, so animating takes the time it takes on it: a timer and an animation started together see the same time pass. Each surface can run ahead of the thread by a lead of its own (`advance_surface_clock`), which the surfaces nested in it follow, for a scripted drive of one surface beside others; timers and gestures on that surface read the lead, animations do not. A stall of the machine, a slow test runner or a debugger pause moves nothing the app reads until the runner next reads its time source, and then it moves the clock once, by what passed.

An event is timed by when it happened, not when it is handled. The platform hands each event over with its time (`EventHandler::on_event`'s `at`): the page stamps it with the DOM event's `timeStamp`, and the desktop, Android, the terminal and the headless runner, whose sources carry no time of their own, with the moment they read it. While the event is handled, `telar::event_time` reads that stamp, and what times a gesture reads it: its speed (`GestureVelocity`), the count of a press in a row, a type-ahead's pause. Events a stalled page delivers in one burst therefore keep the spacing the hand gave them. The clock itself never goes backward: a stamp earlier than the clock leaves it where it stands, and timers count from the clock.

## The `.rsx` transition syntax

```
transition(<prop> <duration> [<easing> | spring(<stiffness>, <damping>)])
```

- `<duration>` is `200ms` or `0.3s`.
- `<easing>` is `linear`, `ease_in`, `ease_out`, `ease_in_out`, `cubic_bezier(a,b,c,d)`, or
  `steps(n[, position])`; it defaults to `ease_out`.
- `steps(n[, position])` holds `n` flat plateaus instead of a continuous curve, with CSS-equivalent
  `<step-position>` semantics. `position` is `jump_start`, `jump_end`, `jump_none`, or `jump_both`, and defaults to `jump_end` when omitted, as CSS
  `steps(n)` does. `jump_start` steps immediately at `p=0`; `jump_end` holds at `0` until the first interval
  completes; `jump_none` holds flat at both `p=0` and `p=1` (needs `n >= 2`); `jump_both` adds a plateau
  at each end. It compiles to `motion::Easing::Steps(n, motion::StepPosition::…)`.
- A `spring(k, c)` replaces the duration and easing entirely.
- Several properties separate with commas: `transition(opacity 200ms, fill 100ms linear)`.
- The parentheses are the value's delimiter, not decoration: they are what lets a value hold a space, so the
  attribute reads whole and sits anywhere on its line.

Each property named must have a matching value on the same element — `transition(fill 200ms)` with no `fill:`
is an error, not a no-op, because the alternative is an animation that silently animates nothing.

### F5. What can be animated, and why the line is there

**Paint** — `opacity`, `fill`, `stroke`, `color`, `backdrop_blur`.
**Transform** — `rotate`, `scale`, `scale_x`, `scale_y`, `translate_x`, `translate_y`.

**Text** — `font_variation`, the one text property allowed through: an axis animated on scroll or on hover is
what a variable display face is for. A value that changes the text's extent measures it again on each change,
which is the cost this line otherwise keeps out, paid knowingly for one text rather than for every box.

`transform_origin` is the pivot `rotate` and `scale` hold still, not something to animate: `start`, `center` (the default) or `end` along the box's writing direction, or a pair `(x y)` of those words or fractions of the box that may read state (`transform_origin:(start 0.25)`, `transform_origin:($x $y)`). A lone word pivots on the inline axis and stays at the vertical middle; `start` and `end` swap sides in right-to-left text; `translate_*` ignores the pivot. A transition on `rotate` or `scale` runs about whatever pivot the box names. The matrix carries the pivot, so DOM, canvas, GPU and software agree, and hit-testing follows what is drawn; a terminal does not transform and ignores it. The code-level form is `ui_core::box_transform_about` with a `TransformOrigin`.

Both halves are read per frame from a closure the renderer already re-runs, so animating them costs a repaint
and nothing else.

**The layout box is deliberately out.** Animating `width`/`height`/`x`/`y` would put a layout pass in every
frame of every transition — a different order of cost, and a decision that needs its own argument rather than
arriving as a side effect of this one. Anything else named in a `transition(…)` is a `compile_error!` that names
the property, because a silently-ignored animation looks exactly like a broken one.

**Out of a transition is not fixed forever.** A layout style *can* be re-resolved from reactive state:
`ui_core::style_follows` / `StyledContainer::styled_by` rebuild one under an effect, which is how the
catalog's spacing follows a live theme switch. The line is *per frame* against *per change* — a theme switch
is a handful of relayouts when the user does something, a transition is one on every frame for its whole
duration. Same machinery, two orders of cost, and only one of them belongs behind `transition(…)`. A
[breakpoint](surface-size.md#breakpoints) is the same machinery again: a `pad:$gutter` read from a followed
breakpoint re-resolves once per threshold crossed, not once per pixel of a resize.

A moving indicator does not need the layout box. `track_rect:` reads where a node was laid out on the
surface, and `translate_x` moves a sibling to it, by how far that is from where the sibling itself was laid out,
so it lands there whichever way the page reads:

```rsx
[logic]
let active = signal(Rect::new(0.0, 0.0, 0.0, 0.0));
let mark = signal(Rect::new(0.0, 0.0, 0.0, 0.0));

[view]
row
    box track_rect:active width:40 height:4
    box track_rect:mark width:40 height:4 translate_x:($active.x - $mark.x) transition(translate_x 200ms)
```

### F7. An `Animated` persists across re-renders

A `transition(…)` hoists its `Animated` into the component's setup scope, not into the view closure. The handle is
built once per component instance and survives every `view()` re-run, which is what makes a transition continue
rather than restart on each frame. `retarget` is a no-op when the target has not moved.

Two consequences worth knowing:

- **A settled `Animated` schedules no frames.** One constructed at its destination is inert — build it away from
  the goal and retarget at once.
- **The settle epsilons are absolute**, so a spring on a value whose natural scale is large (screen coordinates,
  say) needs its own tuning rather than the defaults.

### F8. A box plays its exit before it goes

`presence:` says how a box arrives and leaves as the `if`, `match` or `for` branch it is built in is shown and
taken out, and as a `shown:` on the same box shows and hides it: `presence:fade`, or an expression yielding a
`Transition`, or an `Option` of one whose `None` declares none, for a component that only sometimes plays its own. The code-level form is `StyledContainer::presence`, and `maybe_presence` for an `Option`. Every transition plays one tween, in on arrival
and back out on departure. Where the arms of a `match` stand in for one another, a panel that turns into a sheet, end
its header in `swap`, `match $form swap`: the arm that goes is taken out as the other comes in, without its exit, which
still plays when the `match` itself is taken out (`Region::swapping` in Rust):

| Transition | Besides fading |
| --- | --- |
| `Transition::fade` | nothing |
| `Transition::slide(edge, distance, tween)` | travels `distance` px in from `edge` |
| `Transition::emerge(distance, tween)` | travels `distance` px out of the target an `anchored:` box is set beside, from whichever side it was set on, so it follows a flip and the writing direction |
| `Transition::cross(side, tween)` | travels in across its own width or height from `side` of the window, its start and end read the way the box reads: a panel pinned to that side |
| `Transition::zoom(from, tween)` | grows from `from` of its size about its middle |
| `Transition::collapse(tween)` | opens its height from none, without fading, so what follows it moves along |

`.leaves_fading()` keeps the arrival and makes the box leave by fading where it stands. A box plays its transition
with every `if`, `match` or `for` around it: a page that leaves waits for the exits of what it holds.
`.by_its_own_host()` keeps it to the nearest one, so a page that comes or goes takes the box along as it stands. The theme's motion tokens
(`motion_short`, `motion_medium`, `motion_long` for durations, `motion_shift` for a distance, `motion_zoom` for a
scale) are what the components' transitions are built from, so a theme retimes them all at once. Two more decide
where a panel swiped toward its edge goes when it is let go of, as a drawer's is: `motion_swipe_share`, the share of
what was shown it has to be pulled past where it rests to be put away rather than spring back, and
`motion_swipe_speed`, the px a second that carry it on to its next snap point or away however short the pull, the
same speed that carries a scroll on to its next snap point (see [primary-scroll.md](primary-scroll.md#snap-points)). It
settles over `motion_long`, and at once under reduced motion, drawn toward its edge while it moves and laid out at
the size of the place it rests in the frame it gets there, so its footer and the end of its body stay within reach.
One more times a gesture rather than an animation: `motion_long_press`, how long a finger or a pen rests where it
pressed before the press is a long press, as a context menu is asked for by touch (`on_long_press:` and
`on_context_menu:` on a box). It is a timer on the clock (D8), outside the motion engine's time scale, so neither that scale
nor reduced motion changes it: shortened, a slow tap would open a menu.

A catalog panel that opens beside its control (a popover, a menu, a select's list) emerges out of it; on a surface
narrower than the theme's `breakpoint_narrow` it opens on a sheet instead (see [themes.md](themes.md#roles)), and
moves as a drawer below does: the sheet crosses in from the bottom edge over `motion_long` while its scrim fades in,
leaves back over it, and is put away by a swipe down past `motion_swipe_share` or flung faster than
`motion_swipe_speed`. Its scrim, as a drawer's, dims the page as far as the panel is open, lighter while a swipe
holds it on its way down. Under reduced motion it stands in place the moment it opens. A window resized across the
breakpoint while the panel is open moves it in place: the form it moves into plays its entrance, the sheet crossing
in from the bottom edge as its scrim fades in, or the panel emerging out of its control as the scrim fades out, while
the form it leaves is gone at once, so the panel is never drawn twice. Under reduced motion it stands in its new form
at once. A `dialog` told `narrow_form:DialogForm::Drawer` moves the same way between its centered card, which grows out of the middle of the window as it fades in, and its sheet, its scrim staying drawn across the move.

<!-- rsx
[logic]
let open = signal(false);
-->
```rsx
if $open
    overlay
        col fill:#00000080 presence:fade
            text "Saved"
```

A branch taken out is kept until every box in it that declared a presence, at any depth, has played its exit;
a branch with none goes at once, as before. An overlay or a fixed layer is the exception: the boxes drawn on it are
waited on only by the branch that shows and hides the layer, so a row taken out of a list goes at once even while
the hint over one of its buttons is still showing, and the hint goes with it. Meanwhile a branch kept is drawn and
nothing else:

- It takes no pointer and Tab passes over it, and a reader no longer hears it.
- An overlay in it releases its barrier, its modal layer and its place on the dismiss stack at once, and gives
  the keyboard back to where it was before it opened, so focus returns while the exit is still playing.
- Shown again mid-exit, the same branch turns back from where it had got to, with its state, its focus and its
  barrier restored; it is never built a second time beside itself.

A box hidden by its own `shown:` is kept in flow the same way, drawn and inert, until it has played its exit, and
plays its entrance as it is shown again; one hidden from the start plays it the first time it is shown. A windowed
list's rows play theirs only as their items come into the list or are taken out of it: rows scrolled into or out of
the window come and go at once.

An overlay is drawn apart from where it is declared, above every layer and transform around it, so `presence:`
goes on the boxes it holds (a scrim, a panel) rather than on `overlay`. A branch built as its host is first
built does not play its entrance; one shown later does.

`on_arrived:` on a box with a `presence:` runs once its entrance has played to the end, and again each time it is shown and arrives anew; an entrance cut short by its exit runs nothing, and a box that arrives without playing one, built with its host or under reduced motion, runs it at once. A dialog's and a drawer's `on_opened` is the `on_arrived:` of their panel, once an opening for a dialog that moves between its centered card and its sheet. A box with no `presence:` has no entrance to finish, so `on_arrived:` without one is refused.

Reduced motion, or a time scale of zero, plays both halves at once: an exit then takes the branch out in the
same frame, exactly as if no presence had been declared.

A collapsing box is the one transition that moves layout: what it holds is laid out whole and the box takes its
share of that height, so the page is laid out again on every frame it plays, as [F5](#f5-what-can-be-animated-and-why-the-line-is-there)
warns, and only while it plays.

## Still open

- **Declarative keyframes.** Today a multi-stage animation is the Rust API; there is no `.rsx` spelling, and how
  it would compose with the existing single-property `transition(…)` is unresolved.
- **A changed `PushLayer` forces a full software repaint**, so an animated layer costs more on the CPU backend
  than the same animation without one.
