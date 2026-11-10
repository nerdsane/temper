//! The cluster's platform log and two tenants' logs, each one kernel-run actor. A tenant binds an issuer and audience pair by claiming it from the
//! cluster's log and committing only while holding that claim. A rotation is a move of a tenant's log, answered once every node that may decide for
//! that tenant has adopted it. Ids come from create moves and are never reused. A vault key is written by compare-and-set. Each commit lands in one
//! step, since `claims` holds what a fence does to a claim's steps, and this holds what's particular to these logs.

use small::{Rule, Small};
use stateright::{Model, Property};

/// What the cluster's log holds of the one pair: who was granted it, and whether that was given back.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Claim {
    pub tenant: u8,
    pub released: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Tenant {
    /// A task has heard this tenant holds the claim, and has not committed.
    pub asked: bool,
    pub bound: bool,
    pub abandoned: bool,
    /// The key each node adopted, and the newest in this tenant's log.
    pub key_version: u8,
    pub rotation_answered: Option<u8>,
    pub deleted: bool,
    pub vault_version: u8,
    pub vault_writes: u8,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub claims: Vec<Claim>,
    pub tenants: Vec<Tenant>,
    /// What each node has adopted of each tenant's key, node by tenant.
    pub adopted: Vec<Vec<u8>>,
    /// Ids given out, in order. A deleted one stays here.
    pub ids: Vec<u8>,
    pub next_id: u8,
    pub deletes: u8,
    pub first_start_records: u8,
    pub boots: u8,
    /// Ghost: a binding committed without holding its claim.
    pub bound_with_no_claim: bool,
    /// Ghost: a write whose read version was stale.
    pub lost_a_vault_write: bool,
    /// Ghost: a node answered with a key a rotation answered replaced.
    pub verified_by_an_old_key: bool,
    /// Ghost: a decision named no position.
    pub named_no_position: bool,
    /// Ghost: every id ever given, in order, appended where an id is given and never cleared (S-TENANT-09: "never reused").
    pub ever_given: Vec<u8>,
    /// Ghost: the boot, counted from 1, at which the platform issuer's record was first made, set where it is made (S-CLUSTER-02).
    pub issuer_first_recorded_at_boot: Option<u8>,
    /// Ghost: a vault write committed on a read of a version that was not the key's current one, set at every write from what it read,
    /// whatever its guard said (S-DOOR-03: "written ... by compare-and-set").
    pub wrote_on_a_stale_read: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    AskClaim(u8),
    Bind(u8),
    Abandon(u8),
    Rotate(u8),
    Adopt(u8, u8),
    Answer(u8),
    Verify(u8, u8),
    NewApp,
    DeleteTenant(u8),
    Boot,
    VaultWrite { tenant: u8, read: u8 },
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub tenants: u8,
    pub nodes: u8,
    pub rotations: u8,
    pub apps: u8,
    pub boots: u8,
    pub vault_writes: u8,
    pub claims_race: bool,
}

