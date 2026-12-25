//! The pass of an app's index reads, from one listing of the store, each actor under a prefix with its newest file
//! (`facts::newest_under`). The listing comes in pages, an actor's files can fall on either side of a page's end, and
//! a page the store does not answer leaves no listing at all.
use std::cell::Cell;
use std::collections::BTreeMap;

use temperd_execution::core::View;
use temperd_execution::facts::{NodeReads, newest_under};
use temperd_ownership::Process;
use temperd_ownership::store::{Operation, Response};
use temperd_storage::names::{Name, object_key};

/// A store holding these keys, listed `page` at a time, that stops answering at page `answers` (counted from 0).
struct Store {
    keys: Vec<String>,
    page: usize,
    answers: usize,
    asked: Cell<usize>,
}

impl NodeReads for Store {
    fn now_ms(&self) -> u64 {
        0
    }
    fn view_of(&self, _actor: &str) -> Option<View> {
        None
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        None
    }
    fn of_store(&self, operation: Operation) -> Option<Response> {
        let Operation::List { prefix, token } = operation else {
            return None;
        };
        let asked = self.asked.get();
        self.asked.set(asked + 1);
        if asked >= self.answers {
            return None;
        }
        let from: usize = token.map_or(0, |t| t.parse().unwrap());
        let under: Vec<&String> = self
            .keys
            .iter()
            .filter(|k| k.starts_with(&prefix))
            .collect();
        let to = (from + self.page).min(under.len());
        Some(Response::Listed {
            keys: under[from..to].iter().map(|k| (*k).clone()).collect(),
            next: (to < under.len()).then(|| to.to_string()),
        })
    }
    fn life(&self) -> Option<Process> {
        None
    }
}

fn name(epoch: u64, txid: u64, snapshot: bool) -> Name {
    Name {
        epoch,
        txid,
        snapshot,
    }
}

/// `app-a` has files in three epochs, `app-b` in one; `other` is not under the prefix.
fn store(page: usize, answers: usize) -> Store {
    let mut keys = vec![
        object_key("app-a", name(1, 1, true)),
        object_key("app-a", name(1, 2, false)),
        object_key("app-a", name(2, 1, true)),
        object_key("app-a", name(3, 1, true)),
        object_key("app-a", name(3, 2, false)),
        object_key("app-a", name(3, 3, false)),
        object_key("app-b", name(5, 1, true)),
        object_key("app-b", name(5, 2, false)),
        object_key("other", name(9, 9, false)),
    ];
    keys.sort();
    Store {
        keys,
        page,
        answers,
        asked: Cell::new(0),
    }
}

#[test]
fn each_actor_is_named_with_its_newest_file_whatever_the_pages() {
    let want = vec![
        ("app-a".to_owned(), name(3, 3, false)),
        ("app-b".to_owned(), name(5, 2, false)),
    ];
    for page in 1..=9 {
        let s = store(page, usize::MAX);
        assert_eq!(
            newest_under(&s, "app-"),
            Some(want.clone()),
            "pages of {page}"
        );
    }
}

#[test]
fn a_page_the_store_does_not_answer_leaves_no_listing() {
    for answered in 0..4 {
        let s = store(2, answered);
        assert_eq!(newest_under(&s, "app-"), None, "{answered} pages answered");
    }
}
