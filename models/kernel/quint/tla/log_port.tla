------------------------------- MODULE log_port -------------------------------

EXTENDS Integers, Sequences, FiniteSets, TLC, Apalache, Variants

CONSTANT
  (*
    @type: Int;
  *)
  MAX_STEALS

CONSTANT
  (*
    @type: Int;
  *)
  MAX_DROPS

CONSTANT
  (*
    @type: Int;
  *)
  MAX_READS

CONSTANT
  (*
    @type: Int;
  *)
  MAX_UNLOADS

CONSTANT
  (*
    @type: Set(Int);
  *)
  NODES

CONSTANT
  (*
    @type: Set(Int);
  *)
  KEYS

CONSTANT
  (*
    @type: Int;
  *)
  MAX_CRASHES

(*
  @type: ((a) => Nothing({ tag: Str }) | Some(a));
*)
Some(__SomeParam_26) == Variant("Some", __SomeParam_26)

(*
  @type: (() => Nothing({ tag: Str }) | Some(b));
*)
Nothing == Variant("Nothing", [tag |-> "UNIT"])

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
Follower == Variant("Follower", [tag |-> "UNIT"])

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
Recovering == Variant("Recovering", [tag |-> "UNIT"])

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
Holder == Variant("Holder", [tag |-> "UNIT"])

(*
  @type: (() => AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }));
*)
WhileItsEpochWasCurrent == Variant("WhileItsEpochWasCurrent", [tag |-> "UNIT"])

(*
  @type: (() => AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }));
*)
AfterTheEpochMovedOn == Variant("AfterTheEpochMovedOn", [tag |-> "UNIT"])

(*
  @type: (() => AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }));
*)
AfterALaterSnap == Variant("AfterALaterSnap", [tag |-> "UNIT"])

(*
  @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => Bool);
*)
starts_with(log_1555, start_1555) ==
  Len(start_1555) <= Len(log_1555)
    /\ SubSeq(log_1555, (0 + 1), (Len(start_1555))) = start_1555

(*
  @type: ((Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }))) => Bool);
*)
is_some(option_201) ==
  CASE VariantTag(option_201) = "Some"
      -> LET (*
        @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => Bool);
      *)
      __QUINT_LAMBDA0(id__196) == TRUE
      IN
      __QUINT_LAMBDA0(VariantGetUnsafe("Some", option_201))
    [] VariantTag(option_201) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA1(id__199) == FALSE
      IN
      __QUINT_LAMBDA1(VariantGetUnsafe("Nothing", option_201))

(*
  @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
*)
contains_commit(log_273, commit_273) ==
  LET (*
    @type: ((Bool, { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
  *)
  __QUINT_LAMBDA2(found_271, each_271) == found_271 \/ each_271 = commit_273
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA2, FALSE, log_273)

(*
  @type: ((Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) })) => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
*)
restore(areas_247) ==
  LET (*
    @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }) => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
  *)
  __QUINT_LAMBDA5(restored_245, area_245) ==
    CASE VariantTag(area_245["snap"]) = "Some"
        -> LET (*
          @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
        *)
        __QUINT_LAMBDA3(list_240) == list_240 \o area_245["writes"]
        IN
        __QUINT_LAMBDA3(VariantGetUnsafe("Some", area_245["snap"]))
      [] VariantTag(area_245["snap"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
        *)
        __QUINT_LAMBDA4(id__243) == restored_245
        IN
        __QUINT_LAMBDA4(VariantGetUnsafe("Nothing", area_245["snap"]))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA5, <<>>, areas_247)

(*
  @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
*)
Snap(__SnapParam_82) == Variant("Snap", __SnapParam_82)

(*
  @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
*)
Write(__WriteParam_88) == Variant("Write", __WriteParam_88)

VARIABLE
  (*
    @type: { areas: Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }), grantee: Seq(Nothing({ tag: Str }) | Some(Int)), nodes: (Int -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }), read_answers: Set(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), receipts: Set({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), shown: { read_after_takeover: Bool, repeat_answered_after_takeover: Bool, replaced_holder_reloaded: Bool, reply_refused_for_a_stored_write: Bool }, spent: { crashes: Int, drops: Int, reads: Int, steals: Int, unloads: Int }, stale_read: Bool, store_epoch: Int, store_owner: Nothing({ tag: Str }) | Some(Int), wire: Set({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) };
  *)
  state

