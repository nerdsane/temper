//! A protocol step as one line of text, and back. C-11 asks for the logs QA runs write on a live cluster
//! to be checked as the simulator's traces are: a log is these lines, and it is replayed through the
//! same [`Protocol`], by `replay` here. Adding a step adds one arm to each of the two functions.
//!
//! A line is the step's name and `field=value` pairs. An actor's name and a message's target are
//! written with `%` for whatever would break a line, as the bucket's keys write them.
use crate::protocol::{
    Down, EpochRecord, Heard, Hold, Holder, Illegal, LetGo, Load, Protocol, ProtocolStep, ReadId, Says, Sent,
};
use std::collections::BTreeMap;
use std::fmt::Write;

fn text(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}
fn untext(written: &str) -> Result<String, String> {
    let mut bytes = vec![];
    let mut rest = written.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let digit = |next: Option<u8>| next.and_then(|d| char::from(d).to_digit(16));
            let (high, low) = (digit(rest.next()), digit(rest.next()));
            let value = high.zip(low).map(|(high, low)| high * 16 + low);
            bytes.push(value.and_then(|v| u8::try_from(v).ok()).ok_or("a bad % in a name")?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).map_err(|_| "a name that is not text".to_owned())
}
const fn holder_of(holder: Holder) -> (u64, u64) {
    (holder.node, holder.boot)
}
fn hold_text(hold: &Hold) -> String {
    let (node, boot) = holder_of(hold.holder);
    format!("{node}.{boot}.{}.{}", hold.epoch, text(&hold.actor))
}
fn holder_text(holder: Holder) -> String {
    let (node, boot) = holder_of(holder);
    format!("{node}.{boot}")
}
fn record_text(record: EpochRecord) -> String {
    let owner = record.owner.map_or_else(|| "none".to_owned(), holder_text);
    format!("{owner}.{}", record.epoch)
}
fn read_text(read: ReadId) -> String {
    format!("{}.{}", holder_text(read.reader), read.sequence)
}
fn says_text(says: Says) -> String {
    format!("{}.{}", if says.error { "error" } else { "reply" }, says.digest)
}
fn optional(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}
fn list(values: &[u64]) -> String {
    let texts: Vec<String> = values.iter().map(u64::to_string).collect();
    texts.join(",")
}

