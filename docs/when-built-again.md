# When something is built again

A component is built once. Its `[logic]` runs from top to bottom, its `[view]` builds the boxes it writes, and
neither runs again while the component stands. What changes afterwards is what reads state: a text that reads a
signal draws its new value, and an `if`, a `match` or a `for` that reads one decides again what it holds. This
page is about that decision: what stays, with what was typed, ticked and scrolled in it, and what is made afresh.

Every example here is a page of the sandbox, under *Reactivity / Built again*, to press.

## A value read once stays what it was

```rsx
[logic]
let count = signal(1);
let first = count.get();

[view]
col gap:8
    button label:"Count up" on_press:(|_| count.update(|n| *n += 1))
    text "Read once: {first}"
    text "Followed: {$count}"
```

Each press makes the last line grow, and the second goes on saying 1. `first` was worked out as the component was
built, and nothing works it out again: `count.get()` in a `let` asks for the value now and forgets the signal. The
text asks each time it is drawn, because the reading is written in it.

A value several places need, worked out from state, is a `memo`: `let doubled = memo(move || count.get() * 2);`,
read as `{$doubled}`. To take a value once on purpose where a view would follow it, say so with `untrack(…)`.

What decides is what an expression reads when it runs, not whether a `$` is written in it. A plain function that
reads a signal is followed just the same: `opacity:(faded(level))` follows `level` if `faded` reads it.

## An `if` stays while its answer does

```rsx
[logic]
let layers = signal(0);

[view]
col gap:8
    row gap:8
        button label:"Add a layer" on_press:(|_| layers.update(|n| *n += 1))
        button label:"Remove them" variant:outline on_press:(|_| layers.set(0))
    if $layers > 0
        let locked = signal(false)
        checkbox selected:locked label:"Lock the layers"
        text "Layers: {$layers}"
```

Tick the box and add another layer: the tick stays. `$layers > 0` was read again, its answer was still yes, and
the branch it had built was left as it stood, only the text in it drawing the new number. Remove the layers and the
answer is no: the branch is taken out, and what it held goes with it. Adding one builds it afresh, unticked.

A branch is a place to declare state that belongs to what it shows, as `locked` is here. It is the wrong place for
state that has to outlive it: declare that in `[logic]`, or hide the box instead of taking it out.

```rsx
[logic]
let open = signal(true);

[view]
col gap:8
    switch selected:open label:"Show the inspector"
    col shown:$open
        let locked = signal(false)
        checkbox selected:locked label:"Lock the layer"
```

A box with `shown:` is built with the component and only leaves the layout while it is hidden, so what it holds is
there when it comes back. `lazy when:$open` is the same, but for one thing: what it holds is not built until the
first time it is shown, which is what a panel that is costly and seldom opened wants.

## A `match` stays while the same arm matches

A `match $value` keeps the arm it built while that arm goes on matching, its guard included, and each name the
pattern binds is a reading of what the value holds now: `Slot::Filled(n)` is written once and drawn with `{$n}` for
every number. `if let Some(user) = $user` is the same, with one arm.

That is wrong where the value is another thing under the same pattern: a form that edits the selected layer, and
is handed another layer, would keep what was typed for the first. A `key` says what tells one from another:

```rsx
[logic]
#[derive(Clone, PartialEq)]
struct Layer {
    id: u32,
    name: &'static str,
}

let layer = signal(Layer {
    id: 1,
    name: "Logo",
});

[view]
col gap:8
    row gap:8
        button label:"Rename" on_press:(|_| layer.update(|layer| layer.name = "Mark"))
        button label:"Next layer" variant:outline on_press:(|_| layer.set(Layer { id: 2, name: "Frame" }))
    match $layer as layer key layer.id
        shown
            let locked = signal(false)
            checkbox selected:locked label:(format!("Lock {}", $shown.name))
```

Renaming the layer changes its label and leaves the tick. Another layer has another `id`, so the arm is built
again, unticked.

## A row stays with its key, or with its place

```rsx
[logic]
let layers = signal(vec!["Logo", "Frame", "Button"]);

fn listed(layers: RwSignal<Vec<&'static str>>) -> Vec<&'static str> {
    layers.get()
}

[view]
col gap:12
    button label:"Remove the first" on_press:(|_| layers.update(|layers| { layers.remove(0); }))
    row gap:24
        col gap:4 role:group a11y_label:"By key"
            for layer in $layers key *layer
                let locked = signal(false)
                checkbox selected:locked label:(format!("{} by key", $layer))
        col gap:4 role:group a11y_label:"By place"
            for layer in $layers
                let locked = signal(false)
                checkbox selected:locked label:(format!("{} by place", $layer))
        col gap:4 role:group a11y_label:"All at once"
            for layer in listed(layers)
                let locked = signal(false)
                checkbox selected:locked label:(format!("{layer} all at once"))
```

Tick "Frame" in the three columns and remove the first layer:

- **By key**, the tick stays on "Frame". Its row was moved with it, and only the row of "Logo" was taken out. A
  value that changed under a key it already had is followed by the row that stands, which reads it as `$layer`.
- **By place**, the tick is now on "Button". Without a `key` a row belongs to its position: the second row still
  stands, and what it reads is the second item, which is another. Nothing was moved, and the last row was taken out.
  That is what a list whose items hold nothing of their own wants, and what loses a person's work in one whose do.
- **All at once**, no tick is left. `listed(layers)` is a value a function works out, not a reading, so there is no
  item for a row to follow: every row is built again each time what it read changes. A `key` is enough to make it a
  list as the first is: `for layer in listed(layers) key *layer`.

A `key` that is the row's index is a row by place, written longer.

## What a `match` or a `let` without a `$` does

`match listed(layers).len()` follows the layers as well, but its value is worked out by a function, so its arms bind
plain values rather than readings: the arm is built again each time what the function read changes, even where the
same arm matches. The same goes for `if let Some(layer) = first(layers)`. Written over a reading, `match $layers.len()`,
the arm stays.

## Where what they hold stands

None of the three is a box. What one holds stands in the box written around it, in the place it is written, and so
does what it holds through another, however deep: a `scroll grow:1` in a condition of a condition takes the room the
column around both has left, and the column's `gap:` stands between every two boxes the rows of a loop write, two of
one row included. To keep what a row holds together, write it in a box: a `col gap:2` under the `for`.

## In short

| Written | Built again | Stays |
| --- | --- | --- |
| `[logic]`, a `let` | never | with the component |
| `if $open` | when its answer changes | while its answer is the same |
| `shown:$open` | never | hidden and shown as it is |
| `lazy when:$open` | never, and not before it is first shown | hidden and shown as it is |
| `match $value`, `if let … = $value` | when another arm matches | while the same arm matches |
| `match $value as value key value.id` | when another arm matches or the key changes | while neither does |
| `match worked_out()`, `if let … = worked_out()` | when anything it read changes | |
| `for item in $items key item.id` | a key that was not there | a key that still is, wherever it moved |
| `for item in $items` | a place that was not there | a place that still is, following its item |
| `for item in worked_out()` | every row, when anything it read changes | |
