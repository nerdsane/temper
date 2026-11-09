------------------------------ MODULE timers_port ------------------------------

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
  MAX_UNLOADS

CONSTANT
  (*
    @type: Int;
  *)
  MAX_FAILURES

CONSTANT
  (*
    @type: Int;
  *)
  LAST_TIME

CONSTANT
  (*
    @type: Int;
  *)
  NODE_COUNT

CONSTANT
  (*
    @type: Bool;
  *)
  LAST_NODE_RUNS_BEHIND

CONSTANT
  (*
    @type: Str;
  *)
  WORKLOAD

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
  @type: (((Int -> Int), Int) => (Int -> Int));
*)
without(live_309, arming_309) ==
  [ each_307 \in DOMAIN live_309 \ {arming_309} |-> live_309[each_307] ]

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
  @type: ((Int) => Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }));
*)
Arm(__ArmParam_62) == Variant("Arm", __ArmParam_62)

(*
  @type: ((Int) => Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }));
*)
Cancel(__CancelParam_68) == Variant("Cancel", __CancelParam_68)

(*
  @type: (({ arming: Int, due: Int }) => Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }));
*)
Replace(__ReplaceParam_74) == Variant("Replace", __ReplaceParam_74)

(*
  @type: ((Int) => Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }));
*)
Fire(__FireParam_80) == Variant("Fire", __FireParam_80)

(*
  @type: ((Int) => Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }));
*)
GiveUp(__GiveUpParam_86) == Variant("GiveUp", __GiveUpParam_86)

(*
  @type: (({ live: (Int -> Int), record: { at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int } }, Int) => Bool);
*)
is_at_or_after_due(each_1623, arming_1623) ==
  IF arming_1623 \in DOMAIN (each_1623["live"])
  THEN each_1623["record"]["at"] >= each_1623["live"][arming_1623]
  ELSE TRUE

(*
  @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
*)
Snap(__SnapParam_111) == Variant("Snap", __SnapParam_111)

(*
  @type: (({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
*)
Write(__WriteParam_117) == Variant("Write", __WriteParam_117)

(*
  @type: ((Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) })) => Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
*)
restore(areas_468) ==
  LET (*
    @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), { snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }) => Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
  *)
  __QUINT_LAMBDA11(restored_466, area_466) ==
    CASE VariantTag(area_466["snap"]) = "Some"
        -> LET (*
          @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
        *)
        __QUINT_LAMBDA9(list_461) == list_461 \o area_466["writes"]
        IN
        __QUINT_LAMBDA9(VariantGetUnsafe("Some", area_466["snap"]))
      [] VariantTag(area_466["snap"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
        *)
        __QUINT_LAMBDA10(id__464) == restored_466
        IN
        __QUINT_LAMBDA10(VariantGetUnsafe("Nothing", area_466["snap"]))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA11, <<>>, areas_468)

VARIABLE
  (*
    @type: { areas: Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }), nodes: (Int -> { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }), now: Int, spent: { crashes: Int, failures: Int, steals: Int, unloads: Int }, store_epoch: Int, store_owner: Nothing({ tag: Str }) | Some(Int), wire: Set({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) };
  *)
  state

(*
  @type: (() => Set(Int));
*)
NODES == 0 .. NODE_COUNT - 1

(*
  @type: ((Int) => Int);
*)
offset_of(n_254) ==
  IF n_254 = 0
  THEN 1
  ELSE IF n_254 = NODE_COUNT - 1 /\ LAST_NODE_RUNS_BEHIND THEN -1 ELSE 0

(*
  @type: (() => Seq(Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int })));
*)
REQUESTS ==
  IF WORKLOAD = "arm"
  THEN <<(Arm(1))>>
  ELSE IF WORKLOAD = "two_arms"
  THEN <<(Arm(1)), (Arm(2))>>
  ELSE IF WORKLOAD = "arm_replace_cancel"
  THEN <<(Arm(1)), (Replace([arming |-> 0, due |-> 2])), (Cancel(1))>>
  ELSE <<(Arm(1)), (Arm(2)), (Replace([arming |-> 0, due |-> 2])), (Cancel(1))>>

