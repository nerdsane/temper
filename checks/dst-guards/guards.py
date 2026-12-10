"""The three DST guards of decision 183, each a mode of this one program, which its check script runs.

`copies` (checks/47-sim-runs-production, C-04, C-09): the simulator and what scenarios share hold no copy of what
production holds. It reads the Rust source of `crates/temper-sim`, `crates/temper-scenarios` and `scenarios/` against
every production crate's (each crate under `crates/` but those two, and each under `vendor/temperd/crates` but the
pinned harness and its test crates):
- `dep`: a dependency of temper-sim, by line or by table, that is neither a production crate nor one
  `OTHER_DEPENDENCIES` names with why;
- `impl`: an `impl` of a trait a production crate defines and implements itself for a type of its own (a second
  implementation of what production does), unless the trait is one of `SEAMS`, the I/O boundary each named with why,
  or the file is one of `SAMPLES`, the folders the determinism linter lets implement the kernel's traits, for the
  kernel's traits only; a trait production implements only over a type parameter (`MoveTable`, `MakesMachine`) is how
  a scenario names its app, and its impls are apps;
- `const`: an integer constant with the value of a production constant whose name it shares, whole or as its last words
  (`ASK_HEAR_ITS_END_MS` and `HEAR_ITS_END_MS`);
- `body`: a function whose body is one token shape with a production function's, once names and literals are set
  aside, and at least `SHORTEST_COPY` tokens long.

`fault-free` (checks/60-no-phase-without-faults, C-07, C-09): no scenario or phase draws no faults unless a row says
why. In `scenarios/` and `crates/temper-scenarios/src` it finds each call that ends a run's faults (`quiet`,
`faults_end`, `end_seeded_faults`), each run made with none (`faults: vec![]`, `faults: Vec::new()`, `.faults.clear()`),
each hand-kept or filtered list of fault kinds (`faults: vec![FaultKind::..]`, `faults.retain(..)`), and each wait the
simulator runs with no fault drawn (`drive`, `pass`, `pass_where`, `pass_at_the_stores_pace`), counted by file,
function and kind. The simulator's own default faults are `numbers`' to hold (`fn:default`).

`numbers` (checks/46-dst-numbers-pinned, C-04): no fault weight, bound, retry count or floor of the simulator or a
scenario changes unless a decision row says so. In `crates/temper-sim/src`, `crates/temper-scenarios/src` and
`scenarios/` it reads how each constant or static holding an integer literal is written, whole expression and
operators included; how each function's struct literals write `rates:`, `steps:` and `faults:`; and the whole body of
each simulator function named `weight...` (the fault weights, arm by arm) and of lib.rs's `default` and
`as_a_node_runs` (a run's defaults), and holds each to its pin.

Each guard's list sits beside this file. A line of `copies.txt` or a row of `fault-free.txt` marked `owed` is a
violation found on main at `BASE` that may only shrink: it must still be found at `BASE`, as many times or more, so no
line can be written in for a new copy or phase, and a line no longer found fails, saying "a listed violation is
gone; delete its row" (for a pin, "a pinned number is gone"), until the change that removed its thing removes it too.
A row of `fault-free.txt` that names a SPEC ID and says why is a phase that draws no faults on purpose. A pin of `numbers.txt` marked `base` must hold how the number was written at `BASE`; anything else takes
`decision <n>`, and a number new to its file `decision <n>` or `new: <why>`. A file that `BASE` did not have needs no
pins (a new scenario's numbers change nothing), but a pin it has must hold; except the rebuilt suite, `scenarios/suite/`
(decision 189), each of whose constants and run-option fields (SUITE_FIELDS) takes a pin from its first commit, `new:
<the production limit it comes from, or the storm draw it is>`. A literal written inline in an expression is not seen.

What only a rule-11 review can refuse: raising an owed row's count back up to what `BASE` had, moving `BASE` (which
takes whatever landed before it as owed), adding a seam, a sample folder or an other dependency, and a `decision <n>`
that names no decision saying so. Exit 1 is a finding, exit 2 that this could not read what it reads. What a token scan
can't see: a copy with its shape changed or under `SHORTEST_COPY`, a rule re-derived in other words, a trait
implemented through a macro, a fault-free wait under another name or inside a helper (a helper that quiets is counted
once, where it calls), a floor written as a literal in an assertion, and whether a decision row says what its pin
says; the simulator inventory in the records and the reviews are what catch those.
"""
import hashlib
import os
import re
import subprocess
import sys

BASE = "40cbc331a11cd53460844e61c0e319c8bb45f86d"
HERE = "checks/dst-guards"
SIM = "crates/temper-sim/src"
SUITE = "scenarios/suite"
SCENARIO_CODE = ("scenarios", "crates/temper-scenarios/src")
# The files a walk of the simulator and the scenarios must read, or it read nothing to judge by. A count of files said
# that while the old scenarios stood; decision 204 (a) left the suite alone under scenarios/, so the tree as it stands
# names its files, and BASE, from before the suite, keeps the count it always met.
SCENARIO_FILES_NAMED = ("scenarios/suite/mod.rs", "scenarios/suite/storm.rs", "scenarios/suite/quiet.rs",
                        "scenarios/suite/mbt.rs", "crates/temper-scenarios/src/main.rs")
SIM_FILES_NAMED = ("crates/temper-sim/src/lib.rs",)
FILES_AT_BASE = 100
NOT_PRODUCTION = {"temper-sim", "temper-scenarios"}
VENDOR = "vendor/temperd/crates"
VENDOR_NOT_PRODUCTION = {"dst", "simdisk", "testing", "probe", "loopback", "macros"}
OTHER_DEPENDENCIES = {
    "temperd-dst": "the pinned harness: the simulated cluster, bucket, disk, network, clock and scheduler",
    "p256": "the simulated world's TLS: P-256's exchange with a secret the seed draws (decision 143, item 12)",
    "rcgen": "the simulated world's TLS: certificates made from the seed (decision 143, item 12)",
    "rustls": "the simulated world's TLS: rustls's own server on the far side (decision 143, item 12)",
    "time": "the simulated world's TLS: a certificate's dates from the run's clock (decision 143, item 12)",
}
SEAMS = {
    "temper_host::node_io::NodeIo": "a node's clocks, waits and asks, and where work that holds a thread goes on; what a node does over them is temper_host's (outside, intercept), which serve and the simulator both run",
    "temper_host::node_io::OutsideIo": "what a node's outside work meets beside that: its engine's pin, its actors' running scopes, a call sent out through an egress adapter over its network, a key read from its vault, its store's listing for an index's pass, a watcher of its module calls",
    "temper_host::node_io::InterceptIo": "what a node's request handler meets as it takes a caller's ask: the bucket's listing of the actor's files, the node's board, and the ask handed on to the actor",
    "temper_io::net::Network": "the network",
    "temper_io::net::Stream": "a connection on the network",
    "temper_egress::client::World": "the network an egress client goes out on",
    "temper_kernel::commit::MoveWatch": "S-VERIFY-05's way to hear each move in the simulator, which no node has",
    "temper_io::listen::Listener": "the listener's socket, which production's take_connections reads connections from",
    "temper_io::listen::Connection": "one caller's connection to the listener",
    "temper_io::listen::Turns": "how the listener's work takes its turns, which the run's scheduler gives it",
    "temper_host::program::ProgramSeam": "a node's program's I/O and threads as it starts: its clock, listings, asks, waits, and its long-running parts begun",
    "temper_api::shell::ShellsNode": "what a node's shell meets of its node while it answers one request: its clock, a nonce, waits, intercepted and direct requests, its vault, the verdicts admission wrote",
    "temper_api::FindsBundles": "where a node's store holds the verdict records admission wrote on a bundle, which the API reads a bundle deployed since the node started from; which verdict serves and the app it holds are temper_api's",
    "temperd_execution::facts::NodeReads": "what a node's pointer turn reads of its own node: its clock, what its execution holds, and its store's answer to a read; the rules over them are temperd_execution::facts'",
}
# Traits `copies` counts as production's although production implements them only over a type parameter (see copies()).
READ_OVER_A_PARAMETER = {"NodeFacts", "NodeReads"}
# The files of temper-sim that may implement the kernel's traits: the assertion library's doctored machines, each
# breaking one property so that the library shows it can fail (the determinism linter's SAMPLE_FOLDERS name it too).
SAMPLES = ("crates/temper-sim/src/assertions/report.rs",)
STD_TRAITS = {"Debug", "Display", "Write", "Default", "Clone", "Iterator", "Drop", "From", "Future", "Read", "Hash",
              "PartialEq", "Eq", "PartialOrd", "Ord", "AsRef", "Deref", "Error", "FromStr", "TryFrom"}
SHORTEST_COPY = 60
KEYWORDS = set(
    "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut "
    "pub ref return self Self static struct super trait true type unsafe use where while".split()
)
INTEGER_TYPES = {"u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize"}
# The struct-literal fields that say what faults a run draws and how long it goes on.
DST_FIELDS = {"rates", "steps", "faults"}
# The functions of the simulator's lib.rs that say what a run is when a scenario says nothing: their bodies are pinned.
RUN_DEFAULTS = {"default", "as_a_node_runs"}
# The simulator's waits and what draws a fault in them: their bodies are pinned, so that a wait that stops drawing the
# seed's faults while a run's are on takes a decision row (C-1/C-2, decision 183; finding 175). The rebuilt suite's waits are no
# fault-free phase of their own on the strength of these pins (`fault-free`).
WAIT_BODIES = {
    f"crates/temper-sim/src/lib.rs": {"drive", "drive_drawing", "pass", "pass_where", "pass_at_the_stores_pace",
                                      "work_until_still", "work_of_a_tick", "work_at_the_stores_pace",
                                      "a_fault_while_waiting", "a_fault_between", "recoveries_while_waiting"},
    f"crates/temper-sim/src/conformance/mod.rs": {"drive_holding"},
}
# Under the suite every field of a run's Options a struct literal writes with a number is pinned, not only these three:
# `work_between_faults`, `bucket_ceiling` or `scan_every` can thin a run's faults as surely as `rates` can. The one field
# that sets how often the world is looked at is not listed: checks/45-every-step-looked-at lets no file but its own three
# name it at all, this one included, so a suite file that wrote it would break that check first.
SUITE_FIELDS = DST_FIELDS | {"nodes", "stay_dead", "idle_ms", "log_limit_frames", "peer_waiting_limit", "cut_shapes",
                             "scan_every", "bucket_ceiling", "work_between_faults"}
QUIET_CALLS = {"quiet": "quiet", "faults_end": "faults-end", "end_seeded_faults": "end-seeded-faults"}
# A start whose seed's faults are held until the run begins them (`Sim::start_with_faults_held`): under the suite only
# the storm's start may name it, and the start a written schedule whose subject is not installing is set up by, each for
# its setup before any fault (decision 207: the storm installs its apps before any fault, as temperd's own storm starts
# from ready actors, and such a schedule sets up its apps first, as temperd's scripted scenarios set up their actors),
# and each one's row in fault-free.txt names why.
HELD_CALLS = {"start_with_faults_held": "faults-held"}
HELD_AT = {(f"{SUITE}/storm.rs", "start_for_the_storm"), (f"{SUITE}/storm.rs", "start_set_up_before_the_faults"),
           # A cluster the release before left, up again with nothing installed (W-ir17-upgrade-red, 22 November).
           (f"{SUITE}/storm.rs", "start_upgraded"),
           # A written schedule's start under the small-cap profile (t-v2-dst-small-caps, 29 November).
           (f"{SUITE}/storm.rs", "start_under_small_caps"),
           # A written schedule's start that runs its own setup moves before the faults (focus's ruling on decision
           # 207, a Forum post, t-v2-deploy-accepted-never-served).
           (f"{SUITE}/storm.rs", "start_set_up_with_its_own_before_the_faults")}
