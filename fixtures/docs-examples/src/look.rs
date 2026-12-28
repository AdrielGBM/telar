use telar::{Color, Look, Reactive, Tone};

#[derive(Clone)]
pub struct ChipLook {
    pub tone: Reactive<Tone>,
}

impl Look for ChipLook {
    fn ink(&self, around: Color) -> Color {
        self.tone.get().color(around)
    }
}

pub struct ChipTokens {
    pub radius: f32,
}

pub fn use_chip_tokens() -> ChipTokens {
    ChipTokens { radius: 6.0 }
}
