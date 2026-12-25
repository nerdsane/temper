//! Which stored files no restore reads again, from a listing of many actors' keys in the bucket's order: v2's own patch
//! (t-v2-old-epoch-pruning), for the one sweep of the epochs every activation leaves behind; nodes prune none.
//!
//! The rule is the one a holder keeps online: an actor whose restore reads epoch E keeps E and E-1, and every epoch
//! after E, and its files in any older epoch go. A key [`parse_stored`] does not read, an owner record's among them, is
//! never one of them. An actor with no plan, or a plan of no files, keeps everything: what it needs can't be told.
//!
//! One actor's keys come together in a listing. Every key of an actor starts with the actors' prefix, its segment and
//! a slash, and a segment holds no slash, so that start is one actor's alone; a listing is in key order, and the keys
//! that start with one string are one run of that order. So the fold holds one actor's files at a time and weighs them
//! when the next actor's first file comes, wherever the listing's pages end.
use crate::names::{Name, Plan, parse_stored, plan_restore};

/// How many objects and how many bytes of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub objects: u64,
    pub bytes: u64,
}

impl Count {
    fn add(&mut self, bytes: u64) {
        self.objects = self.objects.saturating_add(1);
        self.bytes = self.bytes.saturating_add(bytes);
    }
}

/// What a sweep has weighed so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Actors whose files were all heard and weighed.
    pub actors: u64,
    /// Of those, actors kept whole as no epoch has a TXID 1.
    pub no_first_file: u64,
    /// Of those, actors kept whole as their plan reads no file.
    pub empty_plan: u64,
    /// Files kept.
    pub kept: Count,
    /// Of the files kept, those in the epoch a restore reads but before the snapshot it starts from: kept, and only
    /// counted, so that what the rule leaves can be seen.
    pub before_snapshot: Count,
    /// Files that go: deleted, or in a dry run what would be.
    pub gone: Count,
    /// Keys that are no actor's file, so never weighed and always kept.
    pub other: Count,
}

/// A listing's keys, folded one actor at a time.
#[derive(Debug, Default)]
pub struct Sweep {
    /// The segment of the actor whose files are being heard.
    segment: Option<String>,
    /// That actor's files so far, each with its key and size.
    files: Vec<(Name, String, u64)>,
    /// The last key heard.
    last: String,
    /// The last key heard before the open actor's first file: every key up to it has been weighed.
    weighed_through: Option<String>,
    totals: Totals,
}

impl Sweep {
    /// Takes the next key of the listing, in the listing's order, and its size in bytes. Returns the keys that go of
    /// the actor before, when this key is the first file of another.
    pub fn heard(&mut self, key: &str, bytes: u64) -> Vec<String> {
        let mut gone = vec![];
        match parse_stored(key) {
            None => self.totals.other.add(bytes),
            Some((segment, name)) => {
                if self.segment.as_deref() != Some(segment) {
                    gone = self.weigh();
                    if !self.last.is_empty() {
                        self.weighed_through = Some(self.last.clone());
                    }
                    self.segment = Some(segment.to_owned());
                }
                self.files.push((name, key.to_owned(), bytes));
            }
        }
        key.clone_into(&mut self.last);
        gone
    }

    /// The listing has ended: returns the keys that go of its last actor.
    pub fn ended(&mut self) -> Vec<String> {
        let gone = self.weigh();
        if !self.last.is_empty() {
            self.weighed_through = Some(self.last.clone());
        }
        gone
    }

    /// The last key a listing started after it would not need again: every key up to it is weighed.
    #[must_use]
    pub fn weighed_through(&self) -> Option<&str> {
        self.weighed_through.as_deref()
    }

    #[must_use]
    pub const fn totals(&self) -> Totals {
        self.totals
    }

    /// Weighs the open actor's files, and returns the keys that go.
    fn weigh(&mut self) -> Vec<String> {
        let files = std::mem::take(&mut self.files);
        if self.segment.take().is_none() {
            return vec![];
        }
        let totals = &mut self.totals;
        totals.actors = totals.actors.saturating_add(1);
        let names: Vec<Name> = files.iter().map(|(name, ..)| *name).collect();
        let plan = match plan_restore(&names) {
            None => {
                totals.no_first_file = totals.no_first_file.saturating_add(1);
                None
            }
            Some(plan) if plan.objects.is_empty() => {
                totals.empty_plan = totals.empty_plan.saturating_add(1);
                None
            }
            Some(plan) => Some(plan),
        };
        let mut gone = vec![];
        for (name, key, bytes) in files {
            match &plan {
                Some(plan) if superseded(plan.epoch, name) => {
                    totals.gone.add(bytes);
                    gone.push(key);
                }
                _ => {
                    totals.kept.add(bytes);
                    if plan
                        .as_ref()
                        .is_some_and(|plan| before_its_snapshot(plan, name))
                    {
                        totals.before_snapshot.add(bytes);
                    }
                }
            }
        }
        gone
    }
}

/// Whether a file goes, when its actor's restore reads epoch `restored`: it is in an epoch before the one before that.
const fn superseded(restored: u64, name: Name) -> bool {
    name.epoch < restored.saturating_sub(1)
}

