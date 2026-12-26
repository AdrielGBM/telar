//! The pages of the Text area.

use crate::core::contents::{Page, concepts};

pub const TYPOGRAPHY: Page = Page {
    intro: "Text takes a size, a weight and a color, measures its own height, and wraps to the width it is given.",
    concepts: concepts![
        text/typography/size_scale(SizeScaleProps) "A size scale" =>
            "font_size sets the size in pixels, and color takes a theme token; a container's text attributes reach the text inside it.";
        text/typography/weight_and_style(WeightAndStyleProps) "Weight and style" =>
            "font_weight takes a keyword or a number from 100 to 900, and font_style slants the text.";
        text/typography/alignment(AlignmentProps) "Alignment" =>
            "text_align places each line within the box: left, center, right or justify.";
        text/typography/wrapping(WrappingProps) "Wrapping" =>
            "A paragraph wraps at the width it is given and grows to hold its lines; text_wrap:nowrap keeps it on one line, and a clip on its box cuts it there.";
        text/typography/clamp_and_ellipsis(ClampAndEllipsisProps) "Line clamp and ellipsis" =>
            "lines keeps a paragraph to at most that many lines, and ellipsis ends the cut line with a … so it reads as shortened.";
        text/typography/selectable(SelectableProps) "Selectable text" =>
            "selectable makes the text of a box one block a person selects and copies, from one paragraph to the next; text outside every block is not selected.";
        text/typography/copying(CopyingProps) "What a copy takes" =>
            "selectable:false leaves a box out of the block around it, as the numbers beside lines of code are, and copies says the words a box is copied as in place of those it shows.";
        text/typography/inline_boxes(InlineBoxesProps) "Boxes among the words" =>
            "A box or a control written among a text's spans stands on the line with its words, moves to the next line whole when it does not fit, and is read and reached by Tab where it stands; a copy takes the words it shows.";
        text/typography/citing(CitingProps) "Runs that come and go" =>
            "A for, an if or a match among a text's spans holds words and boxes that come, go and change places while the paragraph stays one text; a box whose key stays keeps what it holds.";
    ],
};

pub const FONTS: Page = Page {
    intro: "A family is a generic, a named face or an ordered fallback; a face the app ships is declared once and loaded on every target, its variable axes and OpenType features set per text.",
    concepts: concepts![
        text/fonts/families(FamiliesProps) "Families" =>
            "font_family takes a generic such as monospace, a named face, or a quoted list that falls back in order.";
        text/fonts/shipped_face(ShippedFaceProps) "A face the app ships" =>
            "A face listed under [[telar.fonts]] in telar.toml is embedded or served with the app. The page does not wait for it: text shows in the fallback and is measured again once the face lands.";
        text/fonts/relative_sizes(RelativeSizesProps) "Relative sizes" =>
            "A size can be a share of the surface, 5sw, or of the size inherited, 1.5em; letter_spacing takes em too.";
        text/fonts/variable_axes(VariableAxesProps) "Variable axes and features" =>
            "font_variation sets a variable face's axes, here animated with a transition, and font_features turns OpenType features on, such as tabular figures.";
    ],
};

pub const FITTED_TEXT: Page = Page {
    intro: "font_size:fit(…) asks for a width instead of a size: layout measures the line and solves for the size that sets it to that width, again whenever the width, the text or its face changes. The line scales whole and never wraps.",
    concepts: concepts![
        text/fitted_text/share_of_box(ShareOfBoxProps) "A share of the box" =>
            "fit(60%) sets the line to 60% of the box holding it, tracking in em included.";
        text/fitted_text/capped_by_height(CappedByHeightProps) "Capped by a height" =>
            "max_height keeps a fitted line from growing taller than a length, here a share of the surface's height.";
        text/fitted_text/following_state(FollowingStateProps) "A width that follows state" =>
            "fit takes a value read from state: a memo of a FitWidth refits the line whenever it changes.";
        text/fitted_text/length_and_face(LengthAndFaceProps) "A length, and the face the app ships" =>
            "fit takes a length too, fit(320), fit(40sw) or fit(12em); a line in a face still loading is fitted in the fallback first, then again when the face lands.";
    ],
};

pub const CASE_AND_UNDERLINE: Page = Page {
    intro: "text_case shows a text in capitals, small letters or capitalized words without rewriting it, so a reader still reads what was written; underline draws a line under the glyphs and strikethrough one through them, placed from the font unless told otherwise.",
    concepts: concepts![
        text/case_and_underline/letter_case(LetterCaseProps) "Case" =>
            "text_case:upper, lower or capitalize changes only what is drawn, and lang decides how a letter is cased: Turkish dots its capital i.";
        text/case_and_underline/underline(UnderlineProps) "Underline" =>
            "underline draws the line the font places; underline_offset, decoration_thickness and decoration_color move, thicken and color it, and a value read from state switches it, as on hover here.";
        text/case_and_underline/underlined_run(UnderlinedRunProps) "An underlined run" =>
            "A span inside a text carries an underline of its own, in a color of its own.";
        text/case_and_underline/strikethrough(StrikethroughProps) "Strike-through" =>
            "strikethrough draws a line through the glyphs, alone or beside the underline, in the underline's color and thickness; a span strikes its own run, and a value read from state switches it.";
        text/case_and_underline/filled_run(FilledRunProps) "A run on a ground of its own" =>
            "fill on a span draws a color behind its words, as a search marks what it found; an Option of one, or a value read from state, shows it only sometimes.";
    ],
};

pub const RUBY: Page = Page {
    intro: "ruby sets a reading above a run of a paragraph, as furigana sits over kanji: half the size of its base and centered over it, the line growing to hold it. A reader hears the base and then its reading.",
    concepts: concepts![
        text/ruby/furigana(FuriganaProps) "Furigana over kanji" =>
            "ruby on a span sets its reading above it. The base never breaks across lines, and a reading longer than its base closes up before it widens it.";
        text/ruby/changing_reading(ChangingReadingProps) "A reading that comes and goes" =>
            "ruby takes an Option<String>, so a reading can be shown only sometimes; a run with a reading can be styled and can link, as any span can.";
    ],
};