# Where the held start's two ends may be named (decision 207): the storm's start only from the suite's entry, and the
# faults begun only in the storm, right after its setup, and in the written schedules' start, right after theirs; and
# that start only by the schedules a review has let take it, the cut-off schedules' first, each a row here.
HELD_ENDS = {"start_for_the_storm": {(f"{SUITE}/mod.rs", "a_storm")},
             "begin_faults": {(f"{SUITE}/storm.rs", "storm"), (f"{SUITE}/storm.rs", "start_set_up_before_the_faults"),
                              (f"{SUITE}/storm.rs", "start_upgraded"), (f"{SUITE}/storm.rs", "start_under_small_caps"),
                              (f"{SUITE}/storm.rs", "start_set_up_with_its_own_before_the_faults")},
             # The upgrade scenario's (W-ir17-upgrade-red, Sesh and Rita, hub chat, 22 November).
             "start_upgraded": {("scenarios/upgrade/mod.rs",
                                 "a_cluster_upgraded_from_the_release_before_serves_its_apps"),
                                # A timer armed on log schema 6 fires once upgraded (S-WORK-03, task
                                # t-v2-b6-roles-from-records, Rita's yes to the timers audit's preload fix, Forum
                                # a Forum post, 1 December).
                                ("scenarios/armed_timer_upgrade/mod.rs", "an_armed_timer_survives_an_upgrade"),
                                # Rows of log schema 6 (schema 5 held whole under t-v2-schema5-load-checkpoints-at-1)
                                # upgraded to 7, each follow-on judged by its cause's standing (S-POLICY-09, task
                                # t-v2-b6-roles-from-records, the lead's ruling F1, a Forum post,
                                # 1 December).
                                ("scenarios/upgrade_standing/mod.rs", "upgraded_from")},
             # Every written schedule's, task t-v2-dst-setup-first (Sesh and Rita, hub chat, 21 November: every
             # schedule sets up before its faults; the install path under faults is the installs storm's).
             "start_set_up_before_the_faults": {(f"{SUITE}/grants_cut_off.rs", "scheduled"),
                                                (f"{SUITE}/grants_wait.rs", "run_of"),
                                                (f"{SUITE}/schedules.rs", "a_commit_after_its_new_holders_clock_steps_back"),
                                                (f"{SUITE}/schedules.rs", "a_fire_on_the_rows_a_new_holder_inherited"),
                                                (f"{SUITE}/schedules.rs", "a_wait_settled_before_its_timer"),
                                                (f"{SUITE}/schedules.rs", "scheduled_on_lives"),
                                                (f"{SUITE}/schedules.rs", "scheduled"),
                                                ("scenarios/authorize_turns/mod.rs", "an_authorize_asks_a_record_once"),
                                                # An authorize whose record's actor was never heard (S-READ-02, task
                                                # t-v2-authorize-200-with-nothing-decided, 1 December).
                                                # Reviewed: run/reviews/v2-authorize-503-7e3796e29c.md (decision 165).
                                                ("scenarios/authorize_turns/undecided.rs",
                                                 "an_authorize_that_decided_nothing_is_unavailable"),
                                                # A refused caller's bad input, whose app is installed before the faults (S-POLICY-06,
                                                # task t-v2-offered-moves, 1 December).
                                                ("scenarios/bad_input/mod.rs",
                                                 "a_refused_caller_s_bad_input_says_no_position"),
                                                # A policy that reads input refused at admission, its suite's apps
                                                # installed before the faults (S-AUTH-05, task
                                                # t-v2-admission-refuses-policy-input, 1 December).
                                                ("scenarios/policy_input/mod.rs",
                                                 "a_policy_that_reads_input_is_refused_at_admission"),
                                                # A V1 app's people, its app installed before the faults (S-EVOLVE-05,
                                                # task t-v2-subject-inputs, 1 December).
                                                ("scenarios/migrate/people.rs", "a_v1_apps_people_come_in_by_subject"),
                                                # The same cards' retries by subject (S-COMMIT-03, task
                                                # t-v2-retry-receipt-across-nodes, 1 December).
                                                ("scenarios/migrate/retried.rs",
                                                 "a_retry_naming_a_person_by_subject_gets_its_first_receipt"),
                                                # The same cards' description, read under the faults (S-READ-03,
                                                # task t-v2-openapi-user-format, 1 December).
                                                ("scenarios/migrate/described_people.rs",
                                                 "a_person_field_is_described_as_a_user"),
                                                # An older life's late write, whose app is installed before the faults
                                                # (S-EVOLVE-03, task t-v2-evolve-never-scans-actors, 1 December).
                                                ("scenarios/status/older_life_late_write.rs", "ending"),
                                                # The refused admission's (task t-v2-verdict-store, focus-temper-v2,
                                                # Forum a Forum post, 21 November).
                                                (f"{SUITE}/verdict_end.rs", "run_of"),
                                                # A start that fails on its bundle, asked under the faults (DST-FINDINGS
                                                # 281, task t-v2-hotpath).
                                                (f"{SUITE}/failed_starts.rs", "run_of"),
                                                # The V1 import's (S-EVOLVE-05, task t-v2-imported-times).
                                                ("scenarios/migrate/imports.rs",
                                                 "a_v1_record_comes_in_once_with_its_own_times"),
                                                # The pre-epoch import's (review rv-8de92c4e32, task
                                                # t-v2-imported-times-review).
                                                ("scenarios/migrate/before_the_epoch.rs",
                                                 "a_v1_record_from_before_the_epoch_comes_in_and_is_overdue_at_once"),
                                                # A held app's imports, its cards installed before the faults
                                                # (S-WORK-03, task t-v2-unserved-app-holds-timers).
                                                ("scenarios/migrate/held.rs",
                                                 "an_app_held_fires_no_timer_until_it_is_served"),
                                                # A held app's member moves, its pager installed before the faults
                                                # (S-WORK-03, task t-v2-held-app-originates-nothing).
                                                ("scenarios/migrate/originates.rs",
                                                 "a_held_app_originates_nothing_until_served"),
                                                # A held app's run under way, paused until it is served, the same pager
                                                # (S-WORK-03, task t-v2-held-app-originates-nothing).
                                                ("scenarios/migrate/originates.rs",
                                                 "a_held_apps_run_under_way_waits_until_served"),
                                                # The simulation's (S-READ-10, task t-v2-sim-anywhere, Rita via hub
                                                # 26 Nov 3:34 PM ET: sim-anywhere in full): its two apps are installed
                                                # before the faults, as its subject is forecasting, not installing.
                                                ("scenarios/simulate/mod.rs", "a_forecast_is_what_the_moves_then_do"),
                                                # The lists unit's three, as review rv-3be0f6e3 asked (21 November).
                                                ("scenarios/lists/mod.rs", "lists_match_single_reads"),
                                                ("scenarios/lists/waits.rs", "a_wait_answers_the_move_it_waits_for"),
                                                ("scenarios/lists/converges.rs",
                                                 "a_list_catches_up_with_no_move_left"),
                                                ("scenarios/lists/restarts.rs",
                                                 "a_pass_after_a_restart_asks_only_what_moved"),
                                                # A pass over records put out idle (task
                                                # t-v2-index-behind-on-every-actor, 30 November;
                                                # focus-temper-v2, a Forum post).
                                                ("scenarios/lists/idle.rs",
                                                 "a_pass_leaves_an_idle_actor_it_caught_up"),
                                                ("scenarios/lists/checkpoints.rs",
                                                 "an_index_checkpoints_its_places_too"),
                                                ("scenarios/lists/checkpointed_reads.rs",
                                                 "a_read_past_its_checkpoint_is_judged"),
                                                ("scenarios/lists/after_reads.rs",
                                                 "a_list_after_reads_lists_what_is_stored"),
                                                ("scenarios/lists/trims.rs",
                                                 "an_index_keeps_no_log_before_its_checkpoint"),
                                                ("scenarios/lists/passes.rs", "a_node_says_its_index_passes"),
                                                # Large field values TOASTed out-of-line in index actors and hydrated
                                                # on demand (S-READ-01, S-READ-02, S-READ-04, task t-v2-index-toast-r2b).
                                                ("scenarios/lists/toast.rs",
                                                 "large_index_values_toast_and_hydrate_honestly"),
                                                # A new field's start on a list (task
                                                # t-v2-index-copies-default-at-read, focus-temper-v2, a Forum post).
                                                ("scenarios/lists/new_fields.rs",
                                                 "a_list_shows_a_new_fields_start_on_an_untouched_record"),
                                                # The grants' window kept by a node that is asked (W-hotpath, 21 November).
                                                ("scenarios/hotpath/mod.rs", "grants_kept_current_while_asked"),
                                                # The status wait's (task t-v2-dst-liveness, decision 221, focus-temper-v2,
                                                # Forum a Forum post, 21 November).
                                                ("scenarios/status/mod.rs", "a_status_wait_hears_its_apps_adoption"),
                                                # A deploy adopted while a restarted node settles its older life (task
                                                # t-v2-adopt-settle, a production node's deploy at 40, 27 November).
                                                ("scenarios/status/older_life.rs",
                                                 "a_node_adopts_a_deploy_while_it_settles_an_older_life"),
                                                # A deploy and a write during a restarted node's fence (task
                                                # t-v2-evolve-never-scans-actors, Rita's 1 s bar, cue a Forum post).
                                                ("scenarios/status/older_life.rs",
                                                 "a_deploy_during_the_fence_takes_a_write_before_its_answer"),
                                                ("scenarios/status/older_life.rs",
                                                 "a_deploy_during_the_fence_takes_a_write_within_a_second"),
                                                # A status list answered while a fresh life takes up its actors
                                                # (task t-v2-status-stall-fresh-life, v2-kernel, 1 December).
                                                ("scenarios/status/fresh_life.rs",
                                                 "a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors"),
                                                # A write answered while a restarted node's other apps wait for
                                                # their pointers (task t-v2-writes-dead-after-restart, 1 December).
                                                ("scenarios/status/waking_apps.rs",
                                                 "a_write_is_answered_while_other_apps_wait_for_their_pointers"),
                                                # A proposal's pinned ref, whose setup asked the install path under its
                                                # faults until then (W-axia, DST-FINDINGS 244, 21 November).
                                                ("scenarios/lists/sources.rs", "a_pinned_ref_names_one_commit"),
                                                # An evolved app's module answering on a running node (task
                                                # t-v2-evolve-free, focus-temper-v2, Forum a Forum post, 27 November).
                                                ("scenarios/lists/evolved_module.rs",
                                                 "an_evolved_apps_module_answers_on_a_running_node"),
                                                # A new record on a node left behind on an earlier deploy (DST
                                                # findings 296, focus-temper-v2, Forum a Forum post, 27 November).
                                                ("scenarios/lists/evolved_module.rs",
                                                 "a_new_record_goes_under_the_deploy_its_node_has_not_read"),
                                                # A record the version before wrote taking the converter its Quint
                                                # declares (DST-FINDINGS 196, task t-v2-index-copies-converted-fields).
                                                ("scenarios/converters/mod.rs",
                                                 "a_record_the_version_before_wrote_takes_its_quint_converter"),
                                                # A list of records no commit has converted yet,
                                                # shown as their converter maps them (task
                                                # t-v2-index-copies-converted-fields, step 2, 1 December).
                                                ("scenarios/converters/mod.rs",
                                                 "a_list_shows_a_record_as_its_converter_maps_it"),
                                                # A file read back as it went in, its uploads under the faults (task
                                                # t-v2-value-splice, focus-temper-v2, Forum a Forum post, 23 November).
                                                ("scenarios/files/upload.rs", "a_file_reads_back_as_it_went_in"),
                                                # A file read only by whom its app lets, a guard of the
                                                # read authorizer (task t-v2-blob-bytes, focus's yes via v2-kernel, Forum
                                                # a Forum post, 29 November).
                                                ("scenarios/files/unpermitted.rs",
                                                 "a_file_is_read_only_by_whom_its_app_lets"),
                                                # A file brought in keeps its times and bytes by one move (task
                                                # t-v2-blobs U1, focus-temper-v2's ruling Q1, a Forum post,
                                                # 2 December).
                                                ("scenarios/files/imported.rs",
                                                 "a_file_brought_in_keeps_its_times_and_bytes_by_one_move"),
                                                # An unnamed upload skips Sources::Imported moves (task
                                                # t-v2-unnamed-upload-skips-imported, v2-kernel's ruling, Forum
                                                # a Forum post, 2 December).
                                                ("scenarios/files/unnamed_upload.rs",
                                                 "an_unnamed_upload_skips_import"),
                                                # A record's node lists its files once (finding 286 P1(d),
                                                # focus-temper-v2, Forum a Forum post, 23 November).
                                                ("scenarios/hotpath/listings.rs",
                                                 "a_record_is_listed_once_by_its_node"),
                                                # The hook verifier's three, delivered under the faults (task t-v2-hooks,
                                                # focus-temper-v2, Forum a Forum post; Rita, standing in for
                                                # Sesh, hub chat, 24 November 18:35 ET).
                                                ("scenarios/hooks/deliveries.rs", "judged"),
                                                # A delivery's left-out optional part is None (task hook-optional,
                                                # focus-temper-v2, Forum a Forum post; Rita's ruling of 26
                                                # November 14:37 ET; Approved: Rita via hub 26 Nov 11:20 PM ET
                                                # overnight mandate, Forum a Forum post).
                                                ("scenarios/hooks/optional.rs", "an_absent_optional_part_is_none"),
                                                # An app's description names its key doors' vault handles (task
                                                # t-v2-openapi-vault-handles, focus-temper-v2, hub ask
                                                # a Forum post, 1 December).
                                                ("scenarios/hooks/vault.rs", "an_apps_description_names_its_vault_handles"),
                                                # Inbound verifying middleware (Stripe, Svix multi-key rotation, sealed-boundary probes,
                                                # decision 224, task t-v2-door-middleware, focus-temper-v2 DESIGN GO a Forum post).
                                                ("scenarios/hooks/middleware.rs", "with_webhooks"),
                                                # An agent's kinds as its binding lists them now (task
                                                # t-v2-set-agent-kinds, focus-temper-v2, Forum a Forum post,
                                                # 24 November).
                                                ("scenarios/issuers/mod.rs", "agent_kinds_follow_the_binding"),
                                                # A binding's keys as the platform last named them (task
                                                # t-v2-run-tokens, focus-temper-v2, Forum a Forum post; Rita,
                                                # standing in for Sesh, hub chat, 25 November 01:28 ET).
                                                ("scenarios/keys/mod.rs", "keys_follow_the_binding"),
                                                # An agent moves only by the roles it was hired for (task
                                                # t-v2-credential-caps-agent-moves, focus-temper-v2, Forum
                                                # a Forum post, 1 December).
                                                ("scenarios/agent_cap/mod.rs", "an_agent_moves_only_by_the_roles_it_was_hired_for"),
                                                # A capped agent's follow-on grant refused where it lands, the
                                                # founders installed before the faults (S-AUTH-08, the F1 review's
                                                # finding 1, a Forum post, 2 December).
                                                ("scenarios/cap_follow_on/mod.rs", "a_capped_agents_follow_on_gives_no_grant"),
                                                # A pass under a pair bound to one app acts only in that app (task
                                                # t-v2-run-pass-one-app, focus-temper-v2; Rita's yes, 26 November
                                                # 00:42Z via the hub).
                                                ("scenarios/app_scope/mod.rs", "a_pass_acts_only_in_its_app"),
                                                # A role a record gives follows that record (S-WORK-09, S-POLICY-04,
                                                # task t-v2-b6-roles-from-records, focus-temper-v2, Forum
                                                # a Forum post, 1 December).
                                                ("scenarios/roles_from_records/mod.rs", "a_role_follows_its_record"),
                                                # Its crash before a grant's delivery, the founders installed before the
                                                # faults (S-WORK-09, condition (a), a Forum post).
                                                ("scenarios/roles_crash/mod.rs",
                                                 "a_give_survives_a_crash_before_its_delivery"),
                                                # A bound pass's record gives no role it can't give directly, the
                                                # founders installed before the faults (S-POLICY-09, F1, Forum
                                                # a Forum post).
                                                ("scenarios/roles_bound_pass/mod.rs",
                                                 "a_bound_pass_gives_no_role_by_a_record"),
                                                # A grant its cause may not give, refused where it lands, and a record's
                                                # grants in flight at once ending in their order, the founders installed
                                                # before the faults (the B6 review's findings 2 and 3, task
                                                # t-v2-b6-roles-from-records, 1 December).
                                                ("scenarios/roles_refused/mod.rs",
                                                 "a_grant_its_cause_may_not_give_is_refused"),
                                                ("scenarios/roles_in_order/mod.rs",
                                                 "a_records_grants_end_in_their_order"),
                                                # Each committed move told once as a typed view (S-DOOR-09, task
                                                # t-v2-typed-telemetry, Rita's approval of typed telemetry, 24 November).
                                                ("scenarios/telemetry/mod.rs", "moves_are_told_once_as_typed_views"),
                                                # One chain of work told as one trace, every span reachable from its
                                                # root (S-OBSERVE-04; Rita via hub 26 Nov 9:41 PM ET).
                                                ("scenarios/one_trace/mod.rs", "a_chain_is_one_trace"),
                                                # A wake listed and told once (S-CLUSTER-02, B-06, task
                                                # t-v2-observability, focus-temper-v2, Forum a Forum post,
                                                # 27 November).
                                                ("scenarios/wake_once/lists_once.rs", "a_wake_lists_and_claims_once"),
                                                # A wake waited on by reads at once, told once (S-OBSERVE-04, task
                                                # t-v2-observability, Forum a Forum post, 28 November).
                                                ("scenarios/wake_once/told_once.rs", "a_wake_is_told_once"),
                                                # A search across a record's text fields (task
                                                # t-v2-search-across-fields, 24 November).
                                                ("scenarios/lists/searches.rs", "a_word_is_found_in_any_text_field"),
                                                # A list's total counts what single reads return, its shelves set up
                                                # before the faults as new_fields.rs's are (task
                                                # t-v2-list-decides-per-record, a9e1d96d9; task
                                                # t-v2-check60-red-after-e16c57850, 2 December).
                                                ("scenarios/lists/totals.rs",
                                                 "a_total_counts_what_single_reads_return"),
                                                # A list and its $count honor x-temper-min-position per actor
                                                # (S-LOG-03, focus-temper-v2, a Forum post, 2 December).
                                                ("scenarios/lists/min_position.rs",
                                                 "a_list_waits_for_its_min_positions"),
                                                # A search of every field reads only text fields (task
                                                # t-v2-search-across-fields, 25 November).
                                                ("scenarios/lists/text_only.rs",
                                                 "a_search_of_every_field_reads_only_text_fields"),
                                                # An actor's log bounded by bytes as well as entries, its jots
                                                # installed before the faults as its subject is the log, not installing
                                                # (task t-v2-actor-db-cap, DST-FINDINGS 255, 27 November).
                                                ("scenarios/lists/heavy.rs", "an_index_checkpoints_by_bytes_too"),
                                                ("scenarios/lists/record_logs.rs",
                                                 "an_actor_s_log_stays_within_its_checkpoints"),
                                                # The feed-in-parts scenario's (S-LOG-03, task t-v2-feed-in-parts,
                                                # focus-temper-v2, Forum a Forum post).
                                                ("scenarios/lists/in_parts.rs", "started")},
             # The small-cap profile's schedules (t-v2-dst-small-caps, Rita's directive via hub a Forum post;
             # t-v2-blob-upload-streams, S-READ-08, focus-temper-v2 ruling on decision 207, 2 December: exercises
             # multi-chunk streaming past REQUEST_BODY under Caps::Small without touching temper-sim).
             "start_under_small_caps": {
                 ("scenarios/lists/small_caps.rs", "every_cap_holds_under_small_caps"),
                 ("scenarios/files/stream.rs", "a_large_file_streams_past_request_body"),
             },
             # A new version taking writes within 1 s of Committed while its node's store is slow (task
             # t-v2-deploy-accepted-never-served, a production node's deploys answered and never served, 1 December): its subject
             # is the deploys, so its person's app and the counters the deploys are to find are set up with the faults
             # held, and every deploy it measures runs under them (focus's ruling on decision 207).
             "start_set_up_with_its_own_before_the_faults": {
                 ("scenarios/status/slow_reads.rs",
                  "a_new_version_takes_writes_within_a_second_while_its_store_is_slow")},
             # The install path's mark (`temper_sim::HeldPass`), made only where the install path sends its requests,
             # and where a written schedule's own setup sends its moves before its faults begin.
             "of_the_install_path": {(f"{SUITE}/storm.rs", "install"), (f"{SUITE}/storm.rs", "a_held_setup_move")}}
