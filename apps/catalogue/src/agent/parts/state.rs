use telar_components::WorkStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Work(WorkStatus),
    Denied,
    Expired,
    Stopped,
}

impl State {
    pub fn status(self) -> WorkStatus {
        match self {
            Self::Work(status) => status,
            Self::Denied | Self::Expired | Self::Stopped => WorkStatus::Done,
        }
    }
}

impl From<WorkStatus> for State {
    fn from(status: WorkStatus) -> Self {
        Self::Work(status)
    }
}
