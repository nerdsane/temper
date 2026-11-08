// Stands in for a runtime crate that holds a real clock beside the seams of its simulation.
#![crate_type = "lib"]

pub struct Process;

pub struct Now;
impl Now {
    pub fn sample() -> Self {
        Self
    }
}