# What the written schedules' start names, each once and in this order: the held start, the setup, and then the faults'
# begin, so the run it hands back is under its faults and no step of a schedule's own comes before them (decision 207).
HELD_ORDER = {(f"{SUITE}/storm.rs", "start_set_up_before_the_faults"):
              ["start_with_faults_held", "set_up_before_the_faults", "begin_faults"],
              (f"{SUITE}/storm.rs", "start_upgraded"): ["start_with_faults_held", "begin_faults"],
              (f"{SUITE}/storm.rs", "start_under_small_caps"):
              ["start_with_faults_held", "set_up_before_the_faults", "begin_faults"],
              (f"{SUITE}/storm.rs", "start_set_up_with_its_own_before_the_faults"):
              ["start_with_faults_held", "set_up_before_the_faults", "begin_faults"]}
# The simulator's held start and its begin, whose bodies `numbers` pins as it pins the waits', so a change that keeps the
# faults held past `begin_faults`, or holds fewer of them, needs a row.
HELD_BODIES = {"start_with_faults_held", "begin_faults", "faults_held", "with_held_pass", "refuse_while_held",
               "of_the_install_path", "held_without_a_pass"}
# The storm's setup, which the begin of its faults must follow at once.
HELD_SETUP = "set_up_before_the_faults"
# What the storm runs before its faults begin (decision 207) is held at run time: while the run's faults are held, the
# fronts fail the run on any caller not marked as the install path's (front.rs `Front::drive`), and a node takes no ask
# but under that mark (`Sim::refuse_while_held`, first in `Sim::call` and `Sim::send`); the mark is the simulator's
# `HeldPass`, whose making the guard holds to the storm's `install` (HELD_ENDS, `held_pass_rules`). This walk is a quick
# first line before that, and no more: from the
# storm's start, which takes the first pass over the install path (`starting`, `found`), its setup, and what `storm`
# and the written schedules' held start name before their `begin_faults` (HELD_BEGINS), it follows the names of storm.rs's functions and item-level const and static items, to a
# fixed point, and each function it reaches must be one of BEFORE_ALLOWED (a name stands for every storm.rs function of
# that name, so a few more are listed: `at_the_end`, `move_of`, `start`, `status_after`). It holds functions, not what
# they send: `a_caller` and the `at_ingress` chain send the install path's requests and the mix's moves and grants alike,
# so it can't tell one from the other; and it reads storm.rs only, so a call out of it by a path it does not know (a
# `Self::` or another type's path, a receiver other than `self`, a `use ... as`, an imported const) is not seen.
HELD_BEFORE = {"start_for_the_storm", HELD_SETUP}
# Where the faults begin, before which what each names is walked: the storm, and the written schedules' held start.
HELD_BEGINS = ("storm", "start_set_up_before_the_faults", "start_under_small_caps",
               "start_set_up_with_its_own_before_the_faults")
BEFORE_ALLOWED = {
    # The start, its first pass over the install path, and the setup.
    "start_for_the_storm", "starting", "start", "found", HELD_SETUP, "pending_install", "install_next", "install",
    "made_by", "what_it_is", "app_at", "place_of", "front_of", "person_of", "a_key", "a_kernel_commit", "a_value",
    "signed", "kind", "of",
    # A request at a node's front, by its tries under its key, and what its answers say.
    "at_ingress", "at_ingress_as", "at_ingress_refused_only_as", "at_the_front_by", "a_caller", "the_callers", "heard",
    "ended", "position_told", "a_moment", "actors", "move_of", "status_after",
    # The scheduler's own steps, what is in flight to its end, and the judges' looks, the judge's hearing of each event
    # among them (`Judge::ran`, which reads what is open and what stopped before its key).
    "steps", "drive", "until_over", "unawaited", "drain", "snapshot", "report", "at_the_end", "failed", "ran", "open",
    "stopped_before_its_key",
    # What the storm's tenants install, read of its own data (the reshape's `Storm::installs` and `Storm::installed`).
    "installs", "installed",
    # The start a cluster the release before left takes, its setup what that release made (W-ir17-upgrade-red).
    "starting_from", "made_as_before",
}
# The other suite modules' functions and items the reach may name by their path: the fixtures and the front's reading of
# answers, the judges' list and its looks, the callers' draws, and the key handle the vault keeps. Any other named so,
# `module::f` or `super::module::f`, is refused, as is a bare or `self.` call of a function only another suite file
# defines and storm.rs binds by no `let`.
BEFORE_PATHS = {
    "apps::a_new_store", "apps::admit", "apps::beside", "apps::counter", "apps::journal_as", "apps::keyed", "apps::ledger",
    "apps::modules_named", "apps::pager", "apps::relay", "apps::stored", "apps::teller", "apps::waits",
    "audit::after_the_quiet_phase",
    "callers_across::Draws::of", "inv_keys::KEY_HANDLE", "inv_keys::KEYED_HOST", "invariant::control_of",
    "invariant::holding_on", "front::cluster_root", "front::done",
    "front::moved_by", "front::number", "front::request", "front::said", "front::unavailable", "front::under_way",
    "invariant::DecodedLogs::default", "invariant::Controls::default", "invariant::every", "invariant::said_of",
}
WAIT_CALLS = {"drive": "drive", "pass": "pass", "pass_where": "pass-where", "pass_at_the_stores_pace": "pass-at-pace"}
# In the suite the kit's drive is a wait too (the old folders' calls of it are not counted, as on main).
SUITE_WAIT_CALLS = {**WAIT_CALLS, "drive_holding": "drive-holding"}
# What leaves a suite run's faults off, besides the calls and lists above (the suite counts these too).
PHASE_KINDS = {"quiet", "faults-end", "end-seeded-faults", "no-faults", "kinds-picked", "fault-option"}
# The run options that can thin a run's faults or turn them off. Under the suite any touch of one is a phase site: a field
# written by name or by shorthand, read, set, set by `op=`, or called on (`.rates.push(..)`), and any call that names one
# (`mem::take(&mut o.faults)`). A storm that keeps the simulator's own faults writes none (`..Options::default()`).
FAULT_FIELDS = {"faults", "rates", "plant", "plant_illegal_steps", "work_between_faults", "cut_shapes",
                "bucket_cuts_take_a_minority"}


def fail(message):
    print(f"dst guards: {message}")
    sys.exit(2)


class Disk:
    """The tree as it stands."""

    def __init__(self, root):
        self.root = root

    def files(self, directory, suffix):
        found = []
        for base, dirs, names in os.walk(os.path.join(self.root, directory)):
            dirs[:] = sorted(d for d in dirs if d not in ("target", "tests", "benches", "examples", ".git"))
            found += [os.path.relpath(os.path.join(base, n), self.root) for n in sorted(names) if n.endswith(suffix)]
        return found

    def dirs(self, directory):
        path = os.path.join(self.root, directory)
        return sorted(n for n in os.listdir(path) if os.path.isdir(os.path.join(path, n)))

    def read(self, path):
        try:
            with open(os.path.join(self.root, path), encoding="utf-8") as f:
                return f.read()
        except OSError as e:
            fail(f"{path}: {e}")


# The public history rewrote commit IDs. 2578670b5 identifies this commit as
# the same baseline and all three original lists regenerate identically there.
PUBLIC_BASE = "55fc25fd0808a82b4bd4e0842c3bd902c85c3c6a"


class AtBase:
    """The tree at BASE, read from git, so a list can be held to what was found there."""

    def __init__(self, root):
        self.root = root
        self.revision = BASE
        if subprocess.run(["git", "-C", root, "cat-file", "-e", BASE], capture_output=True).returncode:
            self.revision = PUBLIC_BASE
        listed = subprocess.run(["git", "-C", root, "ls-tree", "-r", "--name-only", self.revision], capture_output=True, text=True)
        if listed.returncode != 0:
            fail(f"git can't read {BASE[:9]}, which the lists are held to: {listed.stderr.strip()}")
        self.paths = listed.stdout.splitlines()
        self.cache = {}

    def files(self, directory, suffix):
        skip = ("/target/", "/tests/", "/benches/", "/examples/")
        prefix = directory.rstrip("/") + "/"
        return sorted(p for p in self.paths if p.startswith(prefix) and p.endswith(suffix)
                      and not any(s in "/" + p[len(prefix):] for s in skip))

    def dirs(self, directory):
        prefix = directory.rstrip("/") + "/"
        return sorted({p[len(prefix):].split("/")[0] for p in self.paths if p.startswith(prefix) and "/" in p[len(prefix):]})

    def files_at_base(self):
        return set(self.paths)

    def read(self, path):
        if not self.cache:
            wanted = [p for p in self.paths if p.endswith((".rs", ".toml")) and p.startswith(("crates/", "vendor/temperd/crates/", "scenarios/"))]
            batch = subprocess.run(["git", "-C", self.root, "cat-file", "--batch"], input="".join(f"{self.revision}:{p}\n" for p in wanted).encode(), capture_output=True)
            if batch.returncode != 0:
                fail(f"git can't read the files of {BASE[:9]}")
            data, at = batch.stdout, 0
            for p in wanted:
                header_end = data.index(b"\n", at)
                size = int(data[at:header_end].split()[2])
                self.cache[p] = data[header_end + 1 : header_end + 1 + size].decode("utf-8", "replace")
                at = header_end + 1 + size + 1
        if path not in self.cache:
            fail(f"{path} is not in {BASE[:9]}")
        return self.cache[path]


