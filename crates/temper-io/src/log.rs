use std::io::{self, Write};

use temper_ir::views::{View, ViewWriter};

pub struct LogWriter;

impl ViewWriter for LogWriter {
    type Failed = io::Error;

    fn write(&mut self, view: &View<'_>) -> Result<(), io::Error> {
        writeln!(io::stderr(), "{view}")
    }
}
