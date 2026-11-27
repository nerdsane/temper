//! What a caller may ask an actor about a move, with nothing moved: whether its own check allows it now
//! (S-READ-03's `POST /api/authorize`, S-READ-02), and whether it repeats a committed key, which a route asks before it
//! refuses a request on what the version it serves says, so a retry that crossed a deploy still gets its first receipt
//! (S-COMMIT-03). Each reads the log as its handler sees it, and writes nothing.

use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;

use crate::MachineError;
use crate::commit::{MoveReply, MoveRequest, RefusedFor};
use crate::log::{Reader, put_bytes, put_position, read_position};

/// A move asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedMove {
    pub request: MoveRequest,
    /// It asks only whether this repeats a committed key.
    pub repeat_only: bool,
    /// The position of its app's control log its front read the pointer at (`crate::commit::Conditional::under`): zero
    /// for none.
    pub under: u64,
}

impl AskedMove {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'a', u8::from(self.repeat_only)];
        write_u64(self.under, &mut out);
        put_bytes(&self.request.to_bytes()?, &mut out)?;
        Ok(out)
    }

    /// Its form gained `under` on 27 November 2026 with no reader for the form before it: it is asked, never journaled,
    /// stored or put in a delivery, and every V2 deployment runs one node per sandbox and restarts as a whole, so no node
    /// on an older kernel hears it. A rollout that restarts a cluster's nodes one at a time needs that reader first.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let (mut reader, repeat_only, under) = Self::head_of(bytes)?;
        let request = MoveRequest::from_bytes(&reader.bytes()?)?;
        reader.finished()?;
        Ok(Self {
            request,
            repeat_only,
            under,
        })
    }

    /// What comes before its move, with the reader at its move.
    pub(crate) fn head_of(bytes: &[u8]) -> Result<(Reader<'_>, bool, u64), MachineError> {
        let mut reader = Reader::over(bytes);
        let b'a' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "an asked move's kind",
            }
            .into());
        };
        let repeat_only = reader.present()?;
        let under = reader.number()?;
        Ok((reader, repeat_only, under))
    }
}

/// What an actor says of a move asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskedAnswer {
    /// Its own check allows it, at this position of the log, which is none for an actor with no log yet.
    Allowed { position: Option<u64> },
    /// Its own check refuses it, at this position, and this is why.
    Refused { reason: RefusedFor, position: Option<u64> },
    /// It repeats a committed key, and this is what the write itself would have heard.
    Repeat(MoveReply),
    /// It repeats nothing.
    NotARepeat,
}

impl AskedAnswer {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Allowed { position } => {
                out.push(b'a');
                put_position(*position, &mut out);
            }
            Self::Refused { reason, position } => {
                out.push(b'r');
                reason.write(&mut out)?;
                put_position(*position, &mut out);
            }
            Self::Repeat(reply) => {
                out.push(b'p');
                put_bytes(&reply.to_bytes(None)?, &mut out)?;
            }
            Self::NotARepeat => out.push(b'n'),
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let answer = match reader.byte()? {
            b'a' => Self::Allowed {
                position: read_position(&mut reader)?,
            },
            b'r' => Self::Refused {
                reason: RefusedFor::read(&mut reader)?,
                position: read_position(&mut reader)?,
            },
            b'p' => Self::Repeat(MoveReply::from_bytes(&reader.bytes()?)?),
            b'n' => Self::NotARepeat,
            _ => {
                return Err(InputError::Malformed {
                    reading: "what an actor says of an asked move",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(answer)
    }
}
