use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{Children, HeadingLevel, Role};

use super::sample;
use crate::layout::section::section::{SectionProps, section};

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(section: SectionProps, "Default", |p| {
            section(
                SectionProps::props()
                    .title(p.arg("title", "Profile"))
                    .heading_level(p.arg("heading_level", 2u8))
                    .children(Children::new(|| {
                        Ok(vec![
                            sample::text("Your name and photo are shown to other members.")?,
                            sample::text("Only you can see your email address.")?,
                        ])
                    }))
                    .build(),
            )
        })
        .title("Layout/Section")
        .layout(Layout::Padded)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Profile"))),
    ]
}
