#!/usr/bin/env bash
# Every planted bug must break a proof. Each patch in this directory says what it gets wrong and which
# theorems must break. For each, on a throwaway copy of the proofs, this applies the patch and builds.
#
# A plant counts as caught only if the build fails with an error inside one of those theorems. A parse
# error or a name that no longer exists is a build error, and catches nothing.
#
# Prints one line per plant, and exits 1 unless all of them are caught. Run it through ../check.sh.
set -uo pipefail

plants=$(cd "$(dirname "$0")" && pwd)
proofs=$(dirname "$plants")
built=$(cd "$proofs/../../.." && pwd)/target/lean-explorer

run_one() {
  local patch=$1 name must work copy log
  name=$(basename "$patch" .patch)
  must=$(sed -n 's/^must-break: //p' "$patch")
  work=$(mktemp -d)
  trap 'rm -rf "$work"' RETURN
  copy=$work/proofs/lean/explorer
  log=$work/build.log
  mkdir -p "$(dirname "$copy")" "$work/target"
  cp -r "$proofs" "$copy"
  # What is already built stays built, so only the patched file and what imports it rebuild.
  [ -d "$built" ] && cp -r "$built" "$work/target/lean-explorer"

  if ! git -C "$copy" apply "$patch" 2>"$log"; then
    echo "NOT CAUGHT $name: the patch does not apply: $(head -1 "$log")"
    return 1
  fi
  if (cd "$copy" && lake build >"$log" 2>&1); then
    echo "NOT CAUGHT $name: every proof still passes"
    return 1
  fi

  local line file at theorem broke=""
  while IFS= read -r line; do
    file=$(cut -d: -f2 <<<"$line" | tr -d ' ')
    at=$(cut -d: -f3 <<<"$line")
    case "$line" in
      *"unexpected token"* | *"unknown tactic"* | *"expected"*"identifier"* | \
      *"Unknown identifier"* | *"unknown identifier"* | *"Unknown constant"* | *"unknown constant"*)
        echo "NOT CAUGHT $name: a build error, not a broken proof: $line"
        return 1
        ;;
    esac
    theorem=$(awk -v at="$at" 'NR <= at && /^(private )?(theorem|def|abbrev|structure|instance) / { name = $2 }
      END { print name }' "$copy/$file")
    case " $broke " in *" $theorem "*) ;; *) broke="$broke $theorem" ;; esac
  done < <(grep -E '^error: Explorer[^ ]*\.lean:[0-9]+:[0-9]+:' "$log")

  local wanted
  for wanted in $must; do
    case " $broke " in
      *" $wanted "*)
        echo "caught $name:$broke"
        return 0
        ;;
    esac
  done
  echo "NOT CAUGHT $name: wanted one of [$must], broke [$broke ]"
  return 1
}
export -f run_one
export proofs built

# Four at a time. A plant's own failure is in its line; xargs only reports that one failed.
results=$(mktemp)
trap 'rm -f "$results"' EXIT
printf '%s\n' "$plants"/*.patch | sort | xargs -P 4 -I{} bash -c 'run_one "$1"' _ {} | sort >"$results"
status=${PIPESTATUS[2]}
cat "$results"
total=$(find "$plants" -maxdepth 1 -name '*.patch' | wc -l)
caught=$(grep -c '^caught ' "$results")
echo "$caught of $total plants caught"
[ "$status" -eq 0 ] && [ "$caught" -eq "$total" ]
