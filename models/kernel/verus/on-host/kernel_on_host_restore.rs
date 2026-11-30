// The host's restore, for any size: what the proof's `take_over` rests on, from the host's own files.
//
// WHY THIS FILE. kernel_on_host_proof.rs takes three host facts as given in its `take_over`: a restore is a
// whole prefix of some holder's history, it holds the owner's durable part, and a replaced holder's late
// write can be in it. This file builds those facts from what the host does with its files, so a takeover is
// not read as one atomic step: a claim is one conditional write on the epoch record, a listing comes later,
// the first snapshot lands later still, and a replaced holder's write can land at any time in between.
// `barrier-on-host/DESIGN.md` section 8 asked whether the proof covers that. It does, by this file, and only
// since the proof's `take_over` may read a replaced holder (see "the reading that fails").
//
// THE HOST HERE, for one actor and for any number of epochs, holders and writes.
//   epoch        the epoch record. A claim moves it on (G-BUMP).
//   areas[g]     what holder g listed, its first snapshot once that is stored, its writes in order, how many
//                have landed (G-POS: the store takes only the next, so an area has no hole), and its own
//                cached snapshot, its copy and how far it is compacted, each by position in its history.
//   restore      the newest area whose first snapshot is stored: its list, and the writes that have landed.
// A write is named by its Entry, the holder that wrote it and its place, so a property can say whose it is.
// The proof's Commit is an Entry read through `commit_of`: an arbitrary function, since nothing here reads one.
//
// WHAT IS PROVEN, with `verus --no-cheating`, for every run of any length (theorem_every_run):
//   SC-5r    every answered write is in every later restore     an_answered_write_is_in_every_restore
//   SC-2r    no restore after a later holder's first snapshot   a_write_stored_after_a_later_snapshot_is_never_restored
//            holds what a replaced holder stored after that
//   F-H1     a restore is a whole prefix, with no hole          a_restore_is_a_whole_prefix
//   F-L3     a restore reads no deleted area, and a snapshot    a_restore_reads_no_deleted_area; a cached snapshot is in
//            belongs to its own area                            its own Area by the type, and only restore's area is read
//   S-LOG-10 what is compacted is behind the area's own         compaction_keeps_facts, over positions. The proof's own `Work` has
//            snapshot and in the copy                           the snapshot's state and the fold (every_move_stays_readable), and
//                                                               each listing meets its guards
//   the link  each listing meets `take_over`'s guards, and      theorem_a_listing_meets_take_overs_guards,
//             a passed check is the proof's owner               theorem_a_passed_check_is_the_owners
// So every run of this host maps to a run of the proof's host, one actor at a time: a claim, a first snapshot
// and a landing are no step there; a listing is `take_over`, from the newest area with a stored snapshot; a
// passed check is `make_durable` then `release`; a handler is `run_handler`. That mapping is written here as its
// guards, not as a theorem over the proof's whole State.
//
// THE READING THAT FAILS. Reading the old `take_over` (a restore reads only the current owner) as "the listing of the
// owner whose first snapshot gets stored" is false. Two owners can have listed before either snapshot lands, and the
// lower one's can land first: witness_a_restore_shrinks_then_grows. A restore then reads a replaced holder's area
// after another holder's snapshot was stored, so no one history runs through both. No reply can have left in between,
// since the check of a holder whose snapshot landed after a later claim fails, which is why the fact that matters is the
// durable part (`g_restore_holds_what_is_durable`). The log model reaches the same state at `default` (W-regrown).
//
// WHAT THIS DOES NOT SAY. That the pinned runtime does this: its files, claim and listing are the seam's reading, and
// S-LOG-06's kit shows them. A listing here sees every file stored before it began, and the store's writes are atomic.

#[path = "kernel_on_host_proof.rs"]
pub mod kernel_on_host_proof;

use vstd::prelude::*;
use kernel_on_host_proof::*;

