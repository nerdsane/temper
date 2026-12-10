//! The telemetry writer (S-DOOR-09): what reaches the exporter is a typed view, written here as one OTLP span in
//! OTLP/HTTP's JSON, so a secret is in telemetry only as its handle.
//!
//! A view's words name the span: `what` is its name, a `Trace` field labelled `trace_id` its trace, `Span` fields
//! labelled `span_id` and `parent_span_id` its own id and its parent's, and `Number` fields labelled `start_unix_nano`
//! and `end_unix_nano` its times. Its name is `what`, then each field labelled `name` after a space; one labelled `title`
//! takes `what`'s place and one labelled `name.` follows after a dot, so a move reads `<Record>.<action>` and an egress call
//! `egress <destination> <method> <status>`. `what` is also its `temper.span` attribute, the kind a reduced span keeps. A
//! `Flag` labelled `error` that is true marks the span's status an error. Every other field is one of its attributes, by
//! its label. Nothing here is a field's value but what the view's typed forms show.

use core::convert::Infallible;
use core::fmt::Write;

use temper_ir::views::{Shown, View, ViewWriter};

/// Hands each view's bytes, one OTLP span in its JSON, to `Export`.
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
        // A JSON string of these words: each quote, backslash and control character escaped.
        let quoted = |words: &str, out: &mut String| {
            out.push('"');
            for one in words.chars() {
                match one {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    one if one.is_control() => {
                        let _written = write!(out, "\\u{:04x}", u32::from(one));
                    }
                    one => out.push(one),
                }
            }
            out.push('"');
        };
        let mut name = String::from(view.what);
        for (label, shown) in view.fields {
            let words = match shown {
                Shown::Name(name) => name.as_str().to_owned(),
                Shown::Id(id) => id.as_str().to_owned(),
                Shown::Number(number) => number.to_string(),
                Shown::SecretHandle(_) | Shown::Flag(_) | Shown::Trace(_) | Shown::SpanId(_) => continue,
            };
            match *label {
                "title" => name = words,
                "name" => {
                    name.push(' ');
                    name.push_str(&words);
                }
                "name." => {
                    name.push('.');
                    name.push_str(&words);
                }
                _ => {}
            }
        }
        let mut span = String::from("{\"name\":");
        quoted(&name, &mut span);
        span.push_str(",\"kind\":1");
        let mut attributes = String::from("{\"key\":\"temper.span\",\"value\":{\"stringValue\":");
        quoted(view.what, &mut attributes);
        attributes.push_str("}}");
        for (label, shown) in view.fields {
            let own = match (*label, shown) {
                ("trace_id", Shown::Trace(id)) => Some(("traceId", id.to_string())),
                ("span_id", Shown::SpanId(id)) => Some(("spanId", id.to_string())),
                ("parent_span_id", Shown::SpanId(id)) => Some(("parentSpanId", id.to_string())),
                ("start_unix_nano", Shown::Number(at)) => Some(("startTimeUnixNano", at.to_string())),
                ("end_unix_nano", Shown::Number(at)) => Some(("endTimeUnixNano", at.to_string())),
                _ => None,
            };
            if let Some((key, value)) = own {
                let _written = write!(span, ",\"{key}\":\"{value}\"");
                continue;
            }
            if let ("error", Shown::Flag(error)) = (*label, shown) {
                if *error {
                    span.push_str(",\"status\":{\"code\":2}");
                }
                continue;
            }
            if matches!(*label, "title" | "name" | "name.") {
                continue;
            }
            attributes.push(',');
            attributes.push_str("{\"key\":");
            quoted(label, &mut attributes);
            attributes.push_str(",\"value\":{");
            match shown {
                Shown::SecretHandle(handle) => {
                    attributes.push_str("\"stringValue\":");
                    quoted(&format!("secret:{}", handle.as_str()), &mut attributes);
                }
                Shown::Name(name) => {
                    attributes.push_str("\"stringValue\":");
                    quoted(name.as_str(), &mut attributes);
                }
                Shown::Id(id) => {
                    attributes.push_str("\"stringValue\":");
                    quoted(id.as_str(), &mut attributes);
                }
                Shown::Number(number) => {
                    let _written = write!(attributes, "\"intValue\":\"{number}\"");
                }
                Shown::Flag(flag) => {
                    let _written = write!(attributes, "\"boolValue\":{flag}");
                }
                Shown::Trace(id) => {
                    let _written = write!(attributes, "\"stringValue\":\"{id}\"");
                }
                Shown::SpanId(id) => {
                    let _written = write!(attributes, "\"stringValue\":\"{id}\"");
                }
            }
            attributes.push_str("}}");
        }
        let _written = write!(span, ",\"attributes\":[{attributes}]}}");
        let whole = format!(
            "{{\"resourceSpans\":[{{\"scopeSpans\":[{{\"scope\":{{\"name\":\"temper-v2\"}},\"spans\":[{span}]}}]}}]}}"
        );
        (self.export)(whole.into_bytes());
        Ok(())
    }
}
