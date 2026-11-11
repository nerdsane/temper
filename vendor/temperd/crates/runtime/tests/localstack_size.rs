//! What the fake bucket may hide: sizes, listings, ETags, checksums, what each error maps to, and whether
//! a conditional write is atomic. See `scripts/localstack_tests.py`.
//!
//! Where AWS's documented behaviour is known to differ from what LocalStack does, the comment says so.
//! Times are context, and say nothing of real storage.
mod localstack_support;

use localstack_support::{
    Answer, Ask, Cloud, Dir, Failure, Kind, Lose, Node, POSTGRES_URL, Rules, noise, now_ms,
    options, postgres_store_unchecked, put, s3_only,
};
use std::sync::Arc;
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_dst::sha256_base64;
use temperd_execution::Outcome;
use temperd_ownership::store::{Condition, ObjectStore, Operation, Response};
use temperd_ownership::{Owner, RENEW_MS, owner_key};
use temperd_runtime::spawn;
use temperd_s3::Bucket;

fn stored(response: Response) -> String {
    match response {
        Response::Stored { etag } => etag,
        other => panic!("not stored: {other:?}"),
    }
}

fn pages(cloud: &Cloud, prefix: &str) -> Vec<Vec<String>> {
    let mut all = vec![];
    let mut token = None;
    loop {
        let Response::Listed { keys, next } = cloud.execute(&Operation::list(prefix, token.take()))
        else {
            panic!("not a listing");
        };
        all.push(keys);
        if next.is_none() {
            return all;
        }
        token = next;
    }
}

fn store_all(cloud: &Cloud, keys: &[String]) {
    let client = cloud.direct();
    cloud.threads.block_on(async {
        let mut tasks = vec![];
        for chunk in keys.chunks(keys.len().div_ceil(16).max(1)) {
            let chunk = chunk.to_vec();
            let client = client.clone();
            tasks.push(spawn::task(
                &tokio::runtime::Handle::current(),
                async move {
                    for key in chunk {
                        let op = Operation::put(key, Condition::Absent, vec![]);
                        stored(client.execute(&op).await);
                    }
                },
            ));
        }
        for task in tasks {
            task.await.unwrap();
        }
    });
}

// ---- Listings ----

/// 2,500 keys come back 1,000 to a page in key order, the 999th-key case stays one page, and the fake's
/// "numbers sort as text" holds.
#[test]
fn listing_pages_at_one_thousand_in_key_order() {
    let Some(cloud) = Cloud::new("paging") else {
        return;
    };
    let mut keys: Vec<String> = (0..2_500).map(|i| format!("many/{i}")).collect();
    store_all(&cloud, &keys);
    keys.sort();
    let found = pages(&cloud, "many/");
    let sizes: Vec<usize> = found.iter().map(Vec::len).collect();
    println!("pages of {sizes:?}");
    assert_eq!(sizes, vec![1_000, 1_000, 500]);
    assert_eq!(found.concat(), keys);

    // Control: fewer keys than a page give one page and no token. A wrong page count above would show.
    let few: Vec<String> = (0..999).map(|i| format!("few/{i}")).collect();
    store_all(&cloud, &few);
    assert_eq!(pages(&cloud, "few/").len(), 1);
    // A prefix with nothing under it is an empty page, not an error.
    assert_eq!(pages(&cloud, "nothing/"), vec![Vec::<String>::new()]);
}

/// The scan and the restore rely on UTF-8 binary order, which AWS documents for general purpose buckets.
#[test]
fn listing_order_is_by_bytes_for_keys_the_system_makes() {
    let Some(cloud) = Cloud::new("order") else {
        return;
    };
    let mut keys: Vec<String> = [
        "wake/2026-11-28/09/00/a/7-31",
        "wake/2026-11-28/09/00/a%20b/7-31",
        "wake/2026-11-28/09/00/a-b/7-31",
        "wake/2026-11-28/09/00/a_b/7-31",
        "wake/2026-11-28/09/00/A/7-31",
        "wake/2026-11-28/09/01/a/7-31",
        "wake/2026-11-28/10/00/a/7-31",
        "wake/2026-11-29/00/00/a/1-1",
        "wake/scanner.json",
        "wake/2026-11-28/09/00/\u{e4}/1-1",
        "wake/2026-11-28/09/00/\u{1f600}/1-1",
        "wake/2026-11-28/09/00/\u{ffee}/1-1",
    ]
    .iter()
    .map(|k| (*k).to_owned())
    .collect();
    store_all(&cloud, &keys);
    keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    assert_eq!(cloud.keys("wake/"), keys);
}

// ---- ETags ----

