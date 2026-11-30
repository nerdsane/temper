//! Each statement's outcomes, against a real Postgres 16. Run through `scripts/postgres_tests.py`.
mod support;

use support::{Admin, all, start};
use temperd_dst::sha256_base64;
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_postgres::{Commit, KEY_BYTES, PAGE_KEYS, PostgresStore};

fn tag_of(answer: Response) -> String {
    match answer {
        Response::Stored { etag } => etag,
        other => panic!("not stored: {other:?}"),
    }
}

async fn count_under(admin: &mut Admin, prefix: &str) -> String {
    admin
        .one(&format!(
            "SELECT count(*) FROM objects WHERE starts_with(key, '{prefix}')"
        ))
        .await
}

#[tokio::test]
async fn a_create_is_stored_or_a_conflict_or_a_bad_checksum() {
    let Some((store, mut admin, prefix)) = start("create").await else {
        return;
    };
    let key = format!("{prefix}k");
    let create = |bytes: &[u8]| Operation::put(key.clone(), Condition::Absent, bytes.to_vec());

    // Stored. The tag is the SHA-256 of the bytes in hex, and a read gives it back with the bytes.
    let tag = tag_of(store.execute(&create(b"one")).await);
    assert_eq!(
        tag,
        "7692c3ad3540bb803c020b3aee66cd8887123234ea0c6e7143c0add73ff431ed"
    );
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: tag.clone(),
            bytes: b"one".to_vec()
        }
    );

    // Conflict, for other bytes and for the same bytes, and nothing changes.
    assert_eq!(store.execute(&create(b"two")).await, Response::Conflict);
    assert_eq!(store.execute(&create(b"one")).await, Response::Conflict);
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: tag,
            bytes: b"one".to_vec()
        }
    );

    // A bad checksum is "failed" and stores nothing. On a key that is taken it is still "failed".
    let other = format!("{prefix}j");
    let bad = |key: &str| {
        Operation::put_checked(key, Condition::Absent, b"2".to_vec(), sha256_base64(b"1"))
    };
    let answer = store.execute(&bad(&other)).await;
    assert!(
        matches!(&answer, Response::Failed(why) if why.contains("BadDigest")),
        "{answer:?}"
    );
    assert_eq!(
        store.execute(&Operation::get(other.clone())).await,
        Response::Missing
    );
    let answer = store.execute(&bad(&key)).await;
    assert!(
        matches!(&answer, Response::Failed(why) if why.contains("BadDigest")),
        "{answer:?}"
    );

    // A good checksum stores.
    let good = Operation::put_checked(
        other.clone(),
        Condition::Absent,
        b"2".to_vec(),
        sha256_base64(b"2"),
    );
    let tag = tag_of(store.execute(&good).await);
    assert_eq!(
        store.execute(&Operation::get(other)).await,
        Response::Found {
            etag: tag,
            bytes: b"2".to_vec()
        }
    );

    // Empty bytes and a megabyte of every byte value both come back as they went in.
    let empty = format!("{prefix}empty");
    tag_of(
        store
            .execute(&Operation::put(empty.clone(), Condition::Absent, vec![]))
            .await,
    );
    assert!(matches!(
        store.execute(&Operation::get(empty)).await,
        Response::Found { bytes, .. } if bytes.is_empty()
    ));
    let big: Vec<u8> = (0..1 << 20).map(|i: u32| i.to_le_bytes()[0]).collect();
    let big_key = format!("{prefix}big");
    tag_of(
        store
            .execute(&Operation::put(
                big_key.clone(),
                Condition::Absent,
                big.clone(),
            ))
            .await,
    );
    assert!(matches!(
        store.execute(&Operation::get(big_key)).await,
        Response::Found { bytes, .. } if bytes == big
    ));
    assert_eq!(count_under(&mut admin, &prefix).await, "4");
}

