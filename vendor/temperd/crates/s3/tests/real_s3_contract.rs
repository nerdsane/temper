//! The scripts of `contract.rs`, against a bucket directly, with real credentials and nothing in between.
//!
//! Compiled to do nothing unless `TEMPERD_S3_DIRECT_BUCKET` and `TEMPERD_S3_DIRECT_PREFIX` both name something at build
//! time. `scripts/real_s3_tests.py` sets them, with a prefix it made for the run, and removes what's left there. Credentials,
//! region and endpoint come from the standard AWS environment. Every key is under the prefix, about 60 requests in all.
//!
//! `contract.rs` compares the adapter with `MemoryBucket` through a loopback server. This compares it with `MemoryBucket`
//! through S3, so it's the one test that exercises the SDK's own signing, TLS, region and path-style addressing. The others
//! in the script go through its proxy, which signs for them.
//!
//! Two things differ on purpose. An ETag is compared by what it does, since each store makes its own. A swap on a missing key
//! is only required not to store: `MemoryBucket` says `Conflict`, and AWS documents a 404, which the adapter reports as
//! `Failed` (`a_swap_on_a_missing_key_is_reported` in `crates/runtime/tests/localstack_size.rs`).
//!
//! `contract.rs`'s two other tests aren't here. Its `Ownership` run writes at the bucket's root, and its unreachable endpoint
//! has no bucket. `ownership_*` in `crates/runtime/tests/localstack.rs` runs the first through the script's proxy.
use aws_sdk_s3::config::Builder;
use temperd_dst::{MemoryBucket, sha256_base64};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_s3::Bucket;

const BUCKET: Option<&str> = option_env!("TEMPERD_S3_DIRECT_BUCKET");
const PREFIX: Option<&str> = option_env!("TEMPERD_S3_DIRECT_PREFIX");

/// What an answer says once what each store makes for itself is taken out.
#[derive(Debug, PartialEq)]
enum Said {
    Stored,
    Found(Vec<u8>),
    Conflict,
    /// S3's 409. `MemoryBucket` never says it, so one here fails the comparison and shows that S3 sends it.
    Contended,
    Missing,
    Deleted,
    Failed,
    Listed(Vec<String>),
}

/// A write's tag in each store.
struct Tags {
    bucket: String,
    memory: String,
}

/// The same script on S3, under one prefix, and on `MemoryBucket`.
struct Both {
    s3: Bucket,
    memory: MemoryBucket,
    prefix: String,
}

impl Both {
    async fn new(test: &str) -> Option<Self> {
        let (Some(name), Some(prefix)) = (BUCKET, PREFIX) else {
            return None;
        };
        assert!(!prefix.is_empty(), "this test writes only under a prefix");
        let shared = aws_config::load_from_env().await;
        Some(Self {
            s3: Bucket::new(Builder::from(&shared), name, None),
            memory: MemoryBucket::default(),
            prefix: format!("{prefix}/{test}/"),
        })
    }
    fn at(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }
    async fn get(&mut self, key: &str) -> Said {
        let real = self.s3.execute(&Operation::get(self.at(key))).await;
        let fake = self.memory.execute(&Operation::get(key));
        let (real, fake) = (said(real), said(fake));
        assert_eq!(real, fake, "get {key}");
        real
    }
    async fn create(&mut self, key: &str, bytes: &[u8]) -> Option<Tags> {
        let real = Operation::put(self.at(key), Condition::Absent, bytes.to_vec());
        let fake = Operation::put(key, Condition::Absent, bytes.to_vec());
        self.write(key, &real, &fake).await
    }
    async fn swap(&mut self, key: &str, tags: &Tags, bytes: &[u8]) -> Option<Tags> {
        let real = Operation::put(
            self.at(key),
            Condition::Matches(tags.bucket.clone()),
            bytes.to_vec(),
        );
        let fake = Operation::put(key, Condition::Matches(tags.memory.clone()), bytes.to_vec());
        self.write(key, &real, &fake).await
    }
    async fn write(&mut self, key: &str, real: &Operation, fake: &Operation) -> Option<Tags> {
        let real = self.s3.execute(real).await;
        let fake = self.memory.execute(fake);
        match (real, fake) {
            (Response::Stored { etag: bucket }, Response::Stored { etag: memory }) => {
                Some(Tags { bucket, memory })
            }
            (real, fake) => {
                assert_eq!(said(real), said(fake), "write {key}");
                None
            }
        }
    }
    /// A swap on a key with no current object, which must not store, and which each store reports its own way.
    async fn swap_on_nothing(&mut self, key: &str, tags: &Tags) {
        let real = Operation::put(
            self.at(key),
            Condition::Matches(tags.bucket.clone()),
            vec![9],
        );
        let answer = self.s3.execute(&real).await;
        println!("a swap on a missing key: {answer:?}");
        assert!(
            matches!(
                answer,
                Response::Conflict | Response::Contended | Response::Failed(_)
            ),
            "{answer:?}"
        );
        let fake = Operation::put(key, Condition::Matches(tags.memory.clone()), vec![9]);
        assert_eq!(self.memory.execute(&fake), Response::Conflict);
        assert_eq!(self.get(key).await, Said::Missing);
    }
    async fn delete(&mut self, key: &str) {
        let real = self.s3.execute(&Operation::delete(self.at(key))).await;
        let fake = self.memory.execute(&Operation::delete(key));
        assert_eq!(said(real), said(fake), "delete {key}");
    }
    /// Every key under a prefix, read through all pages. S3 pages at 1,000 and the simulated bucket pages small listings, so
    /// the pages can't match. `real_s3.rs` holds S3's paging.
    async fn list(&mut self, under: &str) -> Vec<String> {
        let mut token = None;
        let mut real = vec![];
        loop {
            let op = Operation::list(self.at(under), token.take());
            let response = self.s3.execute(&op).await;
            let Response::Listed { keys, next } = response else {
                panic!("not a listing: {response:?}");
            };
            let inside = keys
                .iter()
                .map(|key| key.strip_prefix(&self.prefix).unwrap().to_owned());
            real.extend(inside);
            if next.is_none() {
                break;
            }
            token = next;
        }
        let mut fake = vec![];
        loop {
            let response = self.memory.execute(&Operation::list(under, token.take()));
            let Response::Listed { keys, next } = response else {
                panic!("not a listing: {response:?}");
            };
            fake.extend(keys);
            if next.is_none() {
                break;
            }
            token = next;
        }
        assert_eq!(real, fake, "list {under}");
        real
    }
}

