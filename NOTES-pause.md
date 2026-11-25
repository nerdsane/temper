# door-pieces: paused 25 Nov 2026, 16:46 EST

Paused by focus while Rita weighs per-destination WASM middleware that receives the secrets, instead of
request pieces in the kernel. Branch `v2-host/door-pieces`, based on arni/main d22b4870c4. The work is in WIP
commits only. Nothing is pushed.

## State at the pause

`cargo check --workspace --all-targets` passes on warm-3 at 51c0098468. Nothing else has run: no fmt gate,
clippy, guards, ledger, 81, `check --touched-by`, script checks or plants.

## Independent of pieces (carries over to any design)

- **IR 18 → 19 bump.** `limits.rs`: IR_ENCODING_VERSION 19, IR_THE_RELEASE_BEFORE_WROTE 18.
- **KeyPlace deleted from the IR.** `kinds/door.rs`:
  - `KeyHandle { name }`;
  - `Verifier { kind, key, header }`, so a route's header now lives on the route;
  - `Destination.keys: Vec<Name>`, the handles a destination may use.

  Middleware would need the same shape: a destination names its keys, and nothing places them.
- **Encodings.** `encoding/kinds.rs` writes Verifier as 3 fields, KeyHandle as 1 field and Destination as 4+5
  fields. `checks/47-ir-encoding-proof` pins are rewritten to match.
- **`encoding/before.rs` reads IR 18.**
  - A route's `InHeader` key becomes `verifier.header`.
  - `HeaderOf(dest, ..)` / `*Of(dest, ..)` become `dest.keys`, in declaration order.
  - A key that sits in no header behind a route is Malformed.
  - The IR-18 tag table is in the file.
- **Quint library and lowering.**
  - `KeyPlace` is gone. `DestinationDecl.keys`, `RouteDoor.header` and `KeyDoor({ name })` replace it.
  - `lower_app.rs` is updated to match.
  - **Still open:** the library sha256 row in 47 is the placeholder `"LIBRARY19"`. Recompute it after the last
    library edit (python over the text between `r#"` and `"#;`).
- **Loader and sheet.**
  - `RouteHeaderNotAName` (RFC 9110 token) and `must_be_a_key` cover routes and destination keys.
  - The sheet shows "calls to X" or "route R from header H".
- **Old-form refusal.**
  - `DoorRequest.old_form_keys` and `DoorReply::KeyWithoutPieces` have journal tag `b'k'`.
  - `commit.rs` journals Started/Ended with that reply and returns it.
  - `temper-wasm/door.rs` still accepts the old request forms and turns their keys into `old_form_keys`.

  Under middleware the reason text changes ("re-admit with pieces"), but a refused old keyed module is the same
  mechanism. Focus's condition 2a (the reason in the event as well as the journal) is **not checked yet**.
- **Deployed keyed bundles on a production node and d7nw1d:** **not done.** No list has been taken yet.

## Specific to pieces (likely replaced)

- **Kernel `module_call.rs`.**
  - `Piece` / `Leaf` / `SecretPiece` / `Encoding`, with wire tags t/s/e and r/j/u/b/h.
  - `DoorRequest` path, headers and body are piece lists.
  - The digest keeps the old value for all-text requests.
- **Guest glue `temper-admission/modules.rs`.** DoorEncoding, DoorSecret, DoorLeaf, DoorEncoded and DoorPiece
  types, and the new `door-call` extern with list params.
- **Egress.**
  - `door.rs`: `EffectDescriptor` holds pieces. `call_with_keys` refuses KeyNotBound when the destination doesn't
    list the handle, and NoKey when no value is handed. `KeysSharePlace` is deleted.
  - `secret/door.rs`: one public `send_with_keys`, which owns the hop walk moved from door.rs. Each hop is checked
    against the destination's scheme, host and port before sending, so a redirect elsewhere is refused. It fills
    pieces in the 5 encodings, refuses raw CR/LF/NUL, and scrubs every reply with the existing forms.
  - The hop walk and reply scrub carry over to middleware: host-scoping and scrubbing still have to happen
    outside the module.
- **`effects.rs`.** DoorCall owns pieces. The `OutsideCall.key_handle` field is dropped, since no corpus app or
  test used it.
- **`tools/temper-sim-app`.** Fills only raw secret pieces from an oracle's one key, for a destination that lists
  the handle. This needs Rita's yes before landing.

## Not started

- Script checks: 44-key-places rewrite, 44-declared-destinations snippets, real-socket, calling-module-build,
  ir-vocabulary, policy-sheet, quint-skin, status-timers fixtures.
- `scenarios/`: keyed, waits and pager, verdict refresh, `upgrade/ir18` from rita-aga's 5fabdff4af (verify it
  against main's IR 18 first), retiring ir17.
- The 3 new plants, and removing the 7 old S-DOOR-10 plants. Updating the S-DOOR-08 redirect plant to the moved
  code.
- SPEC.md S-DOOR-10, S-DOOR-02 and S-IR-04; docs/NOT-WIRED.md.
- Merging arni/main, which has moved since d22b4870c4.
