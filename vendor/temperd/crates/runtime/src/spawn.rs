//! Every place this crate starts a thread or a task. Deterministic code cannot do either,
//! so these are opt-outs from the determinism linter, and `scripts/check.sh` counts them.
use std::future::Future;
use std::io;
use std::thread::{Builder, JoinHandle};
use tokio::runtime::Handle;
use tokio::task;

/// Start a named thread.
#[expect(
    nondeterministic_thread_spawn,
    reason = "production needs real threads, and the simulator never runs this crate"
)]
pub fn thread<F>(name: String, f: F) -> io::Result<JoinHandle<()>>
where
    F: FnOnce() + Send + 'static,
{
    Builder::new().name(name).spawn(f)
}

/// Start a task on this runtime.
#[expect(
    nondeterministic_task_spawn,
    reason = "production needs real tasks, and the simulator never runs this crate"
)]
pub fn task<F>(on: &Handle, future: F) -> task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    on.spawn(future)
}
