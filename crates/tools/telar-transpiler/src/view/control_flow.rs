//! Control-flow emitters: `if`/`for`/`match` blocks and the branch-into-children helper.

use std::fmt::Write;

use telar_parser::{ForBlock, IfBlock, MatchBlock, StyleClass, Value, ViewNode, VirtualClause};

use super::interp::Interpolated;
use super::signals::{
    Hoisted, RECLONE, ScopedSnippet, pattern_idents, read_as_text, scoped_snippets,
    substitute_reads,
};
use super::{ChildEmit, ChildMode, ViewGen, expr_marker};

impl ViewGen<'_> {
    pub(super) fn with_bindings<R>(
        &mut self,
        names: Vec<String>,
        emit: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let added = names.len();
        self.loop_variables.extend(names);
        let result = emit(self);
        self.loop_variables
            .truncate(self.loop_variables.len() - added);
        result
    }

    pub(super) fn with_loop_bindings<R>(
        &mut self,
        names: Vec<String>,
        emit: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let added = names.len();
        self.loop_bound.extend(names.iter().cloned());
        self.loop_depth += 1;
        let result = self.with_bindings(names, emit);
        self.loop_depth -= 1;
        self.loop_bound.truncate(self.loop_bound.len() - added);
        result
    }

    /// A region of the view that holds one branch at a time, whose shape the run picks: its source is worked out once, and if that read no state the branch is built in place, its children spliced into the parent as those of a plain `if`, `match` or `for` are; if it read state the same build becomes what a region builds again whenever the source answers another branch.
    fn emit_region(&mut self, region: RegionParts<'_>) -> ChildEmit {
        if self.in_markup() {
            return self.emit_markup_region(region);
        }
        let pad = self.indent_str();
        let (sink, slots) = self
            .child_sinks
            .last()
            .and_then(|sink| sink.vec())
            .unwrap_or(("__slots", true));
        let branches = match region.written {
            Region::Branch | Region::Repeat => "branches",
            Region::Swap => "swapped_branches",
        };
        let opener = match (slots, self.host_axis().call()) {
            (true, _) => format!("::telar::__markup::{branches}("),
            (false, Ok(axis)) => {
                format!("::telar::__markup::boxed_{branches}(LayoutStyle::new().{axis}(), ")
            }
            (false, Err(why)) => {
                format!("::telar::__markup::boxed_{branches}(compile_error!({why:?}), ")
            }
        };
        let branches = self.branches_expr(region, &opener);
        ChildEmit::Dynamic {
            code: format!("{pad}{sink}.extend({branches});"),
        }
    }

    /// A root `if`: the root is the chosen branch's element when the condition read no state, as a plain root `if` returns it, and a column rebuilding it when it did.
    pub(super) fn emit_root_if(&mut self, block: &IfBlock) -> String {
        let pad = self.indent_str();
        let branches = self.with_child_sink(ChildMode::Slots, |g| {
            g.in_reactive(|g| {
                let region = g.if_region(block);
                g.branches_expr(region, "::telar::__markup::branches(")
            })
        });
        format!("{pad}::telar::__markup::branch_cell(LayoutStyle::new().flex_column(), {branches})")
    }

    /// The expression answering a region's children: `opener`, a call, handed the region's source and its build, inside a block opening with what they share where there is anything.
    fn branches_expr(&mut self, region: RegionParts<'_>, opener: &str) -> String {
        let RegionParts {
            prelude,
            source,
            snippets,
            held,
            body,
            ..
        } = region;
        let pad = self.indent_str();
        let mut built = String::new();
        let _ = writeln!(
            built,
            "{pad}    move |{held}| -> Result<Vec<ChildSlot>, LayoutError> {{ {RECLONE}"
        );
        self.indent += 2;
        let ipad = self.indent_str();
        let _ = writeln!(built, "{ipad}let mut __slots: Vec<ChildSlot> = Vec::new();");
        self.with_child_sink(ChildMode::Slots, |g| g.emit_region_body(body, &mut built));
        let _ = writeln!(built);
        let _ = writeln!(built, "{ipad}Ok(__slots)");
        self.indent -= 2;
        let _ = write!(built, "{pad}    }}");
        let build = self.owning_rerun(&snippets, built, &format!("{pad}    "));
        let call = format!("{opener}\n{source},\n{},\n{pad})?", build.closure);
        match prelude.is_empty() && build.clones.is_empty() {
            true => call,
            false => format!("{{\n{prelude}{}{pad}    {call}\n{pad}}}", build.clones),
        }
    }

    /// The closure working out which branch a region holds and what that branch reads, cloning in afresh for each run what `snippets` name.
    fn region_source(&self, snippets: &[ScopedSnippet], closure: String) -> String {
        let pad = format!("{}    ", self.indent_str());
        self.owning_rerun(snippets, format!("{pad}{closure}"), &pad)
            .into_block(&pad)
    }

    /// A region inside a prop's content written as markup: `::telar::__markup::MarkupFlow::branch(__m, source, body)` for an `if` or a `match`, `::telar::__markup::MarkupFlow::repeat(__m, source, body)` for a `for`, `body` writing what the region holds into the sink it is handed as it reads at each run, so the prop's type decides what it builds, when it builds it again, and what may stand in a branch.
    fn emit_markup_region(&mut self, region: RegionParts<'_>) -> ChildEmit {
        let RegionParts {
            prelude,
            source,
            snippets,
            held,
            written,
            body,
        } = region;
        let pad = self.indent_str();
        let parameters = match written {
            Region::Branch | Region::Swap => format!("__m, {held}"),
            Region::Repeat => "__m".to_string(),
        };
        let mut built = String::new();
        let _ = writeln!(built, "{pad}    move |{parameters}| {{ {RECLONE}");
        self.indent += 2;
        let ipad = self.indent_str();
        self.emit_region_body(body, &mut built);
        let _ = writeln!(built);
        let _ = writeln!(built, "{ipad}Ok(())");
        self.indent -= 2;
        let _ = write!(built, "{pad}    }}");
        let build = self.owning_rerun(&snippets, built, &format!("{pad}    "));
        let method = written.method();
        let call = format!(
            "{pad}::telar::__markup::MarkupFlow::{method}(\n{pad}    __m,\n{source},\n{},\n{pad})?;",
            build.closure
        );
        let code = match prelude.is_empty() && build.clones.is_empty() {
            true => call,
            false => format!("{pad}{{\n{prelude}{}{call}\n{pad}}}", build.clones),
        };
        ChildEmit::Dynamic { code }
    }

    fn emit_region_body(&mut self, body: RegionBody<'_>, code: &mut String) {
        match body {
            RegionBody::If(block) => self.emit_plain_if(block, code),
            RegionBody::Match(block) => self.emit_plain_match(block, code),
            RegionBody::For(block) => self.emit_plain_for(block, code),
            RegionBody::Held(held) => self.emit_held_arms(&held, code),
        }
    }

    /// What a region's source answers for a branch rebuilt by what `which` works out and holding nothing of what it read, as the sink it is written into takes it.
    fn unheld(&self, which: &str, written: Region) -> String {
        match (self.in_markup(), written) {
            (true, Region::Repeat) => which.to_string(),
            _ => format!("({which}, ())"),
        }
    }

    /// The region of what is built as a whole again whenever anything `read` evaluates changes, since what it bound may have: `node`, written into the sink in scope by `body`.
    fn rerun_region<'a>(
        &self,
        node: ViewNode,
        raw: &str,
        read: &str,
        written: Region,
        body: RegionBody<'a>,
    ) -> RegionParts<'a> {
        let read = substitute_reads(read, self.theme_access);
        // A borrow moves nothing, so only an `if let` reading its bindings by value needs its own copies.
        let reclone = if read.starts_with("&(") { "" } else { RECLONE };
        let answer = self.unheld("__runs.get()", written);
        let source = self.region_source(
            &[ScopedSnippet::unscoped(raw)],
            format!(
                "{{ let __runs = ::std::cell::Cell::new(0u64); move || {{ {reclone}let _ = {read}; __runs.set(__runs.get() + 1); {answer} }} }}"
            ),
        );
        RegionParts {
            prelude: String::new(),
            source,
            snippets: scoped_snippets(std::slice::from_ref(&node), &[], self.classes),
            held: "_",
            written,
            body,
        }
    }

    /// The region a view `if` is: one branch per side its condition takes, or, where it binds from a reading, one that goes on following what it binds.
    fn if_region<'a>(&mut self, block: &'a IfBlock) -> RegionParts<'a> {
        let condition = block.condition.trim();
        let Some(bound) = crate::rust::condition_bindings(condition) else {
            let read = substitute_reads(condition, self.theme_access);
            let answer = self.unheld(&read, Region::Branch);
            let source = self.region_source(
                &[ScopedSnippet::unscoped(condition)],
                format!("move || {answer}"),
            );
            return RegionParts {
                prelude: String::new(),
                source,
                snippets: scoped_snippets(&[ViewNode::IfBlock(block.clone())], &[], self.classes),
                held: "_",
                written: Region::Branch,
                body: RegionBody::If(block),
            };
        };
        if !condition.contains('$') {
            return self.rerun_region(
                ViewNode::IfBlock(block.clone()),
                condition,
                &format!("if {condition} {{ true }} else {{ false }}"),
                Region::Branch,
                RegionBody::If(block),
            );
        }
        let arms = vec![
            HeldArm::new(bound, &block.then_branch, self.classes),
            HeldArm::new(
                Vec::new(),
                block.else_branch.as_deref().unwrap_or_default(),
                self.classes,
            ),
        ];
        let held = HeldArms::new(self.next_arms_name(), arms);
        let read = substitute_reads(condition, self.theme_access);
        let source = self.region_source(
            &[ScopedSnippet::unscoped(condition)],
            format!(
                "move || {{ {RECLONE}if {read} {{ {} }} else {{ {} }} }}",
                held.answer(0, None),
                held.answer(1, None)
            ),
        );
        self.held_region(held, source, Region::Branch)
    }

    /// A name of its own for the enum telling the arms of a region apart.
    fn next_arms_name(&mut self) -> String {
        self.next_variable_name("arms").replace("__node_", "__Arms")
    }

    /// The region of the arms `held` names, whose `source` answers the one that matches with what it binds.
    fn held_region<'a>(
        &self,
        held: HeldArms<'a>,
        source: String,
        written: Region,
    ) -> RegionParts<'a> {
        let pad = self.indent_str();
        RegionParts {
            prelude: format!("{pad}    {}\n", held.declaration()),
            source,
            snippets: held
                .arms
                .iter()
                .flat_map(|arm| scoped_snippets(arm.body, &arm.bound, self.classes))
                .collect(),
            held: "__held",
            written,
            body: RegionBody::Held(held),
        }
    }

    /// The arm `__held` names, as it stands when the region is built, each name it binds a reading of what the arm holds now.
    fn emit_held_arms(&mut self, held: &HeldArms<'_>, code: &mut String) {
        let pad = self.indent_str();
        let _ = writeln!(code, "{pad}match __held.peek() {{");
        for (at, arm) in held.arms.iter().enumerate() {
            let _ = writeln!(code, "{pad}    {}(_) => {{", held.variant(at));
            self.indent += 2;
            let ipad = self.indent_str();
            for (place, name) in arm.held.iter().enumerate() {
                let _ = writeln!(code, "{ipad}{}", held.reading(at, place, name));
            }
            self.with_bindings(arm.bound.clone(), |g| {
                g.emit_branch_into_children(arm.body, code)
            });
            self.indent -= 2;
            let _ = writeln!(code, "{pad}    }}");
        }
        let _ = write!(code, "{pad}}}");
    }

    /// `if`/`else` as a plain branch, built once where it stands into the sink in scope.
    fn emit_plain_if(&mut self, block: &IfBlock, code: &mut String) {
        let pad = self.indent_str();
        let cond = block.condition.trim();
        let marker = expr_marker(block.condition_start, cond.len());
        let read = match cond.contains('$') {
            true => substitute_reads(cond, self.theme_access),
            false => format!("{marker}{cond}"),
        };
        let _ = writeln!(code, "{pad}if {read} {{");
        self.indent += 1;
        let bound = crate::rust::condition_bindings(cond).unwrap_or_default();
        self.with_bindings(bound, |g| {
            g.emit_branch_into_children(&block.then_branch, code)
        });
        self.indent -= 1;
        if let Some(else_branch) = &block.else_branch {
            let _ = writeln!(code, "{pad}}} else {{");
            self.indent += 1;
            self.emit_branch_into_children(else_branch, code);
            self.indent -= 1;
        }
        let _ = write!(code, "{pad}}}");
    }

    /// `match <expr> [as <name>] [key <expr>] [swap]`. A `$` in the scrutinee makes it a reactive match, whose arm stays while it is the one that matches; without one it is a region rebuilt whenever what the scrutinee read changes.
    pub(super) fn emit_match(&mut self, block: &MatchBlock) -> ChildEmit {
        self.in_reactive(|g| {
            let region = match block.scrutinee.contains('$') {
                true => g.held_match_region(block),
                false => {
                    let scrutinee = block.scrutinee.trim();
                    g.rerun_region(
                        ViewNode::MatchBlock(block.clone()),
                        scrutinee,
                        &format!("&({scrutinee})"),
                        Region::of(block),
                        RegionBody::Match(block),
                    )
                }
            };
            g.emit_region(region)
        })
    }

    /// `match` as a plain choice of arm, built once where it stands into the sink in scope.
    fn emit_plain_match(&mut self, block: &MatchBlock, code: &mut String) {
        let pad = self.indent_str();
        let scrutinee = block.scrutinee.trim();
        let marker = expr_marker(block.scrutinee_start, scrutinee.len());
        let _ = writeln!(code, "{pad}match {marker}{scrutinee} {{");
        for arm in &block.arms {
            self.indent += 1;
            let apad = self.indent_str();
            let amarker = expr_marker(arm.pattern_start, arm.pattern.len());
            let _ = writeln!(code, "{apad}{amarker}{} => {{", arm.pattern);
            self.indent += 1;
            let bound = crate::rust::arm_bindings(&arm.pattern).unwrap_or_default();
            self.with_bindings(bound, |g| g.emit_branch_into_children(&arm.body, code));
            self.indent -= 1;
            let _ = writeln!(code, "{apad}}}");
            self.indent -= 1;
        }
        let _ = write!(code, "{pad}}}");
    }

    /// The region a reactive `match $expr` is: what tells one build from another is which arm matches, its guard included, so an arm that goes on matching keeps what it holds while the names it binds follow the value. A `key` also builds the arm again as what it reads of the value changes.
    fn held_match_region<'a>(&mut self, block: &'a MatchBlock) -> RegionParts<'a> {
        let scrutinee = block.scrutinee.trim();
        let key = block
            .key_expr
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty());
        let arms = block
            .arms
            .iter()
            .map(|arm| {
                let bound = crate::rust::arm_bindings(&arm.pattern).unwrap_or_default();
                HeldArm::new(bound, &arm.body, self.classes)
            })
            .collect();
        let held = HeldArms::new(self.next_arms_name(), arms);
        let pad = self.indent_str();
        let mut matched = String::new();
        for (at, arm) in block.arms.iter().enumerate() {
            let pattern = match arm.pattern.contains('$') {
                true => substitute_reads(&arm.pattern, self.theme_access),
                false => format!(
                    "{}{}",
                    expr_marker(arm.pattern_start, arm.pattern.len()),
                    arm.pattern
                ),
            };
            let _ = writeln!(
                matched,
                "{pad}        {pattern} => {},",
                held.answer(at, key)
            );
        }
        let read = substitute_reads(scrutinee, self.theme_access);
        let closure = match key {
            None => format!("move || match {read} {{\n{matched}{pad}    }}"),
            Some(key) => {
                let binding = block.binding.as_deref().unwrap_or("__value");
                let key = substitute_reads(key, self.theme_access);
                format!(
                    "move || match {read} {{ __value => {{ let __key = {{ let {binding} = &__value; {key} }}; match __value {{\n{matched}{pad}    }} }} }}"
                )
            }
        };
        let mut snippets = vec![ScopedSnippet::unscoped(scrutinee)];
        snippets.extend(key.map(|key| {
            ScopedSnippet::within(key, &block.binding.iter().cloned().collect::<Vec<_>>())
        }));
        snippets.extend(block.arms.iter().zip(&held.arms).filter_map(|(arm, held)| {
            let (_, guard) = arm.pattern.split_once(" if ")?;
            Some(ScopedSnippet::within(guard, &held.bound))
        }));
        let source = self.region_source(&snippets, closure);
        self.held_region(held, source, Region::of(block))
    }

    pub(super) fn emit_if(&mut self, block: &IfBlock) -> ChildEmit {
        self.in_reactive(|g| {
            let region = g.if_region(block);
            g.emit_region(region)
        })
    }

    /// A `for`: a loop over a reading (`$items`), or over any value with a `key`, reconciles its rows one by one; a loop over anything else without one is built as a whole, again whenever what it read changes.
    pub(super) fn emit_for(&mut self, block: &ForBlock) -> ChildEmit {
        let reading = block.iterable.trim_start().starts_with('$');
        let reconciled = reading || block.key_expr.is_some();
        let pad = self.indent_str();
        if reconciled && let Some(clause) = &block.virtual_clause {
            let refused = match &block.gap_expr {
                Some(_) => format!("{pad}compile_error!({VIRTUAL_GAP:?});\n"),
                None => String::new(),
            };
            return self
                .emit_virtual_for(block, clause, reading)
                .map_code(|code| format!("{refused}{code}"));
        }
        let mut refused = String::new();
        let in_runs = self.in_runs();
        // Each clause names something only a reconciled list, or only a reading, has. Dropping them in silence read as "my key is being honored" right up until a row went wrong.
        for (clause, why) in [
            (
                block
                    .gap_expr
                    .as_ref()
                    .filter(|_| !reconciled)
                    .map(|_| "gap"),
                "a `gap:` on a `for` spaces *reconciled* rows, which a loop over a reading (`$items`) or with a `key` has — put the gap on the enclosing container instead",
            ),
            (
                block
                    .gap_expr
                    .as_ref()
                    .filter(|_| reconciled && in_runs)
                    .map(|_| "gap"),
                "the runs of a paragraph follow one another as words do — write what stands between them, a space or a comma, in the runs themselves",
            ),
            (
                block.virtual_clause.as_ref().map(|_| "virtual"),
                "`virtual` builds only the rows a viewport shows as it scrolls, out of a reading (`$items`) or a loop with a `key`, whose rows it can tell apart as they come and go",
            ),
        ] {
            if let Some(name) = clause {
                let message = format!("`for … {name}` has no effect here: {why}");
                let _ = writeln!(refused, "{pad}compile_error!({message:?});");
            }
        }
        if reconciled {
            return self
                .emit_reactive_for(block, reading)
                .map_code(|code| format!("{refused}{code}"));
        }
        let iterable = block.iterable.trim();
        self.in_reactive(|g| {
            let region = g.rerun_region(
                ViewNode::ForBlock(block.clone()),
                iterable,
                &format!("&({iterable})"),
                Region::Repeat,
                RegionBody::For(block),
            );
            g.emit_region(region)
        })
        .map_code(|code| format!("{refused}{code}"))
    }

    /// `for` as a construction loop, built once where it stands into the sink in scope.
    fn emit_plain_for(&mut self, block: &ForBlock, code: &mut String) {
        let pad = self.indent_str();
        let iterable = block.iterable.trim();
        let iterated = self
            .by_value(iterable, iterable.to_string())
            .unwrap_or_else(|| iterable.to_string());
        let _ = writeln!(code, "{pad}for {} in {iterated} {{", block.pattern.trim());
        self.indent += 1;
        // Loop variables are often borrowed, but widget closures need `'static` captures, so bind owned copies.
        let body_pad = self.indent_str();
        let idents = pattern_idents(&block.pattern);
        for ident in &idents {
            let _ = writeln!(code, "{body_pad}let {ident} = {ident}.to_owned();");
        }
        self.with_loop_bindings(idents, |g| g.emit_branch_into_children(&block.body, code));
        self.indent -= 1;
        let _ = write!(code, "{pad}}}");
    }

    /// A reconciled `for x in $items [key <expr>] [gap:N]`, or `for x in items key <expr>` over a value that is not a reading, whose items are worked out again whenever what it reads changes. Inside a slot host it is a transparent fragment: its items reconcile into the host's node as real siblings, flowing in its flex direction (a `for` in a `row` is horizontal), with `gap:` as a per-item margin. Elsewhere it is a boxed `ReactiveList` owning its own container node, whose items run the way the host's do.
    ///
    /// A row stays while its key is there, or, without a `key`, while its place is, and each name of the pattern binds a reading of the item the row now has, which the body reads as `$x`.
    fn emit_reactive_for(&mut self, block: &ForBlock, reading: bool) -> ChildEmit {
        let pad = self.indent_str();
        let iterable = block.iterable.trim();
        let pattern = block.pattern.trim();
        let key_expr = row_key(block);
        let gap_expr = block
            .gap_expr
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let source = self.owning(
            &[iterable],
            &format!(
                "move || {}",
                loop_items(iterable, reading, self.theme_access)
            ),
        );
        let gap = gap_expr.map(|gap| format!("({gap}) as f32"));
        if self.in_markup() {
            let gap = gap.unwrap_or_else(|| "0.0".to_string());
            return self.emit_markup_each(block, &source, key_expr, &gap, &pad);
        }
        let boxed = !self.in_slot_host();
        let var = self.next_variable_name("node");
        let ctor = match (boxed, key_expr.is_some()) {
            (false, true) => "fragment",
            (false, false) => "fragment_positional",
            (true, true) => "ReactiveList::new",
            (true, false) => "ReactiveList::positional",
        };
        let row = self.emit_item_closure(block, "", &pad);

        let mut call = String::new();
        let _ = writeln!(call, "{ctor}(");
        if boxed {
            let axis = match self.host_axis().call() {
                Ok(axis) => format!("LayoutStyle::new().{axis}()"),
                Err(why) => format!("compile_error!({why:?})"),
            };
            let gap = gap
                .as_ref()
                .map_or_else(String::new, |gap| format!(".gap({gap})"));
            let _ = writeln!(call, "{pad}    {axis}{gap},");
        }
        let _ = writeln!(call, "{pad}    {source},");
        if let Some(key_expr) = key_expr {
            let _ = writeln!(call, "{pad}    |{pattern}| {key_expr},");
        }
        let _ = writeln!(call, "{},", row.closure);
        match boxed {
            true => {
                let _ = write!(call, "{pad})?");
            }
            false => {
                let gap = gap.unwrap_or_else(|| "0.0".to_string());
                let _ = write!(call, "{pad}    {gap},\n{pad})");
            }
        }
        let code = row.bound_to(&var, call, &pad);
        match boxed {
            true => ChildEmit::Simple { name: var, code },
            false => ChildEmit::Fragment { name: var, code },
        }
    }

    /// A reactive `for` inside a prop's content written as markup: `::telar::__markup::MarkupEach::each(__m, source, key, row, gap)`, or `::telar::__markup::MarkupPositional::each_positional(__m, source, row, gap)` without a `key`, each row writing what it holds into the sink it is handed, so the prop's type decides what a row builds.
    fn emit_markup_each(
        &mut self,
        block: &ForBlock,
        source: &str,
        key_expr: Option<&str>,
        gap: &str,
        pad: &str,
    ) -> ChildEmit {
        let pattern = block.pattern.trim();
        let row = self.emit_markup_row(block, pad);
        let closure = &row.closure;
        let call = match key_expr {
            Some(key_expr) => format!(
                "{pad}::telar::__markup::MarkupEach::each(\n{pad}    __m,\n{pad}    {source},\n{pad}    |{pattern}| {key_expr},\n{closure},\n{pad}    {gap},\n{pad})?;"
            ),
            None => format!(
                "{pad}::telar::__markup::MarkupPositional::each_positional(\n{pad}    __m,\n{pad}    {source},\n{closure},\n{pad}    {gap},\n{pad})?;"
            ),
        };
        ChildEmit::Dynamic {
            code: row.around(call, pad),
        }
    }

    /// The `move |__m, item| { … }` closure a loop inside markup hands its sink, writing what a row holds into the sink it is handed, with the clones it takes apart for a block around the loop's call.
    fn emit_markup_row(&mut self, block: &ForBlock, pad: &str) -> Hoisted {
        let item = RowItem::of(block, self.classes);
        let mut row = String::new();
        let _ = writeln!(row, "{pad}    move |__m, {}| {{", item.parameter);
        self.indent += 2;
        let ipad = self.indent_str();
        item.write_readings(&mut row, &ipad);
        let snippets = scoped_snippets(&block.body, &item.bound, self.classes);
        self.with_loop_bindings(item.bound, |g| {
            g.in_reactive(|g| g.emit_branch_into_children(&block.body, &mut row))
        });
        let _ = writeln!(row, "{ipad}Ok(())");
        self.indent -= 2;
        let _ = write!(row, "{pad}    }}");
        self.owning_hoisted(&snippets, row, &format!("{pad}    "))
    }

    /// The `move |item| -> Result<…>` row closure a reactive `for` hands its list constructor, its item after `leading` parameters, with the clones its body reads apart for a block around the constructor.
    ///
    /// The body is walked with this loop's own names already bound: those are made inside the closure, so a `$rect` under `for (m, rect) in $chips` names one of them and cloning it above the closure would name a binding that does not exist there.
    fn emit_item_closure(&mut self, block: &ForBlock, leading: &str, pad: &str) -> Hoisted {
        let item = RowItem::of(block, self.classes);
        let mut body = String::new();
        let _ = writeln!(
            body,
            "{pad}    move |{leading}{}| -> Result<Box<dyn LayoutItem>, LayoutError> {{",
            item.parameter
        );
        self.indent += 2;
        let ipad = self.indent_str();
        item.write_readings(&mut body, &ipad);
        let snippets = scoped_snippets(&block.body, &item.bound, self.classes);
        let cell = self.with_loop_bindings(item.bound, |g| {
            g.in_reactive(|g| g.emit_content_cell(&block.body, &mut body))
        });
        let _ = writeln!(body, "{ipad}Ok(box_item({cell}))");
        self.indent -= 2;
        let _ = write!(body, "{pad}    }}");
        self.owning_hoisted(&snippets, body, &format!("{pad}    "))
    }

    /// A `virtual` loop: only the rows the enclosing scroll shows get built, instead of every row up front. Inside a prop's content written as markup it is handed to the sink as how it is windowed and what builds a row, through `virtual_loop`, or `virtual_loop_positional` without a `key`, so the prop's type windows its rows itself and a sink whose holder windows them its own way does not implement `MarkupVirtual`. A loop beside anything else in its content says so, and a holder that windows one loop as all it holds refuses it.
    ///
    /// Elsewhere it is always boxed — a `VirtualList` owns the container its rows scroll inside, so it cannot be a transparent fragment. It stands over a `VirtualRows` made here, `fixed` for `row_height:` and `measured` for `estimated_height:`, which `rows:handle` also stores in a signal for the view to `reveal` with. Without a `key` it is `VirtualList::positional`, whose rows are known by their place.
    fn emit_virtual_for(
        &mut self,
        block: &ForBlock,
        clause: &VirtualClause,
        reading: bool,
    ) -> ChildEmit {
        let pad = self.indent_str();
        let iterable = block.iterable.trim();
        let source = self.owning(
            &[iterable],
            &format!(
                "move || {}",
                loop_items(iterable, reading, self.theme_access)
            ),
        );
        let key_expr = row_key(block);
        let window = self.virtual_window(block, clause, reading, &pad);
        if self.in_markup() {
            return self.emit_markup_virtual(block, &source, key_expr, window, &pad);
        }
        let Window {
            code,
            rows,
            overscan,
        } = match window {
            Ok(window) => window,
            Err(unwindowed) => {
                return ChildEmit::Dynamic {
                    code: format!("{pad}compile_error!({:?});", unwindowed.message()),
                };
            }
        };
        let pattern = block.pattern.trim();
        let var = self.next_variable_name("node");

        let row = self.emit_item_closure(block, "_, ", &pad);
        let list = match key_expr {
            Some(_) => "VirtualList::new",
            None => "VirtualList::positional",
        };

        let mut call = String::new();
        let _ = writeln!(call, "{list}(");
        let _ = writeln!(call, "{pad}    LayoutStyle::new().flex_column(),");
        let _ = writeln!(call, "{pad}    {rows},");
        let _ = writeln!(call, "{pad}    {overscan},");
        let _ = writeln!(call, "{pad}    {source},");
        if let Some(key_expr) = key_expr {
            let _ = writeln!(call, "{pad}    |{pattern}| {key_expr},");
        }
        let _ = writeln!(call, "{},", row.closure);
        let _ = write!(call, "{pad})?");
        let code = format!("{code}{}", row.bound_to(&var, call, &pad));
        ChildEmit::Simple { name: var, code }
    }

    /// How `block`, a `virtual` loop, is windowed in the enclosing scroll by its `clause`, with the code that has to run first, or why it cannot be windowed.
    fn virtual_window(
        &mut self,
        block: &ForBlock,
        clause: &VirtualClause,
        reading: bool,
        pad: &str,
    ) -> Result<Window, Unwindowed> {
        let Some(viewport) = self.scroll_viewport.clone() else {
            return Err(Unwindowed::NoScroll);
        };
        let (made, height) = match (&clause.row_height, &clause.estimated_height) {
            (Some(row_height), _) => ("fixed", row_height),
            (None, Some(estimate)) => ("measured", estimate),
            (None, None) => return Err(Unwindowed::NoHeight),
        };
        let rows = self.next_variable_name("rows");
        let mut code = String::new();
        let _ = writeln!(
            code,
            "{pad}let {rows} = VirtualRows::{made}({viewport}.clone(), ({height}) as f32);"
        );
        if let Some(handle) = &clause.rows {
            let _ = writeln!(code, "{pad}{handle}.set(Some({rows}.clone()));");
        }
        if let Some(words) = &clause.copies {
            let copied = self.copied_rows(block, words, reading);
            let _ = writeln!(code, "{pad}{rows}.copies({copied});");
        }
        let overscan = clause.overscan.as_ref().map_or_else(
            || format!("({height}) as f32 * 2.0"),
            |px| format!("({px}) as f32"),
        );
        Ok(Window {
            code,
            rows,
            overscan,
        })
    }

    /// The closure pairing the key of each row of `block`, or its place without a `key`, with `words`, what the row copies, read over the item as the `key` is. A row whose words are `None` copies nothing.
    fn copied_rows(&self, block: &ForBlock, words: &Value, reading: bool) -> String {
        let iterable = block.iterable.trim();
        let pattern = block.pattern.trim();
        let items = loop_items(iterable, reading, self.theme_access);
        let (numbered, bound, key) = match row_key(block) {
            Some(key) => ("", pattern.to_string(), key),
            None => (".enumerate()", format!("(__at, {pattern})"), "__at"),
        };
        let row = |read: &str| format!("({key}, ::std::string::ToString::to_string(&({read})))");
        let said = match words {
            Value::Quoted(quoted) => {
                let read = match self.interpolation(quoted, None, false) {
                    Interpolated::Literal(literal) => format!("{literal:?}"),
                    Interpolated::Formatted { format, .. } => format,
                };
                format!("map(|{bound}| {})", row(&read))
            }
            words => {
                let words = words.text().trim();
                let words = super::redundant_parens(words).unwrap_or(words);
                format!(
                    "filter_map(|{bound}| ::telar::__markup::Handed(::std::clone::Clone::clone(&({}))).declared().map(|__words| {}))",
                    substitute_reads(words, self.theme_access),
                    row("__words")
                )
            }
        };
        let closure =
            format!("move || ({items}).iter(){numbered}.{said}.collect::<::std::vec::Vec<_>>()");
        let shadowed = pattern_idents(pattern);
        let held = read_as_text(words);
        let held = held.iter().map(|read| (read.as_str(), &*shadowed));
        let read: Vec<(&str, &[String])> = [(iterable, &[][..])].into_iter().chain(held).collect();
        self.owning_scoped(&read, &closure)
    }

    /// A `virtual` loop inside a prop's content written as markup, handed to the sink through `virtual_loop` with its window, where it stands, and the row its body describes. A loop outside any `scroll` is handed `Unscrolled` in its window's place and one beside anything else `LoopBeside`, both asked of the row type the sink writes rows into, so a sink that takes no `virtual` loop at all gives its own refusal alone, the one its author needs there. A loop with no height is still handed to the sink, with the refusal where the window would be.
    fn emit_markup_virtual(
        &mut self,
        block: &ForBlock,
        source: &str,
        key_expr: Option<&str>,
        window: Result<Window, Unwindowed>,
        pad: &str,
    ) -> ChildEmit {
        let (prelude, window) = match window {
            Ok(Window {
                code,
                rows,
                overscan,
            }) => (
                code,
                format!("RowWindow {{ rows: {rows}.clone(), overscan: {overscan} }}"),
            ),
            Err(Unwindowed::NoScroll) => {
                (String::new(), "::telar::__markup::Unscrolled".to_string())
            }
            Err(unwindowed) => (
                String::new(),
                format!("::core::compile_error!({:?})", unwindowed.message()),
            ),
        };
        let pattern = block.pattern.trim();
        let row = self.emit_markup_row(block, pad);
        let closure = &row.closure;
        let placement = match self.sole_markup_loop {
            Some(sole) if std::ptr::eq(sole, block) => "::telar::__markup::LoopAlone",
            _ => "::telar::__markup::LoopBeside",
        };
        let head = format!(
            "{pad}    {window},\n{pad}    {placement},\n{pad}    __m,\n{pad}    {source},\n"
        );
        let call = match key_expr {
            Some(key_expr) => format!(
                "{pad}::telar::__markup::virtual_loop(\n{head}{pad}    |{pattern}| {key_expr},\n{closure},\n{pad})?;"
            ),
            None => format!(
                "{pad}::telar::__markup::virtual_loop_positional(\n{head}{closure},\n{pad})?;"
            ),
        };
        ChildEmit::Dynamic {
            code: format!("{prelude}{}", row.around(call, pad)),
        }
    }

    /// Emits `body` as one content item. A single plain widget is returned bare so its parent (not an injected `flex_column`, which would trap it at content size on the main axis) decides how it fills; otherwise the children are grouped in a flex-column cell. Loop variables must already be in scope.
    pub(super) fn emit_content_cell(&mut self, body: &[ViewNode], code: &mut String) -> String {
        let pad = self.indent_str();
        let mode = Self::child_mode(body);
        let emits: Vec<ChildEmit> =
            self.with_child_sink(mode, |g| body.iter().map(|n| g.emit_node(n)).collect());
        // A comment and a `let` build nothing, so neither turns a lone widget into a cell around it.
        let mut widgets = body
            .iter()
            .zip(&emits)
            .filter(|(node, _)| !matches!(node, ViewNode::Comment(_) | ViewNode::LetStmt(_)))
            .map(|(_, emit)| emit);
        if let (Some(ChildEmit::Simple { name, .. }), None) = (widgets.next(), widgets.next()) {
            for emit in &emits {
                if let ChildEmit::Simple { code: line, .. } | ChildEmit::Dynamic { code: line } =
                    emit
                {
                    let _ = writeln!(code, "{line}");
                }
            }
            return name.clone();
        }
        let expr = self.emit_children_collection(code, &emits, &pad, mode);
        let ctor = if mode == ChildMode::Slots {
            "from_slots"
        } else {
            "new"
        };
        // Follows the host's axis, or a branch with several children inside a `row` would stack and overflow it.
        match self.host_axis().call() {
            Ok(axis) => format!("Container::{ctor}(LayoutStyle::new().{axis}(), {expr})?"),
            Err(why) => format!("compile_error!({why:?})"),
        }
    }

    /// Emits a control-flow branch's nodes, pushing each into the child accumulator in scope (its shape — `box_item` vs `ChildSlot::stat` — chosen by the current sink). A nested reactive fragment pushes as a `ChildSlot::Dynamic`.
    pub(super) fn emit_branch_into_children(&mut self, nodes: &[ViewNode], code: &mut String) {
        for node in nodes {
            let emit = self.emit_node(node);
            self.push_emitted(emit, code);
        }
    }

    /// Writes what one node emitted into `code`, pushed into the child accumulator in scope.
    pub(super) fn push_emitted(&self, emit: ChildEmit, code: &mut String) {
        let pad = self.indent_str();
        match emit {
            ChildEmit::Simple { name, code: c } => {
                let _ = writeln!(code, "{c}");
                self.push_static_child(code, &pad, &name);
            }
            ChildEmit::Fragment { name, code: c } => {
                let _ = writeln!(code, "{c}");
                self.push_fragment_child(code, &pad, &name);
            }
            ChildEmit::Dynamic { code: c } => {
                let _ = writeln!(code, "{c}");
            }
        }
    }
}

