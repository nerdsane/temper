-------------------------------- MODULE timers --------------------------------

EXTENDS Integers, Sequences, FiniteSets, TLC, Apalache, Variants

CONSTANT
  (*
    @type: Int;
  *)
  TIME_LIMIT

CONSTANT
  (*
    @type: Int;
  *)
  FIRE_RETRIES

CONSTANT
  (*
    @type: Int;
  *)
  HOLD_FROM

CONSTANT
  (*
    @type: Int;
  *)
  SERVE_AT

CONSTANT
  (*
    @type: Set(Str);
  *)
  NODE_NAMES

(*
  @type: (() => Str);
*)
FIRST == "first"

(*
  @type: (() => Str);
*)
SECOND == "second"

CONSTANT
  (*
    @type: Int;
  *)
  CRASHES

CONSTANT
  (*
    @type: Int;
  *)
  STEALS

CONSTANT
  (*
    @type: Str;
  *)
  RULE_REMOVED

(*
  @type: (((Str -> { due: Int, retries: Int }), Str) => (Str -> { due: Int, retries: Int }));
*)
without(live_130, timer_130) ==
  [ each_128 \in DOMAIN live_130 \ {timer_130} |-> live_130[each_128] ]

VARIABLE
  (*
    @type: { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) };
  *)
  timers_kernel_state

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Bool);
*)
timers_kernel_starts_with_snap(timers_kernel_area_1490) ==
  Len(timers_kernel_area_1490) > 0
    /\ (CASE VariantTag(timers_kernel_area_1490[(0 + 1)]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA0(timers_kernel___1484) == TRUE
        IN
        __QUINT_LAMBDA0(VariantGetUnsafe("Snap", timers_kernel_area_1490[
          (0 + 1)
        ]))
      [] VariantTag(timers_kernel_area_1490[(0 + 1)]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA1(timers_kernel___1487) == FALSE
        IN
        __QUINT_LAMBDA1(VariantGetUnsafe("Stored", timers_kernel_area_1490[
          (0 + 1)
        ])))

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_commits_of(timers_kernel_area_1467) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA4(timers_kernel_commits_1465, timers_kernel_entry_1465) ==
    CASE VariantTag(timers_kernel_entry_1465) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA2(timers_kernel_commit_1460) ==
          Append(timers_kernel_commits_1465, timers_kernel_commit_1460)
        IN
        __QUINT_LAMBDA2(VariantGetUnsafe("Stored", timers_kernel_entry_1465))
      [] VariantTag(timers_kernel_entry_1465) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA3(timers_kernel___1463) == timers_kernel_commits_1465
        IN
        __QUINT_LAMBDA3(VariantGetUnsafe("Snap", timers_kernel_entry_1465))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA4, <<>>, timers_kernel_area_1467)

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_snap_list(timers_kernel_area_1509) ==
  CASE VariantTag(timers_kernel_area_1509[(0 + 1)]) = "Snap"
      -> LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA5(timers_kernel_list_1504) == timers_kernel_list_1504
      IN
      __QUINT_LAMBDA5(VariantGetUnsafe("Snap", timers_kernel_area_1509[(0 + 1)]))
    [] VariantTag(timers_kernel_area_1509[(0 + 1)]) = "Stored"
      -> LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA6(timers_kernel___1507) == <<>>
      IN
      __QUINT_LAMBDA6(VariantGetUnsafe("Stored", timers_kernel_area_1509[
        (0 + 1)
      ]))

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Cancel(timers_kernel___CancelParam_1320) ==
  Variant("Cancel", timers_kernel___CancelParam_1320)

(*
  @type: (((Str -> { due: Int, retries: Int }), Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str })) => Bool);
*)
allowed(live_288, effect_288) ==
  CASE VariantTag(effect_288) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA17(timer_280) == timer_280 \in DOMAIN live_288
      IN
      __QUINT_LAMBDA17(VariantGetUnsafe("Cancel", effect_288))
    [] VariantTag(effect_288) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA18(replace_283) == replace_283["old"] \in DOMAIN live_288
      IN
      __QUINT_LAMBDA18(VariantGetUnsafe("Replace", effect_288))
    [] OTHER
      -> (LET (*@type: ((b) => Bool); *) __QUINT_LAMBDA19(id__286) == TRUE IN
      __QUINT_LAMBDA19({}))

(*
  @type: (() => Nothing({ tag: Str }) | Some(c));
*)
timers_kernel_Nothing == Variant("Nothing", [tag |-> "UNIT"])

(*
  @type: ((d) => Nothing({ tag: Str }) | Some(d));
*)
timers_kernel_Some(timers_kernel___SomeParam_1265) ==
  Variant("Some", timers_kernel___SomeParam_1265)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
