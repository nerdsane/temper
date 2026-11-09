# ---- a timer its armer's policy lets fire, a role, and where the time goes
call owner POST "$A/Customer('asha')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha"}'
call owner POST "$A/Invoice('i1')/App.raise_it" '{"job":"j1","customer":"asha","amount":4200,"reference":"inv-1","terms":3000}'
call owner GET "$A/Invoice('i1')"
sleep 8
note "---- eight seconds on"
call owner GET "$A/Invoice('i1')"
call owner GET "$A/Invoice('i1')/\$history"
note "---- by hand, a person can't move it: its guard says only the clock"
call owner POST "$A/Invoice('i3')/App.raise_it" '{"job":"j1","customer":"asha","amount":1,"reference":"inv-3","terms":3600000}'
call owner POST "$A/Invoice('i3')/App.fall_due" '{}'
note "---- a cancelled timer: an invoice charged, whose message and call go nowhere yet, keeps its timer for 3 seconds"
call owner POST "$A/Invoice('i4')/App.raise_it" '{"job":"j1","customer":"asha","amount":1,"reference":"inv-4","terms":3000}'
call owner POST "$A/Invoice('i4')/App.charge" '{}'
sleep 8
call owner GET "$A/Invoice('i4')"
note "---- a timer due while the node is down"
call owner POST "$A/Invoice('i5')/App.raise_it" '{"job":"j1","customer":"asha","amount":1,"reference":"inv-5","terms":2000}'
stop_node
sleep 6
start_node "${serving[@]}" || exit 1
call owner GET "$A/Invoice('i5')"
sleep 8
call owner GET "$A/Invoice('i5')"
note "---- a role: the write-off needs a manager"
call owner POST "$A/Invoice('i1')/App.write_off" '{}'
call owner POST "/apps/$app/grants" '{"subject":"subject-owner","role":"manager"}'
sleep 1
call owner POST "$A/Invoice('i1')/App.write_off" '{}'
call owner GET "$A/Invoice('i1')"
note "---- 40 mechanics, no unique key, one by one, each with how long it took"
for i in $(seq 1 40); do
  t=$(now); code=$(curl -sS --config "$base/keys/curl.conf" -o /dev/null -w '%{http_code}' -X POST -H "Idempotency-Key: m$i" --data-binary '{"name":"M"}' "http://127.0.0.1:$port$A/Mechanic('m$i')/App.hire"); printf '%s:%s ' "$code" "$(took "$t")"
done | tee -a "$log"; note ""
note "---- then a move on each"
for i in $(seq 1 40); do
  t=$(now); code=$(curl -sS --config "$base/keys/curl.conf" -o /dev/null -w '%{http_code}' -X POST -H "Idempotency-Key: mm$i" --data-binary '{}' "http://127.0.0.1:$port$A/Mechanic('m$i')/App.clock_off"); printf '%s:%s ' "$code" "$(took "$t")"
done | tee -a "$log"; note ""
