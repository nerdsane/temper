//! A real listener under `checks/44-listener`, with an answer that says what it was given and no more. The check's
//! script is what talks to it, as a caller would.
use std::sync::Arc;

use temper_io::listen::{Incoming, ListenerSettings, Outgoing, serve};

fn says(incoming: Incoming) -> Outgoing {
    Outgoing {
        status: 200,
        headers: Vec::new(),
        body: format!("{} {} {}", incoming.method, incoming.path, incoming.body.len()).into_bytes(),
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [address, certificate, key] = arguments.as_slice() else {
        eprintln!("usage: listens <address> <certificate> <key>");
        std::process::exit(2);
    };
    let settings = ListenerSettings {
        address: address.clone(),
        certificate: certificate.clone(),
        key: key.clone(),
    };
    if let Err(failure) = serve(&settings, Arc::new(says)) {
        eprintln!("the listener did not start: {failure:?}");
        std::process::exit(2);
    }
}
