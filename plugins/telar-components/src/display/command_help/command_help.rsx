[logic]
use crate::shared;
use crate::shared::command_groups::{CommandGroup, grouped};
use telar::{AnyCommand, ControlSize};

/// The shortcuts of an application, for a page or a dialog of help: every command some key runs, under its group's heading, its label at the start of its line and each of its shortcuts on key caps at the end.
///
/// `commands` are those of a set, [`AnyCommand::all_of`], or of several joined, in whose order they are listed; a group two of them name alike is one, and a command no key runs is left out. A shortcut the command keeps unlisted is not shown. It reads what the commands say, so it follows the language and never disagrees with what the keys do. It shows which keys there are rather than which would work now, so a command that cannot run where the help stands reads as any other: none of the application's does while a dialog is over it.
///
/// A reader hears each group as a list named by its heading, and each line as the command and then its shortcuts as the platform writes them. Nothing in it is a control: a [`command_menu`](crate::command_menu) of the same commands ([`command_rows`](crate::command_rows)) runs them.
///
/// It is as wide as where it stands lets it be, a label too long for its line wrapping beside its shortcuts.
pub struct Props {
    /// The commands, in the order they are listed.
    #[props(into)]
    pub commands: Reactive<Vec<AnyCommand>>,
    /// How large it is drawn: its text, its key caps and the gaps between them, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
}

/// `commands` some key runs, under their groups.
fn listed(mut commands: Vec<AnyCommand>) -> Vec<(usize, CommandGroup)> {
    commands.retain(|command| !command.keys().is_empty());
    grouped(commands).into_iter().enumerate().collect()
}

let size = props.size;
let sections = memo({
    let commands = props.commands.clone();
    move || listed(commands.get())
});

[style]
@words
    font_size: (size.text_scale())em

[view]
col align:stretch gap:(shared::gap_xl(size))
    for (at, (heading, commands)) in $sections key *at
        col align:stretch gap:(shared::gap_sm(size))
            if let Some(heading) = heading.get()
                text @words "{heading}" a11y:hidden color:(shared::muted()) font_weight:$theme.font_weight_strong
            col role:list a11y_label:(heading.get().unwrap_or_default()) align:stretch gap:(shared::gap_sm(size))
                for command in commands.get()
                    row role:listitem align:center gap:(shared::gap_md(size))
                        text @words "{command.label()}" grow:1 min_width:0
                        for keys in command.keys()
                            kbd shortcut:keys size:size
