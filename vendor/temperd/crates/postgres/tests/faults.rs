//! A Postgres that is stopped, one that is paused, and answers that come with a warning. These use
//! real time and the container's faults. Run through `scripts/postgres_tests.py`.
mod support;

use std::pin::pin;
use std::time::Duration;
use support::{Admin, Undo, all, both, container, pause_for, start};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_postgres::{CONNECTIONS, Commit, PostgresStore};
use tokio::time::timeout;

fn tag_of(answer: Response) -> String {
    match answer {
        Response::Stored { etag } => etag,
        other => panic!("not stored: {other:?}"),
    }
}

fn failed(answer: &Response) -> bool {
    matches!(answer, Response::Failed(_))
}

/// 100 requests whose answers are known exactly: 25 keys, each created, read, replaced and deleted.
async fn a_hundred_requests_get_correct_answers(store: &PostgresStore, prefix: &str) {
    for i in 0..25_u8 {
        let key = format!("{prefix}after/{i}");
        let create = Operation::put(key.clone(), Condition::Absent, vec![i]);
        let tag = tag_of(store.execute(&create).await);
        assert_eq!(
            store.execute(&Operation::get(key.clone())).await,
            Response::Found {
                etag: tag.clone(),
                bytes: vec![i]
            },
            "request {i}"
        );
        let replace = Operation::put(key.clone(), Condition::Matches(tag), vec![i, i]);
        tag_of(store.execute(&replace).await);
        assert_eq!(
            store.execute(&Operation::delete(key)).await,
            Response::Deleted
        );
    }
}

/// One operation of each kind, on a key that was stored before the fault.
fn one_of_each(key: &str, tag: &str, prefix: &str) -> Vec<Operation> {
    vec![
        Operation::get(key),
        Operation::put(format!("{prefix}new"), Condition::Absent, b"2".to_vec()),
        Operation::put(key, Condition::Matches(tag.to_owned()), b"3".to_vec()),
        Operation::list(prefix, None),
        Operation::delete(format!("{prefix}none")),
    ]
}

#[tokio::test]
async fn with_postgres_stopped_every_operation_answers_failed_within_two_seconds() {
    let Some((store, _admin, prefix)) = start("stopped").await else {
        return;
    };
    let key = format!("{prefix}k");
    let tag = tag_of(
        store
            .execute(&Operation::put(
                key.clone(),
                Condition::Absent,
                b"1".to_vec(),
            ))
            .await,
    );
    // Open every connection, so that the stop finds them open and idle.
    let read = Operation::get(key.clone());
    all((0..CONNECTIONS).map(|_| store.execute(&read)).collect()).await;

    container("stop");
    let stopped = Undo("restart");
    let two_seconds = Duration::from_secs(2);
    let ops = one_of_each(&key, &tag, &prefix);
    // One at a time, twice over: the first pass meets the connections that were open, and the
    // second has to open new ones.
    for pass in 0..2 {
        for op in &ops {
            let answer = timeout(two_seconds, store.execute(op)).await;
            assert!(
                answer.as_ref().is_ok_and(failed),
                "pass {pass}, {op:?}: {answer:?}"
            );
        }
    }
    // All at once, and more of them than there are connections.
    let many: Vec<&Operation> = ops.iter().cycle().take(20).collect();
    let answers = timeout(
        two_seconds,
        all(many.iter().map(|op| store.execute(op)).collect()),
    )
    .await;
    assert!(
        answers.as_ref().is_ok_and(|a| a.iter().all(failed)),
        "{answers:?}"
    );
    // The other two calls say why, and name the host.
    let refused = timeout(two_seconds, store.create_table())
        .await
        .unwrap()
        .unwrap_err();
    assert!(refused.contains("127.0.0.1"), "{refused}");
    println!("create_table with Postgres stopped: {refused}");
    timeout(two_seconds, store.session_commit())
        .await
        .unwrap()
        .unwrap_err();

    drop(stopped);
    // The same store goes on, and the write that was answered before the stop is there. The stop
    // was a kill, so this is also one crash at `local` that lost nothing.
    assert_eq!(
        store.execute(&read).await,
        Response::Found {
            etag: tag,
            bytes: b"1".to_vec()
        }
    );
    assert_eq!(
        store.execute(&Operation::get(format!("{prefix}new"))).await,
        Response::Missing
    );
    a_hundred_requests_get_correct_answers(&store, &prefix).await;
}