TOKEN = re.compile(
    r"""(?P<ws>\s+)
    |(?P<line>//[^\n]*)
    |(?P<raw>b?r(?P<hashes>\#*)")
    |(?P<str>b?"(?:\\.|[^"\\])*")
    |(?P<char>b?'(?:\\.|[^'\\])')
    |(?P<life>'[A-Za-z_][A-Za-z0-9_]*)
    |(?P<num>0x[0-9a-fA-F_]+(?:[iu]\d+|usize|isize)?|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?(?:[A-Za-z_][A-Za-z0-9_]*)?)
    |(?P<id>r\#[A-Za-z_][A-Za-z0-9_]*|[A-Za-z_][A-Za-z0-9_]*)
    |(?P<path>::)
    |(?P<punct>.)""",
    re.X | re.S,
)


def tokens_of(text):
    """(kind, text, line) for each token; comments and whitespace dropped, strings and chars as literals."""
    out = []
    i, line = 0, 1
    while i < len(text):
        if text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < len(text) and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            line += text.count("\n", i, j)
            i = j
            continue
        m = TOKEN.match(text, i)
        if not m:
            fail(f"no token at {i}")
        kind = m.lastgroup
        if kind == "hashes":
            kind = "raw"
        end = m.end()
        if kind == "raw":
            close = '"' + m.group("hashes")
            found = text.find(close, m.end())
            if found < 0:
                fail("a raw string with no end")
            end = found + len(close)
            out.append(("lit", text[i:end], line))
        elif kind in ("str", "char"):
            out.append(("lit", m.group(), line))
        elif kind in ("num", "id"):
            out.append((kind, m.group(), line))
        elif kind in ("path", "punct", "life"):
            out.append(("p", m.group(), line))
        line += text.count("\n", i, end)
        i = end
    return out


def match_close(toks, at, open_="{", close="}"):
    depth = 0
    for j in range(at, len(toks)):
        if toks[j][1] == open_:
            depth += 1
        elif toks[j][1] == close:
            depth -= 1
            if depth == 0:
                return j
    return len(toks) - 1


def use_tree(toks, i, prefix, names):
    path = list(prefix)
    while i < len(toks):
        kind, t = toks[i][0], toks[i][1]
        if t == "{":
            end = match_close(toks, i)
            j = i + 1
            while j < end:
                j = use_tree(toks, j, path, names)
                if j < end and toks[j][1] == ",":
                    j += 1
            return end + 1
        if t == "*":
            return i + 1
        if kind == "id":
            path.append(t)
            if i + 1 < len(toks) and toks[i + 1][1] == "::":
                i += 2
                continue
            alias = t
            if i + 2 < len(toks) and toks[i + 1][1] == "as":
                alias = toks[i + 2][1]
                i += 2
            if alias != "self":
                names[alias] = "::".join(path)
            elif len(path) > 1:
                names[path[-2]] = "::".join(path[:-1])
            return i + 1
        return i + 1
    return i


def uses_of(toks):
    names = {}
    for i, tok in enumerate(toks):
        if tok[1] == "use" and (i == 0 or toks[i - 1][1] in (";", "}", "{", "]", "pub", ")")):
            use_tree(toks, i + 1, [], names)
    return names


def crate_of(path):
    parts = path.split("/")
    if parts[0] == "crates":
        return parts[1].replace("-", "_")
    if parts[:3] == ["vendor", "temperd", "crates"]:
        return "temperd_" + parts[3].replace("-", "_")
    return None


def module_path(path):
    inside = path.split("/src/", 1)[1][: -len(".rs")].split("/")
    if inside[-1] in ("lib", "main", "mod"):
        inside = inside[:-1]
    if inside and inside[0] == "bin":
        inside = []
    return inside


def production_files(tree):
    files = []
    for name in tree.dirs("crates"):
        if name not in NOT_PRODUCTION:
            files += tree.files(f"crates/{name}/src", ".rs")
    for name in tree.dirs(VENDOR):
        if name not in VENDOR_NOT_PRODUCTION:
            files += tree.files(f"{VENDOR}/{name}/src", ".rs")
    return files


def integer_value(toks):
    text = ""
    for kind, t, _ in toks:
        if kind == "num":
            digits = re.sub(r"(u|i)(8|16|32|64|128|size)$", "", t.replace("_", ""))
            if not re.fullmatch(r"\d+|0x[0-9a-fA-F]+", digits):
                return None
            text += str(int(digits, 0))
        elif t in ("*", "+", "-", "(", ")"):
            text += t
        else:
            return None
    if not text or not re.fullmatch(r"[\d*+\-()]+", text):
        return None
    try:
        return eval(text, {"__builtins__": {}}, {})  # digits and + - * ( ) only, as checked above
    except (SyntaxError, ZeroDivisionError):
        return None


def item_end(toks, at):
    """The index of the `;` that ends the item starting at `at`, past any brackets."""
    depth = 0
    for j in range(at, len(toks)):
        t = toks[j][1]
        if t in "([{":
            depth += 1
        elif t in ")]}":
            depth -= 1
        elif t == ";" and depth == 0:
            return j
    return len(toks) - 1


def value_start(toks, at):
    """Where a const's or static's `=` is, its type read from `at`, or None for a const generic or a declaration."""
    depth = 0
    for j in range(at, len(toks)):
        t = toks[j][1]
        if t in "([<":
            depth += 1
        elif t in ")]>":
            if depth == 0:
                return None
            depth -= 1
        elif depth == 0 and t == "=":
            return j
        elif depth == 0 and t in (";", ",", "{"):
            return None
    return None


def constants_of(toks):
    """(name, integer value) of each `const NAME: <integer type> = <integer expression>;`."""
    found = []
    for i in range(len(toks) - 4):
        if toks[i][1] == "const" and toks[i + 1][0] == "id" and toks[i + 2][1] == ":" and toks[i + 3][1] in INTEGER_TYPES and toks[i + 4][1] == "=":
            value = integer_value(toks[i + 5 : item_end(toks, i)])
            if value is not None:
                found.append((toks[i + 1][1], value))
    return found


def functions_of(toks):
    """(name, body shape, size, first token, last token) of each function with a body."""
    found = []
    i = 0
    while i < len(toks):
        if toks[i][1] == "fn" and i + 1 < len(toks) and toks[i + 1][0] == "id":
            name = toks[i + 1][1]
            j, depth = i + 2, 0
            while j < len(toks):
                t = toks[j][1]
                if t in "([<":
                    depth += 1
                elif t in ")]>":
                    depth -= 1
                elif t in (";", "{") and depth <= 0:
                    break
                j += 1
            if j < len(toks) and toks[j][1] == "{":
                end = match_close(toks, j)
                shape = [t if (k == "id" and t in KEYWORDS) else ("I" if k == "id" else ("L" if k in ("num", "lit") else t))
                         for k, t, _ in toks[j : end + 1]]
                found.append((name, " ".join(shape), len(shape), j, end))
            i = j
        i += 1
    return found


def enclosing(functions, at):
    """The innermost function whose body holds this token, or `-` for none."""
    best = None
    for name, _, _, first, last in functions:
        if first <= at <= last and (best is None or first >= best[1]):
            best = (name, first)
    return best[0] if best else "-"


def traits_defined(tree, files):
    defined = {}
    for path in files:
        toks = tokens_of(tree.read(path))
        prefix = [crate_of(path)] + module_path(path)
        for i in range(len(toks) - 1):
            if toks[i][1] == "trait" and toks[i + 1][0] == "id" and (i == 0 or toks[i - 1][1] != "impl"):
                defined.setdefault(toks[i + 1][1], set()).add("::".join(prefix + [toks[i + 1][1]]))
    return defined


def impls_of(toks, uses):
    found = []
    for i, tok in enumerate(toks):
        if tok[1] != "impl":
            continue
        j = i + 1
        generic = False
        if j < len(toks) and toks[j][1] == "<":
            close = match_close(toks, j, "<", ">")
            generic = any(kind == "id" for kind, _, _ in toks[j + 1 : close])
            j = close + 1
        start, depth = j, 0
        while j < len(toks):
            t = toks[j][1]
            if t == "<":
                depth += 1
            elif t == ">":
                depth -= 1
            elif depth == 0 and t in ("for", "{", "where", ";"):
                break
            j += 1
        if j >= len(toks) or toks[j][1] != "for":
            continue
        written = [t for _, t, _ in toks[start:j]]
        if "<" in written:
            written = written[: written.index("<")]
        written = "".join(written)
        k, ty = j + 1, []
        while k < len(toks) and toks[k][1] not in ("{", "where"):
            ty.append(toks[k][1])
            k += 1
        first = written.split("::")[0]
        resolved = uses[first] + written[len(first):] if first in uses else (written if "::" in written else None)
        found.append((written, resolved, "".join(ty), generic))
    return found


def copies(tree):
    """What `copies` finds: one line per copy."""
    sim_files = tree.files(SIM, ".rs") + scenario_files(tree)
    prod_files = production_files(tree)
    read_what_it_must(tree, sim_files, SIM_FILES_NAMED + SCENARIO_FILES_NAMED, "simulator and scenario", (SIM,) + SCENARIO_CODE)
    if len(prod_files) < 50:
        fail(f"read {len(prod_files)} production files, too few to judge by")
    found = set()
    production_crates = {n for n in tree.dirs("crates") if n not in NOT_PRODUCTION}
    production_crates |= {"temperd-" + n for n in tree.dirs(VENDOR) if n not in VENDOR_NOT_PRODUCTION}
    in_deps = False
    for line in tree.read("crates/temper-sim/Cargo.toml").splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_deps = stripped in ("[dependencies]", "[dev-dependencies]", "[build-dependencies]")
            table = re.fullmatch(r"\[(?:dev-|build-)?dependencies\.([A-Za-z0-9_-]+)\]", stripped)
            if table and table.group(1) not in production_crates and table.group(1) not in OTHER_DEPENDENCIES:
                found.add(f"dep {table.group(1)}")
            continue
        m = re.match(r"([A-Za-z0-9_-]+)\s*=", stripped)
        if in_deps and m and m.group(1) not in production_crates and m.group(1) not in OTHER_DEPENDENCIES:
            found.add(f"dep {m.group(1)}")
    defined = traits_defined(tree, prod_files)
    prod_consts, prod_bodies = {}, {}
    # The traits production itself implements for a type of its own, not over a type parameter: a second implementation
    # of one is a copy of what production does. A trait production implements only over a parameter (MoveTable,
    # MakesMachine) is how a caller names its app, and its impls are apps, not copies.
    implemented = set()
    for path in prod_files:
        toks = tokens_of(tree.read(path))
        implemented |= {written.split("::")[-1] for written, _, _, generic in impls_of(toks, {}) if not generic}
        for name, value in constants_of(toks):
            prod_consts.setdefault(name, []).append((value, path))
        for name, shape, size, _, _ in functions_of(toks):
            if size >= SHORTEST_COPY:
                prod_bodies.setdefault(shape, []).append((path, name))
    # Traits production implements only over a type parameter, for each side to hand over its own reads, which the
    # simulator may implement only as a seam: a node's facts are temper_host::pointers::FactsOf over NodeReads, and a
    # simulator that implemented NodeFacts itself would hold its own copy of the rules (A1-6), so both count as
    # production's here even though no production impl names a type of its own.
    implemented |= READ_OVER_A_PARAMETER
    own = set()
    for path in sim_files:
        toks = tokens_of(tree.read(path))
        own |= {toks[i + 1][1] for i in range(len(toks) - 1) if toks[i][1] == "trait" and toks[i + 1][0] == "id"}
    impls = 0
    for path in sim_files:
        toks = tokens_of(tree.read(path))
        for written, resolved, ty, _ in impls_of(toks, uses_of(toks)):
            impls += 1
            name = written.split("::")[-1]
            if name not in implemented:
                continue
            if resolved is None:
                if name not in defined or name in STD_TRAITS or name in own:
                    continue
                resolved = sorted(defined[name])[0]
            crate = resolved.split("::")[0]
            if path.startswith(SAMPLES) and crate == "temper_kernel":
                continue
            if crate.startswith(("temper_", "temperd_")) and crate not in ("temper_sim", "temperd_dst") and resolved not in SEAMS:
                found.add(f"impl {path} {resolved} for {ty}")
        for name, value in constants_of(toks):
            for pname, entries in prod_consts.items():
                if "_" in name and "_" in pname and (pname == name or name.endswith("_" + pname) or pname.endswith("_" + name)):
                    for pvalue, ppath in entries:
                        if pvalue == value:
                            found.add(f"const {path} {name} = {value} copies {ppath} {pname}")
        for name, shape, size, _, _ in functions_of(toks):
            if size >= SHORTEST_COPY and shape in prod_bodies:
                ppath, pname = sorted(prod_bodies[shape])[0]
                found.add(f"body {path} {name} copies {ppath} {pname}")
    if impls == 0:
        fail("found no impl of any trait in the simulator, so this reads nothing")
    return found


def read_what_it_must(tree, files, named, what, roots):
    """Stops unless the walk read the files it must: at BASE as many as it always held, and in the tree as it stands each
    file `named` lists and every `.rs` git tracks under `roots` that is on disk, outside the folders the walk skips."""
    if isinstance(tree, AtBase):
        if len(files) < FILES_AT_BASE:
            fail(f"read only {len(files)} {what} files at {BASE[:9]}")
        return
    missing = [name for name in named if name not in files]
    if missing:
        fail(f"read no {', '.join(missing)} among the {what} files, so it read nothing to judge by")
    listed = subprocess.run(["git", "-C", tree.root, "ls-files", "-z", "--", *roots], capture_output=True)
    if listed.returncode != 0:
        fail(f"git can't list the {what} files it tracks, so the walk can't be held to them")
    skipped = {"target", "tests", "benches", "examples", ".git"}
    tracked = [p for p in listed.stdout.decode("utf-8", "replace").split("\0") if p.endswith(".rs")
               and not skipped & set(p.split("/")[:-1]) and os.path.exists(os.path.join(tree.root, p))]
    unread = sorted(set(tracked) - set(files))
    if unread:
        fail(f"read {len(files)} {what} files, and git tracks {len(unread)} more it did not read, first {unread[0]}")


