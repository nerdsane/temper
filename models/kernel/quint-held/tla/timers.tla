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

(*
  @type: (() => Str);
*)
THIRD == "third"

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
without(live_128, timer_128) ==
  [ each_126 \in DOMAIN live_128 \ {timer_128} |-> live_128[each_126] ]

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Bool);
*)
timers_kernel_starts_with_snap(timers_kernel_area_1707) ==
  Len(timers_kernel_area_1707) > 0
    /\ (CASE VariantTag(timers_kernel_area_1707[(0 + 1)]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA0(timers_kernel___1701) == TRUE
        IN
        __QUINT_LAMBDA0(VariantGetUnsafe("Snap", timers_kernel_area_1707[
          (0 + 1)
        ]))
      [] VariantTag(timers_kernel_area_1707[(0 + 1)]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA1(timers_kernel___1704) == FALSE
        IN
        __QUINT_LAMBDA1(VariantGetUnsafe("Stored", timers_kernel_area_1707[
          (0 + 1)
        ])))

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_commits_of(timers_kernel_area_1684) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA4(timers_kernel_commits_1682, timers_kernel_entry_1682) ==
    CASE VariantTag(timers_kernel_entry_1682) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA2(timers_kernel_commit_1677) ==
          Append(timers_kernel_commits_1682, timers_kernel_commit_1677)
        IN
        __QUINT_LAMBDA2(VariantGetUnsafe("Stored", timers_kernel_entry_1682))
      [] VariantTag(timers_kernel_entry_1682) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA3(timers_kernel___1680) == timers_kernel_commits_1682
        IN
        __QUINT_LAMBDA3(VariantGetUnsafe("Snap", timers_kernel_entry_1682))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA4, <<>>, timers_kernel_area_1684)

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_snap_list(timers_kernel_area_1726) ==
  CASE VariantTag(timers_kernel_area_1726[(0 + 1)]) = "Snap"
      -> LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA5(timers_kernel_list_1721) == timers_kernel_list_1721
      IN
      __QUINT_LAMBDA5(VariantGetUnsafe("Snap", timers_kernel_area_1726[(0 + 1)]))
    [] VariantTag(timers_kernel_area_1726[(0 + 1)]) = "Stored"
      -> LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA6(timers_kernel___1724) == <<>>
      IN
      __QUINT_LAMBDA6(VariantGetUnsafe("Stored", timers_kernel_area_1726[
        (0 + 1)
      ]))

VARIABLE
  (*
    @type: { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) };
  *)
  timers_kernel_state

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Cancel(timers_kernel___CancelParam_1537) ==
  Variant("Cancel", timers_kernel___CancelParam_1537)

(*
  @type: (((Str -> { due: Int, retries: Int }), Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str })) => Bool);
*)
allowed(live_292, effect_292) ==
  CASE VariantTag(effect_292) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA18(timer_284) == timer_284 \in DOMAIN live_292
      IN
      __QUINT_LAMBDA18(VariantGetUnsafe("Cancel", effect_292))
    [] VariantTag(effect_292) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA19(replace_287) == replace_287["old"] \in DOMAIN live_292
      IN
      __QUINT_LAMBDA19(VariantGetUnsafe("Replace", effect_292))
    [] OTHER
      -> (LET (*@type: ((c) => Bool); *) __QUINT_LAMBDA20(id__290) == TRUE IN
      __QUINT_LAMBDA20({}))

(*
  @type: (() => Nothing({ tag: Str }) | Some(d));
*)
timers_kernel_Nothing == Variant("Nothing", [tag |-> "UNIT"])

(*
  @type: ((e) => Nothing({ tag: Str }) | Some(e));
*)
timers_kernel_Some(timers_kernel___SomeParam_1478) ==
  Variant("Some", timers_kernel___SomeParam_1478)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
