//! An actor's log as a hash chain (S-LOG-07): each commit row holds the head of the one before it, and its own head is a
//! digest of that and of its bytes as stored, so rewriting, removing or reordering a confirmed entry shows against any
//! head kept from that position or later, or an anchor naming one, while the entry is still in the log. Personal values
//! are stored only sealed (S-LOG-08), so erasure changes no byte here.
//!
//! [`verify`] is what an owner's tool does with what the owner-only read of a range returns, and it asks nothing else.

use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::hash::sha256;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;

use crate::MachineError;
use crate::commit::CommitRecord;
use crate::log::{LOG_PREFIX, Reader, log_key, put_bytes, put_count, read_value, write_value};
use crate::{Row, Txn};

/// The head at a commit, from the head before it and its row's bytes.
#[must_use]
pub fn chain_head(previous: &[u8], row: &[u8]) -> Vec<u8> {
    let mut fed = Vec::new();
    put_count(previous.len(), &mut fed);
    fed.extend_from_slice(previous);
    fed.extend_from_slice(row);
    sha256(&fed).0.to_vec()
}

/// The head of this log at this position, if the log holds it. It reads the log from that position, as the log's other
/// reads do, so what it reads is what the log writes (S-EVOLVE-14), and it takes the row only if it is that position's.
pub(crate) fn head_at(position: u64, txn: &mut impl Txn) -> Result<Option<Vec<u8>>, MachineError> {
    let at = log_key(position);
    let Some((key, row)) = txn.list(LOG_PREFIX, &at, 1)?.into_iter().next() else {
        return Ok(None);
    };
    if key != at {
        return Ok(None);
    }
    let commit = CommitRecord::from_row(&row)?;
    Ok(Some(chain_head(&commit.previous_hash, &row)))
}

/// The head the commit at this position follows: nothing, at a log's first.
pub(crate) fn head_before(position: u64, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
    let Some(before) = position.checked_sub(1) else {
        return Ok(Vec::new());
    };
    Ok(head_at(before, txn)?.unwrap_or_default())
}

/// Where a log stands in what it answers: the position the answer reflects and the head there, which a platform log's and
/// a control actor's say after their replies, for an owner's tool to keep as it keeps a move's (S-LOG-07).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadNamed {
    pub position: u64,
    pub head: Vec<u8>,
}

/// Says after this answer where its log stands.
pub(crate) fn naming_head_at(position: u64, answer: &mut Vec<u8>, txn: &mut impl Txn) -> Result<(), MachineError> {
    write_u64(position, answer);
    put_bytes(&head_at(position, txn)?.unwrap_or_default(), answer)?;
    Ok(())
}

/// What comes after a reply: where its log stands, if it says, and then nothing.
pub(crate) fn head_named_after(reader: &mut Reader<'_>) -> Result<Option<HeadNamed>, InputError> {
    if reader.finished().is_ok() {
        return Ok(None);
    }
    let position = reader.number()?;
    let head = reader.bytes()?;
    reader.finished()?;
    Ok(Some(HeadNamed { position, head }))
}

/// One entry as the owner-only read gives it: its position, its previous hash and its bytes as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub position: u64,
    pub previous: Vec<u8>,
    pub sealed: Vec<u8>,
}

/// What a tool found, walking a range against the heads it kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Holds,
    /// The entry after this position does not name this position's hash: the first broken position.
    BrokenAt(u64),
    /// A head kept at this position differs.
    HeadDiffersAt(u64),
    /// The log stops before this kept head's position.
    Shorter(u64),
}

/// Walks these entries, from the first left in the log, against heads kept at positions they reach. Only what this reads
/// is checked, so an entry compaction took is covered no longer, as SPEC says.
#[must_use]
pub fn verify(links: &[Link], kept: &[(u64, Vec<u8>)]) -> Verdict {
    let mut last: Option<(u64, Vec<u8>)> = None;
    for link in links {
        if let Some((position, hash)) = &last
            && link.previous != *hash
        {
            return Verdict::BrokenAt(*position);
        }
        let hash = chain_head(&link.previous, &link.sealed);
        if kept.iter().any(|(at, head)| *at == link.position && *head != hash) {
            return Verdict::HeadDiffersAt(link.position);
        }
        last = Some((link.position, hash));
    }
    let reached = last.as_ref().map(|(position, _)| *position);
    let past = kept
        .iter()
        .map(|(at, _)| *at)
        .find(|at| reached.is_none_or(|reached| *at > reached));
    past.map_or(Verdict::Holds, Verdict::Shorter)
}

/// An owner asks for a range of an actor's commits, for its tool to verify (S-LOG-07, S-READ-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRange {
    pub principal: Principal,
    pub from: u64,
}

impl CommitRange {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'G'];
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        write_u64(self.from, &mut out);
        Ok(out)
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let misread = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let b'G' = reader.byte()? else {
            return Err(misread("a range of commits' kind"));
        };
        let Value::Principal(principal) = read_value(&mut reader)? else {
            return Err(misread("a range of commits' principal"));
        };
        let from = reader.number()?;
        reader.finished()?;
        Ok(Self { principal, from })
    }
}

/// What the machine replies with, of rows it listed.
pub(crate) fn range_bytes(rows: &[Row]) -> Result<Vec<u8>, MachineError> {
    let mut out = alloc::vec![b'R'];
    put_count(rows.len(), &mut out);
    for (_, row) in rows {
        let commit = CommitRecord::from_row(row)?;
        write_u64(commit.position, &mut out);
        put_bytes(&commit.previous_hash, &mut out)?;
        put_bytes(row, &mut out)?;
    }
    Ok(out)
}

/// The entries a reply holds, or `None` if its asker may not read them.
pub fn links_from_reply(reply: &[u8]) -> Result<Option<Vec<Link>>, MachineError> {
    let mut reader = Reader::over(reply);
    match reader.byte()? {
        b'x' => {
            reader.finished()?;
            return Ok(None);
        }
        b'R' => {}
        _ => {
            return Err(InputError::Malformed {
                reading: "a range of commits' reply",
            }
            .into());
        }
    }
    let mut links = Vec::new();
    for _ in 0..reader.number()? {
        let position = reader.number()?;
        let previous = reader.bytes()?;
        let sealed = reader.bytes()?;
        links.push(Link {
            position,
            previous,
            sealed,
        });
    }
    reader.finished()?;
    Ok(Some(links))
}