def scenario_files(tree):
    files = []
    for directory in SCENARIO_CODE:
        files += tree.files(directory, ".rs")
    read_what_it_must(tree, files, SCENARIO_FILES_NAMED, "scenario", SCENARIO_CODE)
    return files


def fault_free(tree):
    """What `fault-free` finds: (file, function, kind) -> how many times."""
    counts = {}
    suite_waits = {}
    phase_files = set()
    for path in scenario_files(tree):
        toks = tokens_of(tree.read(path))
        functions = functions_of(toks)

        def note(kind, at):
            key = (path, enclosing(functions, at), kind)
            counts[key] = counts.get(key, 0) + 1

        suite = path.startswith(SUITE + "/")
        # In the suite a wait counts only in a file that holds a phase leaving faults off (quiet.rs): the waits draw the
        # seed's faults while a run's are on, which `numbers` holds by pinning their bodies (WAIT_BODIES), so a wait is
        # fault-free only inside such a stretch, and each one there is a site, as on main.
        waits = []
        phases_before = sum(1 for key in counts if key[0] == path and key[2] in PHASE_KINDS)
        for i in range(1, len(toks) - 1):
            kind, t, _ = toks[i]
            # A start that holds the seed's faults, written by its path or named as a value, in any scenario code.
            if kind == "id" and t in HELD_CALLS and toks[i - 1][1] == "::":
                note(HELD_CALLS[t], i)
            if suite:
                # A fault-ending call written by its path (`Sim::quiet(&mut sim, ..)`), or named as a value.
                if kind == "id" and t in QUIET_CALLS and toks[i - 1][1] == "::":
                    note(QUIET_CALLS[t], i)
                # A fault option touched in any way: as a field (`faults:`, `{ rates, ..}`), through a path (`.plant`),
                # or named inside a call. Only `..Options::default()` keeps the simulator's own faults untouched.
                if kind == "id" and t in FAULT_FIELDS and (
                    toks[i - 1][1] in (".", "{", ",") or toks[i + 1][1] in (":", ",", "}", "=", ".")
                ):
                    note("fault-option", i)
            if kind == "id" and toks[i - 1][1] == "." and toks[i + 1][1] == "(":
                if t in QUIET_CALLS:
                    note(QUIET_CALLS[t], i)
                elif t in SUITE_WAIT_CALLS and suite:
                    waits.append((SUITE_WAIT_CALLS[t], i))
                elif t in WAIT_CALLS:
                    note(WAIT_CALLS[t], i)
                elif t == "clear" and i >= 2 and toks[i - 2][1] == "faults" and not suite:
                    note("no-faults", i)
                elif t == "retain" and i >= 2 and toks[i - 2][1] == "faults" and not suite:
                    note("kinds-picked", i)
            if t == "faults" and toks[i + 1][1] == ":" and i + 2 < len(toks) and not suite:
                rest = [x[1] for x in toks[i + 2 : i + 6]]
                if rest[:4] == ["vec", "!", "[", "]"] or rest[:3] == ["Vec", "::", "new"]:
                    note("no-faults", i)
                elif rest[:3] == ["vec", "!", "["]:
                    note("kinds-picked", i)
        if suite:
            suite_waits[path] = (functions, waits, toks)
            if sum(1 for key in counts if key[0] == path and key[2] in PHASE_KINDS) > phases_before:
                phase_files.add(path)
    # A suite file that names a phase file's module (`quiet::settle(..)`, `use super::quiet`), or every module at once
    # (`use super::*`), runs that phase, so its waits count too; to a fixed point. A storm runs no phase of its own: the
    # suite's entry, not storm.rs, calls the quiet phase.
    grew = True
    while grew:
        grew = False
        stems = {os.path.splitext(os.path.basename(p))[0] for p in phase_files}
        for path, (_, _, toks) in suite_waits.items():
            if path in phase_files:
                continue
            names = any(
                toks[i][1] in stems and (toks[i + 1][1] == "::" or toks[i - 1][1] == "::")
                for i in range(1, len(toks) - 1)
            )
            glob = any(toks[i][1] == "*" and toks[i - 1][1] == "::" for i in range(1, len(toks)))
            if names or glob:
                phase_files.add(path)
                grew = True
    for path in sorted(phase_files):
        functions, waits, _ = suite_waits[path]
        for kind, at in waits:
            counts[(path, enclosing(functions, at), kind)] = counts.get((path, enclosing(functions, at), kind), 0) + 1
    return counts


def pinned_text(toks):
    """How a pin writes an expression: its tokens with no spaces, or a digest when that is long or holds a mark a list
    line can't (`|`, `#`, whitespace in a literal)."""
    text = "".join(t for _, t, _ in toks)
    if len(text) <= 80 and re.fullmatch(r"[A-Za-z0-9_:.*+\-/%()\[\],&<>!=]+", text):
        return text
    return "sha256:" + hashlib.sha256(text.encode()).hexdigest()[:16]


def field_end(toks, at):
    """The index just past a struct literal field's expression starting at `at`: its `,` or the closing brace."""
    depth = 0
    for j in range(at, len(toks)):
        t = toks[j][1]
        if t in "([{":
            depth += 1
        elif t in ")]}":
            if depth == 0:
                return j
            depth -= 1
        elif t == "," and depth == 0:
            return j
    return len(toks)


def numbers(tree):
    """What `numbers` finds: (file, name) -> how its value is written. A name is a constant's or a static's (`NAME@2`
    for a second of one name in a file), `fn:<name>` for the body of a fault table or of the run's defaults, and
    `<function>.<field>@<k>` for the k-th `rates:`, `steps:` or `faults:` a function's struct literals write."""
    files = tree.files(SIM, ".rs") + scenario_files(tree)
    found = {}
    for path in files:
        toks = tokens_of(tree.read(path))
        functions = functions_of(toks)
        seen = {}

        def put(name, value):
            seen[name] = seen.get(name, 0) + 1
            if seen[name] > 1:
                name = f"{name}@{seen[name]}"
            found[(path, name)] = value

        for i in range(len(toks) - 2):
            if toks[i][1] in ("const", "static") and toks[i + 1][0] == "id" and toks[i + 2][1] == ":" and (i == 0 or toks[i - 1][1] != "*"):
                eq = value_start(toks, i + 3)
                if eq is None:
                    continue
                end = item_end(toks, eq)
                if any(k == "num" for k, _, _ in toks[eq + 1 : end]):
                    put(toks[i + 1][1], pinned_text(toks[eq + 1 : end]))
            fields = SUITE_FIELDS if path.startswith(SUITE + "/") else DST_FIELDS
            # Under the suite a field written by shorthand (`Options { work_between_faults, .. }`) is pinned by its name.
            if (path.startswith(SUITE + "/") and toks[i][1] in fields and toks[i][0] == "id" and i > 0
                    and toks[i - 1][1] in ("{", ",") and toks[i + 1][1] in (",", "}")):
                owner = enclosing(functions, i)
                if owner != "-":
                    put(f"{owner}.{toks[i][1]}", "shorthand:" + toks[i][1])
            if (toks[i][1] in fields and toks[i][0] == "id" and toks[i + 1][1] == ":" and i > 0
                    and toks[i - 1][1] in ("{", ",") and toks[i + 2][1] != ":"):
                owner = enclosing(functions, i)
                if owner != "-":
                    put(f"{owner}.{toks[i][1]}", pinned_text(toks[i + 2 : field_end(toks, i + 2)]))
        if path.startswith(SIM):
            for name, _, _, first, last in functions:
                if (name.startswith("weight") or (path == f"{SIM}/lib.rs" and name in RUN_DEFAULTS)
                        or name in WAIT_BODIES.get(path, ())
                        or (path == f"{SIM}/lib.rs" and name in HELD_BODIES)):
                    put(f"fn:{name}", pinned_text(toks[first : last + 1]))
        # The written schedules' start set up before the faults, whose body is pinned as the held start's is, so a
        # change that lets a caller keep its faults held, a flag among them, needs a row (decision 207).
        for name, _, _, first, last in functions:
            if (path, name) in HELD_ORDER:
                put(f"fn:{name}", pinned_text(toks[first : last + 1]))
    if not found:
        fail("found no number at all")
    return found


def list_lines(tree, name):
    lines = []
    for raw in tree.read(f"{HERE}/{name}").splitlines():
        if raw.strip() and not raw.lstrip().startswith("#"):
            lines.append(raw.strip())
    return lines


def run_copies(root):
    disk, base = Disk(root), AtBase(root)
    now, then = copies(disk), copies(base)
    known = list_lines(disk, "copies.txt")
    broken = 0
    if len(known) != len(set(known)):
        print(f"{HERE}/copies.txt names a copy twice")
        broken = 1
    for line in sorted(now - set(known)):
        print(f"a copy of production in the simulator, not on {HERE}/copies.txt: {line}")
        broken = 1
    for line in sorted(set(known) - now):
        print(f"a listed violation is gone; delete its row from {HERE}/copies.txt in the change that removed it: {line}")
        broken = 1
    for line in sorted(set(known) - then):
        print(f"{HERE}/copies.txt names a copy main did not hold at {BASE[:9]}, and the list may only shrink: {line}")
        broken = 1
    if not broken:
        print(f"sim copies: {len(now)} known copies, each from {BASE[:9]}, none new")
    return broken


# The suite's one phase with no faults, and what else of the scenarios' code a suite file may name (`crate::<name>`): the
# outcome of a run, the registry, and the one client, which holds no phase of its own (checked below).
SUITE_QUIET = f"{SUITE}/quiet.rs"
# The suite's files that may leave a run's faults off, each on the design's word (run/unit-notes/new-dst-design.md):
# the quiet phase after a storm, and the model-trace replay, whose faults are its model's own steps.
SUITE_MBT = f"{SUITE}/mbt.rs"
SUITE_PHASE_FILES = {SUITE_QUIET, SUITE_MBT}
# What leaves faults off that each may hold: the quiet phase any of it, the replay only the run it makes for itself with
# no faults (its model's own steps are its faults): no quiet, no end of faults, which a replay that starts with none needs not.
PHASE_FILE_KINDS = {SUITE_QUIET: None, SUITE_MBT: {"fault-option"}}
SUITE_ENTRY = f"{SUITE}/mod.rs"
SUITE_MAY_USE = {"Ending", "Entry", "client", "suite"}
# What the suite's entry may call after the quiet phase: the invariants' one look at the run's end, over a snapshot of
# the world read once (`run.judge.at_the_end(run.snapshot())`), and what makes the run's end in place.
AFTER_QUIET = {"err", "or_else", "at_the_end", "snapshot", "failed", "passed", "trace_hash", "Some"}
# The look after the quiet phase takes no step and so is no phase (new-dst-design.md, the lead): it judges an owned
# snapshot of plain data, never a handle to the simulator or its world. These hold that by the code's shape alone, with
# nothing taken on trust: the look and the snapshot's reader take their receiver as `&self`, the look takes nothing but a
# `Snapshot` beside it, and the types it holds (END_LOOK_TYPES, with every suite type, alias or enum they name) take no
# lifetime, no reference and no pointer, and name none of the simulator's handles, under no second name.
END_LOOK = "at_the_end"
SNAPSHOT_READ = "snapshot"
END_LOOK_TYPES = {"Snapshot", "Judge"}
SIM_HANDLES = {"World", "Sim", "NodeView", "Observed"}
# Words the suite may not write at all, whatever shape it is put in: each names a way to reach code past the rules here
# (another crate name, a second name for a file, code pulled in, macros, code that runs unasked).
SUITE_REFUSED_WORDS = {"extern", "cfg_attr", "macro_use", "macro_rules", "include", "Drop"}
# Where a suite run's options may come from: the simulator's defaults, a run as a node is configured, or a storm seed's
# drawn faults (decision 191 (a)), each a constructor whose body `numbers` pins (RUN_DEFAULTS, and `weight` names).
SUITE_OPTIONS_FROM = {"default", "as_a_node_runs", "weighted_for_a_storm"}
# The storm seed's drawn faults are the storm's alone: only storm.rs names that constructor, by any path.
STORM_DRAW, SUITE_STORM = "weighted_for_a_storm", f"{SUITE}/storm.rs"
# The suite's one way past production's shell: front.rs, where the shell meets its node and asks through that node's
# request handler (`ShellsNode`). Every caller's request goes in at a node's front, so no other suite file asks the kernel itself
# (the lead, 11 November, after claims-land's finding that a move sent straight to the request handler skipped the shell's claims).
SUITE_FRONT = f"{SUITE}/front.rs"
# mbt.rs replays the model's own kernel steps and sends no caller's request, so it may send to the cluster; it fails on
# any step answered as only the shell carries on from (NeedsClaims and the like), naming it (the lead, 11 November).
SUITE_PAST_THE_SHELL = {SUITE_FRONT, SUITE_MBT}
# The one client's asks, and the simulator's own sends, each of which reaches the kernel without its shell.
PAST_THE_SHELL_CALLS = {"ask", "ask_to", "ask_once", "send_now"}
PAST_THE_SHELL_METHODS = {"call", "send"}
# Words quiet.rs may not write: it holds functions, and no type of its own or method that another file could call.
QUIET_REFUSED_WORDS = {"impl", "trait"}
# The entry's whole tail from its quiet call on, token for token: the call, the invariants' look at the run's end over a
# snapshot, and the run's end made in place.
ENTRY_TAIL = (
    "quiet::settle(&mut run).err()).or_else(|| run.judge.at_the_end(run.snapshot()).err()); "
    "match failure { Some(failure) => Ending::failed(failure.trace, "
    'format!("transition {}: {}", failure.transition, failure.message),), None => Ending::passed(run.sim.trace_hash()), } }'
)


