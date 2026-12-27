//! The accessibility checks that read what a reader is told alone, not what is drawn: how the nodes of a snapshot stand in one another, and what each has to say for its role.

use platform_core::Needed;

use super::a11y::{Rule, Violation, describe};
use crate::{AccessNode, Role};

/// Every finding over `snapshot`, in the order of [`Rule::ALL`].
pub(super) fn check(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    missing_states(snapshot, out);
    misplaced(snapshot, out);
    heading_order(snapshot, out);
    landmarks(snapshot, out);
}

fn missing_states(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    for node in snapshot {
        let missing = match node.role.has_to_say() {
            Some(Needed::Checked) => node
                .toggled
                .is_none()
                .then_some("does not say whether it is on: give it its state with `toggled`"),
            Some(Needed::Popup) => match node.is_expanded() {
                None => Some(
                    "does not say whether its list is showing: give it its state with `expanded`",
                ),
                Some(true) if node.controls.is_none() => Some(
                    "says its list is showing and not which list that is: point it at the list with `controls`",
                ),
                Some(_) => None,
            },
            Some(Needed::Reading) => node
                .value
                .as_ref()
                .and_then(|value| value.reading())
                .is_none()
                .then_some("does not say where it stands: give it its reading with `value`"),
            None => None,
        };
        if let Some(missing) = missing {
            out.push(Violation::new(
                Rule::MissingState,
                format!("{} {missing}", describe(node)),
                Some(node.rect),
            ));
        }
    }
}

/// The role a node counts as: a plain box with a name is told as a group under it.
fn told_as(node: &AccessNode) -> &Role {
    match &node.role {
        Role::Group if !node.name.trim().is_empty() => &Role::NamedGroup,
        role => role,
    }
}

/// The nodes `node` stands in, innermost first, without the plain boxes, which stand in no one's way.
fn around<'a>(
    snapshot: &'a [AccessNode],
    node: &AccessNode,
) -> impl Iterator<Item = &'a AccessNode> {
    std::iter::successors(node.parent, |&at| snapshot[at].parent)
        .map(|at| &snapshot[at])
        .filter(|node| *told_as(node) != Role::Group)
}

fn is_text(role: &Role) -> bool {
    matches!(role, Role::Label | Role::KeyboardInput)
}

/// One finding a node at most: what stands in the wrong place is told about where it stands, and not again by what it should have stood in.
fn misplaced(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    for node in snapshot {
        let role = told_as(node);
        if *role == Role::Group || is_text(role) {
            continue;
        }
        let holder = around(snapshot, node).next();
        let refused = holder
            .and_then(|holder| Some((holder, holder.role.is_made_of()?)))
            .filter(|(_, made_of)| !made_of.contains(role));
        let message = if let Some((holder, made_of)) = refused {
            format!(
                "{} stands in {}, which holds only {}: a reader counts and walks what it holds by those",
                describe(node),
                describe(holder),
                either(made_of)
            )
        } else if let Some(stands_in) = role.stands_in()
            && !around(snapshot, node)
                .find(|holder| *told_as(holder) != Role::NamedGroup)
                .is_some_and(|holder| stands_in.contains(&holder.role))
        {
            format!(
                "{} stands in no {}, so a reader cannot say what it is one of",
                describe(node),
                either(stands_in)
            )
        } else {
            continue;
        };
        out.push(Violation::new(Rule::Structure, message, Some(node.rect)));
    }
}

fn either(roles: &[Role]) -> String {
    let names: Vec<&str> = roles
        .iter()
        .filter(|role| **role != Role::NamedGroup)
        .map(Role::as_str)
        .collect();
    names.join(" or ")
}

/// A surface may open at any level, since what it stands in may head it; from there each heading goes at most one level deeper than the one before.
fn heading_order(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    let headings = snapshot.iter().filter_map(|node| match &node.role {
        Role::Heading(level) => Some((node, level.get())),
        _ => None,
    });
    let mut before = None;
    for (node, level) in headings {
        if let Some(before) = before
            && level > before + 1
        {
            out.push(Violation::new(
                Rule::HeadingOrder,
                format!(
                    "{} is a heading of level {level} after one of level {before}, so a reader going by headings looks for the one between: make it level {}",
                    describe(node),
                    before + 1
                ),
                Some(node.rect),
            ));
        }
        before = Some(level);
    }
}

/// Whether a reader offers to jump to the node: a form and a section only once they have a name.
fn is_landmark(node: &AccessNode) -> bool {
    match node.role {
        Role::Banner
        | Role::Navigation
        | Role::Main
        | Role::Complementary
        | Role::ContentInfo
        | Role::Search => true,
        Role::Form | Role::Section => !node.name.trim().is_empty(),
        _ => false,
    }
}

fn landmarks(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    let landmarks: Vec<&AccessNode> = snapshot.iter().filter(|node| is_landmark(node)).collect();
    for (index, node) in landmarks.iter().enumerate() {
        let is_like = |other: &AccessNode| {
            other.role == node.role
                && (other.name.trim() == node.name.trim() || node.role == Role::Main)
        };
        let message = if landmarks[..index].iter().any(|other| is_like(other)) {
            match node.role {
                Role::Main => format!(
                    "{} is a second main region, and a surface has one",
                    describe(node)
                ),
                _ => format!(
                    "{} is a region like one before it, so a reader jumping between regions cannot tell them apart: name each for what it holds, or make it no region",
                    describe(node)
                ),
            }
        } else if let Some(outer) = around(snapshot, node)
            .find(|outer| is_landmark(outer))
            .filter(|outer| !may_hold(&outer.role, &node.role))
        {
            format!(
                "{} is a region of the whole surface and stands inside {}",
                describe(node),
                describe(outer)
            )
        } else {
            continue;
        };
        out.push(Violation::new(Rule::Landmark, message, Some(node.rect)));
    }
}

/// Whether a landmark of role `inner` may stand in one of role `outer`: the main region, the banner and the closing one are the whole surface's, and what complements it stands beside those or inside the main one.
fn may_hold(outer: &Role, inner: &Role) -> bool {
    match inner {
        Role::Main | Role::Banner | Role::ContentInfo => false,
        Role::Complementary => *outer == Role::Main,
        _ => true,
    }
}

#[cfg(all(test, feature = "previews"))]
#[path = "structure.test.rs"]
mod tests;