/// The ETag a write returns is the one a read returns, quoted, and it works as a condition in that form.
#[test]
fn etags_are_the_same_quoted_string_from_a_write_and_a_read() {
    let Some(cloud) = Cloud::new("etags") else {
        return;
    };
    let tag = stored(cloud.execute(&Operation::put("k", Condition::Absent, b"1".to_vec())));
    println!("etag {tag}");
    // The quotes are S3's form of a tag. Postgres's tag is the hex of the bytes' SHA-256, and temperd
    // only ever hands a tag back as it got it, so the form is S3's question alone.
    if cloud.kind == Kind::S3 {
        assert!(tag.starts_with('"') && tag.ends_with('"'), "{tag}");
    } else {
        println!("ONE CHECK NOT CARRIED OVER to Postgres: that the tag is quoted, as S3 writes it");
    }
    assert_eq!(cloud.found("k").unwrap().0, tag);

    // The same bytes make the same tag, as on S3 and in the fake, so a swap back to old bytes cannot
    // tell itself from the older record. Lease and owner records always differ in content.
    let again = stored(cloud.execute(&Operation::put(
        "k",
        Condition::Matches(tag.clone()),
        b"1".to_vec(),
    )));
    assert_eq!(again, tag);

    // Unquoted: nothing in temperd sends this. It is here so the report can say what LocalStack does.
    let bare = tag.trim_matches('"').to_owned();
    let unquoted = cloud.execute(&Operation::put(
        "k",
        Condition::Matches(bare),
        b"2".to_vec(),
    ));
    println!("If-Match with the tag unquoted: {unquoted:?}");

    // Control: a wrong tag in the right form is refused, so the checks above could fail.
    let wrong = "\"00000000000000000000000000000000\"".to_owned();
    let refused = cloud.execute(&Operation::put(
        "k",
        Condition::Matches(wrong),
        b"3".to_vec(),
    ));
    assert_eq!(refused, Response::Conflict);
}

// ---- Checksums ----

#[test]
fn checksums_refuse_wrong_bytes_and_store_nothing() {
    let Some(cloud) = Cloud::new("checksums") else {
        return;
    };
    let right = Operation::put_checked(
        "good",
        Condition::Absent,
        b"1".to_vec(),
        sha256_base64(b"1"),
    );
    stored(cloud.execute(&right));
    let wrong = Operation::put_checked(
        "wrong",
        Condition::Absent,
        b"2".to_vec(),
        sha256_base64(b"1"),
    );
    let answer = cloud.execute(&wrong);
    println!("wrong checksum: {answer:?}");
    assert!(matches!(answer, Response::Failed(_)), "{answer:?}");
    assert_eq!(cloud.found("wrong"), None);
    let malformed =
        Operation::put_checked("bad", Condition::Absent, b"2".to_vec(), "not base64 at all");
    let answer = cloud.execute(&malformed);
    println!("malformed checksum: {answer:?}");
    assert!(matches!(answer, Response::Failed(_)), "{answer:?}");
    assert_eq!(cloud.found("bad"), None);
    // The way an upload would meet it: the object stays readable. A write of a new key leaves nothing.
    // S3 decides the condition before the checksum and answers Conflict. The simulated store
    // (`crates/dst/src/bucket.rs`) and Postgres decide the checksum first and answer Failed, which says
    // less, so the order is S3's question alone.
    let (tag, _) = cloud.found("good").unwrap();
    let wrong = Operation::put_checked(
        "good",
        Condition::Absent,
        b"9".to_vec(),
        sha256_base64(b"1"),
    );
    let answer = cloud.execute(&wrong);
    if cloud.kind == Kind::S3 {
        assert_eq!(answer, Response::Conflict);
    } else {
        println!(
            "ONE CHECK NOT CARRIED OVER to Postgres: that the condition is decided before the checksum; it answered {answer:?}"
        );
        assert!(matches!(answer, Response::Failed(_)), "{answer:?}");
    }
    assert_eq!(cloud.found("good"), Some((tag, b"1".to_vec())));
}

/// LocalStack 4.2.0 only, with no part of temperd needed: a refused overwrite of an existing object
/// leaves its reads answering 200 with a Content-Length and never sending the body, until a good write.
/// AWS says "Amazon S3 never adds partial objects". temperd does not reach this today, because it never
/// sends `If-Match` with a checksum, and `If-None-Match` is decided first.
#[test]
#[ignore = "a LocalStack defect, not temperd's: a read after a BadDigest overwrite never gets its body"]
fn localstack_wedges_reads_after_a_refused_overwrite() {
    let Some(cloud) = Cloud::new("wedged") else {
        return;
    };
    let right = Operation::put_checked("k", Condition::Absent, b"1".to_vec(), sha256_base64(b"1"));
    let tag = stored(cloud.execute(&right));
    let wrong = Operation::put_checked(
        "k",
        Condition::Matches(tag.clone()),
        b"9".to_vec(),
        sha256_base64(b"1"),
    );
    assert!(matches!(cloud.execute(&wrong), Response::Failed(_)));
    // What S3's documentation says should happen: the old object, whole. This fails on LocalStack 4.2.0.
    assert_eq!(
        cloud.get("k"),
        Response::Found {
            etag: tag,
            bytes: b"1".to_vec()
        }
    );
}

// ---- What each error maps to ----

