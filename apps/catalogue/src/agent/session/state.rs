use std::time::Duration;

use telar::files::PickedFile;
use telar::{
    FocusId, OwnerId, RwSignal, Task, Timer, batch, focus, owner_in_force, run_after, signal,
    spawn_future, with_owner,
};

use super::samples::{self, Conversation, Said};
use super::script::{Arrived, Ending, Progress, Reply, Script};

const EARLIER_TAKES: Duration = Duration::from_millis(600);

pub const CONTEXT_LIMIT: u32 = 32_000;
const INSTRUCTIONS: u32 = 3_800;
const LETTERS_PER_TOKEN: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub id: u32,
    pub said: String,
    pub files: Vec<String>,
    pub versions: Vec<Arrived>,
    pub shown: usize,
    /// Whether it was said before the thread was opened, so a reader is not told of it as news.
    pub is_past: bool,
}

impl Turn {
    fn past(id: u32, said: &Said) -> Self {
        Self {
            id,
            said: said.words.to_owned(),
            files: Vec::new(),
            versions: vec![said.answer.whole()],
            shown: 0,
            is_past: true,
        }
    }

    pub fn arrived(&self) -> &Arrived {
        &self.versions[self.shown]
    }

    pub fn anchor(id: u32) -> String {
        format!("turn-{id}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub id: u32,
    pub said: String,
    pub files: Vec<String>,
}

/// The answer on its way: the message it is to, and the work that reads it.
#[derive(Clone, Copy, PartialEq)]
struct Answering {
    to: u32,
    reading: Task,
}

#[derive(Clone, Copy)]
pub struct Session {
    pub opened: RwSignal<Option<usize>>,
    pub turns: RwSignal<Vec<Turn>>,
    pub waiting: RwSignal<Vec<Waiting>>,
    pub draft: RwSignal<String>,
    pub files: RwSignal<Vec<PickedFile>>,
    pub field: RwSignal<Option<FocusId>>,
    pub following: RwSignal<bool>,
    pub has_earlier: RwSignal<bool>,
    pub is_loading_earlier: RwSignal<bool>,
    /// Whoever holds the session. The button an answer is asked for with may go as it is pressed, so what reads the answer is not its.
    owner: Option<OwnerId>,
    answering: RwSignal<Option<Answering>>,
    loading: RwSignal<Option<Timer>>,
    next_id: RwSignal<u32>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            opened: signal(None),
            turns: signal(Vec::new()),
            waiting: signal(Vec::new()),
            draft: signal(String::new()),
            files: signal(Vec::new()),
            field: signal(None),
            following: signal(true),
            has_earlier: signal(false),
            is_loading_earlier: signal(false),
            owner: owner_in_force(),
            answering: signal(None),
            loading: signal(None),
            next_id: signal(0),
        }
    }
}

impl Session {
    pub fn of(at: usize) -> Self {
        let session = Self::default();
        session.open(Some(at));
        session
    }

    pub fn open(self, at: Option<usize>) {
        let conversation = at.map(|at| &samples::sample().conversations[at]);
        batch(|| {
            self.give_up();
            self.loading.set(None);
            self.is_loading_earlier.set(false);
            self.waiting.set(Vec::new());
            let turns = conversation.map_or(&[][..], |conversation| conversation.turns);
            self.turns.set(self.past(turns));
            self.has_earlier
                .set(conversation.is_some_and(|conversation| !conversation.earlier.is_empty()));
            self.opened.set(at);
        });
    }

    fn past(self, said: &[Said]) -> Vec<Turn> {
        said.iter()
            .map(|said| Turn::past(self.take_id(), said))
            .collect()
    }

    fn take_id(self) -> u32 {
        let id = self.next_id.peek();
        self.next_id.set(id + 1);
        id
    }

