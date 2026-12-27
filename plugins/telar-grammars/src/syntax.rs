//! The syntaxes the plugin ships, as they are baked: the contexts of each, and the rules a context reads by.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use fancy_regex::{Regex, RegexBuilder};

use crate::ink::Ink;

/// A syntax as the plugin ships it. What it embeds is named here, so an application links the syntaxes the ones it names embed, and no other.
#[derive(Debug)]
pub(crate) struct Syntax {
    /// The names it goes by, the first the one shown.
    pub(crate) names: &'static [&'static str],
    pub(crate) lines_per_frame: usize,
    pub(crate) baked: &'static [u8],
    pub(crate) embeds: &'static [&'static Syntax],
}

/// Where a context is among all the ones loaded.
pub(crate) type ContextId = usize;

/// Where a rule is among all the ones loaded.
pub(crate) type RuleId = usize;

/// How many of the scopes around it a context hides while it is open.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Hidden {
    All,
    Last(usize),
}

/// What text is read by while it is open: its rules, and what it says of the text.
#[derive(Debug)]
pub(crate) struct Context {
    /// What it says of its text and of what opens and closes it.
    pub(crate) around: Box<[Ink]>,
    /// What it says of its text alone.
    pub(crate) within: Box<[Ink]>,
    pub(crate) hides: Option<Hidden>,
    /// Whether a rule of it names what the match that opened it held.
    pub(crate) recalls: bool,
    /// The context whose rules are tried before its own.
    prelude: Option<ContextId>,
    entries: Box<[Entry]>,
    rules: OnceCell<Rc<[RuleId]>>,
}

#[derive(Debug)]
enum Entry {
    Rule(RuleId),
    Include(Reference),
}

/// A context by its place in a syntax, which is loaded only when the context is reached.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reference {
    syntax: &'static Syntax,
    context: usize,
}

/// What is looked for in a context, and what finding it does.
#[derive(Debug)]
pub(crate) struct Rule {
    pattern: &'static str,
    /// Whether the pattern names what the match that opened its context held.
    pub(crate) recalls: bool,
    /// Whether what its groups match is needed.
    pub(crate) grouped: bool,
    pub(crate) inks: Box<[Ink]>,
    pub(crate) groups: Box<[(usize, Box<[Ink]>)]>,
    pub(crate) act: Act,
    /// The context whose rules are tried first in what it opens and in all that is opened inside.
    pub(crate) rules_all: Option<Reference>,
    regex: OnceCell<Option<Rc<Regex>>>,
}

#[derive(Debug)]
pub(crate) enum Act {
    Stay,
    Close,
    Open(Box<[Reference]>),
    Replace(Box<[Reference]>),
}

/// The syntaxes read so far on this thread, and the expressions built for them, which every grammar of the plugin shares.
#[derive(Default)]
pub(crate) struct Library {
    loaded: HashMap<*const Syntax, usize>,
    contexts: Vec<Rc<Context>>,
    rules: Vec<Rc<Rule>>,
    recalled: HashMap<String, Option<Rc<Regex>>>,
}

telar::dropless_thread_local! {
    pub(crate) static LIBRARY: released Library = Library::default();
}

/// How many expressions made of what a match held are kept built.
const RECALLED_KEPT: usize = 64;

/// How much building one [`Budget`] allows, in bytes of the patterns built. Counted rather than timed, so a code is colored in the same frames on every target.
const BUILT_PER_FRAME: usize = 1_500;

/// What building an expression costs whatever its length.
const COST_OF_ONE: usize = 100;

/// How much more may be built before the frame is given back.
pub(crate) struct Budget(usize);

/// There is more to build than a frame allows: the line is read again in the next one, from what this one built.
pub(crate) struct Spent;

impl Budget {
    pub(crate) fn of_a_frame() -> Self {
        Self(BUILT_PER_FRAME)
    }

    fn take(&mut self, pattern: &str) -> Result<(), Spent> {
        if self.0 == 0 {
            return Err(Spent);
        }
        self.0 = self.0.saturating_sub(COST_OF_ONE + pattern.len());
        Ok(())
    }
}

/// `None` for a pattern that cannot be read, which then matches nothing.
fn built(pattern: &str) -> Option<Rc<Regex>> {
    let mut builder = RegexBuilder::new(pattern);
    builder.oniguruma_mode(true).build().ok().map(Rc::new)
}

impl Library {
    /// Where reading a code of `syntax` starts.
    pub(crate) fn start_of(&mut self, syntax: &'static Syntax) -> ContextId {
        self.base_of(syntax)
    }

    pub(crate) fn find(&mut self, reference: Reference) -> ContextId {
        self.base_of(reference.syntax) + reference.context
    }

    pub(crate) fn context(&self, id: ContextId) -> Rc<Context> {
        Rc::clone(&self.contexts[id])
    }

    pub(crate) fn rule(&self, id: RuleId) -> Rc<Rule> {
        Rc::clone(&self.rules[id])
    }

    /// The rules of `context` in the order they are tried, those of the contexts it includes among them.
    pub(crate) fn rules_of(&mut self, id: ContextId) -> Rc<[RuleId]> {
        let context = self.context(id);
        if let Some(rules) = context.rules.get() {
            return Rc::clone(rules);
        }
        let mut rules = Vec::new();
        self.gather(id, &mut Vec::new(), &mut rules);
        Rc::clone(context.rules.get_or_init(|| rules.into()))
    }

