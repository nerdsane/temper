#!/bin/bash
# A first-time user's whole path, once, on a bucket no earlier run used: an app, refused for a broken rule, fixed,
# admitted, deployed, moved, read, listed, a second version, and restarts. Keys are made here and never printed.
RUN=$HOME/ufu/run2 . $HOME/ufu/run2/lib.sh
set -u
echo "commit $(git -C "$root" log --oneline -1 | cut -c1-90)"
echo "host $(hostname), load $(cut -d' ' -f1-3 /proc/loadavg) on $(nproc) threads, $(date -u +%H:%M) UTC"

echo "== the bucket: one more in the SeaweedFS this morning's run started, with that run's keys"
[ -d "$run/secrets" ] || cp -r "$HOME/ufu/run1/secrets" "$run/secrets"
echo "$bucket" > "$run/bucket-name"
A=$(sed -n 1p "$run/secrets/bucket-keys") B=$(sed -n 2p "$run/secrets/bucket-keys")
AWS_ACCESS_KEY_ID=$A AWS_SECRET_ACCESS_KEY=$B AWS_DEFAULT_REGION=us-east-1 aws --endpoint-url "$endpoint" s3 mb "s3://$bucket" 2>&1 | tail -1
unset A B

echo "== keys for this run, in files"
umask 077
openssl rand -hex 32 >"$keys/root"
read -r ox oy < <($token key "$keys/operator.pem")
read -r sx sy < <($token key "$keys/site.pem")
operator=https://operator.shelf3.invalid/ site=https://site.shelf3.invalid/
printf '%s\nk1\n%s\n%s\n' "$operator" "$ox" "$oy" >"$keys/operator-issuer"
$token sign "$keys/operator.pem" k1 "$operator" platform operator >"$keys/platform.token"
$token sign "$keys/site.pem" k1 "$site" shelf subject-rosa >"$keys/rosa.token"
umask 022

echo "== life 1: no app yet"
up || exit 1
call platform POST /tenants "$(body '{}')"
tenant=$(said tenant)
call platform POST "/tenants/$tenant/issuers" "$(body "{\"issuer\":\"$site\",\"audience\":\"shelf\",\"keys\":[{\"kid\":\"k1\",\"crv\":\"P-256\",\"x\":\"$sx\",\"y\":\"$sy\"}],\"signs_people_in\":true}")"
call rosa POST /apps "$(body '{"readable_name":"shelf"}')"
app=$(said app)
prefix="t$(width "$tenant")-a$(width "$app")-"
store=$run/stores/$prefix
L="/apps/$app/tdata/Loan"
call rosa GET /apps
call rosa GET "/apps/$app"

echo "== submitting the app whose rule its moves break"
call rosa POST "/apps/$app/bundles" "$run/apps/shelf-broken.qnt"
admit "$run/apps/shelf-broken.qnt" "$store"
echo "== the same app with renew guarded, so the rule holds"
admit "$run/apps/shelf-fixed.qnt" "$store"
fixed=$(cat "$run/out/last-hash")
fixed_ok=$(grep -c '^admission: admitted' "$run/out/admission")
echo "== the same app with the guard and no rule"
admit "$run/apps/shelf-no-rule.qnt" "$store"
norule=$(cat "$run/out/last-hash")
if [ "$fixed_ok" = 1 ]; then h1=$fixed v1=shelf-fixed.qnt; else h1=$norule v1=shelf-no-rule.qnt; fi
echo "serving $v1"

echo "== life 2: told of the app and its verdict"
stop_node
up --app "$prefix" "$h1" "$store/$h1" || exit 1
call rosa POST "$L('hammer')/App.lend" "$(body '{"borrower":"rosa"}')"
call rosa POST "/apps/$app/bundles" "$run/apps/$v1"
call rosa POST "$L('hammer')/App.lend" "$(body '{"borrower":"rosa"}')" lend-hammer
call rosa POST "$L('hammer')/App.lend" "$(body '{"borrower":"rosa"}')" lend-hammer
call rosa GET "$L('hammer')"
call rosa POST "$L('hammer')/App.renew" "$(body '{}')"
call rosa POST "$L('hammer')/App.renew" "$(body '{}')"
call rosa POST "$L('hammer')/App.renew" "$(body '{}')"
call rosa GET "$L('hammer')"
call rosa POST "$L('saw')/App.lend" "$(body '{"borrower":"bo"}')"
call rosa POST "$L('saw')/App.give_back" "$(body '{}')"
call rosa POST "$L('saw')/App.renew" "$(body '{}')"
call rosa GET "$L('saw')"
call rosa POST "$L('drill')/App.lend" "$(body '{"borrower":"cy"}')"
call rosa POST "$L('drill')/App.renew" "$(body '{}')"
call rosa POST "$L('drill')/App.renew" "$(body '{}')"
echo "== listing"
call rosa GET "$L"
call rosa GET "$L?\$top=10"
call rosa GET "$L/\$count"
call rosa GET "$L('hammer')/\$history"
echo "== what the app says of itself"
CUT=700 call rosa GET "/apps/$app/\$metadata"
CUT=300 call rosa GET "/apps/$app/openapi.json"
echo "== ids a person might type"
call rosa POST "$L('')/App.lend" "$(body '{"borrower":"x"}')"
call rosa GET "$L('')"
long=$(printf 'x%.0s' $(seq 1 300))
gave=$(grep -c 'the store gave up' "$run/out/node.log")
MAXT=150 call rosa POST "$L('$long')/App.lend" "$(body '{"borrower":"x"}')"
echo "   the node said 'the store gave up' $(( $(grep -c 'the store gave up' "$run/out/node.log") - gave )) times"

echo "== a second version: renew at most three times"
admit "$run/apps/shelf-no-rule-v2.qnt" "$store"
h2=$(cat "$run/out/last-hash")
call rosa POST "/apps/$app/bundles" "$run/apps/shelf-no-rule-v2.qnt"
call rosa POST "$L('drill')/App.renew" "$(body '{}')"

echo "== life 3: told of the second version"
stop_node
up --app "$prefix" "$h2" "$store/$h2" || exit 1
call rosa GET "$L('drill')"
call rosa POST "$L('drill')/App.renew" "$(body '{}')"
call rosa POST "$L('drill')/App.renew" "$(body '{}')"
call rosa GET "$L('hammer')"

echo "== life 4: kill -9, and back on the same disk and bucket"
stop_node
up --app "$prefix" "$h2" "$store/$h2" || exit 1
call rosa GET "$L('hammer')"
call rosa GET "$L('saw')"
call rosa GET "$L('drill')"
call rosa POST "$L('hammer')/App.give_back" "$(body '{}')"
call rosa GET "$L('hammer')"
call platform GET /status

echo "== the node ends by SIGTERM"
p=$(cat "$run/out/node.pid"); kill -TERM "$p"
for i in $(seq 1 100); do kill -0 "$p" 2>/dev/null || break; sleep 0.2; done
kill -0 "$p" 2>/dev/null && { echo "still running after 20s"; kill -9 "$p"; } || echo "ended after about $((i/5))s"
rm -f "$keys/curl.conf"
echo "== the node's own lines, but each request's"
grep -v '^serve: \(GET\|POST\) ' "$run/out/node.log" | sed -E 's/([0-9a-f]{8})[0-9a-f]{56}/\1../g; s/x{40,}/x.../g' | cut -c1-220 | uniq -c
