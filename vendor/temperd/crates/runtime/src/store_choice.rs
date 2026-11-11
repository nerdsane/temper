//! Which store a node runs on, read from the three startup flags.
//!
//! | Flag | Values | Default |
//! | --- | --- | --- |
//! | `--store` | `s3`, `postgres` | `s3` |
//! | `--postgres-url` | a database URL | none; required with `--store postgres` |
//! | `--postgres-commit` | `local`, `on`, `off` | `local` |
//!
//! [`StoreChoice::from_flags`] only reads the flags. [`open_store`] builds the store from the choice, and for Postgres it
//! creates the table and fails within [`STARTUP_LIMIT`] if the database does not answer.
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use temperd_ownership::store::ObjectStore;
pub use temperd_postgres::{Commit as PostgresCommit, PostgresStore};

/// The store a node was told to use.
#[derive(Clone, PartialEq, Eq)]
pub enum StoreChoice {
    /// The S3 bucket named by the app's own flags. What a node did before these flags existed.
    S3,
    /// A Postgres database.
    Postgres {
        /// The database URL.
        url: String,
        /// The commit setting for each connection.
        commit: PostgresCommit,
    },
}

// A URL can carry a password, so the derived Debug would put it in a log.
impl fmt::Debug for StoreChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::S3 => f.write_str("S3"),
            Self::Postgres { commit, .. } => f
                .debug_struct("Postgres")
                .field("url", &"<hidden>")
                .field("commit", commit)
                .finish(),
        }
    }
}

impl StoreChoice {
    /// Reads the three flags, each `None` when it was not given.
    ///
    /// # Errors
    ///
    /// An unknown value for `--store` or `--postgres-commit`; `--store postgres` with no URL or an empty one; and either
    /// Postgres flag with `--store s3`, because a node that ignores a flag the operator typed is worse than one that refuses.
    pub fn from_flags(
        store: Option<&str>,
        postgres_url: Option<&str>,
        postgres_commit: Option<&str>,
    ) -> Result<Self, String> {
        let commit = postgres_commit
            .map(|text| {
                PostgresCommit::from_str(text).map_err(|e| format!("--postgres-commit: {e}"))
            })
            .transpose()?;
        match store {
            None | Some("s3") => {
                if postgres_url.is_some() {
                    return Err("--postgres-url is only for --store postgres".to_owned());
                }
                if commit.is_some() {
                    return Err("--postgres-commit is only for --store postgres".to_owned());
                }
                Ok(Self::S3)
            }
            Some("postgres") => match postgres_url {
                None | Some("") => Err("--store postgres needs --postgres-url".to_owned()),
                Some(url) => Ok(Self::Postgres {
                    url: url.to_owned(),
                    commit: commit.unwrap_or_default(),
                }),
            },
            Some(other) => Err(format!(
                "--store: unknown value {other:?}, expected s3 or postgres"
            )),
        }
    }
}

/// How long startup waits for Postgres to answer before it gives up.
pub const STARTUP_LIMIT: Duration = Duration::from_secs(10);

/// Builds the store a node runs on. `s3` is called only for `--store s3`, so a Postgres node needs no bucket and no AWS settings.
///
/// For Postgres this creates the `objects` table if it is missing, on a thread of its own with a runtime that is gone
/// before this returns, as the boot counter's first request is made. That asks the database once, so an unreachable
/// one fails here, within [`STARTUP_LIMIT`], and the error names the host and the cause.
///
/// # Errors
///
/// The URL is not a Postgres URL, the database does not answer within [`STARTUP_LIMIT`], or it refuses the table.
pub fn open_store(
    choice: &StoreChoice,
    s3: impl FnOnce() -> Result<Arc<dyn ObjectStore>, String>,
) -> Result<Arc<dyn ObjectStore>, String> {
    match choice {
        StoreChoice::S3 => s3(),
        StoreChoice::Postgres { url, commit } => {
            let store = PostgresStore::new(url, *commit)?;
            create_table_within(&store, STARTUP_LIMIT)?;
            Ok(Arc::new(store))
        }
    }
}