#[tokio::test]
async fn a_replace_is_stored_and_a_stale_tag_or_a_missing_key_is_a_conflict() {
    let Some((store, _admin, prefix)) = start("replace").await else {
        return;
    };
    let key = format!("{prefix}k");
    let replace = |tag: &str, bytes: &[u8]| {
        Operation::put(
            key.clone(),
            Condition::Matches(tag.to_owned()),
            bytes.to_vec(),
        )
    };
    let first = tag_of(
        store
            .execute(&Operation::put(
                key.clone(),
                Condition::Absent,
                b"1".to_vec(),
            ))
            .await,
    );

    // Stored, with a new tag.
    let second = tag_of(store.execute(&replace(&first, b"2")).await);
    assert_ne!(first, second);
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: second.clone(),
            bytes: b"2".to_vec()
        }
    );

    // A stale tag is a conflict and changes nothing.
    assert_eq!(
        store.execute(&replace(&first, b"3")).await,
        Response::Conflict
    );
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: second.clone(),
            bytes: b"2".to_vec()
        }
    );

    // A missing key is a conflict too, as the simulated store answers, and stays missing.
    let missing = format!("{prefix}missing");
    let op = Operation::put(
        missing.clone(),
        Condition::Matches(second.clone()),
        b"4".to_vec(),
    );
    assert_eq!(store.execute(&op).await, Response::Conflict);
    assert_eq!(
        store.execute(&Operation::get(missing)).await,
        Response::Missing
    );

    // A bad checksum is "failed" and changes nothing, and a good one stores.
    let bad = Operation::put_checked(
        key.clone(),
        Condition::Matches(second.clone()),
        b"5".to_vec(),
        sha256_base64(b"x"),
    );
    let answer = store.execute(&bad).await;
    assert!(
        matches!(&answer, Response::Failed(why) if why.contains("BadDigest")),
        "{answer:?}"
    );
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: second.clone(),
            bytes: b"2".to_vec()
        }
    );
    let good = Operation::put_checked(
        key.clone(),
        Condition::Matches(second.clone()),
        b"5".to_vec(),
        sha256_base64(b"5"),
    );
    let third = tag_of(store.execute(&good).await);

    // The same bytes again keep the tag, as a content hash does, and still count as stored.
    assert_eq!(tag_of(store.execute(&replace(&third, b"5")).await), third);

    // After a delete the old tag is a conflict.
    assert_eq!(
        store.execute(&Operation::delete(key.clone())).await,
        Response::Deleted
    );
    assert_eq!(
        store.execute(&replace(&third, b"6")).await,
        Response::Conflict
    );
    assert_eq!(store.execute(&Operation::get(key)).await, Response::Missing);
}

#[tokio::test]
async fn a_read_finds_a_key_or_finds_it_missing() {
    let Some((store, _admin, prefix)) = start("read").await else {
        return;
    };
    let key = format!("{prefix}k");
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Missing
    );
    let tag = tag_of(
        store
            .execute(&Operation::put(
                key.clone(),
                Condition::Absent,
                vec![0, 255, 7],
            ))
            .await,
    );
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Found {
            etag: tag,
            bytes: vec![0, 255, 7]
        }
    );
    // A key is matched whole and by its bytes.
    assert_eq!(
        store.execute(&Operation::get(format!("{key}k"))).await,
        Response::Missing
    );
    assert_eq!(
        store.execute(&Operation::get(key.to_uppercase())).await,
        Response::Missing
    );
}

#[tokio::test]
async fn a_delete_answers_deleted_for_a_present_key_and_for_a_missing_one() {
    let Some((store, mut admin, prefix)) = start("delete").await else {
        return;
    };
    let key = format!("{prefix}k");
    let kept = format!("{prefix}kept");
    let create = |key: &str| Operation::put(key, Condition::Absent, b"1".to_vec());
    assert_eq!(
        store.execute(&Operation::delete(key.clone())).await,
        Response::Deleted
    );
    tag_of(store.execute(&create(&key)).await);
    tag_of(store.execute(&create(&kept)).await);
    assert_eq!(
        store.execute(&Operation::delete(key.clone())).await,
        Response::Deleted
    );
    assert_eq!(
        store.execute(&Operation::get(key.clone())).await,
        Response::Missing
    );
    assert_eq!(
        store.execute(&Operation::delete(key.clone())).await,
        Response::Deleted
    );
    // The key is free again, and the other key was left alone.
    tag_of(store.execute(&create(&key)).await);
    assert!(matches!(
        store.execute(&Operation::get(kept)).await,
        Response::Found { .. }
    ));
    assert_eq!(count_under(&mut admin, &prefix).await, "2");
}

