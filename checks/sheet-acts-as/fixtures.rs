//! `checks/49-sheet-acts-as` (S-POLICY-08): whoever holds the approver's grants by the policy step's own rule reads
//! the whole sheet, and no one else reads more than what anyone holding the app's id may (focus, Forum
//! a Forum post (b): "Two rules for 'acts as' is the bug").

use std::env;
use std::fs;
use std::process::ExitCode;

use temper_ir::kinds::policy::{GroupRef, Grantable, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Name, OpaqueId};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::policy::{Authority, HeldGrant};

struct Findings(Vec<String>);

impl Findings {
    fn check(&mut self, holds: bool, what: impl Into<String>) {
        if !holds {
            self.0.push(what.into());
        }
    }
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

/// What a caller should read: the whole sheet, or only the published part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reads {
    Whole,
    Published,
}

fn run(path: &str, found: &mut Findings) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let record = VerdictRecord::read(&text).ok_or_else(|| format!("{path} is not a verdict record"))?;
    // The two parts must differ, or reading one for the other would prove nothing.
    if record.sheet.is_empty() || record.sheet == record.published {
        return Err(format!("{path}'s whole sheet and published part do not differ"));
    }
    let grant = |holder: &str, gives| HeldGrant {
        holder: id(holder),
        gives,
    };
    let authority = Authority::of(vec![
        grant("dave", Grantable::Ownership),
        grant("erin", Grantable::Approver),
        grant("frank", Grantable::Role(RoleRef(name("owner")))),
        grant("grace", Grantable::Group(GroupRef(name("staff")))),
    ]);
    let person = |called: &str| Principal::verified(CallerKind::Person, id(called), Some(id(called)));
    let agent_for = |agent: &str, person: &str| Principal::verified_agent(id(agent), id(person), None);
    let cases = [
        ("erin, the approver, as a person", person("erin"), Reads::Whole),
        // The policy step gives an agent acting for a person that person's grants (decision 134), so the sheet does too.
        ("an agent acting for erin", agent_for("ivy", "erin"), Reads::Whole),
        // What does not hold the approver's grants reads only the published part: the non-disclosure line.
        ("an agent acting for henry, who holds no grant", agent_for("ivy", "henry"), Reads::Published),
        // An agent holds no grant by its own id (decision 134), so sharing the approver's id gives it nothing.
        ("an agent whose own id is erin's, acting for henry", agent_for("erin", "henry"), Reads::Published),
        (
            "an agent whose own id is erin's, acting for no one",
            Principal::verified(CallerKind::AgentForPerson, id("erin"), None),
            Reads::Published,
        ),
        // An ownership grant gives nothing (decision 191 (l)), and neither does a role or a group.
        ("dave, by ownership alone", person("dave"), Reads::Published),
        ("an agent acting for dave", agent_for("ivy", "dave"), Reads::Published),
        ("an agent acting for frank, with the owner role", agent_for("ivy", "frank"), Reads::Published),
        ("an agent acting for grace, in a group", agent_for("ivy", "grace"), Reads::Published),
        ("henry, with no grant", person("henry"), Reads::Published),
        (
            "a caller with no credential",
            Principal::verified(CallerKind::Anonymous, id("nobody"), None),
            Reads::Published,
        ),
    ];
    // A credential that caps its roles (S-AUTH-08) reads only the published part, whoever it acts for: the approver's
    // grant is no role, so no cap names it, and a cap only narrows, so it fails closed.
    let owner_only = [name("owner")];
    let capped = [
        ("an agent acting for erin, capped to the owner role", agent_for("ivy", "erin"), &owner_only[..], Reads::Published),
        ("an agent acting for erin, capped to no role", agent_for("ivy", "erin"), &[][..], Reads::Published),
        ("erin as a person, capped to the owner role", person("erin"), &owner_only[..], Reads::Published),
    ];
    let uncapped = cases.iter().map(|(who, principal, wanted)| (who, principal, None, wanted));
    let capped = capped.iter().map(|(who, principal, cap, wanted)| (who, principal, Some(*cap), wanted));
    for (who, principal, cap, wanted) in uncapped.chain(capped) {
        let read = authority.sheet_for(principal, cap, &record);
        let got = if read == record.sheet.as_slice() {
            Some(Reads::Whole)
        } else if read == record.published.as_slice() {
            Some(Reads::Published)
        } else {
            None
        };
        found.check(
            got == Some(*wanted),
            format!("{who} read {got:?} of the sheet, but holds the grants to read {wanted:?}"),
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("sheet-acts-as: name a verdict record");
        return ExitCode::from(2);
    };
    let mut found = Findings(Vec::new());
    match run(&path, &mut found) {
        Err(why) => {
            eprintln!("sheet-acts-as: could not run: {why}");
            ExitCode::from(2)
        }
        Ok(()) if found.0.is_empty() => {
            println!("sheet-acts-as: whoever holds the approver's grants reads the whole sheet, and no one else");
            ExitCode::SUCCESS
        }
        Ok(()) => {
            for one in &found.0 {
                eprintln!("sheet-acts-as: {one}");
            }
            ExitCode::FAILURE
        }
    }
}
