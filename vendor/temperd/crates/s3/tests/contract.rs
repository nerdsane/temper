//! The adapter over HTTP must give the same answers the simulation's bucket gives.
//!
//! The endpoint here is a loopback server around `MemoryBucket`, so this checks
//! the adapter's requests, headers and error mapping. It does not check AWS.
use temperd_dst::{MemoryBucket, sha256_base64};
use temperd_loopback::{client, with_server};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{Effect, Event, Now, Ownership, Process, Request, owner_key};
use temperd_s3::Bucket;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test]
async fn the_adapter_matches_the_simulated_bucket_on_every_conditional_outcome() {
    with_server(async |s3| {
        let mut memory = MemoryBucket::default();
        let key = owner_key("account/42");
        let put = |condition, body: &[u8]| Operation::put(key.clone(), condition, body.to_vec());
        let Response::Stored { etag: first } = memory.execute(&put(Condition::Absent, b"1")) else {
            panic!("create failed");
        };
        let mut memory = MemoryBucket::default();
        let script = [
            Operation::get(key.clone()),
            put(Condition::Matches(first.clone()), b"0"),
            put(Condition::Absent, b"1"),
            put(Condition::Absent, b"2"),
            Operation::get(key.clone()),
            put(Condition::Matches(first.clone()), b"3"),
            put(Condition::Matches(first), b"4"),
            Operation::get(key.clone()),
        ];
        for op in &script {
            assert_eq!(s3.execute(op).await, memory.execute(op), "{op:?}");
        }
    })
    .await;
}

