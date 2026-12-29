//! Fields that published JSON leaves out but a compiler cache must keep.
//!
//! Mark such a field with `#[serde(default, skip_serializing_if = "...::private_fields::omitted")]`.
//! Unlike `#[serde(skip)]`, the field survives a round trip through [`with_private_fields`].
use std::cell::Cell;

thread_local! {
    static INCLUDED: Cell<bool> = const { Cell::new(false) };
}

/// Whether serialization on this thread leaves out private fields. The value itself is not used.
pub fn omitted<T: ?Sized>(_: &T) -> bool {
    !INCLUDED.with(Cell::get)
}

/// Runs `serialize` so that private fields are written.
pub fn with_private_fields<T>(serialize: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            INCLUDED.with(|included| included.set(self.0));
        }
    }
    let _restore = Restore(INCLUDED.with(|included| included.replace(true)));
    serialize()
}
