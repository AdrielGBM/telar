//! [`Kept`]: what is made for a devtools panel alone.

/// Something only a devtools panel reads: made where panels are kept, and nothing at all in a build without the devtools, neither the value nor the room for it.
///
/// It is for what has to be put by before a panel asks: the name a move is told by, the state something was in before it changed. The entries of a panel's history need none of it, since what builds one is only called where it is kept.
///
/// ```
/// use telar_ui_tree::Kept;
///
/// let before = Kept::new(|| String::from("Inbox"));
/// before.read(|page| println!("it was {page}"));
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Kept<T> {
    #[cfg(feature = "panels")]
    value: T,
    #[cfg(not(feature = "panels"))]
    value: std::marker::PhantomData<T>,
}

impl<T> Kept<T> {
    /// Keeps what `make` answers, which is not called in a build without the devtools.
    pub fn new(make: impl FnOnce() -> T) -> Self {
        #[cfg(feature = "panels")]
        let value = make();
        #[cfg(not(feature = "panels"))]
        let value = {
            drop(make);
            std::marker::PhantomData
        };
        Self { value }
    }

    /// Hands the value to `read`, which is not called where none is kept.
    pub fn read(&self, read: impl FnOnce(&T)) {
        #[cfg(feature = "panels")]
        read(&self.value);
        #[cfg(not(feature = "panels"))]
        drop(read);
    }
}

#[cfg(test)]
#[path = "kept.test.rs"]
mod tests;