#[tokio::test]
async fn a_paused_postgres_ends_a_request_in_failed_at_the_limit_and_its_connection_is_closed() {
    let Some((_, mut admin, prefix)) = start("paused").await else {
        return;
    };
    // An application name of this test's own, to find the store's connections among the others.
    let application = "pg-c-paused";
    let url = format!("{}?application_name={application}", support::url().unwrap());
    let store = PostgresStore::new(&url, Commit::Local).unwrap();
    let key = format!("{prefix}k");
    let tag = tag_of(
        store
            .execute(&Operation::put(
                key.clone(),
                Condition::Absent,
                b"1".to_vec(),
            ))
            .await,
    );
    let before = admin.backends(application).await;
    assert_eq!(
        before.len(),
        1,
        "one request so far, so one connection: {before:?}"
    );

    container("pause");
    let paused = Undo("resume");
    // Three at once. The first goes out on the open connection, to a server that takes it and
    // never answers. The other two open connections that the paused server never greets. None
    // carries a file, so the limit of each is 2 s.
    let ops = [
        Operation::delete(format!("{prefix}none")),
        Operation::list(prefix.clone(), None),
        Operation::put(format!("{prefix}new"), Condition::Absent, b"2".to_vec()),
    ];
    let small = async {
        let mut waiting = pin!(all(ops.iter().map(|op| store.execute(op)).collect()));
        let early = timeout(Duration::from_millis(1_900), waiting.as_mut()).await;
        assert!(
            early.is_err(),
            "an answer before the limit of 2 s: {early:?}"
        );
        timeout(Duration::from_millis(600), waiting)
            .await
            .expect("no answer at the limit of 2 s")
    };
    // A write of 2 MiB has 512 ms more: 1 ms for each 4 KiB.
    let file = Operation::put(format!("{prefix}file"), Condition::Absent, vec![7; 2 << 20]);
    let large = async {
        let mut waiting = pin!(store.execute(&file));
        let early = timeout(Duration::from_millis(2_412), waiting.as_mut()).await;
        assert!(
            early.is_err(),
            "an answer before the limit of 2,512 ms: {early:?}"
        );
        timeout(Duration::from_millis(600), waiting)
            .await
            .expect("no answer at the limit of 2,512 ms")
    };
    let (answers, answer) = both(small, large).await;
    for answer in &answers {
        assert!(
            matches!(answer, Response::Failed(why) if why.contains("no answer within 2000 ms")),
            "{answers:?}"
        );
    }
    assert!(
        matches!(&answer, Response::Failed(why) if why.contains("no answer within 2512 ms")),
        "{answer:?}"
    );
    drop(paused);

    // The connection the request was on is closed: its server process goes away once it runs again.
    let mut left = admin.backends(application).await;
    for _ in 0..100 {
        if !left.iter().any(|pid| before.contains(pid)) {
            break;
        }
        pause_for(50).await;
        left = admin.backends(application).await;
    }
    assert!(
        !left.iter().any(|pid| before.contains(pid)),
        "the connection that held the paused request is still open: {before:?} of {left:?}"
    );

    // The same store goes on, with no restart of anything.
    assert_eq!(
        store.execute(&Operation::get(key)).await,
        Response::Found {
            etag: tag,
            bytes: b"1".to_vec()
        }
    );
    a_hundred_requests_get_correct_answers(&store, &prefix).await;
    // And not reused: none of what is open now is the connection from before.
    let after = admin.backends(application).await;
    assert!(!after.is_empty() && after.len() <= CONNECTIONS, "{after:?}");
    assert!(
        !after.iter().any(|pid| before.contains(pid)),
        "{before:?} of {after:?}"
    );
}

/// A request that waits for a free connection is inside its limit while it waits.
#[tokio::test]
async fn a_request_that_finds_every_connection_stuck_fails_at_its_own_limit() {
    let Some((store, _admin, prefix)) = start("queued").await else {
        return;
    };
    let read = Operation::list(format!("{prefix}k"), None);
    container("pause");
    let paused = Undo("resume");
    // Twice as many requests as connections: half of them never get one.
    let mut waiting = pin!(all((0..2 * CONNECTIONS)
        .map(|_| store.execute(&read))
        .collect()));
    let early = timeout(Duration::from_millis(1_900), waiting.as_mut()).await;
    assert!(
        early.is_err(),
        "an answer before the limit of 2 s: {early:?}"
    );
    let answers = timeout(Duration::from_millis(600), waiting)
        .await
        .expect("no answer at the limit of 2 s");
    assert!(answers.iter().all(failed), "{answers:?}");
    drop(paused);
    let nothing = Response::Listed {
        keys: vec![],
        next: None,
    };
    assert_eq!(store.execute(&read).await, nothing);
    a_hundred_requests_get_correct_answers(&store, &prefix).await;
}

