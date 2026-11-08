//! The kernel's log writer (S-DOOR-09): one line on standard error for each typed view, so a secret is
//! in the log only as its handle. No kernel code writes a log line any other way.

use std::io::{self, Write};

use temper_ir::views::{View, ViewWriter};

pub struct LogWriter;

impl ViewWriter for LogWriter {
    type Failed = io::Error;

    fn write(&mut self, view: &View<'_>) -> Result<(), io::Error> {
        writeln!(io::stderr(), "{view}")
    }
}
