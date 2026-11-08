#!/usr/bin/env bash
# results.sh pick | candidates | plants | one | sizes | sizes-big: runs one family of checks as
# one batch, which takes one run slot of ../run.sh (7G, 20 minutes). Each check's whole output
# goes to $OUT (default /tmp/barrier-on-host-out), its line to runs.log. A stopped search is no
# result, and its line says so.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
out="${OUT:-/tmp/barrier-on-host-out}"; mkdir -p "$out"
list="$(mktemp)"
line() { echo "$*" >> "$list"; }
case "${1:-}" in
  pick)
    line pick --size=slice
    line pick-cycles --size=slice --check=cycles
    line pick-cycles-two --size=small-two --set HANDOFFS=0 --check=cycles
    line pick-cycles-n3 --size=small-n3 --check=cycles
    line pick-cycles-one --size=one --check=cycles
    line show-unreplied-kept --size=small --show=a_written_unreplied_move_is_open_after_the_answer
    line show-unreplied-dropped --size=small --show=a_written_unreplied_move_is_dropped
    ;;
  candidates)
    for design in AcksOrTakeover AcksOrLeaseLapse AcksOrRevocationFlag VersionAtReply; do
      for tail in off on; do
        line "candidate-$design-tail-$tail" --size=small --set DESIGN="$design" --set DROP_OLD_RULES_TAIL="$tail"
      done
    done
    line candidate-settle --size=small --set SETTLE_FENCED_WRITES=on
    ;;
  plants)
    for plant in AdoptStoredChange PublishBeforeCheck AckWithoutDrain ServeWithoutReadingPointer \
                 CountWithoutSnapshot CountOwnerWithoutAck ReplyWithoutOwnerCheck ReplyBeforeStored \
                 ReadJoinsPassedCheck HandOffWithWriteOnTheWay AnswerBeforePublish; do
      line "plant-$plant" --size=small --set PLANT="$plant"
    done
    ;;
  one)
    line one --size=one
    line one-m2 --size=one-m2
    line one-two --size=one-two
    for plant in AckWithoutDrain ServeWithoutReadingPointer PublishBeforeCheck; do
      line "one-plant-$plant" --size=one --set PLANT="$plant"
    done
    ;;
  sizes)
    for size in small small-m2 small-r2 small-slow small-two small-spare small-g; do
      line "size-$size" --size="$size" --time=240
    done
    ;;
  sizes-big)
    line size-small-two-nohandoff --size=small-two --set HANDOFFS=0 --mode=dfs --time=300
    line size-small-two-noread --size=small-two --set HANDOFFS=0 --set READS=0 --mode=dfs --time=200
    line size-small-n3 --size=small-n3 --mode=dfs --time=300
    line size-slice-slow --size=slice-slow --mode=dfs --time=200
    ;;
  *)
    echo "usage: results.sh pick | candidates | plants | one | sizes | sizes-big" >&2
    exit 2
    ;;
esac
"$here/../run.sh" barrier-on-host batch --list="$list" --out="$out"
rm -f "$list"