/// One step, as a line.
#[must_use]
pub fn line_of(step: &ProtocolStep) -> String {
    match step {
        ProtocolStep::Transition => "Transition".to_owned(),
        ProtocolStep::Crash { node, how } => {
            let how = if *how == Down::Died { "died" } else { "stopped" };
            format!("Crash node={node} how={how}")
        }
        ProtocolStep::EpochWritten { actor, record } => {
            format!("EpochWritten actor={} record={}", text(actor), record_text(*record))
        }
        ProtocolStep::Preloaded { actor, record, areas } => {
            let areas: Vec<String> = areas.iter().map(|(epoch, files)| format!("{epoch}.{files}")).collect();
            let areas = if areas.is_empty() {
                "-".to_owned()
            } else {
                areas.join(",")
            };
            format!(
                "Preloaded actor={} record={} areas={areas}",
                text(actor),
                record_text(*record)
            )
        }
        ProtocolStep::Acquire { hold } => format!("Acquire hold={}", hold_text(hold)),
        ProtocolStep::Recover { hold, load } => {
            let load = match load {
                Load::New => "new".to_owned(),
                Load::Reused => "reused".to_owned(),
                Load::Restored { from, through } => format!("{from}.{through}"),
            };
            format!("Recover hold={} load={load}", hold_text(hold))
        }
        ProtocolStep::Request { hold, message, rows } => format!(
            "Request hold={} message={message} rows={}",
            hold_text(hold),
            optional(*rows)
        ),
        ProtocolStep::StartFire { hold, rows } => {
            format!("StartFire hold={} rows={}", hold_text(hold), optional(*rows))
        }
        ProtocolStep::Fires {
            hold,
            timer,
            deadline,
            now,
        } => format!(
            "Fires hold={} timer={} deadline={} now={now}",
            hold_text(hold),
            text(timer),
            optional(*deadline)
        ),
        ProtocolStep::RunEnds { hold } => format!("RunEnds hold={}", hold_text(hold)),
        ProtocolStep::Commit { hold, in_run, after } => {
            format!("Commit hold={} in_run={in_run} after={after}", hold_text(hold))
        }
        ProtocolStep::Stage {
            hold,
            ticket,
            message,
            commit,
            database,
            sends,
        } => {
            let sends: Vec<String> = sends
                .iter()
                .map(|sent| format!("{}.{}", sent.id, text(&sent.to)))
                .collect();
            format!(
                "Stage hold={} ticket={ticket} message={} commit={commit} database={} sends={}",
                hold_text(hold),
                optional(*message),
                optional(*database),
                sends.join(",")
            )
        }
        ProtocolStep::StageFile {
            hold,
            file,
            snapshot,
            commit,
        } => format!(
            "StageFile hold={} file={file} snapshot={snapshot} commit={commit}",
            hold_text(hold)
        ),
        ProtocolStep::Bind { hold, ticket, file } => {
            format!("Bind hold={} ticket={ticket} file={file}", hold_text(hold))
        }
        ProtocolStep::StoreReceive {
            hold,
            file,
            snapshot,
            commit,
        } => format!(
            "StoreReceive hold={} file={file} snapshot={snapshot} commit={}",
            hold_text(hold),
            optional(*commit)
        ),
        ProtocolStep::Durable { hold, file } => format!("Durable hold={} file={file}", hold_text(hold)),
        ProtocolStep::ReadEpochRecord { read, actor, found } => format!(
            "ReadEpochRecord read={} actor={} found={}",
            read_text(*read),
            text(actor),
            found.map_or_else(|| "-".to_owned(), record_text)
        ),
        ProtocolStep::Recheck { hold, read, tickets } => format!(
            "Recheck hold={} read={} tickets={}",
            hold_text(hold),
            read_text(*read),
            list(tickets)
        ),
        ProtocolStep::Answer { node, message, says } => {
            format!("Answer node={node} message={message} says={}", says_text(*says))
        }
        ProtocolStep::SendLeaves { node, actor, sent } => format!(
            "SendLeaves node={node} actor={} sent={}.{}",
            text(actor),
            sent.id,
            text(&sent.to)
        ),
        ProtocolStep::WireAnswer { node, stream, says } => {
            format!("WireAnswer node={node} stream={stream} says={}", says_text(*says))
        }
        ProtocolStep::CallerHears { node, says, from } => {
            let from = match from {
                Heard::Here => "here".to_owned(),
                Heard::Wire(stream) => stream.to_string(),
            };
            format!("CallerHears node={node} says={} from={from}", says_text(*says))
        }
        ProtocolStep::Unload { node, actor, how } => {
            let how = match how {
                LetGo::Lost => "lost",
                LetGo::Evicted => "evicted",
                LetGo::HandedOff => "handed-off",
            };
            format!("Unload node={node} actor={} how={how}", text(actor))
        }
    }
}

