# Again as a user once findings 62 and 65 were fixed on main, sourced by run1.sh: records with a unique key, the key's
# conflict, a race on one email, stock taken by many at once, and sign-ups and hires one by one with how long each took.
note "---- a customer, the first move of a record with a unique key"
call owner POST "$A/Customer('asha')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha"}'
call owner GET "$A/Customer('asha')"
note "---- the same email under another id"
call owner POST "$A/Customer('asha2')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha again"}'
note "---- a part with a SKU, stock, and the same SKU again"
call owner POST "$A/Part('chain')/App.list_part" '{"sku":"CHN-9","price":2500}'
call owner POST "$A/Part('chain')/App.receive" '{"count":12}'
call owner POST "$A/Part('chain2')/App.list_part" '{"sku":"CHN-9","price":2600}'
call owner POST "$A/Part('chain')/App.discontinue" '{}'
call owner POST "$A/Part('chain')/App.receive" '{"count":1}'
call owner POST "$A/Part('chain')/App.put_back" '{"count":1}'
call owner GET "$A/Part('chain')"
note "---- a customer's debt, its guard, and closing the account"
call owner POST "$A/Customer('asha')/App.owe" '{"amount":300}'
call owner POST "$A/Customer('asha')/App.close_account" '{}'
call owner POST "$A/Customer('asha')/App.settle" '{"amount":500}'
call owner POST "$A/Customer('asha')/App.settle" '{"amount":300}'
call owner POST "$A/Customer('asha')/App.close_account" '{}'
call owner GET "$A/Customer('asha')/\$history"
note "---- one email under ten ids at once: one wins"
for i in $(seq 1 10); do printf 'POST\t%s\tu%s\t{"email":"race@shop.invalid","name":"R"}\n' "$A/Customer('race$i')/App.sign_up" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 10 "$base/out/lines" | tee -a "$log"
note "---- 30 sign-ups one by one, each its own email"
for i in $(seq 1 30); do printf 'POST\t%s\ts%s\t{"email":"c%s@shop.invalid","name":"C"}\n' "$A/Customer('c$i')/App.sign_up" "$i" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 1 "$base/out/lines" | tee -a "$log"
note "---- 40 hires one by one, each with how long it took"
printf 'header = "Authorization: Bearer %s"\n' "$(cat "$base/keys/owner.token")" >"$base/keys/curl.conf"
for i in $(seq 1 40); do
  t=$(now); code=$(curl -sS --config "$base/keys/curl.conf" -o /dev/null -w '%{http_code}' -X POST -H "Idempotency-Key: m$i" --data-binary '{"name":"M"}' "http://127.0.0.1:$port$A/Mechanic('m$i')/App.hire"); printf '%s:%s ' "$code" "$(took "$t")"
done | tee -a "$log"; note ""
note "---- kill -9 and a start on the same disk and bucket, then the customer"
stop_node
start_node "${serving[@]}" || exit 1
call owner GET "$A/Customer('asha')"
call owner POST "$A/Customer('bea')/App.sign_up" '{"email":"bea@shop.invalid","name":"Bea"}'
uptime | tee -a "$log"