#[tokio::test]
async fn the_adapter_pages_a_listing_as_the_simulated_bucket_does() {
    with_server(async |s3| {
        let mut memory = MemoryBucket::default();
        for txid in 1..=8 {
            let key = format!("actors/a/e1/{txid}");
            let op = Operation::put(key, Condition::Absent, vec![txid]);
            assert_eq!(s3.execute(&op).await, memory.execute(&op));
        }
        let other = Operation::put("actors/a/owner.json", Condition::Absent, vec![0]);
        assert_eq!(s3.execute(&other).await, memory.execute(&other));

        let mut token = None;
        let mut pages = 0;
        let mut seen = vec![];
        loop {
            let op = Operation::list("actors/a/e", token.take());
            let response = s3.execute(&op).await;
            assert_eq!(response, memory.execute(&op));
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
        assert!(pages > 1, "the bucket pages small listings");
        let mut expected: Vec<String> = (1..=8).map(|t| format!("actors/a/e1/{t}")).collect();
        expected.sort();
        assert_eq!(seen, expected);
    })
    .await;
}

#[tokio::test]
async fn the_adapter_sends_the_checksum_and_a_refusal_stores_nothing() {
    with_server(async |s3| {
        let good =
            Operation::put_checked("k", Condition::Absent, b"1".to_vec(), sha256_base64(b"1"));
        let bad =
            Operation::put_checked("j", Condition::Absent, b"2".to_vec(), sha256_base64(b"1"));
        assert!(matches!(s3.execute(&good).await, Response::Stored { .. }));
        assert!(matches!(s3.execute(&bad).await, Response::Failed(_)));
        assert_eq!(s3.execute(&Operation::get("j")).await, Response::Missing);
        assert!(matches!(
            s3.execute(&Operation::get("k")).await,
            Response::Found { bytes, .. } if bytes == b"1"
        ));
    })
    .await;
}

#[tokio::test]
async fn the_adapter_matches_the_simulated_bucket_on_delete() {
    with_server(async |s3| {
        let mut memory = MemoryBucket::default();
        let key = "wake/2026-11-28/09/00/account-42/7-31";
        let create = Operation::put(key, Condition::Absent, vec![]);
        let script = [
            // A delete of a key that never existed succeeds, as on S3.
            Operation::delete(key),
            Operation::get(key),
            create.clone(),
            // A second create fails, so the entry really is there.
            create.clone(),
            Operation::list("wake/", None),
            Operation::delete(key),
            Operation::get(key),
            Operation::list("wake/", None),
            Operation::delete(key),
            // The key is free again once deleted.
            create,
            Operation::get(key),
        ];
        for op in &script {
            assert_eq!(s3.execute(op).await, memory.execute(op), "{op:?}");
        }
        assert!(matches!(
            memory.execute(&Operation::get(key)),
            Response::Found { .. }
        ));
    })
    .await;
}

#[tokio::test]
async fn a_delete_leaves_other_keys_and_a_later_tag_check_fails() {
    with_server(async |s3| {
        let mut memory = MemoryBucket::default();
        let kept = Operation::put("wake/a/1", Condition::Absent, vec![1]);
        let gone = Operation::put("wake/a/2", Condition::Absent, vec![2]);
        assert_eq!(s3.execute(&kept).await, memory.execute(&kept));
        let Response::Stored { etag } = s3.execute(&gone).await else {
            panic!("the create must store");
        };
        memory.execute(&gone);
        let script = [
            Operation::delete("wake/a/2"),
            Operation::put("wake/a/2", Condition::Matches(etag), vec![3]),
            Operation::list("wake/", None),
            Operation::get("wake/a/1"),
        ];
        for op in &script {
            assert_eq!(s3.execute(op).await, memory.execute(op), "{op:?}");
        }
    })
    .await;
}

#[tokio::test]
async fn a_listing_pages_the_same_after_deletes() {
    with_server(async |s3| {
        let mut memory = MemoryBucket::default();
        for name in 0..8 {
            let op = Operation::put(format!("wake/{name}"), Condition::Absent, vec![]);
            assert_eq!(s3.execute(&op).await, memory.execute(&op));
        }
        for name in [0, 3, 6] {
            let op = Operation::delete(format!("wake/{name}"));
            assert_eq!(s3.execute(&op).await, memory.execute(&op));
        }
        let mut token = None;
        let mut seen = vec![];
        loop {
            let op = Operation::list("wake/", token.take());
            let response = s3.execute(&op).await;
            assert_eq!(response, memory.execute(&op));
            let Response::Listed { keys, next } = response else {
                panic!("not a listing: {response:?}");
            };
            seen.extend(keys);
            if next.is_none() {
                break;
            }
            token = next;
        }
        let expected: Vec<String> = [1, 2, 4, 5, 7]
            .iter()
            .map(|n| format!("wake/{n}"))
            .collect();
        assert_eq!(seen, expected);
    })
    .await;
}

/// Run one process's requests through the adapter until it is idle.
async fn settle(s3: &Bucket, core: &mut Ownership, event: Event) -> Vec<Effect> {
    let now = Now {
        wall_ms: 1,
        mono_ms: 1,
    };
    let mut queue = vec![event];
    let mut notices = vec![];
    while let Some(event) = queue.pop() {
        for effect in core.step(now, event) {
            if let Effect::Send(Request { id, operation }) = effect {
                queue.push(Event::Completed(id, s3.execute(&operation).await));
            } else {
                notices.push(effect);
            }
        }
    }
    notices
}

#[tokio::test]
async fn startup_probe_claim_check_and_routing_run_through_the_adapter() {
    with_server(async |s3| {
        let mut first = Ownership::new(Process { node: 1, boot: 1 }, "a");
        settle(&s3, &mut first, Event::Start).await;
        assert!(first.is_live(), "the probe must pass over HTTP");

        let claim = Event::Claim("account/42".into());
        let notices = settle(&s3, &mut first, claim.clone()).await;
        let Some(Effect::Restore(activation)) = notices.first().cloned() else {
            panic!("no restore: {notices:?}");
        };
        assert_eq!(activation.epoch, 1);
        let restored = Event::Restored {
            activation: activation.clone(),
            txid: 0,
        };
        settle(&s3, &mut first, restored).await;
        let durable = Event::Durable {
            activation: activation.clone(),
            txid: 0,
        };
        settle(&s3, &mut first, durable).await;
        let handled = Event::Handled {
            activation,
            reply: 7,
            observed_txid: 0,
        };
        let notices = settle(&s3, &mut first, handled).await;
        assert!(
            matches!(notices.first(), Some(Effect::Release { replies, .. }) if replies == &[7]),
            "{notices:?}"
        );

        let mut second = Ownership::new(Process { node: 2, boot: 1 }, "b");
        settle(&s3, &mut second, Event::Start).await;
        let notices = settle(&s3, &mut second, claim).await;
        assert!(
            matches!(notices.first(), Some(Effect::Route { node: 1, .. })),
            "{notices:?}"
        );
    })
    .await;
}

#[tokio::test]
async fn an_unreachable_endpoint_is_an_unknown_outcome() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let s3 = client(&endpoint);
    let response = s3
        .execute(&Operation::put("k", Condition::Absent, vec![1]))
        .await;
    assert!(matches!(response, Response::Failed(_)), "{response:?}");
    let response = s3.execute(&Operation::delete("k")).await;
    assert!(matches!(response, Response::Failed(_)), "{response:?}");
}

/// What the adapter makes of a PUT that hears this status from a server that answers nothing else.
/// The loopback server and the simulated bucket never answer 409.
async fn a_put_that_hears(status: &str, code: &str) -> Response {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let s3 = client(&format!("http://{}", listener.local_addr().unwrap()));
    let serve = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = vec![];
        // The headers, then the one byte of the body.
        while !request
            .windows(5)
            .any(|w| w.starts_with(b"\r\n\r\n") && w[4] == b'1')
        {
            assert_ne!(stream.read_buf(&mut request).await.unwrap(), 0);
        }
        let body = format!("<Error><Code>{code}</Code><Message>from the test</Message></Error>");
        let length = body.len();
        let answer = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/xml\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
        );
        stream.write_all(answer.as_bytes()).await.unwrap();
    };
    let op = Operation::put("k", Condition::Absent, b"1".to_vec());
    let (answer, ()) = tokio::join!(s3.execute(&op), serve);
    answer
}

#[tokio::test]
async fn a_409_is_contended_and_a_412_is_a_conflict() {
    assert_eq!(
        a_put_that_hears("409 Conflict", "ConditionalRequestConflict").await,
        Response::Contended
    );
    assert_eq!(
        a_put_that_hears("412 Precondition Failed", "PreconditionFailed").await,
        Response::Conflict
    );
    let other = a_put_that_hears("503 Slow Down", "SlowDown").await;
    assert!(matches!(other, Response::Failed(_)), "{other:?}");
}
