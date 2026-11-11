//! What the tests against a real Postgres share: where it is, a second connection of the test's
//! own, the container's faults, and ways to run several requests at once and to wait.
//!
//! `scripts/postgres_tests.py` sets the three variables when it builds a test and when it runs it.
//! Without them a test prints that it was skipped and passes, as the LocalStack tests do.
#![allow(dead_code, reason = "each test file uses its own part of this")]

use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::process::Command;
use std::task::Poll;
use std::time::Duration;
use temperd_postgres::{Commit, PostgresStore};
use tokio_postgres::tls::NoTlsStream;
use tokio_postgres::{Client, Connection, NoTls, SimpleQueryMessage, Socket};

const URL: Option<&str> = option_env!("TEMPERD_POSTGRES_URL");
const CTL: Option<&str> = option_env!("TEMPERD_POSTGRES_CTL");

/// The database's URL, or `None` after saying that the test is skipped.
pub fn url() -> Option<&'static str> {
    if URL.is_none() {
        println!("skipped: TEMPERD_POSTGRES_URL was not set when this test was built");
    }
    URL
}

/// A store at `commit`, on a database that has the table.
pub async fn store(commit: Commit) -> Option<PostgresStore> {
    let store = PostgresStore::new(url()?, commit).unwrap();
    store.create_table().await.unwrap();
    Some(store)
}

/// A store at `local`, the test's own connection, and a key prefix with nothing under it.
pub async fn start(test: &str) -> Option<(PostgresStore, Admin, String)> {
    let store = store(Commit::Local).await?;
    let mut admin = Admin::connect().await;
    let prefix = format!("test/{test}/");
    admin
        .rows(&format!(
            "DELETE FROM objects WHERE starts_with(key, '{prefix}')"
        ))
        .await;
    Some((store, admin, prefix))
}

/// A connection of the test's own, to look at the database from outside the store.
pub struct Admin {
    client: Client,
    connection: Connection<Socket, NoTlsStream>,
}

impl Admin {
    /// A session that commits at `local`, so that it never waits for a replica a test took away.
    pub async fn connect() -> Self {
        let url = URL.expect("the caller checked the URL");
        let mut config: tokio_postgres::Config = url.parse().unwrap();
        config.options("-c synchronous_commit=local");
        let (client, connection) = config.connect(NoTls).await.unwrap();
        Self { client, connection }
    }

    /// A session with the server's own settings.
    pub async fn plain() -> Self {
        let url = URL.expect("the caller checked the URL");
        let (client, connection) = tokio_postgres::connect(url, NoTls).await.unwrap();
        Self { client, connection }
    }

    /// Run one statement and give its rows as text, or the database's refusal.
    pub async fn try_rows(&mut self, text: &str) -> Result<Vec<Vec<Option<String>>>, String> {
        let mut work = pin!(self.client.simple_query(text));
        let connection = &mut self.connection;
        let messages = poll_fn(|cx| {
            while let Poll::Ready(Some(_)) = connection.poll_message(cx) {}
            work.as_mut().poll(cx)
        })
        .await
        .map_err(|e| format!("{e}: {:?}", e.as_db_error().map(|d| d.message().to_owned())))?;
        Ok(messages
            .iter()
            .filter_map(|m| match m {
                SimpleQueryMessage::Row(row) => Some(
                    (0..row.len())
                        .map(|i| row.get(i).map(str::to_owned))
                        .collect(),
                ),
                _ => None,
            })
            .collect())
    }

    pub async fn rows(&mut self, text: &str) -> Vec<Vec<Option<String>>> {
        match self.try_rows(text).await {
            Ok(rows) => rows,
            Err(e) => panic!("{text}: {e}"),
        }
    }

    /// The first column of the first row.
    pub async fn one(&mut self, text: &str) -> String {
        let rows = self.rows(text).await;
        rows.first()
            .and_then(|r| r.first().cloned().flatten())
            .unwrap_or_else(|| panic!("{text}: no value"))
    }

    /// The server processes behind the connections that gave this application name.
    pub async fn backends(&mut self, application: &str) -> Vec<String> {
        let text = format!(
            "SELECT pid FROM pg_stat_activity WHERE application_name = '{application}' ORDER BY pid"
        );
        let rows = self.rows(&text).await;
        rows.into_iter()
            .filter_map(|r| r.into_iter().next().flatten())
            .collect()
    }
}

/// Run all of these at once, on this one task, and give their outputs in order.
pub async fn all<F: Future>(work: Vec<F>) -> Vec<F::Output> {
    #[expect(clippy::type_complexity, reason = "a future beside its output, once")]
    let mut work: Vec<(Pin<Box<F>>, Option<F::Output>)> =
        work.into_iter().map(|f| (Box::pin(f), None)).collect();
    poll_fn(|cx| {
        let mut waiting = false;
        for (future, output) in &mut work {
            if output.is_none() {
                match future.as_mut().poll(cx) {
                    Poll::Ready(done) => *output = Some(done),
                    Poll::Pending => waiting = true,
                }
            }
        }
        if waiting {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    work.into_iter()
        .map(|(_, output)| output.unwrap())
        .collect()
}

/// Run two things at once, on this one task.
pub async fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let (mut a, mut b) = (pin!(a), pin!(b));
    let (mut a_done, mut b_done) = (None, None);
    poll_fn(|cx| {
        if a_done.is_none()
            && let Poll::Ready(done) = a.as_mut().poll(cx)
        {
            a_done = Some(done);
        }
        if b_done.is_none()
            && let Poll::Ready(done) = b.as_mut().poll(cx)
        {
            b_done = Some(done);
        }
        if a_done.is_some() && b_done.is_some() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    (a_done.unwrap(), b_done.unwrap())
}

/// Wait this long.
pub async fn pause_for(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// One of the runner's calls on the container: `pause`, `resume`, `stop` or `restart`. Each returns
/// once the container is in that state.
pub fn container(verb: &str) {
    let ctl = CTL.expect("TEMPERD_POSTGRES_CTL must be set when a fault test is built");
    let mut words = ctl.split(' ');
    let status = Command::new(words.next().unwrap())
        .args(words)
        .arg(verb)
        .status()
        .unwrap();
    assert!(status.success(), "{ctl} {verb}: {status}");
}

/// Undoes a fault when it goes away, even if the test fails first.
pub struct Undo(pub &'static str);
impl Drop for Undo {
    fn drop(&mut self) {
        container(self.0);
    }
}
