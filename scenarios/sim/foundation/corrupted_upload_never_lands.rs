//! covers = ["C-09"]
//! route = "dst"
//!
//! An upload's bytes are damaged on the way, its checksum left as it was, also during a recovery. The
//! bucket refuses it as S3 does, the real uploader tries again, and later restores hold every answered
//! write. The simulator checks at each landing that what landed is not the damage.
use super::fault_list::look;
use crate::Ending;
use temper_sim::{FaultKind, Options, Window};

const SEEDS: u64 = 8;
const ACTORS_EACH: usize = 1;

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![FaultKind::CorruptedUpload, FaultKind::CrashRestart],
        rates: vec![(FaultKind::CorruptedUpload, 100), (FaultKind::CrashRestart, 30)],
        steps: 1_500,
        ..Options::default()
    };
    let seen = match look(seed, SEEDS, ACTORS_EACH, &options) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    let checked = if !seen.fired(FaultKind::CorruptedUpload) {
        Err("no upload was damaged".to_owned())
    } else if seen.sustained.damaged_refused == 0 {
        Err("no damaged upload reached the bucket".to_owned())
    } else if !seen.upload_retried() {
        Err("the uploader never tried again".to_owned())
    } else if !seen.landed(FaultKind::CorruptedUpload, Window::Recovery) {
        Err("no upload was damaged during a recovery".to_owned())
    } else if seen.restores_checked == 0 {
        Err("no restore looked for an answered write".to_owned())
    } else {
        Ok(())
    };
    seen.ending(checked)
}