fired(commit_716, timer_716) ==
  CASE VariantTag(commit_716["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA23(fire_711) == fire_711["timer"] = timer_716
      IN
      __QUINT_LAMBDA23(VariantGetUnsafe("Fire", commit_716["effect"]))
    [] OTHER
      -> (LET (*@type: ((f) => Bool); *) __QUINT_LAMBDA24(id__714) == FALSE IN
      __QUINT_LAMBDA24({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
stopped_by_client(commit_745, timer_745) ==
  CASE VariantTag(commit_745["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA25(cancelled_737) == cancelled_737 = timer_745
      IN
      __QUINT_LAMBDA25(VariantGetUnsafe("Cancel", commit_745["effect"]))
    [] VariantTag(commit_745["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA26(replace_740) == replace_740["old"] = timer_745
      IN
      __QUINT_LAMBDA26(VariantGetUnsafe("Replace", commit_745["effect"]))
    [] OTHER
      -> (LET (*@type: ((g) => Bool); *) __QUINT_LAMBDA27(id__743) == FALSE IN
      __QUINT_LAMBDA27({}))

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_FireRetry(timers_kernel___FireRetryParam_1338) ==
  Variant("FireRetry", timers_kernel___FireRetryParam_1338)

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_GiveUp(timers_kernel___GiveUpParam_1344) ==
  Variant("GiveUp", timers_kernel___GiveUpParam_1344)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Holder == Variant("Holder", [tag |-> "UNIT"])

(*
  @type: (({ due: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Arm(timers_kernel___ArmParam_1314) ==
  Variant("Arm", timers_kernel___ArmParam_1314)

(*
  @type: (({ due: Int, old: Str, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Replace(timers_kernel___ReplaceParam_1326) ==
  Variant("Replace", timers_kernel___ReplaceParam_1326)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_with_key(timers_kernel_log_1612, timers_kernel_key_1612) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA83(__quint_var17, __QUINT_LAMBDA82) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA81(timers_kernel_commit_1610) ==
      timers_kernel_commit_1610["key"] = timers_kernel_key_1612
    IN
    __QUINT_LAMBDA81(__QUINT_LAMBDA82)
    THEN Append(__quint_var17, __QUINT_LAMBDA82)
    ELSE __quint_var17
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA83, <<>>, timers_kernel_log_1612)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_Stored(timers_kernel___StoredParam_1368) ==
  Variant("Stored", timers_kernel___StoredParam_1368)

(*
  @type: (() => Str);
*)
timers_kernel_NO_KEY == ""

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Fire(timers_kernel___FireParam_1332) ==
  Variant("Fire", timers_kernel___FireParam_1332)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Follower == Variant("Follower", [tag |-> "UNIT"])

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Recovering == Variant("Recovering", [tag |-> "UNIT"])

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_Snap(timers_kernel___SnapParam_1362) ==
  Variant("Snap", timers_kernel___SnapParam_1362)

(*
  @type: (() => Set(Str));
*)
TIMERS == { (FIRST), (SECOND) }

(*
  @type: ((Str) => Bool);
*)
handler_always_fails(timer_43) == timer_43 = SECOND

(*
  @type: ((Str) => Int);
*)
due_of(timer_54) == IF timer_54 = FIRST THEN 1 ELSE 2

(*
  @type: ((Int) => Bool);
*)
held_at(time_66) == HOLD_FROM <= time_66 /\ time_66 < SERVE_AT

(*
  @type: (() => Int);
*)
timers_kernel_now == timers_kernel_state["now"]

(*
  @type: (() => Str);
*)
timers_kernel_REMOVED == RULE_REMOVED

(*
  @type: (() => (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))));
*)
timers_kernel_areas == timers_kernel_state["areas"]

(*
  @type: (((Str -> { due: Int, retries: Int })) => Nothing({ tag: Str }) | Some(Int));
*)
earliest_due(live_333) ==
  LET (*
    @type: ((Nothing({ tag: Str }) | Some(Int), Str) => Nothing({ tag: Str }) | Some(Int));
  *)
  __QUINT_LAMBDA22(earliest_331, timer_331) ==
    CASE VariantTag(earliest_331) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA20(id__326) ==
          timers_kernel_Some(live_333[timer_331]["due"])
        IN
        __QUINT_LAMBDA20(VariantGetUnsafe("Nothing", earliest_331))
      [] VariantTag(earliest_331) = "Some"
        -> LET (*
          @type: ((Int) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA21(due_329) ==
          IF live_333[timer_331]["due"] < due_329
          THEN timers_kernel_Some(live_333[timer_331]["due"])
          ELSE earliest_331
        IN
        __QUINT_LAMBDA21(VariantGetUnsafe("Some", earliest_331))
  IN
  ApaFoldSet(__QUINT_LAMBDA22, (timers_kernel_Nothing), (DOMAIN live_333))

(*
  @type: (() => Int);
*)
timers_kernel_MAX_TIME == TIME_LIMIT

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Int);
*)
retries_of(log_764, timer_764) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA30(__quint_var2, __QUINT_LAMBDA29) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA28(commit_761) ==
      commit_761["effect"] = timers_kernel_FireRetry(timer_764)
    IN
    __QUINT_LAMBDA28(__QUINT_LAMBDA29)
    THEN Append(__quint_var2, __QUINT_LAMBDA29)
    ELSE __quint_var2
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA30, <<>>, log_764))

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Bool);
*)
gave_up(log_785, timer_785) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA33(__quint_var3, __QUINT_LAMBDA32) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA31(commit_780) ==
      commit_780["effect"] = timers_kernel_GiveUp(timer_785)
    IN
    __QUINT_LAMBDA31(__QUINT_LAMBDA32)
    THEN Append(__quint_var3, __QUINT_LAMBDA32)
    ELSE __quint_var3
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA33, <<>>, log_785))
    > 0

(*
  @type: (() => (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }));
*)
timers_kernel_nodes == timers_kernel_state["nodes"]

(*
  @type: (() => Int);
*)
timers_kernel_store_epoch == timers_kernel_state["store_epoch"]

(*
  @type: (() => Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }));
*)
timers_kernel_wire == timers_kernel_state["wire"]

(*
  @type: (() => { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
*)
timers_kernel_late_writes == timers_kernel_state["late_writes"]

(*
  @type: (() => Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }));
*)
timers_kernel_answers == timers_kernel_state["answers"]

(*
  @type: (() => Set(Str));
*)
timers_kernel_NODES == NODE_NAMES

(*
  @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
*)
timers_kernel_NEW_NODE ==
  [role |-> timers_kernel_Follower,
    epoch |-> 0,
    view |-> <<>>,
    in_flight |-> timers_kernel_Nothing,
    loaded |-> FALSE,
    next_due |-> timers_kernel_Nothing]

(*
  @type: (() => Int);
*)
timers_kernel_MAX_STEALS == STEALS

(*
  @type: (() => Int);
*)
timers_kernel_MAX_CRASHES == CRASHES

(*
  @type: ((Str) => Bool);
*)
timers_kernel_removed(timers_kernel_rule_1254) ==
  timers_kernel_REMOVED = timers_kernel_rule_1254

(*
  @type: (() => Bool);
*)
tick ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ timers_kernel_state'
      := [ timers_kernel_state EXCEPT !["now"] = timers_kernel_now + 1 ]

(*
  @type: (() => Bool);
*)
witness_an_unloaded_actor_has_a_due_timer ==
  ~(\E n_1023 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1023]
    IN
    ((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
      /\ (CASE VariantTag((me)["next_due"]) = "Some"
          -> LET (*
            @type: ((Int) => Bool);
          *)
          __QUINT_LAMBDA40(due_1016) == timers_kernel_now >= due_1016
          IN
          __QUINT_LAMBDA40(VariantGetUnsafe("Some", (me)["next_due"]))
        [] VariantTag((me)["next_due"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA41(id__1019) == FALSE
          IN
          __QUINT_LAMBDA41(VariantGetUnsafe("Nothing", (me)["next_due"]))))

(*
  @type: (() => Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), key: Str }));
*)
CLIENT_MOVES ==
  { [key |-> "arm",
      effect |-> timers_kernel_Arm([timer |-> FIRST, due |-> due_of((FIRST))])],
    [key |-> "cancel", effect |-> timers_kernel_Cancel((FIRST))],
    [key |-> "replace",
      effect |->
        timers_kernel_Replace([old |-> FIRST,
          timer |-> SECOND,
          due |-> due_of((SECOND))])] }

(*
  @type: (() => Bool);
*)
witness_a_fire_is_in_flight_when_its_holder_is_replaced ==
  ~(\E n_1066 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1066]
    IN
    (me)["epoch"] < timers_kernel_store_epoch
      /\ (CASE VariantTag((me)["in_flight"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA42(id__1059) == FALSE
          IN
          __QUINT_LAMBDA42(VariantGetUnsafe("Nothing", (me)["in_flight"]))
        [] VariantTag((me)["in_flight"]) = "Some"
          -> LET (*
            @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
          *)
          __QUINT_LAMBDA45(part_1062) ==
            CASE VariantTag(part_1062["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
                *)
                __QUINT_LAMBDA43(commit_1052) == fired(commit_1052, (FIRST))
                IN
                __QUINT_LAMBDA43(VariantGetUnsafe("Stored", part_1062["entry"]))
              [] VariantTag(part_1062["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
                *)
                __QUINT_LAMBDA44(id__1055) == FALSE
                IN
                __QUINT_LAMBDA44(VariantGetUnsafe("Snap", part_1062["entry"]))
          IN
          __QUINT_LAMBDA45(VariantGetUnsafe("Some", (me)["in_flight"]))))

(*
  @type: ((Str, { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
timers_kernel_stage(timers_kernel_n_1701, timers_kernel_memory_1701, timers_kernel_entry_1701) ==
  LET (*
    @type: (() => { entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int });
  *)
  timers_kernel_part ==
    [epoch |-> timers_kernel_memory_1701["epoch"],
      position |->
        Len((timers_kernel_areas)[timers_kernel_memory_1701["epoch"]]),
      entry |-> timers_kernel_entry_1701]
  IN
  timers_kernel_state'
    := [
      [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![timers_kernel_n_1701] =
                  [
                    timers_kernel_memory_1701 EXCEPT
                      !["in_flight"] = timers_kernel_Some((timers_kernel_part))
                  ]
            ]
      ] EXCEPT
        !["wire"] = timers_kernel_wire \union {(timers_kernel_part)}
    ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_serving(timers_kernel_n_1657) ==
  (timers_kernel_nodes)[timers_kernel_n_1657]["role"] = timers_kernel_Holder
    /\ (timers_kernel_nodes)[timers_kernel_n_1657]["loaded"]
    /\ (timers_kernel_nodes)[timers_kernel_n_1657]["in_flight"]
      = timers_kernel_Nothing

(*
  @type: ((Str) => Bool);
*)
timers_kernel_holds_current_epoch(timers_kernel_n_1632) ==
  (timers_kernel_nodes)[timers_kernel_n_1632]["role"] /= timers_kernel_Follower
    /\ (timers_kernel_nodes)[timers_kernel_n_1632]["epoch"]
      = timers_kernel_store_epoch

(*
  @type: ((Str) => Bool);
*)
timers_kernel_crash(timers_kernel_n_2062) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (timers_kernel_nodes)[timers_kernel_n_2062]["role"]
      /= timers_kernel_Follower
    /\ timers_kernel_state["crashes"] < timers_kernel_MAX_CRASHES
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["nodes"] =
              [
                (timers_kernel_nodes) EXCEPT
                  ![timers_kernel_n_2062] = timers_kernel_NEW_NODE
              ]
        ] EXCEPT
          !["crashes"] = timers_kernel_state["crashes"] + 1
      ]

(*
  @type: (() => Bool);
*)
timers_kernel_init ==
  timers_kernel_state
    = [store_epoch |-> 0,
      areas |->
        [
          timers_kernel___2076 \in
            0 .. (1 + timers_kernel_MAX_CRASHES) + timers_kernel_MAX_STEALS |->
            <<>>
        ],
      nodes |->
        [
          timers_kernel___2082 \in timers_kernel_NODES |->
            timers_kernel_NEW_NODE
        ],
      wire |-> {},
      now |-> 0,
      answers |-> {},
      late_writes |-> [after_replacement |-> {}, after_takeover |-> {}],
      crashes |-> 0,
      steals |-> 0]

(*
  @type: (((Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_restore(timers_kernel_all_areas_1570) ==
  LET (*
    @type: (() => Set(Int));
  *)
  timers_kernel_snapped ==
    {
      timers_kernel_e_1525 \in DOMAIN timers_kernel_all_areas_1570:
        timers_kernel_starts_with_snap(timers_kernel_all_areas_1570[
          timers_kernel_e_1525
        ])
    }
  IN
  IF timers_kernel_snapped = {}
  THEN <<>>
  ELSE IF timers_kernel_removed("RESTORE-NEWEST")
  THEN LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Int) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA7(timers_kernel_commits_1544, timers_kernel_e_1544) ==
    timers_kernel_commits_1544
      \o timers_kernel_commits_of(timers_kernel_all_areas_1570[
        timers_kernel_e_1544
      ])
  IN
  ApaFoldSet(__QUINT_LAMBDA7, <<>>, (timers_kernel_snapped))
  ELSE LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_newest_area ==
    timers_kernel_all_areas_1570[
      LET (*
        @type: ((Int, Int) => Int);
      *)
      __QUINT_LAMBDA8(timers_kernel_a_1557, timers_kernel_b_1557) ==
        IF timers_kernel_a_1557 > timers_kernel_b_1557
        THEN timers_kernel_a_1557
        ELSE timers_kernel_b_1557
      IN
      ApaFoldSet(__QUINT_LAMBDA8, 0, (timers_kernel_snapped))
    ]
  IN
  timers_kernel_snap_list((timers_kernel_newest_area))
    \o timers_kernel_commits_of((timers_kernel_newest_area))

(*
  @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
*)
after_commit(live_240, commit_240) ==
  CASE VariantTag(commit_240["effect"]) = "Arm"
      -> LET (*
        @type: (({ due: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA61(arm_220) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var8 == live_240
        IN
        LET (*@type: (() => Set(Str)); *) __quint_var9 == DOMAIN __quint_var8 IN
        [
          __quint_var10 \in {arm_220["timer"]} \union __quint_var9 |->
            IF __quint_var10 = arm_220["timer"]
            THEN [due |-> arm_220["due"], retries |-> 0]
            ELSE (__quint_var8)[__quint_var10]
        ]
      IN
      __QUINT_LAMBDA61(VariantGetUnsafe("Arm", commit_240["effect"]))
    [] VariantTag(commit_240["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA62(timer_223) ==
        IF timers_kernel_removed("CANCEL-REMOVES")
        THEN live_240
        ELSE without(live_240, timer_223)
      IN
      __QUINT_LAMBDA62(VariantGetUnsafe("Cancel", commit_240["effect"]))
    [] VariantTag(commit_240["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA63(replace_226) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        kept ==
          IF timers_kernel_removed("REPLACE-CANCELS")
          THEN live_240
          ELSE without(live_240, replace_226["old"])
        IN
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var11 == kept
        IN
        LET (*
          @type: (() => Set(Str));
        *)
        __quint_var12 == DOMAIN __quint_var11
        IN
        [
          __quint_var13 \in {replace_226["timer"]} \union __quint_var12 |->
            IF __quint_var13 = replace_226["timer"]
            THEN [due |-> replace_226["due"], retries |-> 0]
            ELSE (__quint_var11)[__quint_var13]
        ]
      IN
      __QUINT_LAMBDA63(VariantGetUnsafe("Replace", commit_240["effect"]))
    [] VariantTag(commit_240["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA64(fire_229) == without(live_240, fire_229["timer"])
      IN
      __QUINT_LAMBDA64(VariantGetUnsafe("Fire", commit_240["effect"]))
    [] VariantTag(commit_240["effect"]) = "FireRetry"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA66(timer_232) ==
        IF timers_kernel_removed("RETRY-COUNTED")
          \/ ~(timer_232 \in DOMAIN live_240)
        THEN live_240
        ELSE LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var14 == live_240
        IN
        [
          (__quint_var14) EXCEPT
            ![timer_232] =
              LET (*
                @type: (({ due: Int, retries: Int }) => { due: Int, retries: Int });
              *)
              __QUINT_LAMBDA65(each_211) ==
                [ each_211 EXCEPT !["retries"] = each_211["retries"] + 1 ]
              IN
              __QUINT_LAMBDA65((__quint_var14)[timer_232])
        ]
      IN
      __QUINT_LAMBDA66(VariantGetUnsafe("FireRetry", commit_240["effect"]))
    [] VariantTag(commit_240["effect"]) = "GiveUp"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA67(timer_235) == without(live_240, timer_235)
      IN
      __QUINT_LAMBDA67(VariantGetUnsafe("GiveUp", commit_240["effect"]))
    [] VariantTag(commit_240["effect"]) = "Move"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA68(id__238) == live_240
      IN
      __QUINT_LAMBDA68(VariantGetUnsafe("Move", commit_240["effect"]))

(*
  @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }, { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => Bool);
*)
timers_kernel_store_receive(timers_kernel_part_1908, timers_kernel_late_writes_after_1908) ==
  LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_area == (timers_kernel_areas)[timers_kernel_part_1908["epoch"]]
  IN
  (timers_kernel_removed("G-POS")
      \/ timers_kernel_part_1908["position"] = Len((timers_kernel_area)))
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["areas"] =
              [
                (timers_kernel_areas) EXCEPT
                  ![timers_kernel_part_1908["epoch"]] =
                    Append((timers_kernel_area), timers_kernel_part_1908[
                      "entry"
                    ])
              ]
        ] EXCEPT
          !["late_writes"] = timers_kernel_late_writes_after_1908
      ]

(*
  @type: ((Str, Int) => Bool);
*)
timers_kernel_take_the_next_epoch(timers_kernel_n_1757, timers_kernel_steals_after_1757) ==
  LET (*
    @type: (() => Int);
  *)
  timers_kernel_new_epoch ==
    IF timers_kernel_removed("G-BUMP")
    THEN timers_kernel_store_epoch
    ELSE timers_kernel_store_epoch + 1
  IN
  ~(timers_kernel_holds_current_epoch(timers_kernel_n_1757))
    /\ timers_kernel_state'
      := [
        [
          [
            timers_kernel_state EXCEPT
              !["store_epoch"] = timers_kernel_new_epoch
          ] EXCEPT
            !["nodes"] =
              [
                (timers_kernel_nodes) EXCEPT
                  ![timers_kernel_n_1757] =
                    [
                      [
                        (timers_kernel_NEW_NODE) EXCEPT
                          !["role"] = timers_kernel_Recovering
                      ] EXCEPT
                        !["epoch"] = timers_kernel_new_epoch
                    ]
              ]
        ] EXCEPT
          !["steals"] = timers_kernel_steals_after_1757
      ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recheck(timers_kernel_n_2025) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_2025]
  IN
  CASE VariantTag((timers_kernel_me)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA84(timers_kernel___2019) ==
        FALSE /\ timers_kernel_state' := timers_kernel_state
      IN
      __QUINT_LAMBDA84(VariantGetUnsafe("Nothing", (timers_kernel_me)[
        "in_flight"
      ]))
    [] VariantTag((timers_kernel_me)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
      *)
      __QUINT_LAMBDA87(timers_kernel_part_2022) ==
        LET (*
          @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
        *)
        timers_kernel_area ==
          (timers_kernel_areas)[timers_kernel_part_2022["epoch"]]
        IN
        (timers_kernel_removed("G-ACK")
            \/ (timers_kernel_part_2022["position"] < Len((timers_kernel_area))
              /\ (timers_kernel_area)[(timers_kernel_part_2022["position"] + 1)]
                = timers_kernel_part_2022["entry"]))
          /\ (timers_kernel_removed("G-RECHECK")
            \/ (timers_kernel_me)["epoch"] = timers_kernel_store_epoch)
          /\ timers_kernel_state'
            := (CASE VariantTag(timers_kernel_part_2022["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA85(timers_kernel___2008) ==
                  [
                    timers_kernel_state EXCEPT
                      !["nodes"] =
                        [
                          (timers_kernel_nodes) EXCEPT
                            ![timers_kernel_n_2025] =
                              [
                                [
                                  [
                                    (timers_kernel_me) EXCEPT
                                      !["role"] = timers_kernel_Holder
                                  ] EXCEPT
                                    !["in_flight"] = timers_kernel_Nothing
                                ] EXCEPT
                                  !["loaded"] = TRUE
                              ]
                        ]
                  ]
                IN
                __QUINT_LAMBDA85(VariantGetUnsafe("Snap", timers_kernel_part_2022[
                  "entry"
                ]))
              [] VariantTag(timers_kernel_part_2022["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA86(timers_kernel_commit_2011) ==
                  [
                    [
                      timers_kernel_state EXCEPT
                        !["nodes"] =
                          [
                            (timers_kernel_nodes) EXCEPT
                              ![timers_kernel_n_2025] =
                                [
                                  [
                                    (timers_kernel_me) EXCEPT
                                      !["view"] =
                                        Append((timers_kernel_me)["view"], timers_kernel_commit_2011)
                                  ] EXCEPT
                                    !["in_flight"] = timers_kernel_Nothing
                                ]
                          ]
                    ] EXCEPT
                      !["answers"] =
                        timers_kernel_answers
                          \union {[asked |-> timers_kernel_commit_2011["effect"],
                            commit |-> timers_kernel_commit_2011]}
                  ]
                IN
                __QUINT_LAMBDA86(VariantGetUnsafe("Stored", timers_kernel_part_2022[
                  "entry"
                ])))
      IN
      __QUINT_LAMBDA87(VariantGetUnsafe("Some", (timers_kernel_me)["in_flight"]))

(*
  @type: (() => Bool);
*)
q_init == timers_kernel_init

(*
  @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_restored == timers_kernel_restore((timers_kernel_areas))

(*
  @type: (() => Bool);
*)
a_part_lands ==
  \E part \in timers_kernel_wire:
    timers_kernel_store_receive(part, (timers_kernel_late_writes))

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => (Str -> { due: Int, retries: Int }));
*)
live_timers(log_257) ==
  LET (*
    @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
  *)
  __QUINT_LAMBDA77(live_255, commit_255) == after_commit(live_255, commit_255)
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA77, (SetAsFun({})), log_257)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
every_fire_found_its_timer_live(log_834) ==
  LET (*
    @type: (({ holds: Bool, live: (Str -> { due: Int, retries: Int }) }, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { holds: Bool, live: (Str -> { due: Int, retries: Int }) });
  *)
  __QUINT_LAMBDA80(so_far_830, commit_830) ==
    [live |-> after_commit(so_far_830["live"], commit_830),
      holds |->
        so_far_830["holds"]
          /\ (CASE VariantTag(commit_830["effect"]) = "Fire"
              -> LET (*
                @type: (({ at: Int, timer: Str }) => Bool);
              *)
              __QUINT_LAMBDA78(fire_822) ==
                fire_822["timer"] \in DOMAIN (so_far_830["live"])
              IN
              __QUINT_LAMBDA78(VariantGetUnsafe("Fire", commit_830["effect"]))
            [] OTHER
              -> (LET (*
                @type: ((j) => Bool);
              *)
              __QUINT_LAMBDA79(id__825) == TRUE
              IN
              __QUINT_LAMBDA79({})))]
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA80, [live |-> SetAsFun({}), holds |-> TRUE], log_834)[
    "holds"
  ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_acquire_lost_actor(timers_kernel_n_1775) ==
  ~(\E timers_kernel_other_1766 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_1766))
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_1775, timers_kernel_state[
      "steals"
    ])

(*
  @type: ((Str) => Bool);
*)
timers_kernel_steal(timers_kernel_n_1802) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (\E timers_kernel_other_1787 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_1787))
    /\ timers_kernel_state["steals"] < timers_kernel_MAX_STEALS
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_1802, (timers_kernel_state[
      "steals"
    ]
      + 1))

(*
  @type: (() => Bool);
*)
witness_a_cancel_stops_a_due_timer ==
  ~(timers_kernel_now >= due_of((FIRST))
    /\ Len(LET (*
      @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
    *)
    __QUINT_LAMBDA11(__quint_var0, __QUINT_LAMBDA10) ==
      IF LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
      *)
      __QUINT_LAMBDA9(commit_1121) ==
        commit_1121["effect"] = timers_kernel_Cancel((FIRST))
      IN
      __QUINT_LAMBDA9(__QUINT_LAMBDA10)
      THEN Append(__quint_var0, __QUINT_LAMBDA10)
      ELSE __quint_var0
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA11, <<>>, (timers_kernel_restored)))
      > 0)

(*
  @type: (() => Bool);
*)
witness_a_timer_due_while_held_fires_once_served ==
  ~(Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA16(__quint_var1, __QUINT_LAMBDA15) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA14(commit_1186) ==
      CASE VariantTag(commit_1186["effect"]) = "Fire"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA12(fire_1181) ==
            held_at((due_of(fire_1181["timer"]))) /\ fire_1181["at"] >= SERVE_AT
          IN
          __QUINT_LAMBDA12(VariantGetUnsafe("Fire", commit_1186["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((a) => Bool);
          *)
          __QUINT_LAMBDA13(id__1184) == FALSE
          IN
          __QUINT_LAMBDA13({}))
    IN
    __QUINT_LAMBDA14(__QUINT_LAMBDA15)
    THEN Append(__quint_var1, __QUINT_LAMBDA15)
    ELSE __quint_var1
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA16, <<>>, (timers_kernel_restored)))
    > 0)

(*
  @type: (() => Bool);
*)
no_fire_before_its_due_time ==
  LET (*
    @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
  *)
  __QUINT_LAMBDA36(holds_925, commit_925) ==
    holds_925
      /\ (CASE VariantTag(commit_925["effect"]) = "Fire"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA34(fire_919) ==
            fire_919["at"] >= due_of(fire_919["timer"])
          IN
          __QUINT_LAMBDA34(VariantGetUnsafe("Fire", commit_925["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((h) => Bool);
          *)
          __QUINT_LAMBDA35(id__922) == TRUE
          IN
          __QUINT_LAMBDA35({})))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA36, TRUE, (timers_kernel_restored))

(*
  @type: (() => Bool);
*)
no_fire_while_held ==
  LET (*
    @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
  *)
  __QUINT_LAMBDA39(holds_951, commit_951) ==
    holds_951
      /\ (CASE VariantTag(commit_951["effect"]) = "Fire"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA37(fire_945) == ~(held_at(fire_945["at"]))
          IN
          __QUINT_LAMBDA37(VariantGetUnsafe("Fire", commit_951["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((i) => Bool);
          *)
          __QUINT_LAMBDA38(id__948) == TRUE
          IN
          __QUINT_LAMBDA38({})))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA39, TRUE, (timers_kernel_restored))

(*
  @type: (() => Bool);
*)
witness_a_second_fire_is_written_and_stays_hidden ==
  ~(\E old_epoch_1104 \in DOMAIN timers_kernel_areas:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA48(__quint_var4, __QUINT_LAMBDA47) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA46(commit_1082) == fired(commit_1082, (FIRST))
        IN
        __QUINT_LAMBDA46(__QUINT_LAMBDA47)
        THEN Append(__quint_var4, __QUINT_LAMBDA47)
        ELSE __quint_var4
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA48, <<>>, (timers_kernel_commits_of((timers_kernel_areas)[
        old_epoch_1104
      ]))))
        > 0
      /\ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA51(__quint_var5, __QUINT_LAMBDA50) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA49(commit_1098) ==
          fired(commit_1098, (FIRST)) /\ commit_1098["epoch"] > old_epoch_1104
        IN
        __QUINT_LAMBDA49(__QUINT_LAMBDA50)
        THEN Append(__quint_var5, __QUINT_LAMBDA50)
        ELSE __quint_var5
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA51, <<>>, (timers_kernel_restored)))
        > 0)

(*
  @type: (() => Bool);
*)
witness_a_replace_races_a_fire ==
  ~(Len(LET (*
      @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
    *)
    __QUINT_LAMBDA54(__quint_var6, __QUINT_LAMBDA53) ==
      IF LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
      *)
      __QUINT_LAMBDA52(commit_1135) == stopped_by_client(commit_1135, (FIRST))
      IN
      __QUINT_LAMBDA52(__QUINT_LAMBDA53)
      THEN Append(__quint_var6, __QUINT_LAMBDA53)
      ELSE __quint_var6
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA54, <<>>, (timers_kernel_restored)))
      > 0
    /\ (\E part_1156 \in timers_kernel_wire:
      CASE VariantTag(part_1156["entry"]) = "Stored"
          -> LET (*
            @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
          *)
          __QUINT_LAMBDA55(commit_1151) == fired(commit_1151, (FIRST))
          IN
          __QUINT_LAMBDA55(VariantGetUnsafe("Stored", part_1156["entry"]))
        [] VariantTag(part_1156["entry"]) = "Snap"
          -> LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
          *)
          __QUINT_LAMBDA56(id__1154) == FALSE
          IN
          __QUINT_LAMBDA56(VariantGetUnsafe("Snap", part_1156["entry"]))))

(*
  @type: (() => Bool);
*)
witness_a_give_up_follows_a_takeover ==
  ~(gave_up((timers_kernel_restored), (SECOND))
    /\ LET (*
      @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA60(found_1231, commit_1231) ==
      found_1231
        \/ (commit_1231["effect"] = timers_kernel_FireRetry((SECOND))
          /\ Len(LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
          *)
          __QUINT_LAMBDA59(__quint_var7, __QUINT_LAMBDA58) ==
            IF LET (*
              @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
            *)
            __QUINT_LAMBDA57(other_1224) ==
              other_1224["effect"] = timers_kernel_GiveUp((SECOND))
                /\ other_1224["epoch"] > commit_1231["epoch"]
            IN
            __QUINT_LAMBDA57(__QUINT_LAMBDA58)
            THEN Append(__quint_var7, __QUINT_LAMBDA58)
            ELSE __quint_var7
          IN
          ApaFoldSeqLeft(__QUINT_LAMBDA59, <<>>, (timers_kernel_restored)))
            > 0)
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA60, FALSE, (timers_kernel_restored)))

(*
  @type: ((Str) => Bool);
*)
wake_for_due_timer(n_627) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_627]
  IN
  (me)["role"] = timers_kernel_Holder
    /\ ~((me)["loaded"])
    /\ (CASE VariantTag((me)["next_due"]) = "Some"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA69(due_602) == timers_kernel_now >= due_602
        IN
        __QUINT_LAMBDA69(VariantGetUnsafe("Some", (me)["next_due"]))
      [] VariantTag((me)["next_due"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA70(id__605) == FALSE
        IN
        __QUINT_LAMBDA70(VariantGetUnsafe("Nothing", (me)["next_due"])))
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_627] =
                  [
                    [
                      [ (me) EXCEPT !["view"] = timers_kernel_restored ] EXCEPT
                        !["loaded"] = TRUE
                    ] EXCEPT
                      !["next_due"] = timers_kernel_Nothing
                  ]
            ]
      ]

(*
  @type: (() => Bool);
*)
a_cancelled_or_replaced_timer_never_fires ==
  \A timer_881 \in TIMERS:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA73(__quint_var15, __QUINT_LAMBDA72) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA71(commit_865) == stopped_by_client(commit_865, timer_881)
        IN
        __QUINT_LAMBDA71(__QUINT_LAMBDA72)
        THEN Append(__quint_var15, __QUINT_LAMBDA72)
        ELSE __quint_var15
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA73, <<>>, (timers_kernel_restored)))
        = 0
      \/ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA76(__quint_var16, __QUINT_LAMBDA75) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA74(commit_875) == fired(commit_875, timer_881)
        IN
        __QUINT_LAMBDA74(__QUINT_LAMBDA75)
        THEN Append(__quint_var16, __QUINT_LAMBDA75)
        ELSE __quint_var16
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA76, <<>>, (timers_kernel_restored)))
        = 0

(*
  @type: (() => Bool);
*)
a_give_up_is_recorded_after_every_retry ==
  \A timer_973 \in TIMERS:
    retries_of((timers_kernel_restored), timer_973) <= FIRE_RETRIES
      /\ (~(gave_up((timers_kernel_restored), timer_973))
        \/ retries_of((timers_kernel_restored), timer_973) = FIRE_RETRIES)

(*
  @type: ((Str, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), key: Str }) => Bool);
*)
request(n_411, move_411) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_411]
  IN
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  memory ==
    IF (me)["loaded"]
    THEN me
    ELSE [
      [
        [ (me) EXCEPT !["view"] = timers_kernel_restored ] EXCEPT
          !["loaded"] = TRUE
      ] EXCEPT
        !["next_due"] = timers_kernel_Nothing
    ]
  IN
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (me)["role"] = timers_kernel_Holder
    /\ (me)["in_flight"] = timers_kernel_Nothing
    /\ Len((timers_kernel_with_key((memory)["view"], move_411["key"]))) = 0
    /\ allowed((live_timers((memory)["view"])), move_411["effect"])
    /\ timers_kernel_stage(n_411, (memory), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> move_411["key"],
      effect |-> move_411["effect"]])))

