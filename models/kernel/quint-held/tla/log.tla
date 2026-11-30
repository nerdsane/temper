---------------------------------- MODULE log ----------------------------------

EXTENDS Integers, Sequences, FiniteSets, TLC, Apalache, Variants

CONSTANT
  (*
    @type: Set(Str);
  *)
  KEYS

CONSTANT
  (*
    @type: Set(Str);
  *)
  MOVES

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

VARIABLE
  (*
    @type: { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) };
  *)
  log_kernel_state

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
log_kernel_Holder == Variant("Holder", [tag |-> "UNIT"])

(*
  @type: (() => Nothing({ tag: Str }) | Some(a));
*)
log_kernel_Nothing == Variant("Nothing", [tag |-> "UNIT"])

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Bool);
*)
log_kernel_starts_with_snap(log_kernel_area_782) ==
  Len(log_kernel_area_782) > 0
    /\ (CASE VariantTag(log_kernel_area_782[(0 + 1)]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
        *)
        __QUINT_LAMBDA1(log_kernel___776) == TRUE
        IN
        __QUINT_LAMBDA1(VariantGetUnsafe("Snap", log_kernel_area_782[(0 + 1)]))
      [] VariantTag(log_kernel_area_782[(0 + 1)]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
        *)
        __QUINT_LAMBDA2(log_kernel___779) == FALSE
        IN
        __QUINT_LAMBDA2(VariantGetUnsafe("Stored", log_kernel_area_782[(0 + 1)])))

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_commits_of(log_kernel_area_759) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA5(log_kernel_commits_757, log_kernel_entry_757) ==
    CASE VariantTag(log_kernel_entry_757) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA3(log_kernel_commit_752) ==
          Append(log_kernel_commits_757, log_kernel_commit_752)
        IN
        __QUINT_LAMBDA3(VariantGetUnsafe("Stored", log_kernel_entry_757))
      [] VariantTag(log_kernel_entry_757) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
        *)
        __QUINT_LAMBDA4(log_kernel___755) == log_kernel_commits_757
        IN
        __QUINT_LAMBDA4(VariantGetUnsafe("Snap", log_kernel_entry_757))
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA5, <<>>, log_kernel_area_759)

(*
  @type: ((Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_snap_list(log_kernel_area_801) ==
  CASE VariantTag(log_kernel_area_801[(0 + 1)]) = "Snap"
      -> LET (*
        @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA6(log_kernel_list_796) == log_kernel_list_796
      IN
      __QUINT_LAMBDA6(VariantGetUnsafe("Snap", log_kernel_area_801[(0 + 1)]))
    [] VariantTag(log_kernel_area_801[(0 + 1)]) = "Stored"
      -> LET (*
        @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
      *)
      __QUINT_LAMBDA7(log_kernel___799) == <<>>
      IN
      __QUINT_LAMBDA7(VariantGetUnsafe("Stored", log_kernel_area_801[(0 + 1)]))

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
log_kernel_Follower == Variant("Follower", [tag |-> "UNIT"])

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
*)
log_kernel_contains_commit(log_kernel_log_886, log_kernel_commit_886) ==
  LET (*
    @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
  *)
  __QUINT_LAMBDA11(log_kernel_found_884, log_kernel_each_884) ==
    log_kernel_found_884 \/ log_kernel_each_884 = log_kernel_commit_886
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA11, FALSE, log_kernel_log_886)

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Str) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_with_key(log_kernel_log_904, log_kernel_key_904) ==
  LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA14(__quint_var2, __QUINT_LAMBDA13) ==
    IF LET (*
      @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
    *)
    __QUINT_LAMBDA12(log_kernel_commit_902) ==
      log_kernel_commit_902["key"] = log_kernel_key_904
    IN
    __QUINT_LAMBDA12(__QUINT_LAMBDA13)
    THEN Append(__quint_var2, __QUINT_LAMBDA13)
    ELSE __quint_var2
  IN
  ApaFoldSeqLeft(__QUINT_LAMBDA14, <<>>, log_kernel_log_904)

(*
  @type: ((Str) => Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }));
*)
log_kernel_Move(log_kernel___MoveParam_600) ==
  Variant("Move", log_kernel___MoveParam_600)

