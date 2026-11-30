#!/bin/bash
# After the route fix: the same node, disk and bucket as run 3, told of the second version, and the ids again.
RUN=$HOME/ufu/run2 . $HOME/ufu/run2/lib.sh
set -u
echo "commit $(git -C "$root" log --oneline -1 | cut -c1-90)"
echo "host $(hostname), load $(cut -d' ' -f1-3 /proc/loadavg) on $(nproc) threads, $(date -u +%H:%M) UTC"
umask 077
$token sign "$keys/site.pem" k1 https://site.shelf3.invalid/ shelf subject-rosa >"$keys/rosa.token"
umask 022
tenant=eaca29d548843eae4646f3be4859ff31 app=6f975a03c365100fee98037f396bc42
prefix="t$(width "$tenant")-a$(width "$app")-"; store=$run/stores/$prefix
h2=afd3cb4402a2e7e72c43ca9f3c3aab0ed4c60c29e90f2545bab13ceca342d792
L="/apps/$app/tdata/Loan"
up --app "$prefix" "$h2" "$store/$h2" || exit 1
call rosa GET "$L('hammer')"
call rosa GET "$L('')"
call rosa POST "$L('')/App.lend" "$(body '{"borrower":"x"}')"
call rosa GET "$L('')/\$history"
past=$(printf 'n%.0s' $(seq 1 1025))
call rosa GET "$L('$past')"
call rosa POST "$L('$past')/App.lend" "$(body '{"borrower":"x"}')"
call rosa POST "$L('plane')/App.lend" "$(body '{"borrower":"rosa"}')"
call rosa GET "$L('plane')"
p=$(cat "$run/out/node.pid"); kill -TERM "$p"; for i in $(seq 1 100); do kill -0 "$p" 2>/dev/null || break; sleep 0.2; done
kill -0 "$p" 2>/dev/null && { echo "still running after 20s"; kill -9 "$p"; } || echo "the node ended by SIGTERM"
rm -f "$keys/curl.conf"