#[derive(Clone, Debug)]
pub struct Platform {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_pair_is_claimed_from_the_clusters_log",
        entry: "S-AUTH-02, S-LOG-11",
        says: "a pair is held in at most one tenant, by the cluster's log",
        breaks: &["a_pair_is_bound_in_one_tenant"],
        size: "claims",
    },
    Rule {
        name: "a_binding_commits_only_holding_its_claim",
        entry: "S-AUTH-02, S-COMMIT-04",
        says: "a binding commits only with a grant that has not been released",
        breaks: &["no_binding_commits_with_no_claim_it_holds"],
        size: "claims",
    },
    Rule {
        name: "a_rotation_waits_for_every_node",
        entry: "S-POLICY-04, S-LOG-11",
        says: "a change to a tenant's keys is answered once every node has adopted it",
        breaks: &["no_node_verifies_by_a_key_an_answered_rotation_replaced"],
        size: "rotation",
    },
    Rule {
        name: "a_decision_names_what_it_read",
        entry: "S-LOG-11",
        says: "a decision that reads a platform log names the position it read",
        breaks: &["each_decision_names_the_position_it_read"],
        size: "rotation",
    },
    Rule {
        name: "an_id_is_never_reused",
        entry: "S-TENANT-09",
        says: "an app's id comes from a move in its log, and no later app or tenant can take it",
        breaks: &["no_id_is_given_twice"],
        size: "ids",
    },
    Rule {
        name: "a_first_start_records_once",
        entry: "S-CLUSTER-02",
        says: "the platform issuer is recorded by one journaled move, at the very first start and no other",
        breaks: &["the_first_start_is_recorded_once"],
        size: "boots",
    },
    Rule {
        name: "a_vault_key_is_written_by_compare_and_set",
        entry: "S-DOOR-03",
        says: "a vault write commits only on the version it read",
        breaks: &["no_vault_write_loses_another"],
        size: "vault",
    },
];

impl Platform {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    fn holding(s: &State, tenant: u8) -> bool {
        s.claims.iter().any(|claim| claim.tenant == tenant && !claim.released)
    }
}

