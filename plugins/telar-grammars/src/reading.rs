//! How a line is read by a syntax: the rule that matches first wins, colors what it matched and opens or closes contexts.

use std::rc::Rc;

use telar_components::TokenKind;

use crate::ink::Ink;
use crate::syntax::{
    Act, Budget, Context, ContextId, Hidden, Library, Rule, RuleId, Spent, Syntax,
};

/// How many rules may follow one another without moving on in a line before it is moved on: some that replace a context by another go round for ever.
const LONGEST_STAND: usize = 256;

/// How deep contexts open inside one another before a rule that opens one more is passed over.
const DEEPEST: usize = 100;

/// What reading a line leaves for the next one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct State {
    open: Vec<Level>,
    /// From which of the open contexts on the rules set for all that is inside count, the last in force.
    ruled_from: Vec<usize>,
    scopes: Scopes,
    is_started: bool,
}

/// An open context.
#[derive(Clone, Debug, PartialEq)]
struct Level {
    context: ContextId,
    /// The contexts whose rules are tried first in it and in all that is open inside.
    rules_all: Vec<ContextId>,
    /// What the groups of the match that opened it held.
    held: Option<Rc<[Option<Box<str>>]>>,
}

/// The kinds of the scopes open, each read over the one before, so the last is the kind of the text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Scopes {
    kinds: Vec<TokenKind>,
    hidden: Vec<Vec<TokenKind>>,
}

impl Scopes {
    fn kind(&self) -> TokenKind {
        self.kinds.last().copied().unwrap_or_default()
    }

    fn open(&mut self, ink: Ink) {
        self.kinds.push(ink.over(self.kind()));
    }

    fn close(&mut self, count: usize) {
        self.kinds.truncate(self.kinds.len().saturating_sub(count));
    }

    fn hide(&mut self, hidden: Hidden) {
        let kept = match hidden {
            Hidden::All => 0,
            Hidden::Last(count) => self.kinds.len().saturating_sub(count),
        };
        self.hidden.push(self.kinds.split_off(kept));
    }

    fn show(&mut self) {
        self.kinds.extend(self.hidden.pop().unwrap_or_default());
    }
}

/// The bytes a group of a match covers.
type Group = Option<(usize, usize)>;

/// A rule that matched, and where: the whole match, then its groups where they are needed.
struct Found {
    rule: Rc<Rule>,
    groups: Rc<[Group]>,
    is_from_all: bool,
    /// Whether it would undo what the match before did without moving on, which would go on forever.
    loops: bool,
}

impl Found {
    fn start(&self) -> usize {
        self.groups[0].map_or(0, |(start, _)| start)
    }

    fn end(&self) -> usize {
        self.groups[0].map_or(0, |(_, end)| end)
    }
}

/// What was found of a rule in the line being read: nothing from here to its end, or the match nearest.
#[derive(Clone)]
enum Known {
    Nothing,
    At(Rc<[Group]>),
}

impl State {
    pub(crate) fn start(syntax: &'static Syntax, library: &mut Library) -> Self {
        Self {
            open: vec![Level {
                context: library.start_of(syntax),
                rules_all: Vec::new(),
                held: None,
            }],
            ruled_from: Vec::new(),
            scopes: Scopes::default(),
            is_started: false,
        }
    }

    /// Reads `line`, its line break with it, telling `out` where each kind of text ends. A line that needs more built than `budget` allows leaves this state in the middle of it.
    pub(crate) fn read(
        &mut self,
        line: &str,
        library: &mut Library,
        budget: &mut Budget,
        out: &mut impl FnMut(usize, TokenKind),
    ) -> Result<(), Spent> {
        let mut reading = LineReading {
            line,
            at: 0,
            told: 0,
            opened_in_place: None,
            known: Vec::new(),
            state: self,
            library,
            budget,
            out,
        };
        reading.run()
    }
}

struct LineReading<'a, F> {
    line: &'a str,
    at: usize,
    told: usize,
    /// Where a context was opened by a match of no length, and how many were open then.
    opened_in_place: Option<(usize, usize)>,
    known: Vec<Option<Known>>,
    state: &'a mut State,
    library: &'a mut Library,
    budget: &'a mut Budget,
    out: &'a mut F,
}

