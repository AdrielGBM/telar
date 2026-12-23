//! Where a collection says that it has nothing: the `status` it holds there all along, and the membership through which an [`empty_state`](crate::empty_state) shown in its place hands that status its title.

use telar::{
    Accessible, Children, Container, LayoutError, LayoutItem, LayoutStyle, Membership, Reactive,
    RwSignal, box_item, focus::Role, on_cleanup, signal, use_membership,
};

use crate::feedback::empty_state::empty_state::{EmptyStateProps, empty_state};
use crate::shared;
use telar::ControlSize;

/// The membership a collection builds what stands in place of its rows with: an [`empty_state`](crate::empty_state) built inside it hands its title to the collection's status, which says it, and draws it for the eye alone.
#[derive(Clone, Membership)]
pub(crate) struct EmptyStateHost(RwSignal<Option<Reactive<String>>>);

impl EmptyStateHost {
    /// The host the component being built stands in, if any.
    pub(crate) fn find() -> Option<Self> {
        use_membership::<Self>()
    }

    /// Hands the host's status `title` to say, until the empty state saying it is cleaned up.
    pub(crate) fn says(&self, title: Reactive<String>) {
        let words = self.0;
        words.set(Some(title));
        on_cleanup(move || words.set(None));
    }
}

/// What a collection of `size` with nothing in it shows: the `status` it says so in, there all along so a reader hears it as the last row goes, beside what `empty` builds while `nothing` reads true, else an [`empty_state`](crate::empty_state) titled `label`, else the localized `telar_components.nothing_to_show`. The status says the title of the empty state shown, and nothing while there is none.
pub(crate) fn hosted(
    size: ControlSize,
    nothing: impl Fn() -> bool + 'static,
    label: Option<Reactive<String>>,
    empty: Children,
) -> Result<(Box<dyn LayoutItem>, Box<dyn LayoutItem>), LayoutError> {
    let words: RwSignal<Option<Reactive<String>>> = signal(None);
    let host = EmptyStateHost(words);
    let shown = shared::shown_while(nothing, LayoutStyle::column(), move || {
        let built = empty.build_with_membership(host.clone())?;
        let content = match built.is_empty() {
            false => built,
            true => {
                let title = label.clone().unwrap_or_else(|| {
                    Reactive::of(|| crate::strings::text(crate::strings::NOTHING_TO_SHOW))
                });
                let fallback = Children::one(move || {
                    empty_state(
                        EmptyStateProps::props()
                            .title(title.clone())
                            .size(size)
                            .build(),
                    )
                });
                fallback.build_with_membership(host.clone())?
            }
        };
        let message = Container::new(LayoutStyle::column(), content)?;
        Ok(box_item(message))
    })?;
    let status = Container::new(LayoutStyle::column().absolute(), Vec::new())?
        .role(Role::Status)
        .a11y_label(move || words.get().map(|title| title.get()).unwrap_or_default());
    Ok((box_item(status), shown))
}
