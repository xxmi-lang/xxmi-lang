//! Giving up on work that nobody waits for any more.

/// The caller's `keep_going` check said stop, so there is no result.
#[derive(Debug)]
pub struct Cancelled;

/// Runs work that can be cancelled to its end.
pub fn run_to_end<T>(work: impl FnOnce(&dyn Fn() -> bool) -> Result<T, Cancelled>) -> T {
    work(&|| true).expect("nothing asks this work to stop")
}