impl<F: FnMut(usize, TokenKind)> LineReading<'_, F> {
    fn run(&mut self) -> Result<(), Spent> {
        if !self.state.is_started {
            self.state.is_started = true;
            let context = self.library.context(self.innermost());
            if let Some(ink) = context.within.first() {
                self.state.scopes.open(*ink);
            }
        }
        let mut stood = 0;
        while let Some(found) = self.first_match()? {
            stood = if found.end() > self.at { 0 } else { stood + 1 };
            if found.loops || stood > LONGEST_STAND {
                stood = 0;
                let Some((step, _)) = self.line[self.at..].char_indices().nth(1) else {
                    break;
                };
                self.at += step;
                continue;
            }
            let end = found.end();
            if end <= self.at && matches!(found.rule.act, Act::Open(_)) {
                self.opened_in_place = Some((end, self.state.open.len() + 1));
            }
            self.at = end;
            if found.is_from_all {
                self.state.ruled_from.push(self.state.open.len());
            }
            self.follow(&found);
        }
        self.tell(self.line.len());
        Ok(())
    }

    fn innermost(&self) -> ContextId {
        self.state.open.last().map_or(0, |level| level.context)
    }

    /// Ends the text of the kind in force at `end`.
    fn tell(&mut self, end: usize) {
        if end > self.told {
            self.told = end;
            (self.out)(end, self.state.scopes.kind());
        }
    }

    /// The rule that matches nearest from here on, the first tried of those that match there.
    fn first_match(&mut self) -> Result<Option<Found>, Spent> {
        let depth = self.state.open.len();
        while self.state.ruled_from.last().is_some_and(|at| *at >= depth) {
            self.state.ruled_from.pop();
        }
        if depth == 0 {
            return Ok(None);
        }
        let ruled_from = self.state.ruled_from.last().copied().unwrap_or(0);
        let mut chain: Vec<(bool, ContextId, usize)> = Vec::new();
        for (place, level) in self.state.open.iter().enumerate().skip(ruled_from) {
            chain.extend(level.rules_all.iter().map(|id| (true, *id, place)));
        }
        let innermost = self.innermost();
        let prelude = self.library.prelude_of(innermost);
        chain.extend(prelude.map(|id| (false, id, depth)));
        chain.push((false, innermost, depth - 1));

        let may_loop = self.opened_in_place == Some((self.at, depth));
        let mut best: Option<Found> = None;
        for (is_from_all, context, place) in chain {
            for id in self.library.rules_of(context).iter() {
                let rule = self.library.rule(*id);
                let Some(groups) = self.search(*id, &rule, place)? else {
                    continue;
                };
                let (start, end) = groups[0].unwrap_or_default();
                let is_nearer = best.as_ref().is_none_or(|best| {
                    start < best.start() || (start == best.start() && best.loops)
                });
                if !is_nearer {
                    continue;
                }
                if matches!(rule.act, Act::Open(_)) && depth >= DEEPEST {
                    return Ok(None);
                }
                let loops = may_loop && end <= self.at && matches!(rule.act, Act::Close);
                best = Some(Found {
                    rule,
                    groups,
                    is_from_all,
                    loops,
                });
                if start == self.at && !loops {
                    return Ok(best);
                }
            }
        }
        Ok(best)
    }

    /// Where `rule` matches next, in a context opened at `place` of the ones open.
    fn search(
        &mut self,
        id: RuleId,
        rule: &Rule,
        place: usize,
    ) -> Result<Option<Rc<[Group]>>, Spent> {
        match self.known.get(id).and_then(Option::as_ref) {
            Some(Known::Nothing) => return Ok(None),
            Some(Known::At(groups)) if groups[0].is_some_and(|(start, _)| start >= self.at) => {
                return Ok(Some(Rc::clone(groups)));
            }
            _ => {}
        }
        let held = self.state.open.get(place);
        let held = held.and_then(|level| level.held.clone());
        let recalled = held.filter(|_| rule.recalls);
        let regex = match &recalled {
            Some(held) => self.library.regex_recalling(rule, held, self.budget)?,
            None => self.library.regex_of(rule, self.budget)?,
        };
        let groups = regex.and_then(|regex| self.groups(&regex, rule.grouped));
        let does_something = groups.as_ref().is_none_or(|groups| match rule.act {
            Act::Stay => groups[0].is_some_and(|(start, end)| start != end),
            Act::Open(_) => self.state.open.len() < DEEPEST,
            Act::Close | Act::Replace(_) => true,
        });
        if !does_something {
            return Ok(None);
        }
        if recalled.is_none() {
            if self.known.len() <= id {
                self.known.resize(id + 1, None);
            }
            self.known[id] = Some(groups.clone().map_or(Known::Nothing, Known::At));
        }
        Ok(groups)
    }

    /// Where `regex` matches from here on. One that gives up, in a text made to exhaust it, matches nothing.
    fn groups(&self, regex: &fancy_regex::Regex, grouped: bool) -> Option<Rc<[Group]>> {
        if !grouped {
            let found = regex.find_from_pos(self.line, self.at).ok()??;
            return Some(Rc::new([Some((found.start(), found.end()))]));
        }
        let found = regex.captures_from_pos(self.line, self.at).ok()??;
        let group = |at| found.get(at).map(|group| (group.start(), group.end()));
        Some((0..found.len()).map(group).collect())
    }

    /// Colors what `found` matched, and opens or closes what its rule says.
    fn follow(&mut self, found: &Found) {
        let rule = &found.rule;
        let level = self.library.context(self.innermost());
        let opened: Vec<(ContextId, Rc<Context>)> = match &rule.act {
            Act::Open(contexts) | Act::Replace(contexts) => contexts
                .iter()
                .map(|reference| {
                    let id = self.library.find(*reference);
                    (id, self.library.context(id))
                })
                .collect(),
            Act::Stay | Act::Close => Vec::new(),
        };

        self.tell(found.start());
        self.enter(&rule.act, &level, &opened);
        for ink in &rule.inks {
            self.state.scopes.open(*ink);
        }
        self.color_groups(found);
        self.tell(found.end());
        self.state.scopes.close(rule.inks.len());
        self.leave(&rule.act, &level, &opened);
        self.shift(found, &opened);
    }

    /// What the scopes become before the text that was matched.
    fn enter(&mut self, act: &Act, level: &Context, opened: &[(ContextId, Rc<Context>)]) {
        let scopes = &mut self.state.scopes;
        if matches!(act, Act::Close) {
            scopes.close(level.within.len());
        }
        let replaces = matches!(act, Act::Replace(_));
        if replaces && level.hides.is_some() {
            scopes.show();
        }
        for (_, context) in opened {
            if let Some(hidden) = context.hides.filter(|_| !replaces) {
                scopes.hide(hidden);
            }
            context.around.iter().for_each(|ink| scopes.open(*ink));
        }
    }

    /// What the scopes become after the text that was matched.
    fn leave(&mut self, act: &Act, level: &Context, opened: &[(ContextId, Rc<Context>)]) {
        let scopes = &mut self.state.scopes;
        if matches!(act, Act::Close) {
            scopes.close(level.around.len());
            if level.hides.is_some() {
                scopes.show();
            }
            return;
        }
        let replaces = matches!(act, Act::Replace(_));
        let reopens = (replaces && !(level.around.is_empty() && level.within.is_empty()))
            || opened.iter().any(|(_, context)| {
                !context.within.is_empty() || (replaces && context.hides.is_some())
            });
        if !reopens {
            return;
        }
        let held: usize = opened.iter().map(|(_, context)| context.around.len()).sum();
        let left = if replaces {
            level.around.len() + level.within.len()
        } else {
            0
        };
        scopes.close(held + left);
        for (_, context) in opened {
            if let Some(hidden) = context.hides.filter(|_| replaces) {
                scopes.hide(hidden);
            }
            let inks = context.around.iter().chain(&context.within);
            inks.for_each(|ink| scopes.open(*ink));
        }
    }

    fn color_groups(&mut self, found: &Found) {
        let mut marks: Vec<(usize, i64, Option<Ink>, usize)> = Vec::new();
        for (group, inks) in &found.rule.groups {
            let Some((start, end)) = found.groups.get(*group).copied().flatten() else {
                continue;
            };
            if start == end {
                continue;
            }
            let length = (end - start) as i64;
            marks.extend(inks.iter().map(|ink| (start, -length, Some(*ink), 0)));
            marks.push((end, i64::MIN, None, inks.len()));
        }
        marks.sort_by_key(|(at, order, ..)| (*at, *order));
        for (at, _, ink, closed) in marks {
            self.tell(at);
            match ink {
                Some(ink) => self.state.scopes.open(ink),
                None => self.state.scopes.close(closed),
            }
        }
    }

    /// Opens or closes the contexts themselves.
    fn shift(&mut self, found: &Found, opened: &[(ContextId, Rc<Context>)]) {
        let mut rules_all = match found.rule.act {
            Act::Stay => return,
            Act::Close => {
                self.state.open.pop();
                return;
            }
            Act::Open(_) => Vec::new(),
            Act::Replace(_) => {
                let replaced = self.state.open.pop();
                replaced.map(|level| level.rules_all).unwrap_or_default()
            }
        };
        let mut held: Option<Rc<[Option<Box<str>>]>> = None;
        for (place, (id, context)) in opened.iter().enumerate() {
            if place + 1 == opened.len()
                && let Some(reference) = found.rule.rules_all
            {
                rules_all.push(self.library.find(reference));
            }
            let recalls =
                context.recalls || rules_all.iter().any(|id| self.library.context(*id).recalls);
            let level = Level {
                context: *id,
                rules_all: std::mem::take(&mut rules_all),
                held: recalls.then(|| Rc::clone(held.get_or_insert_with(|| self.held(found)))),
            };
            self.state.open.push(level);
        }
    }

    fn held(&self, found: &Found) -> Rc<[Option<Box<str>>]> {
        let words = |group: &Group| group.map(|(start, end)| self.line[start..end].into());
        found.groups.iter().map(words).collect()
    }
}
