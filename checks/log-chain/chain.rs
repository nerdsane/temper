//! `checks/49-log-chain` (S-LOG-07): the chain as an owner's tool sees it, from the real machine's answers.
//!
//! - A receipt names the head at its position, and a read the head at the position it reflects.
//! - What the owner-only read of a range returns walks whole against a head kept from a receipt, from the start or from
//!   wherever compaction left the first entry.
//! - An in-place edit is named by the first broken position, and an edit with every later previous hash rewritten, an
//!   entry removed and two entries swapped each show against a head kept at or after them. Past a kept head, nothing can.
//! - A range and an anchor answer an owner and nobody else.
//! - An anchor names each of an app's actors at the head its newest feed carried, and it is no commit of any log.
//!
//! The script builds this file as a program. Exit 1 is a broken promise.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{Grantable, Policy};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type};
use temper_kernel::chain::{CommitRange, Link, Verdict, links_from_reply, verify};
use temper_kernel::commit::{MoveMachine, MoveRequest, Serving};
use temper_kernel::effects::WAKE_TIMER;
use temper_kernel::index::{AnchorRequest, INDEX_ACTOR, anchor_from_reply};
use temper_kernel::outcome::{CallEnded, ReadRequest, chain_head_named};
use temper_kernel::policy::{Authority, HeldGrant, PartRequest, PolicyAnswer, PolicyDoor, PolicyRequest, ReadAnswer, ReadRequest as PolicyRead};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::TransitionTable;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this check is a name")
}

fn opaque(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn status(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }
}