(*
  @type: ((b) => Nothing({ tag: Str }) | Some(b));
*)
log_kernel_Some(log_kernel___SomeParam_553) ==
  Variant("Some", log_kernel___SomeParam_553)

(*
  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_Stored(log_kernel___StoredParam_660) ==
  Variant("Stored", log_kernel___StoredParam_660)

(*
  @type: (() => Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }));
*)
log_kernel_Recovering == Variant("Recovering", [tag |-> "UNIT"])

(*
  @type: (() => Int);
*)
log_kernel_MAX_TIME == 0

(*
  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_Snap(log_kernel___SnapParam_654) ==
  Variant("Snap", log_kernel___SnapParam_654)

(*
  @type: (() => (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }));
*)
log_kernel_nodes == log_kernel_state["nodes"]

(*
  @type: (() => Str);
*)
log_kernel_REMOVED == RULE_REMOVED

(*
  @type: (() => (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))));
*)
log_kernel_areas == log_kernel_state["areas"]

(*
  @type: (() => Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }));
*)
log_kernel_answers == log_kernel_state["answers"]

(*
  @type: (() => { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
*)
log_kernel_late_writes == log_kernel_state["late_writes"]

(*
  @type: (() => Int);
*)
log_kernel_store_epoch == log_kernel_state["store_epoch"]

(*
  @type: (() => Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }));
*)
log_kernel_wire == log_kernel_state["wire"]

(*
  @type: (() => Set(Str));
*)
log_kernel_NODES == NODE_NAMES

(*
  @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
*)
log_kernel_NEW_NODE ==
  [role |-> log_kernel_Follower,
    epoch |-> 0,
    view |-> <<>>,
    in_flight |-> log_kernel_Nothing,
    loaded |-> FALSE,
    next_due |-> log_kernel_Nothing]

(*
  @type: (() => Int);
*)
log_kernel_now == log_kernel_state["now"]

(*
  @type: (() => Int);
*)
log_kernel_MAX_STEALS == STEALS

(*
  @type: (() => Int);
*)
log_kernel_MAX_CRASHES == CRASHES

(*
  @type: ((Str) => Bool);
*)
log_kernel_serving(log_kernel_n_949) ==
  (log_kernel_nodes)[log_kernel_n_949]["role"] = log_kernel_Holder
    /\ (log_kernel_nodes)[log_kernel_n_949]["loaded"]
    /\ (log_kernel_nodes)[log_kernel_n_949]["in_flight"] = log_kernel_Nothing

(*
  @type: ((Str) => Bool);
*)
log_kernel_removed(log_kernel_rule_542) ==
  log_kernel_REMOVED = log_kernel_rule_542

(*
  @type: (() => Bool);
*)
one_holder_per_actor_and_epoch ==
  \A a_300 \in NODE_NAMES:
    \A b_298 \in NODE_NAMES:
      (a_300 /= b_298
          /\ (log_kernel_nodes)[a_300]["role"] /= log_kernel_Follower)
        /\ (log_kernel_nodes)[b_298]["role"] /= log_kernel_Follower
        => (log_kernel_nodes)[a_300]["epoch"]
          /= (log_kernel_nodes)[b_298]["epoch"]

(*
  @type: (() => Bool);
*)
a_repeat_gets_its_first_receipt ==
  \A answer_350 \in log_kernel_answers:
    answer_350["asked"] = answer_350["commit"]["effect"]

(*
  @type: (() => Bool);
*)
witness_two_nodes_hold_at_once ==
  ~(\E a_379 \in NODE_NAMES:
    \E b_377 \in NODE_NAMES:
      (a_379 /= b_377
          /\ (log_kernel_nodes)[a_379]["role"] /= log_kernel_Follower)
        /\ (log_kernel_nodes)[b_377]["role"] /= log_kernel_Follower)

(*
  @type: (() => Bool);
*)
witness_a_write_lands_after_replacement ==
  (log_kernel_late_writes)["after_replacement"] = {}

