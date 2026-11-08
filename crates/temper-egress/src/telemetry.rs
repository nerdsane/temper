//! The telemetry writer (S-DOOR-09): what reaches the exporter is a typed view's bytes, so a secret is
//! in telemetry only as its handle.

use core::convert::Infallible;

use temper_ir::views::{View, ViewWriter};

/// Hands each view's bytes to `Export`, which sends them on through the client.
pub struct TelemetryWriter<Export> {
    export: Export,
}

impl<Export: FnMut(Vec<u8>)> TelemetryWriter<Export> {
    pub fn to(export: Export) -> Self {
        Self { export }
    }
}

impl<Export: FnMut(Vec<u8>)> ViewWriter for TelemetryWriter<Export> {
    type Failed = Infallible;

    fn write(&mut self, view: &View<'_>) -> Result<(), Infallible> {
        (self.export)(view.encoded());
        Ok(())
    }
}
