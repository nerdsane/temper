#!/usr/bin/env python3
"""Plant one bug at a time in the actor layer, in a scratch copy, and record which checks notice it.

The list covers `crates/macros`, `crates/temperd`, `crates/testing` and the deploy rules in Messaging. Each check runs regardless
of the others, so the table shows what each catches alone, including what nothing catches, and a bug nothing notices is a finding.
Nothing here touches the checkout.

    compiler    a test program stopped compiling, with the library itself still building
    compile     scripts/api_compile_tests.py, for the macro's bugs
    unit        the library tests of temperd, Messaging, ownership, Execution and timers
    written     the schedules and the other tests that need no real time
    lower       Messaging's own simulator tests and storms, for bugs in the layers under the API
    storm       the typed storms, one release and two
    probe_list  a storm that failed only at its exact list of probes: the run changed and its audit saw nothing, so not a catch
    soak        for a bug the storms miss, more seeds of each
    model_based traces of Model 1 followed by a real cluster
    journals    journals of real runs replayed through Model 1
    real        the tests on real threads and gRPC, one bug at a time, and a failure counts only if it happens twice

The last three take the longest, or say nothing of a second release, so some groups skip them. Any bug nothing else noticed gets
all of them. A test past its time limit shows as hung, which is not counted as a catch.

    python3 scripts/actor_planted_bugs.py --work DIR [--workers 4] [--test-jobs 3] [--soak 1000] [--only SLUG ...]
    python3 scripts/actor_planted_bugs.py --check-patterns       every patch's text still matches
    python3 scripts/actor_planted_bugs.py --work DIR --check-build    every patched library compiles, on one copy
    python3 scripts/actor_planted_bugs.py --work DIR --tally     the table of a finished run

Needs Quint on the path. Run it with `ulimit -Sn 524288`, because the real-thread tests open many files.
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
import actor_conformance as ac
from planted_bugs import NotBuilt, end_run, patch, replace, run_group
from storage_conformance import ROOT, fixed_schedules, generate

MACROS = "crates/macros/src/lib.rs"
FRAME = "crates/temperd/src/frame.rs"
DELIVERY = "crates/temperd/src/delivery.rs"
REQUESTS = "crates/temperd/src/requests.rs"
DISPATCH = "crates/temperd/src/dispatch.rs"
CTX = "crates/temperd/src/ctx.rs"
ADDRESS = "crates/temperd/src/address.rs"
SYSTEM = "crates/temperd/src/system.rs"
LIB = "crates/testing/src/lib.rs"
STORM = "crates/testing/src/storm.rs"
TURN = "crates/testing/src/turn.rs"
CORE = "crates/messaging/src/core.rs"
WIRE = "crates/messaging/src/wire.rs"
ROUTER = "crates/messaging/src/router.rs"
RUNTIME = "crates/runtime/src/lib.rs"
LEASE = "crates/ownership/src/lease.rs"
BOOT = "crates/ownership/src/boot.rs"

G_MACRO = "The attribute"
G_FRAME = "Frames and what they decode to"
G_REQUESTS = "Requests and Responses"
G_DISPATCH = "Dispatch"
G_CTX = "Ctx"
G_SYSTEM = "System, ready, stopped and the boot counter"
G_DEPLOY = "The deploy rules in Messaging"
G_TESTING = "The test harness and its audit"

# A check that says nothing of a second release or of `System` isn't run on these, unless nothing else notices.
NO_MODEL_1 = {G_SYSTEM, G_DEPLOY, G_TESTING}
REAL_FIRST = {G_SYSTEM, G_DEPLOY}
LOWER_FIRST = {G_DEPLOY}

ACTIVATE_BACK = """let built = A::activate(&mut ctx).await;
        *inner = ctx.into_inner();"""
HANDLER_BACK = """let result = self.0.dispatch(tag, incoming, &mut ctx).await;
            *inner = ctx.into_inner();"""
STOP_TAIL = """node.take(event);
        if let Some(why) = stopped {"""
ANSWERS = """while let Ok(event) = events.try_recv() {
                node.take(event);
            }
"""
FULL_INSERT = """y.full
                    .insert(refused_target.node().unwrap_or(self.process.node));"""
CANNOT_INSERT = """y.cannot
                    .insert(refused_target.node().unwrap_or(self.process.node));"""
WAIT_ARM = """| RefuseReason::Overloaded
            | RefuseReason::WrongRelease => {"""
GIVE_UP_ARM = """self.reached.hit(Probe::CannotRunGaveUp);
                self.give_up(actor, id, own, RefuseReason::CannotRun);"""
LISTED = """l.actor_types.is_empty()
                || actor_type.is_none_or(|t| l.actor_types.iter().any(|listed| listed == t))"""
NO_NODE_WAIT = """self.reached.hit(Probe::NoCapableWaited);
                    y.cannot.clear();"""
HELD_CHECK = """if lacks.is_some() {
            self.reached.hit(Probe::WrongReleaseRefused);"""

# (group, slug, what is wrong, [(file, old, new), ...])
BUGS = [
    (G_MACRO, "macro-drops-handler", "The table of handlers drops the last item on the list", [
        (MACROS, "let arms = args.handles.iter().map(|ty| {", "let arms = args.handles.iter().take(args.handles.len() - 1).map(|ty| {"),
    ]),
    (G_MACRO, "macro-drops-tag", "The list of names drops the first item", [
        (MACROS, "let tags = args.handles.iter().map(|ty| {", "let tags = args.handles.iter().skip(1).map(|ty| {"),
    ]),
    (G_MACRO, "macro-twice-allowed", "An item on the list twice is not reported", [
        (MACROS, "if !seen.insert(tokens(ty)) {", "if false && !seen.insert(tokens(ty)) {"),
    ]),
    (G_MACRO, "macro-slash-allowed", "A name may hold a slash", [
        (MACROS, "|| *c == '-' || *c == '_'))", "|| *c == '-' || *c == '_' || *c == '/'))"),
    ]),
    (G_MACRO, "macro-long-name", "A name may be any length", [
        (MACROS, "if name.len() > MOST_NAME_BYTES {", "if false && name.len() > MOST_NAME_BYTES {"),
    ]),
    (G_MACRO, "macro-empty-name", "A name may be empty", [
        (MACROS, "if name.is_empty() {", "if false && name.is_empty() {"),
    ]),
    (G_MACRO, "macro-empty-list", "An empty list is not reported", [
        (MACROS, "if args.handles.is_empty() {", "if false && args.handles.is_empty() {"),
    ]),
    (G_MACRO, "macro-state-version", "The attribute ignores `state_version`", [
        (MACROS, ".map_or_else(|| quote!(0), |v| v.to_token_stream());", ".map_or_else(|| quote!(0), |_| quote!(0));"),
    ]),
    (G_MACRO, "macro-name-from-type", "The name comes from the Rust type, so a rename loses every actor", [
        (MACROS, "const NAME: &'static str = #name;", "const NAME: &'static str = ::core::stringify!(#ident);"),
    ]),
    (G_MACRO, "macro-unknown-is-ok", "The table's last line treats an unknown name as a success", [
        (MACROS, '::core::result::Result::Err(::std::format!("{} has no handler for {tag}", #name))', "::core::result::Result::Ok(::std::vec![])"),
    ]),
    (G_MACRO, "macro-output-dropped", "A handler's reply is not encoded", [
        (MACROS, """return ::core::result::Result::Ok(<#ty as ::temperd::Delivery>::encode_output(
                    &<Self as ::temperd::Handler<#ty>>::handle(self, delivery, ctx).await?,
                ));""", """let _ = <#ty as ::temperd::Delivery>::encode_output(
                    &<Self as ::temperd::Handler<#ty>>::handle(self, delivery, ctx).await?,
                );
                return ::core::result::Result::Ok(::std::vec![]);"""),
    ]),

    (G_FRAME, "frame-byte-order", "Frames write their length in the other byte order, which saved timers hold", [
        (FRAME, "out.extend_from_slice(&length.to_be_bytes());", "out.extend_from_slice(&length.to_le_bytes());"),
        (FRAME, "let length = usize::from(u16::from_be_bytes(*length));", "let length = usize::from(u16::from_le_bytes(*length));"),
    ]),
    (G_FRAME, "frame-short-unchecked", "A frame shorter than its length panics", [
        (FRAME, "if rest.len() < length {", "if false && rest.len() < length {"),
    ]),
    (G_FRAME, "tag-timer-as-message", "A timer's payload has a message's name", [
        (FRAME, 'const TIMER: &str = "t:";', 'const TIMER: &str = "m:";'),
    ]),
    (G_FRAME, "tag-response-as-message", "A Response has its message's name", [
        (FRAME, 'const RESPONSE: &str = "r:";', 'const RESPONSE: &str = "m:";'),
    ]),
    (G_FRAME, "kind-numbers-swapped", "The numbers of two Response kinds change places", [
        (FRAME, "HandlerFailed = 2,", "HandlerFailed = 3,"),
        (FRAME, "NeverRan = 3,", "NeverRan = 2,"),
    ]),
    (G_FRAME, "response-fields-swapped", "A Response's label and error change places", [
        (REQUESTS, """label: label.to_owned(),
        kind: kind as i32,
        reply,
        error,""", """label: error,
        kind: kind as i32,
        reply,
        error: label.to_owned(),"""),
    ]),
    (G_FRAME, "unspecified-never-ran", "A kind this build can't name reads as never-ran", [
        (DELIVERY, """frame::ResponseKind::NeverRan => Err(RequestError::NeverRan(frame.error)),""",
         """frame::ResponseKind::NeverRan | frame::ResponseKind::Unspecified => Err(RequestError::NeverRan(frame.error)),"""),
        (DELIVERY, "frame::ResponseKind::Unknown | frame::ResponseKind::Unspecified => {", "frame::ResponseKind::Unknown => {"),
    ]),
    (G_FRAME, "bad-reply-is-default", "A reply that does not decode reads as an empty reply", [
        (DELIVERY, ".map_err(|e| RequestError::BadReply(e.to_string())),", ".or_else(|_| Ok(M::Reply::default())),"),
    ]),
    (G_FRAME, "handler-reads-as-reply", "A handler's failure reads as an empty reply", [
        (DELIVERY, "frame::ResponseKind::HandlerFailed => Err(RequestError::Handler(frame.error)),", "frame::ResponseKind::HandlerFailed => Ok(M::Reply::default()),"),
    ]),
    (G_FRAME, "timer-attempt-lost", "A handler never sees how many times its timer failed", [
        (DELIVERY, """            attempt,
            payload: P::decode(payload)""", """            attempt: attempt * 0,
            payload: P::decode(payload)"""),
    ]),
    (G_FRAME, "timer-deadline-lost", "A handler never sees when its timer was due", [
        (DELIVERY, """            deadline_ms,
            attempt,
            payload: P::decode(payload)""", """            deadline_ms: deadline_ms * 0,
            attempt,
            payload: P::decode(payload)"""),
    ]),

    (G_REQUESTS, "unknown-says-never-ran", "R1: an unknown ending says never-ran", [
        (REQUESTS, "Err(SendError::Unknown(error)) => (ResponseKind::Unknown, vec![], error),", "Err(SendError::Unknown(error)) => (ResponseKind::NeverRan, vec![], error),"),
    ]),
    (G_REQUESTS, "never-ran-says-unknown", "R6: never-ran reads as unknown", [
        (REQUESTS, 'Err(SendError::NeverRan(reason)) => (ResponseKind::NeverRan, vec![], format!("{reason:?}")),', 'Err(SendError::NeverRan(reason)) => (ResponseKind::Unknown, vec![], format!("{reason:?}")),'),
    ]),
    (G_REQUESTS, "failure-says-reply", "R5: a handler's failure reads as a reply", [
        (REQUESTS, "Err(SendError::Handler(error)) => (ResponseKind::HandlerFailed, vec![], error),", "Err(SendError::Handler(error)) => (ResponseKind::Reply, vec![], error),"),
    ]),
    (G_REQUESTS, "response-wrong-actor", "R2: a Response goes to the wrong actor", [
        (REQUESTS, """            call,
            to: from,
            body,""", """            call,
            to: from.replacen('1', "2", 1),
            body,"""),
    ]),
    (G_REQUESTS, "response-wrong-label", "R3: a Response has lost its label", [
        (REQUESTS, """let value = ResponseBody {
        label: label.to_owned(),""", """let value = ResponseBody {
        label: format!("{label}x"),"""),
    ]),
    (G_REQUESTS, "too-large-unchecked", "A reply too large to carry back is not noticed", [
        (REQUESTS, "if body.len() <= self.max_message_bytes {", "if true || body.len() <= self.max_message_bytes {"),
    ]),
    (G_REQUESTS, "too-large-says-never-ran", "A reply too large to carry back says never-ran, though its handler ran", [
        (REQUESTS, """            ResponseKind::Unknown,
            vec![],
            "the handler's reply""", """            ResponseKind::NeverRan,
            vec![],
            "the handler's reply"""),
    ]),
    (G_REQUESTS, "response-no-budget", "A Response gets no time to keep trying", [
        (REQUESTS, "budget_ms: self.budget_ms,\n        }]", "budget_ms: 0,\n        }]"),
    ]),
    (G_REQUESTS, "calls-clash", "A Response's calls share numbers with application code's", [
        (REQUESTS, "const RESPONSE_CALLS: u64 = 1 << 62;", "const RESPONSE_CALLS: u64 = 1;"),
    ]),
    (G_REQUESTS, "lost-not-counted", "A lost Response is not counted", [
        (REQUESTS, """                        self.counts.responses_lost += 1;
""", ""),
    ]),
    (G_REQUESTS, "plain-send-lost-silent", "A plain send that ended in an error leaves no trace", [
        (REQUESTS, """                    self.counts.sends_lost += 1;
""", ""),
    ]),

    (G_DISPATCH, "ctx-back-only-after-ok", "The context is put back only after a handler succeeds", [
        (DISPATCH, HANDLER_BACK, """let result = self.0.dispatch(tag, incoming, &mut ctx).await;
            if result.is_ok() {
                *inner = ctx.into_inner();
            }"""),
    ]),
    (G_DISPATCH, "ctx-back-only-after-error", "The context is put back only after a handler fails", [
        (DISPATCH, HANDLER_BACK, """let result = self.0.dispatch(tag, incoming, &mut ctx).await;
            if result.is_err() {
                *inner = ctx.into_inner();
            }"""),
    ]),
    (G_DISPATCH, "ctx-not-back-after-activate", "The context is not put back after `activate`", [
        (DISPATCH, ACTIVATE_BACK, """let built = A::activate(&mut ctx).await;
        drop(ctx);"""),
    ]),
    (G_DISPATCH, "handler-read-only", "A handler gets the context `activate` has, which refuses sends", [
        (DISPATCH, "let mut ctx = Ctx::<A>::for_handler(std::mem::replace(inner, stand_in));", "let mut ctx = Ctx::<A>::for_activate(std::mem::replace(inner, stand_in));"),
    ]),
    (G_DISPATCH, "unknown-message-is-ok", "A message with no handler reads as a success", [
        (DISPATCH, 'return Err(format!("{} has no handler for {tag}", ctx.actor()));', "return Ok(vec![]);"),
    ]),
    (G_DISPATCH, "unknown-message-not-counted", "A message with no handler is not counted", [
        (DISPATCH, "self.table.unknown_messages.fetch_add(1, Ordering::Relaxed);\n", ""),
    ]),
    (G_DISPATCH, "unknown-timer-not-counted", "A timer with no handler is not counted", [
        (DISPATCH, "self.table.unknown_timers.fetch_add(1, Ordering::Relaxed);\n", ""),
    ]),
    (G_DISPATCH, "unknown-timer-spends-retry", "TIMER_SPENDS_RETRY: a timer this release can't name spends a retry", [
        (DISPATCH, ".map_or(0, |row| row.retries_left);", ".map_or(0, |row| row.retries_left.saturating_sub(1));"),
    ]),
    (G_DISPATCH, "unknown-timer-fails", "A timer this release can't name fails", [
        (DISPATCH, "return ctx.set_timer(&timer.name, deadline, &timer.payload, retries);", 'let _ = (deadline, retries);\n            return Err("no handler".to_owned());'),
    ]),
    (G_DISPATCH, "unknown-timer-is-done", "A timer this release can't name counts as done, and its row goes", [
        (DISPATCH, "return ctx.set_timer(&timer.name, deadline, &timer.payload, retries);", "let _ = (deadline, retries);\n            return Ok(());"),
    ]),
    (G_DISPATCH, "postpone-too-long", "A postponed timer waits ten minutes, not one", [
        (DISPATCH, "pub(crate) const POSTPONE_MS: u64 = 60_000;", "pub(crate) const POSTPONE_MS: u64 = 600_000;"),
    ]),
    (G_DISPATCH, "reply-limit-unchecked", "A reply over the limit is not stopped before its commit", [
        (DISPATCH, "if reply.len() > most {", "if false && reply.len() > most {"),
    ]),
    (G_DISPATCH, "reply-no-room", "A reply at the limit leaves no room for its Response", [
        (DISPATCH, "pub const REPLY_ROOM: usize = 4 * 1024;", "pub const REPLY_ROOM: usize = 0;"),
    ]),
    (G_DISPATCH, "no-release", "`Dispatch` says nothing of what its node can run, so Messaging lets all through", [
        (DISPATCH, """let table = shared.downcast_ref::<Deps>()?.get::<Table>()?;
        Some(table)""", """let _ = shared.downcast_ref::<Deps>()?.get::<Table>()?;
        None"""),
    ]),
    (G_DISPATCH, "knows-everything", "A node says it knows every message", [
        (DISPATCH, "frame::decode(body).map_or(true, |(tag, _)| entry.tags.contains(tag))", "let _ = (entry, body);\n        true"),
    ]),
    (G_DISPATCH, "knows-nothing-unframed", "A body with no frame is refused as unknown, and no handler says what is wrong with it", [
        (DISPATCH, "frame::decode(body).map_or(true, |(tag, _)| entry.tags.contains(tag))", "frame::decode(body).map_or(false, |(tag, _)| entry.tags.contains(tag))"),
    ]),
    (G_DISPATCH, "runs-everything", "A node says it runs every type", [
        (DISPATCH, "self.entries.contains_key(type_of(actor))\n", "let _ = type_of(actor);\n        true\n"),
    ]),
    (G_DISPATCH, "type-from-the-key", "An address's type is read from its key's end", [
        (DISPATCH, "actor.split('/').next().unwrap_or_default()\n}", "actor.rsplit('/').next().unwrap_or_default()\n}"),
    ]),
    (G_DISPATCH, "lists-no-types", "A lease lists no types, which reads as every type", [
        (DISPATCH, "self.entries.keys().map(|name| (*name).to_owned()).collect()", "vec![]"),
    ]),

    (G_CTX, "clock-moves", "A handler's time moves during its run", [
        (CTX, "Timestamp(self.inner.now_ms())", "Timestamp(self.inner.now_ms() + self.next_send)"),
    ]),
    (G_CTX, "activate-can-send", "`activate` can send, and the message is lost", [
        (CTX, "read_only: true,", "read_only: false,"),
    ]),
    (G_CTX, "message-limit-unchecked", "A message over the limit is not stopped at the send", [
        (CTX, """&& body.len() > table.message_limit()
""", """&& false
            && body.len() > table.message_limit()
"""),
    ]),
    (G_CTX, "unregistered-reach", "A handler can send to a type its node did not register", [
        (CTX, "&& !table.runs(B::NAME)", "&& (false && !table.runs(B::NAME))"),
    ]),
    (G_CTX, "send-numbers-repeat", "Every message of a run leaves under one number", [
        (CTX, "self.next_send += 1;\n", "self.next_send = 1;\n"),
    ]),
    (G_CTX, "request-as-send", "C1: a request leaves as a plain send", [
        (CTX, "self.leave::<M>(to.address(), body, Some(kept))", "let _ = kept;\n        self.leave::<M>(to.address(), body, None)"),
    ]),
    (G_CTX, "message-limit-dropped", "A message's time limit does not leave with a handler's send", [
        (CTX, "limit_ms: M::LIMIT.map(|limit| u64::try_from(limit.as_millis()).unwrap_or(u64::MAX)),", "limit_ms: None,"),
    ]),
    (G_CTX, "timer-no-retries", "A timer set with retries gets none", [
        (CTX, "self.inner.set_timer(name, deadline.0, &body, retries)", "let _ = retries;\n        self.inner.set_timer(name, deadline.0, &body, 0)"),
    ]),
    (G_CTX, "timestamp-add-ignored", "Adding to a time does nothing", [
        (CTX, ".saturating_add(u64::try_from(by.as_millis()).unwrap_or(u64::MAX)),", ".saturating_add(u64::try_from(by.as_millis()).unwrap_or(u64::MAX) * 0),"),
    ]),
    (G_CTX, "cancel-does-nothing", "Cancelling a timer does nothing", [
        (CTX, "self.inner.cancel_timer(name)", "let _ = name;\n        Ok(())"),
    ]),
    (G_CTX, "delete-does-nothing", "Deleting a saved value does nothing", [
        (CTX, "self.inner.delete(key.as_bytes())", "let _ = key;\n        Ok(())"),
    ]),
    (G_CTX, "list-ignores-prefix", "Listing saved values ignores the prefix", [
        (CTX, "self.inner.list(prefix.as_bytes())", 'let _ = prefix;\n        self.inner.list(b"")'),
    ]),
    (G_CTX, "second-value-ignored", "A second value of one type does not replace the first", [
        (CTX, "self.0.insert(TypeId::of::<T>(), Arc::new(value));", "self.0.entry(TypeId::of::<T>()).or_insert_with(|| Arc::new(value));"),
    ]),
    (G_CTX, "address-limit-unchecked", "A long address is not stopped", [
        (ADDRESS, "if self.address.len() > MAX_ADDRESS_BYTES {", "if false && self.address.len() > MAX_ADDRESS_BYTES {"),
    ]),

    (G_SYSTEM, "two-types-pass", "The check for two types with one name always passes", [
        (SYSTEM, "if let Some(first) = names.insert(name, entry.rust_type) {", "if let Some(first) = names.insert(name, entry.rust_type).filter(|_| false) {"),
    ]),
    (G_SYSTEM, "two-items-pass", "The check for two items with one name always passes", [
        (SYSTEM, "if !tags.insert(tag) {", "if false && !tags.insert(tag) {"),
    ]),
    (G_SYSTEM, "no-end-waiting-calls", "A call nothing will answer waits forever", [
        (SYSTEM, "node.end_waiting_calls();\n", ""),
    ]),
    (G_SYSTEM, "no-last-answers", "A stopped node drops what its core said last", [
        (SYSTEM, ANSWERS, ""),
    ]),
    (G_SYSTEM, "never-told-of-stop", "The application is never told of a stop", [
        (SYSTEM, "node.tell_of_stop(why);", "let _ = why;"),
    ]),
    (G_SYSTEM, "told-before-closed", "The application is told before the node has closed", [
        (SYSTEM, STOP_TAIL, """if let Some(why) = &stopped {
            node.tell_of_stop(why.clone());
        }
        node.take(event);
        if let Some(why) = stopped {"""),
    ]),
    (G_SYSTEM, "one-reason", "Every stop gives one reason", [
        (SYSTEM, "            reason,\n        }));", '            reason: { let _ = reason; "stopped".to_owned() },\n        }));'),
    ]),
    (G_SYSTEM, "keeps-its-port", "A stopped node keeps its port", [
        (SYSTEM, """                self.stopped();
                return;""", """                return;"""),
    ]),
    (G_SYSTEM, "ready-from-the-start", "A node is ready from its start", [
        (SYSTEM, """            process,
            life: watch::channel(Life::Starting).0,""", """            process,
            life: watch::channel(Life::Ready).0,"""),
    ]),
    (G_SYSTEM, "stopped-says-ready", "A stopped node says it is ready", [
        (SYSTEM, """Life::Stopped(stopped) => Err(stopped),
            Life::Starting | Life::Ready => Ok(()),""", """_ => Ok(()),"""),
    ]),
    (G_SYSTEM, "every-boot-is-one", "Every start is boot 1", [
        (SYSTEM, "boot: raise_boot(&bucket, node_number)?,", "boot: {\n                raise_boot(&bucket, node_number)?;\n                1\n            },"),
    ]),
    (G_SYSTEM, "boot-trusts-a-lost-write", "A start trusts a write whose answer it never got", [
        (BOOT, "Response::Failed(why) => self.again(&why),", "Response::Failed(_) => Next::Boot(boot),"),
    ]),
    (G_SYSTEM, "boot-trusts-a-conflict", "A start that lost the race takes the number anyway", [
        (BOOT, 'Response::Conflict => self.again("another start wrote the counter first"),', "Response::Conflict => Next::Boot(boot),"),
    ]),
    (G_SYSTEM, "bad-settings-pass", "A setting a node can't run with is not stopped", [
        (SYSTEM, "self.check_settings()?;\n        let (shared, table)", "let (shared, table)"),
    ]),
    (G_SYSTEM, "idle-after-ignored", "`idle_after` does nothing", [
        (SYSTEM, "self.execution.idle_ms = millis(idle);", "let _ = idle;"),
    ]),
    (G_SYSTEM, "loaded-limit-misses-messaging", "`max_loaded_actors` does not reach Messaging", [
        (SYSTEM, "messaging.config.loaded_limit = limit;", "let _ = limit;"),
    ]),
    (G_SYSTEM, "loaded-limit-misses-execution", "`max_loaded_actors` does not reach Execution", [
        (SYSTEM, "self.execution.loaded_limit = limit;\n", ""),
    ]),
    (G_SYSTEM, "mailbox-ignored", "`mailbox_limit` does nothing", [
        (SYSTEM, "self.execution.mailbox_limit = limit;", "let _ = limit;"),
    ]),
    (G_SYSTEM, "scan-every-ignored", "`TimerScan::every` does nothing", [
        (SYSTEM, "timers.scan_ms = millis(scan.every);\n", ""),
    ]),
    (G_SYSTEM, "scan-rewake-ignored", "`TimerScan::rewake` does nothing", [
        (SYSTEM, "timers.rewake_ms = millis(scan.rewake);\n", ""),
    ]),
    (G_SYSTEM, "max-bytes-ignored", "`Storage::max_actor_bytes` does nothing", [
        (SYSTEM, "self.storage.max_db_bytes = storage.max_actor_bytes;\n", ""),
    ]),
    (G_SYSTEM, "snapshot-files-ignored", "`Storage::snapshot_after_files` does nothing", [
        (SYSTEM, "self.storage.snapshot_files = storage.snapshot_after_files;\n", ""),
    ]),
    (G_SYSTEM, "threads-ignored", "`threads` does nothing", [
        (SYSTEM, "self.threads = threads;", "let _ = threads;"),
    ]),
    (G_SYSTEM, "stopped-call-says-never-ran", "A call the node dropped says it never ran", [
        (SYSTEM, 'Err(SendError::Unknown("the node stopped".to_owned()))', "Err(SendError::NeverRan(NeverRan::NoConnection))"),
    ]),
    (G_SYSTEM, "timeout-reads-unknown", "A call's own timeout reads as unknown", [
        (SYSTEM, "Err(SendError::Unknown(why)) if why == CALLER_LIMIT => Err(CallError::TimedOut),\n", "Err(SendError::Unknown(why)) if why == CALLER_LIMIT && false => Err(CallError::TimedOut),\n"),
    ]),
    (G_SYSTEM, "retrying-ignored", "`.retrying()` does nothing", [
        (SYSTEM, "let retry_ms = self.retrying.then_some(node.budget_ms);", "let retry_ms = self.retrying.then_some(node.budget_ms).filter(|_| false);"),
    ]),
    (G_SYSTEM, "timeout-ignored", "`.timeout()` does nothing", [
        (SYSTEM, "let wait_ms = self.timeout.map(millis);", "let wait_ms = self.timeout.map(millis).filter(|_| false);"),
    ]),
    (G_SYSTEM, "call-limit-dropped", "A message's time limit does not leave with a call", [
        (SYSTEM, "let limit_ms = M::LIMIT.map(millis);", "let limit_ms = M::LIMIT.map(millis).filter(|_| false);"),
    ]),
    (G_SYSTEM, "call-to-unregistered", "A call to a type this node did not register leaves", [
        (SYSTEM, "if !node.table.runs(self.actor_type) {", "if false && !node.table.runs(self.actor_type) {"),
    ]),
    (G_SYSTEM, "response-gets-no-budget", "A node gives a Response no time", [
        (SYSTEM, "send_with_budget(call, to, body, None, budget_ms)", "send_with_budget(call, to, body, None, budget_ms * 0)"),
    ]),
    (G_SYSTEM, "runtime-drops-ready", "`crates/runtime` drops the ready event", [
        (RUNTIME, "let _ = self.to_owner.send(Event::LeaseReady);", ""),
    ]),
    (G_SYSTEM, "runtime-drops-stop", "`crates/runtime` drops the stop event", [
        (RUNTIME, "let _ = self.to_owner.send(Event::Stopped(reason));", "let _ = reason;"),
    ]),
    (G_SYSTEM, "runtime-drops-release", "A real node never tells Messaging what it can run", [
        (RUNTIME, """if let Some(release) = A::release(&options.shared) {
            router.set_release(release);
        }""", "let _ = A::release(&options.shared);"),
    ]),

    (G_DEPLOY, "no-check-free", "CLAIM_UNKNOWN_TYPE: no check on a free or named actor", [
        (CORE, "} else if let Some(lacks) = lacks {\n                self.refuse_for_release", "} else if let Some(lacks) = lacks.filter(|_| false) {\n                self.refuse_for_release"),
    ]),
    (G_DEPLOY, "no-check-held", "DISPATCH_UNKNOWN_MESSAGE: a held actor takes any message", [
        (CORE, HELD_CHECK, """if false && lacks.is_some() {
            self.reached.hit(Probe::WrongReleaseRefused);"""),
    ]),
    (G_DEPLOY, "no-give-up", "KEEP_RECORD_AFTER_REFUSAL: no give-up before CannotRun", [
        (CORE, GIVE_UP_ARM, """self.reached.hit(Probe::CannotRunGaveUp);
                let _ = own;
                self.refuse_arrival(now, id, &RefuseReason::CannotRun);"""),
    ]),
    (G_DEPLOY, "give-up-says-room", "A give-up for a type it lacks says at capacity", [
        (CORE, GIVE_UP_ARM, """self.reached.hit(Probe::CannotRunGaveUp);
                self.give_up(actor, id, own, RefuseReason::AtCapacity);"""),
    ]),
    (G_DEPLOY, "picker-ignores-list", "PICK_IGNORES_TYPE: the picker ignores the list", [
        (CORE, LISTED, "true || " + LISTED),
    ]),
    (G_DEPLOY, "lease-lists-nothing", "The lease leaves its list out, which reads as every type", [
        (LEASE, "actor_types: self.actor_types.clone(),", "actor_types: vec![],"),
    ]),
    (G_DEPLOY, "router-no-types", "The router does not give the lease its list", [
        (ROUTER, "self.engine.set_actor_types(release.types());\n", ""),
    ]),
    (G_DEPLOY, "pick-last-full", "PICK_LAST_ONLY: the picker skips only the last refusal for room", [
        (CORE, FULL_INSERT, "y.full.clear();\n                " + FULL_INSERT),
    ]),
    (G_DEPLOY, "pick-last-cannot", "The picker skips only the last node that said it cannot run this", [
        (CORE, CANNOT_INSERT, "y.cannot.clear();\n                " + CANNOT_INSERT),
    ]),
    (G_DEPLOY, "wrong-release-picks", "ONE_REASON_PLACE: WrongRelease goes to the picker", [
        (CORE, WAIT_ARM, "| RefuseReason::Overloaded => {"),
        (CORE, "RefuseReason::CannotRun => {\n                self.reached.hit(Probe::CannotRunHeard);", "RefuseReason::CannotRun | RefuseReason::WrongRelease => {\n                self.reached.hit(Probe::CannotRunHeard);"),
    ]),
    (G_DEPLOY, "cannot-run-waits", "ONE_REASON_WAIT: CannotRun waits, as WrongRelease does", [
        (CORE, WAIT_ARM, "| RefuseReason::Overloaded\n            | RefuseReason::CannotRun\n            | RefuseReason::WrongRelease => {"),
        (CORE, "RefuseReason::CannotRun => {\n                self.reached.hit(Probe::CannotRunHeard);", "RefuseReason::Moved { node: 0, .. } => {\n                self.reached.hit(Probe::CannotRunHeard);"),
    ]),
    (G_DEPLOY, "no-skip-own", "A sender with no such type tries its own node and spends a refusal", [
        (CORE, "Found::Free { own: None } if !runs_here => {", "Found::Free { own: None } if !runs_here && false => {"),
    ]),
    (G_DEPLOY, "no-node-never-ends", "With no capable node, a client with no budget does not end at once", [
        (CORE, "Pick::NoNode if Self::ends_now(y) => {", "Pick::NoNode if false && Self::ends_now(y) => {"),
    ]),
    (G_DEPLOY, "wait-keeps-refused", "WAIT_KEEPS_REFUSED: a wait forgets no refusal, so an upgraded node gets no second chance", [
        (CORE, NO_NODE_WAIT, "self.reached.hit(Probe::NoCapableWaited);"),
    ]),
    (G_DEPLOY, "no-room-no-flag", "A last send with no room shown does not say it may wait", [
        (CORE, """self.reached.hit(Probe::NoNodeShowedRoom);
                    y.may_wait = true;""", "self.reached.hit(Probe::NoNodeShowedRoom);"),
    ]),
    (G_DEPLOY, "wake-waits-for-room", "A wake with no room waits on the full node", [
        (CORE, "Pick::NoRoom(_) if y.wake => {", "Pick::NoRoom(_) if false && y.wake => {"),
    ]),
    (G_DEPLOY, "wake-no-capable-waits", "A wake with no capable node takes a client's path", [
        (CORE, "Pick::NoNode if y.wake => {", "Pick::NoNode if false && y.wake => {"),
    ]),
    (G_DEPLOY, "wake-goes-home", "WAKE_NO_OTHER_NODE: a scan's wake stays on this node", [
        (ROUTER, """self.todo.push_back(Todo::Wake {
                    actor: actor.clone(),
                    entry: entry.clone(),
                });""", """self.todo.push_back(Todo::Engine(EngineInput::Wake {
                    actor: actor.clone(),
                    entry: entry.clone(),
                }));"""),
    ]),
    (G_DEPLOY, "wake-checks-the-message", "A wake's entry is read as a message's name", [
        (CORE, "} else if !wake && !release.knows(actor, body) {", "} else if !release.knows(actor, body) {"),
    ]),
    (G_DEPLOY, "wire-cannot-run", "CannotRun reads as a full mailbox on the wire", [
        (WIRE, "Ok(Reason::CannotRun) => RefuseReason::CannotRun,", "Ok(Reason::CannotRun) => RefuseReason::MailboxFull,"),
    ]),
    (G_DEPLOY, "wire-wrong-release", "WrongRelease goes out as a full mailbox", [
        (WIRE, "RefuseReason::WrongRelease => plain(Reason::WrongRelease),", "RefuseReason::WrongRelease => plain(Reason::MailboxFull),"),
    ]),
    (G_DEPLOY, "wire-numbers", "The numbers of the two new reasons change places", [
        (WIRE, "WrongRelease = 9,", "WrongRelease = 10,"),
        (WIRE, "CannotRun = 10,", "CannotRun = 9,"),
    ]),

    (G_TESTING, "two-clusters-wait", "A second cluster on one thread waits for itself", [
        (TURN, "if THIS_THREAD_HOLDS.get() {", "if false && THIS_THREAD_HOLDS.get() {"),
    ]),
    (G_TESTING, "panic-keeps-the-turn", "A finished cluster keeps its turn", [
        (TURN, "*TAKEN.lock().unwrap_or_else(PoisonError::into_inner) = false;\n", ""),
    ]),
    (G_TESTING, "harness-skips-validate", "The harness does not run `Requests::validate`", [
        (LIB, "core.validate()?;", "let _ = core.validate();"),
    ]),
    (G_TESTING, "harness-any-node-sends", "The harness lets a node send a type it lacks, as `System` doesn't", [
        (LIB, "if !registered.contains(A::NAME) {", "if false && !registered.contains(A::NAME) {"),
    ]),
    (G_TESTING, "harness-responses-no-budget", "The harness gives a Response no budget, as `System` does", [
        (LIB, "retry_ms: Some(budget_ms),", "retry_ms: Some(budget_ms * 0),"),
    ]),
    (G_TESTING, "harness-names-one-release", "The harness counts unknown names on one release", [
        (LIB, "all.timers += more.timers;\n", "let _ = more.timers;\n"),
    ]),
    (G_TESTING, "audit-no-money", "The audit stops checking money", [
        (STORM, "check_money(&saved_states(c))?;\n        }\n        self.check_requests(c)?;", "let _ = saved_states(c);\n        }\n        self.check_requests(c)?;"),
    ]),
    (G_TESTING, "audit-no-labels", "The audit stops checking who a Response goes to and its label", [
        (STORM, "if ended.from != from || ended.label != label {", "if false && (ended.from != from || ended.label != label) {"),
    ]),
    (G_TESTING, "audit-no-clock", "The audit stops checking a handler's time", [
        (STORM, "if let Some(moved) = moved.first() {", "if let Some(moved) = moved.first().filter(|_| false) {"),
    ]),
    (G_TESTING, "audit-no-never-ran", "The audit stops checking that never-ran means no handler started", [
        (STORM, "ResponseKind::NeverRan if ended.started => {", "ResponseKind::NeverRan if false && ended.started => {"),
    ]),
]