/// A warning from the server reaches the store and turns the answer into "failed". The warning
/// here is raised by a trigger, with the text Postgres uses when a wait for the replica is cancelled.
#[tokio::test]
async fn a_write_that_postgres_answers_with_a_warning_is_failed_and_a_notice_is_not() {
    let Some((store, mut admin, prefix)) = start("warning").await else {
        return;
    };
    let text = "canceling wait for synchronous replication due to user request";
    admin
        .rows(&format!(
            "DROP TRIGGER IF EXISTS pg_c_warn ON objects;
             CREATE OR REPLACE FUNCTION pg_c_warn() RETURNS trigger LANGUAGE plpgsql AS $f$
             BEGIN
               IF starts_with(NEW.key, '{prefix}warn/') THEN RAISE WARNING '{text}';
               ELSIF starts_with(NEW.key, '{prefix}notice/') THEN RAISE NOTICE 'only a notice';
               END IF;
               RETURN NEW;
             END $f$;
             CREATE TRIGGER pg_c_warn BEFORE INSERT OR UPDATE ON objects
               FOR EACH ROW EXECUTE FUNCTION pg_c_warn();"
        ))
        .await;
    let create = |key: &str| Operation::put(key, Condition::Absent, b"1".to_vec());
    let warned = store.execute(&create(&format!("{prefix}warn/k"))).await;
    let noticed = store.execute(&create(&format!("{prefix}notice/k"))).await;
    let plain = store.execute(&create(&format!("{prefix}plain/k"))).await;
    // The write did land: the outcome was unknown to the caller, and here it was "stored".
    let landed = store
        .execute(&Operation::get(format!("{prefix}warn/k")))
        .await;
    // A replace hears the warning as a create does.
    let replaced = match &landed {
        Response::Found { etag, .. } => {
            let op = Operation::put(
                format!("{prefix}warn/k"),
                Condition::Matches(etag.clone()),
                b"2".to_vec(),
            );
            store.execute(&op).await
        }
        other => other.clone(),
    };
    admin
        .rows("DROP TRIGGER pg_c_warn ON objects; DROP FUNCTION pg_c_warn();")
        .await;

    assert!(
        matches!(&warned, Response::Failed(why) if why.contains(text)),
        "{warned:?}"
    );
    assert!(matches!(noticed, Response::Stored { .. }), "{noticed:?}");
    assert!(matches!(plain, Response::Stored { .. }), "{plain:?}");
    assert!(
        matches!(&landed, Response::Found { bytes, .. } if bytes == b"1"),
        "{landed:?}"
    );
    assert!(
        matches!(&replaced, Response::Failed(why) if why.contains(text)),
        "{replaced:?}"
    );
    assert!(matches!(
        store.execute(&Operation::get(format!("{prefix}warn/k"))).await,
        Response::Found { bytes, .. } if bytes == b"2"
    ));
}

/// The real thing, on one server: the server is told to wait for a replica that does not exist, a
/// write at `on` waits for it, and the wait is cancelled. Postgres answers that write with success
/// and its own warning.
#[tokio::test]
async fn a_write_at_on_whose_wait_for_the_replica_is_cancelled_is_failed() {
    let Some((local, mut admin, prefix)) = start("syncrep").await else {
        return;
    };
    let application = "pg-c-syncrep";
    let url = format!("{}?application_name={application}", support::url().unwrap());
    let on = PostgresStore::new(&url, Commit::On).unwrap();
    let key = format!("{prefix}k");
    let other = format!("{prefix}local");

    let standby = |value: &'static str| async move {
        let mut admin = Admin::connect().await;
        let set = if value.is_empty() {
            "ALTER SYSTEM RESET synchronous_standby_names".to_owned()
        } else {
            format!("ALTER SYSTEM SET synchronous_standby_names = '{value}'")
        };
        admin.rows(&set).await;
        admin.rows("SELECT pg_reload_conf()").await;
        // A new session sees the value once the server has read its file again.
        for _ in 0..100 {
            let mut fresh = Admin::connect().await;
            if fresh
                .one("SELECT current_setting('synchronous_standby_names')")
                .await
                == value
            {
                return;
            }
            pause_for(50).await;
        }
        panic!("synchronous_standby_names never became {value:?}");
    };
    standby("pg_c_nobody").await;

    let write = Operation::put(key.clone(), Condition::Absent, b"1".to_vec());
    let cancel = async {
        let waiting = format!(
            "SELECT pid FROM pg_stat_activity \
             WHERE application_name = '{application}' AND wait_event = 'SyncRep'"
        );
        for _ in 0..90 {
            if let Some(pid) = admin
                .rows(&waiting)
                .await
                .first()
                .and_then(|r| r[0].clone())
            {
                admin
                    .rows(&format!("SELECT pg_cancel_backend({pid})"))
                    .await;
                return true;
            }
            pause_for(20).await;
        }
        false
    };
    let (answer, cancelled) = both(on.execute(&write), cancel).await;
    // At `local` a write does not wait for the replica, so the same server stores it.
    let at_local = local
        .execute(&Operation::put(other, Condition::Absent, b"1".to_vec()))
        .await;
    let landed = local.execute(&Operation::get(key)).await;
    standby("").await;

    assert!(
        cancelled,
        "the write never waited for the replica: {answer:?}"
    );
    let text = "canceling wait for synchronous replication";
    assert!(
        matches!(&answer, Response::Failed(why) if why.contains(text)),
        "{answer:?}"
    );
    println!("the answer: {answer:?}");
    assert!(matches!(at_local, Response::Stored { .. }), "{at_local:?}");
    // Committed on the primary all the same, which is why "failed" has to mean "unknown".
    assert!(
        matches!(&landed, Response::Found { bytes, .. } if bytes == b"1"),
        "{landed:?}"
    );
}