(*
  @type: (() => Bool);
*)
nothing_left_to_do ==
  timers_kernel_now > timers_kernel_MAX_TIME
    /\ live_timers((timers_kernel_restored)) = SetAsFun({})
    /\ timers_kernel_state' := timers_kernel_state

(*
  @type: (() => Bool);
*)
a_fire_applies_once ==
  every_fire_found_its_timer_live((timers_kernel_restored))
    /\ (\A timer_853 \in TIMERS:
      Cardinality({
        answer_848 \in timers_kernel_answers:
          fired(answer_848["commit"], timer_853)
      })
        <= 1)

(*
  @type: ((Str) => Bool);
*)
unload(n_575) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_575]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  timers_kernel_serving(n_575)
    /\ live /= SetAsFun({})
    /\ (\A timer_547 \in DOMAIN live:
      (live)[timer_547]["due"] > timers_kernel_now)
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_575] =
                  [
                    [
                      [ (me) EXCEPT !["view"] = <<>> ] EXCEPT
                        !["loaded"] = FALSE
                    ] EXCEPT
                      !["next_due"] =
                        IF timers_kernel_removed("G-WAKE")
                        THEN timers_kernel_Nothing
                        ELSE earliest_due((live))
                  ]
            ]
      ]

(*
  @type: (() => Bool);
*)
a_replace_leaves_one_timer_live ==
  LET (*
    @type: (() => Set(Str));
  *)
  live == DOMAIN (live_timers((timers_kernel_restored)))
  IN
  ~(FIRST \in live /\ SECOND \in live)

