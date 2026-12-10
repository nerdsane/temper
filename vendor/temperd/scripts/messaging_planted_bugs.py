#!/usr/bin/env python3
"""Plant one Messaging bug at a time in a scratch copy and record which test type notices.

Each test type runs regardless of the others, so the table shows what each one catches alone,
including what nothing catches. A bug the storms miss also gets a soak, which shows whether storms
cannot reach it or only rarely do. Nothing here touches the checkout. For trace validation the
scratch copy's capture commands run the audit in record-only mode and keep the journal of a run
that stopped.

The real network test takes minutes, uses real time and is the only test that runs gRPC. It runs
one bug at a time for every transport bug and for any bug nothing else noticed. Other bugs show
"not run" in that column. A failure there is run a second time before it counts, because other
copies are building beside it.

    python3 scripts/messaging_planted_bugs.py --work DIR [--workers 5] [--soak 1000] [--only SLUG ...]
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import threading

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import messaging_conformance as mc
from planted_bugs import LIMIT, NotBuilt, end_run, must_compile, patch, replace, run_group
from storage_conformance import ROOT, generate

CORE = "crates/messaging/src/core.rs"
WIRE = "crates/messaging/src/wire.rs"
ROUTER = "crates/messaging/src/router.rs"
NET = "crates/runtime/src/net.rs"
OWNERSHIP = "crates/ownership/src/actor.rs"
EXECUTION = "crates/execution/src/core.rs"
TIMERS = "crates/timers/src/core.rs"
BIN = "crates/dst/src/bin/temperd-dst.rs"

RULES = "Rule switches from the models, as Rust"
TRANSPORT = "The transport, which only Rust has"
RUST = "Other bugs only Rust can have"
WAKES = "Wakes through the Router"

NEVER_RAN = "SendError::NeverRan(NeverRan::NoConnection)"
SEQUENCE = """self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .expect("message sequence exhausted");
        let sequence = self.next_sequence;
        // A send with no waiter"""
BROKE_FINISH = """self.finish(
                sequence,
                Err(SendError::Unknown("the connection broke".into())),
            );"""
LIMIT_ENDS = """let result = if matches!(y.stage, Stage::Waiting { .. }) {
                    self.reached.hit(Probe::CallerLimitWithAttemptOut);
                    SendError::Unknown(crate::CALLER_LIMIT.into())"""
FULL_WAITS = """if y.helper {
                    self.reached.hit(Probe::MailboxFullWaited);"""
HOOK_ENDS = """self.reached.hit(Probe::RefusalEndsEverySend);
                self.finish(
                    sequence,
                    Err(SendError::NeverRan(NeverRan::Refused(reason))),
                );"""
FENCED_ARM = """self.routes.remove(&actor);
                y.target = None;
                if Self::ends_now(y) {
                    self.reached.hit(Probe::WaitingRefusalEndedCaller);"""
OPEN_FORGETS = """self.conns.remove(&peer);
        self.forget_routes_to(peer);
        let opening"""
BROKE_FORGETS = """self.conns.remove(&peer);
        self.forget_routes_to(peer);
        let waiting"""
STUCK = """let stuck = y.failed_at.is_some_and(|failed| {
            target.node() == Some(failed) || y.opens >= self.config.open_limit
        });"""
REFUSAL_LIMIT_MOVED = """y.refusals += 1;
                if y.refusals >= self.config.refusal_limit {"""
REFUSAL_LIMIT_FULL = """self.routes.remove(&actor);
                if y.refusals >= self.config.refusal_limit || y.may_wait {
                    if y.refusals >= self.config.refusal_limit {"""
STOP_SENDS = """let sequences: Vec<u64> = self.sends.keys().copied().collect();
        for sequence in sequences {
            let Some(y) = self.sends.get(&sequence) else {
                continue;
            };
            let result = if matches!(y.stage, Stage::Waiting { .. }) {
                self.reached.hit(Probe::StopWithAttemptOut);"""
WATCH = """let _ = call(channel, WATCH_PATH, Envelope::default()).await;
            report(Report::Broke { peer, generation });"""
CURRENT = """links
        .get(&peer)
        .is_some_and(|l| l.generation() == generation)"""

