//! What no app's input can do to the kernel (C-03), on the real machine, the real loader and the real readers.
use crate::Entry;

mod app_input_crashes_nothing;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "app_input_crashes_nothing",
    run: app_input_crashes_nothing::run,
}];