(*
  @type: (() => { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
*)
EMPTY_AREA == [snap |-> Nothing, writes |-> <<>>]

(*
  @type: (({ snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }) => Int);
*)
area_length(area_218) ==
  (IF is_some(area_218["snap"]) THEN 1 ELSE 0) + Len(area_218["writes"])

(*
  @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
*)
BLANK_NODE ==
  [up |-> TRUE,
    role |-> Follower,
    epoch |-> 0,
    view |-> <<>>,
    loaded |-> FALSE,
    next_spot |-> 0,
    in_flight |-> Nothing]

(*
  @type: (() => Bool);
*)
every_key_has_its_receipt ==
  Cardinality(state["receipts"]) = Cardinality(KEYS) /\ state' := state

(*
  @type: (() => (Int -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }));
*)
nodes == state["nodes"]

(*
  @type: (() => { read_after_takeover: Bool, repeat_answered_after_takeover: Bool, replaced_holder_reloaded: Bool, reply_refused_for_a_stored_write: Bool });
*)
shown == state["shown"]

(*
  @type: (() => { crashes: Int, drops: Int, reads: Int, steals: Int, unloads: Int });
*)
spent == state["spent"]

(*
  @type: (() => Bool);
*)
a_read_sees_every_earlier_answer == ~(state["stale_read"])

(*
  @type: (() => Bool);
*)
no_client_is_told_of_a_write_stored_after_its_holder_was_replaced ==
  (\A commit_1709 \in state["receipts"]:
      commit_1709["landed"] = WhileItsEpochWasCurrent)
    /\ (\A list_1728 \in state["read_answers"]:
      LET (*
        @type: ((Bool, { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA6(all_early_1726, commit_1726) ==
        all_early_1726 /\ commit_1726["landed"] = WhileItsEpochWasCurrent
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA6, TRUE, list_1728))

(*
  @type: (() => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
*)
restored == restore(state["areas"])

(*
  @type: ((Int) => Bool);
*)
a_later_snap_is_stored(epoch_297) ==
  \E e_295 \in LET (*
    @type: (() => Set(Int));
  *)
  __quint_var0 == DOMAIN (state["areas"])
  IN
  IF __quint_var0 = {}
  THEN {}
  ELSE (__quint_var0 \union {0}) \ {(Len(state["areas"]))}:
    e_295 > epoch_297 /\ is_some(state["areas"][(e_295 + 1)]["snap"])

(*
  @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
*)
holds(part_369) ==
  LET (*
    @type: (() => { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  area == state["areas"][(part_369["epoch"] + 1)]
  IN
  CASE VariantTag(part_369["body"]) = "Snap"
      -> LET (*
        @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => Bool);
      *)
      __QUINT_LAMBDA12(list_363) == (area)["snap"] = Some(list_363)
      IN
      __QUINT_LAMBDA12(VariantGetUnsafe("Snap", part_369["body"]))
    [] VariantTag(part_369["body"]) = "Write"
      -> LET (*
        @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA13(commit_366) ==
        (part_369["spot"] - 1 < Len((area)["writes"])
            /\ (area)["writes"][(part_369["spot"] - 1 + 1)]["key"]
              = commit_366["key"])
          /\ (area)["writes"][(part_369["spot"] - 1 + 1)]["by"]
            = commit_366["by"]
      IN
      __QUINT_LAMBDA13(VariantGetUnsafe("Write", part_369["body"]))

(*
  @type: (() => Bool);
*)
init ==
  state
    = [store_epoch |-> 0,
      store_owner |-> Nothing,
      areas |-> <<(EMPTY_AREA)>>,
      nodes |-> [ id__1364 \in NODES |-> BLANK_NODE ],
      wire |-> {},
      receipts |-> {},
      read_answers |-> {},
      grantee |-> <<(Nothing)>>,
      stale_read |-> FALSE,
      shown |->
        [reply_refused_for_a_stored_write |-> FALSE,
          repeat_answered_after_takeover |-> FALSE,
          replaced_holder_reloaded |-> FALSE,
          read_after_takeover |-> FALSE],
      spent |->
        [crashes |-> 0, steals |-> 0, drops |-> 0, reads |-> 0, unloads |-> 0]]

(*
  @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
*)
drop_part(part_1274) ==
  (spent)["drops"] < MAX_DROPS
    /\ state'
      := [
        [
          state EXCEPT
            !["spent"] = [ (spent) EXCEPT !["drops"] = (spent)["drops"] + 1 ]
        ] EXCEPT
          !["wire"] = state["wire"] \ {part_1274}
      ]

(*
  @type: ((Int) => Bool);
*)
crash(n_1312) ==
  (nodes)[n_1312]["up"]
    /\ (spent)["crashes"] < MAX_CRASHES
    /\ state'
      := [
        [
          state EXCEPT
            !["spent"] =
              [ (spent) EXCEPT !["crashes"] = (spent)["crashes"] + 1 ]
        ] EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_1312] = [ (BLANK_NODE) EXCEPT !["up"] = FALSE ]
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
restart(n_1338) ==
  ~((nodes)[n_1338]["up"])
    /\ state'
      := [
        state EXCEPT
          !["nodes"] =
            LET (*
              @type: (() => (Int -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }));
            *)
            __quint_var1 == nodes
            IN
            [
              (__quint_var1) EXCEPT
                ![n_1338] =
                  LET (*
                    @type: (({ epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }) => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
                  *)
                  __QUINT_LAMBDA7(x_1331) == [ x_1331 EXCEPT !["up"] = TRUE ]
                  IN
                  __QUINT_LAMBDA7((__quint_var1)[n_1338])
            ]
      ]

(*
  @type: (() => Bool);
*)
an_answered_commit_is_in_every_later_restore ==
  (\A commit_1565 \in state["receipts"]:
      contains_commit((restored), commit_1565))
    /\ (\A list_1574 \in state["read_answers"]:
      starts_with((restored), list_1574))

(*
  @type: (() => Bool);
*)
a_write_stored_after_a_later_snap_is_never_restored ==
  LET (*
    @type: ((Bool, { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
  *)
  __QUINT_LAMBDA8(holds_so_far_1590, commit_1590) ==
    holds_so_far_1590 /\ commit_1590["landed"] /= AfterALaterSnap
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA8, TRUE, (restored))

(*
  @type: (() => Bool);
*)
one_commit_per_key ==
  \A key_1608 \in KEYS:
    Len(LET (*
      @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
    *)
    __QUINT_LAMBDA11(__quint_var2, __QUINT_LAMBDA10) ==
      IF LET (*
        @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA9(commit_1603) == commit_1603["key"] = key_1608
      IN
      __QUINT_LAMBDA9(__QUINT_LAMBDA10)
      THEN Append(__quint_var2, __QUINT_LAMBDA10)
      ELSE __quint_var2
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA11, <<>>, (restored)))
      <= 1

(*
  @type: ((Int) => Bool);
*)
serving(n_399) ==
  (nodes)[n_399]["up"]
    /\ (nodes)[n_399]["role"] = Holder
    /\ (nodes)[n_399]["loaded"]
    /\ (nodes)[n_399]["in_flight"] = Nothing

(*
  @type: ((Int) => Bool);
*)
load(n_1157) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_1157]
  IN
  (x)["up"]
    /\ (x)["role"] = Holder
    /\ ~((x)["loaded"])
    /\ state'
      := [
        [
          state EXCEPT
            !["shown"] =
              [
                (shown) EXCEPT
                  !["replaced_holder_reloaded"] =
                    (shown)["replaced_holder_reloaded"]
                      \/ (x)["epoch"] /= state["store_epoch"]
              ]
        ] EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_1157] =
                  [
                    [ (x) EXCEPT !["view"] = restored ] EXCEPT
                      !["loaded"] = TRUE
                  ]
            ]
      ]

(*
  @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
*)
store_receive(part_1242) ==
  LET (*
    @type: (() => { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  area == state["areas"][(part_1242["epoch"] + 1)]
  IN
  LET (*
    @type: (() => AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }));
  *)
  landed ==
    IF a_later_snap_is_stored(part_1242["epoch"])
    THEN AfterALaterSnap
    ELSE IF part_1242["epoch"] /= state["store_epoch"]
    THEN AfterTheEpochMovedOn
    ELSE WhileItsEpochWasCurrent
  IN
  area_length((area)) = part_1242["spot"]
    /\ state'
      := [
        [ state EXCEPT !["wire"] = state["wire"] \ {part_1242} ] EXCEPT
          !["areas"] =
            [
              state["areas"] EXCEPT
                ![part_1242["epoch"] + 1] =
                  CASE VariantTag(part_1242["body"]) = "Snap"
                      -> LET (*
                        @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
                      *)
                      __QUINT_LAMBDA16(list_1228) ==
                        [ (area) EXCEPT !["snap"] = Some(list_1228) ]
                      IN
                      __QUINT_LAMBDA16(VariantGetUnsafe("Snap", part_1242[
                        "body"
                      ]))
                    [] VariantTag(part_1242["body"]) = "Write"
                      -> LET (*
                        @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
                      *)
                      __QUINT_LAMBDA17(commit_1231) ==
                        [
                          (area) EXCEPT
                            !["writes"] =
                              Append((area)["writes"], [
                                commit_1231 EXCEPT
                                  !["landed"] = landed
                              ])
                        ]
                      IN
                      __QUINT_LAMBDA17(VariantGetUnsafe("Write", part_1242[
                        "body"
                      ]))
            ]
      ]

(*
  @type: (() => Bool);
*)
one_holder_per_epoch ==
  (\A a_1499 \in NODES:
      \A b_1497 \in NODES:
        LET (*
          @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
        *)
        x == (nodes)[a_1499]
        IN
        LET (*
          @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
        *)
        y == (nodes)[b_1497]
        IN
        (((a_1499 /= b_1497 /\ (x)["up"]) /\ (y)["up"])
            /\ (x)["role"] /= Follower)
          /\ (y)["role"] /= Follower
          => (x)["epoch"] /= (y)["epoch"])
    /\ LET (*
      @type: ((Bool, { snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }) => Bool);
    *)
    __QUINT_LAMBDA19(holds_so_far_1531, area_1531) ==
      holds_so_far_1531
        /\ LET (*
          @type: ((Bool, { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
        *)
        __QUINT_LAMBDA18(holds_here_1528, commit_1528) ==
          holds_here_1528
            /\ state["grantee"][(commit_1528["epoch"] + 1)]
              = Some(commit_1528["by"])
        IN
        ApaFoldSeqLeft(__QUINT_LAMBDA18, TRUE, area_1531["writes"])
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA19, TRUE, state["areas"])

(*
  @type: ((Int) => Bool);
*)
acquire(n_529) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_529]
  IN
  LET (*
    @type: (() => Bool);
  *)
  is_a_steal ==
    CASE VariantTag(state["store_owner"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA20(id__437) == FALSE
        IN
        __QUINT_LAMBDA20(VariantGetUnsafe("Nothing", state["store_owner"]))
      [] VariantTag(state["store_owner"]) = "Some"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA21(owner_440) ==
          ((nodes)[owner_440]["up"] /\ (nodes)[owner_440]["role"] /= Follower)
            /\ (nodes)[owner_440]["epoch"] = state["store_epoch"]
        IN
        __QUINT_LAMBDA21(VariantGetUnsafe("Some", state["store_owner"]))
  IN
  (x)["up"]
    /\ ~((x)["role"] /= Follower /\ (x)["epoch"] = state["store_epoch"])
    /\ (~is_a_steal \/ (spent)["steals"] < MAX_STEALS)
    /\ state'
      := [
        [
          [
            [
              [
                [ state EXCEPT !["store_epoch"] = state["store_epoch"] + 1 ] EXCEPT
                  !["store_owner"] = Some(n_529)
              ] EXCEPT
                !["areas"] = Append(state["areas"], (EMPTY_AREA))
            ] EXCEPT
              !["grantee"] = Append(state["grantee"], (Some(n_529)))
          ] EXCEPT
            !["nodes"] =
              [
                (nodes) EXCEPT
                  ![n_529] =
                    [
                      [ (BLANK_NODE) EXCEPT !["role"] = Recovering ] EXCEPT
                        !["epoch"] = state["store_epoch"] + 1
                    ]
              ]
        ] EXCEPT
          !["spent"] =
            [
              (spent) EXCEPT
                !["steals"] = (spent)["steals"] + (IF is_a_steal THEN 1 ELSE 0)
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
recheck(n_718) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_718]
  IN
  CASE VariantTag((x)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA22(id__712) == FALSE /\ state' := state
      IN
      __QUINT_LAMBDA22(VariantGetUnsafe("Nothing", (x)["in_flight"]))
    [] VariantTag((x)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA25(part_715) ==
        (x)["up"]
          /\ part_715["epoch"] = state["store_epoch"]
          /\ holds(part_715)
          /\ state'
            := (CASE VariantTag(part_715["body"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => { areas: Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }), grantee: Seq(Nothing({ tag: Str }) | Some(Int)), nodes: (Int -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }), read_answers: Set(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), receipts: Set({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), shown: { read_after_takeover: Bool, repeat_answered_after_takeover: Bool, replaced_holder_reloaded: Bool, reply_refused_for_a_stored_write: Bool }, spent: { crashes: Int, drops: Int, reads: Int, steals: Int, unloads: Int }, stale_read: Bool, store_epoch: Int, store_owner: Nothing({ tag: Str }) | Some(Int), wire: Set({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) });
                *)
                __QUINT_LAMBDA23(id__702) ==
                  [
                    state EXCEPT
                      !["nodes"] =
                        [
                          (nodes) EXCEPT
                            ![n_718] =
                              [
                                [
                                  [
                                    [
                                      (x) EXCEPT
                                        !["next_spot"] = (x)["next_spot"] + 1
                                    ] EXCEPT
                                      !["in_flight"] = Nothing
                                  ] EXCEPT
                                    !["role"] = Holder
                                ] EXCEPT
                                  !["loaded"] = TRUE
                              ]
                        ]
                  ]
                IN
                __QUINT_LAMBDA23(VariantGetUnsafe("Snap", part_715["body"]))
              [] VariantTag(part_715["body"]) = "Write"
                -> LET (*
                  @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => { areas: Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), writes: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }), grantee: Seq(Nothing({ tag: Str }) | Some(Int)), nodes: (Int -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }), read_answers: Set(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })), receipts: Set({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), shown: { read_after_takeover: Bool, repeat_answered_after_takeover: Bool, replaced_holder_reloaded: Bool, reply_refused_for_a_stored_write: Bool }, spent: { crashes: Int, drops: Int, reads: Int, steals: Int, unloads: Int }, stale_read: Bool, store_epoch: Int, store_owner: Nothing({ tag: Str }) | Some(Int), wire: Set({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) });
                *)
                __QUINT_LAMBDA24(id__705) ==
                  LET (*
                    @type: (() => { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int });
                  *)
                  stored ==
                    state["areas"][(part_715["epoch"] + 1)]["writes"][
                      (part_715["spot"] - 1 + 1)
                    ]
                  IN
                  [
                    [
                      state EXCEPT
                        !["nodes"] =
                          [
                            (nodes) EXCEPT
                              ![n_718] =
                                [
                                  [
                                    [
                                      (x) EXCEPT
                                        !["next_spot"] = (x)["next_spot"] + 1
                                    ] EXCEPT
                                      !["in_flight"] = Nothing
                                  ] EXCEPT
                                    !["view"] = Append((x)["view"], (stored))
                                ]
                          ]
                    ] EXCEPT
                      !["receipts"] = state["receipts"] \union {(stored)}
                  ]
                IN
                __QUINT_LAMBDA24(VariantGetUnsafe("Write", part_715["body"])))
      IN
      __QUINT_LAMBDA25(VariantGetUnsafe("Some", (x)["in_flight"]))

(*
  @type: ((Int) => Bool);
*)
resend(n_839) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_839]
  IN
  CASE VariantTag((x)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA26(id__833) == FALSE /\ state' := state
      IN
      __QUINT_LAMBDA26(VariantGetUnsafe("Nothing", (x)["in_flight"]))
    [] VariantTag((x)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA27(part_836) ==
        (x)["up"]
          /\ part_836["epoch"] = state["store_epoch"]
          /\ ~(part_836 \in state["wire"])
          /\ ~(holds(part_836))
          /\ state'
            := [ state EXCEPT !["wire"] = state["wire"] \union {part_836} ]
      IN
      __QUINT_LAMBDA27(VariantGetUnsafe("Some", (x)["in_flight"]))

(*
  @type: (() => Bool);
*)
a_holder_has_loaded_everything_before_it_serves ==
  \A n_1690 \in NODES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
    *)
    x == (nodes)[n_1690]
    IN
    LET (*@type: (() => Int); *) extra == Len((restored)) - Len((x)["view"]) IN
    LET (*
      @type: (() => Bool);
    *)
    own_write_is_in_flight ==
      CASE VariantTag((x)["in_flight"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA28(id__1644) == FALSE
          IN
          __QUINT_LAMBDA28(VariantGetUnsafe("Nothing", (x)["in_flight"]))
        [] VariantTag((x)["in_flight"]) = "Some"
          -> LET (*
            @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
          *)
          __QUINT_LAMBDA31(part_1647) ==
            CASE VariantTag(part_1647["body"]) = "Write"
                -> LET (*
                  @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
                *)
                __QUINT_LAMBDA29(id__1637) == TRUE
                IN
                __QUINT_LAMBDA29(VariantGetUnsafe("Write", part_1647["body"]))
              [] VariantTag(part_1647["body"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) => Bool);
                *)
                __QUINT_LAMBDA30(id__1640) == FALSE
                IN
                __QUINT_LAMBDA30(VariantGetUnsafe("Snap", part_1647["body"]))
          IN
          __QUINT_LAMBDA31(VariantGetUnsafe("Some", (x)["in_flight"]))
    IN
    (((x)["up"] /\ (x)["role"] = Holder) /\ (x)["loaded"])
      /\ (x)["epoch"] = state["store_epoch"]
      => starts_with((restored), (x)["view"])
        /\ (extra = 0 \/ (extra = 1 /\ own_write_is_in_flight))

(*
  @type: ((Int) => Bool);
*)
recover(n_596) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_596]
  IN
  LET (*
    @type: (() => { body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int });
  *)
  part == [epoch |-> (x)["epoch"], spot |-> 0, body |-> Snap((restored))]
  IN
  (x)["up"]
    /\ (x)["role"] = Recovering
    /\ (x)["in_flight"] = Nothing
    /\ (x)["epoch"] = state["store_epoch"]
    /\ state'
      := [
        [ state EXCEPT !["wire"] = state["wire"] \union {(part)} ] EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_596] =
                  [
                    [ (x) EXCEPT !["view"] = restored ] EXCEPT
                      !["in_flight"] = Some((part))
                  ]
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
sync(n_783) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_783]
  IN
  LET (*
    @type: (() => Bool);
  *)
  refuses_a_stored_write ==
    CASE VariantTag((x)["in_flight"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA32(id__735) == FALSE
        IN
        __QUINT_LAMBDA32(VariantGetUnsafe("Nothing", (x)["in_flight"]))
      [] VariantTag((x)["in_flight"]) = "Some"
        -> LET (*
          @type: (({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }) => Bool);
        *)
        __QUINT_LAMBDA33(part_738) == holds(part_738)
        IN
        __QUINT_LAMBDA33(VariantGetUnsafe("Some", (x)["in_flight"]))
  IN
  (x)["up"]
    /\ (x)["role"] /= Follower
    /\ (x)["epoch"] /= state["store_epoch"]
    /\ state'
      := [
        [
          state EXCEPT
            !["nodes"] =
              [
                (nodes) EXCEPT
                  ![n_783] = [ (BLANK_NODE) EXCEPT !["epoch"] = (x)["epoch"] ]
              ]
        ] EXCEPT
          !["shown"] =
            [
              (shown) EXCEPT
                !["reply_refused_for_a_stored_write"] =
                  (shown)["reply_refused_for_a_stored_write"]
                    \/ refuses_a_stored_write
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
read(n_1063) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_1063]
  IN
  serving(n_1063)
    /\ (x)["epoch"] = state["store_epoch"]
    /\ (spent)["reads"] < MAX_READS
    /\ state'
      := [
        [
          [
            [
              state EXCEPT
                !["spent"] =
                  [ (spent) EXCEPT !["reads"] = (spent)["reads"] + 1 ]
            ] EXCEPT
              !["stale_read"] =
                state["stale_read"]
                  \/ ~(\A commit_1016 \in state["receipts"]:
                    contains_commit((x)["view"], commit_1016))
          ] EXCEPT
            !["shown"] =
              [
                (shown) EXCEPT
                  !["read_after_takeover"] =
                    (shown)["read_after_takeover"]
                      \/ LET (*
                        @type: ((Bool, { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
                      *)
                      __QUINT_LAMBDA14(found_1040, commit_1040) ==
                        found_1040 \/ commit_1040["epoch"] < (x)["epoch"]
                      IN
                      ApaFoldSeqLeft(__QUINT_LAMBDA14, FALSE, (x)["view"])
              ]
        ] EXCEPT
          !["read_answers"] = state["read_answers"] \union {(x)["view"]}
      ]

(*
  @type: ((Int) => Bool);
*)
unload(n_1103) ==
  serving(n_1103)
    /\ (spent)["unloads"] < MAX_UNLOADS
    /\ state'
      := [
        [
          state EXCEPT
            !["spent"] =
              [ (spent) EXCEPT !["unloads"] = (spent)["unloads"] + 1 ]
        ] EXCEPT
          !["nodes"] =
            LET (*
              @type: (() => (Int -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }));
            *)
            __quint_var3 == nodes
            IN
            [
              (__quint_var3) EXCEPT
                ![n_1103] =
                  LET (*
                    @type: (({ epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) }) => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
                  *)
                  __QUINT_LAMBDA15(x_1095) ==
                    [
                      [ x_1095 EXCEPT !["view"] = <<>> ] EXCEPT
                        !["loaded"] = FALSE
                    ]
                  IN
                  __QUINT_LAMBDA15((__quint_var3)[n_1103])
            ]
      ]

(*
  @type: ((Int, Int) => Bool);
*)
request(n_971, key_971) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), up: Bool, view: Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) });
  *)
  x == (nodes)[n_971]
  IN
  LET (*
    @type: (() => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
  *)
  found ==
    LET (*
      @type: ((Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }));
    *)
    __QUINT_LAMBDA36(__quint_var4, __QUINT_LAMBDA35) ==
      IF LET (*
        @type: (({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA34(commit_859) == commit_859["key"] = key_971
      IN
      __QUINT_LAMBDA34(__QUINT_LAMBDA35)
      THEN Append(__quint_var4, __QUINT_LAMBDA35)
      ELSE __quint_var4
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA36, <<>>, (x)["view"])
  IN
  serving(n_971)
    /\ (IF Len((found)) > 0
    THEN (x)["epoch"] = state["store_epoch"]
      /\ ~((found)[(0 + 1)] \in state["receipts"])
      /\ state'
        := [
          [
            state EXCEPT
              !["receipts"] = state["receipts"] \union {(found)[(0 + 1)]}
          ] EXCEPT
            !["shown"] =
              [
                (shown) EXCEPT
                  !["repeat_answered_after_takeover"] =
                    (shown)["repeat_answered_after_takeover"]
                      \/ (found)[(0 + 1)]["epoch"] < (x)["epoch"]
              ]
        ]
    ELSE LET (*
      @type: (() => { by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int });
    *)
    write ==
      [key |-> key_971,
        epoch |-> (x)["epoch"],
        spot |-> (x)["next_spot"],
        by |-> n_971,
        landed |-> WhileItsEpochWasCurrent]
    IN
    LET (*
      @type: (() => { body: Snap(Seq({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int })) | Write({ by: Int, epoch: Int, key: Int, landed: AfterALaterSnap({ tag: Str }) | AfterTheEpochMovedOn({ tag: Str }) | WhileItsEpochWasCurrent({ tag: Str }), spot: Int }), epoch: Int, spot: Int });
    *)
    part ==
      [epoch |-> (x)["epoch"],
        spot |-> (x)["next_spot"],
        body |-> Write((write))]
    IN
    state'
      := [
        [ state EXCEPT !["wire"] = state["wire"] \union {(part)} ] EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_971] = [ (x) EXCEPT !["in_flight"] = Some((part)) ]
            ]
      ])

(*
  @type: (() => Bool);
*)
q_init == init

(*
  @type: (() => Bool);
*)
step ==
  every_key_has_its_receipt
    \/ (\E part \in state["wire"]: store_receive(part) \/ drop_part(part))
    \/ (\E n \in NODES:
      acquire(n)
        \/ recover(n)
        \/ recheck(n)
        \/ sync(n)
        \/ resend(n)
        \/ read(n)
        \/ unload(n)
        \/ load(n)
        \/ crash(n)
        \/ restart(n)
        \/ (\E key \in KEYS: request(n, key)))

(*
  @type: (() => Bool);
*)
q_step == step

================================================================================