/// What a reconciled loop over `iterable` reads on each run: the reading itself, or the items of any other value, cloned.
fn loop_items(iterable: &str, reading: bool, theme_access: super::ThemeAccess) -> String {
    let read = substitute_reads(iterable, theme_access);
    match reading {
        true => read,
        false => format!(
            "::std::iter::IntoIterator::into_iter(::std::clone::Clone::clone(&({read}))).collect::<::std::vec::Vec<_>>()"
        ),
    }
}

/// A reactive or `virtual` loop's `key` expression, `None` for a keyless loop.
fn row_key(block: &ForBlock) -> Option<&str> {
    block
        .key_expr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// What the closure building a row of a reconciled loop takes of its item, and what it makes of it.
struct RowItem {
    /// The parameter the item's signal is handed as: the loop's own name, or `__item` for a pattern that takes the item apart.
    parameter: String,
    /// Every name the loop binds.
    bound: Vec<String>,
    /// The statement binding each name of a pattern the body uses to a reading of the part it names.
    readings: Vec<String>,
}

impl RowItem {
    fn of(block: &ForBlock, classes: &[StyleClass]) -> Self {
        let pattern = block.pattern.trim();
        if pattern == "_" || telar_project::is_plain_identifier(pattern) {
            return Self {
                parameter: pattern.to_string(),
                bound: pattern_idents(pattern),
                readings: Vec::new(),
            };
        }
        let bound = crate::rust::arm_bindings(pattern).unwrap_or_else(|| pattern_idents(pattern));
        let readings: Vec<String> = used_in(&bound, &block.body, classes)
            .into_iter()
            .map(|name| {
                format!(
                    "let {name} = ::telar::memo(move || __item.with(|__value| {{ #[allow(unused_variables)] let {pattern} = __value; {name}.to_owned() }}));"
                )
            })
            .collect();
        let parameter = match readings.is_empty() {
            true => "_",
            false => "__item",
        };
        Self {
            parameter: parameter.to_string(),
            bound,
            readings,
        }
    }

    fn write_readings(&self, code: &mut String, pad: &str) {
        for reading in &self.readings {
            let _ = writeln!(code, "{pad}{reading}");
        }
    }
}

/// Which of `names` the source of `body` mentions.
fn used_in(names: &[String], body: &[ViewNode], classes: &[StyleClass]) -> Vec<String> {
    let snippets = scoped_snippets(body, &[], classes);
    names
        .iter()
        .filter(|name| snippets.iter().any(|snippet| snippet.names(name)))
        .cloned()
        .collect()
}

/// A region holding one branch at a time, as the code it is made of.
struct RegionParts<'a> {
    /// What the source and the build both name, on lines of its own.
    prelude: String,
    /// The closure answering which branch stands now, and what it holds.
    source: String,
    /// What the build reads, for the clones it takes.
    snippets: Vec<ScopedSnippet>,
    /// What the build calls the signal of what its branch holds.
    held: &'static str,
    written: Region,
    body: RegionBody<'a>,
}

