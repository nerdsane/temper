pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { first_path, first_body, second_path, second_body } = input;
    let none: Vec<(String, String)> = Vec::new();
    let first = egress_call(EgressRequest { destination: EgressDestination::api, method: EgressMethod::Post, path: first_path, headers: none, body: first_body.into_bytes() });
    let none: Vec<(String, String)> = Vec::new();
    let second = egress_call(EgressRequest { destination: EgressDestination::api, method: EgressMethod::Post, path: second_path, headers: none, body: second_body.into_bytes() });
    let first = match first {
        EgressReply::Answered(heard) => {
            let EgressAnswer { status, headers: _, body: _ } = heard;
            status as i64
        }
        EgressReply::Failed(_) => -1,
        EgressReply::Refused => -2,
        EgressReply::Unknown => -3,
        EgressReply::TooLarge(_) => -4,
    };
    let second = match second {
        EgressReply::Answered(heard) => {
            let EgressAnswer { status, headers: _, body: _ } = heard;
            status as i64
        }
        EgressReply::Failed(_) => -1,
        EgressReply::Refused => -2,
        EgressReply::Unknown => -3,
        EgressReply::TooLarge(_) => -4,
    };
    Some(if first < 0 { first } else { second })
}