    fn gather(&mut self, id: ContextId, inside: &mut Vec<ContextId>, rules: &mut Vec<RuleId>) {
        if inside.contains(&id) {
            return;
        }
        inside.push(id);
        for entry in &self.context(id).entries {
            match entry {
                Entry::Rule(rule) => rules.push(*rule),
                Entry::Include(reference) => {
                    let included = self.find(*reference);
                    self.gather(included, inside, rules);
                }
            }
        }
        inside.pop();
    }

    pub(crate) fn prelude_of(&self, id: ContextId) -> Option<ContextId> {
        self.contexts[id].prelude
    }

    /// The expression of `rule`, built the first time it is asked for.
    pub(crate) fn regex_of(
        &mut self,
        rule: &Rule,
        budget: &mut Budget,
    ) -> Result<Option<Rc<Regex>>, Spent> {
        if let Some(regex) = rule.regex.get() {
            return Ok(regex.clone());
        }
        budget.take(rule.pattern)?;
        Ok(rule.regex.get_or_init(|| built(rule.pattern)).clone())
    }

    /// The expression of `rule` where it names what `held` holds.
    pub(crate) fn regex_recalling(
        &mut self,
        rule: &Rule,
        held: &[Option<Box<str>>],
        budget: &mut Budget,
    ) -> Result<Option<Rc<Regex>>, Spent> {
        let pattern = recalling(rule.pattern, held);
        if let Some(regex) = self.recalled.get(&pattern) {
            return Ok(regex.clone());
        }
        budget.take(&pattern)?;
        if self.recalled.len() >= RECALLED_KEPT {
            self.recalled.clear();
        }
        let regex = built(&pattern);
        self.recalled.insert(pattern, regex.clone());
        Ok(regex)
    }

    fn base_of(&mut self, syntax: &'static Syntax) -> usize {
        if let Some(base) = self.loaded.get(&std::ptr::from_ref(syntax)) {
            return *base;
        }
        let base = self.contexts.len();
        self.loaded.insert(std::ptr::from_ref(syntax), base);
        let mut baked = Baked(syntax.baked);
        for _ in 0..baked.number() {
            let context = self.read_context(&mut baked, syntax, base);
            self.contexts.push(Rc::new(context));
        }
        base
    }

    fn read_context(&mut self, baked: &mut Baked, syntax: &'static Syntax, base: usize) -> Context {
        let recalls = baked.number() == 1;
        let around = baked.inks();
        let within = baked.inks();
        let hides = match baked.number() {
            0 => None,
            1 => Some(Hidden::All),
            more => Some(Hidden::Last(more - 2)),
        };
        let prelude = baked.number().checked_sub(1).map(|at| base + at);
        let entries = (0..baked.number())
            .map(|_| match baked.number() {
                0 => Entry::Include(baked.reference(syntax)),
                _ => {
                    self.rules.push(Rc::new(baked.rule(syntax)));
                    Entry::Rule(self.rules.len() - 1)
                }
            })
            .collect();
        Context {
            around,
            within,
            hides,
            recalls,
            prelude,
            entries,
            rules: OnceCell::new(),
        }
    }
}

/// `pattern` with each group it names of the match before (`\1`) in place, read as plain text.
fn recalling(pattern: &str, held: &[Option<Box<str>>]) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut letters = pattern.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some(digit) if digit.is_ascii_digit() => {
                let group = digit.to_digit(10).unwrap_or(0) as usize;
                if let Some(Some(words)) = held.get(group) {
                    out.push_str(&fancy_regex::escape(words));
                }
            }
            Some(escaped) => out.extend(['\\', escaped]),
            None => out.push('\\'),
        }
    }
    out
}

/// What is left to read of a baked syntax. See `bake.test.rs`, which writes it.
struct Baked(&'static [u8]);

impl Baked {
    /// The next number, seven bits a byte, the lowest first.
    fn number(&mut self) -> usize {
        let mut number = 0;
        let mut shift = 0;
        while let Some((byte, rest)) = self.0.split_first() {
            self.0 = rest;
            number |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        number
    }

    fn bytes(&mut self) -> &'static [u8] {
        let length = self.number();
        let (bytes, rest) = self.0.split_at(length);
        self.0 = rest;
        bytes
    }

    fn inks(&mut self) -> Box<[Ink]> {
        self.bytes()
            .iter()
            .map(|byte| Ink::from_byte(*byte))
            .collect()
    }

    fn reference(&mut self, syntax: &'static Syntax) -> Reference {
        let syntax = match self.number() {
            0 => syntax,
            embedded => syntax.embeds[embedded - 1],
        };
        Reference {
            syntax,
            context: self.number(),
        }
    }

    fn references(&mut self, syntax: &'static Syntax) -> Box<[Reference]> {
        (0..self.number()).map(|_| self.reference(syntax)).collect()
    }

    fn rule(&mut self, syntax: &'static Syntax) -> Rule {
        let pattern = std::str::from_utf8(self.bytes()).unwrap_or_default();
        let traits = self.number();
        let inks = self.inks();
        let groups = (0..self.number())
            .map(|_| (self.number(), self.inks()))
            .collect();
        let act = match self.number() {
            0 => Act::Stay,
            1 => Act::Close,
            2 => Act::Open(self.references(syntax)),
            _ => Act::Replace(self.references(syntax)),
        };
        let rules_all = (self.number() == 1).then(|| self.reference(syntax));
        Rule {
            pattern,
            recalls: traits & 1 != 0,
            grouped: traits & 2 != 0,
            inks,
            groups,
            act,
            rules_all,
            regex: OnceCell::new(),
        }
    }
}
