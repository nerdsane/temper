//! Prints what each assertion backend heard from actual runs of the simulator, for
//! `checks/45-assertion-backends`. Exits 1 if the library or its backends break a rule of C-10.
#![forbid(unsafe_code)]

fn main() -> Result<(), String> {
    let report = temper_sim::assertions::report::run();
    for line in report.lines.iter().chain(&report.broken) {
        println!("{line}");
    }
    if report.broken.is_empty() {
        Ok(())
    } else {
        Err(format!("{} rules broken", report.broken.len()))
    }
}
