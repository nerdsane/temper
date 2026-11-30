//@ compile-flags: --crate-type=lib

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn os_thread() {
    std::thread::spawn(|| {});
    //~^ ERROR: call to nondeterministic `std::thread::spawn`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn async_task() {
    tokio::spawn(async {});
    //~^ ERROR: call to nondeterministic `tokio::spawn`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn every_other_thread() {
    let _ = std::thread::Builder::new().spawn(|| {});
    //~^ ERROR: call to nondeterministic `std::thread::Builder::spawn`
    std::thread::scope(|scope| {
        scope.spawn(|| {});
        //~^ ERROR: call to nondeterministic `std::thread::Scope::<'scope, 'env>::spawn`
        let _ = std::thread::Builder::new().spawn_scoped(scope, || {});
        //~^ ERROR: call to nondeterministic `std::thread::scoped::<impl std::thread::Builder>::spawn_scoped`
    });
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn every_other_task(
    handle: &tokio::runtime::Handle,
    runtime: &tokio::runtime::Runtime,
    set: &mut tokio::task::JoinSet<()>,
    local: &tokio::task::LocalSet,
) {
    tokio::task::spawn(async {});
    //~^ ERROR: call to nondeterministic `tokio::spawn`
    tokio::task::spawn_blocking(|| {});
    //~^ ERROR: call to nondeterministic `tokio::task::spawn_blocking`
    tokio::task::spawn_local(async {});
    //~^ ERROR: call to nondeterministic `tokio::task::spawn_local`
    handle.spawn(async {});
    //~^ ERROR: call to nondeterministic `tokio::runtime::Handle::spawn`
    handle.spawn_blocking(|| {});
    //~^ ERROR: call to nondeterministic `tokio::runtime::Handle::spawn_blocking`
    runtime.spawn(async {});
    //~^ ERROR: call to nondeterministic `tokio::runtime::Runtime::spawn`
    runtime.spawn_blocking(|| {});
    //~^ ERROR: call to nondeterministic `tokio::runtime::Runtime::spawn_blocking`
    set.spawn(async {});
    //~^ ERROR: call to nondeterministic `tokio::task::JoinSet::<T>::spawn`
    set.spawn_on(async {}, handle);
    //~^ ERROR: call to nondeterministic `tokio::task::JoinSet::<T>::spawn_on`
    set.spawn_local(async {});
    //~^ ERROR: call to nondeterministic `tokio::task::JoinSet::<T>::spawn_local`
    set.spawn_local_on(async {}, local);
    //~^ ERROR: call to nondeterministic `tokio::task::JoinSet::<T>::spawn_local_on`
    set.spawn_blocking(|| {});
    //~^ ERROR: call to nondeterministic `tokio::task::JoinSet::<T>::spawn_blocking`
    set.spawn_blocking_on(|| {}, handle);
    //~^ ERROR: call to nondeterministic `tokio::task::JoinSet::<T>::spawn_blocking_on`
    local.spawn_local(async {});
    //~^ ERROR: call to nondeterministic `tokio::task::LocalSet::spawn_local`
}
