#!/usr/bin/env bash
# batch.sh <runs file> [name pattern] [--one-by-one]: the runs the file lists, or those whose name matches the
# pattern, through ../../run.sh. A line is "name | arguments after check". Each printout goes to
# $SM_STATE/out/claims/<name>.txt, which table.py reads, and a run already printed there is not run again.
# By default small runs share a slot for up to 13 minutes (claims-model many), so a list waits for a slot once;
# --one-by-one takes a slot per run, for the runs that may need all of run.sh's 20 minutes.
here="$(cd "$(dirname "$0")" && pwd)"
out="${SM_STATE:-$HOME/.local/state/kernel-models}/out/claims"; mkdir -p "$out"
list=$(mktemp); grep -v '^#' "$1" | grep -E -- "^(${2:-.*}) \|" > "$list"
left_to_run() { while IFS= read -r line; do [ -e "$out/${line%% | *}.txt" ] || return 0; done < "$list"; return 1; }
if [ "${3:-}" = "--one-by-one" ]; then
  while IFS= read -r line; do
    name="${line%% | *}"; arguments="${line#* | }"
    [ -e "$out/$name.txt" ] && continue
    # shellcheck disable=SC2086
    "$here/../../run.sh" on-host/claims check $arguments > "$out/$name.tmp" 2>&1
    code=$?; echo "exit $code" >> "$out/$name.tmp"; mv "$out/$name.tmp" "$out/$name.txt"; echo "$name: exit $code"
  done < "$list"
else
  while left_to_run; do "$here/../../run.sh" on-host/claims many "$list" "$out"; done
fi
rm -f "$list"
