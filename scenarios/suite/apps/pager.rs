pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { path, again, body } = input;
    let none: Vec<(String, String)> = Vec::new();
    let first = egress_call(EgressRequest { destination: EgressDestination::keeper, method: EgressMethod::Post, path, headers: none, body: body.into_bytes() });
    let reply = match first {
        EgressReply::Answered(heard) => {
            let EgressAnswer { status: _, headers: _, body } = heard;
            let none: Vec<(String, String)> = Vec::new();
            egress_call(EgressRequest { destination: EgressDestination::keeper, method: EgressMethod::Get, path: again, headers: none, body })
        }
        EgressReply::Failed(status) => EgressReply::Failed(status),
        EgressReply::Refused => EgressReply::Refused,
        EgressReply::Unknown => EgressReply::Unknown,
        EgressReply::TooLarge(too) => EgressReply::TooLarge(too),
    };
    Some(match reply {
        EgressReply::Answered(heard) => {
            let EgressAnswer { status, headers: _, body: _ } = heard;
            status as i64
        }
        EgressReply::Failed(_) => -1,
        EgressReply::Refused => -2,
        EgressReply::Unknown => -3,
        EgressReply::TooLarge(_) => -4,
    })
}
