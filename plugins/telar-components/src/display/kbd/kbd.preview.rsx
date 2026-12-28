[logic]
use crate::shared::{self, shown_chord};
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Role, keys};

[previews "Display/Kbd" layout:centered]

[preview "Default" matrix:[(mode size) (mode variant tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
kbd shortcut:keys!("Mod+Shift+P") size:regular caps:KbdCaps::Each tone:ink variant:soft

[preview "A sequence" matrix:themes]
kbd shortcut:keys!("Mod+K H") caps:KbdCaps::Each

[play]
canvas.expect(by_role(Role::KeyboardInput).named(shown_chord(&keys!("Mod+K H"))))?;
canvas.expect_absent(by_text("K"))?;
canvas.expect_absent(by_text("H"))?;

[preview "In context" args(variant:Variant::Soft tone:Tone::Ink) matrix:themes]
col gap:(shared::gap_md(ControlSize::Regular))
    row align:center justify:between gap:(shared::gap_md(ControlSize::Regular)) pad_x:(shared::gap_md(ControlSize::Regular)) pad_y:(shared::gap_sm(ControlSize::Regular)) fill:$theme.surface color:$theme.ink radius:(shared::radius_item())
        text "Duplicate"
        kbd shortcut:keys!("Mod+D") tone:tone variant:variant
    row align:center justify:between gap:(shared::gap_md(ControlSize::Regular)) pad_x:(shared::gap_md(ControlSize::Regular)) pad_y:(shared::gap_sm(ControlSize::Regular)) fill:$theme.ink color:$theme.surface radius:(shared::radius_item())
        text "Group selection"
        kbd shortcut:keys!("Mod+G") tone:tone variant:variant