/// A status, its S3 error code, and what the adapter should make of them.
type Mapped = (u16, &'static str, fn(&Response) -> bool);

/// A status from a server, through the adapter, to a `Response`. The client tries once.
#[test]
fn errors_map_to_responses_with_one_attempt_each() {
    let Some(cloud) = Cloud::new("errors") else {
        return;
    };
    if !s3_only("it checks what the S3 adapter makes of S3's own HTTP statuses") {
        return;
    }
    let (client, recorder) = cloud.client(1);
    let table: [Mapped; 7] = [
        (412, "PreconditionFailed", |r| *r == Response::Conflict),
        (409, "ConditionalRequestConflict", |r| {
            *r == Response::Contended
        }),
        (500, "InternalError", |r| matches!(r, Response::Failed(_))),
        (503, "SlowDown", |r| matches!(r, Response::Failed(_))),
        (403, "AccessDenied", |r| matches!(r, Response::Failed(_))),
        (400, "BadDigest", |r| matches!(r, Response::Failed(_))),
        (404, "NoSuchKey", |r| matches!(r, Response::Failed(_))),
    ];
    for (status, code, expected) in table {
        recorder.set_rules(|r| {
            r.fail = vec![Failure {
                matches: "PUT key".into(),
                status,
                code: code.into(),
                left: 1,
            }];
        });
        let before = cloud.log().len();
        let op = Operation::put("key", Condition::Absent, b"1".to_vec());
        let answer = cloud.threads.block_on(client.execute(&op));
        let tries = cloud.log().len() - before;
        println!("PUT {status} {code}: {answer:?}, in {tries} attempt(s)");
        assert!(expected(&answer), "{status} gave {answer:?}");
        assert_eq!(tries, 1, "{status} was retried");
    }
    recorder.set_rules(|r| {
        r.fail = vec![Failure {
            matches: "GET key".into(),
            status: 503,
            code: "SlowDown".into(),
            left: 1,
        }];
    });
    let read = cloud
        .threads
        .block_on(client.execute(&Operation::get("key")));
    assert!(matches!(read, Response::Failed(_)), "{read:?}");
    // A missing key is the one 404 that means Missing, and a listing or a delete fails as a failure.
    assert_eq!(
        cloud
            .threads
            .block_on(client.execute(&Operation::get("key"))),
        Response::Missing
    );
}

/// With no bucket at all, nothing may look like an empty store: a claim that read `Missing` here would
/// believe it was the first owner.
#[test]
fn a_missing_bucket_is_a_failure_and_never_missing_or_empty() {
    let Some(cloud) = Cloud::new("nobucket") else {
        return;
    };
    // On Postgres, the same question of a database that does not exist on a server that does.
    let absent: Arc<dyn ObjectStore> = if cloud.kind == Kind::Postgres {
        let url = POSTGRES_URL.unwrap();
        let server = &url[..url.rfind('/').unwrap()];
        postgres_store_unchecked(&format!("{server}/no_such_database_here"))
    } else {
        let config = aws_sdk_s3::config::Builder::new()
            .region(aws_sdk_s3::config::Region::new("us-east-1"))
            .credentials_provider(aws_sdk_s3::config::Credentials::new(
                "t", "t", None, None, "dummy",
            ));
        Arc::new(Bucket::new(
            config,
            "no-such-bucket-here",
            Some(cloud.endpoint()),
        ))
    };
    for op in [
        Operation::get("k"),
        Operation::put("k", Condition::Absent, vec![]),
        Operation::list("k", None),
        Operation::delete("k"),
    ] {
        let answer = cloud.threads.block_on(absent.execute(&op));
        println!("{}: {answer:?}", op.key());
        assert!(matches!(answer, Response::Failed(_)), "{op:?}: {answer:?}");
    }
}

/// What a swap on a key that does not exist hears. `contract.rs` requires `Conflict` from the loopback
/// server, which answers 412. AWS's conditional write guide says "If there's no current object version
/// with the same name ... the operation fails with a `404 Not Found` error", and LocalStack does that, so
/// the adapter says `Failed` here where the fake says `Conflict`.
#[test]
fn a_swap_on_a_missing_key_is_reported() {
    let Some(cloud) = Cloud::new("swapmissing") else {
        return;
    };
    let op = Operation::put("gone", Condition::Matches("\"abc\"".into()), b"1".to_vec());
    let answer = cloud.execute(&op);
    println!("If-Match on a missing key: {answer:?}");
    assert_eq!(cloud.found("gone"), None, "it stored");
    assert_ne!(
        std::mem::discriminant(&answer),
        std::mem::discriminant(&Response::Stored {
            etag: String::new()
        })
    );
}

// ---- Atomic conditions ----

async fn race(client: &Arc<dyn ObjectStore>, ops: Vec<Operation>) -> Vec<Response> {
    let mut tasks = vec![];
    for op in ops {
        let client = client.clone();
        tasks.push(spawn::task(
            &tokio::runtime::Handle::current(),
            async move { client.execute(&op).await },
        ));
    }
    let mut answers = vec![];
    for task in tasks {
        answers.push(task.await.unwrap());
    }
    answers
}

fn winners(answers: &[Response]) -> usize {
    answers
        .iter()
        .filter(|r| matches!(r, Response::Stored { .. }))
        .count()
}

/// Everything in ownership rests on this: of many writes that race one condition, one wins. A store that
/// breaks it makes two owners, so every ownership result here is only as good as this check.
fn racing_writes_have_one_winner(
    client: &Arc<dyn ObjectStore>,
    cloud: &Cloud,
    rounds: usize,
) -> (usize, usize, Vec<String>) {
    let width = 32;
    let (mut absent_extra, mut match_extra) = (0, 0);
    let mut others = vec![];
    for round in 0..rounds {
        let key = format!("race/{round}");
        let creates = (0..width)
            .map(|i| Operation::put(&key, Condition::Absent, format!("c{i}").into_bytes()))
            .collect();
        let answers = cloud.threads.block_on(race(client, creates));
        absent_extra += winners(&answers).saturating_sub(1);
        if winners(&answers) == 0 {
            others.push(format!("no winner of a create on {key}: {answers:?}"));
        }
        let (tag, _) = cloud.found(&key).unwrap();
        let swaps = (0..width)
            .map(|i| {
                Operation::put(
                    &key,
                    Condition::Matches(tag.clone()),
                    format!("s{i}").into_bytes(),
                )
            })
            .collect();
        let answers = cloud.threads.block_on(race(client, swaps));
        match_extra += winners(&answers).saturating_sub(1);
        for answer in &answers {
            if !matches!(
                answer,
                Response::Stored { .. } | Response::Conflict | Response::Contended
            ) {
                others.push(format!("{answer:?}"));
            }
        }
    }
    (absent_extra, match_extra, others)
}

#[test]
fn racing_conditional_writes_have_one_winner() {
    let Some(cloud) = Cloud::new("atomic") else {
        return;
    };
    let (absent, swaps, others) = racing_writes_have_one_winner(&cloud.direct(), &cloud, 50);
    println!(
        "50 rounds of 32: {absent} extra creates won, {swaps} extra swaps won, other answers {others:?}"
    );
    assert_eq!((absent, swaps), (0, 0));
    assert_eq!(others, Vec::<String>::new());
}

/// Control: take the conditions off the requests, and the same check sees many winners.
#[test]
fn control_racing_writes_with_no_conditions_have_many_winners() {
    let Some(cloud) = Cloud::new("atomiccontrol") else {
        return;
    };
    if !s3_only("its fault, a write with its condition taken off, can only be made below the store")
    {
        return;
    }
    let (client, recorder) = cloud.client(1);
    recorder.set_rules(|r| r.strip_conditions = true);
    let client: Arc<dyn ObjectStore> = Arc::new(client);
    let (absent, swaps, _) = racing_writes_have_one_winner(&client, &cloud, 3);
    println!("{absent} extra creates won, {swaps} extra swaps won");
    assert!(
        absent > 0 && swaps > 0,
        "the check cannot see a broken store"
    );
}

// ---- Keys ----

/// Actor names become keys through percent encoding, which then goes through the SDK's own encoding. Each
/// name goes through a claim, an upload, a handoff, a restore on another node, and a timer's entry.
#[test]
fn awkward_actor_names_survive_a_restore_and_a_timer() {
    let Some(cloud) = Cloud::new("names") else {
        return;
    };
    let dir = Dir::new("names");
    let actors = [
        "a b",
        "a+b",
        "a/b",
        "a%2Fb",
        "%",
        "..",
        ".",
        "a?b=c&d",
        "\u{e4}\u{1f600}",
        "a\nb",
        "<&>",
        "*",
        "worker/1",
    ];
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    for actor in &actors {
        first.ok(actor, &put("k", actor.as_bytes()));
        first.ok(
            actor,
            &Ask::SetTimer {
                after_ms: 3_600_000,
                to: "witness".into(),
                id: 1,
            },
        );
    }
    let wake = cloud.keys("wake/");
    println!(
        "{} keys under wake/, for example {:?}",
        wake.len(),
        wake.last()
    );
    let owned: Vec<String> = actors.iter().map(|a| (*a).to_owned()).collect();
    first.shut_down(&owned);
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    for actor in &actors {
        assert_eq!(
            second.get(actor, "k"),
            actor.as_bytes().to_vec(),
            "{actor:?}"
        );
        let (_, bytes) = cloud.found(&owner_key(actor)).unwrap();
        let owner: Owner = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(owner.epoch, 2, "{actor:?}");
    }
    assert!(wake.len() >= actors.len(), "{wake:?}");
    assert!(second.stopped.is_none(), "{:?}", second.stopped);
}

/// An actor name long enough to pass S3's limit of 1,024 bytes on a key, which AWS documents. What does
/// the caller hear, and does the node go on?
#[test]
fn an_actor_name_past_the_key_limit_is_reported() {
    let Some(cloud) = Cloud::new("longname") else {
        return;
    };
    let dir = Dir::new("longname");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    let actor = "x".repeat(1_100);
    let id = node.send(&actor, &put("k", b"1"));
    let answer = node.answer(id);
    println!(
        "a name of {} bytes: {answer:?}, stopped {:?}",
        actor.len(),
        node.stopped
    );
    let statuses: Vec<_> = cloud
        .log()
        .iter()
        .filter(|r| r.key.contains("xxxx"))
        .map(|r| (r.method.clone(), r.status))
        .collect();
    println!("its requests: {statuses:?}");
    // What a read of its owner record answers: LocalStack says Missing, Postgres refuses the key and
    // says Failed. Neither is Found.
    let record = cloud.get(&owner_key(&actor));
    println!("a read of its owner record: {record:?}");
    assert!(!matches!(record, Response::Found { .. }), "{record:?}");
    // The node goes on either way, for the other actors.
    node.ok("other", &put("k", b"1"));
    assert!(node.stopped.is_none(), "{:?}", node.stopped);
}

// ---- Large files ----

/// How long small requests to the same server take while a large one runs, with nothing of temperd
/// around them. This says what LocalStack itself does under a large upload.
struct Canary {
    stop: tokio::sync::watch::Sender<bool>,
    worst: tokio::task::JoinHandle<(u128, usize)>,
}
impl Canary {
    fn start(cloud: &Cloud) -> Self {
        let client = cloud.direct();
        let stop = tokio::sync::watch::channel(false).0;
        let stopping = stop.subscribe();
        let worst = spawn::task(cloud.threads.handle(), async move {
            let (mut worst, mut count) = (0, 0);
            while !*stopping.borrow() {
                let begun = now_ms();
                let _ = client.execute(&Operation::get("canary-nothing")).await;
                worst = worst.max(now_ms() - begun);
                count += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            (worst, count)
        });
        Self { stop, worst }
    }
    fn end(self, cloud: &Cloud) -> (u128, usize) {
        self.stop.send_replace(true);
        cloud.threads.block_on(self.worst).unwrap()
    }
}

/// The adapter alone: a large object goes up with its checksum and comes back the same, and a wrong
/// checksum on a large object stores nothing.
fn large_object_round_trip(name: &str, mib: usize) {
    let Some(cloud) = Cloud::new(name) else {
        return;
    };
    let bytes = noise(0x1234, mib << 20);
    let sum = sha256_base64(&bytes);
    let canary = Canary::start(&cloud);
    let begun = now_ms();
    let op = Operation::put_checked("big", Condition::Absent, bytes.clone(), sum.clone());
    let tag = stored(cloud.execute(&op));
    let up = now_ms() - begun;
    let (upload_worst, upload_count) = canary.end(&cloud);
    let canary = Canary::start(&cloud);
    let begun = now_ms();
    let (read_tag, read) = cloud.found("big").unwrap();
    let down = now_ms() - begun;
    let (download_worst, download_count) = canary.end(&cloud);
    println!(
        "{mib} MiB: up {up} ms, slowest small read beside it {upload_worst} ms of {upload_count}; down {down} ms, slowest beside it {download_worst} ms of {download_count}"
    );
    assert_eq!(read_tag, tag);
    assert!(read == bytes, "the bytes differ");
    let wrong = Operation::put_checked("big-wrong", Condition::Absent, bytes, sha256_base64(b"1"));
    assert!(matches!(cloud.execute(&wrong), Response::Failed(_)));
    assert_eq!(cloud.found("big-wrong"), None);
}

#[test]
fn a_128_mib_object_goes_up_and_comes_back() {
    large_object_round_trip("big128", 128);
}

#[test]
fn a_240_mib_object_goes_up_and_comes_back() {
    large_object_round_trip("big240", 240);
}

/// The whole stack with a database that does not compress: a commit, its upload, a kill, and a restore
/// on another node, with renewals watched throughout.
fn large_actor_through_the_stack(name: &str, mib: usize) {
    let Some(cloud) = Cloud::new(name) else {
        return;
    };
    let dir = Dir::new(name);
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    first.ok("large", &put("start", b"1"));
    let begun = now_ms();
    let ask = Ask::PutNoise {
        key: "k".into(),
        bytes: mib << 20,
        seed: 0x77,
    };
    let answer = first.ok("large", &ask);
    assert!(answer.is_empty());
    let commit = now_ms() - begun;
    let end = now_ms();
    let gap = cloud.longest_renewal_gap(1, begun, end);
    let longest_step = first.runtime().longest_step_ms();
    let files = cloud.keys("actors/large/e1/");
    let mut stored_bytes = 0;
    for key in &files {
        stored_bytes += cloud.found(key).unwrap().1.len();
    }
    println!(
        "{mib} MiB: answered in {commit} ms, {} files of {} MiB, longest renewal gap {gap} ms, longest core step {longest_step} ms, stopped {:?}",
        files.len(),
        stored_bytes >> 20,
        first.stopped
    );
    let slowest_lease = cloud
        .log()
        .iter()
        .filter(|r| r.method == "PUT" && r.key == "nodes/1.json")
        .filter_map(|r| r.took_ms)
        .max();
    println!("slowest lease write {slowest_lease:?} ms");
    assert!(first.stopped.is_none(), "{:?}", first.stopped);
    assert!(
        gap < u128::from(RENEW_MS) + 2_000,
        "renewals fell behind: {gap} ms"
    );
    assert!(stored_bytes >= mib << 20, "this should not have compressed");
    first.stop();

    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    let begun = now_ms();
    let expected = noise(0x77, mib << 20);
    let last = mib - 1;
    let value = second.get("large", &format!("k-{last}"));
    let restore = now_ms() - begun;
    println!(
        "restored in {restore} ms on another node, longest core step {} ms, stopped {:?}",
        second.runtime().longest_step_ms(),
        second.stopped
    );
    assert!(value == expected[last << 20..], "the last value differs");
    assert!(
        second.get("large", "k-0") == expected[..1 << 20],
        "the first value differs"
    );
    assert_eq!(second.get("large", "start"), b"1".to_vec());
    assert!(second.stopped.is_none(), "{:?}", second.stopped);
}

#[test]
fn a_128_mib_actor_commits_and_restores_through_the_stack() {
    large_actor_through_the_stack("stack128", 128);
}

#[test]
fn a_240_mib_actor_commits_and_restores_through_the_stack() {
    large_actor_through_the_stack("stack240", 240);
}

// ---- Past one page, through the stack ----

/// More than a page of change files in one epoch: a kill leaves them with no final snapshot, so a
/// restore has to read past the first page, and apply them all.
#[test]
fn a_restore_reads_past_the_first_page_of_files() {
    let Some(cloud) = Cloud::new("manyfiles") else {
        return;
    };
    let dir = Dir::new("manyfiles");
    let mut o = options(1, 1, dir.path("one"));
    o.storage.snapshot_files = 100_000;
    o.storage.snapshot_bytes = 1 << 40;
    let mut first = Node::start(&cloud, o);
    first.wait_for_lease();
    let begun = now_ms();
    let writes: u64 = 1_100;
    for i in 0..writes {
        first.ok("a", &put(format!("k{i}"), &i.to_be_bytes()));
    }
    let files = cloud.keys("actors/a/e1/");
    println!(
        "{} files from {writes} writes in {} ms",
        files.len(),
        now_ms() - begun
    );
    assert!(files.len() > 1_000, "only {} files", files.len());
    first.stop();

    let before = cloud.log().len();
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    let begun = now_ms();
    assert_eq!(
        second.get("a", &format!("k{}", writes - 1)),
        (writes - 1).to_be_bytes().to_vec()
    );
    println!("restored in {} ms", now_ms() - begun);
    for i in (0..writes).step_by(97) {
        assert_eq!(second.get("a", &format!("k{i}")), i.to_be_bytes().to_vec());
    }
    let log = cloud.log();
    let later_pages = log[before..]
        .iter()
        .filter(|r| r.query.contains("continuation-token") && r.query.contains("actors"))
        .count();
    println!("later listing pages read: {later_pages}");
    assert!(later_pages >= 1, "the restore never read a second page");
    let reads = log[before..]
        .iter()
        .filter(|r| r.method == "GET" && r.key.starts_with("actors/a/e1/"))
        .count();
    assert!(reads > 1_000, "only {reads} files read");
}

/// Control: with one file held back from a restore's second page, by taking it from the bucket, the
/// restore stops at the gap, so later writes are not there. The test above could fail.
#[test]
fn control_a_gap_past_the_first_page_stops_the_restore_there() {
    let Some(cloud) = Cloud::new("gap") else {
        return;
    };
    let dir = Dir::new("gap");
    let mut o = options(1, 1, dir.path("one"));
    o.storage.snapshot_files = 100_000;
    o.storage.snapshot_bytes = 1 << 40;
    let mut first = Node::start(&cloud, o);
    first.wait_for_lease();
    let writes: u64 = 1_050;
    for i in 0..writes {
        first.ok("a", &put(format!("k{i}"), &i.to_be_bytes()));
    }
    first.stop();
    let gone = "actors/a/e1/1040";
    assert!(cloud.found(gone).is_some());
    assert_eq!(cloud.execute(&Operation::delete(gone)), Response::Deleted);
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    let last = second.get("a", &format!("k{}", writes - 1));
    println!("a write after the gap reads {last:?}");
    assert!(last.is_empty(), "a write past the gap was restored");
    assert_eq!(second.get("a", "k5"), 5_u64.to_be_bytes().to_vec());
}

/// More than a page of due entries, past the limit of first wakes in a scan. Each actor is woken, its
/// stale entry goes, and the listing's later pages are read.
#[test]
fn a_scan_reads_past_the_first_page_of_wake_entries() {
    let Some(cloud) = Cloud::new("manywakes") else {
        return;
    };
    let dir = Dir::new("manywakes");
    let count = 1_100;
    let keys: Vec<String> = (0..count)
        .map(|i| format!("wake/2026-01-01/00/00/fake-{i}/1-1"))
        .collect();
    store_all(&cloud, &keys);
    let mut o = options(1, 1, dir.path("root"));
    o.execution.timers.scan_ms = 1_000;
    o.execution.timers.scanner_renew_ms = 500;
    o.execution.timers.scanner_expiry_ms = 2_000;
    let begun = now_ms();
    let mut node = Node::start(&cloud, o);
    let deadline = time::monotonic() + Duration::from_secs(300);
    let mut left = keys.len();
    while left > 0 && time::monotonic() < deadline {
        node.pause(Duration::from_secs(5));
        left = cloud
            .keys("wake/2026")
            .iter()
            .filter(|k| k.contains("/fake-"))
            .count();
        println!("{left} entries left after {} ms", now_ms() - begun);
    }
    let log = cloud.log();
    let later_pages = log
        .iter()
        .filter(|r| r.query.contains("continuation-token") && r.query.contains("wake"))
        .count();
    let loaded = cloud
        .keys("actors/fake-")
        .iter()
        .filter(|k| k.ends_with("owner.json"))
        .count();
    println!(
        "{loaded} actors loaded, {later_pages} later pages read, stopped {:?}, longest core step {} ms",
        node.stopped,
        node.runtime().longest_step_ms()
    );
    assert!(later_pages >= 1, "the scan never read a second page");
    assert_eq!(loaded, count, "not every actor woke");
    assert_eq!(left, 0, "entries stayed");
    assert!(node.stopped.is_none(), "{:?}", node.stopped);
}

// ---- Errors from the store, on the way through the stack ----

/// A write whose upload hears this once still gets its Ok, and the row is on another node afterwards.
fn an_upload_that_hears(status: u16, code: &str, name: &str) {
    let what = format!("hears {status} {code}");
    an_upload_that(name, &what, |r| {
        r.fail = vec![Failure {
            matches: "PUT actors/a/e".into(),
            status,
            code: code.into(),
            left: 1,
        }];
    });
}

/// A write whose upload meets this rule once still gets its Ok, and the row is on another node
/// afterwards. Returns the log of the upload's requests.
fn an_upload_that(name: &str, what: &str, rule: impl FnOnce(&mut Rules)) -> Vec<String> {
    let Some(cloud) = Cloud::new(name) else {
        return vec![];
    };
    let dir = Dir::new(name);
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    first.ok("a", &put("before", b"1"));
    first.recorder.set_rules(rule);
    let begun = now_ms();
    let id = first.send("a", &put("k", b"1"));
    let answer = first.answer_within(id, Duration::from_secs(30));
    println!(
        "an upload that {what}: {answer:?} after {} ms; stopped {:?}",
        now_ms() - begun,
        first.stopped
    );
    let log = cloud.log();
    let tail: Vec<_> = log
        .iter()
        .filter(|r| r.key.starts_with("actors/a/e") && r.at_ms >= begun)
        .map(|r| {
            let lost = if r.lost { " answer lost" } else { "" };
            format!("{} {} {:?}{lost}", r.method, r.key, r.status)
        })
        .collect();
    println!("{tail:?}");
    assert_eq!(answer, Some(Answer::Reply(Outcome::Ok(vec![]))));
    first.stop();
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    assert_eq!(second.get("a", "k"), b"1".to_vec());
    tail
}

/// The upload lands and its answer is lost on the way back, as when a connection dies during a write:
/// the node hears `Failed` for a file the store holds. The caller still gets Ok, and the row is on
/// another node afterwards. The HTTP proxy could not make this fault; the store wrapper can.
#[test]
fn an_upload_that_landed_and_lost_its_answer_still_gets_its_ok() {
    let tail = an_upload_that("uploadlost", "landed and lost its answer", |r| {
        r.lose_answer = vec![Lose {
            matches: "PUT actors/a/e".into(),
            left: 1,
        }];
    });
    if Cloud::configured() {
        assert!(
            tail.iter()
                .any(|r| r.starts_with("PUT ") && r.ends_with("Some(200) answer lost")),
            "no upload landed with its answer lost: {tail:?}"
        );
    }
}

#[test]
fn an_upload_survives_a_slow_down() {
    an_upload_that_hears(503, "SlowDown", "upload503");
}

#[test]
fn an_upload_survives_an_internal_error() {
    an_upload_that_hears(500, "InternalError", "upload500");
}

/// AWS documents 409 as a conditional write that lost to another operation in progress, which the caller
/// should retry. The adapter maps it to `Contended`, which the core treats as `Conflict`: "the condition
/// did not hold", and then it reads the object back. Here nothing is there to read.
#[test]
fn an_upload_survives_a_conditional_request_conflict() {
    if !s3_only("409 is an answer only S3 gives; Postgres makes a second writer wait instead") {
        return;
    }
    an_upload_that_hears(409, "ConditionalRequestConflict", "upload409");
}

/// The same 409 on a lease renewal: the node reads its lease back and carries on.
#[test]
fn a_renewal_survives_a_conditional_request_conflict() {
    if !s3_only("409 is an answer only S3 gives; Postgres makes a second writer wait instead") {
        return;
    }
    let Some(cloud) = Cloud::new("lease409") else {
        return;
    };
    let dir = Dir::new("lease409");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("one")));
    node.wait_for_lease();
    node.recorder.set_rules(|r| {
        r.fail = vec![Failure {
            matches: "PUT nodes/1.json".into(),
            status: 409,
            code: "ConditionalRequestConflict".into(),
            left: 1,
        }];
    });
    node.pause(Duration::from_millis(RENEW_MS * 3));
    println!("after a 409 on a renewal: stopped {:?}", node.stopped);
    assert!(node.stopped.is_none(), "{:?}", node.stopped);
    node.ok("a", &put("k", b"1"));
}