impl Model for Platform {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            claims: vec![],
            tenants: vec![Tenant::default(); self.size.tenants as usize],
            adopted: vec![vec![0; self.size.tenants as usize]; self.size.nodes as usize],
            ids: vec![],
            next_id: 0,
            deletes: 0,
            first_start_records: 0,
            boots: 0,
            bound_with_no_claim: false,
            lost_a_vault_write: false,
            verified_by_an_old_key: false,
            named_no_position: false,
            ever_given: vec![],
            issuer_first_recorded_at_boot: None,
            wrote_on_a_stale_read: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        for tenant in 0..self.size.tenants {
            if self.size.claims_race {
                steps.extend([Step::AskClaim(tenant), Step::Bind(tenant), Step::Abandon(tenant)]);
            }
            steps.extend([Step::Rotate(tenant), Step::Answer(tenant), Step::DeleteTenant(tenant)]);
            for node in 0..self.size.nodes {
                steps.extend([Step::Adopt(node, tenant), Step::Verify(node, tenant)]);
            }
            for read in 0..=self.size.vault_writes {
                steps.push(Step::VaultWrite { tenant, read });
            }
        }
        steps.extend([Step::NewApp, Step::Boot]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::AskClaim(tenant) => {
                let held = s.claims.iter().any(|claim| !claim.released);
                if s.tenants[tenant as usize].bound || s.tenants[tenant as usize].abandoned || Self::holding(s, tenant) {
                    return None;
                }
                if held && self.has("a_pair_is_claimed_from_the_clusters_log") {
                    return None;
                }
                next.claims.push(Claim { tenant, released: false });
                next.tenants[tenant as usize].asked = true;
            }
            Step::Bind(tenant) => {
                let t = &s.tenants[tenant as usize];
                if t.bound || t.abandoned || !t.asked {
                    return None;
                }
                let holding = Self::holding(s, tenant);
                if !holding && self.has("a_binding_commits_only_holding_its_claim") {
                    return None;
                }
                next.bound_with_no_claim |= !holding;
                next.tenants[tenant as usize].bound = true;
            }
            // The claiming actor decides in its own log: no record carries the claim, so it commits an abandon, and the claim goes back.
            Step::Abandon(tenant) => {
                let t = &s.tenants[tenant as usize];
                if t.bound || t.abandoned || !t.asked {
                    return None;
                }
                next.tenants[tenant as usize].abandoned = self.has("a_binding_commits_only_holding_its_claim");
                for claim in &mut next.claims {
                    if claim.tenant == tenant {
                        claim.released = true;
                    }
                }
                if next == *s {
                    return None;
                }
            }
            Step::Rotate(tenant) => {
                if s.tenants[tenant as usize].key_version >= self.size.rotations {
                    return None;
                }
                next.tenants[tenant as usize].key_version += 1;
            }
            Step::Adopt(node, tenant) => {
                let newest = s.tenants[tenant as usize].key_version;
                if s.adopted[node as usize][tenant as usize] >= newest {
                    return None;
                }
                next.adopted[node as usize][tenant as usize] = newest;
            }
            Step::Answer(tenant) => {
                let newest = s.tenants[tenant as usize].key_version;
                if newest == 0 || s.tenants[tenant as usize].rotation_answered == Some(newest) {
                    return None;
                }
                if self.has("a_rotation_waits_for_every_node") && s.adopted.iter().any(|node| node[tenant as usize] < newest) {
                    return None;
                }
                next.tenants[tenant as usize].rotation_answered = Some(newest);
            }
            // A credential verified on a node under what it adopted, naming the position it read.
            Step::Verify(node, tenant) => {
                let version = s.adopted[node as usize][tenant as usize];
                let answered = s.tenants[tenant as usize].rotation_answered.unwrap_or(0);
                next.verified_by_an_old_key |= version < answered;
                next.named_no_position |= !self.has("a_decision_names_what_it_read");
                if next == *s {
                    return None;
                }
            }
            Step::NewApp => {
                if s.ids.len() >= self.size.apps as usize {
                    return None;
                }
                next.ids.push(s.next_id);
                next.ever_given.push(s.next_id);
                next.next_id = s.next_id + 1;
            }
            Step::DeleteTenant(tenant) => {
                if s.deletes >= 1 || s.tenants[tenant as usize].deleted {
                    return None;
                }
                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;
                if !self.has("an_id_is_never_reused") {
                    next.next_id = next.ids.first().copied().unwrap_or(0);
                }
            }
            Step::Boot => {
                if s.boots >= self.size.boots {
                    return None;
                }
                next.boots += 1;
                if s.first_start_records == 0 || !self.has("a_first_start_records_once") {
                    next.first_start_records += 1;
                }
                if s.first_start_records == 0 && next.first_start_records > 0 {
                    next.issuer_first_recorded_at_boot = Some(next.boots);
                }
            }
            Step::VaultWrite { tenant, read } => {
                let t = &s.tenants[tenant as usize];
                if t.vault_writes >= self.size.vault_writes || read > t.vault_version {
                    return None;
                }
                next.wrote_on_a_stale_read |= read != t.vault_version;
                if read != t.vault_version {
                    if self.has("a_vault_key_is_written_by_compare_and_set") {
                        return None;
                    }
                    next.lost_a_vault_write = true;
                }
                next.tenants[tenant as usize].vault_version += 1;
                next.tenants[tenant as usize].vault_writes += 1;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Platform {
    fn title() -> &'static str {
        "platform-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), tenants: 2, nodes: 2, rotations: 0, apps: 0, boots: 0, vault_writes: 0, claims_race: false };
        let mut chosen = match size {
            "default" => Size { rotations: 1, apps: 2, boots: 2, vault_writes: 2, claims_race: true, ..base },
            "claims" => Size { claims_race: true, ..base },
            "rotation" => Size { rotations: 1, tenants: 1, ..base },
            "ids" => Size { apps: 3, tenants: 1, ..base },
            "boots" => Size { boots: 2, tenants: 1, ..base },
            "vault" => Size { vault_writes: 2, tenants: 1, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "TENANTS" => chosen.tenants = number,
                "NODES" => chosen.nodes = number,
                "ROTATIONS" => chosen.rotations = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "platform logs, size {} (TENANTS {}, NODES {}, ROTATIONS {}, APPS {}, BOOTS {}, VAULT_WRITES {}, CLAIMS {}){}",
            c.name,
            c.tenants,
            c.nodes,
            c.rotations,
            c.apps,
            c.boots,
            c.vault_writes,
            c.claims_race,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
