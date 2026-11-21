//! A TCP listener under `checks/44-listener`, framing what it is sent by the API's framing and answering what it read.
//! The check's script is what talks to it, as a caller would.
use temper_api::http::{Framing, busy, frame, framed};
use temper_api::{ApiAnswer, ApiRequest};
use temper_io::listen::{Reading, take_requests};

/// What its script asks last, so it ends as a program does, which is when what it ran is counted.
const LAST_ASK: &str = "/last";

fn says(request: &ApiRequest) -> ApiAnswer {
    if request.path == LAST_ASK {
        std::process::exit(0);
    }
    ApiAnswer {
        status: 200,
        headers: Vec::new(),
        body: format!("{} {} {}", request.method, request.path, request.body.len()).into_bytes(),
    }
}

fn reading(held: &[u8], _ready: bool) -> Reading<ApiRequest> {
    match frame(held) {
        Framing::Whole(request) => Reading::Whole(request),
        Framing::Refused(answer) => Reading::Answer(framed(&answer)),
        Framing::More => Reading::More,
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [address] = arguments.as_slice() else {
        eprintln!("usage: listens <address>");
        std::process::exit(2);
    };
    if let Err(failure) = take_requests(address, busy(), reading, |request| framed(&says(&request))) {
        eprintln!("the listener did not start: {failure:?}");
        std::process::exit(2);
    }
}
