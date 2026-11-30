#!/bin/bash
# Runs one Verus check and appends a line to runs.log:
#   UTC start | exact command | result line | seconds
# usage: run.sh <file.rs> [extra verus args...]
command -v verus >/dev/null || source "${VERUS_ENV:?put verus on PATH, or set VERUS_ENV to a script that does}"
P="$(cd "$(dirname "$0")" && pwd)"  # the verus-proof directory
f="$1"; shift
cmd=(timeout 1200 verus --no-cheating --num-threads 6 "$@" "$f")
start=$(date -u +%Y-%m-%dT%H:%M:%SZ)
t0=$(date +%s.%N)
out=$("${cmd[@]}" 2>&1); rc=$?
t1=$(date +%s.%N)
res=$(printf '%s\n' "$out" | grep -E "^verification results" | tail -1)
nerr=$(printf '%s\n' "$out" | grep -cE "^error")
if [ -z "$res" ]; then res="no verification result line (exit $rc, $nerr error lines: $(printf '%s\n' "$out" | grep -m1 -E '^error' | cut -c1-120))"; fi
[ $rc -eq 124 ] && res="TIMEOUT after 1200 s; $res"
secs=$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.1f", b-a}')
echo "$start | ${cmd[*]} | $res | ${secs} s" >> "$P/runs.log"
printf '%s\n' "$out"
echo "[run.sh] $res | ${secs} s"
