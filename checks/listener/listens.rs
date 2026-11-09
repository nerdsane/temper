//! A real listener under `checks/44-listener`, framing what it is sent by the API's framing and answering what it read.
//! The check's script is what talks to it, as a caller would.
use std::io::{Read, Write};
use std::net::TcpStream;

use temper_api::http::{Framing, frame, framed};
use temper_api::{ApiAnswer, ApiRequest};
use temper_io::listen::take_connections;

fn says(request: &ApiRequest) -> ApiAnswer {
    ApiAnswer {
        status: 200,
        headers: Vec::new(),
        body: format!("{} {} {}", request.method, request.path, request.body.len()).into_bytes(),
    }
}

fn one_connection(connection: &mut TcpStream) {
    let mut held = Vec::new();
    let mut chunk = [0; 4096];
    let answer = loop {
        match frame(&held) {
            Framing::Whole(request) => break says(&request),
            Framing::Refused(answer) => break answer,
            Framing::More => {}
        }
        match connection.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(read) => held.extend_from_slice(&chunk[..read]),
        }
    };
    drop(connection.write_all(&framed(&answer)));
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [address] = arguments.as_slice() else {
        eprintln!("usage: listens <address>");
        std::process::exit(2);
    };
    if let Err(failure) = take_connections(address, one_connection) {
        eprintln!("the listener did not start: {failure:?}");
        std::process::exit(2);
    }
}
