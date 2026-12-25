//! The one sweep of the old epochs in a node's bucket: v2's own patch (t-v2-old-epoch-pruning). Every activation
//! writes a new epoch and nothing deletes the ones before, so a bucket holds every epoch each actor ever had. Nodes do
//! not prune their own (online pruning, 8979ee96c, is reverted until a durable copy holds the history the old epochs
//! keep); this deletes, by the online rule, only when an operator runs it.
//!
//! [`temperd_storage::old_epochs::Sweep`] decides. This lists the bucket a page at a time, with each object's size,
//! and deletes what the sweep says goes, up to [`DELETES_AT_ONCE`] keys a request and [`REQUESTS_AT_ONCE`] requests out
//! at once. It deletes nothing unless told to: it then says what it would delete. Every [`PAGES_A_REPORT`] pages it
//! waits for its requests out, and says its totals and the key every key up to which it has weighed and deleted, which
//! a sweep started after it picks up from. A sweep started again from an earlier key does the same again: a restore's
//! epoch is never deleted, so what an actor keeps is weighed the same, and a key deleted twice is deleted once.
use std::future::Future;
use std::time::Duration;
use temperd_ownership::actor_prefix;
use temperd_s3::{Bucket, DELETES_AT_ONCE};
use temperd_storage::names::{LISTING_ASKS, LISTING_WAIT_MS};
use temperd_storage::old_epochs::{Count, Sweep, Totals};
use tokio::task::JoinSet;

/// How many delete requests are out at once: enough that deleting keeps up with listing, a page of up to 1,000 keys a
/// request, and few beside what the node itself asks of the same bucket as it serves.
pub const REQUESTS_AT_ONCE: usize = 8;
/// How many pages of the listing between reports, each of up to 1,000 keys.
pub const PAGES_A_REPORT: u64 = 100;

/// What a sweep is told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sweeping {
    /// The start of the names of the actors it lists, as an app's key prefix starts them: nothing for every actor.
    pub actors_starting: String,
    /// The key it starts after, as an earlier sweep said it had weighed through.
    pub start_after: Option<String>,
    /// It stops once it has weighed this many actors.
    pub max_actors: Option<u64>,
    /// Whether it deletes. If not, it says what it would.
    pub delete: bool,
}

/// Sweeps the bucket as told, saying how it goes, and returns its totals.
///
/// # Errors
/// A page of the listing, or a delete request, failed every ask: it says what it had done and where to start again.
pub fn sweep(
    bucket: Bucket,
    sweeping: &Sweeping,
    say: &mut dyn FnMut(&str),
) -> Result<Totals, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime: {e}"))?;
    runtime.block_on(swept(bucket, sweeping, say))
}

async fn swept(
    bucket: Bucket,
    sweeping: &Sweeping,
    say: &mut dyn FnMut(&str),
) -> Result<Totals, String> {
    let mut sweep = Sweep::default();
    let mut deletes = Deletes {
        bucket: bucket.clone(),
        deleting: sweeping.delete,
        waiting: vec![],
        out: JoinSet::new(),
        failed: 0,
        stopped: None,
    };
    let mut token: Option<String> = None;
    let mut pages: u64 = 0;
    // Where a sweep started again picks up: every key up to it is weighed, and each delete of it answered.
    let mut resume = sweeping.start_after.clone();
    // A shortened segment keeps the start of its name, so a listing by the start of a name finds it too.
    let prefix = actor_prefix(&sweeping.actors_starting);
    say(&format!(
        "listing under {prefix}, after {}; {}",
        resume.as_deref().unwrap_or("the start"),
        if sweeping.delete {
            "deleting"
        } else {
            "a dry run, deleting nothing"
        }
    ));
    loop {
        let listed = asking(|| {
            bucket.list_sized(&prefix, sweeping.start_after.as_deref(), token.as_deref())
        })
        .await;
        let page = match listed {
            Ok(page) => page,
            Err(why) => {
                deletes.drain(say).await;
                say(&report(pages, sweep.totals(), &deletes, resume.as_deref()));
                return Err(format!(
                    "a page of the listing failed every ask: {why}; start again after {}",
                    resume.as_deref().unwrap_or("the start")
                ));
            }
        };
        pages = pages.saturating_add(1);
        let mut enough = false;
        for (key, bytes) in &page.objects {
            deletes.add(sweep.heard(key, *bytes), say).await;
            if sweeping
                .max_actors
                .is_some_and(|most| sweep.totals().actors >= most)
            {
                enough = true;
                break;
            }
        }
        // The last page ends the last actor; a sweep stopped at its most actors leaves the one it was hearing whole.
        if page.next.is_none() && !enough {
            deletes.add(sweep.ended(), say).await;
        }
        let done = enough || page.next.is_none() || deletes.stopped.is_some();
        if done || pages.is_multiple_of(PAGES_A_REPORT) {
            deletes.drain(say).await;
            if deletes.stopped.is_none() {
                resume = sweep.weighed_through().map(String::from).or(resume);
            }
            say(&report(pages, sweep.totals(), &deletes, resume.as_deref()));
        }
        if let Some(why) = &deletes.stopped {
            return Err(format!(
                "a delete request failed every ask: {why}; start again after {}",
                resume.as_deref().unwrap_or("the start")
            ));
        }
        if done {
            return Ok(sweep.totals());
        }
        token = page.next;
    }
}

/// A sweep's deletes: the keys waiting to make a full request, and the requests out.
struct Deletes {
    bucket: Bucket,
    deleting: bool,
    waiting: Vec<String>,
    out: JoinSet<Asked>,
    /// Keys not deleted: each the store said it did not delete, and each of a request that failed.
    failed: u64,
    /// Why a request failed every ask. Nothing more is sent, and the sweep ends.
    stopped: Option<String>,
}