verus! {

/// A write: the holder that wrote it and its place in that holder's area.
pub struct Entry { pub holder: nat, pub place: nat }

/// One holder's files and what its handlers wrote. `written` counts writes made, stored or not: a handler
/// reads them all (F-H3). `stored` counts those that landed. `cached`, `copied` and `compacted` are positions in its
/// history: a new holder's first snapshot covers all it listed, and it takes its copy and what is compacted from the area it read.
pub struct Area {
    pub list: Seq<Entry>,
    pub snapshot_stored: bool,
    pub written: nat,
    pub stored: nat,
    pub cached: nat,
    pub copied: nat,
    pub compacted: nat,
    pub deleted: bool,
}

/// The actor on the host. `epoch` and `areas` are concrete. The rest is ghost: `newest` is the newest area with a
/// stored first snapshot, which a restore finds by listing; `top` is the newest holder to have listed, the
/// proof's owner; `checked` is the last holder whose reply check passed; `durable` is how much of its history
/// those checks covered; `late` holds each write that landed behind a later holder's stored first snapshot.
pub struct Host {
    pub epoch: nat,
    pub areas: Map<nat, Area>,
    pub newest: nat,
    pub top: nat,
    pub checked: nat,
    pub durable: nat,
    pub late: Set<Entry>,
}

pub open spec fn writes_of(holder: nat, count: nat) -> Seq<Entry> {
    Seq::new(count, |i: int| Entry { holder, place: i as nat })
}

/// What holder g's handlers read and extend.
pub open spec fn history(h: Host, g: nat) -> Seq<Entry> {
    h.areas[g].list + writes_of(g, h.areas[g].written)
}

/// `restore(a)` of 4.9: the list of the newest area with a stored first snapshot, then what landed after it.
pub open spec fn restore(h: Host) -> Seq<Entry> {
    h.areas[h.newest].list + writes_of(h.newest, h.areas[h.newest].stored)
}

pub open spec fn empty_area(list: Seq<Entry>) -> Area {
    Area { list, snapshot_stored: false, written: 0, stored: 0, cached: list.len(), copied: 0, compacted: 0, deleted: false }
}

/// 3.9: holder 0 starts with an empty stored snapshot.
pub open spec fn start() -> Host {
    Host {
        epoch: 0,
        areas: Map::empty().insert(0nat, Area { snapshot_stored: true, ..empty_area(Seq::empty()) }),
        newest: 0,
        top: 0,
        checked: 0,
        durable: 0,
        late: Set::empty(),
    }
}

pub open spec fn max_of(x: nat, y: nat) -> nat {
    if x >= y { x } else { y }
}

// =====================================================================================
// The host's steps
// =====================================================================================

/// Acquire: one conditional write on the epoch record (G-BUMP). It lists nothing.
pub open spec fn claim(h: Host) -> Host {
    Host { epoch: h.epoch + 1, ..h }
}

/// Recover, G-LOAD: holder g has claimed, and lists what a restore reads. It may have been replaced meanwhile.
pub open spec fn can_list(h: Host, g: nat) -> bool {
    g <= h.epoch && !h.areas.contains_key(g)
}

pub open spec fn listed(h: Host, g: nat) -> Host {
    let read = h.areas[h.newest];
    Host { areas: h.areas.insert(g, Area { copied: read.copied, compacted: read.compacted, ..empty_area(restore(h)) }), top: max_of(h.top, g), ..h }
}

/// The first snapshot lands. It can land any time after the listing.
pub open spec fn can_store_snapshot(h: Host, g: nat) -> bool {
    h.areas.contains_key(g)
}

pub open spec fn snapshot_landed(h: Host, g: nat) -> Host {
    Host { areas: h.areas.insert(g, Area { snapshot_stored: true, ..h.areas[g] }), newest: max_of(h.newest, g), ..h }
}

/// A handler writes: a holder that may have been replaced, once its own first snapshot is stored.
pub open spec fn can_write(h: Host, g: nat) -> bool {
    h.areas.contains_key(g) && h.areas[g].snapshot_stored
}

pub open spec fn wrote(h: Host, g: nat) -> Host {
    Host { areas: h.areas.insert(g, Area { written: h.areas[g].written + 1, ..h.areas[g] }), ..h }
}

/// StoreReceive: the next write lands in its own area, whatever the epoch (G-POS). Behind a later holder's stored
/// first snapshot it is late: this is what SC-2r says no restore holds.
pub open spec fn can_land(h: Host, g: nat) -> bool {
    h.areas.contains_key(g) && h.areas[g].snapshot_stored && h.areas[g].stored < h.areas[g].written
}

pub open spec fn landed(h: Host, g: nat) -> Host {
    Host {
        areas: h.areas.insert(g, Area { stored: h.areas[g].stored + 1, ..h.areas[g] }),
        late: if g < h.newest { h.late.insert(Entry { holder: g, place: h.areas[g].stored }) } else { h.late },
        ..h
    }
}

/// Recheck, G-RECHECK: a read of the epoch record, begun once everything the reply read or wrote is stored, finds
/// g's own epoch. So the reply leaves, and what it rests on becomes durable.
pub open spec fn can_check(h: Host, g: nat, reads: nat) -> bool {
    &&& g == h.epoch
    &&& h.areas.contains_key(g)
    &&& h.areas[g].snapshot_stored
    &&& reads <= h.areas[g].list.len() + h.areas[g].stored
}

pub open spec fn checked(h: Host, g: nat, reads: nat) -> Host {
    Host { checked: g, durable: max_of(h.durable, reads), ..h }
}

/// Snapshot, 4.7: a cached snapshot of a stored prefix, in the holder's own area, whoever may have replaced it.
pub open spec fn can_cache(h: Host, g: nat, j: nat) -> bool {
    h.areas.contains_key(g) && j <= h.areas[g].list.len() + h.areas[g].stored
}

pub open spec fn cached(h: Host, g: nat, j: nat) -> Host {
    Host { areas: h.areas.insert(g, Area { cached: max_of(h.areas[g].cached, j), ..h.areas[g] }), ..h }
}

/// Ship, 4.7: the copy gets a stored prefix of the area.
pub open spec fn copied(h: Host, g: nat, j: nat) -> Host {
    Host { areas: h.areas.insert(g, Area { copied: max_of(h.areas[g].copied, j), ..h.areas[g] }), ..h }
}

/// Compact, 4.7, G-SNAPCOVER: only behind the area's own snapshot and the copy.
pub open spec fn can_compact(h: Host, g: nat, j: nat) -> bool {
    h.areas.contains_key(g) && j <= h.areas[g].cached && j <= h.areas[g].copied
}

pub open spec fn compacted(h: Host, g: nat, j: nat) -> Host {
    Host { areas: h.areas.insert(g, Area { compacted: max_of(h.areas[g].compacted, j), ..h.areas[g] }), ..h }
}

/// G-SNAPCOVER across areas: an earlier area is deleted only behind a later holder's stored first snapshot.
pub open spec fn can_delete(h: Host, g: nat) -> bool {
    h.areas.contains_key(g) && g < h.newest
}

pub open spec fn deleted(h: Host, g: nat) -> Host {
    Host { areas: h.areas.insert(g, Area { deleted: true, ..h.areas[g] }), ..h }
}

pub enum Step {
    Claim,
    List(nat),
    StoreSnapshot(nat),
    Write(nat),
    Land(nat),
    Check(nat, nat),
    Cache(nat, nat),
    Copy(nat, nat),
    Compact(nat, nat),
    Delete(nat),
}

pub open spec fn enabled(h: Host, step: Step) -> bool {
    match step {
        Step::Claim => true,
        Step::List(g) => can_list(h, g),
        Step::StoreSnapshot(g) => can_store_snapshot(h, g),
        Step::Write(g) => can_write(h, g),
        Step::Land(g) => can_land(h, g),
        Step::Check(g, reads) => can_check(h, g, reads),
        Step::Cache(g, j) => can_cache(h, g, j),
        Step::Copy(g, j) => can_cache(h, g, j),
        Step::Compact(g, j) => can_compact(h, g, j),
        Step::Delete(g) => can_delete(h, g),
    }
}

pub open spec fn after(h: Host, step: Step) -> Host {
    match step {
        Step::Claim => claim(h),
        Step::List(g) => listed(h, g),
        Step::StoreSnapshot(g) => snapshot_landed(h, g),
        Step::Write(g) => wrote(h, g),
        Step::Land(g) => landed(h, g),
        Step::Check(g, reads) => checked(h, g, reads),
        Step::Cache(g, j) => cached(h, g, j),
        Step::Copy(g, j) => copied(h, g, j),
        Step::Compact(g, j) => compacted(h, g, j),
        Step::Delete(g) => deleted(h, g),
    }
}

// =====================================================================================
// The properties
// =====================================================================================

/// SC-5, as FENCE's row replaces it: what a passed check covered is in what a restore reads now, unchanged.
pub open spec fn an_answered_write_is_in_every_restore(h: Host) -> bool {
    &&& h.durable <= restore(h).len()
    &&& restore(h).take(h.durable as int) == history(h, h.checked).take(h.durable as int)
}

/// SC-2, as FENCE's row replaces it.
pub open spec fn a_write_stored_after_a_later_snapshot_is_never_restored(h: Host) -> bool {
    forall|i: int| 0 <= i < restore(h).len() ==> !h.late.contains(#[trigger] restore(h)[i])
}

/// F-H1: what a restore reads is a whole prefix of the history of the holder it reads.
pub open spec fn a_restore_is_a_whole_prefix(h: Host) -> bool {
    restore(h) == history(h, h.newest).take(restore(h).len() as int)
}

/// F-L3.
pub open spec fn a_restore_reads_no_deleted_area(h: Host) -> bool {
    !h.areas[h.newest].deleted
}

/// S-LOG-10, over positions: what is compacted is behind the area's own snapshot and in the copy.
pub open spec fn compaction_keeps_facts(h: Host) -> bool {
    forall|g: nat| #[trigger] h.areas.contains_key(g) ==> {
        &&& h.areas[g].compacted <= h.areas[g].cached <= h.areas[g].list.len() + h.areas[g].stored
        &&& h.areas[g].compacted <= h.areas[g].copied <= h.areas[g].list.len() + h.areas[g].stored
    }
}

pub open spec fn all_properties(h: Host) -> bool {
    &&& an_answered_write_is_in_every_restore(h)
    &&& a_write_stored_after_a_later_snapshot_is_never_restored(h)
    &&& a_restore_is_a_whole_prefix(h)
    &&& a_restore_reads_no_deleted_area(h)
    &&& compaction_keeps_facts(h)
}

// =====================================================================================
// The invariant
// =====================================================================================

pub open spec fn area_ok(h: Host, g: nat) -> bool {
    &&& g <= h.top
    &&& g <= h.epoch
    &&& h.areas[g].stored <= h.areas[g].written
    &&& (h.areas[g].snapshot_stored ==> g <= h.newest)
    &&& (h.areas[g].deleted ==> g < h.newest)
    &&& h.areas[g].compacted <= h.areas[g].cached <= h.areas[g].list.len() + h.areas[g].stored
    &&& h.areas[g].compacted <= h.areas[g].copied <= h.areas[g].list.len() + h.areas[g].stored
}

/// The durable part is in every area at or after the last holder whose check passed: within its list, or for that
/// holder itself within what landed. This is what keeps it in every later restore, since the newest area is
/// never older than a holder whose check passed.
pub open spec fn durable_part_agrees(h: Host, g: nat) -> bool {
    &&& h.durable <= h.areas[g].list.len() + (if g == h.checked { h.areas[g].stored } else { 0 })
    &&& history(h, g).take(h.durable as int) == history(h, h.checked).take(h.durable as int)
}

/// Every entry of a list landed before it was listed, so a write that lands later is in no list, and no list holds a late one.
pub open spec fn list_entry_ok(h: Host, e: Entry) -> bool {
    h.areas.contains_key(e.holder) && e.place < h.areas[e.holder].stored && !h.late.contains(e)
}

pub open spec fn inv(h: Host) -> bool {
    &&& h.areas.contains_key(h.newest) && h.areas.contains_key(h.top) && h.areas.contains_key(h.checked)
    &&& h.checked <= h.newest <= h.top
    &&& h.areas[h.newest].snapshot_stored && !h.areas[h.newest].deleted
    &&& h.areas[h.checked].snapshot_stored
    &&& forall|g: nat| #[trigger] h.areas.contains_key(g) ==> area_ok(h, g)
    &&& forall|g: nat| #[trigger] h.areas.contains_key(g) && g >= h.checked ==> durable_part_agrees(h, g)
    &&& forall|g: nat, i: int| #[trigger] h.areas.contains_key(g) && 0 <= i < h.areas[g].list.len() ==> list_entry_ok(h, #[trigger] h.areas[g].list[i])
    &&& forall|e: Entry| #[trigger] h.late.contains(e) ==> e.holder < h.newest
}

pub proof fn lemma_take_of_history(h: Host, g: nat, keep: nat)
    requires
        h.areas.contains_key(g),
        keep <= h.areas[g].list.len(),
    ensures
        history(h, g).take(keep as int) == h.areas[g].list.take(keep as int),
{
    assert(history(h, g).take(keep as int) =~= h.areas[g].list.take(keep as int));
}

/// What a restore reads is the start of the newest area's history.
pub proof fn lemma_restore_is_a_prefix(h: Host)
    requires
        h.areas.contains_key(h.newest),
        h.areas[h.newest].stored <= h.areas[h.newest].written,
    ensures
        restore(h).len() == h.areas[h.newest].list.len() + h.areas[h.newest].stored,
        restore(h) == history(h, h.newest).take(restore(h).len() as int),
{
    let a = h.areas[h.newest];
    assert(restore(h) =~= history(h, h.newest).take(restore(h).len() as int)) by {
        assert forall|i: int| #![auto] 0 <= i < restore(h).len() implies restore(h)[i] == history(h, h.newest).take(restore(h).len() as int)[i] by {
            if i >= a.list.len() {
                assert(writes_of(h.newest, a.stored)[i - a.list.len()] == writes_of(h.newest, a.written)[i - a.list.len()]);
            }
        }
    }
}

