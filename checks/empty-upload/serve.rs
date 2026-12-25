//! temperd's own loopback S3 server as a program, under `checks/44-empty-upload`. It prints its address, then serves until
//! it is killed.
use std::net::{Ipv4Addr, TcpListener};

fn main() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port on loopback");
    println!("{}", listener.local_addr().expect("a listener has an address"));
    let (_serving, stopped) = tokio::sync::oneshot::channel();
    temperd_loopback::Store::default().serve_blocking(listener, stopped);
}