# (group, slug, what is wrong, [(file, old, new), ...])
BUGS = [
    (RULES, "resend-after-break", "RESEND_AFTER_BREAK: a broken connection sends the message again", [
        (CORE, BROKE_FINISH, "self.resolve(now, sequence);"),
    ]),
    (RULES, "resend-on-limit", "RESEND_ON_LIMIT: a caller's limit with an attempt out sends another", [
        (CORE, LIMIT_ENDS, """let result = if matches!(y.stage, Stage::Waiting { .. }) {
                    self.reached.hit(Probe::CallerLimitWithAttemptOut);
                    if let Some(y) = self.sends.get_mut(&sequence) {
                        y.wait_until_ms = None;
                    }
                    self.go(now, sequence);
                    continue;"""),
    ]),
    (RULES, "resend-unknown", "RESEND_UNKNOWN: an unknown answer sends the message again", [
        (CORE, "Some(answer::Kind::Unknown(e)) => self.finish(sequence, Err(SendError::Unknown(e))),",
         "Some(answer::Kind::Unknown(_)) => self.go(now, sequence),"),
    ]),
    (RULES, "refuse-after-start", "REFUSE_AFTER_START: a start with an unknown end answers as refused", [
        (WIRE, "Outcome::Unknown(e) => answer::Kind::Unknown(e.clone()),",
         "Outcome::Unknown(_) => answer::Kind::Refused((&RefuseReason::Fenced).into()),"),
    ]),
    (RULES, "reuse-id", "REUSE_ID: every send uses one sequence number", [
        (CORE, SEQUENCE, "self.next_sequence = self.next_sequence.max(1);\n        let sequence = self.next_sequence;\n        // A send with no waiter"),
    ]),
    (RULES, "no-end-on-break", "NO_END_ON_BREAK: a broken connection leaves its waiters waiting", [
        (CORE, BROKE_FINISH, "let _ = sequence;"),
    ]),
    (RULES, "no-refusal-limit", "NO_REFUSAL_LIMIT: refusals never end a send", [
        (CORE, REFUSAL_LIMIT_MOVED, "y.refusals += 1;\n                if y.refusals >= u32::MAX {"),
        (CORE, REFUSAL_LIMIT_FULL, """self.routes.remove(&actor);
                if y.refusals >= u32::MAX || y.may_wait {
                    if y.refusals >= u32::MAX {"""),
    ]),
    (RULES, "accept-anywhere", "ACCEPT_ANYWHERE: a node takes a message whose record names another", [
        (CORE, """let reason = RefuseReason::Moved {
                    node: *node,
                    address: address.clone(),
                };
                self.refuse_arrival(now, id, &reason);""", "let _ = (node, address);\n                self.ask_local(&actor, id, None);"),
    ]),
    (RULES, "keep-route", "KEEP_ROUTE: a fence or a stopping node leaves the route in place", [
        (CORE, FENCED_ARM, """if Self::ends_now(y) {
                    self.reached.hit(Probe::WaitingRefusalEndedCaller);"""),
    ]),
    (RULES, "keep-record-when-full", "KEEP_RECORD_WHEN_FULL: a full node keeps the record that names it", [
        (CORE, "} else if let Some(own) = own {\n                // A full node still named", "} else if let Some(own) = own.filter(|_| false) {\n                // A full node still named"),
    ]),
    (RULES, "retry-with-caller", "RETRY_WITH_CALLER: a send with a caller gets a budget", [
        (CORE, "let budget_ms = retry_ms.or((!has_caller).then_some(self.config.handler_budget_ms));",
         "let budget_ms = retry_ms.or(Some(self.config.handler_budget_ms));"),
    ]),
    (RULES, "no-budget", "NO_BUDGET: a budget never runs out", [
        (CORE, "if y.budget_until_ms.is_none_or(|budget| until_ms > budget) {", "if y.budget_until_ms.is_none() {"),
    ]),
    (RULES, "give-up-blind", "GIVE_UP_BLIND: giving up does not check the record's tag", [
        (OWNERSHIP, "let op = owner_write(&actor, Condition::Matches(etag), &target);",
         "let _ = etag;\n            let op = owner_write(&actor, Condition::Absent, &target);"),
    ]),
    (RULES, "give-up-holds", "GIVE_UP_BLIND: giving up does not check that this node holds nothing", [
        (OWNERSHIP, "} else if self.actors.contains_key(&actor) {\n            self.reached.hit(P::GiveUpWhileHeld);", "} else if self.actors.contains_key(&actor) && false {\n            self.reached.hit(P::GiveUpWhileHeld);"),
    ]),
    (RULES, "give-up-raises-epoch", "GIVE_UP_RAISES_EPOCH: giving up raises the epoch", [
        (OWNERSHIP, "let target = Owner {\n                holder: None,\n                epoch,\n            };\n            let op = owner_write(&actor, Condition::Matches(etag), &target);",
         "let target = Owner {\n                holder: None,\n                epoch: epoch + 1,\n            };\n            let op = owner_write(&actor, Condition::Matches(etag), &target);"),
    ]),
    (RULES, "full-waits-without-budget", "FULL_WAITS_WITHOUT_BUDGET: a full mailbox makes any budgeted send wait", [
        (CORE, FULL_WAITS, "if y.budget_until_ms.is_some() {\n                    self.reached.hit(Probe::MailboxFullWaited);"),
    ]),
    (RULES, "full-ends-helper", "FULL_ENDS_HELPER: a full mailbox ends the helper's send", [
        (CORE, FULL_WAITS, "if y.helper && false {\n                    self.reached.hit(Probe::MailboxFullWaited);"),
    ]),
    (RULES, "hook-waits", "HOOK_WAITS: a failed hook draws on the budget", [
        (CORE, HOOK_ENDS, "self.reached.hit(Probe::RefusalEndsEverySend);\n                self.wait_or_end(now, sequence);"),
    ]),
    (RULES, "no-loaded-limit", "NO_LOADED_LIMIT: a node always says it has room", [
        (EXECUTION, "!self.admitting\n            || self.loaded_count() + self.asked.len() < self.config.loaded_limit",
         "true\n            || self.loaded_count() + self.asked.len() < self.config.loaded_limit"),
    ]),
    (RULES, "pass-without-proof", "PASS_WITHOUT_PROOF: placing moves sends that have an attempt out", [
        (CORE, "Stage::Placing { refused } => Some((*sequence, refused.clone())),\n                _ => None,",
         "Stage::Placing { refused } => Some((*sequence, refused.clone())),\n                Stage::Waiting { target } => Some((*sequence, target.clone())),\n                _ => None,"),
    ]),
    (RULES, "drain-holds-caller", "DRAIN_HOLDS_CALLER: a stopping node's refusal holds a send with a caller", [
        (CORE, FENCED_ARM, """if matches!(reason, RefuseReason::ShuttingDown) && y.budget_until_ms.is_none() {
                    y.budget_until_ms = Some(u64::MAX);
                }
                self.routes.remove(&actor);
                y.target = None;
                if Self::ends_now(y) {
                    self.reached.hit(Probe::WaitingRefusalEndedCaller);"""),
    ]),
    (RULES, "drain-no-budget", "DRAIN_NO_BUDGET: a stopping node's refusal spends no budget", [
        (CORE, FENCED_ARM, """if matches!(reason, RefuseReason::ShuttingDown) && y.budget_until_ms.is_some() {
                    y.budget_until_ms = Some(u64::MAX);
                }
                self.routes.remove(&actor);
                y.target = None;
                if Self::ends_now(y) {
                    self.reached.hit(Probe::WaitingRefusalEndedCaller);"""),
    ]),
    (RULES, "ignore-full-flag", "IGNORE_FULL_FLAG: a full node lets a message wait with no flag", [
        (EXECUTION, "if needs_room && !m.may_wait_for_room && !self.has_room() {", "if needs_room && false && !m.may_wait_for_room && !self.has_room() {"),
    ]),
    (RULES, "wait-first", "WAIT_FIRST: a sender asks to wait with another node showing room", [
        (CORE, ".filter(|l| !y.full.contains(&l.node) && shown_room(l))\n", ".filter(|_| false)\n"),
    ]),
    (RULES, "stop-keeps-sends", "STOP_KEEPS_SENDS: stopping leaves its sends open", [
        (CORE, STOP_SENDS, STOP_SENDS.replace("self.sends.keys().copied().collect()", "self.sends.keys().copied().filter(|_| false).collect()")),
    ]),

    (RULES, "drain-stays-here", "DRAIN_STAYS_HERE: a send its own stopping node refused goes back to that node", [
        (CORE, "Found::Free { own: None } | Found::Absent if !runs_here || y.leaving => {",
         "Found::Free { own: None } | Found::Absent if !runs_here => {"),
    ]),
    (RULES, "keep-old-connection", "KEEP_OLD_CONNECTION: a lease naming a new address leaves the old connection open", [
        (CORE, "&& self.addresses.get(node) != Some(address)\n", "&& false && self.addresses.get(node) != Some(address)\n"),
    ]),

    (TRANSPORT, "failed-call-never-ran", "A failed call counts as proof that nothing ran", [
        (NET, "Err(_) => Report::Broke { peer, generation },", "Err(_) => Report::OpenFailed { peer, generation },"),
    ]),
    (TRANSPORT, "unavailable-never-ran", "A failed call with status Unavailable counts as proof that nothing ran", [
        (NET, "Err(_) => Report::Broke { peer, generation },",
         "Err(s) if s.code() == tonic::Code::Unavailable => Report::OpenFailed { peer, generation },\n                Err(_) => Report::Broke { peer, generation },"),
    ]),
    (TRANSPORT, "broke-says-never-ran", "The core ends waiters on a break with the never-ran error", [
        (CORE, 'Err(SendError::Unknown("the connection broke".into())),', f"Err({NEVER_RAN}),"),
    ]),
    (TRANSPORT, "no-watch", "No Watch call, so nothing hears an idle connection break", [
        (NET, WATCH, "let _ = (channel, report, peer, generation);\n            std::future::pending::<()>().await;"),
    ]),
    (TRANSPORT, "no-windows", "The window settings are gone from both ends", [
        (NET, ".initial_stream_window_size(Some(STREAM_WINDOW))\n            .initial_connection_window_size(Some(CONNECTION_WINDOW))\n", ""),
        (NET, ".initial_stream_window_size(STREAM_WINDOW)\n            .initial_connection_window_size(CONNECTION_WINDOW)\n", ""),
    ]),
    (TRANSPORT, "no-generation-check", "A report about a connection that has gone counts as news", [
        (NET, CURRENT, "let _ = (links, peer, generation);\n    true"),
    ]),
    (TRANSPORT, "reuse-channel", "A channel is used again after it broke", [
        (NET, "self.links.remove(&peer);\n                Some(Input::Broke { peer })", "Some(Input::Broke { peer })"),
        (NET, "pub(crate) fn open(&mut self, peer: u64, address: &str) {\n",
         "pub(crate) fn open(&mut self, peer: u64, address: &str) {\n        if let Some(Link::Open { channel, generation, .. }) = self.links.get(&peer) {\n            (self.report)(Report::Opened { peer, generation: *generation, channel: channel.clone() });\n            return;\n        }\n"),
    ]),
    (TRANSPORT, "lazy-connect", "A lazy channel stands in for an explicit connect", [
        (NET, "Ok(endpoint) => endpoint.connect().await.ok(),", "Ok(endpoint) => Some(endpoint.connect_lazy()),"),
    ]),
    (TRANSPORT, "no-keepalive", "The sender sends no keepalive pings", [
        (NET, ".http2_keep_alive_interval(self.ping_after)\n            .keep_alive_timeout(self.ping_wait)\n            .keep_alive_while_idle(true)\n", ""),
    ]),
    (TRANSPORT, "no-client-cert", "The server does not ask for a client certificate", [
        (NET, ".identity(identity.clone())\n                    .client_ca_root(authority.clone()),", ".identity(identity.clone()),"),
    ]),
    (TRANSPORT, "small-receive-limit", "The server's size limit sits below the 4 MiB message limit", [
        (NET, ".apply_max_message_size_config(Some(largest), Some(usize::MAX));", ".apply_max_message_size_config(Some(largest / 8), Some(usize::MAX));"),
    ]),
    (TRANSPORT, "no-queue-guard", "A flood of arrivals can outrun the core thread's queue", [
        (NET, "if service.queued.fetch_add(1, Ordering::Relaxed) >= service.queue_limit {", "if service.queued.fetch_add(1, Ordering::Relaxed) >= u64::MAX {"),
    ]),

    (RUST, "limit-says-never-ran", "A caller's limit with an attempt out says never-ran", [
        (CORE, "SendError::Unknown(crate::CALLER_LIMIT.into())", NEVER_RAN),
    ]),
    (RUST, "stop-says-never-ran", "Stopping with an attempt out says never-ran", [
        (CORE, 'SendError::Unknown("this node stopped".into())', NEVER_RAN),
    ]),
    (RUST, "empty-says-never-ran", "An empty answer says never-ran", [
        (CORE, 'self.finish(sequence, Err(SendError::Unknown("an empty answer".into())));', f"self.finish(sequence, Err({NEVER_RAN}));"),
    ]),
    (RUST, "handler-error-is-ok", "A handler's error goes back as a reply", [
        (WIRE, "Outcome::HandlerError(e) => answer::Kind::HandlerError(e.clone()),", "Outcome::HandlerError(_) => answer::Kind::Ok(vec![]),"),
    ]),
    (RUST, "fenced-reads-as-full", "A fence decodes as a full node", [
        (WIRE, "Ok(Reason::Fenced) => RefuseReason::Fenced,", "Ok(Reason::Fenced) => RefuseReason::AtCapacity,"),
    ]),
    (RUST, "overloaded-reads-as-full", "A node over its arrival limit says it is full", [
        (WIRE, "RefuseReason::Overloaded => plain(Reason::Overloaded),", "RefuseReason::Overloaded => plain(Reason::AtCapacity),"),
    ]),
    (RUST, "no-size-limit", "A sender does not check a message's size", [
        (CORE, "if body.len() > self.config.max_message_bytes {", "if body.len() > usize::MAX - 1 {"),
    ]),
    (RUST, "no-peer-limit", "No limit on sends waiting for a peer", [
        (CORE, "let limit = if y.wake {\n                    self.config.peer_waiting_limit.div_ceil(2)\n                } else {\n                    self.config.peer_waiting_limit\n                };",
         "let limit = usize::MAX;"),
    ]),
    (RUST, "no-arrival-limit", "No limit on arrivals waiting for a lookup", [
        (CORE, "if !local.holds && self.held >= self.config.arrival_limit {", "if !local.holds && self.held >= usize::MAX {"),
    ]),
    (RUST, "answer-for-any-process", "An answer to an earlier process counts", [
        (CORE, "if id.sender == self.process {\n                    self.answered", "if id.sender.node == self.process.node {\n                    self.answered"),
    ]),
    (RUST, "answer-at-any-stage", "An answer counts with no attempt out", [
        (CORE, "if !matches!(y.stage, Stage::Waiting { .. }) {\n            return;\n        }\n        match answer.kind {", "match answer.kind {"),
    ]),
    (RUST, "no-open-limit", "An open has no time limit in the core", [
        (CORE, "if since_ms.saturating_add(self.config.open_ms) <= now.mono_ms =>", "if since_ms.saturating_add(self.config.open_ms) <= now.mono_ms && false =>"),
    ]),
    (RUST, "lease-copy-forever", "The copy of the leases never goes stale", [
        (CORE, "if now.mono_ms < self.leases_until_ms {", "if self.leases_until_ms > 0 {"),
    ]),
    (RUST, "pick-refused-node", "Placing can pick the node that refused", [
        (CORE, ".filter(|l| !y.full.contains(&l.node) && shown_room(l))\n", ".filter(|l| shown_room(l))\n"),
    ]),
    (RUST, "pick-dead-node", "Placing can pick a node with an expired lease", [
        (CORE, "let live = || self.leases.iter().filter(|l| l.expires_ms > now.wall_ms);", "let live = || self.leases.iter().filter(|_| true);"),
    ]),
    (RUST, "pick-fullest", "Placing picks the node with the least room", [
        (CORE, "self.config.loaded_limit.saturating_sub(l.loaded),\n", "l.loaded,\n"),
    ]),
    (RUST, "leaves-while-named-here", "A send its own stopping node refused leaves while the record still names that node", [
        (CORE, "Found::Free { own: None } | Found::Absent if !runs_here || y.leaving => {", "Found::Free { .. } | Found::Absent if (!matches!(found, Found::Free { own: Some(_) }) && !runs_here) || y.leaving => {"),
    ]),
    (RUST, "stopping-peer-not-skipped", "The picker goes back to another node that refused as shutting down", [
        (CORE, "y.cannot\n                            .insert(refused_target.node().unwrap_or(self.process.node));\n                        y.leaving", "y.leaving"),
    ]),
    (RUST, "replace-keeps-waiters", "Replacing a connection leaves its waiters waiting", [
        (CORE, "self.reached.hit(Probe::AddressChanged);\n            self.broke(now, *node);", "self.reached.hit(Probe::AddressChanged);\n            self.conns.remove(node);\n            self.forget_routes_to(*node);"),
    ]),
    (RUST, "older-address-replaces", "An older address held by a send counts as the connection's", [
        (CORE, "Some(Conn::Open) => self.transmit(sequence, node, address),", "Some(Conn::Open) => {\n                        self.addresses.insert(node, address.clone());\n                        self.transmit(sequence, node, address);\n                    }"),
    ]),
    (RUST, "lapsed-lease-names-owner", "A lookup trusts a record whose holder's lease has lapsed", [
        (CORE, "Ok(Some((lease, _))) if lease.expires_ms > now.wall_ms => Found::Named {", "Ok(Some((lease, _))) => Found::Named {"),
    ]),
    (RUST, "failed-read-is-free", "A failed record read counts as no owner", [
        (CORE, "Err(_) => self.found(now, &actor, Found::Failed),", "Err(_) => self.found(now, &actor, Found::Free { own: None }),"),
    ]),
    (RUST, "failed-open-keeps-route", "A failed open leaves the route in place", [
        (CORE, OPEN_FORGETS, "self.conns.remove(&peer);\n        let opening"),
    ]),
    (RUST, "break-keeps-route", "A broken connection leaves the route in place", [
        # `open_failed` forgets the routes too, so taking the line out of `broke` alone changes nothing.
        (CORE, BROKE_FORGETS, "self.conns.remove(&peer);\n        let waiting"),
        (CORE, """        // Nothing has left for a send still waiting to open.
        self.open_failed(now, peer);
""", """        // Nothing has left for a send still waiting to open.
        let routes = self.routes.clone();
        self.open_failed(now, peer);
        self.routes = routes;
"""),
    ]),
    (RUST, "no-shared-lookup", "Every message takes its own lookup", [
        (CORE, "let starting = !self.lookups.contains_key(actor);", "let starting = true;"),
    ]),
    (RUST, "no-hold-behind-write", "A message passes a give-up still being written", [
        (CORE, "let writing = self.giving.contains_key(&actor);", "let writing = false;"),
        (CORE, "if self.giving.contains_key(actor) {\n                self.hold_behind_write(now, actor, id);", "if false {\n                self.hold_behind_write(now, actor, id);"),
    ]),
    (RUST, "moved-here-goes-out", "A refusal naming this node is treated as any other peer", [
        (CORE, "if *node == self.process.node {\n                    self.reached.hit(Probe::MovedHere);", "if *node == u64::MAX {\n                    self.reached.hit(Probe::MovedHere);"),
    ]),
    (RUST, "no-stuck-check", "Failed opens never end a send", [
        (CORE, STUCK, "let stuck = false;"),
    ]),
    (RUST, "no-doubling", "The delay does not double", [
        (CORE, ".saturating_mul(2)\n            .min(self.config.most_delay_ms);", ".saturating_mul(1)\n            .min(self.config.most_delay_ms);"),
    ]),
    (RUST, "no-delay-cap", "The delay has no upper limit", [
        (CORE, ".saturating_mul(2)\n            .min(self.config.most_delay_ms);", ".saturating_mul(2);"),
    ]),
    (RUST, "flag-stays-home", "The flag to wait for room does not reach the wire", [
        (CORE, "may_wait_for_room: y.may_wait,\n            kind:", "may_wait_for_room: false,\n            kind:"),
    ]),

    (WAKES, "wake-as-body", "A wake crosses the network as a message", [
        (CORE, "envelope::Kind::Wake(y.body.clone())", "envelope::Kind::Body(y.body.clone())"),
    ]),
    (WAKES, "wake-waits-for-room", "A wake with no node showing room waits on the full node", [
        (CORE, "Pick::NoRoom(_) if y.wake => {", "Pick::NoRoom(_) if y.wake && false => {"),
    ]),
    (WAKES, "wake-not-placed", "A refused wake does not look for another node", [
        (CORE, REFUSAL_LIMIT_FULL, """self.routes.remove(&actor);
                if y.refusals >= self.config.refusal_limit || y.may_wait || y.wake {
                    if y.refusals >= self.config.refusal_limit {"""),
    ]),
    (WAKES, "wake-has-budget", "A wake spends a budget in place of leaving it to the next scan", [
        (CORE, "budget_until_ms: None,\n            helper: false,\n            wake: true,", "budget_until_ms: Some(now.mono_ms + 20_000),\n            helper: false,\n            wake: true,"),
    ]),
    (WAKES, "wake-goes-home", "A scan's wake goes to this node's engine and never to the network", [
        (ROUTER, "self.todo.push_back(Todo::Wake {\n                    actor: actor.clone(),\n                    entry: entry.clone(),\n                });",
         "self.todo.push_back(Todo::Engine(EngineInput::Wake {\n                    actor: actor.clone(),\n                    entry: entry.clone(),\n                }));"),
    ]),
    (WAKES, "wake-before-lease-silent", "A wake before the lease says nothing", [
        (TIMERS, "self.out.push(Effect::WakeDropped(actor));", "let _ = actor;"),
    ]),
    (WAKES, "wake-taken-silent", "A wake that reached a loaded actor says nothing", [
        (TIMERS, "self.out.push(Effect::WakeTaken(actor));", "let _ = actor;"),
    ]),
    (WAKES, "wake-claimed-silent", "A wake that claimed its actor says nothing", [
        (EXECUTION, "if std::mem::take(&mut s.woken) {\n                        self.out.push(Effect::WakeClaimed(a.actor));\n                    }", "s.woken = false;"),
    ]),
    (WAKES, "wake-refused-silent", "A refused wake says nothing to its sender", [
        (CORE, "self.reached.hit(Probe::WakeRefused);\n                self.wake_answer(now, &actor, &(&RefuseReason::Fenced).into());", "self.reached.hit(Probe::WakeRefused);\n                let _ = actor;"),
    ]),
    (WAKES, "wake-moved-fenced", "A wake that found another owner does not follow it", [
        (CORE, "let reason = RefuseReason::Moved { node, address };\n", "let _ = (node, address);\n                let reason = RefuseReason::Fenced;\n"),
    ]),
    (WAKES, "wake-answers-one", "Only the first wake waiting on an actor hears how it ended", [
        (CORE, "for id in self.wakes.remove(actor).unwrap_or_default() {", "for id in self.wakes.remove(actor).unwrap_or_default().into_iter().take(1) {"),
    ]),
    (WAKES, "stop-forgets-wakes", "Stopping leaves its wakes unanswered", [
        (CORE, "for actor in actors {\n            self.wake_answer(now, &actor, &answer);\n        }", "let _ = (actors, answer);"),
    ]),
]

