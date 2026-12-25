//! Object names in the bucket, and the restore's choice among them.
//!
//! `actors/account-42/e7/13` is a change file. `actors/account-42/e7/13.snapshot`
//! is a snapshot. Both forms share one TXID sequence, so a listing alone tells a
//! restore which object to start from without downloading anything.
use crate::ltx::{ChangeFile, checksum, rebuild};
use std::collections::BTreeMap;
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{Owner, actor_prefix, owner_write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name {
    pub epoch: u64,
    pub txid: u64,
    pub snapshot: bool,
}

/// What every epoch folder of this actor starts with. The owner record is not under it.
#[must_use]
pub fn list_prefix(actor: &str) -> String {
    format!("{}/e", actor_prefix(actor))
}
/// What one epoch folder of this actor starts with: that epoch's files and no other's, as the slash ends the number
/// (v2's own patch, t-v2-large-actor-read).
#[must_use]
pub fn epoch_prefix(actor: &str, epoch: u64) -> String {
    format!("{}{epoch}/", list_prefix(actor))
}
#[must_use]
pub fn object_key(actor: &str, n: Name) -> String {
    let suffix = if n.snapshot { ".snapshot" } else { "" };
    format!("{}{}/{}{suffix}", list_prefix(actor), n.epoch, n.txid)
}
#[must_use]
pub fn parse_key(actor: &str, key: &str) -> Option<Name> {
    parse_under(&list_prefix(actor), key)
}
/// The segment and the name of a stored file of any actor, from its bucket key as a listing of many actors gives it:
/// for an actor whose segment that is, the name [`parse_key`] reads. Nothing for any other key, an owner record's among
/// them. v2's own patch (decision 188), for a listing of an app's actors whose names it does not know before it reads
/// them.
#[must_use]
pub fn parse_stored(key: &str) -> Option<(&str, Name)> {
    // Every actor's objects are under the prefix of the actor with no name, and its segment is what follows, up to
    // its folders.
    let every_actor = actor_prefix("");
    let (segment, _) = key.strip_prefix(&every_actor)?.split_once('/')?;
    let folders = format!("{every_actor}{segment}/e");
    Some((segment, parse_under(&folders, key)?))
}
fn parse_under(folders: &str, key: &str) -> Option<Name> {
    let (epoch, file) = key.strip_prefix(folders)?.split_once('/')?;
    let (txid, snapshot) = match file.strip_suffix(".snapshot") {
        Some(t) => (t, true),
        None => (file, false),
    };
    Some(Name {
        epoch: number(epoch)?,
        txid: number(txid)?,
        snapshot,
    })
}
fn number(s: &str) -> Option<u64> {
    // Exactly the form object_key writes, so one object has one name.
    (!s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// How many times a listing asks the bucket for one page before it says it failed. A List writes nothing, so asking it
/// again can't contradict an ask that landed, as a second conditional write could, and the storage core asks again for
/// its own requests the same way.
pub const LISTING_ASKS: u32 = 3;
/// How long a listing waits before it asks a failed page again the first time, doubling after: the storage core's first
/// wait (`retry_base_ms`). Its waits come to 300 ms at most, inside any caller's time.
pub const LISTING_WAIT_MS: u64 = 100;

/// A listing of whether an actor has any files, a page at a time, for whatever asks before anything claims that actor. It
/// does no I/O: its asker takes [`Listing::next_ask`] to the bucket and tells it what came, on a real bucket or a simulated
/// one. Its first object ends it, since all it says is whether there is one, and that object's name need not read: what is
/// there is the actor's own restore to say. A page the bucket failed to answer is asked again, up to [`LISTING_ASKS`]
/// times, after a wait its asker keeps on its own clock: one lost request fails no caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    prefix: String,
    token: Option<String>,
    /// How many asks of this page have failed in a row.
    failed: u32,
}

/// Where a [`Listing`] stands, once the bucket has answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listed {
    /// A page follows, so the bucket is asked again.
    GoesOn,
    /// The bucket failed to answer, so the same page is asked again once this many milliseconds have passed.
    AskAgainAfter(u64),
    /// Whether this actor has any files, or `None` if the listing failed, which says nothing of what is there.
    Ended(Option<bool>),
}

impl Listing {
    #[must_use]
    pub fn of(actor: &str) -> Self {
        Self {
            prefix: list_prefix(actor),
            token: None,
            failed: 0,
        }
    }

    /// What the bucket is asked next.
    #[must_use]
    pub fn next_ask(&self) -> Operation {
        Operation::list(self.prefix.clone(), self.token.clone())
    }

    /// What this listing makes of the bucket's answer to its last ask.
    pub fn heard(&mut self, answer: Response) -> Listed {
        let Response::Listed { keys, next } = answer else {
            self.failed += 1;
            if self.failed < LISTING_ASKS {
                return Listed::AskAgainAfter(LISTING_WAIT_MS << (self.failed - 1));
            }
            return Listed::Ended(None);
        };
        self.failed = 0;
        if !keys.is_empty() {
            return Listed::Ended(Some(true));
        }
        self.token = next;
        match self.token {
            Some(_) => Listed::GoesOn,
            None => Listed::Ended(Some(false)),
        }
    }
}

/// Which objects a restore downloads, in the order it applies them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub epoch: u64,
    pub objects: Vec<Name>,
}

