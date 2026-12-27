use telar::t;
use telar_components::WorkStatus;

use crate::agent::parts::state::State;

use super::timeline::{Answer, Standing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Pending,
    Arriving,
    Refused,
    Running,
    Ran,
    Failed,
    Denied,
    Expired,
    AllowedElsewhere,
    Stopped,
}

impl Call {
    pub fn of(arguments: Standing, run: Standing) -> Self {
        match (arguments, run) {
            (Standing::Waiting, _) => Self::Pending,
            (Standing::Running(_), _) => Self::Arriving,
            (Standing::Stopped(_), _) | (_, Standing::Stopped(_)) => Self::Stopped,
            (Standing::Done, Standing::Done) => Self::Ran,
            (Standing::Done, _) => Self::Running,
        }
    }

    pub fn answered(answer: Answer) -> Self {
        match answer {
            Answer::Allowed => Self::Ran,
            Answer::Denied => Self::Denied,
            Answer::Expired => Self::Expired,
            Answer::AllowedElsewhere => Self::AllowedElsewhere,
        }
    }

    pub fn state(self) -> State {
        match self {
            Self::Pending => WorkStatus::Pending.into(),
            Self::Arriving | Self::Running => WorkStatus::Running.into(),
            Self::Refused | Self::Failed => WorkStatus::Failed.into(),
            Self::Ran | Self::AllowedElsewhere => WorkStatus::Done.into(),
            Self::Denied => State::Denied,
            Self::Expired => State::Expired,
            Self::Stopped => State::Stopped,
        }
    }

    pub fn status(self) -> WorkStatus {
        self.state().status()
    }

    pub fn words(self, tool: &str) -> String {
        match self {
            Self::Pending => t!("call.pending", tool = tool),
            Self::Arriving => t!("call.arriving", tool = tool),
            Self::Refused => t!("call.refused", tool = tool),
            Self::Running => t!("call.running", tool = tool),
            Self::Ran => t!("call.ran", tool = tool),
            Self::Failed => t!("call.failed", tool = tool),
            Self::Denied => t!("call.denied", tool = tool),
            Self::Expired => t!("call.expired", tool = tool),
            Self::AllowedElsewhere => t!("call.allowed_elsewhere", tool = tool),
            Self::Stopped => t!("call.stopped", tool = tool),
        }
    }
}
