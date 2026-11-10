//! covers = ["S-LOG-08"]
//! route = "dst"
//!
//! Admission refuses a personal value going out through a door whose destination isn't declared to carry personal data, in
//! the words of what it refused. The same app with that door so declared is admitted, and its nodes run it through the one
//! step under the seed's faults, with that value's move among what its clients ask.
use super::running::{COMMITS_IN_A_RUN, STEPS, Sample, committed_at_least, ended, under_faults};
use crate::Ending;

/// A member's email goes to a mailer. What the door is declared to carry is the only difference between the two apps.
macro_rules! members {
    ($declared:literal) => {
        concat!(
            r#"
module member_record {
  import temper.* from "./temper"

  type MemberId = Id
  type Status = Joined | Told
  type Row = { status: Status, owner: User, email: Personal[str] }
  type Msg = NoMsgs
  type Ask = AskMailer({ email: Personal[str] })
  type JoinIn = { email: str }

  pure val record: RecordDecl = { name: "Member", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "join", from: FirstMove },
    { name: "tell", from: Statuses([Joined, Told]) },
  ]
  pure val marks: List[Mark] = [
    ServerDerived("owner"),
    PersonalTo({ field: "email", owner: "owner" }),
  ]

  pure def join_guard(i: JoinIn, c: Ctx): bool = require(i.email != "", "A member has an email.")
  pure def join_apply(i: JoinIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Joined, owner: person_of(c.principal), email: PersonalValue(i.email) },
    follow: [],
  }
  pure def tell_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tell_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Told },
    follow: [CallOutside({ destination: "mailer", request: AskMailer({ email: t.email }), paths: no_paths })],
  }
  // temper:generated begin
  // temper:generated end
}

module members {
  import temper.* from "./temper"
  import member_record as member_record

  pure val doors: List[DoorDecl] = [
    DestinationDoor({
      name: "mailer", deadline: seconds(5), honours_keys: true, may_carry_personal_data: "#,
            $declared,
            r#",
      keeps_keys_for: Some(whole_days(1)), status_query: Some("/v1/status"), at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "mailer.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Member", moves: ["join", "tell"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Member", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#
        )
    };
}

const fn member_app(path: &'static str, text: &'static str) -> Sample {
    Sample {
        path,
        text,
        modules: &[],
        leaves_its_marked_part: true,
        permits_every_move: true,
    }
}

const UNDECLARED: Sample = member_app("members-undeclared.qnt", members!("false"));
const DECLARED: Sample = member_app("members-declared.qnt", members!("true"));

pub fn run(seed: u64) -> Ending {
    if let Err(why) = DECLARED.loaded() {
        return Ending::failed(String::new(), why);
    }
    match UNDECLARED.loaded() {
        Ok(_) => {
            let said = "a personal value goes out by a door not declared to carry it, and the one loader took that";
            return Ending::failed(String::new(), said);
        }
        Err(why) if !why.contains("PersonalValueByAnUndeclaredDoor") => {
            return Ending::failed(String::new(), format!("the one loader refused it, but for this: {why}"));
        }
        Err(_) => {}
    }
    let (sim, run, failure) = match under_faults(seed, DECLARED, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    ended(&sim, failure, committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