/// The fields of one line.
struct Fields<'a>(BTreeMap<&'a str, &'a str>);
impl<'a> Fields<'a> {
    fn get(&self, name: &str) -> Result<&'a str, String> {
        self.0.get(name).copied().ok_or_else(|| format!("no field {name}"))
    }
    fn number(&self, name: &str) -> Result<u64, String> {
        number(self.get(name)?)
    }
    fn truth(&self, name: &str) -> Result<bool, String> {
        match self.get(name)? {
            "true" => Ok(true),
            "false" => Ok(false),
            other => Err(format!("{name}={other} is neither true nor false")),
        }
    }
    fn optional(&self, name: &str) -> Result<Option<u64>, String> {
        match self.get(name)? {
            "-" => Ok(None),
            value => number(value).map(Some),
        }
    }
    fn hold(&self) -> Result<Hold, String> {
        let written = self.get("hold")?;
        let mut parts = written.splitn(4, '.');
        let mut next = || parts.next().ok_or_else(|| format!("a short hold: {written}"));
        let holder = Holder {
            node: number(next()?)?,
            boot: number(next()?)?,
        };
        let epoch = number(next()?)?;
        let actor = untext(next()?)?;
        Ok(Hold { holder, actor, epoch })
    }
    fn actor(&self) -> Result<String, String> {
        untext(self.get("actor")?)
    }
    fn says(&self) -> Result<Says, String> {
        let written = self.get("says")?;
        let (kind, digest) = written
            .split_once('.')
            .ok_or_else(|| format!("a bad says: {written}"))?;
        let error = match kind {
            "error" => true,
            "reply" => false,
            other => return Err(format!("a caller is told neither a reply nor an error: {other}")),
        };
        Ok(Says {
            error,
            digest: number(digest)?,
        })
    }
    fn read(&self) -> Result<ReadId, String> {
        let written = self.get("read")?;
        let mut parts = written.split('.');
        let mut next = || parts.next().ok_or_else(|| format!("a short read: {written}"));
        Ok(ReadId {
            reader: Holder {
                node: number(next()?)?,
                boot: number(next()?)?,
            },
            sequence: number(next()?)?,
        })
    }
}
fn number(written: &str) -> Result<u64, String> {
    written.parse().map_err(|_| format!("{written} is not a number"))
}
fn record_from(written: &str) -> Result<EpochRecord, String> {
    let parts: Vec<&str> = written.split('.').collect();
    match parts.as_slice() {
        ["none", epoch] => Ok(EpochRecord {
            owner: None,
            epoch: number(epoch)?,
        }),
        [node, boot, epoch] => Ok(EpochRecord {
            owner: Some(Holder {
                node: number(node)?,
                boot: number(boot)?,
            }),
            epoch: number(epoch)?,
        }),
        _ => Err(format!("a bad record: {written}")),
    }
}
fn sent_from(written: &str) -> Result<Sent, String> {
    let (id, to) = written
        .split_once('.')
        .ok_or_else(|| format!("a bad send: {written}"))?;
    Ok(Sent {
        id: number(id)?,
        to: untext(to)?,
    })
}

