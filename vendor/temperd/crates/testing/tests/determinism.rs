//! What reproduces, and the one easy way an author can stop it: a prost `map` field encodes a `HashMap`, whose order is random in
//! each process and each map.
use std::collections::{BTreeMap, HashMap};
use temperd::*;
use temperd_testing::TestCluster;

#[derive(Clone, PartialEq, prost::Message)]
struct Note {
    #[prost(string, tag = "1")]
    id: String,
}
#[derive(Clone, PartialEq, prost::Message)]
struct Noted {}
impl prost::Name for Note {
    const NAME: &'static str = "Note";
    const PACKAGE: &'static str = "maps";
}
impl Message for Note {
    type Reply = Noted;
}
#[derive(Clone, PartialEq, prost::Message)]
struct Hashed {
    #[prost(map = "string, bool", tag = "1")]
    seen: HashMap<String, bool>,
}
#[derive(Clone, PartialEq, prost::Message)]
struct Ordered {
    #[prost(btree_map = "string, bool", tag = "1")]
    seen: BTreeMap<String, bool>,
}

macro_rules! notebook {
    ($name:ident, $declared:literal, $state:ident) => {
        #[actor(name = $declared, handles(Note))]
        #[derive(Debug)]
        struct $name {
            state: $state,
        }
        impl Actor for $name {
            async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
                Ok(Self {
                    state: ctx.kv().get("state")?.unwrap_or_default(),
                })
            }
        }
        impl Handler<Note> for $name {
            async fn handle(&mut self, msg: Note, ctx: &mut Ctx<Self>) -> Result<Noted> {
                self.state.seen.insert(msg.id, true);
                ctx.kv().put("state", &self.state)?;
                Ok(Noted {})
            }
        }
    };
}
notebook!(HashedBook, "hashed", Hashed);
notebook!(OrderedBook, "ordered", Ordered);

/// The bytes one run left on its nodes' disks.
macro_rules! run {
    ($book:ty) => {{
        let mut c = TestCluster::builder().register::<$book>().start().unwrap();
        let book = c.actor::<$book>("1");
        for n in 0..24 {
            c.call(
                1,
                &book,
                Note {
                    id: format!("note {n}"),
                },
            )
            .unwrap();
        }
        c.pass(std::time::Duration::from_secs(2));
        (c.sim().trace.len(), c.sim().disk_hashes())
    }};
}

#[test]
fn a_btree_map_leaves_the_same_bytes_in_every_run() {
    assert_eq!(run!(OrderedBook), run!(OrderedBook));
}

/// This documents why the crate's docs say to use `btree_map`. Only the bytes change here, and a run whose limits depend on the
/// size of what it stores could go on to take other steps.
#[test]
fn a_hash_map_leaves_different_bytes_in_each_run() {
    let (first, second, third) = (run!(HashedBook), run!(HashedBook), run!(HashedBook));
    println!("steps {} {} {}", first.0, second.0, third.0);
    assert!(
        first.1 != second.1 || second.1 != third.1,
        "24 notes in a random order came out the same three times"
    );
}
