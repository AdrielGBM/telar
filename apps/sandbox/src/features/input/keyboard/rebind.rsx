[logic]
use telar::{AnyCommand, CommandScope, Commands, KeySequence, commands};
use telar_components::{
    ButtonProps, KeyRecorderProps, LabelPlacement, SwitchProps, button, key_recorder, switch,
};

#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "tray")]
enum Tray {
    #[command(label = "Add a cup", keys("A"))]
    Add,
    #[command(label = "Take one away", keys("Mod+Backspace"))]
    Take,
    #[command(label = "Clear the tray", keys("Mod+K Mod+L"))]
    Clear,
}

telar::keep_rebound_keys("sandbox.keys");

let cups = signal(0u32);
let table = commands(CommandScope::Surface, move |command| match command {
    Tray::Add => cups.update(|cups| *cups += 1),
    Tray::Take => cups.update(|cups| *cups = cups.saturating_sub(1)),
    Tray::Clear => cups.set(0),
});
let said = signal(String::new());
let record = move |command: &AnyCommand| {
    let command = command.clone();
    move |keys: Option<KeySequence>| {
        let taken = keys
            .iter()
            .flat_map(|keys| command.conflicts(keys, &AnyCommand::all_of::<Tray>()))
            .next();
        match taken {
            Some(other) => said.set(format!("Those are the keys of “{}”", other.label())),
            None => {
                said.set(String::new());
                telar::rebind_command(&command, keys.into_iter().collect());
            }
        }
    }
};
let restore = move |_: Press| {
    said.set(String::new());
    AnyCommand::all_of::<Tray>()
        .iter()
        .for_each(telar::restore_command_keys);
};
let characters = signal(telar::peek_character_shortcuts());

[view]
col commands:table gap:12 align:start
    text "Cups on the tray: {$cups}" font_size:14 color:$theme.ink
    for command in AnyCommand::all_of::<Tray>()
        key_recorder label:(command.label()) label_placement:LabelPlacement::Beside steps:2 value:(command.shown_keys())
                on_record:(record(&command))
    text "{$said}" font_size:12 color:$theme.muted
    row gap:12 align:center
        switch label:"Letters alone run commands" selected:characters on_toggle:telar::set_character_shortcuts
        button label:"Give back their own" on_press:restore
