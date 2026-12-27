use std::time::Duration;

use telar::{FocusId, RwSignal, Timer, batch, focus, run_after, signal};

const EARLIER_TAKES: Duration = Duration::from_millis(600);
const SENDING_TAKES: Duration = Duration::from_millis(500);
const REPLY_STARTS: Duration = Duration::from_millis(900);
const REPLY_TAKES: Duration = Duration::from_millis(1_800);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Person {
    You,
    Mira,
    Tomas,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Words {
    Sample(Line),
    Written(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Kickoff,
    KickoffAnswer,
    Draft,
    DraftSize,
    Bigger,
    Agreed,
    PrintDate,
    WillSend,
    Reply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Sending,
    Sent,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Likes {
    pub others: u32,
    pub yours: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: u32,
    pub from: Person,
    pub words: Words,
    pub at: (u8, u8),
    pub likes: Likes,
    pub answers: Option<u32>,
    pub delivery: Delivery,
    pub is_past: bool,
}

impl Message {
    fn sample(id: u32, from: Person, line: Line, at: (u8, u8)) -> Self {
        Self {
            id,
            from,
            words: Words::Sample(line),
            at,
            likes: Likes {
                others: 0,
                yours: false,
            },
            answers: None,
            delivery: Delivery::Sent,
            is_past: true,
        }
    }

    fn liked(mut self, others: u32) -> Self {
        self.likes.others = others;
        self
    }

    fn answering(mut self, id: u32) -> Self {
        self.answers = Some(id);
        self
    }

    pub fn anchor(id: u32) -> String {
        format!("message-{id}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub from: Person,
    pub messages: Vec<Message>,
}

impl Group {
    pub fn id(&self) -> u32 {
        self.messages[0].id
    }
}

pub const FIRST_NEW: u32 = 5;
const FIRST_WRITTEN: u32 = 100;

#[derive(Clone, Copy)]
pub struct Chat {
    pub messages: RwSignal<Vec<Message>>,
    pub has_earlier: RwSignal<bool>,
    pub is_loading_earlier: RwSignal<bool>,
    pub typing: RwSignal<Option<Person>>,
    pub draft: RwSignal<String>,
    pub field: RwSignal<Option<FocusId>>,
    pub answering: RwSignal<Option<u32>>,
    pub following: RwSignal<bool>,
    pub online: RwSignal<bool>,
    next_id: RwSignal<u32>,
    timers: RwSignal<Vec<Timer>>,
}

impl Default for Chat {
    fn default() -> Self {
        let messages = vec![
            Message::sample(2, Person::Mira, Line::Draft, (9, 12)).liked(2),
            Message::sample(3, Person::Mira, Line::DraftSize, (9, 13)),
            Message::sample(4, Person::You, Line::Bigger, (9, 20)).answering(2),
            Message::sample(5, Person::Tomas, Line::Agreed, (9, 31)).liked(1),
            Message::sample(6, Person::Tomas, Line::PrintDate, (9, 32)),
            Message::sample(7, Person::Mira, Line::WillSend, (9, 40)),
        ];
        Self {
            messages: signal(messages),
            has_earlier: signal(true),
            is_loading_earlier: signal(false),
            typing: signal(None),
            draft: signal(String::new()),
            field: signal(None),
            answering: signal(None),
            following: signal(true),
            online: signal(true),
            next_id: signal(FIRST_WRITTEN),
            timers: signal(Vec::new()),
        }
    }
}

impl Chat {
    pub fn offline() -> Self {
        let chat = Self::default();
        chat.online.set(false);
        chat
    }

    fn after(self, delay: Duration, run: impl FnOnce() + 'static) {
        let timer = run_after(delay, run);
        self.timers.update(|timers| timers.push(timer));
    }

    pub fn groups(self) -> Vec<Group> {
        self.messages.with(|messages| {
            let is_same = |a: &Message, b: &Message| a.from == b.from && b.id != FIRST_NEW;
            let runs = messages.chunk_by(is_same);
            runs.map(|run| Group {
                from: run[0].from,
                messages: run.to_vec(),
            })
            .collect()
        })
    }

    pub fn message(self, id: u32) -> Option<Message> {
        self.messages
            .with(|messages| messages.iter().find(|message| message.id == id).cloned())
    }

    pub fn load_earlier(self) {
        self.is_loading_earlier.set(true);
        self.after(EARLIER_TAKES, move || {
            batch(|| {
                self.messages.update(|messages| {
                    let earlier = [
                        Message::sample(0, Person::Tomas, Line::Kickoff, (8, 50)),
                        Message::sample(1, Person::You, Line::KickoffAnswer, (8, 58)),
                    ];
                    messages.splice(..0, earlier);
                });
                self.has_earlier.set(false);
                self.is_loading_earlier.set(false);
            });
        });
    }

    fn change(self, id: u32, change: impl FnOnce(&mut Message)) {
        self.messages.update(|messages| {
            if let Some(message) = messages.iter_mut().find(|message| message.id == id) {
                change(message);
            }
        });
    }

    pub fn answer(self, id: Option<u32>) {
        self.answering.set(id);
        if let Some(field) = self.field.peek() {
            focus::pass_to(field);
        }
    }

    pub fn can_send(self) -> bool {
        self.draft.with(|draft| !draft.trim().is_empty())
    }

    pub fn send(self) {
        if !self.can_send() {
            return;
        }
        let id = self.next_id.peek();
        batch(|| {
            self.next_id.set(id + 1);
            let mut message = Message::sample(id, Person::You, Line::Reply, (9, 45));
            message.words = Words::Written(self.draft.peek().trim().to_owned());
            message.answers = self.answering.peek();
            message.is_past = false;
            self.messages.update(|messages| messages.push(message));
            self.draft.set(String::new());
            self.answering.set(None);
            self.following.set(true);
            self.deliver(id);
        });
    }

    pub fn deliver(self, id: u32) {
        self.change(id, |message| message.delivery = Delivery::Sending);
        self.after(SENDING_TAKES, move || {
            if !self.online.peek() {
                self.change(id, |message| message.delivery = Delivery::Failed);
                return;
            }
            self.change(id, |message| message.delivery = Delivery::Sent);
            self.after(REPLY_STARTS, move || self.typing.set(Some(Person::Mira)));
            self.after(REPLY_STARTS + REPLY_TAKES, move || self.reply());
        });
    }

    fn reply(self) {
        batch(|| {
            self.typing.set(None);
            let id = self.next_id.peek();
            self.next_id.set(id + 1);
            let mut reply = Message::sample(id, Person::Mira, Line::Reply, (9, 46));
            reply.is_past = false;
            self.messages.update(|messages| messages.push(reply));
        });
    }
}
