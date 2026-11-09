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
    @type: Set(Str);
  *)
  NODE_NAMES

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
without(live_114, timer_114) ==
  [ each_112 \in DOMAIN live_114 \ {timer_114} |-> live_114[each_112] ]

VARIABLE
  (*
    @type: { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) };
  *)
  timers_kernel_state

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Bool);
*)
timers_kernel_starts_with_snap(timers_kernel_area_1410) ==
  Len(timers_kernel_area_1410) > 0
    /\ (CASE VariantTag(timers_kernel_area_1410[(0 + 1)]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA0(timers_kernel___1404) == TRUE
        IN
        __QUINT_LAMBDA0(VariantGetUnsafe("Snap", timers_kernel_area_1410[
          (0 + 1)
        ]))
      [] VariantTag(timers_kernel_area_1410[(0 + 1)]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA1(timers_kernel___1407) == FALSE
        IN
        __QUINT_LAMBDA1(VariantGetUnsafe("Stored", timers_kernel_area_1410[
          (0 + 1)
        ])))

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_commits_of(timers_kernel_area_1387) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA4(timers_kernel_commits_1385, timers_kernel_entry_1385) ==
    CASE VariantTag(timers_kernel_entry_1385) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA2(timers_kernel_commit_1380) ==
          Append(timers_kernel_commits_1385, timers_kernel_commit_1380)
        IN
        __QUINT_LAMBDA2(VariantGetUnsafe("Stored", timers_kernel_entry_1385))
      [] VariantTag(timers_kernel_entry_1385) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA3(timers_kernel___1383) == timers_kernel_commits_1385
        IN
        __QUINT_LAMBDA3(VariantGetUnsafe("Snap", timers_kernel_entry_1385))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA4, <<>>, timers_kernel_area_1387)

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_snap_list(timers_kernel_area_1429) ==
  CASE VariantTag(timers_kernel_area_1429[(0 + 1)]) = "Snap"
      -> LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA5(timers_kernel_list_1424) == timers_kernel_list_1424
      IN
      __QUINT_LAMBDA5(VariantGetUnsafe("Snap", timers_kernel_area_1429[(0 + 1)]))
    [] VariantTag(timers_kernel_area_1429[(0 + 1)]) = "Stored"
      -> LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA6(timers_kernel___1427) == <<>>
      IN
      __QUINT_LAMBDA6(VariantGetUnsafe("Stored", timers_kernel_area_1429[
        (0 + 1)
      ]))

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Cancel(timers_kernel___CancelParam_1240) ==
  Variant("Cancel", timers_kernel___CancelParam_1240)

(*
  @type: (((Str -> { due: Int, retries: Int }), Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str })) => Bool);
*)
allowed(live_272, effect_272) ==
  CASE VariantTag(effect_272) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA12(timer_264) == timer_264 \in DOMAIN live_272
      IN
      __QUINT_LAMBDA12(VariantGetUnsafe("Cancel", effect_272))
    [] VariantTag(effect_272) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA13(replace_267) == replace_267["old"] \in DOMAIN live_272
      IN
      __QUINT_LAMBDA13(VariantGetUnsafe("Replace", effect_272))
    [] OTHER
      -> (LET (*@type: ((a) => Bool); *) __QUINT_LAMBDA14(id__270) == TRUE IN
      __QUINT_LAMBDA14({}))

(*
  @type: (() => Nothing({ tag: Str }) | Some(b));
*)
timers_kernel_Nothing == Variant("Nothing", [tag |-> "UNIT"])

(*
  @type: ((c) => Nothing({ tag: Str }) | Some(c));
*)
timers_kernel_Some(timers_kernel___SomeParam_1185) ==
  Variant("Some", timers_kernel___SomeParam_1185)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
