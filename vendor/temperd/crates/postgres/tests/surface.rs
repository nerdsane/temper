//! The crate's agreed surface, with no database: the constructor and the commit setting.
use std::sync::Arc;
use temperd_ownership::store::{ObjectStore, Operation, Response};
use temperd_postgres::{Commit, DEFAULT_LARGEST_FILE, PostgresStore};

#[test]
fn the_commit_setting_parses_its_three_values_and_refuses_others() {
    assert_eq!("local".parse(), Ok(Commit::Local));
    assert_eq!("on".parse(), Ok(Commit::On));
    assert_eq!("off".parse(), Ok(Commit::Off));
    assert_eq!(Commit::default(), Commit::Local);
    for value in [Commit::Local, Commit::On, Commit::Off] {
        assert_eq!(value.to_string().parse(), Ok(value));
    }
    for bad in ["", "LOCAL", "remote_write", "true"] {
        let refused = bad.parse::<Commit>().unwrap_err();
        assert!(refused.contains("local, on or off"), "{refused}");
    }
}

#[test]
fn a_url_that_is_not_one_is_refused_by_the_constructor() {
    let refused = PostgresStore::new("postgres://[", Commit::Local).unwrap_err();
    assert!(refused.contains("not a Postgres URL"), "{refused}");
    PostgresStore::new("postgres://temperd@db.example:6432/temperd", Commit::Off).unwrap();
}

#[test]
fn debug_names_the_host_and_never_the_password() {
    let store = PostgresStore::new(
        "postgres://temperd:hunter2@db.example:6432/temperd",
        Commit::On,
    )
    .unwrap();
    let shown = format!("{store:?}");
    assert!(
        shown.contains("db.example") && shown.contains("6432"),
        "{shown}"
    );
    assert!(!shown.contains("hunter2"), "{shown}");
}

#[test]
fn the_target_is_host_and_port_and_never_holds_the_password_or_the_user() {
    let url = "postgres://temperd:hunter2@db.example:6432/temperd";
    let store = PostgresStore::new(url, Commit::Local).unwrap();
    assert_eq!(store.target(), "db.example:6432");
    // The port defaults to 5432, and each host of several is named.
    let store = PostgresStore::new(
        "postgres://temperd:hunter2@db.example/temperd",
        Commit::Local,
    )
    .unwrap();
    assert_eq!(store.target(), "db.example:5432");
    let several = "postgres://temperd:hunter2@a.example:6432,b.example:6433/temperd";
    let store = PostgresStore::new(several, Commit::Local).unwrap();
    assert_eq!(store.target(), "a.example:6432,b.example:6433");
    // A password given as a parameter, or one with the host's own letters in it, stays out too.
    let url = "postgres://temperd@db.example:6432/temperd?password=hunter2";
    let store = PostgresStore::new(url, Commit::Local).unwrap();
    assert_eq!(store.target(), "db.example:6432");
    assert!(!store.target().contains("hunter2") && !store.target().contains("temperd"));
}

#[test]
fn a_read_is_given_time_for_storages_largest_file_by_default() {
    assert_eq!(
        DEFAULT_LARGEST_FILE,
        temperd_storage::Config::default().max_db_bytes
    );
}

/// The store is held as the runtime holds one, behind a shared pointer, and called through the trait.
#[tokio::test]
async fn the_store_is_called_through_the_trait_behind_a_shared_pointer() {
    // Nothing listens on port 1.
    let store =
        PostgresStore::new("postgres://temperd@127.0.0.1:1/temperd", Commit::Local).unwrap();
    let store: Arc<dyn ObjectStore> = Arc::new(store);
    let answer = store.execute(&Operation::get("k")).await;
    assert!(
        matches!(&answer, Response::Failed(why) if why.contains("127.0.0.1:1")),
        "{answer:?}"
    );
}