pub proof fn theorem_start()
    ensures
        inv(start()),
{
    let h = start();
    assert(h.areas.contains_key(0nat));
    assert(history(h, 0).take(0) =~= Seq::<Entry>::empty());
    assert forall|g: nat| #[trigger] h.areas.contains_key(g) && g >= h.checked implies durable_part_agrees(h, g) by {
        assert(g == 0);
    }
}

/// A claim moves only the epoch record.
pub proof fn lemma_claim(h: Host)
    requires
        inv(h),
    ensures
        inv(claim(h)),
{
    let h2 = claim(h);
    assert forall|g: nat| #[trigger] h2.areas.contains_key(g) implies area_ok(h2, g) by {
        assert(area_ok(h, g));
    }
    assert forall|g: nat| #[trigger] h2.areas.contains_key(g) && g >= h2.checked implies durable_part_agrees(h2, g) by {
        assert(durable_part_agrees(h, g));
    }
    assert forall|g: nat, i: int| #[trigger] h2.areas.contains_key(g) && 0 <= i < h2.areas[g].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[g].list[i]) by {
        assert(h.areas.contains_key(g));
        assert(list_entry_ok(h, h.areas[g].list[i]));
    }
}

/// A listing: every entry of what a restore reads is landed and not late, and the durable part is in it.
pub proof fn lemma_list(h: Host, g: nat)
    requires
        inv(h),
        can_list(h, g),
    ensures
        inv(listed(h, g)),
{
    let h2 = listed(h, g);
    let list = restore(h);
    assert(area_ok(h, h.newest));
    lemma_restore_is_a_prefix(h);
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) implies area_ok(h2, x) by {
        if x != g {
            assert(area_ok(h, x));
        }
    }
    assert(durable_part_agrees(h, h.newest));
    assert(forall|x: nat| #![trigger history(h2, x)] h.areas.contains_key(x) ==> history(h2, x) == history(h, x));
    assert(history(h2, h2.checked) == history(h, h.checked));
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) && x >= h2.checked implies durable_part_agrees(h2, x) by {
        if x == g {
            assert(g != h.checked);
            assert(list.len() >= h.durable);
            let a = h.areas[h.newest];
            assert(history(h2, g) =~= list);
            assert(list.take(h.durable as int) =~= history(h, h.newest).take(h.durable as int)) by {
                assert forall|i: int| #![auto] 0 <= i < h.durable implies list[i] == history(h, h.newest)[i] by {
                    assert(history(h, h.newest).take(list.len() as int)[i] == history(h, h.newest)[i]);
                }
            }
        } else {
            assert(durable_part_agrees(h, x));
        }
    }
    assert forall|x: nat, i: int| #[trigger] h2.areas.contains_key(x) && 0 <= i < h2.areas[x].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[x].list[i]) by {
        if x == g {
            let a = h.areas[h.newest];
            if i < a.list.len() {
                assert(list[i] == a.list[i]);
                assert(list_entry_ok(h, a.list[i]));
            } else {
                assert(list[i] == writes_of(h.newest, a.stored)[i - a.list.len()]);
                assert(list[i].holder == h.newest);
                assert(list[i].place < a.stored);
                assert(!h.late.contains(list[i]));
            }
            assert(h.areas.contains_key(list[i].holder));
            assert(list[i].holder != g);
        } else {
            assert(list_entry_ok(h, h.areas[x].list[i]));
            assert(h.areas[x].list[i].holder != g);
        }
    }
}