fn create_table_within(store: &PostgresStore, limit: Duration) -> Result<(), String> {
    let (answer, answered) = mpsc::channel();
    let asked = store.clone();
    crate::spawn::thread("temperd-create-table".to_owned(), move || {
        let made = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("could not start a runtime: {e}"))
            .and_then(|runtime| {
                runtime.block_on(async {
                    tokio::time::timeout(limit, asked.create_table())
                        .await
                        .unwrap_or_else(|_| {
                            Err(format!(
                                "postgres at {}: no answer within {limit:?}",
                                asked.target()
                            ))
                        })
                })
            });
        let _ = answer.send(made);
    })
    .map_err(|e| e.to_string())?;
    answered
        .recv()
        .map_err(|_| "the thread that creates the table stopped".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(
        store: Option<&str>,
        url: Option<&str>,
        commit: Option<&str>,
    ) -> Result<StoreChoice, String> {
        StoreChoice::from_flags(store, url, commit)
    }

    #[test]
    fn no_flag_is_s3() {
        assert_eq!(choice(None, None, None), Ok(StoreChoice::S3));
        assert_eq!(choice(Some("s3"), None, None), Ok(StoreChoice::S3));
    }

    #[test]
    fn postgres_takes_its_url_and_defaults_to_local_commit() {
        assert_eq!(
            choice(Some("postgres"), Some("postgres://h/db"), None),
            Ok(StoreChoice::Postgres {
                url: "postgres://h/db".to_owned(),
                commit: PostgresCommit::Local
            })
        );
    }

    #[test]
    fn each_commit_value_is_read() {
        for (text, want) in [
            ("local", PostgresCommit::Local),
            ("on", PostgresCommit::On),
            ("off", PostgresCommit::Off),
        ] {
            let got = choice(Some("postgres"), Some("postgres://h/db"), Some(text)).unwrap();
            assert_eq!(
                got,
                StoreChoice::Postgres {
                    url: "postgres://h/db".to_owned(),
                    commit: want
                }
            );
            assert_eq!(want.as_str(), text);
        }
    }

    #[test]
    fn an_unknown_store_is_refused() {
        let error = choice(Some("redis"), None, None).unwrap_err();
        assert!(
            error.contains("--store") && error.contains("redis"),
            "{error}"
        );
        assert!(choice(Some("S3"), None, None).is_err(), "values are exact");
        assert!(choice(Some(""), None, None).is_err());
    }

    #[test]
    fn an_unknown_commit_is_refused_whatever_the_store() {
        for store in [None, Some("s3"), Some("postgres")] {
            let error = choice(store, Some("postgres://h/db"), Some("remote_apply")).unwrap_err();
            assert!(error.contains("--postgres-commit"), "{error}");
        }
    }

    #[test]
    fn postgres_without_a_url_is_refused() {
        assert!(choice(Some("postgres"), None, None).is_err());
        assert!(choice(Some("postgres"), Some(""), None).is_err());
    }

    #[test]
    fn a_postgres_flag_with_s3_is_refused() {
        assert!(choice(None, Some("postgres://h/db"), None).is_err());
        assert!(choice(Some("s3"), Some("postgres://h/db"), None).is_err());
        assert!(choice(Some("s3"), None, Some("on")).is_err());
    }

    #[test]
    fn debug_hides_the_url() {
        let text = format!(
            "{:?}",
            choice(Some("postgres"), Some("postgres://u:secret@h/db"), None).unwrap()
        );
        assert!(!text.contains("secret"), "{text}");
    }

    #[test]
    fn a_database_that_refuses_connections_fails_naming_the_host() {
        // Bind a port, then close it, so nothing listens there.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let choice = StoreChoice::Postgres {
            url: format!("postgres://u@127.0.0.1:{port}/db"),
            commit: PostgresCommit::Local,
        };
        let started = temper_sdk::determinism::time::Instant::now();
        let error = open_store(&choice, || Err("s3 must not be asked".to_owned())).unwrap_err();
        assert!(error.contains("127.0.0.1"), "{error}");
        assert!(started.elapsed() < STARTUP_LIMIT, "{error}");
    }

    #[test]
    fn a_database_that_never_answers_fails_within_the_limit_naming_the_host() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = silent.local_addr().unwrap().port();
        let store = PostgresStore::new(
            &format!("postgres://u@127.0.0.1:{port}/db"),
            PostgresCommit::Local,
        )
        .unwrap();
        let limit = Duration::from_millis(500);
        let started = temper_sdk::determinism::time::Instant::now();
        let error = create_table_within(&store, limit).unwrap_err();
        assert!(error.contains("127.0.0.1"), "{error}");
        assert!(started.elapsed() < limit * 4, "{error}");
        drop(silent);
    }

    #[test]
    fn s3_is_built_by_the_callers_function_and_postgres_does_not_call_it() {
        #[derive(Debug)]
        struct Nothing;
        impl ObjectStore for Nothing {
            fn execute<'a>(
                &'a self,
                _: &'a temperd_ownership::store::Operation,
            ) -> temperd_ownership::store::Answer<'a> {
                Box::pin(async { temperd_ownership::store::Response::Failed(String::new()) })
            }
        }
        assert!(open_store(&StoreChoice::S3, || Ok(Arc::new(Nothing))).is_ok());
    }
}