/// Whether a file is in the epoch a restore reads, before the file it starts from.
fn before_its_snapshot(plan: &Plan, name: Name) -> bool {
    name.epoch == plan.epoch
        && plan
            .objects
            .first()
            .is_some_and(|first| name.txid < first.txid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What folding pages one after another gave.
    struct Swept {
        /// The keys each page gave to delete.
        by_page: Vec<Vec<String>>,
        /// The keys the end of the listing gave.
        at_end: Vec<String>,
        /// Where the fold stood after each page.
        through: Vec<Option<String>>,
        sweep: Sweep,
    }

    fn swept(pages: &[&[(&str, u64)]]) -> Swept {
        let mut sweep = Sweep::default();
        let mut by_page = vec![];
        let mut through = vec![];
        for page in pages {
            let mut gone = vec![];
            for (key, bytes) in *page {
                gone.extend(sweep.heard(key, *bytes));
            }
            by_page.push(gone);
            through.push(sweep.weighed_through().map(String::from));
        }
        let at_end = sweep.ended();
        Swept {
            by_page,
            at_end,
            through,
            sweep,
        }
    }

    #[test]
    fn only_epochs_before_the_one_before_the_restored_go() {
        let first: &[(&str, u64)] = &[
            // A segment that starts as another does is its own actor, and sorts before it, as `-` is before `/`.
            ("actors/a-x/e1/1.snapshot", 1000),
            // Not a name object_key writes: a leading zero.
            ("actors/a/e01/1", 7),
            ("actors/a/e1/1.snapshot", 1000),
            ("actors/a/e1/2", 100),
            // Not a file, though in an epoch whose files go.
            ("actors/a/e1/notes", 7),
            ("actors/a/e2/1.snapshot", 1000),
            ("actors/a/e2/2", 100),
            ("actors/a/e3/1.snapshot", 1000),
        ];
        // Actor a goes on past the edge of the page.
        let second: &[(&str, u64)] = &[
            ("actors/a/e3/2", 100),
            ("actors/a/e4/1.snapshot", 1000),
            ("actors/a/e4/2", 100),
            ("actors/a/e5/1.snapshot", 1000),
            ("actors/a/e5/2", 100),
            ("actors/a/owner.json", 7),
        ];
        // Actor b starts exactly at the edge of the page.
        let third: &[(&str, u64)] = &[
            // b's newest epoch, 4, has no TXID 1, so a restore reads 3 from its snapshot at TXID 3.
            ("actors/b/e1/1.snapshot", 1000),
            ("actors/b/e2/1.snapshot", 1000),
            ("actors/b/e3/1.snapshot", 1000),
            ("actors/b/e3/2", 100),
            ("actors/b/e3/3.snapshot", 1000),
            ("actors/b/e3/4", 100),
            ("actors/b/e4/2", 100),
            ("actors/b/owner.json", 7),
            // c has no TXID 1 anywhere.
            ("actors/c/e1/2", 100),
            ("actors/c/e2/3", 100),
            ("actors/c/owner.json", 7),
            // d's newest TXID 1 is stored under both forms, so its plan reads nothing, and e1 stays.
            ("actors/d/e1/1.snapshot", 1000),
            ("actors/d/e2/1.snapshot", 1000),
            ("actors/d/e3/1", 100),
            ("actors/d/e3/1.snapshot", 1000),
            ("actors/d/owner.json", 7),
        ];
        let listing: Vec<&str> = [first, second, third]
            .concat()
            .iter()
            .map(|(key, _)| *key)
            .collect();
        assert!(listing.is_sorted(), "the keys are in a listing's order");

        let Swept {
            by_page,
            at_end,
            through,
            sweep,
        } = swept(&[first, second, third]);

        // a-x was weighed when a's first file came; it reads e1, so keeps it.
        assert_eq!(by_page[0], Vec::<String>::new());
        // a is still open at the end of both its pages, and the fold stands before its first file.
        assert_eq!(by_page[1], Vec::<String>::new());
        assert_eq!(through[0].as_deref(), Some("actors/a/e01/1"));
        assert_eq!(through[1].as_deref(), Some("actors/a/e01/1"));
        // a reads e5, so 1, 2 and 3 go, from both pages; b reads e3, so 1 goes. Nothing that is not a file goes.
        assert_eq!(
            by_page[2],
            [
                "actors/a/e1/1.snapshot",
                "actors/a/e1/2",
                "actors/a/e2/1.snapshot",
                "actors/a/e2/2",
                "actors/a/e3/1.snapshot",
                "actors/a/e3/2",
                "actors/b/e1/1.snapshot",
            ]
        );
        assert_eq!(through[2].as_deref(), Some("actors/c/owner.json"));
        assert_eq!(at_end, Vec::<String>::new());
        assert_eq!(sweep.weighed_through(), Some("actors/d/owner.json"));

        assert_eq!(
            sweep.totals(),
            Totals {
                actors: 5,
                no_first_file: 1,
                empty_plan: 1,
                // a-x 1000; a's e4 and e5 2200; b's e2, e3 and e4 3300; c 200; d 3100.
                kept: Count {
                    objects: 17,
                    bytes: 9800,
                },
                // b's e3/1.snapshot and e3/2, before the snapshot at TXID 3.
                before_snapshot: Count {
                    objects: 2,
                    bytes: 1100,
                },
                gone: Count {
                    objects: 7,
                    bytes: 4300,
                },
                // a's two names that do not read, and four owner records.
                other: Count {
                    objects: 6,
                    bytes: 42,
                },
            }
        );
    }

    #[test]
    fn a_listing_of_no_files_weighs_no_actor() {
        let Swept {
            by_page,
            at_end,
            through,
            sweep,
        } = swept(&[&[("actors/a/owner.json", 7)], &[]]);
        assert_eq!(by_page, [Vec::<String>::new(), Vec::new()]);
        assert_eq!(at_end, Vec::<String>::new());
        assert_eq!(through, [None, None]);
        assert_eq!(sweep.totals().actors, 0);
        assert_eq!(sweep.weighed_through(), Some("actors/a/owner.json"));
    }
}
