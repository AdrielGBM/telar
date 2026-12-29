//! The commands of an application under the headings they are listed by.

use telar::AnyCommand;

/// Commands listed under one heading, or under none.
pub(crate) type CommandGroup = (Option<String>, Vec<AnyCommand>);

/// `commands` under their groups, in the order each group is first met, the commands of one kept in theirs; a group two sets name alike is one.
pub(crate) fn grouped(commands: Vec<AnyCommand>) -> Vec<CommandGroup> {
    let mut groups: Vec<CommandGroup> = Vec::new();
    for command in commands {
        let heading = command.group();
        match groups.iter_mut().find(|(listed, _)| *listed == heading) {
            Some((_, held)) => held.push(command),
            None => groups.push((heading, vec![command])),
        }
    }
    groups
}