(*
  @type: (() => Bool);
*)
witness_the_fence_holds_an_answer_back ==
  ~(\E n_418 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (log_kernel_nodes)[n_418]
    IN
    CASE VariantTag((me)["in_flight"]) = "Nothing"
        -> LET (*
          @type: (({ tag: Str }) => Bool);
        *)
        __QUINT_LAMBDA15(id__412) == FALSE
        IN
        __QUINT_LAMBDA15(VariantGetUnsafe("Nothing", (me)["in_flight"]))
      [] VariantTag((me)["in_flight"]) = "Some"
        -> LET (*
          @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
        *)
        __QUINT_LAMBDA16(part_415) ==
          (me)["epoch"] < log_kernel_store_epoch
            /\ part_415["position"] < Len((log_kernel_areas)[part_415["epoch"]])
        IN
        __QUINT_LAMBDA16(VariantGetUnsafe("Some", (me)["in_flight"])))

(*
  @type: (() => Bool);
*)
witness_an_answer_outlives_a_takeover ==
  ~(\E n_463 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (log_kernel_nodes)[n_463]
    IN
    ((me)["role"] = log_kernel_Holder /\ (me)["epoch"] = log_kernel_store_epoch)
      /\ (\E answer_459 \in log_kernel_answers:
        answer_459["commit"]["epoch"] < (me)["epoch"]
          /\ log_kernel_contains_commit((me)["view"], answer_459["commit"])))