async fn pages(store: &PostgresStore, prefix: &str) -> Vec<Vec<String>> {
    let mut pages = vec![];
    let mut token = None;
    loop {
        let answer = store.execute(&Operation::list(prefix, token.take())).await;
        let Response::Listed { keys, next } = answer else {
            panic!("not a listing: {answer:?}");
        };
        // The token is the page's last key, as the simulated store's is.
        assert!(next.is_none() || next.as_ref() == keys.last(), "{next:?}");
        pages.push(keys);
        if next.is_none() {
            return pages;
        }
        token = next;
    }
}

#[tokio::test]
async fn a_listing_comes_in_pages_of_a_thousand() {
    let Some((store, mut admin, prefix)) = start("pages").await else {
        return;
    };
    assert_eq!(pages(&store, &prefix).await, vec![Vec::<String>::new()]);
    let fill = |from: usize, to: usize| {
        format!(
            "INSERT INTO objects SELECT '{prefix}' || lpad(i::text, 5, '0'), 'tag', '' \
             FROM generate_series({from}, {to}) AS i"
        )
    };
    let expected = |n: usize| {
        (1..=n)
            .map(|i| format!("{prefix}{i:05}"))
            .collect::<Vec<_>>()
    };

    // Exactly one page: no token, so no empty second page.
    admin.rows(&fill(1, PAGE_KEYS)).await;
    assert_eq!(pages(&store, &prefix).await, vec![expected(PAGE_KEYS)]);

    // One key more makes a second page.
    admin.rows(&fill(PAGE_KEYS + 1, PAGE_KEYS + 1)).await;
    let got = pages(&store, &prefix).await;
    assert_eq!(got.iter().map(Vec::len).collect::<Vec<_>>(), [1000, 1]);

    // 2,500 keys are pages of 1,000, 1,000 and 500, in order, each key once.
    admin.rows(&fill(PAGE_KEYS + 2, 2_500)).await;
    let got = pages(&store, &prefix).await;
    assert_eq!(
        got.iter().map(Vec::len).collect::<Vec<_>>(),
        [1000, 1000, 500]
    );
    assert_eq!(got.concat(), expected(2_500));

    // A token is "after this key", whether or not the key still exists.
    let token = format!("{prefix}02400");
    assert_eq!(
        store.execute(&Operation::delete(token.clone())).await,
        Response::Deleted
    );
    let answer = store
        .execute(&Operation::list(prefix.clone(), Some(token)))
        .await;
    assert_eq!(
        answer,
        Response::Listed {
            keys: expected(2_500)[2_400..].to_vec(),
            next: None
        }
    );

    // A narrower prefix lists only its own keys.
    let answer = store
        .execute(&Operation::list(format!("{prefix}0001"), None))
        .await;
    let Response::Listed { keys, next: None } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(keys, expected(19)[9..].to_vec());
}

#[tokio::test]
async fn a_listing_is_in_byte_order_and_takes_its_prefix_literally() {
    let Some((store, _admin, prefix)) = start("order").await else {
        return;
    };
    // In a language's own order these would sort otherwise: capitals among small letters, and
    // punctuation ignored.
    let names = [
        "a", "B", "b", "A", "_", "a_", "a%", "ab", "a/b", "a-b", "Z", "é", "e", "z", "~", "0",
        "10", "9", " ", "ÿ",
    ];
    for name in names {
        let op = Operation::put(format!("{prefix}{name}"), Condition::Absent, vec![]);
        tag_of(store.execute(&op).await);
    }
    let mut expected: Vec<String> = names.iter().map(|n| format!("{prefix}{n}")).collect();
    expected.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    assert_eq!(pages(&store, &prefix).await, vec![expected]);

    // `_` and `%` in a prefix are themselves, not wildcards.
    for (narrow, found) in [
        ("a_", vec!["a_"]),
        ("a%", vec!["a%"]),
        ("a", vec!["a", "a%", "a-b", "a/b", "a_", "ab"]),
    ] {
        let found: Vec<String> = found.iter().map(|n| format!("{prefix}{n}")).collect();
        assert_eq!(
            pages(&store, &format!("{prefix}{narrow}")).await,
            vec![found],
            "{narrow}"
        );
    }
}

