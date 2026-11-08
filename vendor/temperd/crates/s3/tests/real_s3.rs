//! The same contract against a real S3 bucket.
//!
//! Compiled to do nothing unless `TEMPERD_S3_TEST_BUCKET` names a bucket at build
//! time. Credentials and region come from the standard AWS environment:
//!
//! ```text
//! TEMPERD_S3_TEST_BUCKET=my-bucket AWS_REGION=us-east-1 \\
//!     cargo test -p temperd-s3 --test real_s3 -- --nocapture
//! ```
//!
//! Each run writes about 1,000 small objects under `temperd-contract/<time>/` and
//! leaves most of them there. Point it at a scratch bucket with an expiry rule.
use aws_sdk_s3::config::Builder;
use std::time::UNIX_EPOCH;
use temper_sdk::determinism::time;
use temperd_dst::sha256_base64;
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_s3::Bucket;

const BUCKET: Option<&str> = option_env!("TEMPERD_S3_TEST_BUCKET");

/// S3 returns at most this many keys per listing page.
const S3_PAGE: usize = 1000;

async fn bucket(name: &str) -> Bucket {
    let shared = aws_config::load_from_env().await;
    Bucket::new(Builder::from(&shared), name, None)
}

fn run_prefix() -> String {
    let at = time::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("temperd-contract/{}", at.as_millis())
}

#[tokio::test]
async fn conditional_writes_checksums_and_listing_behave_as_the_store_contract_says() {
    let Some(name) = BUCKET else {
        return;
    };
    let s3 = bucket(name).await;
    let prefix = run_prefix();
    let key = format!("{prefix}/object");

    assert_eq!(
        s3.execute(&Operation::get(key.clone())).await,
        Response::Missing
    );
    let create = |bytes: &[u8]| Operation::put(key.clone(), Condition::Absent, bytes.to_vec());
    let Response::Stored { etag } = s3.execute(&create(b"1")).await else {
        panic!("the first write must store");
    };
    assert_eq!(s3.execute(&create(b"2")).await, Response::Conflict);
    let swap = |tag: &str, bytes: &[u8]| {
        Operation::put(key.clone(), Condition::Matches(tag.into()), bytes.to_vec())
    };
    let Response::Stored { etag: second } = s3.execute(&swap(&etag, b"3")).await else {
        panic!("a matching tag must store");
    };
    assert_eq!(s3.execute(&swap(&etag, b"4")).await, Response::Conflict);
    assert_eq!(
        s3.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: second,
            bytes: b"3".to_vec()
        }
    );

    let refused = format!("{prefix}/refused");
    let bad = Operation::put_checked(
        &refused,
        Condition::Absent,
        b"2".to_vec(),
        sha256_base64(b"1"),
    );
    assert!(matches!(s3.execute(&bad).await, Response::Failed(_)));
    assert_eq!(
        s3.execute(&Operation::get(refused)).await,
        Response::Missing
    );

    let good = Operation::put_checked(
        format!("{prefix}/checked"),
        Condition::Absent,
        b"1".to_vec(),
        sha256_base64(b"1"),
    );
    assert!(matches!(s3.execute(&good).await, Response::Stored { .. }));

    let deleted = format!("{prefix}/deleted");
    let create_deleted = Operation::put(&deleted, Condition::Absent, vec![]);
    assert_eq!(
        s3.execute(&Operation::delete(&deleted)).await,
        Response::Deleted,
        "a delete of a key that never existed must succeed"
    );
    assert!(matches!(
        s3.execute(&create_deleted).await,
        Response::Stored { .. }
    ));
    assert_eq!(
        s3.execute(&Operation::delete(&deleted)).await,
        Response::Deleted
    );
    assert_eq!(
        s3.execute(&Operation::get(&deleted)).await,
        Response::Missing
    );
    assert!(matches!(
        s3.execute(&create_deleted).await,
        Response::Stored { .. }
    ));

    let listed = format!("{prefix}/listed/");
    let mut expected: Vec<String> = (0..=S3_PAGE).map(|i| format!("{listed}{i}")).collect();
    expected.sort();
    for key in &expected {
        let op = Operation::put(key, Condition::Absent, vec![]);
        assert!(matches!(s3.execute(&op).await, Response::Stored { .. }));
    }
    let mut token = None;
    let mut pages = 0;
    let mut seen = vec![];
    loop {
        let response = s3.execute(&Operation::list(&listed, token.take())).await;
        let Response::Listed { keys, next } = response else {
            panic!("not a listing: {response:?}");
        };
        seen.extend(keys);
        pages += 1;
        if next.is_none() {
            break;
        }
        token = next;
    }
    assert_eq!(pages, 2);
    assert_eq!(seen, expected);
}