fired(commit_694, timer_694) ==
  CASE VariantTag(commit_694["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA18(fire_689) == fire_689["timer"] = timer_694
      IN
      __QUINT_LAMBDA18(VariantGetUnsafe("Fire", commit_694["effect"]))
    [] OTHER
      -> (LET (*@type: ((e) => Bool); *) __QUINT_LAMBDA19(id__692) == FALSE IN
      __QUINT_LAMBDA19({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
stopped_by_client(commit_723, timer_723) ==
  CASE VariantTag(commit_723["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA20(cancelled_715) == cancelled_715 = timer_723
      IN
      __QUINT_LAMBDA20(VariantGetUnsafe("Cancel", commit_723["effect"]))
    [] VariantTag(commit_723["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA21(replace_718) == replace_718["old"] = timer_723
      IN
      __QUINT_LAMBDA21(VariantGetUnsafe("Replace", commit_723["effect"]))
    [] OTHER
      -> (LET (*@type: ((f) => Bool); *) __QUINT_LAMBDA22(id__721) == FALSE IN
      __QUINT_LAMBDA22({}))

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_FireRetry(timers_kernel___FireRetryParam_1258) ==
  Variant("FireRetry", timers_kernel___FireRetryParam_1258)

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_GiveUp(timers_kernel___GiveUpParam_1264) ==
  Variant("GiveUp", timers_kernel___GiveUpParam_1264)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Holder == Variant("Holder", [tag |-> "UNIT"])

(*
  @type: (({ due: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Arm(timers_kernel___ArmParam_1234) ==
  Variant("Arm", timers_kernel___ArmParam_1234)

(*
  @type: (({ due: Int, old: Str, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Replace(timers_kernel___ReplaceParam_1246) ==
  Variant("Replace", timers_kernel___ReplaceParam_1246)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_with_key(timers_kernel_log_1532, timers_kernel_key_1532) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA75(__quint_var16, __QUINT_LAMBDA74) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA73(timers_kernel_commit_1530) ==
      timers_kernel_commit_1530["key"] = timers_kernel_key_1532
    IN
    __QUINT_LAMBDA73(__QUINT_LAMBDA74)
    THEN Append(__quint_var16, __QUINT_LAMBDA74)
    ELSE __quint_var16
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA75, <<>>, timers_kernel_log_1532)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_Stored(timers_kernel___StoredParam_1288) ==
  Variant("Stored", timers_kernel___StoredParam_1288)

(*
  @type: (() => Str);
*)
timers_kernel_NO_KEY == ""

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Fire(timers_kernel___FireParam_1252) ==
  Variant("Fire", timers_kernel___FireParam_1252)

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
timers_kernel_Snap(timers_kernel___SnapParam_1282) ==
  Variant("Snap", timers_kernel___SnapParam_1282)

(*
  @type: (() => Set(Str));
*)
TIMERS == { (FIRST), (SECOND) }

(*
  @type: ((Str) => Bool);
*)
handler_always_fails(timer_39) == timer_39 = SECOND

(*
  @type: ((Str) => Int);
*)
due_of(timer_50) == IF timer_50 = FIRST THEN 1 ELSE 2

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
earliest_due(live_317) ==
  LET (*
    @type: ((Nothing({ tag: Str }) | Some(Int), Str) => Nothing({ tag: Str }) | Some(Int));
  *)
  __QUINT_LAMBDA17(earliest_315, timer_315) ==
    CASE VariantTag(earliest_315) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA15(id__310) ==
          timers_kernel_Some(live_317[timer_315]["due"])
        IN
        __QUINT_LAMBDA15(VariantGetUnsafe("Nothing", earliest_315))
      [] VariantTag(earliest_315) = "Some"
        -> LET (*
          @type: ((Int) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA16(due_313) ==
          IF live_317[timer_315]["due"] < due_313
          THEN timers_kernel_Some(live_317[timer_315]["due"])
          ELSE earliest_315
        IN
        __QUINT_LAMBDA16(VariantGetUnsafe("Some", earliest_315))
  IN
  ApaFoldSet(__QUINT_LAMBDA17, (timers_kernel_Nothing), (DOMAIN live_317))

(*
  @type: (() => Int);
*)
timers_kernel_MAX_TIME == TIME_LIMIT

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Int);
*)
retries_of(log_742, timer_742) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA25(__quint_var1, __QUINT_LAMBDA24) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA23(commit_739) ==
      commit_739["effect"] = timers_kernel_FireRetry(timer_742)
    IN
    __QUINT_LAMBDA23(__QUINT_LAMBDA24)
    THEN Append(__quint_var1, __QUINT_LAMBDA24)
    ELSE __quint_var1
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA25, <<>>, log_742))

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Bool);
*)
gave_up(log_763, timer_763) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA28(__quint_var2, __QUINT_LAMBDA27) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA26(commit_758) ==
      commit_758["effect"] = timers_kernel_GiveUp(timer_763)
    IN
    __QUINT_LAMBDA26(__QUINT_LAMBDA27)
    THEN Append(__quint_var2, __QUINT_LAMBDA27)
    ELSE __quint_var2
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA28, <<>>, log_763))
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
timers_kernel_removed(timers_kernel_rule_1174) ==
  timers_kernel_REMOVED = timers_kernel_rule_1174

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
witness_a_fire_is_in_flight_when_its_holder_is_replaced ==
  ~(\E n_1018 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1018]
    IN
    (me)["epoch"] < timers_kernel_store_epoch
      /\ (CASE VariantTag((me)["in_flight"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA32(id__1011) == FALSE
          IN
          __QUINT_LAMBDA32(VariantGetUnsafe("Nothing", (me)["in_flight"]))
        [] VariantTag((me)["in_flight"]) = "Some"
          -> LET (*
            @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
          *)
          __QUINT_LAMBDA35(part_1014) ==
            CASE VariantTag(part_1014["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
                *)
                __QUINT_LAMBDA33(commit_1004) == fired(commit_1004, (FIRST))
                IN
                __QUINT_LAMBDA33(VariantGetUnsafe("Stored", part_1014["entry"]))
              [] VariantTag(part_1014["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
                *)
                __QUINT_LAMBDA34(id__1007) == FALSE
                IN
                __QUINT_LAMBDA34(VariantGetUnsafe("Snap", part_1014["entry"]))
          IN
          __QUINT_LAMBDA35(VariantGetUnsafe("Some", (me)["in_flight"]))))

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
witness_an_unloaded_actor_has_a_due_timer ==
  ~(\E n_975 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_975]
    IN
    ((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
      /\ (CASE VariantTag((me)["next_due"]) = "Some"
          -> LET (*
            @type: ((Int) => Bool);
          *)
          __QUINT_LAMBDA67(due_968) == timers_kernel_now >= due_968
          IN
          __QUINT_LAMBDA67(VariantGetUnsafe("Some", (me)["next_due"]))
        [] VariantTag((me)["next_due"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA68(id__971) == FALSE
          IN
          __QUINT_LAMBDA68(VariantGetUnsafe("Nothing", (me)["next_due"]))))

(*
  @type: ((Str, { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
timers_kernel_stage(timers_kernel_n_1621, timers_kernel_memory_1621, timers_kernel_entry_1621) ==
  LET (*
    @type: (() => { entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int });
  *)
  timers_kernel_part ==
    [epoch |-> timers_kernel_memory_1621["epoch"],
      position |->
        Len((timers_kernel_areas)[timers_kernel_memory_1621["epoch"]]),
      entry |-> timers_kernel_entry_1621]
  IN
  timers_kernel_state'
    := [
      [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![timers_kernel_n_1621] =
                  [
                    timers_kernel_memory_1621 EXCEPT
                      !["in_flight"] = timers_kernel_Some((timers_kernel_part))
                  ]
            ]
      ] EXCEPT
        !["wire"] = timers_kernel_wire \union {(timers_kernel_part)}
    ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_serving(timers_kernel_n_1577) ==
  (timers_kernel_nodes)[timers_kernel_n_1577]["role"] = timers_kernel_Holder
    /\ (timers_kernel_nodes)[timers_kernel_n_1577]["loaded"]
    /\ (timers_kernel_nodes)[timers_kernel_n_1577]["in_flight"]
      = timers_kernel_Nothing

(*
  @type: ((Str) => Bool);
*)
timers_kernel_holds_current_epoch(timers_kernel_n_1552) ==
  (timers_kernel_nodes)[timers_kernel_n_1552]["role"] /= timers_kernel_Follower
    /\ (timers_kernel_nodes)[timers_kernel_n_1552]["epoch"]
      = timers_kernel_store_epoch

(*
  @type: ((Str) => Bool);
*)
timers_kernel_crash(timers_kernel_n_1982) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (timers_kernel_nodes)[timers_kernel_n_1982]["role"]
      /= timers_kernel_Follower
    /\ timers_kernel_state["crashes"] < timers_kernel_MAX_CRASHES
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["nodes"] =
              [
                (timers_kernel_nodes) EXCEPT
                  ![timers_kernel_n_1982] = timers_kernel_NEW_NODE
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
          timers_kernel___1996 \in
            0 .. (1 + timers_kernel_MAX_CRASHES) + timers_kernel_MAX_STEALS |->
            <<>>
        ],
      nodes |->
        [
          timers_kernel___2002 \in timers_kernel_NODES |->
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
timers_kernel_restore(timers_kernel_all_areas_1490) ==
  LET (*
    @type: (() => Set(Int));
  *)
  timers_kernel_snapped ==
    {
      timers_kernel_e_1445 \in DOMAIN timers_kernel_all_areas_1490:
        timers_kernel_starts_with_snap(timers_kernel_all_areas_1490[
          timers_kernel_e_1445
        ])
    }
  IN
  IF timers_kernel_snapped = {}
  THEN <<>>
  ELSE IF timers_kernel_removed("RESTORE-NEWEST")
  THEN LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Int) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA7(timers_kernel_commits_1464, timers_kernel_e_1464) ==
    timers_kernel_commits_1464
      \o timers_kernel_commits_of(timers_kernel_all_areas_1490[
        timers_kernel_e_1464
      ])
  IN
  ApaFoldSet(__QUINT_LAMBDA7, <<>>, (timers_kernel_snapped))
  ELSE LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_newest_area ==
    timers_kernel_all_areas_1490[
      LET (*
        @type: ((Int, Int) => Int);
      *)
      __QUINT_LAMBDA8(timers_kernel_a_1477, timers_kernel_b_1477) ==
        IF timers_kernel_a_1477 > timers_kernel_b_1477
        THEN timers_kernel_a_1477
        ELSE timers_kernel_b_1477
      IN
      ApaFoldSet(__QUINT_LAMBDA8, 0, (timers_kernel_snapped))
    ]
  IN
  timers_kernel_snap_list((timers_kernel_newest_area))
    \o timers_kernel_commits_of((timers_kernel_newest_area))

(*
  @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
*)
after_commit(live_224, commit_224) ==
  CASE VariantTag(commit_224["effect"]) = "Arm"
      -> LET (*
        @type: (({ due: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA51(arm_204) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var7 == live_224
        IN
        LET (*@type: (() => Set(Str)); *) __quint_var8 == DOMAIN __quint_var7 IN
        [
          __quint_var9 \in {arm_204["timer"]} \union __quint_var8 |->
            IF __quint_var9 = arm_204["timer"]
            THEN [due |-> arm_204["due"], retries |-> 0]
            ELSE (__quint_var7)[__quint_var9]
        ]
      IN
      __QUINT_LAMBDA51(VariantGetUnsafe("Arm", commit_224["effect"]))
    [] VariantTag(commit_224["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA52(timer_207) ==
        IF timers_kernel_removed("CANCEL-REMOVES")
        THEN live_224
        ELSE without(live_224, timer_207)
      IN
      __QUINT_LAMBDA52(VariantGetUnsafe("Cancel", commit_224["effect"]))
    [] VariantTag(commit_224["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA53(replace_210) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        kept ==
          IF timers_kernel_removed("REPLACE-CANCELS")
          THEN live_224
          ELSE without(live_224, replace_210["old"])
        IN
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var10 == kept
        IN
        LET (*
          @type: (() => Set(Str));
        *)
        __quint_var11 == DOMAIN __quint_var10
        IN
        [
          __quint_var12 \in {replace_210["timer"]} \union __quint_var11 |->
            IF __quint_var12 = replace_210["timer"]
            THEN [due |-> replace_210["due"], retries |-> 0]
            ELSE (__quint_var10)[__quint_var12]
        ]
      IN
      __QUINT_LAMBDA53(VariantGetUnsafe("Replace", commit_224["effect"]))
    [] VariantTag(commit_224["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA54(fire_213) == without(live_224, fire_213["timer"])
      IN
      __QUINT_LAMBDA54(VariantGetUnsafe("Fire", commit_224["effect"]))
    [] VariantTag(commit_224["effect"]) = "FireRetry"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA56(timer_216) ==
        IF timers_kernel_removed("RETRY-COUNTED")
          \/ ~(timer_216 \in DOMAIN live_224)
        THEN live_224
        ELSE LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var13 == live_224
        IN
        [
          (__quint_var13) EXCEPT
            ![timer_216] =
              LET (*
                @type: (({ due: Int, retries: Int }) => { due: Int, retries: Int });
              *)
              __QUINT_LAMBDA55(each_195) ==
                [ each_195 EXCEPT !["retries"] = each_195["retries"] + 1 ]
              IN
              __QUINT_LAMBDA55((__quint_var13)[timer_216])
        ]
      IN
      __QUINT_LAMBDA56(VariantGetUnsafe("FireRetry", commit_224["effect"]))
    [] VariantTag(commit_224["effect"]) = "GiveUp"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA57(timer_219) == without(live_224, timer_219)
      IN
      __QUINT_LAMBDA57(VariantGetUnsafe("GiveUp", commit_224["effect"]))
    [] VariantTag(commit_224["effect"]) = "Move"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA58(id__222) == live_224
      IN
      __QUINT_LAMBDA58(VariantGetUnsafe("Move", commit_224["effect"]))

(*
  @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }, { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => Bool);
*)
timers_kernel_store_receive(timers_kernel_part_1828, timers_kernel_late_writes_after_1828) ==
  LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_area == (timers_kernel_areas)[timers_kernel_part_1828["epoch"]]
  IN
  (timers_kernel_removed("G-POS")
      \/ timers_kernel_part_1828["position"] = Len((timers_kernel_area)))
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["areas"] =
              [
                (timers_kernel_areas) EXCEPT
                  ![timers_kernel_part_1828["epoch"]] =
                    Append((timers_kernel_area), timers_kernel_part_1828[
                      "entry"
                    ])
              ]
        ] EXCEPT
          !["late_writes"] = timers_kernel_late_writes_after_1828
      ]

(*
  @type: ((Str, Int) => Bool);
*)
timers_kernel_take_the_next_epoch(timers_kernel_n_1677, timers_kernel_steals_after_1677) ==
  LET (*
    @type: (() => Int);
  *)
  timers_kernel_new_epoch ==
    IF timers_kernel_removed("G-BUMP")
    THEN timers_kernel_store_epoch
    ELSE timers_kernel_store_epoch + 1
  IN
  ~(timers_kernel_holds_current_epoch(timers_kernel_n_1677))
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
                  ![timers_kernel_n_1677] =
                    [
                      [
                        (timers_kernel_NEW_NODE) EXCEPT
                          !["role"] = timers_kernel_Recovering
                      ] EXCEPT
                        !["epoch"] = timers_kernel_new_epoch
                    ]
              ]
        ] EXCEPT
          !["steals"] = timers_kernel_steals_after_1677
      ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recheck(timers_kernel_n_1945) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_1945]
  IN
  CASE VariantTag((timers_kernel_me)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA76(timers_kernel___1939) ==
        FALSE /\ timers_kernel_state' := timers_kernel_state
      IN
      __QUINT_LAMBDA76(VariantGetUnsafe("Nothing", (timers_kernel_me)[
        "in_flight"
      ]))
    [] VariantTag((timers_kernel_me)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
      *)
      __QUINT_LAMBDA79(timers_kernel_part_1942) ==
        LET (*
          @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
        *)
        timers_kernel_area ==
          (timers_kernel_areas)[timers_kernel_part_1942["epoch"]]
        IN
        (timers_kernel_removed("G-ACK")
            \/ (timers_kernel_part_1942["position"] < Len((timers_kernel_area))
              /\ (timers_kernel_area)[(timers_kernel_part_1942["position"] + 1)]
                = timers_kernel_part_1942["entry"]))
          /\ (timers_kernel_removed("G-RECHECK")
            \/ (timers_kernel_me)["epoch"] = timers_kernel_store_epoch)
          /\ timers_kernel_state'
            := (CASE VariantTag(timers_kernel_part_1942["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA77(timers_kernel___1928) ==
                  [
                    timers_kernel_state EXCEPT
                      !["nodes"] =
                        [
                          (timers_kernel_nodes) EXCEPT
                            ![timers_kernel_n_1945] =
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
                __QUINT_LAMBDA77(VariantGetUnsafe("Snap", timers_kernel_part_1942[
                  "entry"
                ]))
              [] VariantTag(timers_kernel_part_1942["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA78(timers_kernel_commit_1931) ==
                  [
                    [
                      timers_kernel_state EXCEPT
                        !["nodes"] =
                          [
                            (timers_kernel_nodes) EXCEPT
                              ![timers_kernel_n_1945] =
                                [
                                  [
                                    (timers_kernel_me) EXCEPT
                                      !["view"] =
                                        Append((timers_kernel_me)["view"], timers_kernel_commit_1931)
                                  ] EXCEPT
                                    !["in_flight"] = timers_kernel_Nothing
                                ]
                          ]
                    ] EXCEPT
                      !["answers"] =
                        timers_kernel_answers
                          \union {[asked |-> timers_kernel_commit_1931["effect"],
                            commit |-> timers_kernel_commit_1931]}
                  ]
                IN
                __QUINT_LAMBDA78(VariantGetUnsafe("Stored", timers_kernel_part_1942[
                  "entry"
                ])))
      IN
      __QUINT_LAMBDA79(VariantGetUnsafe("Some", (timers_kernel_me)["in_flight"]))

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
live_timers(log_241) ==
  LET (*
    @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
  *)
  __QUINT_LAMBDA69(live_239, commit_239) == after_commit(live_239, commit_239)
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA69, (SetAsFun({})), log_241)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
every_fire_found_its_timer_live(log_812) ==
  LET (*
    @type: (({ holds: Bool, live: (Str -> { due: Int, retries: Int }) }, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { holds: Bool, live: (Str -> { due: Int, retries: Int }) });
  *)
  __QUINT_LAMBDA72(so_far_808, commit_808) ==
    [live |-> after_commit(so_far_808["live"], commit_808),
      holds |->
        so_far_808["holds"]
          /\ (CASE VariantTag(commit_808["effect"]) = "Fire"
              -> LET (*
                @type: (({ at: Int, timer: Str }) => Bool);
              *)
              __QUINT_LAMBDA70(fire_800) ==
                fire_800["timer"] \in DOMAIN (so_far_808["live"])
              IN
              __QUINT_LAMBDA70(VariantGetUnsafe("Fire", commit_808["effect"]))
            [] OTHER
              -> (LET (*
                @type: ((h) => Bool);
              *)
              __QUINT_LAMBDA71(id__803) == TRUE
              IN
              __QUINT_LAMBDA71({})))]
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA72, [live |-> SetAsFun({}), holds |-> TRUE], log_812)[
    "holds"
  ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_acquire_lost_actor(timers_kernel_n_1695) ==
  ~(\E timers_kernel_other_1686 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_1686))
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_1695, timers_kernel_state[
      "steals"
    ])

(*
  @type: ((Str) => Bool);
*)
timers_kernel_steal(timers_kernel_n_1722) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (\E timers_kernel_other_1707 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_1707))
    /\ timers_kernel_state["steals"] < timers_kernel_MAX_STEALS
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_1722, (timers_kernel_state[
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
      __QUINT_LAMBDA9(commit_1073) ==
        commit_1073["effect"] = timers_kernel_Cancel((FIRST))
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
no_fire_before_its_due_time ==
  LET (*
    @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
  *)
  __QUINT_LAMBDA31(holds_903, commit_903) ==
    holds_903
      /\ (CASE VariantTag(commit_903["effect"]) = "Fire"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA29(fire_897) ==
            fire_897["at"] >= due_of(fire_897["timer"])
          IN
          __QUINT_LAMBDA29(VariantGetUnsafe("Fire", commit_903["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((g) => Bool);
          *)
          __QUINT_LAMBDA30(id__900) == TRUE
          IN
          __QUINT_LAMBDA30({})))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA31, TRUE, (timers_kernel_restored))

(*
  @type: (() => Bool);
*)
witness_a_second_fire_is_written_and_stays_hidden ==
  ~(\E old_epoch_1056 \in DOMAIN timers_kernel_areas:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA38(__quint_var3, __QUINT_LAMBDA37) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA36(commit_1034) == fired(commit_1034, (FIRST))
        IN
        __QUINT_LAMBDA36(__QUINT_LAMBDA37)
        THEN Append(__quint_var3, __QUINT_LAMBDA37)
        ELSE __quint_var3
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA38, <<>>, (timers_kernel_commits_of((timers_kernel_areas)[
        old_epoch_1056
      ]))))
        > 0
      /\ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA41(__quint_var4, __QUINT_LAMBDA40) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA39(commit_1050) ==
          fired(commit_1050, (FIRST)) /\ commit_1050["epoch"] > old_epoch_1056
        IN
        __QUINT_LAMBDA39(__QUINT_LAMBDA40)
        THEN Append(__quint_var4, __QUINT_LAMBDA40)
        ELSE __quint_var4
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA41, <<>>, (timers_kernel_restored)))
        > 0)

(*
  @type: (() => Bool);
*)
witness_a_replace_races_a_fire ==
  ~(Len(LET (*
      @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
    *)
    __QUINT_LAMBDA44(__quint_var5, __QUINT_LAMBDA43) ==
      IF LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
      *)
      __QUINT_LAMBDA42(commit_1087) == stopped_by_client(commit_1087, (FIRST))
      IN
      __QUINT_LAMBDA42(__QUINT_LAMBDA43)
      THEN Append(__quint_var5, __QUINT_LAMBDA43)
      ELSE __quint_var5
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA44, <<>>, (timers_kernel_restored)))
      > 0
    /\ (\E part_1108 \in timers_kernel_wire:
      CASE VariantTag(part_1108["entry"]) = "Stored"
          -> LET (*
            @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
          *)
          __QUINT_LAMBDA45(commit_1103) == fired(commit_1103, (FIRST))
          IN
          __QUINT_LAMBDA45(VariantGetUnsafe("Stored", part_1108["entry"]))
        [] VariantTag(part_1108["entry"]) = "Snap"
          -> LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
          *)
          __QUINT_LAMBDA46(id__1106) == FALSE
          IN
          __QUINT_LAMBDA46(VariantGetUnsafe("Snap", part_1108["entry"]))))

(*
  @type: (() => Bool);
*)
witness_a_give_up_follows_a_takeover ==
  ~(gave_up((timers_kernel_restored), (SECOND))
    /\ LET (*
      @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA50(found_1151, commit_1151) ==
      found_1151
        \/ (commit_1151["effect"] = timers_kernel_FireRetry((SECOND))
          /\ Len(LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
          *)
          __QUINT_LAMBDA49(__quint_var6, __QUINT_LAMBDA48) ==
            IF LET (*
              @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
            *)
            __QUINT_LAMBDA47(other_1144) ==
              other_1144["effect"] = timers_kernel_GiveUp((SECOND))
                /\ other_1144["epoch"] > commit_1151["epoch"]
            IN
            __QUINT_LAMBDA47(__QUINT_LAMBDA48)
            THEN Append(__quint_var6, __QUINT_LAMBDA48)
            ELSE __quint_var6
          IN
          ApaFoldSeqLeft(__QUINT_LAMBDA49, <<>>, (timers_kernel_restored)))
            > 0)
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA50, FALSE, (timers_kernel_restored)))

(*
  @type: ((Str) => Bool);
*)
wake_for_due_timer(n_605) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_605]
  IN
  (me)["role"] = timers_kernel_Holder
    /\ ~((me)["loaded"])
    /\ (CASE VariantTag((me)["next_due"]) = "Some"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA59(due_580) == timers_kernel_now >= due_580
        IN
        __QUINT_LAMBDA59(VariantGetUnsafe("Some", (me)["next_due"]))
      [] VariantTag((me)["next_due"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA60(id__583) == FALSE
        IN
        __QUINT_LAMBDA60(VariantGetUnsafe("Nothing", (me)["next_due"])))
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_605] =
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
  \A timer_859 \in TIMERS:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA63(__quint_var14, __QUINT_LAMBDA62) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA61(commit_843) == stopped_by_client(commit_843, timer_859)
        IN
        __QUINT_LAMBDA61(__QUINT_LAMBDA62)
        THEN Append(__quint_var14, __QUINT_LAMBDA62)
        ELSE __quint_var14
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA63, <<>>, (timers_kernel_restored)))
        = 0
      \/ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA66(__quint_var15, __QUINT_LAMBDA65) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA64(commit_853) == fired(commit_853, timer_859)
        IN
        __QUINT_LAMBDA64(__QUINT_LAMBDA65)
        THEN Append(__quint_var15, __QUINT_LAMBDA65)
        ELSE __quint_var15
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA66, <<>>, (timers_kernel_restored)))
        = 0

(*
  @type: (() => Bool);
*)
a_give_up_is_recorded_after_every_retry ==
  \A timer_925 \in TIMERS:
    retries_of((timers_kernel_restored), timer_925) <= FIRE_RETRIES
      /\ (~(gave_up((timers_kernel_restored), timer_925))
        \/ retries_of((timers_kernel_restored), timer_925) = FIRE_RETRIES)

(*
  @type: ((Str, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), key: Str }) => Bool);
*)
request(n_395, move_395) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_395]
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
    /\ Len((timers_kernel_with_key((memory)["view"], move_395["key"]))) = 0
    /\ allowed((live_timers((memory)["view"])), move_395["effect"])
    /\ timers_kernel_stage(n_395, (memory), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> move_395["key"],
      effect |-> move_395["effect"]])))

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
    /\ (\A timer_831 \in TIMERS:
      Cardinality({
        answer_826 \in timers_kernel_answers:
          fired(answer_826["commit"], timer_831)
      })
        <= 1)

(*
  @type: ((Str) => Bool);
*)
unload(n_553) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_553]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  timers_kernel_serving(n_553)
    /\ live /= SetAsFun({})
    /\ (\A timer_525 \in DOMAIN live:
      (live)[timer_525]["due"] > timers_kernel_now)
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_553] =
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
start_fire(n_496, timer_496) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_496]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  LET (*@type: (() => Bool); *) is_live == timer_496 \in DOMAIN live IN
  LET (*
    @type: (() => Bool);
  *)
  is_due == is_live /\ timers_kernel_now >= (live)[timer_496]["due"]
  IN
  LET (*
    @type: (() => Bool);
  *)
  retries_left ==
    (is_live /\ (live)[timer_496]["retries"] < FIRE_RETRIES)
      /\ ~(timers_kernel_removed("RETRIES-FIRST"))
  IN
  timers_kernel_serving(n_496)
    /\ (timers_kernel_removed("G-LIVE") \/ is_live)
    /\ ((timers_kernel_removed("G-DUE") \/ ~is_live) \/ is_due)
    /\ ((~(timers_kernel_removed("GIVE-UP")) \/ retries_left)
      \/ ~(handler_always_fails(timer_496)))
    /\ timers_kernel_stage(n_496, (me), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> timers_kernel_NO_KEY,
      effect |->
        IF ~(handler_always_fails(timer_496))
        THEN timers_kernel_Fire([timer |-> timer_496, at |-> timers_kernel_now])
        ELSE IF retries_left
        THEN timers_kernel_FireRetry(timer_496)
        ELSE timers_kernel_GiveUp(timer_496)])))

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recover(timers_kernel_n_1786) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry(Str) | GiveUp(Str) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_1786]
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
                ![timers_kernel_n_1786] =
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
    ELSE timers_kernel_stage(timers_kernel_n_1786, [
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