# A journal of a run that stopped still has to be written. Every other test keeps its rules on.
HARNESS = [
    (BIN, "c.audit.record_only = fault.is_some();\n    c.record_messaging_observations()?;", "c.audit.record_only = true;\n    c.record_messaging_observations()?;"),
]

JOURNALS = 12
TIME_LIMIT = 300
TRACES = 30
DEPTH = 70
# The tests that run gRPC, one at a time.
NETWORK = threading.Lock()


class Copy:
    """A scratch checkout with its own build directory."""

    def __init__(self, work, index):
        self.root = work / f"copy-{index}"
        shutil.rmtree(self.root, ignore_errors=True)
        shutil.copytree(ROOT, self.root, ignore=shutil.ignore_patterns("target", ".git", ".claude", "__pycache__"))
        patch(self.root, HARNESS)
        self.env = dict(os.environ, CARGO_TARGET_DIR=str(self.root / "target"), CARGO_TERM_COLOR="never")
        self.binary = self.root / "target" / "debug" / "temperd-dst"

    def run(self, *args, timeout=LIMIT):
        return run_group(args, self.root, self.env, timeout)

    def cargo_test(self, *selection):
        p = self.run("cargo", "test", "--no-fail-fast", *selection)
        self.last_output = (p.stdout + p.stderr) if p is not None else ""
        if p is None:
            return f"no result in {LIMIT} s"
        if not p.returncode:
            return None
        must_compile(p)
        failed = sorted({line.split()[1] for line in p.stdout.splitlines() if line.startswith("test ") and line.endswith("FAILED")})
        if failed:
            return f"{len(failed)}: {', '.join(failed[:4])}"
        return "\n".join((p.stdout + p.stderr).splitlines()[-3:])[:300]

    def unit(self):
        return self.cargo_test("-p", "temperd-messaging", "-p", "temperd-execution", "-p", "temperd-ownership", "-p", "temperd-timers",
                               "-p", "temperd-runtime", "--lib", "--test", "core", "--", "--test-threads=1")

    def written(self):
        return self.cargo_test("-p", "temperd-dst", "--test", "messaging", "--test", "wakes", "--test", "ownership", "--", "--test-threads=1")

    def storm(self):
        return self.cargo_test("-p", "temperd-dst", "--test", "messaging_storm", "--test", "wakes_storm", "--", "--test-threads=1")

    def soak(self, seeds):
        build = self.run("cargo", "build", "--release", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        binary = self.root / "target" / "release" / "temperd-dst"
        for command, steps in (("soak-messaging", 1500), ("soak-wakes", 2000)):
            p = self.run(binary, command, seeds, steps, timeout=2 * LIMIT)
            if p is None:
                return f"{command}: no result in {2 * LIMIT} s"
            if p.returncode:
                lines = p.stderr.strip().splitlines()
                found = next((line for line in lines if line.startswith("seed ") or line.startswith('Error: "seed')), lines[-1] if lines else "failed")
                return f"{command}: {found}"[:240]
        return None

    def network(self):
        """The gRPC tests, alone among the network tests. A failure has to happen twice."""
        selection = ["-p", "temperd-runtime", "--test", "messaging", "--profile", "timed", "--", "--test-threads=1"]
        build = self.run("cargo", "test", "--no-run", *selection[:-2])
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        with NETWORK:
            first = self.cargo_test(*selection)
            return first and self.cargo_test(*selection)

    def model_based(self, traces):
        p = self.run(self.binary, "drive-messaging", *traces, timeout=TIME_LIMIT)
        if p is None:
            return f"no result in {TIME_LIMIT} s"
        if p.returncode:
            return p.stderr.strip().splitlines()[-1][:220]
        return None

    def journals(self, out):
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        rejected, unreadable, first, total = 0, 0, None, 0
        for name in [*mc.SCHEDULES, *range(JOURNALS)]:
            total += 1
            path = out / f"{name}.observations.json"
            self.run(self.binary, "capture-messaging", name, out / f"{name}.schedule.json", path, timeout=TIME_LIMIT)
            if not path.exists():
                unreadable += 1
                continue
            try:
                facts = json.loads(path.read_text())["observations"]
            except (ValueError, KeyError) as e:
                unreadable += 1
                first = first or f"{name}: journal unreadable: {e}"
                continue
            if first is None:
                at = mc.MODEL.smallest_rejected(out / str(name), facts)
                if at is not None:
                    rejected += 1
                    first = f"{name}: fact {at}: {facts[at]}"
            elif not mc.MODEL.accepted(out / str(name), facts):
                rejected += 1
        if rejected:
            return f"{rejected}/{total}: {first}"
        if unreadable:
            return f"no fact rejected; {unreadable}/{total} runs left no readable journal: {first or ''}"
        return None

    def storm_and_probes(self):
        """A storm test that fails only at its exact list of probes saw a run change, and the audit
        saw nothing wrong. Any change of behavior can do that, so it is recorded on its own."""
        storm = self.storm()
        if storm and storm.startswith("1:") and "probes never taken" in self.last_output:
            return {"storm": None, "probe_list": storm}
        return {"storm": storm, "probe_list": None}

    def gates(self, traces, out, soak_seeds, group):
        build = self.run("cargo", "build", "-p", "temperd-dst", "--bins")
        if build is None or build.returncode:
            raise NotBuilt(build.stderr[-1500:] if build else "no result")
        found = {
            "unit": self.unit(),
            "written": self.written(),
            **self.storm_and_probes(),
            "model_based": self.model_based(traces),
            "trace_validation": self.journals(out),
        }
        found["soak"] = self.soak(soak_seeds) if soak_seeds and not found["storm"] else None
        if group == TRANSPORT or not any(found.values()):
            found["network"] = self.network()
        else:
            found["network"] = "not run"
        return found


def traces(work):
    out = work / "traces"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    return generate("messaging_mbt", TRACES, DEPTH, 0x4d5347, out / "mbt")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--workers", type=int, default=5)
    p.add_argument("--soak", type=int, default=1000)
    p.add_argument("--only", nargs="*")
    p.add_argument("--check-patterns", action="store_true", help="only check that each patch's text still matches, which says nothing about whether it compiles")
    args = p.parse_args()
    args.work = args.work.resolve()
    chosen = [b for b in BUGS if not args.only or b[1] in args.only]
    # Every pattern must match before anything slow starts.
    for _, slug, _, edits in chosen:
        text = {}
        for name, old, new in edits:
            text[name] = replace(text.get(name, (ROOT / name).read_text()), old, new, f"{slug}: {name}")
    for name, old, _ in HARNESS:
        replace((ROOT / name).read_text(), old, "", name)
    if args.check_patterns:
        print(f"all {len(chosen)} patches match; only a run shows that they compile")
        return
    args.work.mkdir(parents=True, exist_ok=True)
    schedule = traces(args.work)

    free = queue.Queue()
    for i in range(args.workers):
        free.put(Copy(args.work, i))
    lock = threading.Lock()
    results = args.work / "results.jsonl"

    not_built = []

    def record(entry):
        with lock:
            with results.open("a") as f:
                f.write(json.dumps(entry) + "\n")
            print(entry["slug"], {k: v for k, v in entry["found"].items() if v and v != "not run"} or "NOTHING NOTICED", flush=True)

    def baseline():
        copy = free.get()
        found = copy.gates(schedule, args.work / "journals-baseline", args.soak, TRANSPORT)
        free.put(copy)
        if any(found.values()):
            raise SystemExit(f"the unchanged code does not pass: {found}")
        record({"group": "", "slug": "baseline", "found": found})

    def plant(bug):
        group, slug, what, edits = bug
        copy = free.get()
        originals = {name: (copy.root / name).read_text() for name, _, _ in edits}
        try:
            patch(copy.root, edits)
            found = copy.gates(schedule, args.work / f"journals-{slug}", args.soak, group)
            record({"group": group, "slug": slug, "what": what, "found": found})
        except NotBuilt as e:
            not_built.append(slug)
            print(f"{slug} NOT MEASURED, it did not build:\n{e}", flush=True)
        finally:
            for name, text in originals.items():
                (copy.root / name).write_text(text)
            free.put(copy)

    baseline()
    with ThreadPoolExecutor(args.workers) as pool:
        list(pool.map(plant, chosen))
    end_run(not_built, len(chosen))


if __name__ == "__main__":
    main()