/// One line, as a step.
pub fn step_of(line: &str) -> Result<ProtocolStep, String> {
    let mut words = line.split(' ');
    let name = words.next().unwrap_or_default();
    let fields = Fields(words.filter_map(|word| word.split_once('=')).collect());
    Ok(match name {
        "Transition" => ProtocolStep::Transition,
        "Crash" => ProtocolStep::Crash {
            node: fields.number("node")?,
            how: match fields.get("how")? {
                "died" => Down::Died,
                "stopped" => Down::Stopped,
                other => return Err(format!("no crash is called how={other}")),
            },
        },
        "EpochWritten" => ProtocolStep::EpochWritten {
            actor: fields.actor()?,
            record: record_from(fields.get("record")?)?,
        },
        "Preloaded" => ProtocolStep::Preloaded {
            actor: fields.actor()?,
            record: record_from(fields.get("record")?)?,
            areas: match fields.get("areas")? {
                "-" => vec![],
                areas => areas
                    .split(',')
                    .map(|area| {
                        let (epoch, files) = area.split_once('.').ok_or(format!("no area is {area}"))?;
                        Ok((number(epoch)?, number(files)?))
                    })
                    .collect::<Result<_, String>>()?,
            },
        },
        "Acquire" => ProtocolStep::Acquire { hold: fields.hold()? },
        "Recover" => ProtocolStep::Recover {
            hold: fields.hold()?,
            load: match fields.get("load")? {
                "new" => Load::New,
                "reused" => Load::Reused,
                restored => {
                    let (from, through) = restored
                        .split_once('.')
                        .ok_or_else(|| format!("a bad load: {restored}"))?;
                    Load::Restored {
                        from: number(from)?,
                        through: number(through)?,
                    }
                }
            },
        },
        "Request" => ProtocolStep::Request {
            hold: fields.hold()?,
            message: fields.number("message")?,
            rows: fields.optional("rows")?,
        },
        "StartFire" => ProtocolStep::StartFire {
            hold: fields.hold()?,
            rows: fields.optional("rows")?,
        },
        "Fires" => ProtocolStep::Fires {
            hold: fields.hold()?,
            timer: untext(fields.get("timer")?)?,
            deadline: fields.optional("deadline")?,
            now: fields.number("now")?,
        },
        "RunEnds" => ProtocolStep::RunEnds { hold: fields.hold()? },
        "Commit" => ProtocolStep::Commit {
            hold: fields.hold()?,
            in_run: fields.number("in_run")?,
            after: fields.number("after")?,
        },
        "Stage" => ProtocolStep::Stage {
            hold: fields.hold()?,
            ticket: fields.number("ticket")?,
            message: fields.optional("message")?,
            commit: fields.number("commit")?,
            database: fields.optional("database")?,
            sends: match fields.get("sends")? {
                "" => vec![],
                sends => sends.split(',').map(sent_from).collect::<Result<_, _>>()?,
            },
        },
        "StageFile" => ProtocolStep::StageFile {
            hold: fields.hold()?,
            file: fields.number("file")?,
            snapshot: fields.truth("snapshot")?,
            commit: fields.number("commit")?,
        },
        "Bind" => ProtocolStep::Bind {
            hold: fields.hold()?,
            ticket: fields.number("ticket")?,
            file: fields.number("file")?,
        },
        "StoreReceive" => ProtocolStep::StoreReceive {
            hold: fields.hold()?,
            file: fields.number("file")?,
            snapshot: fields.truth("snapshot")?,
            commit: fields.optional("commit")?,
        },
        "Durable" => ProtocolStep::Durable {
            hold: fields.hold()?,
            file: fields.number("file")?,
        },
        "ReadEpochRecord" => ProtocolStep::ReadEpochRecord {
            read: fields.read()?,
            actor: fields.actor()?,
            found: match fields.get("found")? {
                "-" => None,
                record => Some(record_from(record)?),
            },
        },
        "Recheck" => ProtocolStep::Recheck {
            hold: fields.hold()?,
            read: fields.read()?,
            tickets: match fields.get("tickets")? {
                "" => vec![],
                tickets => tickets.split(',').map(number).collect::<Result<_, _>>()?,
            },
        },
        "Answer" => ProtocolStep::Answer {
            node: fields.number("node")?,
            message: fields.number("message")?,
            says: fields.says()?,
        },
        "SendLeaves" => ProtocolStep::SendLeaves {
            node: fields.number("node")?,
            actor: fields.actor()?,
            sent: sent_from(fields.get("sent")?)?,
        },
        "WireAnswer" => ProtocolStep::WireAnswer {
            node: fields.number("node")?,
            stream: fields.number("stream")?,
            says: fields.says()?,
        },
        "CallerHears" => ProtocolStep::CallerHears {
            node: fields.number("node")?,
            says: fields.says()?,
            from: match fields.get("from")? {
                "here" => Heard::Here,
                stream => Heard::Wire(number(stream)?),
            },
        },
        "Unload" => ProtocolStep::Unload {
            node: fields.number("node")?,
            actor: fields.actor()?,
            how: match fields.get("how")? {
                "lost" => LetGo::Lost,
                "evicted" => LetGo::Evicted,
                "handed-off" => LetGo::HandedOff,
                other => return Err(format!("no unload is called how={other}")),
            },
        },
        other => return Err(format!("no step is called {other:?}")),
    })
}

/// Why a log was not accepted.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// This line is not a step.
    Unreadable { line: usize, why: String },
    /// This line is a step the protocol does not allow.
    Illegal { line: usize, illegal: Illegal },
}

/// A log, replayed through a fresh copy of the protocol, as a run's own steps are. Returns how many
/// steps of each kind it judged, as a run reports them.
pub fn replay(log: &str) -> Result<BTreeMap<&'static str, u64>, Refused> {
    let mut protocol = Protocol::default();
    for (at, line) in log.lines().enumerate() {
        let line_number = at + 1;
        let step = step_of(line).map_err(|why| Refused::Unreadable { line: line_number, why })?;
        protocol.take_step(&step).map_err(|illegal| Refused::Illegal {
            line: line_number,
            illegal,
        })?;
    }
    Ok(protocol.taken())
}