/// The same 409 on a first claim, which has no record to read back at the time.
#[test]
fn a_claim_survives_a_conditional_request_conflict() {
    if !s3_only("409 is an answer only S3 gives; Postgres makes a second writer wait instead") {
        return;
    }
    let Some(cloud) = Cloud::new("claim409") else {
        return;
    };
    let dir = Dir::new("claim409");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("one")));
    node.wait_for_lease();
    node.recorder.set_rules(|r| {
        r.fail = vec![Failure {
            matches: "PUT actors/a/owner.json".into(),
            status: 409,
            code: "ConditionalRequestConflict".into(),
            left: 1,
        }];
    });
    let id = node.send("a", &put("k", b"1"));
    let answer = node.answer(id);
    println!("a claim that hears 409: {answer:?}");
    assert_eq!(answer, Answer::Reply(Outcome::Ok(vec![])));
    assert_eq!(node.get("a", "k"), b"1".to_vec());
}

// ---- A 409 on a timer entry, where `Conflict` would mean "it landed" ----

fn quick(dir: &Dir, boot: u64) -> temperd_runtime::Options {
    let mut o = options(1, boot, dir.path("root"));
    o.execution.timers.scan_ms = 200;
    o.execution.timers.scanner_renew_ms = 200;
    o.execution.timers.scanner_expiry_ms = 1_000;
    o
}