#[tokio::test]
async fn a_key_of_1024_bytes_is_stored_and_one_byte_more_is_refused() {
    let Some((store, mut admin, prefix)) = start("limit").await else {
        return;
    };
    let at = format!("{prefix}{}", "k".repeat(KEY_BYTES - prefix.len()));
    let past = format!("{at}k");
    assert_eq!((at.len(), past.len()), (1024, 1025));
    let create = |key: &str| Operation::put(key, Condition::Absent, b"1".to_vec());

    let tag = tag_of(store.execute(&create(&at)).await);
    assert_eq!(
        store.execute(&Operation::get(at.clone())).await,
        Response::Found {
            etag: tag,
            bytes: b"1".to_vec()
        }
    );
    assert_eq!(pages(&store, &prefix).await, vec![vec![at.clone()]]);

    // One byte more is "failed" for a write, a read and a delete, and nothing is stored.
    for op in [
        create(&past),
        Operation::get(past.clone()),
        Operation::delete(past.clone()),
    ] {
        let answer = store.execute(&op).await;
        assert!(
            matches!(&answer, Response::Failed(why) if why.contains("KeyTooLong")),
            "{answer:?}"
        );
    }
    assert_eq!(count_under(&mut admin, &prefix).await, "1");

    // The limit counts bytes: 2-byte characters reach it at half as many.
    let wide = format!("{prefix}{}", "é".repeat((KEY_BYTES - prefix.len()) / 2 + 1));
    assert!(wide.len() > KEY_BYTES && wide.chars().count() < KEY_BYTES);
    let answer = store.execute(&create(&wide)).await;
    assert!(matches!(answer, Response::Failed(_)), "{answer:?}");

    // The table has the limit too, for a writer that isn't this crate.
    let refused = admin
        .try_rows(&format!("INSERT INTO objects VALUES ('{past}', 'tag', '')"))
        .await
        .unwrap_err();
    assert!(refused.contains("check constraint"), "{refused}");
    let refused = admin
        .try_rows(&format!(
            "UPDATE objects SET key = '{past}' WHERE key = '{at}'"
        ))
        .await
        .unwrap_err();
    assert!(refused.contains("check constraint"), "{refused}");
    assert_eq!(count_under(&mut admin, &prefix).await, "1");
}

/// Four stores of eight connections each, so that 32 writers each have a connection of their own.
fn four_stores() -> Vec<PostgresStore> {
    let url = support::url().unwrap();
    (0..4)
        .map(|_| PostgresStore::new(url, Commit::Local).unwrap())
        .collect()
}

const WRITERS: usize = 32;
const ROUNDS: usize = 25;

#[tokio::test]
async fn of_32_writers_racing_to_create_one_key_one_is_stored_and_31_conflict() {
    let Some((store, mut admin, prefix)) = start("race-create").await else {
        return;
    };
    let stores = four_stores();
    for round in 0..ROUNDS {
        let key = format!("{prefix}{round}");
        let ops: Vec<Operation> = (0..WRITERS)
            .map(|w| {
                Operation::put(
                    key.clone(),
                    Condition::Absent,
                    vec![u8::try_from(w).unwrap()],
                )
            })
            .collect();
        let answers = all(ops
            .iter()
            .enumerate()
            .map(|(w, op)| stores[w % 4].execute(op))
            .collect())
        .await;
        let winners: Vec<usize> = (0..WRITERS)
            .filter(|w| matches!(answers[*w], Response::Stored { .. }))
            .collect();
        let conflicts = answers.iter().filter(|a| **a == Response::Conflict).count();
        assert_eq!(
            (winners.len(), conflicts),
            (1, 31),
            "round {round}: {answers:?}"
        );
        // What is stored is the winner's bytes under the winner's tag.
        let Response::Stored { etag } = answers[winners[0]].clone() else {
            unreachable!()
        };
        assert_eq!(
            store.execute(&Operation::get(key)).await,
            Response::Found {
                etag,
                bytes: vec![u8::try_from(winners[0]).unwrap()]
            },
            "round {round}"
        );
        // The race was a real one only if the writers were on connections of their own.
        if round == 0 {
            let open = admin.backends("temperd").await.len();
            assert!(open >= WRITERS, "{open} connections for {WRITERS} writers");
        }
    }
}