(*
  @type: ((Str, Str) => Bool);
*)
start_fire(n_518, timer_518) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_518]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  LET (*@type: (() => Bool); *) is_live == timer_518 \in DOMAIN live IN
  LET (*
    @type: (() => Bool);
  *)
  is_due == is_live /\ timers_kernel_now >= (live)[timer_518]["due"]
  IN
  LET (*
    @type: (() => Bool);
  *)
  retries_left ==
    (is_live /\ (live)[timer_518]["retries"] < FIRE_RETRIES)
      /\ ~(timers_kernel_removed("RETRIES-FIRST"))
  IN
  timers_kernel_serving(n_518)
    /\ (timers_kernel_removed("HOLD-WAITS") \/ ~(held_at((timers_kernel_now))))
    /\ (timers_kernel_removed("G-LIVE") \/ is_live)
    /\ ((timers_kernel_removed("G-DUE") \/ ~is_live) \/ is_due)
    /\ ((~(timers_kernel_removed("GIVE-UP")) \/ retries_left)
      \/ ~(handler_always_fails(timer_518)))
    /\ timers_kernel_stage(n_518, (me), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> timers_kernel_NO_KEY,
      effect |->
        IF ~(handler_always_fails(timer_518))
        THEN timers_kernel_Fire([timer |-> timer_518, at |-> timers_kernel_now])
        ELSE IF retries_left
        THEN timers_kernel_FireRetry(timer_518)
        ELSE timers_kernel_GiveUp(timer_518)])))

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recover(timers_kernel_n_1866) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_1866]
  IN
  LET (*
    @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  timers_kernel_view ==
    IF timers_kernel_removed("G-LOAD")
    THEN (timers_kernel_me)["view"]
    ELSE timers_kernel_restored
  IN
  (timers_kernel_me)["role"] = timers_kernel_Recovering
    /\ (timers_kernel_me)["in_flight"] = timers_kernel_Nothing
    /\ (timers_kernel_me)["epoch"] = timers_kernel_store_epoch
    /\ (IF timers_kernel_removed("SNAP-FIRST")
    THEN timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![timers_kernel_n_1866] =
                  [
                    [
                      [
                        (timers_kernel_me) EXCEPT
                          !["role"] = timers_kernel_Holder
                      ] EXCEPT
                        !["view"] = timers_kernel_view
                    ] EXCEPT
                      !["loaded"] = TRUE
                  ]
            ]
      ]
    ELSE timers_kernel_stage(timers_kernel_n_1866, [
      (timers_kernel_me) EXCEPT
        !["view"] = timers_kernel_view
    ], (timers_kernel_Snap((timers_kernel_view)))))

(*
  @type: (() => Bool);
*)
timers_kernel_kernel_step ==
  \E timers_kernel_n \in timers_kernel_NODES:
    timers_kernel_acquire_lost_actor(timers_kernel_n)
      \/ timers_kernel_steal(timers_kernel_n)
      \/ timers_kernel_recover(timers_kernel_n)
      \/ timers_kernel_recheck(timers_kernel_n)
      \/ timers_kernel_crash(timers_kernel_n)

(*
  @type: (() => Bool);
*)
step ==
  a_part_lands
    \/ timers_kernel_kernel_step
    \/ tick
    \/ nothing_left_to_do
    \/ (\E n \in NODE_NAMES:
      unload(n)
        \/ wake_for_due_timer(n)
        \/ (\E move \in CLIENT_MOVES: request(n, move))
        \/ (\E timer \in TIMERS: start_fire(n, timer)))

(*
  @type: (() => Bool);
*)
every_timer_ends_under_a_fair_schedule ==
  WF_timers_kernel_state(step)
    => <>(timers_kernel_now > timers_kernel_MAX_TIME
      /\ live_timers((timers_kernel_restored)) = SetAsFun({}))

(*
  @type: (() => Bool);
*)
q_step == step

================================================================================