/// A first snapshot lands: the newest area can only move on, and a holder whose check passed stays behind it.
pub proof fn lemma_store_snapshot(h: Host, g: nat)
    requires
        inv(h),
        can_store_snapshot(h, g),
    ensures
        inv(snapshot_landed(h, g)),
{
    let h2 = snapshot_landed(h, g);
    assert(area_ok(h, g));
    assert(forall|x: nat| #![trigger history(h2, x)] h.areas.contains_key(x) ==> history(h2, x) == history(h, x));
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) implies area_ok(h2, x) by {
        assert(area_ok(h, x));
    }
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) && x >= h2.checked implies durable_part_agrees(h2, x) by {
        assert(durable_part_agrees(h, x));
    }
    assert forall|x: nat, i: int| #[trigger] h2.areas.contains_key(x) && 0 <= i < h2.areas[x].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[x].list[i]) by {
        assert(list_entry_ok(h, h.areas[x].list[i]));
    }
}

/// A handler's write extends its history past everything durable there.
pub proof fn lemma_write(h: Host, g: nat)
    requires
        inv(h),
        can_write(h, g),
    ensures
        inv(wrote(h, g)),
{
    let h2 = wrote(h, g);
    let a = h.areas[g];
    assert(area_ok(h, g));
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) implies area_ok(h2, x) by {
        assert(area_ok(h, x));
    }
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) && x >= h2.checked implies durable_part_agrees(h2, x) by {
        assert(durable_part_agrees(h, x));
        assert(durable_part_agrees(h, h.checked));
        assert(area_ok(h, x));
        assert(area_ok(h, h.checked));
        lemma_history_keeps_durable(h, h2, x);
        lemma_history_keeps_durable(h, h2, h.checked);
    }
    assert forall|x: nat, i: int| #[trigger] h2.areas.contains_key(x) && 0 <= i < h2.areas[x].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[x].list[i]) by {
        assert(list_entry_ok(h, h.areas[x].list[i]));
    }
}

