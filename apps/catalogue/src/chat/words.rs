use telar::t;
use telar_i18n::{Clock, Time};

use super::state::{Line, Message, Person, Words};

pub fn name(person: Person) -> String {
    match person {
        Person::You => t!("chat.you"),
        Person::Mira => t!("chat.mira"),
        Person::Tomas => t!("chat.tomas"),
    }
}

pub fn words(message: &Message) -> String {
    match &message.words {
        Words::Written(words) => words.clone(),
        Words::Sample(line) => match line {
            Line::Kickoff => t!("chat.kickoff"),
            Line::KickoffAnswer => t!("chat.kickoff_answer"),
            Line::Draft => t!("chat.draft"),
            Line::DraftSize => t!("chat.draft_size"),
            Line::Bigger => t!("chat.bigger"),
            Line::Agreed => t!("chat.agreed"),
            Line::PrintDate => t!("chat.print_date"),
            Line::WillSend => t!("chat.will_send"),
            Line::Reply => t!("chat.reply"),
        },
    }
}

pub fn time((hour, minute): (u8, u8)) -> String {
    let time = Time::try_new(hour, minute, 0, 0);
    time.map_or_else(
        |_| String::new(),
        |time| Clock::current(None).time_name(time, false),
    )
}