def before_the_faults(tree, storm, toks, functions):
    """What the storm runs before its faults begin, walked from its start, its setup, and what each of HELD_BEGINS names before
    `begin_faults`: storm.rs functions and item-level const and static items, by what each names, to a fixed point. Each
    function reached must be in BEFORE_ALLOWED; no call in the reach may leave by path into another suite module but by
    BEFORE_PATHS, nor name a function another suite file defines and storm.rs does not (a `use` of it, or a trait method
    on the run written elsewhere)."""
    broken = []
    defined = {name for name, _, _, _, _ in functions}
    spans = {}
    for name, _, _, first, last in functions:
        spans.setdefault(name, []).append((first, last))
    for i in range(len(toks) - 2):
        if (toks[i][1] in ("const", "static") and toks[i + 1][0] == "id" and toks[i + 2][1] == ":"
                and enclosing(functions, i) == "-"):
            spans.setdefault(toks[i + 1][1], []).append((i, item_end(toks, i)))
    reached = {name: name for name in HELD_BEFORE}
    for begins in HELD_BEGINS:
        begin = next((i for i in range(len(toks)) if toks[i][1] == "begin_faults" and enclosing(functions, i) == begins),
                     len(toks))
        for i in range(begin):
            if toks[i][0] == "id" and toks[i][1] in spans and enclosing(functions, i) == begins:
                reached.setdefault(toks[i][1], begins)
    grew = True
    while grew:
        grew = False
        for name, by in list(reached.items()):
            for first, last in spans.get(name, ()):
                for i in range(first, last + 1):
                    if toks[i][0] == "id" and toks[i][1] in spans and toks[i][1] not in reached:
                        reached[toks[i][1]] = by
                        grew = True
    for name in sorted(n for n in reached if n in defined and n not in BEFORE_ALLOWED):
        broken.append(f"decision 207: {storm} reaches {name} before the storm's faults begin, by way of {reached[name]}: "
                      "only the install path, the scheduler's steps and the drain may run then (BEFORE_ALLOWED)")
    # The suite's modules, as its entry declares them, and the functions the other suite files define.
    entry = tokens_of(tree.read(f"{SUITE}/mod.rs"))
    modules = {entry[i + 1][1] for i in range(len(entry) - 1) if entry[i][1] == "mod" and entry[i + 1][0] == "id"}
    elsewhere = set()
    for path in tree.files(SUITE, ".rs"):
        if path != storm:
            elsewhere.update(name for name, _, _, _, _ in functions_of(tokens_of(tree.read(path))))
    elsewhere -= defined
    elsewhere -= {toks[i + 1][1] for i in range(len(toks) - 1) if toks[i][1] == "let" and toks[i + 1][0] == "id"}
    left = set()
    for name, by in sorted(reached.items()):
        for first, last in spans.get(name, ()):
            for i in range(first, last + 1):
                k, t, _ = toks[i]
                if k != "id" or toks[i - 1][1] == "::":
                    continue
                # A call by path: `front::said(`, `super::audit::after_the_quiet_phase(`, `crate::suite::x::y(`.
                j, path = i, [t]
                while j + 2 <= last and toks[j + 1][1] == "::" and toks[j + 2][0] == "id":
                    j += 2
                    path.append(toks[j][1])
                while path and path[0] in ("super", "crate", "suite", "self"):
                    path = path[1:]
                if len(path) > 1 and path[0] in modules and toks[j + 1][1] in ("(", "!", ")", ",", ";"):
                    if "::".join(path) not in BEFORE_PATHS:
                        left.add((name, "::".join(path), by))
                    continue
                # A bare or method call of a function only another suite file defines.
                if t in elsewhere and toks[i + 1][1] == "(" and toks[i - 1][1] != "." and len(path) == 1:
                    left.add((name, t, by))
                if t in elsewhere and toks[i + 1][1] == "(" and toks[i - 1][1] == "." and toks[i - 2][1] == "self":
                    left.add((name, f"self.{t}", by))
    for name, called, by in sorted(left):
        broken.append(f"decision 207: before the storm's faults begin, {storm} {name} calls {called}, another suite "
                      f"module's, by way of {by}: only BEFORE_PATHS may be called from there")
    return broken


def held_pass_rules(tree):
    """The simulator's side of the install path's mark (decision 207): `HeldPass` derives `Debug` only and no impl but
    its own gives it a trait (no `Clone`, `Copy` or `Default`), it is made only by `HeldPass::of_the_install_path`, whose
    body `numbers` pins and which lib.rs names nowhere else; `passes_open` is written only by `with_held_pass`; and
    `Sim::call`, `Sim::send` and `Sim::before_a_request` each refuse while the faults are held, first, as do the row-move
    injection (`between_a_turn_and_its_work`) and the scheduler's draw of the workload's own requests, each before the
    request is handed on."""
    broken = []
    lib = f"{SIM}/lib.rs"
    if lib not in tree.files(SIM, ".rs"):
        return broken
    text = tree.read(lib)
    if "#[derive(Debug)]\npub struct HeldPass(());" not in text:
        broken.append(f"decision 207: {lib}'s HeldPass is `#[derive(Debug)] pub struct HeldPass(());`, so no one copies or makes one")
    toks = tokens_of(text)
    functions = functions_of(toks)
    for i in range(1, len(toks) - 1):
        if toks[i][1] == "HeldPass" and toks[i - 1][1] == "for":
            broken.append(f"decision 207: {lib} gives HeldPass a trait (`impl .. for HeldPass`), which may copy or make one")
        if toks[i][1] == "HeldPass" and toks[i + 1][1] in ("(", "{") and toks[i - 1][1] not in ("struct", "impl"):
            broken.append(f"decision 207: {lib} {enclosing(functions, i)} makes a HeldPass; only of_the_install_path may")
        # Its own impl holds its one constructor and nothing else, so no other function of it returns a `Self(())`.
        if toks[i][1] == "HeldPass" and toks[i - 1][1] == "impl" and toks[i + 1][1] == "{":
            end = match_close(toks, i + 1)
            inside = [name for name, _, _, first, _ in functions if i < first < end]
            if inside != ["of_the_install_path"]:
                broken.append(f"decision 207: {lib}'s impl HeldPass holds only of_the_install_path; it holds {', '.join(inside) or 'none'}")
    # The mark's constructor is named in lib.rs by its definition alone, so no wrapper there makes one for another, and
    # how many marked asks are open is written only where a mark opens one.
    for i in range(1, len(toks) - 1):
        if toks[i][1] == "of_the_install_path" and toks[i - 1][1] != "fn":
            broken.append(f"decision 207: {lib} {enclosing(functions, i)} names of_the_install_path, which only the storm's install may")
        # Named at all, so no write through `&mut` gets by: in its field, where the run is made, where a mark opens a
        # pass, and in the one predicate that reads it.
        if toks[i][1] == "passes_open" and enclosing(functions, i) not in ("-", "start", "with_held_pass", "held_without_a_pass"):
            broken.append(f"decision 207: {lib} {enclosing(functions, i)} names passes_open, which only with_held_pass and "
                          "held_without_a_pass may")
    for name in ("call", "send", "before_a_request"):
        bodies = [(first, last) for fname, _, _, first, last in functions if fname == name]
        if not bodies or not all(toks[first + 1][1] == "self" and toks[first + 3][1] == "refuse_while_held"
                                 for first, _ in bodies):
            broken.append(f"decision 207: {lib} Sim::{name} refuses an ask while the faults are held first "
                          "(`self.refuse_while_held(actor, body)?;`)")
    # The other ways a request enters a node: what a script held for a row's move, and the workload's own requests the
    # scheduler draws, each refused while the faults are held, before it is handed on or its step taken.
    for name, must, before in (("between_a_turn_and_its_work", "refuse_while_held", "handed_on_or_held"),
                               ("request_steps", "held_without_a_pass", "handed_on_or_held"),
                               ("request_steps", "held_refused", "handed_on_or_held"),
                               ("scheduled_step", "held_refused", "take")):
        bodies = [(first, last) for fname, _, _, first, last in functions if fname == name]
        def ahead(first, last):
            at = [k for k in range(first, last) if toks[k][1] == must]
            then = [k for k in range(first, last) if toks[k][1] == before and toks[k - 1][1] == "."]
            if name == "scheduled_step":
                drawn = [k for k in range(first, last) if toks[k][1] == "ordinary_step"]
                then = [k for k in then if drawn and k > drawn[0]]
            return bool(at) and (not then or at[0] < then[0])
        if not bodies or not all(ahead(first, last) for first, last in bodies):
            broken.append(f"decision 207: {lib} {name} names {must} before {before}, so a request that enters a node by "
                          "it while the faults are held is refused")
    return broken


