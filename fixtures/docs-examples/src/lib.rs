//! What the `rsx` blocks of the documentation share, which `cargo test -p cargo-telar --test docs_blocks -- --ignored` compiles inside this application.

telar::rsx_modules!();

mod lines;
mod look;
mod routes;
mod theme;

pub use lines::{Carried, Line, SectionId, SegmentId, long_text};
pub use look::{ChipLook, ChipTokens, use_chip_tokens};
pub use routes::{Account, App, Filters, Next, Page, Screen, Section, Session, Shop, Tab};
pub use theme::{Act, AppTheme};
pub use ui::{
    chart::{ChartProps, chart},
    citation::{CitationProps, citation},
    explorer::{ExplorerProps, explorer},
    inbox::{InboxProps, inbox},
    message::{MessageProps, message},
    screen_for::{ScreenForProps, screen_for},
    section_heading::{SectionHeadingProps, section_heading},
    sentence_row::{SentenceRowProps, sentence_row},
    settings_menu::{SettingsMenuProps, settings_menu},
    text_title::{TextTitleProps, text_title},
};
