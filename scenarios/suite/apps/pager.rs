pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { path, again, body } = input;
    let none: Vec<(String, String)> = Vec::new();
    let first = door_call(DoorRequest { destination: DoorDestination::keeper, method: DoorMethod::Post, path, headers: none, body, keys: Vec::new() });
    let reply = match first {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status: _, body } = heard;
            let none: Vec<(String, String)> = Vec::new();
            door_call(DoorRequest { destination: DoorDestination::keeper, method: DoorMethod::Get, path: again, headers: none, body, keys: Vec::new() })
        }
        DoorReply::Failed(status) => DoorReply::Failed(status),
        DoorReply::Refused => DoorReply::Refused,
        DoorReply::Unknown => DoorReply::Unknown,
        DoorReply::TooLarge(too) => DoorReply::TooLarge(too),
    };
    Some(match reply {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status, body: _ } = heard;
            status as i64
        }
        DoorReply::Failed(_) => -1,
        DoorReply::Refused => -2,
        DoorReply::Unknown => -3,
        DoorReply::TooLarge(_) => -4,
    })
}