/// A write past what is durable leaves the durable part alone.
pub proof fn lemma_history_keeps_durable(h: Host, h2: Host, g: nat)
    requires
        h.areas.contains_key(g),
        h2.areas.contains_key(g),
        h2.durable == h.durable,
        h2.checked == h.checked,
        h2.areas[g].list == h.areas[g].list,
        h2.areas[g].written >= h.areas[g].written,
        h.durable <= h.areas[g].list.len() + h.areas[g].written,
    ensures
        history(h2, g).take(h.durable as int) == history(h, g).take(h.durable as int),
{
    let (old, new) = (history(h, g), history(h2, g));
    let list_len = h.areas[g].list.len();
    assert forall|i: int| 0 <= i < h.durable implies old[i] == new[i] by {
        if i >= list_len {
            assert(writes_of(g, h.areas[g].written)[i - list_len] == writes_of(g, h2.areas[g].written)[i - list_len]);
        }
    }
    assert(new.take(h.durable as int) =~= old.take(h.durable as int));
}

/// A write lands: if it lands behind a later stored snapshot it is late, and it is in no list yet.
pub proof fn lemma_land(h: Host, g: nat)
    requires
        inv(h),
        can_land(h, g),
    ensures
        inv(landed(h, g)),
{
    let h2 = landed(h, g);
    assert(area_ok(h, g));
    assert(forall|x: nat| #![trigger history(h2, x)] h.areas.contains_key(x) ==> history(h2, x) == history(h, x));
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) implies area_ok(h2, x) by {
        assert(area_ok(h, x));
    }
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) && x >= h2.checked implies durable_part_agrees(h2, x) by {
        assert(durable_part_agrees(h, x));
    }
    assert forall|x: nat, i: int| #[trigger] h2.areas.contains_key(x) && 0 <= i < h2.areas[x].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[x].list[i]) by {
        let e = h.areas[x].list[i];
        assert(list_entry_ok(h, e));
        assert(e != Entry { holder: g, place: h.areas[g].stored });
    }
}