fn said(response: Response) -> Said {
    match response {
        Response::Stored { .. } => Said::Stored,
        Response::Found { bytes, .. } => Said::Found(bytes),
        Response::Conflict => Said::Conflict,
        Response::Contended => Said::Contended,
        Response::Missing => Said::Missing,
        Response::Deleted => Said::Deleted,
        Response::Failed(_) | Response::Refused(_) => Said::Failed,
        Response::Listed { keys, .. } => Said::Listed(keys),
    }
}

#[tokio::test]
async fn every_conditional_outcome_matches_the_simulated_bucket() {
    let Some(mut both) = Both::new("conditions").await else {
        return;
    };
    assert_eq!(both.get("object").await, Said::Missing);
    let first = both.create("object", b"1").await.expect("the first create");
    assert!(
        both.create("object", b"2").await.is_none(),
        "a second create"
    );
    assert_eq!(both.get("object").await, Said::Found(b"1".to_vec()));
    let second = both.swap("object", &first, b"3").await.expect("a swap");
    assert!(
        both.swap("object", &first, b"4").await.is_none(),
        "a stale swap"
    );
    assert_eq!(both.get("object").await, Said::Found(b"3".to_vec()));
    both.swap_on_nothing("nothing", &second).await;
}

#[tokio::test]
async fn a_listing_holds_what_the_simulated_bucket_holds_in_the_same_order() {
    let Some(mut both) = Both::new("listing").await else {
        return;
    };
    for txid in 1..=8 {
        both.create(&format!("actors/a/e1/{txid}"), &[txid])
            .await
            .unwrap();
    }
    both.create("actors/a/owner.json", &[0]).await.unwrap();
    let expected: Vec<String> = (1..=8).map(|t| format!("actors/a/e1/{t}")).collect();
    assert_eq!(both.list("actors/a/e").await, expected);
}

#[tokio::test]
async fn a_wrong_checksum_is_refused_and_stores_nothing() {
    let Some(both) = Both::new("checksums").await else {
        return;
    };
    let good = Operation::put_checked(
        both.at("good"),
        Condition::Absent,
        b"1".to_vec(),
        sha256_base64(b"1"),
    );
    let bad = Operation::put_checked(
        both.at("bad"),
        Condition::Absent,
        b"2".to_vec(),
        sha256_base64(b"1"),
    );
    assert!(matches!(
        both.s3.execute(&good).await,
        Response::Stored { .. }
    ));
    assert!(matches!(both.s3.execute(&bad).await, Response::Failed(_)));
    assert_eq!(
        both.s3.execute(&Operation::get(both.at("bad"))).await,
        Response::Missing
    );
    assert!(matches!(
        both.s3.execute(&Operation::get(both.at("good"))).await,
        Response::Found { bytes, .. } if bytes == b"1"
    ));
}

#[tokio::test]
async fn a_delete_matches_the_simulated_bucket() {
    let Some(mut both) = Both::new("delete").await else {
        return;
    };
    let key = "wake/2026-11-28/09/00/account-42/7-31";
    // A delete of a key that never existed succeeds, as on S3.
    both.delete(key).await;
    assert_eq!(both.get(key).await, Said::Missing);
    both.create(key, &[]).await.unwrap();
    // A second create fails, so the entry really is there.
    assert!(both.create(key, &[]).await.is_none());
    assert_eq!(both.list("wake/").await, [key]);
    both.delete(key).await;
    assert_eq!(both.get(key).await, Said::Missing);
    assert!(both.list("wake/").await.is_empty());
    both.delete(key).await;
    // The key is free again once deleted.
    both.create(key, &[]).await.unwrap();
    assert_eq!(both.get(key).await, Said::Found(vec![]));
}

#[tokio::test]
async fn a_delete_leaves_other_keys_and_a_later_tag_check_does_not_store() {
    let Some(mut both) = Both::new("tags").await else {
        return;
    };
    both.create("wake/a/1", &[1]).await.unwrap();
    let gone = both.create("wake/a/2", &[2]).await.unwrap();
    both.delete("wake/a/2").await;
    both.swap_on_nothing("wake/a/2", &gone).await;
    assert_eq!(both.list("wake/").await, ["wake/a/1"]);
    assert_eq!(both.get("wake/a/1").await, Said::Found(vec![1]));
}

#[tokio::test]
async fn a_listing_holds_the_same_after_deletes() {
    let Some(mut both) = Both::new("after-deletes").await else {
        return;
    };
    for name in 0..8 {
        both.create(&format!("wake/{name}"), &[]).await.unwrap();
    }
    for name in [0, 3, 6] {
        both.delete(&format!("wake/{name}")).await;
    }
    let expected: Vec<String> = [1, 2, 4, 5, 7]
        .iter()
        .map(|n| format!("wake/{n}"))
        .collect();
    assert_eq!(both.list("wake/").await, expected);
}
