//! What a start checks, what the bytes hold, and what the compiler cannot see. The programs that must not compile are in
//! `compile_fail`, and `scripts/api_compile_tests.py` runs them.
#[path = "bank/mod.rs"]
mod bank;
use bank::*;
use prost::Message as _;
use temperd::frame::{self, ResponseBody, ResponseKind};
use temperd::*;

#[actor(name = "account", handles(Deposit))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Deposit> for Account {
    async fn handle(&mut self, m: Deposit, _: &mut Ctx<Self>) -> Result<Balance> {
        Ok(Balance { amount: m.amount })
    }
}

// The design's F2: the same declared name under another Rust name.
mod renamed {
    use super::*;
    #[actor(name = "account", handles(Deposit))]
    pub struct AccountRenamed;
    impl Actor for AccountRenamed {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Deposit> for AccountRenamed {
        async fn handle(&mut self, m: Deposit, _: &mut Ctx<Self>) -> Result<Balance> {
            Ok(Balance { amount: m.amount })
        }
    }
}

#[test]
fn an_address_depends_only_on_the_declared_name_and_the_key() {
    assert_eq!(ActorRef::<Account>::new("42").address(), "account/42");
    assert_eq!(
        ActorRef::<renamed::AccountRenamed>::new("42").address(),
        "account/42"
    );
}

#[test]
fn two_types_with_one_name_refuse_to_start() {
    let error = System::builder()
        .register::<Account>()
        .register::<renamed::AccountRenamed>()
        .start()
        .unwrap_err();
    match &error {
        StartError::TwoTypesOneName { name, .. } => assert_eq!(name, "account"),
        other => panic!("{other:?}"),
    }
    assert!(
        error
            .to_string()
            .contains("both declare the actor name \"account\""),
        "{error}"
    );
}

// Two Rust types with one protobuf name, which the compiler cannot see. With no check, one handler would silently never run.
#[derive(Clone, PartialEq, prost::Message)]
struct One {}
#[derive(Clone, PartialEq, prost::Message)]
struct Other {}
impl prost::Name for One {
    const NAME: &'static str = "Same";
    const PACKAGE: &'static str = "bank";
}
impl prost::Name for Other {
    const NAME: &'static str = "Same";
    const PACKAGE: &'static str = "bank";
}
impl Message for One {
    type Reply = Empty;
}
impl Message for Other {
    type Reply = Empty;
}
#[actor(name = "twice", handles(One, Other))]
struct Twice;
impl Actor for Twice {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<One> for Twice {
    async fn handle(&mut self, _: One, _: &mut Ctx<Self>) -> Result<Empty> {
        Ok(Empty {})
    }
}
impl Handler<Other> for Twice {
    async fn handle(&mut self, _: Other, _: &mut Ctx<Self>) -> Result<Empty> {
        Ok(Empty {})
    }
}

#[test]
fn two_items_with_one_name_refuse_to_start() {
    let error = System::builder().register::<Twice>().start().unwrap_err();
    assert_eq!(
        error,
        StartError::TwoItemsOneName {
            actor: "twice".into(),
            tag: "m:bank.Same".into()
        }
    );
}

#[test]
fn a_clean_list_gets_as_far_as_the_settings_a_node_needs() {
    assert_eq!(
        System::builder().register::<Account>().start().unwrap_err(),
        StartError::Missing("`node`")
    );
}

#[test]
fn names_come_from_protobuf_and_differ_by_kind() {
    assert_eq!(<Credit as Delivery>::tag(), "m:bank.Credit");
    assert_eq!(<Response<Credit> as Delivery>::tag(), "r:bank.Credit");
    assert_eq!(
        <Timer<RetryCredit> as Delivery>::tag(),
        "t:bank.RetryCredit"
    );
    assert_eq!(Account::tags(), ["m:bank.Deposit"]);
}

#[test]
fn a_frame_holds_its_name_in_a_plain_prefix() {
    let body = frame::encode("m:bank.Credit", b"value").unwrap();
    assert_eq!(&body[..2], &[0, 13]);
    assert_eq!(
        frame::decode(&body).unwrap(),
        ("m:bank.Credit", &b"value"[..])
    );
    // An empty value is what an all-defaults message encodes to.
    let empty = frame::encode("m:x", b"").unwrap();
    assert_eq!(frame::decode(&empty).unwrap(), ("m:x", &b""[..]));
}

#[test]
fn a_damaged_frame_is_an_error_and_not_a_panic() {
    assert!(frame::decode(&[]).is_err());
    assert!(frame::decode(&[0]).is_err());
    assert!(frame::decode(&[0, 5, b'a']).is_err());
    assert!(frame::decode(&[0, 1, 0xff]).is_err());
    assert!(frame::encode(&"x".repeat(70_000), b"").is_err());
}

fn response(kind: ResponseKind, reply: &[u8], error: &str) -> Response<Credit> {
    let body = ResponseBody {
        label: "t7".into(),
        kind: kind as i32,
        reply: reply.to_vec(),
        error: error.into(),
    }
    .encode_to_vec();
    <Response<Credit> as Delivery>::decode_from(Incoming::Body(&body)).unwrap()
}

#[test]
fn a_response_keeps_its_label_through_each_kind() {
    let credited = Credited {
        transfer_id: "t7".into(),
    }
    .encode_to_vec();
    let got = response(ResponseKind::Reply, &credited, "");
    assert_eq!(got.label, "t7");
    assert_eq!(got.result.unwrap().transfer_id, "t7");
    assert_eq!(
        response(ResponseKind::HandlerFailed, b"", "no")
            .result
            .unwrap_err(),
        RequestError::Handler("no".into())
    );
    assert_eq!(
        response(ResponseKind::NeverRan, b"", "no")
            .result
            .unwrap_err(),
        RequestError::NeverRan("no".into())
    );
    assert_eq!(
        response(ResponseKind::Unknown, b"", "no")
            .result
            .unwrap_err(),
        RequestError::Unknown("no".into())
    );
    // A reply that does not decode means the handler ran and its changes stand.
    assert!(matches!(
        response(ResponseKind::Reply, &[0xff], "")
            .result
            .unwrap_err(),
        RequestError::BadReply(_)
    ));
}

#[test]
fn a_kind_this_build_does_not_know_claims_nothing_about_whether_a_handler_ran() {
    let body = ResponseBody {
        label: "t7".into(),
        kind: 99,
        reply: vec![],
        error: "new".into(),
    }
    .encode_to_vec();
    let got = <Response<Credit> as Delivery>::decode_from(Incoming::Body(&body)).unwrap();
    assert_eq!(got.result.unwrap_err(), RequestError::Unknown("new".into()));
}

#[test]
fn a_timer_carries_its_row_and_its_payload() {
    let payload = RetryCredit {
        transfer_id: "t7".into(),
        to: "2".into(),
    }
    .encode_to_vec();
    let timer = <Timer<RetryCredit> as Delivery>::decode_from(Incoming::Timer {
        name: "t7",
        deadline_ms: 5,
        attempt: 2,
        payload: &payload,
    })
    .unwrap();
    assert_eq!(
        (
            timer.name.as_str(),
            timer.deadline_ms,
            timer.attempt,
            timer.payload.to.as_str()
        ),
        ("t7", 5, 2, "2")
    );
    assert!(<Timer<RetryCredit> as Delivery>::decode_from(Incoming::Body(&payload)).is_err());
    assert!(
        <Credit as Delivery>::decode_from(Incoming::Timer {
            name: "t7",
            deadline_ms: 5,
            attempt: 2,
            payload: &payload
        })
        .is_err()
    );
}

#[test]
fn a_clock_reading_moves_by_a_duration_and_does_not_wrap() {
    assert_eq!(
        Timestamp(1_000) + std::time::Duration::from_secs(30),
        Timestamp(31_000)
    );
    assert_eq!(
        Timestamp(u64::MAX) + std::time::Duration::from_secs(1),
        Timestamp(u64::MAX)
    );
}

#[test]
fn the_state_version_defaults_to_zero() {
    assert_eq!(Account::STATE_VERSION, 0);
    assert_eq!(
        System::builder()
            .register::<Account>()
            .state_versions()
            .get("account"),
        Some(&0)
    );
}