/// A check passes only for the epoch record's holder, so no later holder has listed, and the newest area is its own.
pub proof fn lemma_check(h: Host, g: nat, reads: nat)
    requires
        inv(h),
        can_check(h, g, reads),
    ensures
        inv(checked(h, g, reads)),
{
    let h2 = checked(h, g, reads);
    assert(area_ok(h, g));
    assert(area_ok(h, h.top));
    assert(h.top == g);
    assert(h.newest == g);
    assert(g >= h.checked);
    assert(durable_part_agrees(h, g));
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) implies area_ok(h2, x) by {
        assert(area_ok(h, x));
    }
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) && x >= h2.checked implies durable_part_agrees(h2, x) by {
        assert(area_ok(h, x));
        assert(x == g);
    }
    assert forall|x: nat, i: int| #[trigger] h2.areas.contains_key(x) && 0 <= i < h2.areas[x].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[x].list[i]) by {
        assert(list_entry_ok(h, h.areas[x].list[i]));
    }
}

/// The files a holder keeps beside its history: its cached snapshot, its copy, how far it is compacted, and a deletion.
pub proof fn lemma_file_step(h: Host, g: nat, new_area: Area)
    requires
        inv(h),
        h.areas.contains_key(g),
        new_area.list == h.areas[g].list,
        new_area.written == h.areas[g].written,
        new_area.stored == h.areas[g].stored,
        new_area.snapshot_stored == h.areas[g].snapshot_stored,
        new_area.compacted <= new_area.cached <= new_area.list.len() + new_area.stored,
        new_area.compacted <= new_area.copied <= new_area.list.len() + new_area.stored,
        new_area.deleted ==> g < h.newest,
    ensures
        inv(Host { areas: h.areas.insert(g, new_area), ..h }),
{
    let h2 = Host { areas: h.areas.insert(g, new_area), ..h };
    assert(forall|x: nat| #![trigger history(h2, x)] h.areas.contains_key(x) ==> history(h2, x) == history(h, x));
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) implies area_ok(h2, x) by {
        assert(area_ok(h, x));
    }
    assert forall|x: nat| #[trigger] h2.areas.contains_key(x) && x >= h2.checked implies durable_part_agrees(h2, x) by {
        assert(durable_part_agrees(h, x));
    }
    assert forall|x: nat, i: int| #[trigger] h2.areas.contains_key(x) && 0 <= i < h2.areas[x].list.len() implies list_entry_ok(h2, #[trigger] h2.areas[x].list[i]) by {
        assert(list_entry_ok(h, h.areas[x].list[i]));
    }
}

/// Every step keeps the invariant.
pub proof fn theorem_step(h: Host, step: Step)
    requires
        inv(h),
        enabled(h, step),
    ensures
        inv(after(h, step)),
{
    match step {
        Step::Claim => lemma_claim(h),
        Step::List(g) => lemma_list(h, g),
        Step::StoreSnapshot(g) => lemma_store_snapshot(h, g),
        Step::Write(g) => lemma_write(h, g),
        Step::Land(g) => lemma_land(h, g),
        Step::Check(g, reads) => lemma_check(h, g, reads),
        Step::Cache(g, j) => {
            assert(area_ok(h, g));
            lemma_file_step(h, g, Area { cached: max_of(h.areas[g].cached, j), ..h.areas[g] });
        },
        Step::Copy(g, j) => {
            assert(area_ok(h, g));
            lemma_file_step(h, g, Area { copied: max_of(h.areas[g].copied, j), ..h.areas[g] });
        },
        Step::Compact(g, j) => {
            assert(area_ok(h, g));
            lemma_file_step(h, g, Area { compacted: max_of(h.areas[g].compacted, j), ..h.areas[g] });
        },
        Step::Delete(g) => {
            assert(area_ok(h, g));
            lemma_file_step(h, g, Area { deleted: true, ..h.areas[g] });
        },
    }
}

/// The invariant gives the properties.
pub proof fn theorem_properties(h: Host)
    requires
        inv(h),
    ensures
        all_properties(h),
{
    assert(area_ok(h, h.newest));
    lemma_restore_is_a_prefix(h);
    let a = h.areas[h.newest];
    assert(durable_part_agrees(h, h.newest));
    assert(restore(h).take(h.durable as int) =~= history(h, h.newest).take(h.durable as int)) by {
        assert forall|i: int| #![auto] 0 <= i < h.durable implies restore(h)[i] == history(h, h.newest)[i] by {
            assert(history(h, h.newest).take(restore(h).len() as int)[i] == history(h, h.newest)[i]);
        }
    }
    assert forall|i: int| 0 <= i < restore(h).len() implies !h.late.contains(#[trigger] restore(h)[i]) by {
        if i < a.list.len() {
            assert(restore(h)[i] == a.list[i]);
            assert(list_entry_ok(h, a.list[i]));
        } else {
            assert(restore(h)[i] == writes_of(h.newest, a.stored)[i - a.list.len()]);
            assert(restore(h)[i].holder == h.newest);
        }
    }
    assert forall|g: nat| #[trigger] h.areas.contains_key(g) implies h.areas[g].compacted <= h.areas[g].cached <= h.areas[g].list.len() + h.areas[g].stored
        && h.areas[g].compacted <= h.areas[g].copied <= h.areas[g].list.len() + h.areas[g].stored by {
        assert(area_ok(h, g));
    }
}