(*
  @type: (((Int -> Int), Int, Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int })) => (Int -> Int));
*)
apply(live_362, position_362, move_362) ==
  CASE VariantTag(move_362) = "Arm"
      -> LET (*
        @type: ((Int) => (Int -> Int));
      *)
      __QUINT_LAMBDA0(due_348) ==
        LET (*@type: (() => (Int -> Int)); *) __quint_var0 == live_362 IN
        LET (*@type: (() => Set(Int)); *) __quint_var1 == DOMAIN __quint_var0 IN
        [
          __quint_var2 \in {position_362} \union __quint_var1 |->
            IF __quint_var2 = position_362
            THEN due_348
            ELSE (__quint_var0)[__quint_var2]
        ]
      IN
      __QUINT_LAMBDA0(VariantGetUnsafe("Arm", move_362))
    [] VariantTag(move_362) = "Cancel"
      -> LET (*
        @type: ((Int) => (Int -> Int));
      *)
      __QUINT_LAMBDA1(arming_351) == without(live_362, arming_351)
      IN
      __QUINT_LAMBDA1(VariantGetUnsafe("Cancel", move_362))
    [] VariantTag(move_362) = "Fire"
      -> LET (*
        @type: ((Int) => (Int -> Int));
      *)
      __QUINT_LAMBDA2(arming_354) == without(live_362, arming_354)
      IN
      __QUINT_LAMBDA2(VariantGetUnsafe("Fire", move_362))
    [] VariantTag(move_362) = "GiveUp"
      -> LET (*
        @type: ((Int) => (Int -> Int));
      *)
      __QUINT_LAMBDA3(arming_357) == without(live_362, arming_357)
      IN
      __QUINT_LAMBDA3(VariantGetUnsafe("GiveUp", move_362))
    [] VariantTag(move_362) = "Replace"
      -> LET (*
        @type: (({ arming: Int, due: Int }) => (Int -> Int));
      *)
      __QUINT_LAMBDA4(replace_360) ==
        LET (*
          @type: (() => (Int -> Int));
        *)
        __quint_var3 == without(live_362, replace_360["arming"])
        IN
        LET (*@type: (() => Set(Int)); *) __quint_var4 == DOMAIN __quint_var3 IN
        [
          __quint_var5 \in {position_362} \union __quint_var4 |->
            IF __quint_var5 = position_362
            THEN replace_360["due"]
            ELSE (__quint_var3)[__quint_var5]
        ]
      IN
      __QUINT_LAMBDA4(VariantGetUnsafe("Replace", move_362))