(*
  @type: ((Str, { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => Bool);
*)
log_kernel_stage(log_kernel_n_993, log_kernel_memory_993, log_kernel_entry_993) ==
  LET (*
    @type: (() => { entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int });
  *)
  log_kernel_part ==
    [epoch |-> log_kernel_memory_993["epoch"],
      position |-> Len((log_kernel_areas)[log_kernel_memory_993["epoch"]]),
      entry |-> log_kernel_entry_993]
  IN
  log_kernel_state'
    := [
      [
        log_kernel_state EXCEPT
          !["nodes"] =
            [
              (log_kernel_nodes) EXCEPT
                ![log_kernel_n_993] =
                  [
                    log_kernel_memory_993 EXCEPT
                      !["in_flight"] = log_kernel_Some((log_kernel_part))
                  ]
            ]
      ] EXCEPT
        !["wire"] = log_kernel_wire \union {(log_kernel_part)}
    ]

(*
  @type: ((Str) => Bool);
*)
log_kernel_holds_current_epoch(log_kernel_n_924) ==
  (log_kernel_nodes)[log_kernel_n_924]["role"] /= log_kernel_Follower
    /\ (log_kernel_nodes)[log_kernel_n_924]["epoch"] = log_kernel_store_epoch

(*
  @type: ((Str) => Bool);
*)
log_kernel_crash(log_kernel_n_1363) ==
  log_kernel_now <= log_kernel_MAX_TIME
    /\ (log_kernel_nodes)[log_kernel_n_1363]["role"] /= log_kernel_Follower
    /\ log_kernel_state["crashes"] < log_kernel_MAX_CRASHES
    /\ log_kernel_state'
      := [
        [
          log_kernel_state EXCEPT
            !["nodes"] =
              [
                (log_kernel_nodes) EXCEPT
                  ![log_kernel_n_1363] = log_kernel_NEW_NODE
              ]
        ] EXCEPT
          !["crashes"] = log_kernel_state["crashes"] + 1
      ]

(*
  @type: (() => Bool);
*)
log_kernel_init ==
  log_kernel_state
    = [store_epoch |-> 0,
      areas |->
        [
          log_kernel___1377 \in
            0 .. (1 + log_kernel_MAX_CRASHES) + log_kernel_MAX_STEALS |->
            <<>>
        ],
      nodes |->
        [ log_kernel___1383 \in log_kernel_NODES |-> log_kernel_NEW_NODE ],
      wire |-> {},
      now |-> 0,
      answers |-> {},
      late_writes |-> [after_replacement |-> {}, after_takeover |-> {}],
      crashes |-> 0,
      steals |-> 0]

(*
  @type: ((Str) => Bool);
*)
unload(n_198) ==
  log_kernel_serving(n_198)
    /\ log_kernel_state'
      := [
        log_kernel_state EXCEPT
          !["nodes"] =
            LET (*
              @type: (() => (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }));
            *)
            __quint_var0 == log_kernel_nodes
            IN
            [
              (__quint_var0) EXCEPT
                ![n_198] =
                  LET (*
                    @type: (({ epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
                  *)
                  __QUINT_LAMBDA0(me_191) ==
                    [
                      [ me_191 EXCEPT !["view"] = <<>> ] EXCEPT
                        !["loaded"] = FALSE
                    ]
                  IN
                  __QUINT_LAMBDA0((__quint_var0)[n_198])
            ]
      ]

(*
  @type: (((Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })))) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_restore(log_kernel_all_areas_862) ==
  LET (*
    @type: (() => Set(Int));
  *)
  log_kernel_snapped ==
    {
      log_kernel_e_817 \in DOMAIN log_kernel_all_areas_862:
        log_kernel_starts_with_snap(log_kernel_all_areas_862[log_kernel_e_817])
    }
  IN
  IF log_kernel_snapped = {}
  THEN <<>>
  ELSE IF log_kernel_removed("RESTORE-NEWEST")
  THEN LET (*
    @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), Int) => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  __QUINT_LAMBDA8(log_kernel_commits_836, log_kernel_e_836) ==
    log_kernel_commits_836
      \o log_kernel_commits_of(log_kernel_all_areas_862[log_kernel_e_836])
  IN
  ApaFoldSet(__QUINT_LAMBDA8, <<>>, (log_kernel_snapped))
  ELSE LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  log_kernel_newest_area ==
    log_kernel_all_areas_862[
      LET (*
        @type: ((Int, Int) => Int);
      *)
      __QUINT_LAMBDA9(log_kernel_a_849, log_kernel_b_849) ==
        IF log_kernel_a_849 > log_kernel_b_849
        THEN log_kernel_a_849
        ELSE log_kernel_b_849
      IN
      ApaFoldSet(__QUINT_LAMBDA9, 0, (log_kernel_snapped))
    ]
  IN
  log_kernel_snap_list((log_kernel_newest_area))
    \o log_kernel_commits_of((log_kernel_newest_area))

(*
  @type: (() => Bool);
*)
witness_a_repeat_reaches_the_new_holder ==
  ~(\E n_501 \in NODE_NAMES:
    LET (*
      @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
    *)
    me == (log_kernel_nodes)[n_501]
    IN
    (log_kernel_serving(n_501) /\ (me)["epoch"] = log_kernel_store_epoch)
      /\ LET (*
        @type: ((Bool, { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => Bool);
      *)
      __QUINT_LAMBDA17(found_497, commit_497) ==
        found_497 \/ commit_497["epoch"] < (me)["epoch"]
      IN
      ApaFoldSeqLeft(__QUINT_LAMBDA17, FALSE, (me)["view"]))

(*
  @type: ((Str, Str, Str) => Bool);
*)
request(n_173, key_173, move_173) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  me == (log_kernel_nodes)[n_173]
  IN
  LET (*
    @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  first_commit == log_kernel_with_key((me)["view"], key_173)
  IN
  log_kernel_serving(n_173)
    /\ (IF Len((first_commit)) > 0 /\ ~(log_kernel_removed("G-DEDUP"))
    THEN (log_kernel_removed("G-FP")
        \/ (first_commit)[(0 + 1)]["effect"] = log_kernel_Move(move_173))
      /\ (log_kernel_removed("G-RECHECK-REPEAT")
        \/ (me)["epoch"] = log_kernel_store_epoch)
      /\ log_kernel_state'
        := [
          log_kernel_state EXCEPT
            !["answers"] =
              log_kernel_answers
                \union {[asked |-> log_kernel_Move(move_173),
                  commit |-> (first_commit)[(0 + 1)]]}
        ]
    ELSE log_kernel_stage(n_173, (me), (log_kernel_Stored([epoch |->
        (me)["epoch"],
      key |-> key_173,
      effect |-> log_kernel_Move(move_173)]))))

(*
  @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }, { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => Bool);
*)
log_kernel_store_receive(log_kernel_part_1200, log_kernel_late_writes_after_1200) ==
  LET (*
    @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
  *)
  log_kernel_area == (log_kernel_areas)[log_kernel_part_1200["epoch"]]
  IN
  (log_kernel_removed("G-POS")
      \/ log_kernel_part_1200["position"] = Len((log_kernel_area)))
    /\ log_kernel_state'
      := [
        [
          log_kernel_state EXCEPT
            !["areas"] =
              [
                (log_kernel_areas) EXCEPT
                  ![log_kernel_part_1200["epoch"]] =
                    Append((log_kernel_area), log_kernel_part_1200["entry"])
              ]
        ] EXCEPT
          !["late_writes"] = log_kernel_late_writes_after_1200
      ]

(*
  @type: ((Str, Int) => Bool);
*)
log_kernel_take_the_next_epoch(log_kernel_n_1049, log_kernel_steals_after_1049) ==
  LET (*
    @type: (() => Int);
  *)
  log_kernel_new_epoch ==
    IF log_kernel_removed("G-BUMP")
    THEN log_kernel_store_epoch
    ELSE log_kernel_store_epoch + 1
  IN
  ~(log_kernel_holds_current_epoch(log_kernel_n_1049))
    /\ log_kernel_state'
      := [
        [
          [ log_kernel_state EXCEPT !["store_epoch"] = log_kernel_new_epoch ] EXCEPT
            !["nodes"] =
              [
                (log_kernel_nodes) EXCEPT
                  ![log_kernel_n_1049] =
                    [
                      [
                        (log_kernel_NEW_NODE) EXCEPT
                          !["role"] = log_kernel_Recovering
                      ] EXCEPT
                        !["epoch"] = log_kernel_new_epoch
                    ]
              ]
        ] EXCEPT
          !["steals"] = log_kernel_steals_after_1049
      ]

(*
  @type: ((Str) => Bool);
*)
log_kernel_recheck(log_kernel_n_1326) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  log_kernel_me == (log_kernel_nodes)[log_kernel_n_1326]
  IN
  CASE VariantTag((log_kernel_me)["in_flight"]) = "Nothing"
      -> LET (*
        @type: (({ tag: Str }) => Bool);
      *)
      __QUINT_LAMBDA20(log_kernel___1320) ==
        FALSE /\ log_kernel_state' := log_kernel_state
      IN
      __QUINT_LAMBDA20(VariantGetUnsafe("Nothing", (log_kernel_me)["in_flight"]))
    [] VariantTag((log_kernel_me)["in_flight"]) = "Some"
      -> LET (*
        @type: (({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) => Bool);
      *)
      __QUINT_LAMBDA23(log_kernel_part_1323) ==
        LET (*
          @type: (() => Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })));
        *)
        log_kernel_area == (log_kernel_areas)[log_kernel_part_1323["epoch"]]
        IN
        (log_kernel_removed("G-ACK")
            \/ (log_kernel_part_1323["position"] < Len((log_kernel_area))
              /\ (log_kernel_area)[(log_kernel_part_1323["position"] + 1)]
                = log_kernel_part_1323["entry"]))
          /\ ((log_kernel_removed("G-RECHECK")
              \/ (log_kernel_me)["epoch"] = log_kernel_store_epoch)
            \/ (log_kernel_removed("G-RECHECK-PAST-3")
              /\ (log_kernel_me)["epoch"] >= 3))
          /\ log_kernel_state'
            := (CASE VariantTag(log_kernel_part_1323["entry"]) = "Snap"
                -> LET (*
                  @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA21(log_kernel___1309) ==
                  [
                    log_kernel_state EXCEPT
                      !["nodes"] =
                        [
                          (log_kernel_nodes) EXCEPT
                            ![log_kernel_n_1326] =
                              [
                                [
                                  [
                                    (log_kernel_me) EXCEPT
                                      !["role"] = log_kernel_Holder
                                  ] EXCEPT
                                    !["in_flight"] = log_kernel_Nothing
                                ] EXCEPT
                                  !["loaded"] = TRUE
                              ]
                        ]
                  ]
                IN
                __QUINT_LAMBDA21(VariantGetUnsafe("Snap", log_kernel_part_1323[
                  "entry"
                ]))
              [] VariantTag(log_kernel_part_1323["entry"]) = "Stored"
                -> LET (*
                  @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { answers: Set({ asked: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), commit: { effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str } }), areas: (Int -> Seq(Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }))), crashes: Int, late_writes: { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }, nodes: (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }), now: Int, steals: Int, store_epoch: Int, wire: Set({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }) });
                *)
                __QUINT_LAMBDA22(log_kernel_commit_1312) ==
                  [
                    [
                      log_kernel_state EXCEPT
                        !["nodes"] =
                          [
                            (log_kernel_nodes) EXCEPT
                              ![log_kernel_n_1326] =
                                [
                                  [
                                    (log_kernel_me) EXCEPT
                                      !["view"] =
                                        Append((log_kernel_me)["view"], log_kernel_commit_1312)
                                  ] EXCEPT
                                    !["in_flight"] = log_kernel_Nothing
                                ]
                          ]
                    ] EXCEPT
                      !["answers"] =
                        log_kernel_answers
                          \union {[asked |-> log_kernel_commit_1312["effect"],
                            commit |-> log_kernel_commit_1312]}
                  ]
                IN
                __QUINT_LAMBDA22(VariantGetUnsafe("Stored", log_kernel_part_1323[
                  "entry"
                ])))
      IN
      __QUINT_LAMBDA23(VariantGetUnsafe("Some", (log_kernel_me)["in_flight"]))