fn entries(cloud: &Cloud) -> Vec<String> {
    cloud
        .keys("wake/")
        .into_iter()
        .filter(|k| k != "wake/scanner.json")
        .collect()
}

/// AWS says a conditional write can hear 409 on concurrent requests, with nothing written, and that
/// "uploads may be retried". The adapter calls that `Contended`, and the timers core sends the entry
/// again, so the reply says Ok only with the entry in the bucket.
///
/// Injected by the proxy: LocalStack never sent this 409. It checks the rule in `docs/timers.md`:
/// "while an actor has a timer, the bucket holds an entry".
#[test]
fn a_409_on_a_timer_entry_lands_on_the_retry_and_the_timer_fires_after_a_restart() {
    if !s3_only("409 is an answer only S3 gives; Postgres makes a second writer wait instead") {
        return;
    }
    let Some(cloud) = Cloud::new("entry409") else {
        return;
    };
    let dir = Dir::new("entry409");
    let mut node = Node::start(&cloud, quick(&dir, 1));
    node.wait_for_lease();
    node.ok("sleeper", &put("k", b"1"));
    node.recorder.set_rules(|r| {
        r.fail = vec![Failure {
            matches: "PUT wake/2".into(),
            status: 409,
            code: "ConditionalRequestConflict".into(),
            left: 1,
        }];
    });
    let timer = Ask::SetTimer {
        after_ms: 3_000,
        to: "witness".into(),
        id: 8,
    };
    node.ok("sleeper", &timer);
    let stored = entries(&cloud);
    let puts: Vec<_> = cloud
        .log()
        .iter()
        .filter(|r| r.method == "PUT" && r.key.starts_with("wake/2"))
        .map(|r| r.status)
        .collect();
    println!("the reply said Ok, with these entries in the bucket: {stored:?}; PUTs {puts:?}");
    assert_eq!(puts, [Some(409), Some(200)], "the entry was not sent again");
    node.shut_down(&["sleeper".to_owned()]);
    let mut node = Node::start(&cloud, quick(&dir, 2));
    let fired = node.wait_for_delivery("witness", 8, Duration::from_secs(20));
    println!("the timer fired after a restart: {fired}");
    assert_eq!(stored.len(), 1, "a saved timer has no entry");
    assert!(fired, "the timer was lost");
}

