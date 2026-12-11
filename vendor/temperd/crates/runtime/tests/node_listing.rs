//! An actor listing on a real node shares the node's bucket client and must leave it working. Not DST: real
//! threads, a real tokio pool and real HTTP on loopback, which the simulator's bucket has none of.
//!
//! The listing once ran on a runtime of its own. A connection it opened was driven only while a listing ran,
//! so the node's next call that took that connection from the shared pool never heard back, and a start probe
//! or a renewal ran out its deadline and stopped the node, which ends the process.
mod common;

use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use temperd_execution::actor::{Actor, Ctx};
use temperd_loopback::{BUCKET, Store};
use temperd_runtime::node::{Asked, Node, NodeMessaging, NodeSettings};
use temperd_s3::PlainSettings;
use tokio::sync::oneshot;

#[derive(Debug)]
struct Echo;
impl Actor for Echo {
    type Given = ();
    async fn activate(_: &(), _: &mut Ctx) -> Result<Self, String> {
        Ok(Self)
    }
    async fn handle(&mut self, _: &(), message: Vec<u8>, _: &mut Ctx) -> Result<Vec<u8>, String> {
        Ok(message)
    }
}

#[test]
fn listings_beside_a_starting_node_leave_its_bucket_calls_answered() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel::<()>();
    let store = Store::default();
    let server = std::thread::spawn(move || store.serve_blocking(listener, stopped));
    let root = std::env::temp_dir().join(format!("node-listing-{}", std::process::id()));
    let tls = common::Authority::new().node();
    let node = Arc::new(Node::<Echo>::start(settings(endpoint, &root, tls), ()).unwrap());
    // Listings from several threads while the node's start probes and first lease write are out, as a
    // serving program's first asks are, so the listing opens connections of its own into the shared pool.
    let listers: Vec<_> = (0..8)
        .map(|_| {
            let node = node.clone();
            std::thread::spawn(move || {
                for _ in 0..5 {
                    assert_eq!(
                        node.has_files("echo/nobody"),
                        Some(false),
                        "a listing failed"
                    );
                }
            })
        })
        .collect();
    for lister in listers {
        lister.join().unwrap();
    }
    // Past a lease renewal or two, each ask and listing must be answered. A node that stopped has ended
    // this process with exit code 1 by now.
    let until = Instant::now() + Duration::from_secs(9);
    let mut asked = 0;
    while Instant::now() < until {
        assert_eq!(
            node.has_files("echo/nobody"),
            Some(false),
            "a listing failed"
        );
        assert_eq!(
            node.ask("echo/one", b"hi"),
            Asked::Replied(b"hi".to_vec()),
            "ask {asked}"
        );
        asked += 1;
        std::thread::sleep(Duration::from_millis(100));
    }
    stop.send(()).unwrap();
    server.join().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

fn settings(endpoint: String, root: &std::path::Path, tls: temperd_runtime::Tls) -> NodeSettings {
    NodeSettings {
        node: 1,
        root: root.to_string_lossy().into_owned(),
        bucket_endpoint: endpoint,
        bucket_name: BUCKET.to_owned(),
        files_beside_actors: 1_024,
        bucket_requests_at_once: 16,
        actor_database_bytes: 256 << 20,
        sqlite_database_bytes: 512 << 20,
        bucket_keys: PlainSettings {
            region: "us-east-1".into(),
            access_key: "local".into(),
            secret_key: "local".into(),
        },
        scan_ms: 1_000,
        messaging: NodeMessaging {
            listen: "127.0.0.1:0".to_owned(),
            authority: tls.authority,
            certificate: tls.certificate,
            key: tls.key,
        },
    }
}

#[test]
fn serve_migrates_a_future_wall_boot_and_keeps_counting_after_restart() {
    use temperd_execution::facts::NodeReads;
    use temperd_ownership::store::{Condition, Operation, Response};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel();
    let server = std::thread::spawn(move || Store::default().serve_blocking(listener, stopped));
    let root = std::env::temp_dir().join(format!("serve-boot-{}", std::process::id()));
    let settings = settings(endpoint.clone(), &root, common::Authority::new().node());
    let legacy = u64::MAX - 2;
    let lease = serde_json::json!({"holder":{"node":1,"boot":legacy},"revision":9,
        "expires_ms":u64::MAX,"address":"old","loaded_actors":0});
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let bucket = temperd_loopback::client(&endpoint);
        for (key, value) in [
            ("nodes/1.json", lease),
            ("boots/1.json", serde_json::json!({"boot":3})),
        ] {
            let put = Operation::put(key, Condition::Absent, serde_json::to_vec(&value).unwrap());
            assert!(matches!(
                bucket.execute(&put).await,
                Response::Stored { .. }
            ));
        }
    });
    for boot in [legacy + 1, legacy + 2] {
        let node = Node::<Echo>::start(settings.clone(), ()).unwrap();
        assert_eq!(node.life().unwrap().boot, boot);
        assert_eq!(node.ask("echo/one", b"ok"), Asked::Replied(b"ok".to_vec()));
    }
    assert!(Node::<Echo>::start(settings, ()).is_err());
    stop.send(()).unwrap();
    server.join().unwrap();
    let _ = std::fs::remove_dir_all(root);
}
