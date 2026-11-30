"""platform: S-LOG-11, S-AUTH-02, S-TENANT-09, S-DOOR-03 and S-CLUSTER-02: a pair across tenants, a rotation's barrier, ids, a vault's
compare-and-set, one first start."""

M = "src/model.rs"
P = "src/props.rs"
ALL = "pub fn all() -> Vec<Property<Platform>> {\n    vec![\n"


def probe(name, body):
    return [(P, ALL, f"{body}\n\n{ALL}        Property::always(\"{name}\", {name}),\n")]


def ghost(field, set_after, set_line):
    """A ghost field on State, false (or empty) at the start, set by a line after `set_after`."""
    kind, start = ("Vec<u8>", "vec![]") if field.startswith("ever") else ("bool", "false")
    return [
        (M, "    pub named_no_position: bool,\n", f"    pub named_no_position: bool,\n    pub {field}: {kind},\n"),
        (M, "            named_no_position: false,\n", f"            named_no_position: false,\n            {field}: {start},\n"),
        (M, set_after, f"{set_after}\n{set_line}"),
    ]


EVER_GIVEN = ghost("ever_given", "                next.ids.push(s.next_id);", "                next.ever_given.push(s.next_id);") + probe(
    "probe_no_id_is_given_twice_ever", """
fn probe_no_id_is_given_twice_ever(_: &Platform, s: &State) -> bool {
    s.ever_given.iter().enumerate().all(|(i, id)| !s.ever_given[..i].contains(id))
}""")
FIRST_START = probe("probe_the_first_start_records_the_issuer", """
fn probe_the_first_start_records_the_issuer(_: &Platform, s: &State) -> bool {
    s.boots == 0 || s.first_start_records == 1
}""")
STALE_WRITE = ghost("probe_a_write_on_a_stale_read", "                let t = &s.tenants[tenant as usize];\n                if t.vault_writes >= self.size.vault_writes || read > t.vault_version {\n                    return None;\n                }",
                    "                next.probe_a_write_on_a_stale_read |= read != t.vault_version;") + probe(
    "probe_no_vault_write_commits_on_a_stale_read", """
fn probe_no_vault_write_commits_on_a_stale_read(_: &Platform, s: &State) -> bool {
    !s.probe_a_write_on_a_stale_read
}""")

FORGETS_IDS = [(M, """                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;""", """                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;
                next.ids.clear();
                next.next_id = 0;""")]
RECORDS_LATE = [(M, "if s.first_start_records == 0 || !self.has(\"a_first_start_records_once\") {",
                 "if (s.first_start_records == 0 && s.boots == 1) || !self.has(\"a_first_start_records_once\") {")]
CAS_ONE_BEHIND = [(M, """                if read != t.vault_version {
                    if self.has("a_vault_key_is_written_by_compare_and_set") {""", """                if read + 1 < t.vault_version {
                    if self.has("a_vault_key_is_written_by_compare_and_set") {""")]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-claims", "check --size=claims", [], "no plant"),
    Plant("control-rotation", "check --size=rotation", [], "no plant"),
    Plant("control-ids", "check --size=ids", [], "no plant"),
    Plant("control-boots", "check --size=boots", [], "no plant"),
    Plant("control-vault", "check --size=vault", [], "no plant"),
    Plant("control-bounds-lifted-claims", "check --size=claims --set TENANTS=3", [], "lift a bound: three tenants race for the pair"),
    Plant("control-bounds-lifted-rotation", "check --size=rotation --set NODES=3 --set ROTATIONS=2", [], "lift a bound: three nodes, two rotations"),
    Plant("probe-holds", "check --size=default", EVER_GIVEN + FIRST_START + STALE_WRITE, "no plant: the three proposed properties hold"),
    Plant("a-delete-forgets-the-ids-it-gave", "check --size=ids", FORGETS_IDS,
          "message dropped: a delete forgets every id given, and the allocator starts again from what is live (S-TENANT-09: 'never reused ... no later tenant or app can take them', L2-010)"),
    Plant("a-delete-forgets-the-ids-it-gave+probe", "check --size=ids", FORGETS_IDS + EVER_GIVEN, "the plant and the proposed property"),
    Plant("the-first-start-records-nothing", "check --size=boots", RECORDS_LATE,
          "reorder: the platform issuer is recorded at the second start, not the first (S-CLUSTER-02: 'the one exception is a cluster's very first start')"),
    Plant("the-first-start-records-nothing+probe", "check --size=boots", RECORDS_LATE + FIRST_START, "the plant and the proposed property"),
    Plant("a-vault-write-accepts-a-read-one-behind", "check --size=vault", CAS_ONE_BEHIND,
          "guard weakened: compare-and-set accepts a read one version behind (S-DOOR-03: 'by compare-and-set')"),
    Plant("a-vault-write-accepts-a-read-one-behind+probe", "check --size=vault", CAS_ONE_BEHIND + STALE_WRITE, "the plant and the proposed property"),
    Plant("a-bound-tenant-abandons-and-releases-the-pair", "check --size=claims",
          [(M, """            Step::Abandon(tenant) => {
                let t = &s.tenants[tenant as usize];
                if t.bound || t.abandoned || !t.asked {""", """            Step::Abandon(tenant) => {
                let t = &s.tenants[tenant as usize];
                if t.abandoned || !t.asked {""")],
          "guard weakened: a tenant that has bound may still abandon, and its claim goes back (S-AUTH-02, S-COMMIT-04)"),
    Plant("a-restarted-node-forgets-its-adopted-key", "check --size=rotation",
          [(M, """                if s.adopted[node as usize][tenant as usize] >= newest {
                    return None;
                }""", """                if s.adopted[node as usize][tenant as usize] >= newest {
                    next.adopted[node as usize][tenant as usize] = 0;
                    return Some(next);
                }""")],
          "message dropped: a node that restarts forgets the key it adopted and decides under its first (S-POLICY-04, S-LOG-11)"),
    Plant("answer-checks-the-nodes-one-rotation-behind", "check --size=rotation --set ROTATIONS=2",
          [(M, "s.adopted.iter().any(|node| node[tenant as usize] < newest)", "s.adopted.iter().any(|node| node[tenant as usize] + 1 < newest)")],
          "bound off by one: a rotation is answered once every node has adopted the one before it (S-POLICY-04)"),
    Plant("a-rotation-answered-before-it-commits", "check --size=rotation --set ROTATIONS=2",
          [(M, "                next.tenants[tenant as usize].rotation_answered = Some(newest);",
            "                next.tenants[tenant as usize].rotation_answered = Some(newest + 1);")],
          "reorder: a rotation's answer names the next rotation, before that one commits (S-POLICY-04: answered once adopted)"),
]