/// What came of one delete request: each key the store did not delete, with why; or, if the request failed every ask,
/// how many keys it held and why.
type Asked = Result<Vec<(String, String)>, (usize, String)>;

impl Deletes {
    /// Takes keys that go, and sends each full request of them.
    async fn add(&mut self, keys: Vec<String>, say: &mut dyn FnMut(&str)) {
        if !self.deleting {
            return;
        }
        self.waiting.extend(keys);
        while self.waiting.len() >= DELETES_AT_ONCE && self.stopped.is_none() {
            let rest = self.waiting.split_off(DELETES_AT_ONCE);
            let full = std::mem::replace(&mut self.waiting, rest);
            self.send(full, say).await;
        }
    }

    /// Sends what waits, and waits for every request out.
    async fn drain(&mut self, say: &mut dyn FnMut(&str)) {
        while !self.waiting.is_empty() && self.stopped.is_none() {
            let rest = self
                .waiting
                .split_off(self.waiting.len().min(DELETES_AT_ONCE));
            let some = std::mem::replace(&mut self.waiting, rest);
            self.send(some, say).await;
        }
        while !self.out.is_empty() {
            self.hear_one(say).await;
        }
        // Keys a stop left unsent are not deleted.
        let unsent = u64::try_from(self.waiting.len()).unwrap_or(u64::MAX);
        self.failed = self.failed.saturating_add(unsent);
        self.waiting.clear();
    }

    /// Sends one request, once fewer than [`REQUESTS_AT_ONCE`] are out.
    async fn send(&mut self, keys: Vec<String>, say: &mut dyn FnMut(&str)) {
        while self.out.len() >= REQUESTS_AT_ONCE {
            self.hear_one(say).await;
        }
        if self.stopped.is_some() {
            let unsent = u64::try_from(keys.len()).unwrap_or(u64::MAX);
            self.failed = self.failed.saturating_add(unsent);
            return;
        }
        let bucket = self.bucket.clone();
        self.out.spawn(async move {
            let count = keys.len();
            asking(|| bucket.delete_many(&keys))
                .await
                .map_err(|why| (count, why))
        });
    }

    /// Waits for one request out, and counts and says what did not go.
    async fn hear_one(&mut self, say: &mut dyn FnMut(&str)) {
        let Some(joined) = self.out.join_next().await else {
            return;
        };
        let (not_deleted, why) = match joined {
            Ok(Ok(refused)) => {
                for (key, why) in &refused {
                    say(&format!("not deleted: {key}: {why}"));
                }
                (refused.len(), None)
            }
            Ok(Err((count, why))) => (count, Some(why)),
            // The request's task panicked or was cancelled, so what it deleted is not known.
            Err(e) => (
                DELETES_AT_ONCE,
                Some(format!("the request's task ended: {e}")),
            ),
        };
        let not_deleted = u64::try_from(not_deleted).unwrap_or(u64::MAX);
        self.failed = self.failed.saturating_add(not_deleted);
        if let Some(why) = why {
            say(&format!(
                "a delete request of {not_deleted} keys failed: {why}"
            ));
            self.stopped.get_or_insert(why);
        }
    }
}

/// Asks until an ask is answered, up to [`LISTING_ASKS`] times, waiting [`LISTING_WAIT_MS`] after the first failure and
/// twice as long after each next, as a node's own listing does. A listing writes nothing and a delete asked again
/// deletes nothing more, so asking again can't contradict an ask that landed.
async fn asking<T, F, A>(mut ask: F) -> Result<T, String>
where
    F: FnMut() -> A,
    A: Future<Output = Result<T, String>>,
{
    let mut failed: u32 = 0;
    loop {
        match ask().await {
            Ok(answer) => return Ok(answer),
            Err(why) => {
                failed = failed.saturating_add(1);
                if failed >= LISTING_ASKS {
                    return Err(why);
                }
                let wait = LISTING_WAIT_MS << failed.saturating_sub(1);
                tokio::time::sleep(Duration::from_millis(wait)).await;
            }
        }
    }
}

/// One line of where a sweep stands.
fn report(pages: u64, totals: Totals, deletes: &Deletes, through: Option<&str>) -> String {
    let before = u128::from(totals.before_snapshot.bytes);
    let kept = u128::from(totals.kept.bytes).max(1);
    let per_mille = before.saturating_mul(1000) / kept;
    let gone = if deletes.deleting {
        format!(
            "deleted {} of {}",
            totals.gone.objects.saturating_sub(deletes.failed),
            shown(totals.gone)
        )
    } else {
        format!("would delete {}", shown(totals.gone))
    };
    format!(
        "after {pages} pages: actors {} (kept whole: {} with no TXID 1, {} with a plan of no files); kept {}, \
         {}.{}% of its bytes before the restored epoch's snapshot ({}); {gone}; other keys kept {}; \
         weighed through {}",
        totals.actors,
        totals.no_first_file,
        totals.empty_plan,
        shown(totals.kept),
        per_mille / 10,
        per_mille % 10,
        shown(totals.before_snapshot),
        shown(totals.other),
        through.unwrap_or("nothing yet"),
    )
}

/// A count as an operator reads it.
fn shown(count: Count) -> String {
    let tenths = count.bytes / 100_000_000;
    format!(
        "{} objects, {} bytes ({}.{} GB)",
        count.objects,
        count.bytes,
        tenths / 10,
        tenths % 10
    )
}
