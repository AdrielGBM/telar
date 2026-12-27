[logic]
/// A button, a field and a list handed an `Option` for whatever they may say of themselves, which say it while it holds words and nothing while it is `None`.
pub struct Props {
    /// What each says, where it says anything.
    pub said: RwSignal<Option<String>>,
    /// What the field holds.
    pub held: RwSignal<String>,
}

let said = props.said;
let held = props.held;
let most = move || said.with(|said| said.as_ref().map(String::len));

[view]
col selectable
    box role:button a11y_label:$said role_description:$said copies:$said page_anchor:$said lang:(None::<telar::i18n::LocaleTag>) on_press:(|_| ()) drag_within:(None::<telar::Rect>) on_any_key:(|_| false) shortcut_keys:(None::<telar::ConsumedKeys>) font_family:(None::<telar::FontFamily>)
        text "Send"
    box role:status announces:(None::<telar::Announcement>)
    box role:listitem copied_as:(None::<telar::CopiedAs>) positioned:(None::<telar::focus::SetPosition>)
        text "One"
    input value:held placeholder:$said max_chars:(most()) characters:(None::<telar::Characters>) text_kind:(None::<telar::TextKind>) letter_case:(None::<telar::LetterCase>) autofill:(None::<telar::Autofill>) lines:(None::<telar::Lines>) consumes_keys:(None::<telar::ConsumedKeys>) accent:(None::<Color>)
    scroll open_at:(None::<telar::OpenAt>) height:40
        text "Two"
    scroll snap_y:start snap_every:(None::<usize>) role:listbox a11y_label:$said consumes_keys:(None::<telar::ConsumedKeys>) active_descendant:(None::<telar::FocusId>) height:40
        text "Three"