fired(commit_722, timer_722) ==
  CASE VariantTag(commit_722["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA24(fire_717) == fire_717["timer"] = timer_722
      IN
      __QUINT_LAMBDA24(VariantGetUnsafe("Fire", commit_722["effect"]))
    [] OTHER
      -> (LET (*@type: ((g) => Bool); *) __QUINT_LAMBDA25(id__720) == FALSE IN
      __QUINT_LAMBDA25({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
stopped_by_client(commit_751, timer_751) ==
  CASE VariantTag(commit_751["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA26(cancelled_743) == cancelled_743 = timer_751
      IN
      __QUINT_LAMBDA26(VariantGetUnsafe("Cancel", commit_751["effect"]))
    [] VariantTag(commit_751["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA27(replace_746) == replace_746["old"] = timer_751
      IN
      __QUINT_LAMBDA27(VariantGetUnsafe("Replace", commit_751["effect"]))
    [] OTHER
      -> (LET (*@type: ((h) => Bool); *) __QUINT_LAMBDA28(id__749) == FALSE IN
      __QUINT_LAMBDA28({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
is_retry_of(commit_774, timer_774) ==
  CASE VariantTag(commit_774["effect"]) = "FireRetry"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA29(retry_769) == retry_769["timer"] = timer_774
      IN
      __QUINT_LAMBDA29(VariantGetUnsafe("FireRetry", commit_774["effect"]))
    [] OTHER
      -> (LET (*@type: ((i) => Bool); *) __QUINT_LAMBDA30(id__772) == FALSE IN
      __QUINT_LAMBDA30({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
is_give_up_of(commit_797, timer_797) ==
  CASE VariantTag(commit_797["effect"]) = "GiveUp"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA31(give_up_792) == give_up_792["timer"] = timer_797
      IN
      __QUINT_LAMBDA31(VariantGetUnsafe("GiveUp", commit_797["effect"]))
    [] OTHER
      -> (LET (*@type: ((j) => Bool); *) __QUINT_LAMBDA32(id__795) == FALSE IN
      __QUINT_LAMBDA32({}))

(*
  @type: (({ due: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Arm(timers_kernel___ArmParam_1531) ==
  Variant("Arm", timers_kernel___ArmParam_1531)

(*
  @type: (({ due: Int, old: Str, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Replace(timers_kernel___ReplaceParam_1543) ==
  Variant("Replace", timers_kernel___ReplaceParam_1543)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Holder == Variant("Holder", [tag |-> "UNIT"])

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_with_key(timers_kernel_log_1829, timers_kernel_key_1829) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA88(__quint_var16, __QUINT_LAMBDA87) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA86(timers_kernel_commit_1827) ==
      timers_kernel_commit_1827["key"] = timers_kernel_key_1829
    IN
    __QUINT_LAMBDA86(__QUINT_LAMBDA87)
    THEN Append(__quint_var16, __QUINT_LAMBDA87)
    ELSE __quint_var16
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA88, <<>>, timers_kernel_log_1829)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_Stored(timers_kernel___StoredParam_1585) ==
  Variant("Stored", timers_kernel___StoredParam_1585)

(*
  @type: (() => Str);
*)
timers_kernel_NO_KEY == ""

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Fire(timers_kernel___FireParam_1549) ==
  Variant("Fire", timers_kernel___FireParam_1549)

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_FireRetry(timers_kernel___FireRetryParam_1555) ==
  Variant("FireRetry", timers_kernel___FireRetryParam_1555)

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_GiveUp(timers_kernel___GiveUpParam_1561) ==
  Variant("GiveUp", timers_kernel___GiveUpParam_1561)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Follower == Variant("Follower", [tag |-> "UNIT"])

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Recovering == Variant("Recovering", [tag |-> "UNIT"])

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_Snap(timers_kernel___SnapParam_1579) ==
  Variant("Snap", timers_kernel___SnapParam_1579)

(*
  @type: (() => Set(Str));
*)
TIMERS == { (FIRST), (SECOND), (THIRD) }

(*
  @type: ((Str) => Bool);
*)
handler_always_fails(timer_42) == timer_42 = SECOND

(*
  @type: ((Str) => Int);
*)
due_of(timer_53) == IF timer_53 = FIRST THEN 1 ELSE 2

(*
  @type: (() => Str);
*)
timers_kernel_REMOVED == RULE_REMOVED

(*
  @type: (() => (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))));
*)
timers_kernel_areas == timers_kernel_state["areas"]

(*
  @type: (() => Int);
*)
timers_kernel_now == timers_kernel_state["now"]

(*
  @type: (((Str -> { due: Int, retries: Int })) => Nothing({ tag: Str }) | Some(Int));
*)
earliest_due(live_337) ==
  LET (*
    @type: ((Nothing({ tag: Str }) | Some(Int), Str) => Nothing({ tag: Str }) | Some(Int));
  *)
  __QUINT_LAMBDA23(earliest_335, timer_335) ==
    CASE VariantTag(earliest_335) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA21(id__330) ==
          timers_kernel_Some(live_337[timer_335]["due"])
        IN
        __QUINT_LAMBDA21(VariantGetUnsafe("Nothing", earliest_335))
      [] VariantTag(earliest_335) = "Some"
        -> LET (*
          @type: ((Int) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA22(due_333) ==
          IF live_337[timer_335]["due"] < due_333
          THEN timers_kernel_Some(live_337[timer_335]["due"])
          ELSE earliest_335
        IN
        __QUINT_LAMBDA22(VariantGetUnsafe("Some", earliest_335))
  IN
  ApaFoldSet(__QUINT_LAMBDA23, (timers_kernel_Nothing), (DOMAIN live_337))

(*
  @type: (() => Int);
*)
timers_kernel_MAX_TIME == TIME_LIMIT

(*
  @type: (() => Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }));
*)
timers_kernel_wire == timers_kernel_state["wire"]

(*
  @type: (() => (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }));
*)
timers_kernel_nodes == timers_kernel_state["nodes"]

(*
  @type: (() => Int);
*)
timers_kernel_store_epoch == timers_kernel_state["store_epoch"]

(*
  @type: (() => { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
*)
timers_kernel_late_writes == timers_kernel_state["late_writes"]

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Int);
*)
retries_of(log_813, timer_813) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA68(__quint_var11, __QUINT_LAMBDA67) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA66(commit_810) == is_retry_of(commit_810, timer_813)
    IN
    __QUINT_LAMBDA66(__QUINT_LAMBDA67)
    THEN Append(__quint_var11, __QUINT_LAMBDA67)
    ELSE __quint_var11
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA68, <<>>, log_813))

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Bool);
*)
gave_up(log_831, timer_831) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA71(__quint_var12, __QUINT_LAMBDA70) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA69(commit_826) == is_give_up_of(commit_826, timer_831)
    IN
    __QUINT_LAMBDA69(__QUINT_LAMBDA70)
    THEN Append(__quint_var12, __QUINT_LAMBDA70)
    ELSE __quint_var12
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA71, <<>>, log_831))
    > 0

(*
  @type: (() => Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }));
*)
timers_kernel_answers == timers_kernel_state["answers"]

(*
  @type: (() => Set(Str));
*)
timers_kernel_NODES == NODE_NAMES

(*
  @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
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
timers_kernel_removed(timers_kernel_rule_1467) ==
  timers_kernel_REMOVED = timers_kernel_rule_1467

(*
  @type: (() => Bool);
*)
tick ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ timers_kernel_state'
      := [ timers_kernel_state EXCEPT !["now"] = timers_kernel_now + 1 ]

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
*)
delivered_early(commit_877) ==
  CASE VariantTag(commit_877["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA33(fire_866) == fire_866["at"] < due_of(fire_866["timer"])
      IN
      __QUINT_LAMBDA33(VariantGetUnsafe("Fire", commit_877["effect"]))
    [] VariantTag(commit_877["effect"]) = "FireRetry"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA34(retry_869) ==
        retry_869["at"] < due_of(retry_869["timer"])
      IN
      __QUINT_LAMBDA34(VariantGetUnsafe("FireRetry", commit_877["effect"]))
    [] VariantTag(commit_877["effect"]) = "GiveUp"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA35(give_up_872) ==
        give_up_872["at"] < due_of(give_up_872["timer"])
      IN
      __QUINT_LAMBDA35(VariantGetUnsafe("GiveUp", commit_877["effect"]))
    [] OTHER
      -> (LET (*@type: ((k) => Bool); *) __QUINT_LAMBDA36(id__875) == FALSE IN
      __QUINT_LAMBDA36({}))

(*
  @type: (() => Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), key: Str }));
*)
CLIENT_MOVES ==
  { [key |-> "arm",
      effect |-> timers_kernel_Arm([timer |-> FIRST, due |-> due_of((FIRST))])],
    [key |-> "cancel", effect |-> timers_kernel_Cancel((FIRST))],
    [key |-> "replace",
      effect |->
        timers_kernel_Replace([old |-> FIRST,
          timer |-> SECOND,
          due |-> due_of((SECOND))])],
    [key |-> "arm-third",
      effect |-> timers_kernel_Arm([timer |-> THIRD, due |-> due_of((THIRD))])] }

(*
  @type: (() => Bool);
*)
witness_an_unloaded_actor_has_a_due_timer ==
  ~(\E n_1190 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1190]
    IN
    ((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
      /\ (CASE VariantTag((me)["next_due"]) = "Some"
          -> LET (*
            @type: ((Int) => Bool);
          *)
          __QUINT_LAMBDA39(due_1183) == timers_kernel_now >= due_1183
          IN
          __QUINT_LAMBDA39(VariantGetUnsafe("Some", (me)["next_due"]))
        [] VariantTag((me)["next_due"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA40(id__1186) == FALSE
          IN
          __QUINT_LAMBDA40(VariantGetUnsafe("Nothing", (me)["next_due"]))))

(*
  @type: (() => Bool);
*)
witness_a_fire_is_in_flight_when_its_holder_is_replaced ==
  ~(\E n_1233 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1233]
    IN
    (me)["epoch"] < timers_kernel_store_epoch
      /\ (CASE VariantTag((me)["in_flight"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA41(id__1226) == FALSE
          IN
          __QUINT_LAMBDA41(VariantGetUnsafe("Nothing", (me)["in_flight"]))
        [] VariantTag((me)["in_flight"]) = "Some"
          -> LET (*
            @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
          *)
          __QUINT_LAMBDA44(part_1229) ==
            CASE VariantTag(part_1229["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
                *)
                __QUINT_LAMBDA42(commit_1219) == fired(commit_1219, (FIRST))
                IN
                __QUINT_LAMBDA42(VariantGetUnsafe("Stored", part_1229["entry"]))
              [] VariantTag(part_1229["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
                *)
                __QUINT_LAMBDA43(id__1222) == FALSE
                IN
                __QUINT_LAMBDA43(VariantGetUnsafe("Snap", part_1229["entry"]))
          IN
          __QUINT_LAMBDA44(VariantGetUnsafe("Some", (me)["in_flight"]))))

(*
  @type: ((Str, { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
timers_kernel_stage(timers_kernel_n_1918, timers_kernel_memory_1918, timers_kernel_entry_1918) ==
  LET (*
    @type: (() => { entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int });
  *)
  timers_kernel_part ==
    [epoch |-> timers_kernel_memory_1918["epoch"],
      position |->
        Len((timers_kernel_areas)[timers_kernel_memory_1918["epoch"]]),
      entry |-> timers_kernel_entry_1918]
  IN
  timers_kernel_state'
    := [
      [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![timers_kernel_n_1918] =
                  [
                    timers_kernel_memory_1918 EXCEPT
                      !["in_flight"] = timers_kernel_Some((timers_kernel_part))
                  ]
            ]
      ] EXCEPT
        !["wire"] = timers_kernel_wire \union {(timers_kernel_part)}
    ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_serving(timers_kernel_n_1874) ==
  (timers_kernel_nodes)[timers_kernel_n_1874]["role"] = timers_kernel_Holder
    /\ (timers_kernel_nodes)[timers_kernel_n_1874]["loaded"]
    /\ (timers_kernel_nodes)[timers_kernel_n_1874]["in_flight"]
      = timers_kernel_Nothing

(*
  @type: ((Str) => Bool);
*)
timers_kernel_holds_current_epoch(timers_kernel_n_1849) ==
  (timers_kernel_nodes)[timers_kernel_n_1849]["role"] /= timers_kernel_Follower
    /\ (timers_kernel_nodes)[timers_kernel_n_1849]["epoch"]
      = timers_kernel_store_epoch

(*
  @type: ((Str) => Bool);
*)
timers_kernel_crash(timers_kernel_n_2288) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (timers_kernel_nodes)[timers_kernel_n_2288]["role"]
      /= timers_kernel_Follower
    /\ timers_kernel_state["crashes"] < timers_kernel_MAX_CRASHES
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["nodes"] =
              [
                (timers_kernel_nodes) EXCEPT
                  ![timers_kernel_n_2288] = timers_kernel_NEW_NODE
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
          timers_kernel___2302 \in
            0 .. (1 + timers_kernel_MAX_CRASHES) + timers_kernel_MAX_STEALS |->
            <<>>
        ],
      nodes |->
        [
          timers_kernel___2308 \in timers_kernel_NODES |->
            timers_kernel_NEW_NODE
        ],
      wire |-> {},
      now |-> 0,
      answers |-> {},
      late_writes |-> [after_replacement |-> {}, after_takeover |-> {}],
      crashes |-> 0,
      steals |-> 0]

(*
  @type: (((Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_restore(timers_kernel_all_areas_1787) ==
  LET (*
    @type: (() => Set(Int));
  *)
  timers_kernel_snapped ==
    {
      timers_kernel_e_1742 \in DOMAIN timers_kernel_all_areas_1787:
        timers_kernel_starts_with_snap(timers_kernel_all_areas_1787[
          timers_kernel_e_1742
        ])
    }
  IN
  IF timers_kernel_snapped = {}
  THEN <<>>
  ELSE IF timers_kernel_removed("RESTORE-NEWEST")
  THEN LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Int) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA7(timers_kernel_commits_1761, timers_kernel_e_1761) ==
    timers_kernel_commits_1761
      \o timers_kernel_commits_of(timers_kernel_all_areas_1787[
        timers_kernel_e_1761
      ])
  IN
  ApaFoldSet(__QUINT_LAMBDA7, <<>>, (timers_kernel_snapped))
  ELSE LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_newest_area ==
    timers_kernel_all_areas_1787[
      LET (*
        @type: ((Int, Int) => Int);
      *)
      __QUINT_LAMBDA8(timers_kernel_a_1774, timers_kernel_b_1774) ==
        IF timers_kernel_a_1774 > timers_kernel_b_1774
        THEN timers_kernel_a_1774
        ELSE timers_kernel_b_1774
      IN
      ApaFoldSet(__QUINT_LAMBDA8, 0, (timers_kernel_snapped))
    ]
  IN
  timers_kernel_snap_list((timers_kernel_newest_area))
    \o timers_kernel_commits_of((timers_kernel_newest_area))

(*
  @type: (() => Bool);
*)
no_delivery_before_its_due_time ==
  \A part_1056 \in timers_kernel_wire:
    CASE VariantTag(part_1056["entry"]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA37(commit_1051) == ~(delivered_early(commit_1051))
        IN
        __QUINT_LAMBDA37(VariantGetUnsafe("Stored", part_1056["entry"]))
      [] VariantTag(part_1056["entry"]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA38(id__1054) == TRUE
        IN
        __QUINT_LAMBDA38(VariantGetUnsafe("Snap", part_1056["entry"]))

(*
  @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
*)
after_commit(live_244, commit_244) ==
  CASE VariantTag(commit_244["effect"]) = "Arm"
      -> LET (*
        @type: (({ due: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA56(arm_224) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var4 == live_244
        IN
        LET (*@type: (() => Set(Str)); *) __quint_var5 == DOMAIN __quint_var4 IN
        [
          __quint_var6 \in {arm_224["timer"]} \union __quint_var5 |->
            IF __quint_var6 = arm_224["timer"]
            THEN [due |-> arm_224["due"], retries |-> 0]
            ELSE (__quint_var4)[__quint_var6]
        ]
      IN
      __QUINT_LAMBDA56(VariantGetUnsafe("Arm", commit_244["effect"]))
    [] VariantTag(commit_244["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA57(timer_227) ==
        IF timers_kernel_removed("CANCEL-REMOVES")
        THEN live_244
        ELSE without(live_244, timer_227)
      IN
      __QUINT_LAMBDA57(VariantGetUnsafe("Cancel", commit_244["effect"]))
    [] VariantTag(commit_244["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA58(replace_230) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        kept ==
          IF timers_kernel_removed("REPLACE-CANCELS")
          THEN live_244
          ELSE without(live_244, replace_230["old"])
        IN
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var7 == kept
        IN
        LET (*@type: (() => Set(Str)); *) __quint_var8 == DOMAIN __quint_var7 IN
        [
          __quint_var9 \in {replace_230["timer"]} \union __quint_var8 |->
            IF __quint_var9 = replace_230["timer"]
            THEN [due |-> replace_230["due"], retries |-> 0]
            ELSE (__quint_var7)[__quint_var9]
        ]
      IN
      __QUINT_LAMBDA58(VariantGetUnsafe("Replace", commit_244["effect"]))
    [] VariantTag(commit_244["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA59(fire_233) == without(live_244, fire_233["timer"])
      IN
      __QUINT_LAMBDA59(VariantGetUnsafe("Fire", commit_244["effect"]))
    [] VariantTag(commit_244["effect"]) = "FireRetry"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA61(retry_236) ==
        IF timers_kernel_removed("RETRY-COUNTED")
          \/ ~(retry_236["timer"] \in DOMAIN live_244)
        THEN live_244
        ELSE LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var10 == live_244
        IN
        [
          (__quint_var10) EXCEPT
            ![retry_236["timer"]] =
              LET (*
                @type: (({ due: Int, retries: Int }) => { due: Int, retries: Int });
              *)
              __QUINT_LAMBDA60(each_213) ==
                [ each_213 EXCEPT !["retries"] = each_213["retries"] + 1 ]
              IN
              __QUINT_LAMBDA60((__quint_var10)[retry_236["timer"]])
        ]
      IN
      __QUINT_LAMBDA61(VariantGetUnsafe("FireRetry", commit_244["effect"]))
    [] VariantTag(commit_244["effect"]) = "GiveUp"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA62(give_up_239) == without(live_244, give_up_239["timer"])
      IN
      __QUINT_LAMBDA62(VariantGetUnsafe("GiveUp", commit_244["effect"]))
    [] VariantTag(commit_244["effect"]) = "Move"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA63(id__242) == live_244
      IN
      __QUINT_LAMBDA63(VariantGetUnsafe("Move", commit_244["effect"]))

(*
  @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }, { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => Bool);
*)
timers_kernel_store_receive(timers_kernel_part_2125, timers_kernel_late_writes_after_2125) ==
  LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_area == (timers_kernel_areas)[timers_kernel_part_2125["epoch"]]
  IN
  (timers_kernel_removed("G-POS")
      \/ timers_kernel_part_2125["position"] = Len((timers_kernel_area)))
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["areas"] =
              [
                (timers_kernel_areas) EXCEPT
                  ![timers_kernel_part_2125["epoch"]] =
                    Append((timers_kernel_area), timers_kernel_part_2125[
                      "entry"
                    ])
              ]
        ] EXCEPT
          !["late_writes"] = timers_kernel_late_writes_after_2125
      ]

(*
  @type: ((Str, Int) => Bool);
*)
timers_kernel_take_the_next_epoch(timers_kernel_n_1974, timers_kernel_steals_after_1974) ==
  LET (*
    @type: (() => Int);
  *)
  timers_kernel_new_epoch ==
    IF timers_kernel_removed("G-BUMP")
    THEN timers_kernel_store_epoch
    ELSE timers_kernel_store_epoch + 1
  IN
  ~(timers_kernel_holds_current_epoch(timers_kernel_n_1974))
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
                  ![timers_kernel_n_1974] =
                    [
                      [
                        (timers_kernel_NEW_NODE) EXCEPT
                          !["role"] = timers_kernel_Recovering
                      ] EXCEPT
                        !["epoch"] = timers_kernel_new_epoch
                    ]
              ]
        ] EXCEPT
          !["steals"] = timers_kernel_steals_after_1974
      ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recheck(timers_kernel_n_2251) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_2251]
  IN
  CASE VariantTag((timers_kernel_me)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA93(timers_kernel___2245) ==
        FALSE /\ timers_kernel_state' := timers_kernel_state
      IN
      __QUINT_LAMBDA93(VariantGetUnsafe("Nothing", (timers_kernel_me)[
        "in_flight"
      ]))
    [] VariantTag((timers_kernel_me)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
      *)
      __QUINT_LAMBDA96(timers_kernel_part_2248) ==
        LET (*
          @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
        *)
        timers_kernel_area ==
          (timers_kernel_areas)[timers_kernel_part_2248["epoch"]]
        IN
        (timers_kernel_removed("G-ACK")
            \/ (timers_kernel_part_2248["position"] < Len((timers_kernel_area))
              /\ (timers_kernel_area)[(timers_kernel_part_2248["position"] + 1)]
                = timers_kernel_part_2248["entry"]))
          /\ ((timers_kernel_removed("G-RECHECK")
              \/ (timers_kernel_me)["epoch"] = timers_kernel_store_epoch)
            \/ (timers_kernel_removed("G-RECHECK-PAST-3")
              /\ (timers_kernel_me)["epoch"] >= 3))
          /\ timers_kernel_state'
            := (CASE VariantTag(timers_kernel_part_2248["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA94(timers_kernel___2234) ==
                  [
                    timers_kernel_state EXCEPT
                      !["nodes"] =
                        [
                          (timers_kernel_nodes) EXCEPT
                            ![timers_kernel_n_2251] =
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
                __QUINT_LAMBDA94(VariantGetUnsafe("Snap", timers_kernel_part_2248[
                  "entry"
                ]))
              [] VariantTag(timers_kernel_part_2248["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA95(timers_kernel_commit_2237) ==
                  [
                    [
                      timers_kernel_state EXCEPT
                        !["nodes"] =
                          [
                            (timers_kernel_nodes) EXCEPT
                              ![timers_kernel_n_2251] =
                                [
                                  [
                                    (timers_kernel_me) EXCEPT
                                      !["view"] =
                                        Append((timers_kernel_me)["view"], timers_kernel_commit_2237)
                                  ] EXCEPT
                                    !["in_flight"] = timers_kernel_Nothing
                                ]
                          ]
                    ] EXCEPT
                      !["answers"] =
                        timers_kernel_answers
                          \union {[asked |-> timers_kernel_commit_2237["effect"],
                            commit |-> timers_kernel_commit_2237]}
                  ]
                IN
                __QUINT_LAMBDA95(VariantGetUnsafe("Stored", timers_kernel_part_2248[
                  "entry"
                ])))
      IN
      __QUINT_LAMBDA96(VariantGetUnsafe("Some", (timers_kernel_me)["in_flight"]))

(*
  @type: (() => Bool);
*)
q_init == timers_kernel_init

(*
  @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_restored == timers_kernel_restore((timers_kernel_areas))

(*
  @type: (() => Bool);
*)
a_part_lands ==
  \E part \in timers_kernel_wire:
    timers_kernel_store_receive(part, (timers_kernel_late_writes))

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => (Str -> { due: Int, retries: Int }));
*)
live_timers(log_261) ==
  LET (*
    @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
  *)
  __QUINT_LAMBDA82(live_259, commit_259) == after_commit(live_259, commit_259)
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA82, (SetAsFun({})), log_261)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
every_fire_found_its_timer_live(log_926) ==
  LET (*
    @type: (({ holds: Bool, live: (Str -> { due: Int, retries: Int }) }, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { holds: Bool, live: (Str -> { due: Int, retries: Int }) });
  *)
  __QUINT_LAMBDA85(so_far_922, commit_922) ==
    [live |-> after_commit(so_far_922["live"], commit_922),
      holds |->
        so_far_922["holds"]
          /\ (CASE VariantTag(commit_922["effect"]) = "Fire"
              -> LET (*
                @type: (({ at: Int, timer: Str }) => Bool);
              *)
              __QUINT_LAMBDA83(fire_914) ==
                fire_914["timer"] \in DOMAIN (so_far_922["live"])
              IN
              __QUINT_LAMBDA83(VariantGetUnsafe("Fire", commit_922["effect"]))
            [] OTHER
              -> (LET (*
                @type: ((l) => Bool);
              *)
              __QUINT_LAMBDA84(id__917) == TRUE
              IN
              __QUINT_LAMBDA84({})))]
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA85, [live |-> SetAsFun({}), holds |-> TRUE], log_926)[
    "holds"
  ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_acquire_lost_actor(timers_kernel_n_1992) ==
  ~(\E timers_kernel_other_1983 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_1983))
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_1992, timers_kernel_state[
      "steals"
    ])

(*
  @type: ((Str) => Bool);
*)
timers_kernel_steal(timers_kernel_n_2019) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (\E timers_kernel_other_2004 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_2004))
    /\ timers_kernel_state["steals"] < timers_kernel_MAX_STEALS
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_2019, (timers_kernel_state[
      "steals"
    ]
      + 1))

(*
  @type: (() => Bool);
*)
no_fire_before_its_due_time ==
  LET (*
    @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
  *)
  __QUINT_LAMBDA11(holds_1036, commit_1036) ==
    holds_1036
      /\ (CASE VariantTag(commit_1036["effect"]) = "Fire"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA9(fire_1030) ==
            fire_1030["at"] >= due_of(fire_1030["timer"])
          IN
          __QUINT_LAMBDA9(VariantGetUnsafe("Fire", commit_1036["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((a) => Bool);
          *)
          __QUINT_LAMBDA10(id__1033) == TRUE
          IN
          __QUINT_LAMBDA10({})))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA11, TRUE, (timers_kernel_restored))

(*
  @type: (() => Bool);
*)
witness_a_cancel_stops_a_due_timer ==
  ~(timers_kernel_now >= due_of((FIRST))
    /\ Len(LET (*
      @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
    *)
    __QUINT_LAMBDA14(__quint_var0, __QUINT_LAMBDA13) ==
      IF LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
      *)
      __QUINT_LAMBDA12(commit_1288) ==
        commit_1288["effect"] = timers_kernel_Cancel((FIRST))
      IN
      __QUINT_LAMBDA12(__QUINT_LAMBDA13)
      THEN Append(__quint_var0, __QUINT_LAMBDA13)
      ELSE __quint_var0
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA14, <<>>, (timers_kernel_restored)))
      > 0)

(*
  @type: (() => Bool);
*)
witness_a_failed_delivery_is_journaled_on_time ==
  ~(LET (*
    @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
  *)
  __QUINT_LAMBDA17(found_1445, commit_1445) ==
    found_1445
      \/ (CASE VariantTag(commit_1445["effect"]) = "FireRetry"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA15(retry_1439) ==
            retry_1439["at"] >= due_of(retry_1439["timer"])
          IN
          __QUINT_LAMBDA15(VariantGetUnsafe("FireRetry", commit_1445["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((b) => Bool);
          *)
          __QUINT_LAMBDA16(id__1442) == FALSE
          IN
          __QUINT_LAMBDA16({})))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA17, FALSE, (timers_kernel_restored)))

(*
  @type: (() => Bool);
*)
witness_a_second_fire_is_written_and_stays_hidden ==
  ~(\E old_epoch_1271 \in DOMAIN timers_kernel_areas:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA47(__quint_var1, __QUINT_LAMBDA46) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA45(commit_1249) == fired(commit_1249, (FIRST))
        IN
        __QUINT_LAMBDA45(__QUINT_LAMBDA46)
        THEN Append(__quint_var1, __QUINT_LAMBDA46)
        ELSE __quint_var1
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA47, <<>>, (timers_kernel_commits_of((timers_kernel_areas)[
        old_epoch_1271
      ]))))
        > 0
      /\ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA50(__quint_var2, __QUINT_LAMBDA49) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA48(commit_1265) ==
          fired(commit_1265, (FIRST)) /\ commit_1265["epoch"] > old_epoch_1271
        IN
        __QUINT_LAMBDA48(__QUINT_LAMBDA49)
        THEN Append(__quint_var2, __QUINT_LAMBDA49)
        ELSE __quint_var2
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA50, <<>>, (timers_kernel_restored)))
        > 0)

(*
  @type: (() => Bool);
*)
witness_a_replace_races_a_fire ==
  ~(Len(LET (*
      @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
    *)
    __QUINT_LAMBDA53(__quint_var3, __QUINT_LAMBDA52) ==
      IF LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
      *)
      __QUINT_LAMBDA51(commit_1302) == stopped_by_client(commit_1302, (FIRST))
      IN
      __QUINT_LAMBDA51(__QUINT_LAMBDA52)
      THEN Append(__quint_var3, __QUINT_LAMBDA52)
      ELSE __quint_var3
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA53, <<>>, (timers_kernel_restored)))
      > 0
    /\ (\E part_1323 \in timers_kernel_wire:
      CASE VariantTag(part_1323["entry"]) = "Stored"
          -> LET (*
            @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
          *)
          __QUINT_LAMBDA54(commit_1318) == fired(commit_1318, (FIRST))
          IN
          __QUINT_LAMBDA54(VariantGetUnsafe("Stored", part_1323["entry"]))
        [] VariantTag(part_1323["entry"]) = "Snap"
          -> LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
          *)
          __QUINT_LAMBDA55(id__1321) == FALSE
          IN
          __QUINT_LAMBDA55(VariantGetUnsafe("Snap", part_1323["entry"]))))

(*
  @type: ((Str) => Bool);
*)
wake_for_due_timer(n_633) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_633]
  IN
  (me)["role"] = timers_kernel_Holder
    /\ ~((me)["loaded"])
    /\ (CASE VariantTag((me)["next_due"]) = "Some"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA64(due_608) == timers_kernel_now >= due_608
        IN
        __QUINT_LAMBDA64(VariantGetUnsafe("Some", (me)["next_due"]))
      [] VariantTag((me)["next_due"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA65(id__611) == FALSE
        IN
        __QUINT_LAMBDA65(VariantGetUnsafe("Nothing", (me)["next_due"])))
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_633] =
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
  \A timer_973 \in TIMERS:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA74(__quint_var13, __QUINT_LAMBDA73) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA72(commit_957) == stopped_by_client(commit_957, timer_973)
        IN
        __QUINT_LAMBDA72(__QUINT_LAMBDA73)
        THEN Append(__quint_var13, __QUINT_LAMBDA73)
        ELSE __quint_var13
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA74, <<>>, (timers_kernel_restored)))
        = 0
      \/ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA77(__quint_var14, __QUINT_LAMBDA76) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA75(commit_967) == fired(commit_967, timer_973)
        IN
        __QUINT_LAMBDA75(__QUINT_LAMBDA76)
        THEN Append(__quint_var14, __QUINT_LAMBDA76)
        ELSE __quint_var14
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA77, <<>>, (timers_kernel_restored)))
        = 0

(*
  @type: (() => Bool);
*)
a_give_up_is_recorded_after_every_retry ==
  \A timer_1140 \in TIMERS:
    retries_of((timers_kernel_restored), timer_1140) <= FIRE_RETRIES
      /\ (~(gave_up((timers_kernel_restored), timer_1140))
        \/ retries_of((timers_kernel_restored), timer_1140) = FIRE_RETRIES)

(*
  @type: (() => Bool);
*)
witness_a_give_up_follows_a_takeover ==
  ~(gave_up((timers_kernel_restored), (SECOND))
    /\ LET (*
      @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA81(found_1360, commit_1360) ==
      found_1360
        \/ (is_retry_of(commit_1360, (SECOND))
          /\ Len(LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
          *)
          __QUINT_LAMBDA80(__quint_var15, __QUINT_LAMBDA79) ==
            IF LET (*
              @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
            *)
            __QUINT_LAMBDA78(other_1353) ==
              is_give_up_of(other_1353, (SECOND))
                /\ other_1353["epoch"] > commit_1360["epoch"]
            IN
            __QUINT_LAMBDA78(__QUINT_LAMBDA79)
            THEN Append(__quint_var15, __QUINT_LAMBDA79)
            ELSE __quint_var15
          IN
          ApaFoldSeqLeft(__QUINT_LAMBDA80, <<>>, (timers_kernel_restored)))
            > 0)
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA81, FALSE, (timers_kernel_restored)))

(*
  @type: ((Str, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), key: Str }) => Bool);
*)
request(n_415, move_415) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_415]
  IN
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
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
    /\ Len((timers_kernel_with_key((memory)["view"], move_415["key"]))) = 0
    /\ allowed((live_timers((memory)["view"])), move_415["effect"])
    /\ timers_kernel_stage(n_415, (memory), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> move_415["key"],
      effect |-> move_415["effect"]])))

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
    /\ (\A timer_945 \in TIMERS:
      Cardinality({
        answer_940 \in timers_kernel_answers:
          fired(answer_940["commit"], timer_945)
      })
        <= 1)

(*
  @type: (() => Bool);
*)
a_replace_leaves_one_timer_live ==
  LET (*
    @type: (() => Set(Str));
  *)
  live == DOMAIN (live_timers((timers_kernel_restored)))
  IN
  \A move_1006 \in CLIENT_MOVES:
    CASE VariantTag(move_1006["effect"]) = "Replace"
        -> LET (*
          @type: (({ due: Int, old: Str, timer: Str }) => Bool);
        *)
        __QUINT_LAMBDA89(replace_1001) ==
          ~(replace_1001["old"] \in live /\ replace_1001["timer"] \in live)
        IN
        __QUINT_LAMBDA89(VariantGetUnsafe("Replace", move_1006["effect"]))
      [] OTHER
        -> (LET (*@type: ((m) => Bool); *) __QUINT_LAMBDA90(id__1004) == TRUE IN
        __QUINT_LAMBDA90({}))

(*
  @type: (() => Bool);
*)
witness_an_unloaded_actor_waits_on_two_timers ==
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((timers_kernel_restored))
  IN
  ~(\E n_1414 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1414]
    IN
    (((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
        /\ (me)["epoch"] = timers_kernel_store_epoch)
      /\ (\E a_1410 \in DOMAIN live:
        \E b_1408 \in DOMAIN live: (live)[a_1410]["due"] < (live)[b_1408]["due"]))

(*
  @type: ((Str) => Bool);
*)
unload(n_581) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_581]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  timers_kernel_serving(n_581)
    /\ live /= SetAsFun({})
    /\ (\A timer_553 \in DOMAIN live:
      (live)[timer_553]["due"] > timers_kernel_now)
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_581] =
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
no_unloaded_actor_sleeps_past_a_due_timer ==
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((timers_kernel_restored))
  IN
  LET (*
    @type: (() => Bool);
  *)
  one_is_due ==
    \E timer_1073 \in DOMAIN live:
      (live)[timer_1073]["due"] <= timers_kernel_now
  IN
  \A n_1116 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1116]
    IN
    (((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
        /\ (me)["epoch"] = timers_kernel_store_epoch)
      /\ one_is_due
      => (CASE VariantTag((me)["next_due"]) = "Some"
          -> LET (*
            @type: ((Int) => Bool);
          *)
          __QUINT_LAMBDA91(due_1109) == due_1109 <= timers_kernel_now
          IN
          __QUINT_LAMBDA91(VariantGetUnsafe("Some", (me)["next_due"]))
        [] VariantTag((me)["next_due"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA92(id__1112) == FALSE
          IN
          __QUINT_LAMBDA92(VariantGetUnsafe("Nothing", (me)["next_due"])))

(*
  @type: ((Str, Str) => Bool);
*)
start_fire(n_524, timer_524) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_524]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  LET (*@type: (() => Bool); *) is_live == timer_524 \in DOMAIN live IN
  LET (*
    @type: (() => Bool);
  *)
  is_due == is_live /\ timers_kernel_now >= (live)[timer_524]["due"]
  IN
  LET (*
    @type: (() => Bool);
  *)
  retries_left ==
    (is_live /\ (live)[timer_524]["retries"] < FIRE_RETRIES)
      /\ ~(timers_kernel_removed("RETRIES-FIRST"))
  IN
  timers_kernel_serving(n_524)
    /\ (timers_kernel_removed("G-LIVE") \/ is_live)
    /\ ((timers_kernel_removed("G-DUE") \/ ~is_live) \/ is_due)
    /\ ((~(timers_kernel_removed("GIVE-UP")) \/ retries_left)
      \/ ~(handler_always_fails(timer_524)))
    /\ timers_kernel_stage(n_524, (me), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> timers_kernel_NO_KEY,
      effect |->
        IF ~(handler_always_fails(timer_524))
        THEN timers_kernel_Fire([timer |-> timer_524, at |-> timers_kernel_now])
        ELSE IF retries_left
        THEN timers_kernel_FireRetry([timer |-> timer_524,
          at |-> timers_kernel_now])
        ELSE timers_kernel_GiveUp([timer |-> timer_524,
          at |-> timers_kernel_now])])))

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recover(timers_kernel_n_2083) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_2083]
  IN
  LET (*
    @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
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
                ![timers_kernel_n_2083] =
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
    ELSE timers_kernel_stage(timers_kernel_n_2083, [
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