/// Newest epoch with a TXID 1. Within it, the unbroken run from TXID 1. Within that,
/// the newest snapshot and the files after it.
///
/// Nothing after a gap is applied: a listing is not a point-in-time view, so it can
/// show TXID 3 without TXID 2. A TXID present under both key forms cannot happen under
/// the protocol. If it does, the run stops before it. Returns `None` when no epoch has
/// a TXID 1, which means the actor is new.
#[must_use]
pub fn plan_restore(listed: &[Name]) -> Option<Plan> {
    let epoch = listed
        .iter()
        .filter(|n| n.txid == 1)
        .map(|n| n.epoch)
        .max()?;
    let mut files: Vec<Name> = listed
        .iter()
        .filter(|n| n.epoch == epoch)
        .copied()
        .collect();
    files.sort_unstable();
    let mut run = vec![];
    for (index, (want, file)) in (1_u64..).zip(&files).enumerate() {
        let doubled = files
            .get(index + 1)
            .is_some_and(|next| next.txid == file.txid);
        if file.txid != want || doubled {
            break;
        }
        run.push(*file);
    }
    let start = run.iter().rposition(|f| f.snapshot).unwrap_or(0);
    Some(Plan {
        epoch,
        objects: run.get(start..).unwrap_or(&[]).to_vec(),
    })
}

/// What a restore reading these files would have read, from an actor's stored files by name and bytes:
/// the plan over them, rebuilt to a database. `None` if they hold none. For a point in time, these are
/// the files the store held then, by the store's own clock: a file's own timestamp is its holder's clock,
/// and a holder whose clock is ahead would hide what it stored. A plan needs no file past that time, so a
/// later epoch hides nothing.
///
/// # Errors
/// A file that does not read, or files that do not rebuild.
pub fn image_of<'a>(
    actor: &str,
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Option<Vec<u8>>, String> {
    let mut read = BTreeMap::new();
    for (key, bytes) in files {
        let Some(name) = parse_key(actor, key) else {
            continue;
        };
        read.insert(name, ChangeFile::decode(bytes)?);
    }
    let listed: Vec<Name> = read.keys().copied().collect();
    let Some(plan) = plan_restore(&listed) else {
        return Ok(None);
    };
    let mut files = vec![];
    for name in &plan.objects {
        files.extend(read.remove(name));
    }
    rebuild(&files).map(Some)
}

/// What starts an actor, new, from a database image: its first snapshot, and an owner record that
/// names nobody, so that the next claim takes the next epoch and restores from that snapshot. Each
/// write fails if the actor exists. Nothing but these objects is needed, so any process that can
/// reach the bucket can run them, in this order.
#[must_use]
pub fn seed_actor(actor: &str, image: &[u8], timestamp_ms: u64) -> Vec<Operation> {
    let name = Name {
        epoch: SEED_EPOCH,
        txid: 1,
        snapshot: true,
    };
    let owner = Owner {
        holder: None,
        epoch: SEED_EPOCH,
    };
    let bytes = ChangeFile::of_image(image, timestamp_ms).encode();
    let sum = checksum(&bytes);
    vec![
        Operation::put_checked(object_key(actor, name), Condition::Absent, bytes, sum),
        owner_write(actor, Condition::Absent, &owner),
    ]
}
/// The epoch an actor created from an image starts its history under.
const SEED_EPOCH: u64 = 1;

#[cfg(test)]
mod tests {
    use super::*;
    fn f(epoch: u64, txid: u64) -> Name {
        Name {
            epoch,
            txid,
            snapshot: false,
        }
    }
    fn s(epoch: u64, txid: u64) -> Name {
        Name {
            epoch,
            txid,
            snapshot: true,
        }
    }

    #[test]
    fn keys_round_trip_and_reject_other_forms() {
        for n in [f(7, 13), s(7, 13), s(1, 1)] {
            assert_eq!(parse_key("a/b", &object_key("a/b", n)), Some(n));
        }
        assert_eq!(
            object_key("account-42", f(7, 13)),
            "actors/account-42/e7/13"
        );
        assert_eq!(
            object_key("account-42", s(7, 13)),
            "actors/account-42/e7/13.snapshot"
        );
        for key in [
            "actors/a/owner.json",
            "actors/a/e7/013",
            "actors/a/e07/13",
            "actors/a/e7/",
            "actors/a/e7/13.snap",
            "actors/ab/e7/13",
        ] {
            assert_eq!(parse_key("a", key), None, "{key}");
        }
    }
    #[test]
    fn newest_epoch_with_a_first_file_even_when_an_older_one_is_longer() {
        let listed = [s(6, 1), f(6, 2), f(6, 3), f(7, 2), s(5, 1), s(7, 1)];
        assert_eq!(plan_restore(&listed).unwrap().epoch, 7);
        // Epoch 8's owner died before its snapshot was stored.
        let listed = [s(7, 1), f(7, 2), f(8, 2)];
        assert_eq!(plan_restore(&listed).unwrap().epoch, 7);
    }
    #[test]
    fn stops_at_the_first_gap_and_starts_from_the_newest_snapshot() {
        let listed = [s(7, 1), f(7, 2), f(7, 4), f(7, 5)];
        assert_eq!(plan_restore(&listed).unwrap().objects, [s(7, 1), f(7, 2)]);
        let listed = [s(7, 1), f(7, 2), s(7, 3), f(7, 4)];
        assert_eq!(plan_restore(&listed).unwrap().objects, [s(7, 3), f(7, 4)]);
        // A snapshot after a gap is not usable either.
        let listed = [s(7, 1), f(7, 2), s(7, 4)];
        assert_eq!(plan_restore(&listed).unwrap().objects, [s(7, 1), f(7, 2)]);
    }
    #[test]
    fn a_txid_under_both_key_forms_stops_the_run_before_it() {
        let listed = [s(7, 1), f(7, 2), s(7, 2), f(7, 3)];
        assert_eq!(plan_restore(&listed).unwrap().objects, [s(7, 1)]);
    }
    #[test]
    fn no_first_file_anywhere_means_a_new_actor() {
        assert_eq!(plan_restore(&[]), None);
        assert_eq!(plan_restore(&[f(3, 2)]), None);
    }
}