/// A 409 that does not end: the entry is sent until its limit, the run rolls back, and the caller hears
/// an error rather than Ok.
#[test]
fn a_409_that_does_not_end_fails_the_run_at_the_entry_limit() {
    if !s3_only("409 is an answer only S3 gives; Postgres makes a second writer wait instead") {
        return;
    }
    let Some(cloud) = Cloud::new("entry409always") else {
        return;
    };
    let dir = Dir::new("entry409always");
    let mut o = quick(&dir, 1);
    o.execution.timers.entry_limit_ms = 2_000;
    let mut node = Node::start(&cloud, o);
    node.wait_for_lease();
    node.ok("sleeper", &put("k", b"1"));
    node.recorder.set_rules(|r| {
        r.fail = vec![Failure {
            matches: "PUT wake/2".into(),
            status: 409,
            code: "ConditionalRequestConflict".into(),
            left: u64::MAX,
        }];
    });
    let begun = now_ms();
    let timer = Ask::SetTimer {
        after_ms: 3_000,
        to: "witness".into(),
        id: 8,
    };
    let id = node.send("sleeper", &timer);
    let answer = node.answer(id);
    let puts = cloud
        .log()
        .iter()
        .filter(|r| r.method == "PUT" && r.key.starts_with("wake/2") && r.at_ms >= begun)
        .count();
    println!(
        "a 409 that does not end: {answer:?} after {} ms, {puts} PUTs, stopped {:?}",
        now_ms() - begun,
        node.stopped
    );
    assert!(
        matches!(answer, Answer::Reply(Outcome::HandlerError(_))),
        "{answer:?}"
    );
    assert!(puts >= 2, "the entry was not sent again");
    assert!(entries(&cloud).is_empty());
    assert!(node.stopped.is_none(), "{:?}", node.stopped);
}