fn action(called: &str, sources: Sources, effect: Effect) -> Action {
    Action {
        name: name(called),
        record: name("Item"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![effect],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn app() -> App {
    let sum = Type::Sum(["A", "B"].iter().map(|one| (name(one), None)).collect());
    let from = |one: &str| Sources::Statuses(vec![name(one)]);
    App {
        records: vec![Record {
            name: name("Item"),
            fields: vec![Field {
                name: name("status"),
                ty: sum,
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status"),
            status_sentences: BTreeMap::new(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![],
        },
        actions: vec![
            action("Open", Sources::Absent, status("A")),
            action("Flip", from("A"), status("B")),
            action("Back", from("B"), status("A")),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, opaque(called), Some(opaque(called)))
}

const OWNER: &str = "the-owner";

#[derive(Debug)]
struct Opens;

impl PolicyDoor for Opens {
    fn decide(&self, _: &PolicyRequest) -> PolicyAnswer {
        PolicyAnswer::Permit
    }
    fn readable(&self, request: &PolicyRead) -> ReadAnswer {
        ReadAnswer::Fields(request.resource.fields.keys().cloned().collect())
    }
    fn part_readable(&self, _: &PartRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }
}

fn machine() -> MoveMachine {
    let owner = HeldGrant {
        holder: opaque(OWNER),
        gives: Grantable::Ownership,
    };
    let serving = Serving {
        bundle: "a-bundle".to_owned(),
        control_position: 1,
    };
    MoveMachine::new(TransitionTable::new(app()), serving).under_policy(Box::new(Opens), Authority::of(vec![owner]))
}

#[derive(Default)]
struct Store {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    writes: u64,
    sends: Vec<(String, Vec<u8>)>,
}

impl Txn for Store {
    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.writes += 1;
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.writes += 1;
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let from = if start > prefix { start } else { prefix };
        let under = self.rows.range(from.to_vec()..).take_while(|(key, _)| key.starts_with(prefix));
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, to: &str, _id: u64, body: Vec<u8>) {
        self.sends.push((to.to_owned(), body));
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

fn a_move(called: &str, id: &str, key: &str) -> Result<Vec<u8>, MachineError> {
    MoveRequest {
        action: name(called),
        record: opaque(id),
        input: vec![],
        principal: person("someone"),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    }
    .to_bytes()
}

type Says = Result<(), String>;

fn run(broken: &mut Vec<String>) -> Says {
    let fails = |why: MachineError| format!("{why:?}");
    let mut machine = machine();
    let (mut one, mut index) = (Store::default(), Store::default());
    let mut heads = Vec::new();
    for (at, called) in ["Open", "Flip", "Back", "Flip", "Back"].iter().enumerate() {
        let reply = machine.handle(&a_move(called, "one", &format!("key-{at}")).map_err(fails)?, &mut one).map_err(fails)?;
        let Some(head) = chain_head_named(CallEnded::Replied(&reply)) else {
            broken.push(format!("the receipt of {called} names no chain head"));
            continue;
        };
        heads.push((at as u64, head));
    }

    // Each of the owner's reads.
    let range = |who: &str, from: u64| CommitRange { principal: person(who), from }.to_bytes();
    let of_range = |machine: &mut MoveMachine, one: &mut Store, who: &str, from: u64| -> Result<Option<Vec<Link>>, String> {
        let reply = machine.handle(&range(who, from).map_err(fails)?, one).map_err(fails)?;
        links_from_reply(&reply).map_err(fails)
    };
    if of_range(&mut machine, &mut one, "someone", 0)?.is_some() {
        broken.push("a range of commits answered someone who owns nothing".to_owned());
    }
    let Some(links) = of_range(&mut machine, &mut one, OWNER, 0)? else {
        return Err("a range of commits refused an owner".to_owned());
    };
    if links.len() != heads.len() {
        broken.push(format!("{} commits came back as {} entries", heads.len(), links.len()));
    }
    if verify(&links, &heads) != Verdict::Holds {
        broken.push(format!("an honest log does not verify: {:?}", verify(&links, &heads)));
    }
    let Some(past_compaction) = of_range(&mut machine, &mut one, OWNER, 2)? else {
        return Err("a range of commits from past the start refused an owner".to_owned());
    };
    if verify(&past_compaction, &heads[2..]) != Verdict::Holds {
        broken.push("a log's rest does not verify from where compaction left its first entry".to_owned());
    }

    // A read names the head at what it reflects.
    let read = ReadRequest {
        record: name("Item"),
        id: opaque("one"),
        principal: person("someone"),
    };
    let reply = machine.handle(&read.to_bytes().map_err(fails)?, &mut one).map_err(fails)?;
    if chain_head_named(CallEnded::Replied(&reply)).as_ref() != heads.last().map(|(_, head)| head) {
        broken.push("a read does not name the head of the position it reflects".to_owned());
    }

    // Root changes what it can reach, and a kept head shows it.
    let kept_last = heads.last().cloned().into_iter().collect::<Vec<_>>();
    let mut edited = links.clone();
    edited[1].sealed[8] ^= 1;
    if verify(&edited, &kept_last) != Verdict::BrokenAt(1) {
        broken.push(format!("an edit in place at 1 came to {:?}", verify(&edited, &kept_last)));
    }
    let mut removed = links.clone();
    removed.remove(1);
    if verify(&removed, &kept_last) == Verdict::Holds {
        broken.push("an entry removed still verifies".to_owned());
    }
    let mut swapped = links.clone();
    swapped.swap(1, 2);
    if verify(&swapped, &kept_last) == Verdict::Holds {
        broken.push("two entries swapped still verify".to_owned());
    }
    if verify(&links[..2], &kept_last) != Verdict::Shorter(4) {
        broken.push(format!("a log cut short came to {:?}", verify(&links[..2], &kept_last)));
    }
    // Rewriting every later previous hash leaves only what a kept head says.
    let mut relinked = links.clone();
    relinked[1].sealed[8] ^= 1;
    for at in 2..relinked.len() {
        relinked[at].previous = temper_kernel::chain::chain_head(&relinked[at - 1].previous, &relinked[at - 1].sealed);
    }
    if verify(&relinked, &kept_last) != Verdict::HeadDiffersAt(4) {
        broken.push(format!("an edit with every later hash rewritten came to {:?}", verify(&relinked, &kept_last)));
    }

    // Feed the index, and the anchor names this actor at its newest feed, and appends nothing to read it.
    for _ in 0..16 {
        let wake = DueTimer {
            name: WAKE_TIMER.to_owned(),
            deadline_ms: 0,
            attempt: 0,
            payload: vec![],
        };
        machine.on_timer(&wake, &mut one).map_err(fails)?;
        let sent = std::mem::take(&mut one.sends);
        if sent.is_empty() {
            break;
        }
        for (to, body) in sent {
            if to == INDEX_ACTOR {
                machine.handle(&body, &mut index).map_err(fails)?;
                for (_, answer) in std::mem::take(&mut index.sends) {
                    machine.handle(&answer, &mut one).map_err(fails)?;
                }
            }
        }
    }
    let anchor = |who: &str| {
        AnchorRequest {
            principal: person(who),
            after: None,
        }
        .to_bytes()
    };
    let writes = index.writes;
    let reply = machine.handle(&anchor("someone").map_err(fails)?, &mut index).map_err(fails)?;
    if anchor_from_reply(&reply).map_err(fails)?.is_some() {
        broken.push("an anchor answered someone who owns nothing".to_owned());
    }
    let reply = machine.handle(&anchor(OWNER).map_err(fails)?, &mut index).map_err(fails)?;
    let Some(said) = anchor_from_reply(&reply).map_err(fails)? else {
        return Err("an anchor refused an owner".to_owned());
    };
    if index.writes != writes {
        broken.push("building an anchor wrote something".to_owned());
    }
    if said.index.is_none() {
        broken.push("an anchor does not carry the index's own head".to_owned());
    }
    let Some(named) = said.heads.iter().find(|one| one.actor == "one") else {
        broken.push(format!("an anchor leaves out an actor: it names {:?}", said.heads));
        return Ok(());
    };
    let Some(links) = of_range(&mut machine, &mut one, OWNER, 0)? else {
        return Err("a range of commits refused an owner".to_owned());
    };
    let kept = vec![(named.at.position, named.at.head.clone())];
    if verify(&links, &kept) != Verdict::Holds {
        broken.push(format!("a log does not verify against the head its anchor names: {:?}", verify(&links, &kept)));
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    match run(&mut broken) {
        Err(why) => {
            println!("log-chain: could not run: {why}");
            ExitCode::from(2)
        }
        Ok(()) if broken.is_empty() => {
            println!("log-chain: what an owner's tool walks holds, and every change to it shows");
            ExitCode::SUCCESS
        }
        Ok(()) => {
            for one in broken {
                println!("log-chain: {one}");
            }
            ExitCode::from(1)
        }
    }
}
