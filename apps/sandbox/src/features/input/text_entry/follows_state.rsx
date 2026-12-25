[logic]
let code = signal(false);
let typed = signal(String::new());

let kind = |code: bool| {
    if code {
        TextKind::Digits
    } else {
        TextKind::Text
    }
};
let takes = |code: bool| {
    if code {
        Characters::Digits
    } else {
        Characters::Any
    }
};
let case = |code: bool| {
    if code {
        LetterCase::AsTyped
    } else {
        LetterCase::Upper
    }
};
let fills = |code: bool| {
    if code {
        Autofill::OneTimeCode
    } else {
        Autofill::Off
    }
};
let most = |code: bool| if code { 4usize } else { 12 };
let side = |code: bool| {
    if code {
        TextAlign::Center
    } else {
        TextAlign::Start
    }
};
let hint = |code: bool| if code { "Four digits" } else { "A name" };

[view]
col gap:10 align:start
    box fill:$theme.surface_alt radius:8 pad_x:12 pad_y:10 width:240
        input value:typed a11y_label:"Entry" placeholder:(hint($code).to_string()) text_kind:(kind($code)) characters:(takes($code)) letter_case:(case($code)) autofill:(fills($code)) max_chars:(most($code)) text_align:(side($code)) font_size:15 color:$theme.ink
    button label:"Change what it takes" variant:ghost on_press:(move |_| {
        typed.set(String::new());
        code.toggle();
    })