#[tokio::test]
async fn of_32_writers_racing_to_replace_from_one_tag_one_is_stored() {
    let Some((store, _admin, prefix)) = start("race-replace").await else {
        return;
    };
    let stores = four_stores();
    for round in 0..ROUNDS {
        let key = format!("{prefix}{round}");
        let tag = tag_of(
            store
                .execute(&Operation::put(
                    key.clone(),
                    Condition::Absent,
                    b"start".to_vec(),
                ))
                .await,
        );
        // Open every connection first, so that the replaces leave together.
        let read = Operation::get(key.clone());
        all(stores
            .iter()
            .flat_map(|s| (0..8).map(|_| s.execute(&read)))
            .collect())
        .await;
        let ops: Vec<Operation> = (0..WRITERS)
            .map(|w| {
                let bytes = vec![u8::try_from(w).unwrap()];
                Operation::put(key.clone(), Condition::Matches(tag.clone()), bytes)
            })
            .collect();
        let answers = all(ops
            .iter()
            .enumerate()
            .map(|(w, op)| stores[w % 4].execute(op))
            .collect())
        .await;
        let winners: Vec<usize> = (0..WRITERS)
            .filter(|w| matches!(answers[*w], Response::Stored { .. }))
            .collect();
        let conflicts = answers.iter().filter(|a| **a == Response::Conflict).count();
        assert_eq!(
            (winners.len(), conflicts),
            (1, 31),
            "round {round}: {answers:?}"
        );
        let Response::Stored { etag } = answers[winners[0]].clone() else {
            unreachable!()
        };
        assert_eq!(
            store.execute(&Operation::get(key)).await,
            Response::Found {
                etag,
                bytes: vec![u8::try_from(winners[0]).unwrap()]
            },
            "round {round}"
        );
    }
}

#[tokio::test]
async fn the_session_has_the_configured_commit_setting_for_each_of_the_three() {
    let Some(url) = support::url() else {
        return;
    };
    for commit in [Commit::Local, Commit::On, Commit::Off] {
        let store = PostgresStore::new(url, commit).unwrap();
        assert_eq!(store.session_commit().await.unwrap(), commit.as_str());
        // Every connection the store opens has it, not only the first: hold all eight at once.
        let read = all((0..8).map(|_| store.session_commit()).collect()).await;
        assert!(
            read.iter().all(|r| r.as_deref() == Ok(commit.as_str())),
            "{read:?}"
        );
    }
    // The server's own value is another one, so the three above were not read from a default.
    let mut plain = Admin::plain().await;
    assert_eq!(
        plain
            .one("SELECT current_setting('synchronous_commit')")
            .await,
        "on"
    );
    // A value in the URL loses to the one passed in.
    let other = format!("{url}?options=-c%20synchronous_commit%3Doff");
    let store = PostgresStore::new(&other, Commit::Local).unwrap();
    assert_eq!(store.session_commit().await.unwrap(), "local");
}

#[tokio::test]
async fn the_table_is_created_once_and_calling_again_keeps_what_is_in_it() {
    let Some((store, mut admin, prefix)) = start("table").await else {
        return;
    };
    let key = format!("{prefix}k");
    tag_of(
        store
            .execute(&Operation::put(
                key.clone(),
                Condition::Absent,
                b"1".to_vec(),
            ))
            .await,
    );
    // Many callers at once, as nodes that start together.
    let stores = four_stores();
    let made = all(stores
        .iter()
        .flat_map(|s| (0..8).map(|_| s.create_table()))
        .collect())
    .await;
    assert!(made.iter().all(Result::is_ok), "{made:?}");
    assert!(matches!(
        store.execute(&Operation::get(key)).await,
        Response::Found { .. }
    ));
    // The columns are the plan's: byte-order keys, and big values stored uncompressed.
    let columns = admin
        .rows(
            "SELECT attname, attstorage, collname FROM pg_attribute a \
             LEFT JOIN pg_collation c ON c.oid = a.attcollation \
             WHERE attrelid = 'objects'::regclass AND attnum > 0 ORDER BY attnum",
        )
        .await;
    let columns: Vec<Vec<&str>> = columns
        .iter()
        .map(|r| r.iter().map(|v| v.as_deref().unwrap_or("-")).collect())
        .collect();
    assert_eq!(
        columns,
        [
            ["key", "x", "C"],
            ["etag", "x", "default"],
            ["bytes", "e", "-"]
        ]
    );
}