(*
  @type: (() => Bool);
*)
q_init == log_kernel_init

(*
  @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
*)
log_kernel_restored == log_kernel_restore((log_kernel_areas))

(*
  @type: (() => Bool);
*)
store_receive_noting_late_writes ==
  \E part \in log_kernel_wire:
    LET (*
      @type: (() => Bool);
    *)
    a_newer_snap_is_stored ==
      \E e_44 \in DOMAIN log_kernel_areas:
        e_44 > part["epoch"]
          /\ log_kernel_starts_with_snap((log_kernel_areas)[e_44])
    IN
    log_kernel_store_receive(part, (CASE VariantTag(part["entry"]) = "Snap"
        -> LET (*
          @type: ((Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) => { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
        *)
        __QUINT_LAMBDA18(id__83) == log_kernel_late_writes
        IN
        __QUINT_LAMBDA18(VariantGetUnsafe("Snap", part["entry"]))
      [] VariantTag(part["entry"]) = "Stored"
        -> LET (*
          @type: (({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) => { after_replacement: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), after_takeover: Set({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
        *)
        __QUINT_LAMBDA19(commit_86) ==
          [after_replacement |->
              IF a_newer_snap_is_stored
              THEN (log_kernel_late_writes)["after_replacement"]
                \union {commit_86}
              ELSE (log_kernel_late_writes)["after_replacement"],
            after_takeover |->
              IF log_kernel_store_epoch > part["epoch"]
              THEN (log_kernel_late_writes)["after_takeover"] \union {commit_86}
              ELSE (log_kernel_late_writes)["after_takeover"]]
        IN
        __QUINT_LAMBDA19(VariantGetUnsafe("Stored", part["entry"]))))

(*
  @type: ((Str) => Bool);
*)
log_kernel_acquire_lost_actor(log_kernel_n_1067) ==
  ~(\E log_kernel_other_1058 \in log_kernel_NODES:
      log_kernel_holds_current_epoch(log_kernel_other_1058))
    /\ log_kernel_take_the_next_epoch(log_kernel_n_1067, log_kernel_state[
      "steals"
    ])

(*
  @type: ((Str) => Bool);
*)
log_kernel_steal(log_kernel_n_1094) ==
  log_kernel_now <= log_kernel_MAX_TIME
    /\ (\E log_kernel_other_1079 \in log_kernel_NODES:
      log_kernel_holds_current_epoch(log_kernel_other_1079))
    /\ log_kernel_state["steals"] < log_kernel_MAX_STEALS
    /\ log_kernel_take_the_next_epoch(log_kernel_n_1094, (log_kernel_state[
      "steals"
    ]
      + 1))

(*
  @type: ((Str) => Bool);
*)
load(n_234) ==
  (log_kernel_nodes)[n_234]["role"] = log_kernel_Holder
    /\ ~((log_kernel_nodes)[n_234]["loaded"])
    /\ log_kernel_state'
      := [
        log_kernel_state EXCEPT
          !["nodes"] =
            LET (*
              @type: (() => (Str -> { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }));
            *)
            __quint_var1 == log_kernel_nodes
            IN
            [
              (__quint_var1) EXCEPT
                ![n_234] =
                  LET (*
                    @type: (({ epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) }) => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
                  *)
                  __QUINT_LAMBDA10(me_227) ==
                    [
                      [ me_227 EXCEPT !["view"] = log_kernel_restored ] EXCEPT
                        !["loaded"] = TRUE
                    ]
                  IN
                  __QUINT_LAMBDA10((__quint_var1)[n_234])
            ]
      ]

(*
  @type: (() => Bool);
*)
an_answered_commit_survives_every_later_restore ==
  \A answer_311 \in log_kernel_answers:
    log_kernel_contains_commit((log_kernel_restored), answer_311["commit"])

(*
  @type: (() => Bool);
*)
a_replaced_holders_unanswered_write_never_becomes_visible ==
  \A commit_323 \in (log_kernel_late_writes)["after_replacement"]:
    ~(log_kernel_contains_commit((log_kernel_restored), commit_323))

(*
  @type: (() => Bool);
*)
one_commit_per_key ==
  \A key_335 \in KEYS:
    Len((log_kernel_with_key((log_kernel_restored), key_335))) <= 1

(*
  @type: (() => Bool);
*)
a_write_after_the_takeover_never_becomes_visible ==
  \A commit_521 \in (log_kernel_late_writes)["after_takeover"]:
    ~(log_kernel_contains_commit((log_kernel_restored), commit_521))

(*
  @type: ((Str) => Bool);
*)
log_kernel_recover(log_kernel_n_1158) ==
  LET (*
    @type: (() => { epoch: Int, in_flight: Nothing({ tag: Str }) | Some({ entry: Snap(Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str })) | Stored({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }), epoch: Int, position: Int }), loaded: Bool, next_due: Nothing({ tag: Str }) | Some(Int), role: Follower({ tag: Str }) | Holder({ tag: Str }) | Recovering({ tag: Str }), view: Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }) });
  *)
  log_kernel_me == (log_kernel_nodes)[log_kernel_n_1158]
  IN
  LET (*
    @type: (() => Seq({ effect: Arm({ due: Int, timer: Str }) | Cancel(Str) | Fire({ at: Int, timer: Str }) | FireRetry({ at: Int, timer: Str }) | GiveUp({ at: Int, timer: Str }) | Move(Str) | Replace({ due: Int, old: Str, timer: Str }), epoch: Int, key: Str }));
  *)
  log_kernel_view ==
    IF log_kernel_removed("G-LOAD")
    THEN (log_kernel_me)["view"]
    ELSE log_kernel_restored
  IN
  (log_kernel_me)["role"] = log_kernel_Recovering
    /\ (log_kernel_me)["in_flight"] = log_kernel_Nothing
    /\ (log_kernel_me)["epoch"] = log_kernel_store_epoch
    /\ (IF log_kernel_removed("SNAP-FIRST")
    THEN log_kernel_state'
      := [
        log_kernel_state EXCEPT
          !["nodes"] =
            [
              (log_kernel_nodes) EXCEPT
                ![log_kernel_n_1158] =
                  [
                    [
                      [ (log_kernel_me) EXCEPT !["role"] = log_kernel_Holder ] EXCEPT
                        !["view"] = log_kernel_view
                    ] EXCEPT
                      !["loaded"] = TRUE
                  ]
            ]
      ]
    ELSE log_kernel_stage(log_kernel_n_1158, [
      (log_kernel_me) EXCEPT
        !["view"] = log_kernel_view
    ], (log_kernel_Snap((log_kernel_view)))))

(*
  @type: (() => Bool);
*)
log_kernel_kernel_step ==
  \E log_kernel_n \in log_kernel_NODES:
    log_kernel_acquire_lost_actor(log_kernel_n)
      \/ log_kernel_steal(log_kernel_n)
      \/ log_kernel_recover(log_kernel_n)
      \/ log_kernel_recheck(log_kernel_n)
      \/ log_kernel_crash(log_kernel_n)

(*
  @type: (() => Bool);
*)
step ==
  store_receive_noting_late_writes
    \/ log_kernel_kernel_step
    \/ (\E n \in NODE_NAMES:
      unload(n)
        \/ load(n)
        \/ (\E key \in KEYS: \E move \in MOVES: request(n, key, move)))

(*
  @type: (() => Bool);
*)
q_step == step

================================================================================
