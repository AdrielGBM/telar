//! The pages of the Reactivity area.

use crate::core::contents::{Page, concepts};

pub const SIGNALS: Page = Page {
    intro: "A signal is reactive state and a memo is a value derived from it. Only what reads one is updated when it changes: there is no virtual tree and no diffing.",
    concepts: concepts![
        reactivity/signals/signal_and_memos(SignalAndMemosProps) "A signal and its memos" =>
            "signal(0) holds the count; memo(move || count.get() * 2) derives from it and recomputes only when it changes. {$count} reads one inside a string, and get, set, update and peek work on the handle.";
        reactivity/signals/reactive_property(ReactivePropertyProps) "A reactive property" =>
            "Any attribute can read a signal or a memo: opacity:$level restyles the bar in place whenever the level changes.";
        reactivity/signals/read_through_a_function(ReadThroughAFunctionProps) "Reads through a function" =>
            "A loop and a match that call a plain function reading a signal follow it too: what a view reads is tracked wherever it is read, with no $ to say so.";
    ],
};

pub const CONDITIONS: Page = Page {
    intro: "if, match and lazy choose what a view builds: once, when nothing they read can change, or again whenever a signal they read does.",
    concepts: concepts![
        reactivity/conditions/if_else(IfElseProps) "if and else" =>
            "if $show swaps its branch when the signal flips: the nodes of the old branch are disposed and the new ones built.";
        reactivity/conditions/matching_once(MatchingOnceProps) "match, decided once" =>
            "A match whose scrutinee reads no $ is an ordinary Rust match: its arm is chosen when the view is built.";
        reactivity/conditions/matching_state(MatchingStateProps) "match on state" =>
            "match $slot changes arm as the signal does. While the same arm goes on matching, its guard included, it stays with what was ticked in it, and n is a reading of what the slot holds now, read as $n. An if let does the same.";
        reactivity/conditions/deferred_subtree(DeferredSubtreeProps) "A subtree built when first shown" =>
            "lazy when:$open builds its subtree the first time it is shown and only shows and hides it afterwards, so a note typed into it is still there after closing and opening it again.";
    ],
};

pub const LISTS: Page = Page {
    intro: "for over a signal is a reactive list: as the vector changes, its rows are reconciled rather than rebuilt.",
    concepts: concepts![
        reactivity/lists/keyed_rows(KeyedRowsProps) "Rows by key" =>
            "for todo in $todos key todo.id keeps each row with its item, moved or dropped by its key as the vector changes. todo is a reading of the item, read as $todo.label, so a todo changed in place changes in its own row.";
        reactivity/lists/edited_in_place(EditedInPlaceProps) "A value edited under its key" =>
            "for (id, name) in $pairs key *id: a new name under the same id is shown by the row already there, its tick kept, in a box, a virtual list, a menu, a list, a table and a reorder zone.";
        reactivity/lists/rows_by_place(RowsByPlaceProps) "Rows by place" =>
            "Without a key each row stays at its index and follows the item now there: todo is the row's item signal, read as $todo.label.";
    ],
};

pub const VIRTUAL_LISTS: Page = Page {
    intro: "A for loop marked virtual builds only the rows its scroll shows, so a list of thousands costs what a screenful does.",
    concepts: concepts![
        reactivity/virtual_lists/estimated_rows(EstimatedRowsProps) "Rows of different heights" =>
            "estimated_height lets rows differ: rows not built yet stand at the estimate, built ones are measured, and the first row on screen holds still while estimates are corrected.";
        reactivity/virtual_lists/revealing_rows(RevealingRowsProps) "Bringing a row into view" =>
            "rows:rows hands the loop's VirtualRows to a signal, whose go_to(&key, align, margin) brings any row where it is asked in the view, built or not; overscan builds that much past each edge.";
        reactivity/virtual_lists/fixed_rows(FixedRowsProps) "Rows of one height" =>
            "row_height says every row is the same height, so the rows on screen are found by division. Without a key each row follows the note now at its index. copies says what each row copies, so a selection runs on through the rows scrolled away.";
    ],
};

pub const BUILT_AGAIN: Page = Page {
    intro: "A component is built once, and what reads state decides again what it holds as the state changes. These show what stays then, with what was ticked in it, and what is built afresh.",
    concepts: concepts![
        reactivity/built_again/read_once(ReadOnceProps) "A value read once" =>
            "let first = count.get() is worked out as the component is built, and never again. {$count} in a text is read each time the count changes.";
        reactivity/built_again/branch_kept(BranchKeptProps) "A branch that stays" =>
            "if $layers > 0 keeps the branch it built, tick and all, while its answer is the same, and builds it afresh once it is taken again.";
        reactivity/built_again/branch_hidden(BranchHiddenProps) "Hidden rather than taken out" =>
            "shown:$open hides a box and keeps all it holds, where an if would take it out.";
        reactivity/built_again/arm_by_key(ArmByKeyProps) "An arm by key" =>
            "match $layer as layer key layer.id follows the layer while its id is the same, and builds the arm again for another one.";
        reactivity/built_again/rows_told_apart(RowsToldApartProps) "Rows told apart" =>
            "By key a row goes with its item, by place it follows whatever item is now there, and a loop over a value a function worked out builds every row again.";
    ],
};

pub const TIMING: Page = Page {
    intro: "What happens many times in a row and should be acted on few: a pace says which of the calls run, and a delayed signal follows a value only once it has held.",
    concepts: concepts![
        reactivity/timing/saves_itself(SavesItselfProps) "Once the calls stop" =>
            "Pace::debounce waits for the typing to rest, at_most writes meanwhile if it never does, and AtDisposal::Run writes what is left as the page goes. is_pending shows that a value waits and flush runs it now.";
        reactivity/timing/steady_updates(SteadyUpdatesProps) "At a steady rate" =>
            "Pace::throttle runs the first call at once and then the latest every half second while the thumb moves, so the last value is always sent.";
        reactivity/timing/late_followers(LateFollowersProps) "A value that has held" =>
            "delayed asks each value how long it must hold before it is taken: 300 ms for what is typed, none for an empty search.";
    ],
};
