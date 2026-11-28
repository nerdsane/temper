pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { keyed_path, keyed_body, bare_path, bare_body, handle } = input;
    let none: Vec<(String, String)> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    keys.push(handle);
    let keyed = door_call(DoorRequest { destination: DoorDestination::api, method: DoorMethod::Post, path: keyed_path, headers: none, body: keyed_body, keys });
    let none: Vec<(String, String)> = Vec::new();
    let bare = door_call(DoorRequest { destination: DoorDestination::api, method: DoorMethod::Post, path: bare_path, headers: none, body: bare_body, keys: Vec::new() });
    let first = match keyed {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status, body: _ } = heard;
            status as i64
        }
        DoorReply::Failed(_) => -1,
        DoorReply::Refused => -2,
        DoorReply::Unknown => -3,
        DoorReply::TooLarge(_) => -4,
    };
    let second = match bare {
        DoorReply::Answered(heard) => {
            let DoorAnswer { status, body: _ } = heard;
            status as i64
        }
        DoorReply::Failed(_) => -1,
        DoorReply::Refused => -2,
        DoorReply::Unknown => -3,
        DoorReply::TooLarge(_) => -4,
    };
    Some(if first < 0 { first } else { second })
}