    fn conversation(self) -> Option<&'static Conversation> {
        self.opened
            .peek()
            .map(|at| &samples::sample().conversations[at])
    }

    pub fn load_earlier(self) {
        let Some(conversation) = self.conversation() else {
            return;
        };
        self.is_loading_earlier.set(true);
        self.loading.set(Some(run_after(EARLIER_TAKES, move || {
            batch(|| {
                let earlier = self.past(conversation.earlier);
                self.turns.update(|turns| {
                    turns.splice(..0, earlier);
                });
                self.has_earlier.set(false);
                self.is_loading_earlier.set(false);
            });
        })));
    }

    pub fn is_answering(self) -> bool {
        self.answering.get().is_some()
    }

    pub fn context_used(self) -> u32 {
        let letters = self.turns.with(|turns| {
            let turns = turns.iter().map(|turn| {
                let arrived = turn.arrived();
                turn.said.chars().count() + arrived.text.chars().count()
            });
            turns.sum::<usize>()
        });
        INSTRUCTIONS + letters as u32 / LETTERS_PER_TOKEN
    }

    pub fn can_send(self) -> bool {
        self.draft.with(|draft| !draft.trim().is_empty())
            || self.files.with(|files| !files.is_empty())
    }

    pub fn send(self) {
        if !self.can_send() {
            return;
        }
        batch(|| {
            let message = Waiting {
                id: self.take_id(),
                said: self.draft.peek().trim().to_owned(),
                files: self.files.with(|files| {
                    let names = files.iter().map(|file| file.name().to_owned());
                    names.collect()
                }),
            };
            self.draft.set(String::new());
            self.files.set(Vec::new());
            match self.answering.peek() {
                Some(_) => self.waiting.update(|waiting| waiting.push(message)),
                None => self.ask(message),
            }
        });
    }

    pub fn suggest(self, words: &str) {
        self.draft.set(words.to_owned());
        self.send();
    }

    fn ask(self, message: Waiting) {
        let script = samples::answers_to(&message.said)[0];
        let id = message.id;
        self.turns.update(|turns| {
            turns.push(Turn {
                id,
                said: message.said,
                files: message.files,
                versions: vec![Arrived::nothing()],
                shown: 0,
                is_past: false,
            });
        });
        self.following.set(true);
        self.start(id, script);
    }

    fn start(self, id: u32, script: Script) {
        let mut reply = Reply::to(script);
        let read = async move {
            while let Some((piece, after)) = reply.next().await? {
                self.change_answer(id, |arrived| arrived.take(piece, after));
            }
            Ok(())
        };
        let ended = move |ended: Result<(), Ending>| self.ended(id, ended.err());
        let reading = with_owner(self.owner, || spawn_future(read, ended));
        self.answering.set(Some(Answering { to: id, reading }));
    }

    fn ended(self, id: u32, otherwise: Option<Ending>) {
        let progress = Progress::Ended(otherwise.unwrap_or(Ending::Whole));
        self.change_answer(id, |arrived| arrived.progress = progress);
        self.answering.set(None);
        if progress.lets_the_next_go() {
            self.send_next();
        }
    }

    fn send_next(self) {
        let next = self.waiting.with(|waiting| waiting.first().cloned());
        if let Some(next) = next {
            batch(|| {
                self.take_waiting(next.id);
                self.ask(next);
            });
        }
    }

    fn change(self, id: u32, change: impl FnOnce(&mut Turn)) {
        self.turns.update(|turns| {
            if let Some(turn) = turns.iter_mut().find(|turn| turn.id == id) {
                change(turn);
            }
        });
    }

    fn change_answer(self, id: u32, change: impl FnOnce(&mut Arrived)) {
        self.change(id, |turn| {
            if let Some(arrived) = turn.versions.last_mut() {
                change(arrived);
            }
        });
    }

    /// Gives up on the answer on its way, which ends the request behind it: what came of it stays.
    fn give_up(self) {
        let Some(Answering { to, reading }) = self.answering.peek() else {
            return;
        };
        reading.cancel();
        self.change_answer(to, |arrived| {
            arrived.progress = Progress::Ended(Ending::Stopped);
        });
        self.answering.set(None);
    }

    /// Stops the answer where it is: what came of it stays, and the messages waiting stay unsent.
    pub fn stop(self) {
        batch(|| self.give_up());
        self.focus_field();
    }

    pub fn retry(self, id: u32) {
        batch(|| {
            self.give_up();
            let mut script = None;
            self.change(id, |turn| {
                let answers = samples::answers_to(&turn.said);
                script = Some(answers[turn.versions.len() % answers.len()]);
                turn.versions.push(Arrived::nothing());
                turn.shown = turn.versions.len() - 1;
            });
            if let Some(script) = script {
                self.start(id, script);
            }
        });
    }

    pub fn show_version(self, id: u32, at: usize) {
        self.change(id, |turn| turn.shown = at.min(turn.versions.len() - 1));
    }

    pub fn write_again(self, words: &str) {
        self.draft.update(|draft| {
            if !draft.trim().is_empty() {
                draft.push('\n');
            }
            draft.push_str(words);
        });
        self.focus_field();
    }

    /// Hands the keyboard to the field, from a control that goes as it is pressed.
    fn focus_field(self) {
        if let Some(field) = self.field.peek() {
            focus::pass_to(field);
        }
    }

    pub fn restore(self, id: u32) {
        batch(|| {
            self.give_up();
            self.turns.update(|turns| {
                if let Some(at) = turns.iter().position(|turn| turn.id == id) {
                    turns.truncate(at + 1);
                }
            });
        });
    }

    pub fn remove_waiting(self, id: u32) {
        self.take_waiting(id);
        self.focus_field();
    }

    fn take_waiting(self, id: u32) {
        self.waiting
            .update(|waiting| waiting.retain(|message| message.id != id));
    }

    pub fn edit_waiting(self, message: &Waiting) {
        batch(|| {
            self.take_waiting(message.id);
            self.write_again(&message.said);
        });
    }

    pub fn send_now(self, message: Waiting) {
        batch(|| {
            self.give_up();
            self.take_waiting(message.id);
            self.ask(message);
        });
        self.focus_field();
    }

    pub fn transcript(self, person: &str, agent: &str) -> String {
        self.turns.with(|turns| {
            let turns = turns.iter().map(|turn| {
                let answer = turn.arrived().text.trim();
                format!("## {person}\n\n{}\n\n## {agent}\n\n{answer}\n", turn.said)
            });
            turns.collect::<Vec<_>>().join("\n")
        })
    }
}

#[cfg(test)]
#[path = "state.test.rs"]
mod tests;