(*
  @type: (((Int -> Int)) => Nothing({ tag: Str }) | Some(Int));
*)
earliest(live_439) ==
  LET (*
    @type: ((Nothing({ tag: Str }) | Some(Int), Int) => Nothing({ tag: Str }) | Some(Int));
  *)
  __QUINT_LAMBDA7(so_far_437, arming_437) ==
    CASE VariantTag(so_far_437) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA5(id__432) == Some(live_439[arming_437])
        IN
        __QUINT_LAMBDA5(VariantGetUnsafe("Nothing", so_far_437))
      [] VariantTag(so_far_437) = "Some"
        -> LET (*
          @type: ((Int) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA6(due_435) ==
          IF live_439[arming_437] < due_435
          THEN Some(live_439[arming_437])
          ELSE so_far_437
        IN
        __QUINT_LAMBDA6(VariantGetUnsafe("Some", so_far_437))
  IN
  ApaFoldSet(__QUINT_LAMBDA7, (Nothing), (DOMAIN live_439))

(*
  @type: (() => { snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
*)
EMPTY_AREA == [snap |-> Nothing, writes |-> <<>>]

(*
  @type: ((Int) => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
*)
blank_node(offset_280) ==
  [up |-> TRUE,
    role |-> Follower,
    epoch |-> 0,
    view |-> <<>>,
    loaded |-> FALSE,
    next_spot |-> 0,
    in_flight |-> Nothing,
    timer |-> Nothing,
    a_delivery_failed |-> FALSE,
    offset |-> offset_280]

(*
  @type: (({ a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }) => Bool);
*)
is_serving(x_571) ==
  ((x_571["up"] /\ x_571["role"] = Holder) /\ x_571["loaded"])
    /\ x_571["in_flight"] = Nothing

(*
  @type: (() => (Int -> { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }));
*)
nodes == state["nodes"]

(*
  @type: (() => { crashes: Int, failures: Int, steals: Int, unloads: Int });
*)
spent == state["spent"]

(*
  @type: (() => Int);
*)
now == state["now"]

(*
  @type: (() => Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
*)
restored == restore(state["areas"])

(*
  @type: (({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) => Bool);
*)
store_receive(part_1372) ==
  LET (*
    @type: (() => { snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  area == state["areas"][(part_1372["epoch"] + 1)]
  IN
  state'
    := [
      [ state EXCEPT !["wire"] = state["wire"] \ {part_1372} ] EXCEPT
        !["areas"] =
          [
            state["areas"] EXCEPT
              ![part_1372["epoch"] + 1] =
                CASE VariantTag(part_1372["body"]) = "Snap"
                    -> LET (*
                      @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => { snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
                    *)
                    __QUINT_LAMBDA13(list_1360) ==
                      [ (area) EXCEPT !["snap"] = Some(list_1360) ]
                    IN
                    __QUINT_LAMBDA13(VariantGetUnsafe("Snap", part_1372["body"]))
                  [] VariantTag(part_1372["body"]) = "Write"
                    -> LET (*
                      @type: (({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => { snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
                    *)
                    __QUINT_LAMBDA14(record_1363) ==
                      [
                        (area) EXCEPT
                          !["writes"] =
                            Append((area)["writes"], [
                              record_1363 EXCEPT
                                !["late"] =
                                  part_1372["epoch"] /= state["store_epoch"]
                            ])
                      ]
                    IN
                    __QUINT_LAMBDA14(VariantGetUnsafe("Write", part_1372["body"]))
          ]
    ]

(*
  @type: (({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) => Bool);
*)
holds(part_547) ==
  LET (*
    @type: (() => { snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  area == state["areas"][(part_547["epoch"] + 1)]
  IN
  CASE VariantTag(part_547["body"]) = "Snap"
      -> LET (*
        @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => Bool);
      *)
      __QUINT_LAMBDA21(list_541) == (area)["snap"] = Some(list_541)
      IN
      __QUINT_LAMBDA21(VariantGetUnsafe("Snap", part_547["body"]))
    [] VariantTag(part_547["body"]) = "Write"
      -> LET (*
        @type: (({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA22(record_544) ==
        (part_547["spot"] - 1 < Len((area)["writes"])
            /\ (area)["writes"][(part_547["spot"] - 1 + 1)]["move"]
              = record_544["move"])
          /\ (area)["writes"][(part_547["spot"] - 1 + 1)]["by"]
            = record_544["by"]
      IN
      __QUINT_LAMBDA22(VariantGetUnsafe("Write", part_547["body"]))

(*
  @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => (Int -> Int));
*)
fold_list(list_400) ==
  LET (*
    @type: (({ live: (Int -> Int), position: Int }, { at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => { live: (Int -> Int), position: Int });
  *)
  __QUINT_LAMBDA8(so_far_396, record_396) ==
    [live |->
        apply(so_far_396["live"], so_far_396["position"], record_396["move"]),
      position |-> so_far_396["position"] + 1]
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA8, [live |-> SetAsFun({}), position |-> 0], list_400)[
    "live"
  ]

(*
  @type: (() => Bool);
*)
init ==
  state
    = [store_epoch |-> 0,
      store_owner |-> Nothing,
      areas |-> <<(EMPTY_AREA)>>,
      nodes |-> [ n_1455 \in NODES |-> blank_node((offset_of(n_1455))) ],
      wire |-> {},
      now |-> 0,
      spent |-> [crashes |-> 0, steals |-> 0, unloads |-> 0, failures |-> 0]]

(*
  @type: ((Int) => Bool);
*)
unload(n_1268) ==
  is_serving((nodes)[n_1268])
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
              @type: (() => (Int -> { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }));
            *)
            __quint_var7 == nodes
            IN
            [
              (__quint_var7) EXCEPT
                ![n_1268] =
                  LET (*
                    @type: (({ a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }) => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
                  *)
                  __QUINT_LAMBDA12(x_1260) ==
                    [
                      [ x_1260 EXCEPT !["view"] = <<>> ] EXCEPT
                        !["loaded"] = FALSE
                    ]
                  IN
                  __QUINT_LAMBDA12((__quint_var7)[n_1268])
            ]
      ]

(*
  @type: (() => Bool);
*)
tick == now < LAST_TIME /\ state' := [ state EXCEPT !["now"] = now + 1 ]

(*
  @type: (() => Bool);
*)
is_a_steal ==
  CASE VariantTag(state["store_owner"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA23(id__603) == FALSE
      IN
      __QUINT_LAMBDA23(VariantGetUnsafe("Nothing", state["store_owner"]))
    [] VariantTag(state["store_owner"]) = "Some"
      -> LET (*
        @type: ((Int) => Bool);
      *)
      __QUINT_LAMBDA24(owner_606) ==
        ((nodes)[owner_606]["up"] /\ (nodes)[owner_606]["role"] /= Follower)
          /\ (nodes)[owner_606]["epoch"] = state["store_epoch"]
      IN
      __QUINT_LAMBDA24(VariantGetUnsafe("Some", state["store_owner"]))

(*
  @type: ((Int) => Bool);
*)
recheck(n_1011) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_1011]
  IN
  CASE VariantTag((x)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA25(id__1005) == FALSE /\ state' := state
      IN
      __QUINT_LAMBDA25(VariantGetUnsafe("Nothing", (x)["in_flight"]))
    [] VariantTag((x)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA28(part_1008) ==
        (x)["up"]
          /\ part_1008["epoch"] = state["store_epoch"]
          /\ holds(part_1008)
          /\ state'
            := (CASE VariantTag(part_1008["body"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => { areas: Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }), nodes: (Int -> { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }), now: Int, spent: { crashes: Int, failures: Int, steals: Int, unloads: Int }, store_epoch: Int, store_owner: Nothing({ tag: Str }) | Some(Int), wire: Set({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) });
                *)
                __QUINT_LAMBDA26(id__995) ==
                  [
                    state EXCEPT
                      !["nodes"] =
                        [
                          (nodes) EXCEPT
                            ![n_1011] =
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
                __QUINT_LAMBDA26(VariantGetUnsafe("Snap", part_1008["body"]))
              [] VariantTag(part_1008["body"]) = "Write"
                -> LET (*
                  @type: (({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => { areas: Seq({ snap: Nothing({ tag: Str }) | Some(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })), writes: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }), nodes: (Int -> { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }), now: Int, spent: { crashes: Int, failures: Int, steals: Int, unloads: Int }, store_epoch: Int, store_owner: Nothing({ tag: Str }) | Some(Int), wire: Set({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) });
                *)
                __QUINT_LAMBDA27(id__998) ==
                  [
                    state EXCEPT
                      !["nodes"] =
                        [
                          (nodes) EXCEPT
                            ![n_1011] =
                              [
                                [
                                  [
                                    (x) EXCEPT
                                      !["next_spot"] = (x)["next_spot"] + 1
                                  ] EXCEPT
                                    !["in_flight"] = Nothing
                                ] EXCEPT
                                  !["view"] =
                                    Append((x)["view"], state["areas"][
                                      (part_1008["epoch"] + 1)
                                    ][
                                      "writes"
                                    ][
                                      (part_1008["spot"] - 1 + 1)
                                    ])
                              ]
                        ]
                  ]
                IN
                __QUINT_LAMBDA27(VariantGetUnsafe("Write", part_1008["body"])))
      IN
      __QUINT_LAMBDA28(VariantGetUnsafe("Some", (x)["in_flight"]))

(*
  @type: ((Int) => Bool);
*)
delivery_fails(n_1226) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_1226]
  IN
  is_serving((x))
    /\ (CASE VariantTag((x)["timer"]) = "Some"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA31(row_1192) == now + (x)["offset"] >= row_1192
        IN
        __QUINT_LAMBDA31(VariantGetUnsafe("Some", (x)["timer"]))
      [] VariantTag((x)["timer"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA32(id__1195) == FALSE
        IN
        __QUINT_LAMBDA32(VariantGetUnsafe("Nothing", (x)["timer"])))
    /\ (spent)["failures"] < MAX_FAILURES
    /\ state'
      := [
        [
          state EXCEPT
            !["spent"] =
              [ (spent) EXCEPT !["failures"] = (spent)["failures"] + 1 ]
        ] EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_1226] = [ (x) EXCEPT !["a_delivery_failed"] = TRUE ]
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
load(n_1306) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_1306]
  IN
  (x)["up"]
    /\ (x)["role"] = Holder
    /\ ~((x)["loaded"])
    /\ state'
      := [
        state EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_1306] =
                  [
                    [ (x) EXCEPT !["view"] = restored ] EXCEPT
                      !["loaded"] = TRUE
                  ]
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
crash(n_1416) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_1416]
  IN
  (x)["up"]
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
                ![n_1416] =
                  [ (blank_node((x)["offset"])) EXCEPT !["up"] = FALSE ]
            ]
      ]

(*
  @type: ((Int) => Bool);
*)
recover(n_900) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_900]
  IN
  LET (*
    @type: (() => { body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int });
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
                ![n_900] =
                  [
                    [
                      [
                        (x) EXCEPT
                          !["timer"] =
                            IF Len((restored)) = 0
                            THEN Nothing
                            ELSE (restored)[(Len((restored)) - 1 + 1)]["next"]
                      ] EXCEPT
                        !["view"] = restored
                    ] EXCEPT
                      !["in_flight"] = Some((part))
                  ]
            ]
      ]

(*
  @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => Set({ live: (Int -> Int), record: { at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int } }));
*)
with_live_before(list_1558) ==
  {
    [record |-> list_1558[(position_1556 + 1)],
      live |-> fold_list((SubSeq(list_1558, (0 + 1), position_1556)))]:
      position_1556 \in
        (LET (*@type: (() => Set(Int)); *) __quint_var6 == DOMAIN list_1558 IN
        IF __quint_var6 = {}
        THEN {}
        ELSE (__quint_var6 \union {0}) \ {(Len(list_1558))})
  }

(*
  @type: (() => Bool);
*)
no_arming_is_live == fold_list((restored)) = SetAsFun({}) /\ state' := state

(*
  @type: (() => Bool);
*)
each_commit_stores_the_next_due_time_after_it ==
  \A position_1672 \in LET (*
    @type: (() => Set(Int));
  *)
  __quint_var8 == DOMAIN restored
  IN
  IF __quint_var8 = {}
  THEN {}
  ELSE (__quint_var8 \union {0}) \ {(Len((restored)))}:
    (restored)[(position_1672 + 1)]["next"]
      = earliest((fold_list((SubSeq((restored), (0 + 1), (position_1672 + 1))))))

(*
  @type: (({ a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) }, Int) => Bool);
*)
is_deliverable(x_1127, arming_1127) ==
  LET (*@type: (() => Int); *) clock == now + x_1127["offset"] IN
  LET (*@type: (() => (Int -> Int)); *) live == fold_list(x_1127["view"]) IN
  ((is_serving(x_1127)
        /\ (CASE VariantTag(x_1127["timer"]) = "Some"
            -> LET (*
              @type: ((Int) => Bool);
            *)
            __QUINT_LAMBDA29(row_1108) == clock >= row_1108
            IN
            __QUINT_LAMBDA29(VariantGetUnsafe("Some", x_1127["timer"]))
          [] VariantTag(x_1127["timer"]) = "Nothing"
            -> LET (*
              @type: (({ tag: Str }) => Bool);
            *)
            __QUINT_LAMBDA30(id__1111) == FALSE
            IN
            __QUINT_LAMBDA30(VariantGetUnsafe("Nothing", x_1127["timer"]))))
      /\ arming_1127 \in DOMAIN live)
    /\ clock >= (live)[arming_1127]

(*
  @type: ((Int) => Bool);
*)
acquire(n_817) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_817]
  IN
  (x)["up"]
    /\ ~((x)["role"] /= Follower /\ (x)["epoch"] = state["store_epoch"])
    /\ ~(is_a_steal /\ (spent)["steals"] >= MAX_STEALS)
    /\ state'
      := [
        [
          [
            [
              [
                state EXCEPT
                  !["spent"] =
                    [
                      (spent) EXCEPT
                        !["steals"] =
                          (spent)["steals"] + (IF is_a_steal THEN 1 ELSE 0)
                    ]
              ] EXCEPT
                !["store_epoch"] = state["store_epoch"] + 1
            ] EXCEPT
              !["store_owner"] = Some(n_817)
          ] EXCEPT
            !["areas"] = Append(state["areas"], (EMPTY_AREA))
        ] EXCEPT
          !["nodes"] =
            [
              (nodes) EXCEPT
                ![n_817] =
                  [
                    [
                      (blank_node((x)["offset"])) EXCEPT
                        !["role"] = Recovering
                    ] EXCEPT
                      !["epoch"] = state["store_epoch"] + 1
                  ]
            ]
      ]

(*
  @type: (() => Bool);
*)
a_holders_timer_is_the_next_due_time ==
  \A n_1743 \in NODES:
    LET (*
      @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
    *)
    x == (nodes)[n_1743]
    IN
    LET (*
      @type: (() => Nothing({ tag: Str }) | Some(Int));
    *)
    expected ==
      CASE VariantTag((x)["in_flight"]) = "Some"
          -> LET (*
            @type: (({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }) => Nothing({ tag: Str }) | Some(Int));
          *)
          __QUINT_LAMBDA35(part_1712) ==
            CASE VariantTag(part_1712["body"]) = "Write"
                -> LET (*
                  @type: (({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => Nothing({ tag: Str }) | Some(Int));
                *)
                __QUINT_LAMBDA33(record_1702) ==
                  IF holds(part_1712)
                  THEN earliest((fold_list((restored))))
                  ELSE record_1702["next"]
                IN
                __QUINT_LAMBDA33(VariantGetUnsafe("Write", part_1712["body"]))
              [] VariantTag(part_1712["body"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) => Nothing({ tag: Str }) | Some(Int));
                *)
                __QUINT_LAMBDA34(id__1705) == earliest((fold_list((restored))))
                IN
                __QUINT_LAMBDA34(VariantGetUnsafe("Snap", part_1712["body"]))
          IN
          __QUINT_LAMBDA35(VariantGetUnsafe("Some", (x)["in_flight"]))
        [] VariantTag((x)["in_flight"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Nothing({ tag: Str }) | Some(Int));
          *)
          __QUINT_LAMBDA36(id__1715) == earliest((fold_list((restored))))
          IN
          __QUINT_LAMBDA36(VariantGetUnsafe("Nothing", (x)["in_flight"]))
    IN
    ((x)["up"] /\ (x)["role"] = Holder) /\ (x)["epoch"] = state["store_epoch"]
      => (x)["timer"] = expected

(*
  @type: ((Int, Nothing({ tag: Str }) | Some(Int), Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int })) => Bool);
*)
stage(n_728, key_728, move_728) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_728]
  IN
  LET (*
    @type: (() => Bool);
  *)
  ends_an_arming ==
    CASE VariantTag(move_728) = "Fire"
        -> LET (*@type: ((Int) => Bool); *) __QUINT_LAMBDA37(id__628) == TRUE IN
        __QUINT_LAMBDA37(VariantGetUnsafe("Fire", move_728))
      [] VariantTag(move_728) = "GiveUp"
        -> LET (*@type: ((Int) => Bool); *) __QUINT_LAMBDA38(id__631) == TRUE IN
        __QUINT_LAMBDA38(VariantGetUnsafe("GiveUp", move_728))
      [] OTHER
        -> (LET (*@type: ((f) => Bool); *) __QUINT_LAMBDA39(id__634) == FALSE IN
        __QUINT_LAMBDA39({}))
  IN
  LET (*
    @type: (() => Nothing({ tag: Str }) | Some(Int));
  *)
  next_due ==
    earliest((apply((fold_list((x)["view"])), (Len((x)["view"])), move_728)))
  IN
  LET (*
    @type: (() => { at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int });
  *)
  record ==
    [key |-> key_728,
      move |-> move_728,
      next |-> next_due,
      at |-> IF ends_an_arming THEN now + (x)["offset"] ELSE 0,
      epoch |-> (x)["epoch"],
      spot |-> (x)["next_spot"],
      by |-> n_728,
      late |-> FALSE]
  IN
  LET (*
    @type: (() => { body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int });
  *)
  part ==
    [epoch |-> (x)["epoch"],
      spot |-> (x)["next_spot"],
      body |-> Write((record))]
  IN
  state'
    := [
      [ state EXCEPT !["wire"] = state["wire"] \union {(part)} ] EXCEPT
        !["nodes"] =
          [
            (nodes) EXCEPT
              ![n_728] =
                [
                  [
                    [ (x) EXCEPT !["in_flight"] = Some((part)) ] EXCEPT
                      !["timer"] = next_due
                  ] EXCEPT
                    !["a_delivery_failed"] =
                      (x)["a_delivery_failed"] /\ ~ends_an_arming
                ]
          ]
    ]

(*
  @type: (() => Bool);
*)
q_init == init

(*
  @type: (() => Bool);
*)
a_fire_applies_once_and_only_while_its_arming_is_live ==
  \A each_1592 \in with_live_before((restored)):
    CASE VariantTag(each_1592["record"]["move"]) = "Fire"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA15(arming_1584) ==
          arming_1584 \in DOMAIN (each_1592["live"])
        IN
        __QUINT_LAMBDA15(VariantGetUnsafe("Fire", each_1592["record"]["move"]))
      [] VariantTag(each_1592["record"]["move"]) = "GiveUp"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA16(arming_1587) ==
          arming_1587 \in DOMAIN (each_1592["live"])
        IN
        __QUINT_LAMBDA16(VariantGetUnsafe("GiveUp", each_1592["record"]["move"]))
      [] OTHER
        -> (LET (*@type: ((d) => Bool); *) __QUINT_LAMBDA17(id__1590) == TRUE IN
        __QUINT_LAMBDA17({}))

(*
  @type: (() => Bool);
*)
a_fire_is_never_early_against_stored_time ==
  \A each_1651 \in with_live_before((restored)):
    CASE VariantTag(each_1651["record"]["move"]) = "Fire"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA18(arming_1643) ==
          is_at_or_after_due(each_1651, arming_1643)
        IN
        __QUINT_LAMBDA18(VariantGetUnsafe("Fire", each_1651["record"]["move"]))
      [] VariantTag(each_1651["record"]["move"]) = "GiveUp"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA19(arming_1646) ==
          is_at_or_after_due(each_1651, arming_1646)
        IN
        __QUINT_LAMBDA19(VariantGetUnsafe("GiveUp", each_1651["record"]["move"]))
      [] OTHER
        -> (LET (*@type: ((e) => Bool); *) __QUINT_LAMBDA20(id__1649) == TRUE IN
        __QUINT_LAMBDA20({}))

(*
  @type: ((Int, Int) => Bool);
*)
request(n_1079, key_1079) ==
  LET (*
    @type: (() => { a_delivery_failed: Bool, epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ body: Snap(Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int })) | Write({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), epoch: Int, spot: Int }), loaded: Bool, next_spot: Int, offset: Int, role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), timer: Nothing({ tag: Str }) | Some(Int), up: Bool, view: Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) });
  *)
  x == (nodes)[n_1079]
  IN
  LET (*
    @type: (() => Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }));
  *)
  move == (REQUESTS)[(key_1079 + 1)]
  IN
  LET (*@type: (() => (Int -> Int)); *) live == fold_list((x)["view"]) IN
  is_serving((x))
    /\ Len(LET (*
      @type: ((Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }), { at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => Seq({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }));
    *)
    __QUINT_LAMBDA42(__quint_var9, __QUINT_LAMBDA41) ==
      IF LET (*
        @type: (({ at: Int, by: Int, epoch: Int, key: Nothing({ tag: Str }) | Some(Int), late: Bool, move: Arm(Int) | Cancel(Int) | Fire(Int) | GiveUp(Int) | Replace({ arming: Int, due: Int }), next: Nothing({ tag: Str }) | Some(Int), spot: Int }) => Bool);
      *)
      __QUINT_LAMBDA40(record_1043) == record_1043["key"] = Some(key_1079)
      IN
      __QUINT_LAMBDA40(__QUINT_LAMBDA41)
      THEN Append(__quint_var9, __QUINT_LAMBDA41)
      ELSE __quint_var9
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA42, <<>>, (x)["view"]))
      = 0
    /\ (CASE VariantTag((move)) = "Cancel"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA43(arming_1062) == arming_1062 \in DOMAIN live
        IN
        __QUINT_LAMBDA43(VariantGetUnsafe("Cancel", (move)))
      [] VariantTag((move)) = "Replace"
        -> LET (*
          @type: (({ arming: Int, due: Int }) => Bool);
        *)
        __QUINT_LAMBDA44(replace_1065) == replace_1065["arming"] \in DOMAIN live
        IN
        __QUINT_LAMBDA44(VariantGetUnsafe("Replace", (move)))
      [] OTHER
        -> (LET (*@type: ((g) => Bool); *) __QUINT_LAMBDA45(id__1068) == TRUE IN
        __QUINT_LAMBDA45({})))
    /\ stage(n_1079, (Some(key_1079)), (move))

(*
  @type: ((Int, Int) => Bool);
*)
deliver(n_1145, arming_1145) ==
  is_deliverable((nodes)[n_1145], arming_1145)
    /\ stage(n_1145, (Nothing), (Fire(arming_1145)))

(*
  @type: ((Int, Int) => Bool);
*)
give_up(n_1168, arming_1168) ==
  (nodes)[n_1168]["a_delivery_failed"]
    /\ is_deliverable((nodes)[n_1168], arming_1168)
    /\ stage(n_1168, (Nothing), (GiveUp(arming_1168)))

(*
  @type: (() => Bool);
*)
step ==
  no_arming_is_live
    \/ tick
    \/ (\E part \in state["wire"]: store_receive(part))
    \/ (\E n \in NODES:
      acquire(n)
        \/ recover(n)
        \/ recheck(n)
        \/ delivery_fails(n)
        \/ unload(n)
        \/ load(n)
        \/ crash(n)
        \/ (\E key \in LET (*
          @type: (() => Set(Int));
        *)
        __quint_var10 == DOMAIN REQUESTS
        IN
        IF __quint_var10 = {}
        THEN {}
        ELSE (__quint_var10 \union {0}) \ {(Len((REQUESTS)))}:
          request(n, key))
        \/ (\E arming \in DOMAIN (fold_list((nodes)[n]["view"])):
          deliver(n, arming) \/ give_up(n, arming)))

(*
  @type: (() => Bool);
*)
q_step == step

================================================================================