def suite_rules(tree, counts):
    """What the suite may not do, so that a suite wait outside quiet.rs is one under the storm's faults, with nothing
    taken on trust (the lead's three rules, 11 November): only quiet.rs leaves a run's faults off; a suite file names
    no old scenario folder and no harness code but `SUITE_MAY_USE`, and that harness code holds no phase; and the quiet
    phase is named only by the suite's entry, as a call, after which the entry only ends the run: no re-export, no import
    of it, no function value."""
    broken = []
    for path, function, kind in sorted(counts):
        if kind in HELD_CALLS.values() and (path, function) not in HELD_AT:
            broken.append(f"only {', '.join(' '.join(at) for at in sorted(HELD_AT))} may hold a run's faults until it begins them (decision 207): {path} {function} {kind}")
        if path.startswith(SUITE + "/") and path not in SUITE_PHASE_FILES and kind in PHASE_KINDS:
            broken.append(f"only {', '.join(sorted(SUITE_PHASE_FILES))} may leave a suite run's faults off: {path} {function} {kind}")
        allowed = PHASE_FILE_KINDS.get(path)
        if path in PHASE_FILE_KINDS and allowed is not None and kind in PHASE_KINDS and kind not in allowed:
            broken.append(f"{path} may leave faults off only by {', '.join(sorted(allowed))}: {path} {function} {kind}")
        if path == f"{SCENARIO_CODE[1]}/client.rs" and kind in PHASE_KINDS:
            broken.append(f"the one client the suite uses leaves a run's faults off: {path} {function} {kind}")
    for (path, function), order in sorted(HELD_ORDER.items()):
        toks = tokens_of(tree.read(path))
        functions = functions_of(toks)
        seen = [toks[i][1] for i in range(1, len(toks)) if toks[i][0] == "id" and toks[i][1] in order
                and toks[i - 1][1] != "fn" and enclosing(functions, i) == function]
        if seen != order:
            broken.append(f"decision 207: {path} {function} names {', '.join(order)}, each once and in that order; it names {', '.join(seen) or 'none of them'}")
    # Each end of the held start is named only at its places: the storm's start from the suite's entry, and the begin
    # of its faults in the storm and in the written schedules' start (decision 207). A definition is no naming.
    named = {name: [] for name in HELD_ENDS}
    for path in scenario_files(tree):
        toks = tokens_of(tree.read(path))
        functions = functions_of(toks)
        for i in range(1, len(toks)):
            k, t, _ = toks[i]
            if k == "id" and t in named and toks[i - 1][1] != "fn":
                named[t].append((path, enclosing(functions, i)))
    for name, at in named.items():
        if sorted(at) != sorted(HELD_ENDS[name]):
            want = ', '.join(' '.join(x) for x in sorted(HELD_ENDS[name]))
            have = ', '.join(' '.join(x) for x in at) or 'nowhere'
            broken.append(f"decision 207: {name} is named once, at {want}; it is named at {have}")
    # And they begin right after the setup: in the storm, the first call after its setup is the begin of its faults, so
    # no step of the storm's own runs with them held.
    storm = f"{SUITE}/storm.rs"
    if storm in tree.files(SUITE, ".rs"):
        toks = tokens_of(tree.read(storm))
        functions = functions_of(toks)
        calls = [toks[i][1] for i in range(len(toks) - 1)
                 if toks[i][0] == "id" and toks[i + 1][1] == "(" and enclosing(functions, i) == "storm"]
        after = calls[calls.index(HELD_SETUP) + 1:] if HELD_SETUP in calls else []
        if not after or after[0] != "begin_faults":
            broken.append(f"decision 207: in {storm} storm, the call after {HELD_SETUP} must be begin_faults; it is {after[0] if after else 'none'}")
        broken.extend(before_the_faults(tree, storm, toks, functions))
    broken.extend(held_pass_rules(tree))
    # The file walk skips folders named tests, examples, benches and target, so the suite may have none: a module there
    # would be read by no rule here.
    if isinstance(tree, Disk):
        for base, dirs, names in os.walk(os.path.join(tree.root, SUITE)):
            # A symlink is read by no walk here (os.walk does not follow one), though Rust compiles through it.
            for name in dirs + names:
                if os.path.islink(os.path.join(base, name)):
                    broken.append(f"{os.path.relpath(os.path.join(base, name), tree.root)} is a symlink, which the suite may not have")
            for d in dirs:
                if d in ("target", "tests", "benches", "examples"):
                    broken.append(f"{os.path.relpath(os.path.join(base, d), tree.root)} is a folder the guards' walk skips, which the suite may not have")
    # Each phase file's functions, which only the entry may reach, and each phase file's module name.
    suite_files = tree.files(SUITE, ".rs")
    phase_names = {}
    for phase in SUITE_PHASE_FILES & set(suite_files):
        for name, _, _, _, _ in functions_of(tokens_of(tree.read(phase))):
            phase_names.setdefault(name, set()).add(phase)
    stems = {os.path.splitext(os.path.basename(phase))[0] for phase in SUITE_PHASE_FILES}
    tail = [t for _, t, _ in tokens_of(ENTRY_TAIL)]
    for path in suite_files:
        toks = tokens_of(tree.read(path))
        functions = functions_of(toks)
        own = {name for name, _, _, _, _ in functions}
        words = SUITE_REFUSED_WORDS | (QUIET_REFUSED_WORDS if path == SUITE_QUIET else set())
        for i, (kind, t, _) in enumerate(toks):
            # `Step::Drop(..)` is the harness's step (a request that never reached the store), not the trait: only it
            # passes, called, as no trait path is; and `Step` stays the harness's, since nothing in the suite may take the name.
            harness_step = (t == "Drop" and i > 1 and toks[i - 1][1] == "::" and toks[i - 2][1] == "Step"
                            and i + 1 < len(toks) and toks[i + 1][1] == "(")
            if t == "Step" and kind == "id" and i > 0 and (toks[i - 1][1] in ("as", "mod", "struct", "enum", "trait", "type", "fn", "union", "const", "static")):
                broken.append(f"{path} takes the name Step, which is the harness's, at token {i}")
            if t == STORM_DRAW and kind == "id" and path != SUITE_STORM:
                broken.append(f"{path} names {STORM_DRAW}, the storm's own draw of a seed's faults, which only {SUITE_STORM} may, at token {i}")
            # A run's options come only from the constructors whose bodies are pinned, under the one name `Options`.
            if t == "Options" and kind == "id":
                if i + 2 < len(toks) and toks[i + 1][1] == "::" and toks[i + 2][1] not in SUITE_OPTIONS_FROM:
                    broken.append(f"{path} makes a run's options by Options::{toks[i + 2][1]}, not one of {sorted(SUITE_OPTIONS_FROM)}, at token {i}")
                if i + 1 < len(toks) and toks[i + 1][1] == "as":
                    broken.append(f"{path} gives Options a second name, at token {i}")
                if i > 0 and toks[i - 1][1] == "=" and any(toks[k][1] == "type" for k in range(max(0, i - 6), i)):
                    broken.append(f"{path} gives Options a second name by a type alias, at token {i}")
            # A raw identifier is the name it spells (`r#Drop` is `Drop`), and would pass every rule here that reads names:
            # the suite writes none.
            if kind == "id" and t.startswith("r#"):
                broken.append(f"{path} writes the raw identifier {t}, which the suite may not, at token {i}")
            if kind == "id" and t in words and not harness_step:
                broken.append(f"{path} writes {t}, which the suite may not, at token {i}")
            # Inside an attribute, a file's second name: `#[path = ..]`, under cfg_attr or not.
            if t == "path" and kind == "id" and any(toks[k][1] == "#" and toks[k + 1][1] == "[" for k in range(max(0, i - 8), i)):
                broken.append(f"{path} names a path in an attribute, a second name for a file, at token {i}")
            # A function of a phase file called from any other suite file but the entry (a file's own function of that name
            # is its own), or a phase file's module named there.
            # Only an unqualified call can reach another file's function without naming its module, which the rules below
            # refuse; a call by a path (`apps::int(..)`) or on a value names its own owner.
            if (kind == "id" and t in phase_names and path not in phase_names[t] | {SUITE_ENTRY} and t not in own
                    and i + 1 < len(toks) and toks[i + 1][1] == "(" and (i == 0 or toks[i - 1][1] not in ("fn", "::", "."))):
                broken.append(f"{path} calls {t}, a function of a phase file, which only the entry may, at token {i}")
            if (kind == "id" and t in stems - {"quiet"} and path != SUITE_ENTRY and f"{SUITE}/{t}.rs" != path
                    and (i == 0 or toks[i - 1][1] != ".")):
                broken.append(f"{path} names {t}, a phase file's module, which only the entry may, at token {i}")
            # In the entry, the replay's module as the quiet phase's is: `mod mbt;`, and the registry's `run: mbt::f,`,
            # nothing else (no re-export, no value passed on, no other call).
            if kind == "id" and t in stems - {"quiet"} and path == SUITE_ENTRY and (i == 0 or toks[i - 1][1] != "."):
                declared = i > 0 and toks[i - 1][1] == "mod" and toks[i + 1][1] == ";"
                # The registry's own entry only: `Entry { name: "..", run: mbt::run, }`, its function `run`.
                registered = (i > 1 and toks[i - 1][1] == ":" and toks[i - 2][1] == "run" and toks[i + 1][1] == "::"
                              and i + 3 < len(toks) and toks[i + 2][1] == "run" and toks[i + 3][1] in (",", "}")
                              and any(toks[k][1] == "Entry" and toks[k + 1][1] == "{" for k in range(max(0, i - 12), i - 2)))
                if not (declared or registered):
                    broken.append(f"{path} names {t} other than as `mod {t};` or a registry's `run: {t}::f,`, at token {i}")
        # A phase file adds methods only to its own types, so no method of another file's type (`impl Run`) runs its code.
        if path in SUITE_PHASE_FILES:
            types = {toks[k + 1][1] for k in range(len(toks) - 1) if toks[k][1] in ("struct", "enum") and toks[k + 1][0] == "id"}
            for k in range(len(toks) - 1):
                # An impl block, at an item's place; `impl Trait` in a signature is no block.
                if toks[k][1] == "impl" and (k == 0 or toks[k - 1][1] in ("}", ";", "]", "unsafe", "{")):
                    j = k + 1
                    if toks[j][1] == "<":
                        j = match_close(toks, j, "<", ">") + 1
                    target = [x[1] for x in toks[j : j + 6] if x[0] == "id" and x[1] not in ("for", "dyn")]
                    named = toks[j + 1][1] == "for" and len(toks) > j + 2 and toks[j + 2][1] or (target[0] if target else "")
                    if named not in types:
                        broken.append(f"{path} adds methods to {named}, a type it does not define, at token {k}")
        if path == SUITE_ENTRY:
            calls = [i for i in range(len(toks) - 2) if toks[i][1] == "quiet" and toks[i + 1][1] == "::"]
            if len(calls) > 1:
                broken.append(f"{path} calls the quiet phase {len(calls)} times, where once is its one call")
            for at in calls:
                owner = [f for f in functions if f[3] <= at <= f[4]]
                end = owner[-1][4] if owner else len(toks) - 1
                if [t for _, t, _ in toks[at : end + 1]] != tail:
                    broken.append(f"{path}: the entry's tail from its quiet call is not the one shape it may take (ENTRY_TAIL)")
        if path not in SUITE_PAST_THE_SHELL:
            # Each `use` statement, whole, to its `;`: one that names the one client and any of its asks, or all of it.
            uses_at = [i for i, (kind, t, _) in enumerate(toks) if kind == "id" and t == "use"]
            for start in uses_at:
                stop = next((k for k in range(start, len(toks)) if toks[k][1] == ";"), len(toks) - 1)
                names = [toks[k][1] for k in range(start, stop)]
                if "client" in names and (PAST_THE_SHELL_CALLS & set(names) or "*" in names):
                    broken.append(f"{path} brings in the one client's asks ({' '.join(names)}), which reach the kernel past "
                                  f"production's shell and which only {', '.join(sorted(SUITE_PAST_THE_SHELL))} may name")
            for i in range(len(toks) - 1):
                kind, t, _ = toks[i]
                if kind != "id":
                    continue
                before = toks[i - 1][1] if i > 0 else ""
                # The one client's asks by their path (`client::ask_to`), called or taken as a value.
                by_its_path = t in PAST_THE_SHELL_CALLS and before == "::" and i > 1 and toks[i - 2][1] == "client"
                # The simulator's own sends, as a method (`sim.call(..)`) or by a path (`Sim::send`, called or a value).
                a_send = t in PAST_THE_SHELL_METHODS and (before == "." or (before == "::" and i > 1 and toks[i - 2][0] == "id"))
                if by_its_path or a_send:
                    broken.append(f"{path} asks the kernel past production's shell ({t}), which only "
                                  f"{', '.join(sorted(SUITE_PAST_THE_SHELL))} may, at token {i}: a caller's request goes in at a "
                                  "node's front (front.rs)")
        for i in range(len(toks) - 2):
            t = toks[i][1]
            if t == "super" and toks[i + 1][1] == "::" and toks[i + 2][1] == "super":
                broken.append(f"{path} reaches past the suite (super::super) at token {i}")
            if t == "crate" and toks[i + 1][1] == "as":
                broken.append(f"{path} renames the crate (crate as ..), past what the suite may name, at token {i}")
            # The entry is mounted at the crate's root, so its `super` is the root, past the suite.
            if t == "super" and path == SUITE_ENTRY:
                broken.append(f"{path} names super, which from the suite's entry is the crate's root, at token {i}")
            # A second name for a file, or a file's code pulled in: `#[path = ..] mod ..`, `include!(..)`. A file's text as
            # data (`include_str!`, an app's Quint source) is no code.
            if t == "path" and i > 1 and toks[i - 1][1] == "[" and toks[i - 2][1] == "#":
                broken.append(f"{path} mounts a module by #[path], a second name for a file, at token {i}")
            if t == "mod" and toks[i + 1][1] in ("tests", "examples", "benches", "target"):
                broken.append(f"{path} declares a module named as a folder the guards' walk skips, at token {i}")
            if t == "mod" and toks[i + 2][1] in (";", "{") and path != SUITE_ENTRY:
                broken.append(f"{path} declares a module, which only the suite's entry does, at token {i}")

            if t == "crate" and toks[i + 1][1] == "::":
                if toks[i + 2][1] == "{":
                    end = match_close(toks, i + 2)
                    named, depth = [], 0
                    for k in range(i + 3, end):
                        if toks[k][1] in "{([":
                            depth += 1
                        elif toks[k][1] in "})]":
                            depth -= 1
                        elif depth == 0 and toks[k][0] == "id" and toks[k - 1][1] in ("{", ","):
                            named.append(toks[k][1])
                else:
                    named = [toks[i + 2][1]]
                for name in named:
                    if name not in SUITE_MAY_USE:
                        broken.append(f"{path} names {name} of the scenarios' code (crate::{name}): the suite uses only the simulator and its own files")
            if t != "quiet" or toks[i][0] != "id" or (i > 0 and toks[i - 1][1] == "."):
                continue
            # The quiet phase by name: `mod quiet;` and calls `quiet::f(..)` in the entry, and nothing else anywhere.
            declared = path == SUITE_ENTRY and i > 0 and toks[i - 1][1] == "mod" and toks[i + 1][1] == ";"
            called = (path == SUITE_ENTRY and toks[i + 1][1] == "::" and i + 3 < len(toks)
                      and toks[i + 2][0] == "id" and toks[i + 3][1] == "(")
            if declared:
                continue
            if not called:
                broken.append(f"{path} names the quiet phase other than as the entry's call of it (a use, a re-export or a value) at token {i}")
                continue
            close = match_close(toks, i + 3, "(", ")")
            owner = [f for f in functions if f[3] <= i <= f[4]]
            last = owner[-1][4] if owner else len(toks) - 1
            for k in range(close + 1, last):
                if toks[k][0] == "id" and toks[k + 1][1] == "(" and toks[k][1] not in AFTER_QUIET:
                    broken.append(f"{path}: {toks[k][1]} runs after the quiet phase, where only the run's end may")
    broken.extend(end_look_rules(tree, suite_files))
    return broken


def last_name(toks):
    """The name a path ends in (`a::b::Trait<T>` is `Trait`): its ids joined by `::`, up to the first other token."""
    name, k = "", 0
    while k < len(toks) and toks[k][0] == "id":
        name = toks[k][1]
        if k + 1 < len(toks) and toks[k + 1][1] == "::":
            k += 2
        else:
            break
    return name