TESTS_UNIT = [["-p", "temperd", "-p", "temperd-messaging", "-p", "temperd-ownership", "-p", "temperd-execution", "-p", "temperd-timers", "--lib"]]
TESTS_WRITTEN = [["-p", "temperd", "--test", "ctx", "--test", "dispatch", "--test", "start"],
                 ["-p", "temperd-testing", "--test", "names", "--test", "releases", "--test", "schedules", "--test", "transfer",
                  "--test", "turns", "--test", "determinism", "--test", "model"]]
TESTS_LOWER = [["-p", "temperd-dst", "--test", "messaging", "--test", "wakes", "--test", "messaging_storm", "--test", "wakes_storm"]]
TESTS_STORM = [["-p", "temperd-testing", "--test", "storm", "--test", "release_storm"]]
TESTS_REAL = [["-p", "temperd", "--profile", "timed", "--test", "real_threads", "--test", "transfer"],
              ["-p", "temperd-testing", "--profile", "timed", "--test", "outside"]]
COLUMNS = ["compiler", "compile", "unit", "written", "lower", "storm", "soak", "model_based", "journals", "real"]
NOT_A_CATCH = {"probe_list"}
TEST_LIMIT = 300
BUILD_LIMIT = 1800
TRACES = 30
DEPTH = 40
JOURNALS = 8
JOURNAL_STEPS = 40
# The tests that use real time, one bug at a time.
REAL = threading.Lock()


