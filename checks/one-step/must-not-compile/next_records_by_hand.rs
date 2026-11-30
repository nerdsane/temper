//! A second interpreter's next records: `Moved` is what a commit takes, and only the step makes one.
pub fn third_interpreter() -> temper_step::Moved {
    temper_step::Moved {
        next: temper_step::ActorRecords::new(),
        written: Vec::new(),
        follow_ons: Vec::new(),
        declared: 0,
    }
}
