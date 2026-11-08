//! Each of these starts a thread or a task. Does the determinism linter see them?
use tokio::runtime::{Handle, Runtime};
use tokio::task::{JoinSet, LocalSet};

pub fn std_spawn() {
    std::thread::spawn(|| {});
}
pub fn std_builder() {
    let _ = std::thread::Builder::new().spawn(|| {});
}
pub fn std_builder_scoped() {
    std::thread::scope(|s| {
        let _ = std::thread::Builder::new().spawn_scoped(s, || {});
    });
}
pub fn std_scope() {
    std::thread::scope(|s| {
        s.spawn(|| {});
    });
}
pub fn tokio_spawn() {
    tokio::spawn(async {});
}
pub fn tokio_task_spawn() {
    tokio::task::spawn(async {});
}
pub fn tokio_blocking() {
    tokio::task::spawn_blocking(|| {});
}
pub fn tokio_local() {
    tokio::task::spawn_local(async {});
}
pub fn handle_spawn(h: &Handle) {
    h.spawn(async {});
}
pub fn handle_blocking(h: &Handle) {
    h.spawn_blocking(|| {});
}
pub fn runtime_spawn(r: &Runtime) {
    r.spawn(async {});
}
pub fn runtime_blocking(r: &Runtime) {
    r.spawn_blocking(|| {});
}
pub fn set_spawn(s: &mut JoinSet<()>) {
    s.spawn(async {});
}
pub fn set_blocking(s: &mut JoinSet<()>) {
    s.spawn_blocking(|| {});
}
pub fn local_set(s: &LocalSet) {
    s.spawn_local(async {});
}