def crate_of(path):
    return {"macros": "temperd-macros", "testing": "temperd-testing", "temperd": "temperd", "messaging": "temperd-messaging",
            "runtime": "temperd-runtime", "ownership": "temperd-ownership"}[path.split("/")[1]]


class Copy:
    """A scratch checkout with its own build directory."""

    def __init__(self, work, index, test_jobs):
        self.root = work / f"copy-{index}"
        self.test_jobs = test_jobs
        shutil.rmtree(self.root, ignore_errors=True)
        shutil.copytree(ROOT, self.root, ignore=shutil.ignore_patterns("target", ".git", ".claude", "__pycache__"))
        self.env = dict(os.environ, CARGO_TARGET_DIR=str(self.root / "target"), CARGO_TERM_COLOR="never")
        self.env.pop("GATE_JOBS", None)

    def run(self, *args, timeout=BUILD_LIMIT):
        return run_group(args, self.root, self.env, timeout)

    def library_builds(self, edits):
        crates = sorted({crate_of(name) for name, _, _ in edits})
        p = self.run("cargo", "check", "--locked", *(flag for crate in crates for flag in ("-p", crate)), "--lib")
        if p is None or p.returncode:
            raise NotBuilt(p.stderr[-1500:] if p else "no result")

    def built(self, selection):
        """Each test binary of this selection, or the compiler's complaint."""
        p = self.run("cargo", "test", "--locked", "--no-run", "--message-format=json-render-diagnostics", *selection)
        if p is None:
            return None, f"no build in {BUILD_LIMIT} s"
        if p.returncode:
            return None, "\n".join(p.stderr.splitlines()[-12:])[-600:]
        found = []
        for line in p.stdout.splitlines():
            message = json.loads(line)
            if message.get("reason") == "compiler-artifact" and message.get("executable") and message["profile"]["test"]:
                folder = next(d for d in Path(message["target"]["src_path"]).parents if (d / "Cargo.toml").exists())
                found.append((message["executable"], str(folder), message["target"]["name"]))
        return found, None

    def one(self, test):
        executable, folder, name = test
        env = dict(self.env, CARGO_MANIFEST_DIR=folder)
        p = run_group([executable, "--exact", name, "--test-threads=1", "--nocapture"], folder, env, TEST_LIMIT)
        if p is None:
            return name, "hung", ""
        return name, ("ok" if not p.returncode else "failed"), (p.stdout + p.stderr)[-200_000:]

    def tests(self, selections, jobs=None):
        """Every test of these, each in a process of its own. Says what failed, what hung, and any complaint from the compiler."""
        tests, complaint = [], None
        for selection in selections:
            binaries, why = self.built(selection)
            if binaries is None:
                complaint = why
                continue
            for executable, folder, _ in binaries:
                listed = subprocess.run([executable, "--list", "--format=terse"], cwd=folder, env=self.env, stdout=subprocess.PIPE, text=True, check=True).stdout
                ignored = subprocess.run([executable, "--list", "--format=terse", "--ignored"], cwd=folder, env=self.env, stdout=subprocess.PIPE, text=True, check=True).stdout
                skip = {line for line in ignored.splitlines()}
                tests += [(executable, folder, line[: -len(": test")]) for line in listed.splitlines() if line.endswith(": test") and line not in skip]
        with ThreadPoolExecutor(jobs or self.test_jobs) as pool:
            results = list(pool.map(self.one, tests))
        failed = [(name, output) for name, state, output in results if state == "failed"]
        hung = [name for name, state, _ in results if state == "hung"]
        return failed, hung, complaint, len(results)

    @staticmethod
    def said(failed, hung):
        parts = []
        if failed:
            parts.append(f"{len(failed)}: {', '.join(name for name, _ in failed[:4])}")
        if hung:
            parts.append(f"hung {len(hung)}: {', '.join(hung[:3])}")
        return "; ".join(parts) or None

    def plain(self, selections, found, column, jobs=None):
        failed, hung, complaint, _ = self.tests(selections, jobs)
        if complaint:
            found["compiler"] = found.get("compiler") or complaint
        found[column] = self.said(failed, hung)

    def storms(self, found):
        failed, hung, complaint, _ = self.tests(TESTS_STORM)
        if complaint:
            found["compiler"] = found.get("compiler") or complaint
        probes = [f for f in failed if "probes never taken" in f[1]]
        others = [f for f in failed if "probes never taken" not in f[1]]
        found["storm"] = self.said(others, hung)
        found["probe_list"] = self.said(probes, [])

    def compile_tests(self):
        p = self.run("python3", "scripts/api_compile_tests.py")
        if p is None:
            return f"no result in {BUILD_LIMIT} s"
        return None if not p.returncode else "\n".join((p.stdout + p.stderr).splitlines()[-4:])[-400:]

    def soak(self, seeds):
        build = self.run("cargo", "build", "--locked", "--release", "-p", "temperd-testing", "--bin", "temperd-storm")
        if build is None or build.returncode:
            return "the storm's release build failed"
        binary = self.root / "target" / "release" / "temperd-storm"
        for mode in ([], ["--releases"]):
            out = self.root / "target" / "soak"
            shutil.rmtree(out, ignore_errors=True)
            p = self.run("python3", "scripts/actor_soak.py", "--seeds", seeds, "--steps", 2000, "--jobs", self.test_jobs, "--binary", binary, "--out", out, *mode)
            if p is None:
                return f"{mode}: no result in {BUILD_LIMIT} s"
            if p.returncode:
                lines = [line for line in p.stdout.splitlines() if line.startswith("seed ")]
                return f"{' '.join(mode) or 'one release'}: {(lines or p.stdout.splitlines()[:1] or ['failed'])[0]}"[:240]
        return None

    def requests_binary(self):
        p = self.run("cargo", "build", "--locked", "-p", "temperd-testing", "--bin", "temperd-requests")
        if p is None or p.returncode:
            return None
        return self.root / "target" / "debug" / "temperd-requests"

    def model_based(self, traces):
        binary = self.requests_binary()
        if binary is None:
            return "temperd-requests did not build"

        def follow(trace):
            p = self.run(binary, "drive", trace, timeout=TEST_LIMIT)
            if p is None:
                return f"{trace.name}: no result in {TEST_LIMIT} s"
            return f"{trace.name}: {p.stderr.strip().splitlines()[-1][:200]}" if p.returncode else None

        with ThreadPoolExecutor(self.test_jobs) as pool:
            failures = [f for f in pool.map(follow, traces) if f]
        return f"{len(failures)}/{len(traces)}: {failures[0]}" if failures else None

    def journals(self, out):
        binary = self.requests_binary()
        if binary is None:
            return "temperd-requests did not build"
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        names = self.run(binary, "names", timeout=TEST_LIMIT).stdout.split()
        cases = [("written", name, [name, 7]) for name in names] + [("tour", seed, [seed, JOURNAL_STEPS]) for seed in range(JOURNALS)]
        rejected, unreadable, first = 0, 0, None
        for kind, name, args in cases:
            path = out / f"{kind}-{name}.json"
            self.run(binary, kind, *args, path, timeout=TEST_LIMIT)
            try:
                facts = ac.parse(json.loads(path.read_text()))
            except (OSError, ValueError, ac.Failure) as e:
                unreadable += 1
                first = first or f"{kind} {name}: no readable journal: {str(e)[:100]}"
                continue
            if first is None or first.startswith(("written", "tour")) and "no readable" in first:
                at = ac.MODEL.smallest_rejected(out / f"{kind}-{name}", facts)
                if at is not None:
                    rejected += 1
                    first = f"{kind} {name}: fact {at}: {facts[at]}"
            elif not ac.MODEL.accepted(out / f"{kind}-{name}", facts):
                rejected += 1
        if rejected:
            return f"{rejected}/{len(cases)}: {first}"[:300]
        # A run that stopped in Rust before it wrote a journal is Rust noticing, and the written tests say which.
        return f"no fact rejected; {unreadable}/{len(cases)} left no readable journal: {first}"[:300] if unreadable else None

    def real(self):
        """The tests on real time, with nothing of another bug's beside them. A failure has to happen twice."""
        with REAL:
            first = self.tests(TESTS_REAL, jobs=6)
            said = self.said(first[0], first[1])
            if first[2]:
                return f"did not compile: {first[2]}"[:300]
            if not said:
                return None
            again = self.tests(TESTS_REAL, jobs=6)
            return self.said(again[0], again[1])

    def gates(self, group, traces, out, soak_seeds):
        found = {column: "not run" for column in COLUMNS}
        found["probe_list"] = None
        found["compile"] = self.compile_tests() if group == G_MACRO else "not run"
        found["compiler"] = None
        self.plain(TESTS_UNIT, found, "unit")
        self.plain(TESTS_WRITTEN, found, "written")
        if group in LOWER_FIRST:
            self.plain(TESTS_LOWER, found, "lower")
        self.storms(found)
        if group not in NO_MODEL_1:
            found["model_based"] = self.model_based(traces)
            found["journals"] = self.journals(out)
        if group in REAL_FIRST:
            found["real"] = self.real()
        if not found["storm"] and not found["compiler"] and soak_seeds:
            found["soak"] = self.soak(soak_seeds)
        if not noticed(found):
            # Nothing has yet, so everything gets its turn.
            if found["lower"] == "not run":
                self.plain(TESTS_LOWER, found, "lower")
            if found["model_based"] == "not run":
                found["model_based"] = self.model_based(traces)
            if found["journals"] == "not run":
                found["journals"] = self.journals(out)
            if found["real"] == "not run":
                found["real"] = self.real()
            if found["compile"] == "not run":
                found["compile"] = self.compile_tests()
        return found