/// A run of any length, from the start.
pub open spec fn is_run(run: Seq<Host>, steps: Seq<Step>) -> bool {
    &&& run.len() == steps.len() + 1
    &&& run[0] == start()
    &&& forall|i: int| 0 <= i < steps.len() ==> enabled(run[i], #[trigger] steps[i]) && run[i + 1] == after(run[i], steps[i])
}

/// For every run of any length, every state has all the properties.
pub proof fn theorem_every_run(run: Seq<Host>, steps: Seq<Step>, i: int)
    requires
        is_run(run, steps),
        0 <= i < run.len(),
    ensures
        inv(run[i]),
        all_properties(run[i]),
    decreases i,
{
    if i == 0 {
        theorem_start();
    } else {
        theorem_every_run(run, steps, i - 1);
        assert(enabled(run[i - 1], steps[i - 1]));
        theorem_step(run[i - 1], steps[i - 1]);
    }
    theorem_properties(run[i]);
}

/// SC-5(a): what is durable stays, step by step, along the proof's owner.
pub proof fn theorem_what_is_durable_stays(h: Host, step: Step)
    requires
        inv(h),
        enabled(h, step),
    ensures
        after(h, step).durable >= h.durable,
        ({
            let h2 = after(h, step);
            history(h2, h2.top).take(h.durable as int) == history(h, h.top).take(h.durable as int)
        }),
{
    let h2 = after(h, step);
    theorem_step(h, step);
    assert(area_ok(h, h.top));
    assert(h.top >= h.checked);
    assert(durable_part_agrees(h, h.top));
    assert(h2.areas.contains_key(h2.top));
    match step {
        Step::Write(g) => {
            if g == h.top {
                lemma_history_keeps_durable(h, h2, g);
            } else {
                assert(history(h2, h2.top) == history(h, h.top));
            }
        },
        Step::List(g) => {
            if g > h.top {
                assert(durable_part_agrees(h2, g));
                assert(durable_part_agrees(h2, h2.checked));
                assert(history(h2, h2.checked) == history(h, h.checked));
            } else {
                assert(history(h2, h2.top) == history(h, h.top));
            }
        },
        Step::StoreSnapshot(g) => {
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Land(g) => {
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Check(g, reads) => {
            assert(area_ok(h, g));
            assert(h.top == g);
            assert(h2.top == h.top);
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Cache(g, j) => {
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Copy(g, j) => {
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Compact(g, j) => {
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Delete(g) => {
            assert(history(h2, h2.top) == history(h, h.top));
        },
        Step::Claim => {},
    }
}

// =====================================================================================
// The link to kernel_on_host_proof.rs: `take_over`'s and the recheck's guards, as that file states them
// =====================================================================================

/// The proof's history of holder g: its entries read as commits, through any function.
pub open spec fn commits_of(h: Host, g: nat, commit_of: spec_fn(Entry) -> Commit) -> Seq<Commit> {
    history(h, g).map_values(commit_of)
}

/// The proof's work of holder g, in the part `take_over`'s guards read: its history, what is durable, and its files.
pub open spec fn work_of(c: Consts, a: Scope, h: Host, g: nat, commit_of: spec_fn(Entry) -> Commit) -> Work {
    let history = commits_of(h, g, commit_of);
    Work {
        history,
        durable: h.durable,
        waiting: Set::empty(),
        snapshot: fold(c, a, history.take(h.areas[g].cached as int)),
        snapshot_at: h.areas[g].cached,
        copy: history.take(h.areas[g].copied as int),
        base: h.areas[g].compacted,
    }
}

/// Each listing meets `take_over`'s guards, read from the newest area with a stored first snapshot, for the owner
/// the proof has then: the newest holder to have listed. The new holder's history is what the restore read.
pub proof fn theorem_a_listing_meets_take_overs_guards(c: Consts, a: Scope, h: Host, g: nat, commit_of: spec_fn(Entry) -> Commit)
    requires
        inv(h),
        can_list(h, g),
    ensures
        ({
            let owner = work_of(c, a, h, h.top, commit_of);
            let read = work_of(c, a, h, h.newest, commit_of);
            let keep = restore(h).len();
            &&& g_restore_holds_what_is_durable(owner, read, keep)
            &&& g_restore_reads_its_own_area(read, keep)
            &&& kernel_on_host_proof::compaction_keeps_facts(c, a, read)
            &&& keep <= read.history.len()
            &&& restored_history(read, keep) == restore(h).map_values(commit_of)
        }),
{
    let owner = work_of(c, a, h, h.top, commit_of);
    let read = work_of(c, a, h, h.newest, commit_of);
    let keep = restore(h).len();
    let d = h.durable as int;
    theorem_properties(h);
    lemma_restore_is_a_prefix(h);
    assert(area_ok(h, h.newest));
    assert(area_ok(h, h.top));
    assert(durable_part_agrees(h, h.top));
    assert(durable_part_agrees(h, h.newest));
    assert(read.history.take(d) =~= history(h, h.newest).take(d).map_values(commit_of));
    assert(owner.history.take(d) =~= history(h, h.top).take(d).map_values(commit_of));
    assert(restored_history(read, keep) =~= restore(h).map_values(commit_of));
    assert(read.copy.len() == h.areas[h.newest].copied);
    assert(read.copy.take(read.copy.len() as int) =~= read.copy);
    assert(read.history.take(read.copy.len() as int) =~= read.copy);
}

/// A check that passes is the proof's owner's, so `g_holder_still_owns` holds, and all it reads is the holder's history.
pub proof fn theorem_a_passed_check_is_the_owners(h: Host, g: nat, reads: nat)
    requires
        inv(h),
        can_check(h, g, reads),
    ensures
        g == h.top,
        reads <= history(h, g).len(),
{
    assert(area_ok(h, g));
    assert(area_ok(h, h.top));
}

// =====================================================================================
// Witnesses: concrete runs, so the properties are not about states that never happen
// =====================================================================================

pub open spec fn first_write() -> Entry { Entry { holder: 0, place: 0 } }

/// F-L1's route with no failure: a replaced holder's write lands after the epoch moved and before the new holder's
/// listing, and is in that holder's snapshot. The new holder's check then makes it visible, unanswered by its writer.
pub proof fn witness_a_late_write_is_restored_with_no_failure() {
    let h1 = wrote(start(), 0);
    assert(can_write(start(), 0));
    let h2 = claim(h1);
    let h3 = landed(h2, 0);
    assert(can_land(h2, 0));
    assert(h3.epoch == 1 && h3.areas[0].stored == 1);
    assert(can_list(h3, 1));
    let h4 = listed(h3, 1);
    assert(restore(h3) =~= seq![first_write()]) by {
        assert(writes_of(0, 1)[0] == first_write());
    }
    assert(h4.areas[1].list =~= seq![first_write()]);
    let h5 = snapshot_landed(h4, 1);
    assert(can_store_snapshot(h4, 1));
    assert(h5.newest == 1);
    assert(can_check(h5, 1, 1));
    let h6 = checked(h5, 1, 1);
    assert(h6.durable == 1 && h6.checked == 1);
    assert(restore(h6) =~= seq![first_write()]) by {
        assert(writes_of(1, 0) =~= Seq::<Entry>::empty());
    }
    assert(restore(h6)[0] == first_write());
}

/// The same write, a step later, is out for good: it lands behind the new holder's stored first snapshot.
pub proof fn witness_a_write_behind_a_later_snapshot_is_not_restored() {
    let h1 = wrote(start(), 0);
    assert(can_write(start(), 0));
    let h2 = claim(h1);
    assert(can_list(h2, 1));
    let h3 = listed(h2, 1);
    assert(restore(h2) =~= Seq::<Entry>::empty());
    let h4 = snapshot_landed(h3, 1);
    assert(can_store_snapshot(h3, 1));
    assert(h4.newest == 1);
    assert(can_land(h4, 0));
    let h5 = landed(h4, 0);
    assert(h5.late.contains(first_write()));
    assert(h5.areas[0].stored == 1);
    assert(restore(h5) =~= Seq::<Entry>::empty());
}

/// Why "take_over is the listing of the owner whose first snapshot gets stored" is false. Holders 1 and 2 both list before
/// either snapshot lands, holder 0's write landing between. Holder 1's snapshot lands first, so a restore reads nothing;
/// holder 2's lands next, and a restore holds the write again, which holder 1's history does not. No one history runs
/// through both, so the proof's `take_over` must be able to read a replaced holder: here holder 2 read holder 0's.
pub proof fn witness_a_restore_shrinks_then_grows() {
    let h1 = wrote(start(), 0);
    assert(can_write(start(), 0));
    let h2 = claim(h1);
    assert(can_list(h2, 1));
    let h3 = listed(h2, 1);
    assert(restore(h2) =~= Seq::<Entry>::empty());
    assert(can_land(h3, 0));
    let h4 = landed(h3, 0);
    let h5 = claim(h4);
    assert(can_list(h5, 2));
    let h6 = listed(h5, 2);
    assert(restore(h5) =~= seq![first_write()]) by {
        assert(writes_of(0, 1)[0] == first_write());
    }
    assert(can_store_snapshot(h6, 1));
    let h7 = snapshot_landed(h6, 1);
    assert(h7.newest == 1);
    assert(restore(h7) =~= Seq::<Entry>::empty());
    assert(history(h7, 1) =~= Seq::<Entry>::empty());
    assert(can_store_snapshot(h7, 2));
    let h8 = snapshot_landed(h7, 2);
    assert(h8.newest == 2);
    assert(restore(h8) =~= seq![first_write()]);
    assert(!can_check(h7, 1, 0));
}

} // verus!

fn main() {}
