//! Uploads by the bucket's client to the loopback server at the address this is given, under `checks/44-empty-upload`. It
//! prints what the server says to an upload that names no length, and what the client makes of its answer to each of its
//! own uploads.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::ExitCode;

use temperd_ownership::store::{Condition, Operation, Response};
use temperd_s3::{Bucket, PlainSettings};

/// The server's whole answer to an upload that names no length, sent on a bare socket.
fn answer_to_no_length(address: &str) -> String {
    let mut socket = TcpStream::connect(address).expect("the server takes a connection");
    let upload =
        format!("PUT /bucket/no-length HTTP/1.1\r\nhost: {address}\r\nif-none-match: *\r\nconnection: close\r\n\r\n");
    socket.write_all(upload.as_bytes()).expect("the server hears an upload");
    let mut answer = String::new();
    socket.read_to_string(&mut answer).expect("the server answers");
    answer
}

fn main() -> ExitCode {
    let address = std::env::args().nth(1).expect("the server's address");
    let refusal = answer_to_no_length(&address);
    println!(
        "empty-upload: an upload on a bare socket that named no length was answered {:?}",
        refusal.lines().next()
    );
    if !refusal.starts_with("HTTP/1.1 411 ") || !refusal.contains("<Code>MissingContentLength</Code>") {
        println!("empty-upload: the server took an upload that named no length, so this can't run");
        return ExitCode::from(2);
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let settings = PlainSettings {
        region: "auto".to_owned(),
        access_key: "no-key".to_owned(),
        secret_key: "no-secret".to_owned(),
    };
    let bucket = Bucket::new(settings, "bucket", Some(&format!("http://{address}")));
    let uploaded = |key: &str, bytes: &[u8]| {
        runtime.block_on(bucket.execute(&Operation::put(key, Condition::Absent, bytes.to_vec())))
    };
    let one = uploaded("one", b"1");
    println!("empty-upload: the client's upload of 1 byte was answered {one:?}");
    if !matches!(one, Response::Stored { .. }) {
        println!("empty-upload: the control was not stored, so this can't run");
        return ExitCode::from(2);
    }
    let empty = uploaded("empty", b"");
    println!("empty-upload: the client's upload of 0 bytes was answered {empty:?}");
    if !matches!(empty, Response::Stored { .. }) {
        println!("empty-upload: a store that needs each upload's length did not take an upload with an empty body");
        return ExitCode::from(1);
    }
    println!("empty-upload: ok");
    ExitCode::SUCCESS
}