def is_catch(value):
    return bool(value) and value != "not run" and not value.startswith(("hung", "no fact rejected"))


def noticed(found):
    return [column for column in COLUMNS if is_catch(found.get(column))]


def traces_for(work):
    out = work / "traces"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    traces = generate("actor_requests_mbt", TRACES, DEPTH, 0x414354, out / "mbt")
    return [*traces, *fixed_schedules("actor_requests_mbt_scenarios", out)]


def tally(work):
    entries = [json.loads(line) for line in (work / "results.jsonl").read_text().splitlines()]
    latest = {e["slug"]: e for e in entries}
    baseline = latest.pop("baseline", None)
    print(f"baseline: {'present' if baseline else 'MISSING'}. {len(latest)} bugs of {len(BUGS)} in the list.")
    counts = {column: 0 for column in COLUMNS}
    missed, alone, hung, probes_only = [], {}, [], []
    for e in latest.values():
        who = noticed(e["found"])
        for column in who:
            counts[column] += 1
        if not who:
            missed.append(e)
            if e["found"].get("probe_list"):
                probes_only.append(e["slug"])
        if len(who) == 1:
            alone.setdefault(who[0], []).append(e["slug"])
        if any(str(v).startswith("hung") or "; hung" in str(v) for v in e["found"].values()):
            hung.append(e["slug"])
    only_hung = [e["slug"] for e in missed if any("hung" in str(v) for v in e["found"].values())]
    print(f"noticed {len(latest) - len(missed)}, nothing noticed {len(missed)}, of which {len(only_hung)} only made a test hang: {only_hung}.")
    print("by check:", counts)
    print("the only check to notice:", json.dumps(alone, indent=1))
    print("nothing noticed:")
    for e in missed:
        print(f"  {e['slug']} [{e['group']}]: {e['what']}")
    print("of those, only the exact probe list changed:", probes_only)
    print("a test ran past its limit on:", hung)
    print()
    print("| Bug | Group | Noticed by |\n| --- | --- | --- |")
    for e in latest.values():
        print(f"| `{e['slug']}` | {e['group']} | {', '.join(noticed(e['found'])) or '**nothing**'} |")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--work", type=Path)
    p.add_argument("--workers", type=int, default=4)
    p.add_argument("--test-jobs", type=int, default=3)
    p.add_argument("--soak", type=int, default=1000)
    p.add_argument("--only", nargs="*")
    p.add_argument("--resume", action="store_true", help="skip the baseline and bugs already in results.jsonl")
    p.add_argument("--check-patterns", action="store_true", help="only check that each patch's text still matches")
    p.add_argument("--check-build", action="store_true", help="also check that each patched library compiles, on one copy")
    p.add_argument("--tally", action="store_true")
    args = p.parse_args()
    if args.tally:
        tally(args.work.resolve())
        return
    chosen = [b for b in BUGS if not args.only or b[1] in args.only]
    slugs = [b[1] for b in BUGS]
    if len(set(slugs)) != len(slugs):
        raise SystemExit("two bugs share a slug")
    # Every pattern must match before anything slow starts.
    for _, slug, _, edits in chosen:
        text = {}
        for name, old, new in edits:
            text[name] = replace(text.get(name, (ROOT / name).read_text()), old, new, f"{slug}: {name}")
    if args.check_patterns:
        print(f"all {len(chosen)} patches match; only a build shows that they compile")
        return
    args.work = args.work.resolve()
    args.work.mkdir(parents=True, exist_ok=True)

    if args.check_build:
        copy = Copy(args.work, "check", args.test_jobs)
        bad = []

        def restored(edits):
            originals = {name: (copy.root / name).read_text() for name, _, _ in edits}
            try:
                patch(copy.root, edits)
                copy.library_builds(edits)
            finally:
                for name, text in originals.items():
                    (copy.root / name).write_text(text)

        for _, slug, _, edits in chosen:
            try:
                restored(edits)
                print(slug, "builds", flush=True)
            except NotBuilt as e:
                bad.append(slug)
                print(f"{slug} DOES NOT BUILD:\n{e}", flush=True)
        print(f"{len(chosen) - len(bad)} of {len(chosen)} build; not: {bad}")
        sys.exit(1 if bad else 0)

    results = args.work / "results.jsonl"
    done = set()
    if args.resume and results.exists():
        done = {json.loads(line)["slug"] for line in results.read_text().splitlines()}
    chosen = [b for b in chosen if b[1] not in done]
    schedule = traces_for(args.work)
    free = queue.Queue()
    for i in range(args.workers):
        free.put(Copy(args.work, i, args.test_jobs))
    lock = threading.Lock()
    not_built = []

    def record(entry):
        with lock:
            with results.open("a") as f:
                f.write(json.dumps(entry) + "\n")
            who = noticed(entry["found"])
            print(entry["slug"], who or "NOTHING NOTICED", flush=True)

    def baseline():
        copy = free.get()
        found = {column: None for column in COLUMNS}
        found["compile"] = copy.compile_tests()
        copy.plain(TESTS_UNIT, found, "unit")
        copy.plain(TESTS_WRITTEN, found, "written")
        copy.plain(TESTS_LOWER, found, "lower")
        copy.storms(found)
        found["soak"] = copy.soak(args.soak) if args.soak else None
        found["model_based"] = copy.model_based(schedule)
        found["journals"] = copy.journals(args.work / "journals-baseline")
        found["real"] = copy.real()
        free.put(copy)
        record({"group": "", "slug": "baseline", "what": "the unchanged code", "found": found})
        bad = {k: v for k, v in found.items() if v}
        if bad:
            raise SystemExit(f"the unchanged code does not pass: {bad}")

    def plant(bug):
        group, slug, what, edits = bug
        copy = free.get()
        originals = {name: (copy.root / name).read_text() for name, _, _ in edits}
        try:
            patch(copy.root, edits)
            copy.library_builds(edits)
            found = copy.gates(group, schedule, args.work / f"journals-{slug}", args.soak)
            record({"group": group, "slug": slug, "what": what, "found": found})
        except NotBuilt as e:
            not_built.append(slug)
            print(f"{slug} NOT MEASURED, it did not build:\n{e}", flush=True)
        finally:
            for name, text in originals.items():
                (copy.root / name).write_text(text)
            free.put(copy)

    if not args.resume:
        baseline()
    with ThreadPoolExecutor(args.workers) as pool:
        list(pool.map(plant, chosen))
    end_run(not_built, len(chosen))
    tally(args.work)


if __name__ == "__main__":
    main()
