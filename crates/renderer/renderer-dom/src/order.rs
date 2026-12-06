//! Putting an element's children in the order a frame wants without moving the one that holds the document's focus.
//!
//! Moving an element is taking it out of the document and putting it back, and a browser takes focus off an element the moment it leaves: the element is announced again when focus returns, over whatever a reader was being told. So when the focused row of a list moves, it stays where it is and its siblings are moved around it.

/// Which of the wanted children stay where they are: a longest run of them already in the wanted order, always including the one at `held`, so that every other child is moved around it and as few as possible move.
///
/// `positions[i]` is where the `i`th wanted child stands among the parent's children now, or `None` when it is not one of them. `held` is the index of the wanted child holding the document's focus, which has to be one of them.
pub(crate) fn staying(positions: &[Option<usize>], held: Option<usize>) -> Vec<bool> {
    let pinned = held.and_then(|index| Some((index, positions.get(index).copied()??)));
    let candidates: Vec<(usize, usize)> = positions
        .iter()
        .enumerate()
        .filter_map(|(index, position)| Some((index, (*position)?)))
        .filter(|&(index, position)| match pinned {
            Some((pinned, at)) => (index < pinned) == (position < at),
            None => true,
        })
        .collect();
    let mut ends: Vec<usize> = Vec::new();
    let mut previous: Vec<Option<usize>> = vec![None; candidates.len()];
    for (candidate, &(_, position)) in candidates.iter().enumerate() {
        let length = ends.partition_point(|&end| candidates[end].1 < position);
        previous[candidate] = length.checked_sub(1).map(|shorter| ends[shorter]);
        match ends.get_mut(length) {
            Some(end) => *end = candidate,
            None => ends.push(candidate),
        }
    }
    let mut stays = vec![false; positions.len()];
    let mut at = ends.last().copied();
    while let Some(candidate) = at {
        stays[candidates[candidate].0] = true;
        at = previous[candidate];
    }
    stays
}

/// Makes `wanted` the children of `parent`, in that order and nothing else, moving as few of them as it can and never the one that holds the document's focus.
///
/// A node holding focus can still have to leave: one this parent no longer holds, or one wanted here that is now in another parent. `leaving` is handed each such node just before it is taken out of where it is.
#[cfg(target_arch = "wasm32")]
pub(crate) fn arrange(
    parent: &web_sys::Node,
    wanted: &[web_sys::Node],
    mut leaving: impl FnMut(&web_sys::Node),
) {
    let list = parent.child_nodes();
    let children: Vec<web_sys::Node> = (0..list.length())
        .filter_map(|index| list.item(index))
        .collect();
    let in_order = children.len() == wanted.len()
        && children
            .iter()
            .zip(wanted)
            .all(|(child, want)| child.is_same_node(Some(want)));
    if in_order {
        return;
    }
    let active = parent
        .owner_document()
        .and_then(|document| document.active_element());
    let focused_child = active
        .as_ref()
        .and_then(|active| child_holding(parent, active));
    let index_of = js_sys::Map::new();
    for (index, want) in wanted.iter().enumerate() {
        index_of.set(want, &wasm_bindgen::JsValue::from(index as u32));
    }
    let index_in = |node: &web_sys::Node| index_of.get(node).as_f64().map(|index| index as usize);
    let held = focused_child.as_ref().and_then(index_in);
    let mut positions = vec![None; wanted.len()];
    for (position, child) in children.iter().enumerate() {
        match index_in(child) {
            Some(index) => positions[index] = Some(position),
            None => {
                if focused_child.as_ref() == Some(child) {
                    leaving(child);
                }
                let _ = parent.remove_child(child);
            }
        }
    }
    let stays = staying(&positions, held);
    let mut next: Option<&web_sys::Node> = None;
    for ((want, stays), position) in wanted.iter().zip(stays).zip(&positions).rev() {
        if !stays {
            let arriving_with_focus = position.is_none()
                && active
                    .as_ref()
                    .is_some_and(|active| want.contains(Some(active)));
            if arriving_with_focus {
                leaving(want);
            }
            let _ = parent.insert_before(want, next);
        }
        next = Some(want);
    }
}

/// The child of `parent` that is or holds `element`, if `element` is inside `parent` at all.
#[cfg(target_arch = "wasm32")]
fn child_holding(parent: &web_sys::Node, element: &web_sys::Element) -> Option<web_sys::Node> {
    let mut node: web_sys::Node = element.clone().into();
    loop {
        let up = node.parent_node()?;
        if up.is_same_node(Some(parent)) {
            return Some(node);
        }
        node = up;
    }
}

#[cfg(test)]
#[path = "order.test.rs"]
mod tests;
