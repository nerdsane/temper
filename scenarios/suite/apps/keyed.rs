pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { first_path, first_body, second_path, second_body } = input;
    let none: Vec<(String, String)> = Vec::new();
    let first = door_call(DoorRequest { destination: DoorDestination::api, method: DoorMethod::Post, path: first_path, headers: none, body: first_body.into_bytes() });
    let none: Vec<(String, String)> = Vec::new();
    let second = door_call(DoorRequest { destination: DoorDestination::api, method: DoorMethod::Post, path: second_path, headers: none, body: second_body.into_bytes() });
    let first = match first {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status, headers: _, body: _ } = heard;
            status as i64
        }
        DoorReply::Failed(_) => -1,
        DoorReply::Refused => -2,
        DoorReply::Unknown => -3,
        DoorReply::TooLarge(_) => -4,
    };
    let second = match second {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status, headers: _, body: _ } = heard;
            status as i64
        }
        DoorReply::Failed(_) => -1,
        DoorReply::Refused => -2,
        DoorReply::Unknown => -3,
        DoorReply::TooLarge(_) => -4,
    };
    Some(if first < 0 { first } else { second })
}