/// Control: the same run with no 409 has its entry and fires, so what the test above sees is the 409.
#[test]
fn control_with_no_409_the_timer_has_its_entry_and_fires() {
    let Some(cloud) = Cloud::new("entrynot409") else {
        return;
    };
    let dir = Dir::new("entrynot409");
    let mut node = Node::start(&cloud, quick(&dir, 1));
    node.wait_for_lease();
    node.ok("sleeper", &put("k", b"1"));
    let timer = Ask::SetTimer {
        after_ms: 3_000,
        to: "witness".into(),
        id: 8,
    };
    node.ok("sleeper", &timer);
    let stored = entries(&cloud);
    assert_eq!(stored.len(), 1, "{stored:?}");
    node.shut_down(&["sleeper".to_owned()]);
    let mut node = Node::start(&cloud, quick(&dir, 2));
    assert!(node.wait_for_delivery("witness", 8, Duration::from_secs(20)));
}

/// The same 409 on a handoff's last write: the core reads it as "handoff superseded". Does a shutdown
/// still finish, and is the actor still reachable?
#[test]
fn a_409_on_a_handoff_is_reported() {
    if !s3_only("409 is an answer only S3 gives; Postgres makes a second writer wait instead") {
        return;
    }
    let Some(cloud) = Cloud::new("handoff409") else {
        return;
    };
    let dir = Dir::new("handoff409");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    first.ok("a", &put("k", b"1"));
    first.recorder.set_rules(|r| {
        r.fail = vec![Failure {
            matches: "PUT actors/a/owner.json".into(),
            status: 409,
            code: "ConditionalRequestConflict".into(),
            left: 1,
        }];
    });
    first.runtime().shutdown();
    first.pause(Duration::from_secs(5));
    let (_, bytes) = cloud.found(&owner_key("a")).unwrap();
    println!(
        "handed off {:?}, stopped {:?}, owner record {}",
        first.handed_off,
        first.stopped,
        String::from_utf8_lossy(&bytes)
    );
    first.stop();
    // Whatever the old node did, another one can get the actor and its write.
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    let begun = now_ms();
    assert_eq!(second.get("a", "k"), b"1".to_vec());
    println!("the next owner had it after {} ms", now_ms() - begun);
}
