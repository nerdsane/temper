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
    @type: Bool;
  *)
  ARM_THIRD

(*
  @type: (() => Str);
*)
FIRST == "first"

CONSTANT
  (*
    @type: Set(Str);
  *)
  NODE_NAMES

(*
  @type: (() => Str);
*)
SECOND == "second"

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
without(live_135, timer_135) ==
  [ each_133 \in DOMAIN live_135 \ {timer_135} |-> live_135[each_133] ]

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Bool);
*)
timers_kernel_starts_with_snap(timers_kernel_area_1714) ==
  Len(timers_kernel_area_1714) > 0
    /\ (CASE VariantTag(timers_kernel_area_1714[(0 + 1)]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA0(timers_kernel___1708) == TRUE
        IN
        __QUINT_LAMBDA0(VariantGetUnsafe("Snap", timers_kernel_area_1714[
          (0 + 1)
        ]))
      [] VariantTag(timers_kernel_area_1714[(0 + 1)]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA1(timers_kernel___1711) == FALSE
        IN
        __QUINT_LAMBDA1(VariantGetUnsafe("Stored", timers_kernel_area_1714[
          (0 + 1)
        ])))

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_commits_of(timers_kernel_area_1691) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA4(timers_kernel_commits_1689, timers_kernel_entry_1689) ==
    CASE VariantTag(timers_kernel_entry_1689) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA2(timers_kernel_commit_1684) ==
          Append(timers_kernel_commits_1689, timers_kernel_commit_1684)
        IN
        __QUINT_LAMBDA2(VariantGetUnsafe("Stored", timers_kernel_entry_1689))
      [] VariantTag(timers_kernel_entry_1689) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA3(timers_kernel___1687) == timers_kernel_commits_1689
        IN
        __QUINT_LAMBDA3(VariantGetUnsafe("Snap", timers_kernel_entry_1689))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA4, <<>>, timers_kernel_area_1691)

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_snap_list(timers_kernel_area_1733) ==
  CASE VariantTag(timers_kernel_area_1733[(0 + 1)]) = "Snap"
      -> LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA5(timers_kernel_list_1728) == timers_kernel_list_1728
      IN
      __QUINT_LAMBDA5(VariantGetUnsafe("Snap", timers_kernel_area_1733[(0 + 1)]))
    [] VariantTag(timers_kernel_area_1733[(0 + 1)]) = "Stored"
      -> LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA6(timers_kernel___1731) == <<>>
      IN
      __QUINT_LAMBDA6(VariantGetUnsafe("Stored", timers_kernel_area_1733[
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
timers_kernel_Cancel(timers_kernel___CancelParam_1544) ==
  Variant("Cancel", timers_kernel___CancelParam_1544)

(*
  @type: (((Str -> { due: Int, retries: Int }), Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str })) => Bool);
*)
allowed(live_299, effect_299) ==
  CASE VariantTag(effect_299) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA18(timer_291) == timer_291 \in DOMAIN live_299
      IN
      __QUINT_LAMBDA18(VariantGetUnsafe("Cancel", effect_299))
    [] VariantTag(effect_299) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA19(replace_294) == replace_294["old"] \in DOMAIN live_299
      IN
      __QUINT_LAMBDA19(VariantGetUnsafe("Replace", effect_299))
    [] OTHER
      -> (LET (*@type: ((c) => Bool); *) __QUINT_LAMBDA20(id__297) == TRUE IN
      __QUINT_LAMBDA20({}))

(*
  @type: (() => Nothing({ tag: Str }) | Some(d));
*)
timers_kernel_Nothing == Variant("Nothing", [tag |-> "UNIT"])

(*
  @type: ((e) => Nothing({ tag: Str }) | Some(e));
*)
timers_kernel_Some(timers_kernel___SomeParam_1485) ==
  Variant("Some", timers_kernel___SomeParam_1485)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
fired(commit_729, timer_729) ==
  CASE VariantTag(commit_729["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA24(fire_724) == fire_724["timer"] = timer_729
      IN
      __QUINT_LAMBDA24(VariantGetUnsafe("Fire", commit_729["effect"]))
    [] OTHER
      -> (LET (*@type: ((g) => Bool); *) __QUINT_LAMBDA25(id__727) == FALSE IN
      __QUINT_LAMBDA25({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
stopped_by_client(commit_758, timer_758) ==
  CASE VariantTag(commit_758["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => Bool);
      *)
      __QUINT_LAMBDA26(cancelled_750) == cancelled_750 = timer_758
      IN
      __QUINT_LAMBDA26(VariantGetUnsafe("Cancel", commit_758["effect"]))
    [] VariantTag(commit_758["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA27(replace_753) == replace_753["old"] = timer_758
      IN
      __QUINT_LAMBDA27(VariantGetUnsafe("Replace", commit_758["effect"]))
    [] OTHER
      -> (LET (*@type: ((h) => Bool); *) __QUINT_LAMBDA28(id__756) == FALSE IN
      __QUINT_LAMBDA28({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
is_retry_of(commit_781, timer_781) ==
  CASE VariantTag(commit_781["effect"]) = "FireRetry"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA29(retry_776) == retry_776["timer"] = timer_781
      IN
      __QUINT_LAMBDA29(VariantGetUnsafe("FireRetry", commit_781["effect"]))
    [] OTHER
      -> (LET (*@type: ((i) => Bool); *) __QUINT_LAMBDA30(id__779) == FALSE IN
      __QUINT_LAMBDA30({}))

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }, Str) => Bool);
*)
is_give_up_of(commit_804, timer_804) ==
  CASE VariantTag(commit_804["effect"]) = "GiveUp"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA31(give_up_799) == give_up_799["timer"] = timer_804
      IN
      __QUINT_LAMBDA31(VariantGetUnsafe("GiveUp", commit_804["effect"]))
    [] OTHER
      -> (LET (*@type: ((j) => Bool); *) __QUINT_LAMBDA32(id__802) == FALSE IN
      __QUINT_LAMBDA32({}))

(*
  @type: (({ due: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Arm(timers_kernel___ArmParam_1538) ==
  Variant("Arm", timers_kernel___ArmParam_1538)

(*
  @type: (({ due: Int, old: Str, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Replace(timers_kernel___ReplaceParam_1550) ==
  Variant("Replace", timers_kernel___ReplaceParam_1550)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
timers_kernel_Holder == Variant("Holder", [tag |-> "UNIT"])

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_with_key(timers_kernel_log_1836, timers_kernel_key_1836) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA88(__quint_var16, __QUINT_LAMBDA87) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA86(timers_kernel_commit_1834) ==
      timers_kernel_commit_1834["key"] = timers_kernel_key_1836
    IN
    __QUINT_LAMBDA86(__QUINT_LAMBDA87)
    THEN Append(__quint_var16, __QUINT_LAMBDA87)
    ELSE __quint_var16
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA88, <<>>, timers_kernel_log_1836)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
timers_kernel_Stored(timers_kernel___StoredParam_1592) ==
  Variant("Stored", timers_kernel___StoredParam_1592)

(*
  @type: (() => Str);
*)
timers_kernel_NO_KEY == ""

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_Fire(timers_kernel___FireParam_1556) ==
  Variant("Fire", timers_kernel___FireParam_1556)

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_FireRetry(timers_kernel___FireRetryParam_1562) ==
  Variant("FireRetry", timers_kernel___FireRetryParam_1562)

(*
  @type: (({ at: Int, timer: Str }) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
timers_kernel_GiveUp(timers_kernel___GiveUpParam_1568) ==
  Variant("GiveUp", timers_kernel___GiveUpParam_1568)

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
timers_kernel_Snap(timers_kernel___SnapParam_1586) ==
  Variant("Snap", timers_kernel___SnapParam_1586)

(*
  @type: (() => Set(Str));
*)
TIMERS == { (FIRST), (SECOND), (THIRD) }

(*
  @type: ((Str) => Bool);
*)
handler_always_fails(timer_44) == timer_44 = SECOND

(*
  @type: ((Str) => Int);
*)
due_of(timer_55) == IF timer_55 = FIRST THEN 1 ELSE 2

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
earliest_due(live_344) ==
  LET (*
    @type: ((Nothing({ tag: Str }) | Some(Int), Str) => Nothing({ tag: Str }) | Some(Int));
  *)
  __QUINT_LAMBDA23(earliest_342, timer_342) ==
    CASE VariantTag(earliest_342) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA21(id__337) ==
          timers_kernel_Some(live_344[timer_342]["due"])
        IN
        __QUINT_LAMBDA21(VariantGetUnsafe("Nothing", earliest_342))
      [] VariantTag(earliest_342) = "Some"
        -> LET (*
          @type: ((Int) => Nothing({ tag: Str }) | Some(Int));
        *)
        __QUINT_LAMBDA22(due_340) ==
          IF live_344[timer_342]["due"] < due_340
          THEN timers_kernel_Some(live_344[timer_342]["due"])
          ELSE earliest_342
        IN
        __QUINT_LAMBDA22(VariantGetUnsafe("Some", earliest_342))
  IN
  ApaFoldSet(__QUINT_LAMBDA23, (timers_kernel_Nothing), (DOMAIN live_344))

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
retries_of(log_820, timer_820) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA68(__quint_var11, __QUINT_LAMBDA67) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA66(commit_817) == is_retry_of(commit_817, timer_820)
    IN
    __QUINT_LAMBDA66(__QUINT_LAMBDA67)
    THEN Append(__quint_var11, __QUINT_LAMBDA67)
    ELSE __quint_var11
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA68, <<>>, log_820))

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Bool);
*)
gave_up(log_838, timer_838) ==
  Len(LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA71(__quint_var12, __QUINT_LAMBDA70) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA69(commit_833) == is_give_up_of(commit_833, timer_838)
    IN
    __QUINT_LAMBDA69(__QUINT_LAMBDA70)
    THEN Append(__quint_var12, __QUINT_LAMBDA70)
    ELSE __quint_var12
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA71, <<>>, log_838))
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
timers_kernel_removed(timers_kernel_rule_1474) ==
  timers_kernel_REMOVED = timers_kernel_rule_1474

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
delivered_early(commit_884) ==
  CASE VariantTag(commit_884["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA33(fire_873) == fire_873["at"] < due_of(fire_873["timer"])
      IN
      __QUINT_LAMBDA33(VariantGetUnsafe("Fire", commit_884["effect"]))
    [] VariantTag(commit_884["effect"]) = "FireRetry"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA34(retry_876) ==
        retry_876["at"] < due_of(retry_876["timer"])
      IN
      __QUINT_LAMBDA34(VariantGetUnsafe("FireRetry", commit_884["effect"]))
    [] VariantTag(commit_884["effect"]) = "GiveUp"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => Bool);
      *)
      __QUINT_LAMBDA35(give_up_879) ==
        give_up_879["at"] < due_of(give_up_879["timer"])
      IN
      __QUINT_LAMBDA35(VariantGetUnsafe("GiveUp", commit_884["effect"]))
    [] OTHER
      -> (LET (*@type: ((k) => Bool); *) __QUINT_LAMBDA36(id__882) == FALSE IN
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
          due |-> due_of((SECOND))])] }
    \union (IF ARM_THIRD
    THEN {[key |-> "arm-third",
      effect |-> timers_kernel_Arm([timer |-> THIRD, due |-> due_of((THIRD))])]}
    ELSE {})

(*
  @type: (() => Bool);
*)
witness_an_unloaded_actor_has_a_due_timer ==
  ~(\E n_1197 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1197]
    IN
    ((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
      /\ (CASE VariantTag((me)["next_due"]) = "Some"
          -> LET (*
            @type: ((Int) => Bool);
          *)
          __QUINT_LAMBDA39(due_1190) == timers_kernel_now >= due_1190
          IN
          __QUINT_LAMBDA39(VariantGetUnsafe("Some", (me)["next_due"]))
        [] VariantTag((me)["next_due"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA40(id__1193) == FALSE
          IN
          __QUINT_LAMBDA40(VariantGetUnsafe("Nothing", (me)["next_due"]))))

(*
  @type: (() => Bool);
*)
witness_a_fire_is_in_flight_when_its_holder_is_replaced ==
  ~(\E n_1240 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1240]
    IN
    (me)["epoch"] < timers_kernel_store_epoch
      /\ (CASE VariantTag((me)["in_flight"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA41(id__1233) == FALSE
          IN
          __QUINT_LAMBDA41(VariantGetUnsafe("Nothing", (me)["in_flight"]))
        [] VariantTag((me)["in_flight"]) = "Some"
          -> LET (*
            @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
          *)
          __QUINT_LAMBDA44(part_1236) ==
            CASE VariantTag(part_1236["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
                *)
                __QUINT_LAMBDA42(commit_1226) == fired(commit_1226, (FIRST))
                IN
                __QUINT_LAMBDA42(VariantGetUnsafe("Stored", part_1236["entry"]))
              [] VariantTag(part_1236["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
                *)
                __QUINT_LAMBDA43(id__1229) == FALSE
                IN
                __QUINT_LAMBDA43(VariantGetUnsafe("Snap", part_1236["entry"]))
          IN
          __QUINT_LAMBDA44(VariantGetUnsafe("Some", (me)["in_flight"]))))

(*
  @type: ((Str, { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
timers_kernel_stage(timers_kernel_n_1925, timers_kernel_memory_1925, timers_kernel_entry_1925) ==
  LET (*
    @type: (() => { entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int });
  *)
  timers_kernel_part ==
    [epoch |-> timers_kernel_memory_1925["epoch"],
      position |->
        Len((timers_kernel_areas)[timers_kernel_memory_1925["epoch"]]),
      entry |-> timers_kernel_entry_1925]
  IN
  timers_kernel_state'
    := [
      [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![timers_kernel_n_1925] =
                  [
                    timers_kernel_memory_1925 EXCEPT
                      !["in_flight"] = timers_kernel_Some((timers_kernel_part))
                  ]
            ]
      ] EXCEPT
        !["wire"] = timers_kernel_wire \union {(timers_kernel_part)}
    ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_serving(timers_kernel_n_1881) ==
  (timers_kernel_nodes)[timers_kernel_n_1881]["role"] = timers_kernel_Holder
    /\ (timers_kernel_nodes)[timers_kernel_n_1881]["loaded"]
    /\ (timers_kernel_nodes)[timers_kernel_n_1881]["in_flight"]
      = timers_kernel_Nothing

(*
  @type: ((Str) => Bool);
*)
timers_kernel_holds_current_epoch(timers_kernel_n_1856) ==
  (timers_kernel_nodes)[timers_kernel_n_1856]["role"] /= timers_kernel_Follower
    /\ (timers_kernel_nodes)[timers_kernel_n_1856]["epoch"]
      = timers_kernel_store_epoch

(*
  @type: ((Str) => Bool);
*)
timers_kernel_crash(timers_kernel_n_2295) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (timers_kernel_nodes)[timers_kernel_n_2295]["role"]
      /= timers_kernel_Follower
    /\ timers_kernel_state["crashes"] < timers_kernel_MAX_CRASHES
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["nodes"] =
              [
                (timers_kernel_nodes) EXCEPT
                  ![timers_kernel_n_2295] = timers_kernel_NEW_NODE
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
          timers_kernel___2309 \in
            0 .. (1 + timers_kernel_MAX_CRASHES) + timers_kernel_MAX_STEALS |->
            <<>>
        ],
      nodes |->
        [
          timers_kernel___2315 \in timers_kernel_NODES |->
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
timers_kernel_restore(timers_kernel_all_areas_1794) ==
  LET (*
    @type: (() => Set(Int));
  *)
  timers_kernel_snapped ==
    {
      timers_kernel_e_1749 \in DOMAIN timers_kernel_all_areas_1794:
        timers_kernel_starts_with_snap(timers_kernel_all_areas_1794[
          timers_kernel_e_1749
        ])
    }
  IN
  IF timers_kernel_snapped = {}
  THEN <<>>
  ELSE IF timers_kernel_removed("RESTORE-NEWEST")
  THEN LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Int) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA7(timers_kernel_commits_1768, timers_kernel_e_1768) ==
    timers_kernel_commits_1768
      \o timers_kernel_commits_of(timers_kernel_all_areas_1794[
        timers_kernel_e_1768
      ])
  IN
  ApaFoldSet(__QUINT_LAMBDA7, <<>>, (timers_kernel_snapped))
  ELSE LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_newest_area ==
    timers_kernel_all_areas_1794[
      LET (*
        @type: ((Int, Int) => Int);
      *)
      __QUINT_LAMBDA8(timers_kernel_a_1781, timers_kernel_b_1781) ==
        IF timers_kernel_a_1781 > timers_kernel_b_1781
        THEN timers_kernel_a_1781
        ELSE timers_kernel_b_1781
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
  \A part_1063 \in timers_kernel_wire:
    CASE VariantTag(part_1063["entry"]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA37(commit_1058) == ~(delivered_early(commit_1058))
        IN
        __QUINT_LAMBDA37(VariantGetUnsafe("Stored", part_1063["entry"]))
      [] VariantTag(part_1063["entry"]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA38(id__1061) == TRUE
        IN
        __QUINT_LAMBDA38(VariantGetUnsafe("Snap", part_1063["entry"]))

(*
  @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
*)
after_commit(live_251, commit_251) ==
  CASE VariantTag(commit_251["effect"]) = "Arm"
      -> LET (*
        @type: (({ due: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA56(arm_231) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var4 == live_251
        IN
        LET (*@type: (() => Set(Str)); *) __quint_var5 == DOMAIN __quint_var4 IN
        [
          __quint_var6 \in {arm_231["timer"]} \union __quint_var5 |->
            IF __quint_var6 = arm_231["timer"]
            THEN [due |-> arm_231["due"], retries |-> 0]
            ELSE (__quint_var4)[__quint_var6]
        ]
      IN
      __QUINT_LAMBDA56(VariantGetUnsafe("Arm", commit_251["effect"]))
    [] VariantTag(commit_251["effect"]) = "Cancel"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA57(timer_234) ==
        IF timers_kernel_removed("CANCEL-REMOVES")
        THEN live_251
        ELSE without(live_251, timer_234)
      IN
      __QUINT_LAMBDA57(VariantGetUnsafe("Cancel", commit_251["effect"]))
    [] VariantTag(commit_251["effect"]) = "Replace"
      -> LET (*
        @type: (({ due: Int, old: Str, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA58(replace_237) ==
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        kept ==
          IF timers_kernel_removed("REPLACE-CANCELS")
          THEN live_251
          ELSE without(live_251, replace_237["old"])
        IN
        LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var7 == kept
        IN
        LET (*@type: (() => Set(Str)); *) __quint_var8 == DOMAIN __quint_var7 IN
        [
          __quint_var9 \in {replace_237["timer"]} \union __quint_var8 |->
            IF __quint_var9 = replace_237["timer"]
            THEN [due |-> replace_237["due"], retries |-> 0]
            ELSE (__quint_var7)[__quint_var9]
        ]
      IN
      __QUINT_LAMBDA58(VariantGetUnsafe("Replace", commit_251["effect"]))
    [] VariantTag(commit_251["effect"]) = "Fire"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA59(fire_240) == without(live_251, fire_240["timer"])
      IN
      __QUINT_LAMBDA59(VariantGetUnsafe("Fire", commit_251["effect"]))
    [] VariantTag(commit_251["effect"]) = "FireRetry"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA61(retry_243) ==
        IF timers_kernel_removed("RETRY-COUNTED")
          \/ ~(retry_243["timer"] \in DOMAIN live_251)
        THEN live_251
        ELSE LET (*
          @type: (() => (Str -> { due: Int, retries: Int }));
        *)
        __quint_var10 == live_251
        IN
        [
          (__quint_var10) EXCEPT
            ![retry_243["timer"]] =
              LET (*
                @type: (({ due: Int, retries: Int }) => { due: Int, retries: Int });
              *)
              __QUINT_LAMBDA60(each_220) ==
                [ each_220 EXCEPT !["retries"] = each_220["retries"] + 1 ]
              IN
              __QUINT_LAMBDA60((__quint_var10)[retry_243["timer"]])
        ]
      IN
      __QUINT_LAMBDA61(VariantGetUnsafe("FireRetry", commit_251["effect"]))
    [] VariantTag(commit_251["effect"]) = "GiveUp"
      -> LET (*
        @type: (({ at: Int, timer: Str }) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA62(give_up_246) == without(live_251, give_up_246["timer"])
      IN
      __QUINT_LAMBDA62(VariantGetUnsafe("GiveUp", commit_251["effect"]))
    [] VariantTag(commit_251["effect"]) = "Move"
      -> LET (*
        @type: ((Str) => (Str -> { due: Int, retries: Int }));
      *)
      __QUINT_LAMBDA63(id__249) == live_251
      IN
      __QUINT_LAMBDA63(VariantGetUnsafe("Move", commit_251["effect"]))

(*
  @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }, { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => Bool);
*)
timers_kernel_store_receive(timers_kernel_part_2132, timers_kernel_late_writes_after_2132) ==
  LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  timers_kernel_area == (timers_kernel_areas)[timers_kernel_part_2132["epoch"]]
  IN
  (timers_kernel_removed("G-POS")
      \/ timers_kernel_part_2132["position"] = Len((timers_kernel_area)))
    /\ timers_kernel_state'
      := [
        [
          timers_kernel_state EXCEPT
            !["areas"] =
              [
                (timers_kernel_areas) EXCEPT
                  ![timers_kernel_part_2132["epoch"]] =
                    Append((timers_kernel_area), timers_kernel_part_2132[
                      "entry"
                    ])
              ]
        ] EXCEPT
          !["late_writes"] = timers_kernel_late_writes_after_2132
      ]

(*
  @type: ((Str, Int) => Bool);
*)
timers_kernel_take_the_next_epoch(timers_kernel_n_1981, timers_kernel_steals_after_1981) ==
  LET (*
    @type: (() => Int);
  *)
  timers_kernel_new_epoch ==
    IF timers_kernel_removed("G-BUMP")
    THEN timers_kernel_store_epoch
    ELSE timers_kernel_store_epoch + 1
  IN
  ~(timers_kernel_holds_current_epoch(timers_kernel_n_1981))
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
                  ![timers_kernel_n_1981] =
                    [
                      [
                        (timers_kernel_NEW_NODE) EXCEPT
                          !["role"] = timers_kernel_Recovering
                      ] EXCEPT
                        !["epoch"] = timers_kernel_new_epoch
                    ]
              ]
        ] EXCEPT
          !["steals"] = timers_kernel_steals_after_1981
      ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recheck(timers_kernel_n_2258) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_2258]
  IN
  CASE VariantTag((timers_kernel_me)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA93(timers_kernel___2252) ==
        FALSE /\ timers_kernel_state' := timers_kernel_state
      IN
      __QUINT_LAMBDA93(VariantGetUnsafe("Nothing", (timers_kernel_me)[
        "in_flight"
      ]))
    [] VariantTag((timers_kernel_me)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
      *)
      __QUINT_LAMBDA96(timers_kernel_part_2255) ==
        LET (*
          @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
        *)
        timers_kernel_area ==
          (timers_kernel_areas)[timers_kernel_part_2255["epoch"]]
        IN
        (timers_kernel_removed("G-ACK")
            \/ (timers_kernel_part_2255["position"] < Len((timers_kernel_area))
              /\ (timers_kernel_area)[(timers_kernel_part_2255["position"] + 1)]
                = timers_kernel_part_2255["entry"]))
          /\ ((timers_kernel_removed("G-RECHECK")
              \/ (timers_kernel_me)["epoch"] = timers_kernel_store_epoch)
            \/ (timers_kernel_removed("G-RECHECK-PAST-3")
              /\ (timers_kernel_me)["epoch"] >= 3))
          /\ timers_kernel_state'
            := (CASE VariantTag(timers_kernel_part_2255["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA94(timers_kernel___2241) ==
                  [
                    timers_kernel_state EXCEPT
                      !["nodes"] =
                        [
                          (timers_kernel_nodes) EXCEPT
                            ![timers_kernel_n_2258] =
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
                __QUINT_LAMBDA94(VariantGetUnsafe("Snap", timers_kernel_part_2255[
                  "entry"
                ]))
              [] VariantTag(timers_kernel_part_2255["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA95(timers_kernel_commit_2244) ==
                  [
                    [
                      timers_kernel_state EXCEPT
                        !["nodes"] =
                          [
                            (timers_kernel_nodes) EXCEPT
                              ![timers_kernel_n_2258] =
                                [
                                  [
                                    (timers_kernel_me) EXCEPT
                                      !["view"] =
                                        Append((timers_kernel_me)["view"], timers_kernel_commit_2244)
                                  ] EXCEPT
                                    !["in_flight"] = timers_kernel_Nothing
                                ]
                          ]
                    ] EXCEPT
                      !["answers"] =
                        timers_kernel_answers
                          \union {[asked |-> timers_kernel_commit_2244["effect"],
                            commit |-> timers_kernel_commit_2244]}
                  ]
                IN
                __QUINT_LAMBDA95(VariantGetUnsafe("Stored", timers_kernel_part_2255[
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
live_timers(log_268) ==
  LET (*
    @type: (((Str -> { due: Int, retries: Int }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => (Str -> { due: Int, retries: Int }));
  *)
  __QUINT_LAMBDA82(live_266, commit_266) == after_commit(live_266, commit_266)
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA82, (SetAsFun({})), log_268)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
every_fire_found_its_timer_live(log_933) ==
  LET (*
    @type: (({ holds: Bool, live: (Str -> { due: Int, retries: Int }) }, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { holds: Bool, live: (Str -> { due: Int, retries: Int }) });
  *)
  __QUINT_LAMBDA85(so_far_929, commit_929) ==
    [live |-> after_commit(so_far_929["live"], commit_929),
      holds |->
        so_far_929["holds"]
          /\ (CASE VariantTag(commit_929["effect"]) = "Fire"
              -> LET (*
                @type: (({ at: Int, timer: Str }) => Bool);
              *)
              __QUINT_LAMBDA83(fire_921) ==
                fire_921["timer"] \in DOMAIN (so_far_929["live"])
              IN
              __QUINT_LAMBDA83(VariantGetUnsafe("Fire", commit_929["effect"]))
            [] OTHER
              -> (LET (*
                @type: ((l) => Bool);
              *)
              __QUINT_LAMBDA84(id__924) == TRUE
              IN
              __QUINT_LAMBDA84({})))]
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA85, [live |-> SetAsFun({}), holds |-> TRUE], log_933)[
    "holds"
  ]

(*
  @type: ((Str) => Bool);
*)
timers_kernel_acquire_lost_actor(timers_kernel_n_1999) ==
  ~(\E timers_kernel_other_1990 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_1990))
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_1999, timers_kernel_state[
      "steals"
    ])

(*
  @type: ((Str) => Bool);
*)
timers_kernel_steal(timers_kernel_n_2026) ==
  timers_kernel_now <= timers_kernel_MAX_TIME
    /\ (\E timers_kernel_other_2011 \in timers_kernel_NODES:
      timers_kernel_holds_current_epoch(timers_kernel_other_2011))
    /\ timers_kernel_state["steals"] < timers_kernel_MAX_STEALS
    /\ timers_kernel_take_the_next_epoch(timers_kernel_n_2026, (timers_kernel_state[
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
  __QUINT_LAMBDA11(holds_1043, commit_1043) ==
    holds_1043
      /\ (CASE VariantTag(commit_1043["effect"]) = "Fire"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA9(fire_1037) ==
            fire_1037["at"] >= due_of(fire_1037["timer"])
          IN
          __QUINT_LAMBDA9(VariantGetUnsafe("Fire", commit_1043["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((a) => Bool);
          *)
          __QUINT_LAMBDA10(id__1040) == TRUE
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
      __QUINT_LAMBDA12(commit_1295) ==
        commit_1295["effect"] = timers_kernel_Cancel((FIRST))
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
  __QUINT_LAMBDA17(found_1452, commit_1452) ==
    found_1452
      \/ (CASE VariantTag(commit_1452["effect"]) = "FireRetry"
          -> LET (*
            @type: (({ at: Int, timer: Str }) => Bool);
          *)
          __QUINT_LAMBDA15(retry_1446) ==
            retry_1446["at"] >= due_of(retry_1446["timer"])
          IN
          __QUINT_LAMBDA15(VariantGetUnsafe("FireRetry", commit_1452["effect"]))
        [] OTHER
          -> (LET (*
            @type: ((b) => Bool);
          *)
          __QUINT_LAMBDA16(id__1449) == FALSE
          IN
          __QUINT_LAMBDA16({})))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA17, FALSE, (timers_kernel_restored)))

(*
  @type: (() => Bool);
*)
witness_a_second_fire_is_written_and_stays_hidden ==
  ~(\E old_epoch_1278 \in DOMAIN timers_kernel_areas:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA47(__quint_var1, __QUINT_LAMBDA46) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA45(commit_1256) == fired(commit_1256, (FIRST))
        IN
        __QUINT_LAMBDA45(__QUINT_LAMBDA46)
        THEN Append(__quint_var1, __QUINT_LAMBDA46)
        ELSE __quint_var1
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA47, <<>>, (timers_kernel_commits_of((timers_kernel_areas)[
        old_epoch_1278
      ]))))
        > 0
      /\ Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA50(__quint_var2, __QUINT_LAMBDA49) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA48(commit_1272) ==
          fired(commit_1272, (FIRST)) /\ commit_1272["epoch"] > old_epoch_1278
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
      __QUINT_LAMBDA51(commit_1309) == stopped_by_client(commit_1309, (FIRST))
      IN
      __QUINT_LAMBDA51(__QUINT_LAMBDA52)
      THEN Append(__quint_var3, __QUINT_LAMBDA52)
      ELSE __quint_var3
    IN
    ApaFoldSeqLeft(__QUINT_LAMBDA53, <<>>, (timers_kernel_restored)))
      > 0
    /\ (\E part_1330 \in timers_kernel_wire:
      CASE VariantTag(part_1330["entry"]) = "Stored"
          -> LET (*
            @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
          *)
          __QUINT_LAMBDA54(commit_1325) == fired(commit_1325, (FIRST))
          IN
          __QUINT_LAMBDA54(VariantGetUnsafe("Stored", part_1330["entry"]))
        [] VariantTag(part_1330["entry"]) = "Snap"
          -> LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
          *)
          __QUINT_LAMBDA55(id__1328) == FALSE
          IN
          __QUINT_LAMBDA55(VariantGetUnsafe("Snap", part_1330["entry"]))))

(*
  @type: ((Str) => Bool);
*)
wake_for_due_timer(n_640) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_640]
  IN
  (me)["role"] = timers_kernel_Holder
    /\ ~((me)["loaded"])
    /\ (CASE VariantTag((me)["next_due"]) = "Some"
        -> LET (*
          @type: ((Int) => Bool);
        *)
        __QUINT_LAMBDA64(due_615) == timers_kernel_now >= due_615
        IN
        __QUINT_LAMBDA64(VariantGetUnsafe("Some", (me)["next_due"]))
      [] VariantTag((me)["next_due"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA65(id__618) == FALSE
        IN
        __QUINT_LAMBDA65(VariantGetUnsafe("Nothing", (me)["next_due"])))
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_640] =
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
  \A timer_980 \in TIMERS:
    Len(LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA74(__quint_var13, __QUINT_LAMBDA73) ==
        IF LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA72(commit_964) == stopped_by_client(commit_964, timer_980)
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
        __QUINT_LAMBDA75(commit_974) == fired(commit_974, timer_980)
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
  \A timer_1147 \in TIMERS:
    retries_of((timers_kernel_restored), timer_1147) <= FIRE_RETRIES
      /\ (~(gave_up((timers_kernel_restored), timer_1147))
        \/ retries_of((timers_kernel_restored), timer_1147) = FIRE_RETRIES)

(*
  @type: (() => Bool);
*)
witness_a_give_up_follows_a_takeover ==
  ~(gave_up((timers_kernel_restored), (SECOND))
    /\ LET (*
      @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA81(found_1367, commit_1367) ==
      found_1367
        \/ (is_retry_of(commit_1367, (SECOND))
          /\ Len(LET (*
            @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
          *)
          __QUINT_LAMBDA80(__quint_var15, __QUINT_LAMBDA79) ==
            IF LET (*
              @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
            *)
            __QUINT_LAMBDA78(other_1360) ==
              is_give_up_of(other_1360, (SECOND))
                /\ other_1360["epoch"] > commit_1367["epoch"]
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
request(n_422, move_422) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_422]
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
    /\ Len((timers_kernel_with_key((memory)["view"], move_422["key"]))) = 0
    /\ allowed((live_timers((memory)["view"])), move_422["effect"])
    /\ timers_kernel_stage(n_422, (memory), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> move_422["key"],
      effect |-> move_422["effect"]])))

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
    /\ (\A timer_952 \in TIMERS:
      Cardinality({
        answer_947 \in timers_kernel_answers:
          fired(answer_947["commit"], timer_952)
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
  \A move_1013 \in CLIENT_MOVES:
    CASE VariantTag(move_1013["effect"]) = "Replace"
        -> LET (*
          @type: (({ due: Int, old: Str, timer: Str }) => Bool);
        *)
        __QUINT_LAMBDA89(replace_1008) ==
          ~(replace_1008["old"] \in live /\ replace_1008["timer"] \in live)
        IN
        __QUINT_LAMBDA89(VariantGetUnsafe("Replace", move_1013["effect"]))
      [] OTHER
        -> (LET (*@type: ((m) => Bool); *) __QUINT_LAMBDA90(id__1011) == TRUE IN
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
  ~(\E n_1421 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1421]
    IN
    (((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
        /\ (me)["epoch"] = timers_kernel_store_epoch)
      /\ (\E a_1417 \in DOMAIN live:
        \E b_1415 \in DOMAIN live: (live)[a_1417]["due"] < (live)[b_1415]["due"]))

(*
  @type: ((Str) => Bool);
*)
unload(n_588) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_588]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  timers_kernel_serving(n_588)
    /\ live /= SetAsFun({})
    /\ (\A timer_560 \in DOMAIN live:
      (live)[timer_560]["due"] > timers_kernel_now)
    /\ timers_kernel_state'
      := [
        timers_kernel_state EXCEPT
          !["nodes"] =
            [
              (timers_kernel_nodes) EXCEPT
                ![n_588] =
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
    \E timer_1080 \in DOMAIN live:
      (live)[timer_1080]["due"] <= timers_kernel_now
  IN
  \A n_1123 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (timers_kernel_nodes)[n_1123]
    IN
    (((me)["role"] = timers_kernel_Holder /\ ~((me)["loaded"]))
        /\ (me)["epoch"] = timers_kernel_store_epoch)
      /\ one_is_due
      => (CASE VariantTag((me)["next_due"]) = "Some"
          -> LET (*
            @type: ((Int) => Bool);
          *)
          __QUINT_LAMBDA91(due_1116) == due_1116 <= timers_kernel_now
          IN
          __QUINT_LAMBDA91(VariantGetUnsafe("Some", (me)["next_due"]))
        [] VariantTag((me)["next_due"]) = "Nothing"
          -> LET (*
            @type: (({ tag: Str }) => Bool);
          *)
          __QUINT_LAMBDA92(id__1119) == FALSE
          IN
          __QUINT_LAMBDA92(VariantGetUnsafe("Nothing", (me)["next_due"])))

(*
  @type: ((Str, Str) => Bool);
*)
start_fire(n_531, timer_531) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (timers_kernel_nodes)[n_531]
  IN
  LET (*
    @type: (() => (Str -> { due: Int, retries: Int }));
  *)
  live == live_timers((me)["view"])
  IN
  LET (*@type: (() => Bool); *) is_live == timer_531 \in DOMAIN live IN
  LET (*
    @type: (() => Bool);
  *)
  is_due == is_live /\ timers_kernel_now >= (live)[timer_531]["due"]
  IN
  LET (*
    @type: (() => Bool);
  *)
  retries_left ==
    (is_live /\ (live)[timer_531]["retries"] < FIRE_RETRIES)
      /\ ~(timers_kernel_removed("RETRIES-FIRST"))
  IN
  timers_kernel_serving(n_531)
    /\ (timers_kernel_removed("G-LIVE") \/ is_live)
    /\ ((timers_kernel_removed("G-DUE") \/ ~is_live) \/ is_due)
    /\ ((~(timers_kernel_removed("GIVE-UP")) \/ retries_left)
      \/ ~(handler_always_fails(timer_531)))
    /\ timers_kernel_stage(n_531, (me), (timers_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> timers_kernel_NO_KEY,
      effect |->
        IF ~(handler_always_fails(timer_531))
        THEN timers_kernel_Fire([timer |-> timer_531, at |-> timers_kernel_now])
        ELSE IF retries_left
        THEN timers_kernel_FireRetry([timer |-> timer_531,
          at |-> timers_kernel_now])
        ELSE timers_kernel_GiveUp([timer |-> timer_531,
          at |-> timers_kernel_now])])))

(*
  @type: ((Str) => Bool);
*)
timers_kernel_recover(timers_kernel_n_2090) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  timers_kernel_me == (timers_kernel_nodes)[timers_kernel_n_2090]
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
                ![timers_kernel_n_2090] =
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
    ELSE timers_kernel_stage(timers_kernel_n_2090, [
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
