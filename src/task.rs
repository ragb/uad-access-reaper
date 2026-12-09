//! Background work.
//!
//! The UA control server is serviced by REAPER's main thread: while that thread waits, the
//! server cannot answer (tested 2026-12-09 by suspending REAPER's main thread: connections
//! timed out). So nothing on the main thread may wait for the server. Network work runs on a
//! worker thread, and its result is handed back to the main thread from REAPER's timer.

use crate::host;
use std::cell::RefCell;
use std::sync::mpsc::{self, TryRecvError};

type Poll = Box<dyn FnMut() -> bool>;

thread_local! {
    static TASKS: RefCell<Vec<Poll>> = const { RefCell::new(Vec::new()) };
}

/// Run `work` on a new thread; when it finishes, run `done` with its result on the main
/// thread (from `poll`).
pub fn spawn<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)));
    });
    let mut done = Some(done);
    let poll: Poll = Box::new(move || match rx.try_recv() {
        Ok(Ok(v)) => {
            if let Some(d) = done.take() {
                d(v);
            }
            true
        }
        Ok(Err(p)) => {
            let what = crate::panic_text(&p);
            host::log(&format!("worker panic: {what}"));
            host::speak(&format!("UAD Access hit an internal error: {what}"));
            true
        }
        Err(TryRecvError::Empty) => false,
        Err(TryRecvError::Disconnected) => true,
    });
    TASKS.with(|t| t.borrow_mut().push(poll));
}

/// Called from REAPER's timer: finish whatever work has completed.
pub fn poll() {
    let mut tasks = TASKS.with(|t| std::mem::take(&mut *t.borrow_mut()));
    if tasks.is_empty() {
        return;
    }
    // `done` callbacks may start new tasks, so they run outside the borrow.
    tasks.retain_mut(|f| !f());
    TASKS.with(|t| {
        let mut t = t.borrow_mut();
        tasks.append(&mut t);
        *t = tasks;
    });
}
