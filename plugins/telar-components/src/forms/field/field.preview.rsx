[logic]
use crate::FieldTokens;
use telar::preview::by_role;
use telar::{ControlSize, Key, NamedKey, Role, ThemeExtensions, ThemeTokens};

/// The built-in theme, saying what is wrong in words alone.
#[derive(Clone, Copy)]
struct Unmarked;

impl ThemeTokens for Unmarked {
    fn register_extensions(&self, extensions: &mut ThemeExtensions) {
        extensions.insert(FieldTokens {
            error_mark_hidden: Some(true),
        });
    }
}

const LICENSE_ERROR: &str = "Accept the license to export";
const UNLICENSED_FONTS: &str = "Two fonts in the file have no license to embed";
const PDF_ONLY: &str = "Fonts embed only in a PDF";

[previews "Forms/Field" layout:centered]
A field says what one control is for and what is wrong with it: a description under it, and an error while what it holds is wrong. The control names itself; wrap each control in a field of its own.

[preview "Default" args(size:ControlSize::Regular) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
field description:"Field" size:size required:false
    checkbox label:"Checkbox" size:size

[play]
let checkbox = by_role(Role::CheckBox).named("Checkbox");
canvas.expect_described(checkbox.clone(), "Field")?;
canvas.expect_invalid(checkbox.clone(), false)?;
canvas.expect_required(checkbox, false)?;

[preview "Description" matrix:themes]
field description:"Objects snap to the 8 px grid as you move them"
    checkbox label:"Snap to grid" selected:(signal(true))

[play]
let snapping = by_role(Role::CheckBox).named("Snap to grid");
canvas.expect_described(
    snapping.clone(),
    "Objects snap to the 8 px grid as you move them",
)?;
canvas.expect_text("Objects snap to the 8 px grid as you move them")?;
canvas.tab()?;
canvas.expect_focused(snapping.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(snapping, false)?;

[preview "Required" args(accepted:signal(false)) tags:[stateful] matrix:themes]
field required error:(if accepted.get() { None } else { Some(String::from(LICENSE_ERROR)) })
    checkbox label:"Accept the export license" selected:accepted

[play]
let license = by_role(Role::CheckBox).named("Accept the export license");
canvas.expect_required(license.clone(), true)?;
canvas.expect_invalid(license.clone(), true)?;
canvas.expect_described(license.clone(), LICENSE_ERROR)?;
canvas.expect(by_role(Role::Status))?;
canvas.click(license.clone())?;
canvas.expect_invalid(license.clone(), false)?;
canvas.expect_described(license.clone(), None)?;
canvas.expect_no_text(LICENSE_ERROR)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(license.clone(), false)?;
canvas.expect_invalid(license.clone(), true)?;
canvas.expect_text(LICENSE_ERROR)?;
canvas.expect_focused(license)?;

[preview "Several errors" matrix:themes]
field error:(vec![String::from(UNLICENSED_FONTS), String::from(PDF_ONLY)])
    checkbox label:"Embed fonts" selected:(signal(true))

[play]
let fonts = by_role(Role::CheckBox).named("Embed fonts");
canvas.expect_invalid(fonts.clone(), true)?;
canvas.expect_described(fonts, format!("{UNLICENSED_FONTS} {PDF_ONLY}").as_str())?;
canvas.expect_text(UNLICENSED_FONTS)?;
canvas.expect_text(PDF_ONLY)?;

[preview "Errors with no mark"]
col theme:Unmarked
    field error:(vec![String::from(UNLICENSED_FONTS), String::from(PDF_ONLY)])
        checkbox label:"Embed fonts" selected:(signal(true))

[play]
canvas.expect_described(
    by_role(Role::CheckBox).named("Embed fonts"),
    format!("{UNLICENSED_FONTS} {PDF_ONLY}").as_str(),
)?;
canvas.expect_accessible()?;
