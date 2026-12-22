//! The stop of the runtime (13-12-2026). A source that keeps its outputs at
//! its own stop (`on_stop: hold`) puts them in the safe state when the whole
//! runtime stops: nobody commands them after that.

use std::sync::atomic::{AtomicBool, Ordering};

static IN_PROGRESS: AtomicBool = AtomicBool::new(false);

/// The runtime starts to stop. Called once, at the stop signal.
pub fn begin() {
    IN_PROGRESS.store(true, Ordering::SeqCst);
}

/// True after [`begin`].
pub fn in_progress() -> bool {
    IN_PROGRESS.load(Ordering::SeqCst)
}