def end_look_rules(tree, suite_files):
    """The look after the quiet phase holds no handle that could step the run (END_LOOK): by its functions' receivers and
    parameters, and by the shape of every type it holds, read through every definition of each name the suite has,
    behind every trait object of a suite trait to each type that implements it, with nothing outside the suite trusted."""
    broken = []
    types, traits, impls, outside_names, outside_globs = {}, set(), [], {}, set()
    for path in suite_files:
        toks = tokens_of(tree.read(path))
        for i in range(len(toks) - 2):
            t = toks[i][1]
            # Every function named as the look or the snapshot's reader: `&self`, and for the look at most a `Snapshot`.
            if t == "fn" and toks[i + 1][1] in (END_LOOK, SNAPSHOT_READ):
                name = toks[i + 1][1]
                # The parameter list from `(` to `)`, rustfmt's trailing comma aside; generics before it fit no shape.
                close = match_close(toks, i + 2, "(", ")") if toks[i + 2][1] == "(" else i + 2
                params = [x[1] for x in toks[i + 2 : close + 1]]
                if params[-2:] == [",", ")"]:
                    params = params[:-2] + [")"]
                shapes = [["(", "&", "self", ")"]]
                if name == END_LOOK and len(params) > 4 and toks[i + 6][0] == "id":
                    seen_as = params[4]
                    shapes.append(["(", "&", "self", ",", seen_as, ":", "Snapshot", ")"])
                    shapes.append(["(", "&", "self", ",", seen_as, ":", "&", "Snapshot", ")"])
                if params not in shapes:
                    took = " ".join(params)
                    broken.append(f"{path}: fn {name} takes {took}, where it may take only `&self`" + (", and a Snapshot" if name == END_LOOK else ""))
            # A second name for a handle of the simulator would pass the type rules below under it.
            if t in SIM_HANDLES and toks[i][0] == "id" and toks[i + 1][1] == "as":
                broken.append(f"{path} gives the simulator's {t} a second name, at token {i}")
            # What a file takes in from outside the suite by `use`: each name, and whether it takes a whole module in.
            if t == "use" and (i == 0 or toks[i - 1][1] != "::"):
                j = i + 1
                root = toks[j][1] if j < len(toks) else ""
                inside = root in ("super", "self") or (root == "crate" and j + 2 < len(toks) and toks[j + 2][1] == "suite")
                while j < len(toks) and toks[j][1] != ";":
                    j += 1
                if not inside:
                    for k in range(i + 1, j):
                        if toks[k][0] == "id" and (toks[k + 1][1] in (",", "}", ";")) and toks[k - 1][1] != "as":
                            outside_names.setdefault(path, set()).add(toks[k][1])
                        if toks[k][1] == "as" and toks[k + 1][0] == "id":
                            outside_names.setdefault(path, set()).add(toks[k + 1][1])
                        if toks[k][1] == "*":
                            outside_globs.add(path)
            # Each type the suite defines, with what its shape holds: its generics and where clause, and its body.
            if t in ("struct", "enum", "type", "union") and toks[i + 1][0] == "id" and (i == 0 or toks[i - 1][1] != "::"):
                name = toks[i + 1][1]
                j = i + 2
                while j < len(toks) and toks[j][1] not in ("{", "(", ";", "="):
                    j += 1
                if j < len(toks) and toks[j][1] == "=":
                    end = j
                    while end < len(toks) and toks[end][1] != ";":
                        end += 1
                elif j < len(toks) and toks[j][1] in ("{", "("):
                    end = match_close(toks, j, toks[j][1], "}" if toks[j][1] == "{" else ")")
                else:
                    end = j
                types.setdefault(name, []).append((path, i, toks[i + 2 : end + 1], t))
            # Each trait the suite defines.
            if t == "trait" and toks[i + 1][0] == "id":
                traits.add(toks[i + 1][1])
    # Every `impl .. for ..` the scenarios' crate compiles, in the suite or out of it, with its generics and its target.
    every_outside = set().union(*outside_names.values()) if outside_names else set()
    for path in tree.files(SCENARIO_CODE[0], ".rs") + tree.files(SCENARIO_CODE[1], ".rs"):
        toks = tokens_of(tree.read(path))
        for i in range(len(toks) - 1):
            # A suite trait under a second name would be implemented past the scan below, which reads its name.
            if toks[i][0] == "id" and toks[i][1] in traits and toks[i + 1][1] == "as":
                broken.append(f"{path} gives the suite's trait {toks[i][1]} a second name, at token {i}")
            # The one client the suite uses writes no macro, so no impl comes from code the scan can't read.
            if path == f"{SCENARIO_CODE[1]}/client.rs" and toks[i][1] == "macro_rules":
                broken.append(f"{path} defines a macro, which the client the suite uses may not, at token {i}")
            if toks[i][1] != "impl" or (i > 0 and toks[i - 1][1] == "::"):
                continue
            generic = toks[i + 1][1] == "<"
            j = match_close(toks, i + 1, "<", ">") + 1 if generic else i + 1
            head = []
            while j < len(toks) and toks[j][1] not in ("{", ";", "where"):
                head.append(toks[j])
                j += 1
            words = [x[1] for x in head]
            if "for" in words:
                at_for = words.index("for")
                impls.append((path, i, generic, head[:at_for], head[at_for + 1 :]))
    for root in sorted(END_LOOK_TYPES):
        if len(types.get(root, [])) != 1:
            broken.append(f"the look after the quiet phase holds {root}, which the suite must define once, as a type of its own, and defines {len(types.get(root, []))} times")
    # The walk, from the look's own types to every type of the suite they name, through every definition the suite has
    # of each name. Behind a `dyn` of the suite's own trait, every type that implements it, which may only be a struct or
    # enum of the suite, by a plain impl in a suite file; a `dyn` of any other trait is refused.
    seen_types, seen_traits, todo = set(), set(), sorted(END_LOOK_TYPES)
    while todo:
        name = todo.pop()
        if name in seen_types:
            continue
        seen_types.add(name)
        for path, at, shape, kind_of in types.get(name, []):
            for k, (kind, t, _) in enumerate(shape):
                # A lifetime is a token of its own here (`'a`, `'static`, `'_`), as `tokens_of` reads one.
                if (kind == "p" and t.startswith("'")) or t in ("&", "*"):
                    broken.append(f"{path}: {name}, which the look after the quiet phase holds, takes a lifetime, a reference or a pointer ({t}) at token {at}")
                    break
                if kind == "id" and t in SIM_HANDLES:
                    broken.append(f"{path}: {name}, which the look after the quiet phase holds, names the simulator's {t} at token {at}")
                    break
                # A type parameter, which a use could fill with anything.
                if k == 0 and t == "<":
                    broken.append(f"{path}: {name}, which the look after the quiet phase holds, takes a type parameter at token {at}")
                    break
                if kind == "id" and t == "dyn":
                    trait, why = suite_trait_of(shape[k + 1 :], traits, every_outside, bool(outside_globs))
                    if why:
                        broken.append(f"{path}: {name}, which the look after the quiet phase holds, holds a dyn {why}, so what it holds can't be read here, at token {at}")
                        break
                    if trait not in seen_traits:
                        seen_traits.add(trait)
                        for where, i, generic, of, target in impls:
                            # An impl of a trait by this name, wherever its path starts: the suite's, or one that
                            # shares its name, which is refused below as well unless it is a plain suite one.
                            if last_name(of) != trait:
                                continue
                            plain = (len(target) >= 1 and all(x[0] == "id" or x[1] == "::" for x in target)
                                     and target[-1][0] == "id")
                            named = target[-1][1] if target else ""
                            # The target is the suite's own type: a path into the suite (super::, self::,
                            # crate::suite::), or one name its file takes in from nowhere outside the suite.
                            steps = [x[1] for x in target if x[0] == "id"]
                            into_suite = (steps[:1] in (["super"], ["self"]) or steps[:2] == ["crate", "suite"]
                                          if len(steps) > 1 else named not in outside_names.get(where, set()))
                            plain = plain and into_suite
                            defined = [d for d in types.get(named, []) if d[3] in ("struct", "enum")]
                            if not where.startswith(SUITE + "/"):
                                broken.append(f"{where} implements the suite's {trait}, whose trait objects the look holds, outside the suite, at token {i}")
                            elif generic:
                                broken.append(f"{where} implements the suite's {trait} for every type of a kind (a blanket impl), at token {i}")
                            elif not plain or not defined:
                                shown = " ".join(x[1] for x in target)
                                broken.append(f"{where} implements the suite's {trait} for {shown}, which is no struct or enum of the suite, at token {i}")
                            else:
                                todo.append(named)
                    continue
                if kind == "id" and t in types:
                    todo.append(t)
    return broken


def suite_trait_of(toks, traits, outside, globbed):
    """The suite trait a `dyn` names, by its whole path, or why it names none: a path that leaves the suite, a name some
    suite file takes in from outside (which `self::` or `super::` could reach as well), or one the suite does not
    define."""
    path, k = [], 0
    while k < len(toks) and toks[k][0] == "id":
        path.append(toks[k][1])
        if k + 1 < len(toks) and toks[k + 1][1] == "::":
            k += 2
        else:
            break
    if not path:
        return "", "with no trait named"
    name = path[-1]
    if len(path) > 1 and not (path[0] in ("super", "self") or path[:2] == ["crate", "suite"]):
        return name, f"{'::'.join(path)}, a trait from outside the suite"
    if name in outside or globbed:
        return name, f"{'::'.join(path)}, a name a suite file takes in from outside the suite"
    if name not in traits:
        return name, f"{name}, a trait the suite does not define"
    return name, ""

def run_fault_free(root):
    disk, base = Disk(root), AtBase(root)
    now, then = fault_free(disk), fault_free(base)
    refused = suite_rules(disk, now)
    for why in refused:
        print(f"suite: {why}")
    if refused:
        return 1
    ids = set(disk.read("promises/ids.txt").split())
    rows = {}
    broken = 0
    for line in list_lines(disk, "fault-free.txt"):
        parts = [p.strip() for p in line.split("|")]
        head = parts[0].split()
        if len(parts) != 3 or len(head) != 4 or not head[3].isdigit():
            print(f"{HERE}/fault-free.txt: a row is `<file> <function> <kind> <count> | <SPEC ID or owed> | <why>`: {line}")
            broken = 1
            continue
        key = tuple(head[:3])
        if key in rows:
            print(f"{HERE}/fault-free.txt names {' '.join(key)} twice")
            broken = 1
        rows[key] = (int(head[3]), parts[1], parts[2])
    for key, count in sorted(now.items()):
        row = rows.get(key)
        where = " ".join(key)
        if row is None:
            print(f"a phase with no faults and no row in {HERE}/fault-free.txt: {where} ({count})")
            broken = 1
            continue
        listed, spec, why = row
        if count < listed:
            gone = "a listed violation is gone" if spec == "owed" else "a listed phase is gone"
            print(f"{gone} ({listed - count} of {listed}); lower its row's count to {count} in {HERE}/fault-free.txt in the change that removed it: {where}")
            broken = 1
        elif count > listed:
            print(f"a phase with no faults beyond its row: {where} is in the tree {count} times and {HERE}/fault-free.txt says {listed}; make the new one draw faults, or, if it must not, make the row's count {count} with a SPEC ID and why in place of owed")
            broken = 1
        if spec == "owed":
            if then.get(key, 0) < listed:
                print(f"{HERE}/fault-free.txt marks {where} owed {listed} times, but main had it {then.get(key, 0)} times at {BASE[:9]}, and owed rows may only shrink")
                broken = 1
        elif spec not in ids or not why:
            print(f"{HERE}/fault-free.txt: {where} needs a SPEC ID that says why it draws no faults, and its reason: {spec!r}")
            broken = 1
    for key in sorted(set(rows) - set(now)):
        gone = "a listed violation is gone" if rows[key][1] == "owed" else "a listed phase is gone"
        print(f"{gone}; delete its row from {HERE}/fault-free.txt in the change that removed it: {' '.join(key)}")
        broken = 1
    if not broken:
        owed = sum(1 for r in rows.values() if r[1] == "owed")
        print(f"fault-free phases: {len(rows)} rows, {owed} owed from {BASE[:9]}, {sum(now.values())} sites")
    return broken


def run_numbers(root):
    disk, base = Disk(root), AtBase(root)
    now, then = numbers(disk), numbers(base)
    pins = {}
    broken = 0
    for line in list_lines(disk, "numbers.txt"):
        parts = [p.strip() for p in line.split("|")]
        head = parts[0].split()
        if len(parts) != 2 or len(head) != 3:
            print(f"{HERE}/numbers.txt: a pin is `<file> <name> <literals> | base, decision <n> or new: <why>`: {line}")
            broken = 1
            continue
        key = (head[0], head[1])
        if key in pins:
            print(f"{HERE}/numbers.txt pins {' '.join(key)} twice")
            broken = 1
        pins[key] = (head[2], parts[1])
    files_then = base.files_at_base()
    # Keep the original pins and the requirement to pin *every* number in
    # these files, even though their paths in the historical tree differ.
    for old, current in [
        ("crates/temper-sim/src/doorway.rs", "crates/temper-sim/src/ingress.rs"),
        ("crates/temper-sim/src/door_io.rs", "crates/temper-sim/src/egress_io.rs"),
    ]:
        if old in files_then:
            files_then.add(current)
            then.update({(current, name): v for (path, name), v in then.items() if path == old})
    for key, value in sorted(now.items()):
        where = " ".join(key)
        pin = pins.get(key)
        if pin is None:
            # A file new since BASE needs no pins, but the rebuilt suite (decision 189) does from its first commit:
            # every number there comes from production or is a storm draw, and its pin says which.
            if key[0] not in files_then and not key[0].startswith(SUITE + "/"):
                continue
            print(f"a number with no pin in {HERE}/numbers.txt: {where} {value}")
            broken = 1
            continue
        pinned, said = pin
        if pinned != value:
            print(f"{where} is {value} and its pin says {pinned}: a change takes a decision row in its pin")
            broken = 1
        if said == "base":
            if then.get(key) != pinned:
                print(f"{HERE}/numbers.txt pins {where} at {pinned} as main held it at {BASE[:9]}, where it was {then.get(key, 'not there')}: a change takes `decision <n>`")
                broken = 1
        elif said.startswith("new:"):
            if key in then or not said[4:].strip():
                print(f"{HERE}/numbers.txt: {where} was there at {BASE[:9]}, so a change takes `decision <n>`, not `new:`, and `new:` says why")
                broken = 1
        elif not re.fullmatch(r"decision \d+[a-z]?( \([a-z0-9]+\))?(;.*)?", said):
            print(f"{HERE}/numbers.txt: {where}'s pin says {said!r}, which is not base, decision <n> or new: <why>")
            broken = 1
    for key in sorted(set(pins) - set(now)):
        print(f"a pinned number is gone; delete its row from {HERE}/numbers.txt in the change that removed it: {' '.join(key)}")
        broken = 1
    if not broken:
        print(f"dst numbers: {len(now)} pinned, none changed without a decision row")
    return broken


def write_lists(root):
    """`guards.py write <root>`: the lists as main holds them at BASE, for the commit that first lands them."""
    base = AtBase(root)
    with open(os.path.join(root, HERE, "copies.txt"), "w", encoding="utf-8") as f:
        f.write(f"# Copies of production in crates/temper-sim, crates/temper-scenarios and scenarios/ on main at {BASE[:9]} (decision 183). Only shrinks.\n")
        for line in sorted(copies(base)):
            f.write(line + "\n")
    with open(os.path.join(root, HERE, "fault-free.txt"), "w", encoding="utf-8") as f:
        f.write(f"# Phases that draw no faults, on main at {BASE[:9]} (decision 183): <file> <function> <kind> <count> | <SPEC ID or owed> | <why>.\n")
        for key, count in sorted(fault_free(base).items()):
            f.write(f"{' '.join(key)} {count} | owed | on main at {BASE[:9]}; inventory E-L21, E-L26 and the sweep\n")
    with open(os.path.join(root, HERE, "numbers.txt"), "w", encoding="utf-8") as f:
        f.write(f"# The numbers of the simulator and the scenarios, pinned as main held them at {BASE[:9]} (decision 183): <file> <name> <literals> | base, decision <n> or new: <why>.\n")
        for key, value in sorted(numbers(base).items()):
            f.write(f"{key[0]} {key[1]} {value} | base\n")


def main():
    if len(sys.argv) != 3:
        fail("usage: guards.py copies|fault-free|numbers|write <root>")
    mode, root = sys.argv[1], sys.argv[2]
    if mode == "write":
        write_lists(root)
        sys.exit(0)
    runs = {"copies": run_copies, "fault-free": run_fault_free, "numbers": run_numbers}
    if mode not in runs:
        fail(f"no mode {mode}")
    sys.exit(runs[mode](root))


if __name__ == "__main__":
    main()