/// What a region builds, once each time it is built.
enum RegionBody<'a> {
    If(&'a IfBlock),
    Match(&'a MatchBlock),
    For(&'a ForBlock),
    Held(HeldArms<'a>),
}

/// One arm of a `match` or side of an `if let` over a reading.
struct HeldArm<'a> {
    /// Every name its pattern binds.
    bound: Vec<String>,
    /// Those its body uses, which it holds.
    held: Vec<String>,
    body: &'a [ViewNode],
}

impl<'a> HeldArm<'a> {
    fn new(bound: Vec<String>, body: &'a [ViewNode], classes: &[StyleClass]) -> Self {
        Self {
            held: used_in(&bound, body, classes),
            bound,
            body,
        }
    }
}

/// The arms of a region over a reading, told apart by an enum of its own: a variant per arm, each holding what the arm's body uses of what its pattern binds.
struct HeldArms<'a> {
    name: String,
    arms: Vec<HeldArm<'a>>,
}

impl<'a> HeldArms<'a> {
    fn new(name: String, arms: Vec<HeldArm<'a>>) -> Self {
        Self { name, arms }
    }

    /// The enum, generic over what each arm holds, whose types the code names nowhere.
    fn declaration(&self) -> String {
        let list = |item: fn(usize) -> String| -> String {
            (0..self.arms.len())
                .map(item)
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "#[derive(Clone, PartialEq)] enum {}<{}> {{ {} }}",
            self.name,
            list(|at| format!("H{at}")),
            list(|at| format!("Arm{at}(H{at})"))
        )
    }

    fn variant(&self, at: usize) -> String {
        format!("{}::Arm{at}", self.name)
    }

    /// What the source answers where the arm `at` matches: which arm it is, with `__key` where the `match` has a key, and an owned copy of each name it holds.
    fn answer(&self, at: usize, key: Option<&str>) -> String {
        let which = match key {
            Some(_) => format!("({at}usize, __key)"),
            None => format!("{at}usize"),
        };
        let names: String = self.arms[at]
            .held
            .iter()
            .map(|name| format!("{name}.to_owned(),"))
            .collect();
        format!("({which}, {}(({names})))", self.variant(at))
    }

    /// The statement binding `name`, the `place`th the arm `at` holds, to a reading of it.
    fn reading(&self, at: usize, place: usize, name: &str) -> String {
        let other = match self.arms.len() {
            1 => "",
            _ => ", _ => ::core::unreachable!(\"an arm follows its own value alone\")",
        };
        format!(
            "let {name} = ::telar::memo(move || __held.with(|__arm| match __arm {{ {}(__names) => ::core::clone::Clone::clone(&__names.{place}){other} }}));",
            self.variant(at)
        )
    }
}

/// What a region is to the sink of markup content it is written in.
#[derive(Clone, Copy)]
pub(super) enum Region {
    /// An `if` or a `match`: what it holds shifts the place of what follows it as the branch taken does.
    Branch,
    /// A `match … swap`: a branch taken out at once as another is taken.
    Swap,
    /// A `for` without a `key`.
    Repeat,
}

impl Region {
    fn of(block: &MatchBlock) -> Self {
        match block.swap {
            true => Self::Swap,
            false => Self::Branch,
        }
    }

    fn method(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Swap => "swapped",
            Self::Repeat => "repeat",
        }
    }
}

/// Why a `virtual` loop has no `gap:`.
const VIRTUAL_GAP: &str = "`for … gap:` has nothing to space in a `virtual` loop: its rows are found by their heights alone, so give the room between them to the row itself, as its padding";

/// A `virtual` loop's window, as the expressions its list or its sink is handed, with the code that makes its handle, run before them.
struct Window {
    code: String,
    rows: String,
    overscan: String,
}

/// Why a `virtual` loop has no window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unwindowed {
    NoScroll,
    NoHeight,
}

impl Unwindowed {
    fn message(self) -> &'static str {
        match self {
            Self::NoScroll => {
                "a `virtual` loop needs an enclosing `scroll`: it builds only the rows that viewport shows, and outside one there is no viewport to ask"
            }
            Self::NoHeight => "a `virtual` loop needs `row_height:` or `estimated_height:`",
        }
    }
}
