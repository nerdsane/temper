# The shop's whole day on newest main, sourced by run1.sh: the first day of drive1.sh, then a timer, a message, the outside
# call, a second version and what an operator may ask, then 40 plain moves one by one with how long each took.
note "---- a customer"
call owner POST "$A/Customer('asha')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha"}'
call owner GET "$A/Customer('asha')"
note "---- the same email again, under another id: the unique key"
call owner POST "$A/Customer('asha2')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha again"}'
note "---- a customer by the key"
call owner GET "$A/Customer(email='asha@shop.invalid')"
note "---- a list"
call owner GET "$A/Customer"
note "---- a guard refuses, in its own words"
call owner POST "$A/Customer('blank')/App.sign_up" '{"email":"","name":"No email"}'
call owner POST "$A/Customer('asha')/App.settle" '{"amount":50}'
note "---- a bad input: a missing key, a wrong type, an extra key, a move that isn't"
call owner POST "$A/Customer('c3')/App.sign_up" '{"name":"No email key"}'
call owner POST "$A/Customer('asha')/App.owe" '{"amount":"lots"}'
call owner POST "$A/Customer('asha')/App.owe" '{"amount":5,"tip":1}'
call owner POST "$A/Customer('asha')/App.no_such_move" '{}'
note "---- a move on nothing, and a read of nothing"
call owner POST "$A/Customer('nobody')/App.owe" '{"amount":5}'
call owner GET "$A/Customer('nobody')"
note "---- a move from the wrong status"
call owner POST "$A/Part('brake')/App.list_part" '{"sku":"BRK-1","price":1200}'
call owner POST "$A/Part('brake')/App.receive" '{"count":3}'
call owner POST "$A/Part('brake')/App.discontinue" '{}'
call owner POST "$A/Part('brake')/App.receive" '{"count":3}'
call owner GET "$A/Part('brake')"
note "---- the same sku under another id"
call owner POST "$A/Part('brake2')/App.list_part" '{"sku":"BRK-1","price":1300}'
note "---- stock, a mechanic, and a job whose accept sends a message to the part"
call owner POST "$A/Part('chain')/App.list_part" '{"sku":"CHN-9","price":2500}'
call owner POST "$A/Part('chain')/App.receive" '{"count":2}'
call owner POST "$A/Mechanic('mo')/App.hire" '{"name":"Mo"}'
call owner POST "$A/Job('j1')/App.quote" '{"customer":"asha","part":"chain","mechanic":"mo","count":1,"labour":3000}'
call owner POST "$A/Job('j1')/App.accept" '{}'
call owner GET "$A/Job('j1')"
sleep 5
note "---- five seconds on, what the message did"
call owner GET "$A/Job('j1')"
call owner GET "$A/Part('chain')"
note "---- an agent, a mechanic, no one"
call agent POST "$A/Part('chain')/App.receive" '{"count":1}'
call mech POST "$A/Part('chain')/App.receive" '{"count":1}'
call none GET "$A/Part('chain')"
note "---- the description, and what else an app may be asked"
call owner GET "/apps/$app/\$metadata"
call owner GET "/apps/$app/\$openapi"
call owner GET "/status"
call owner GET "/status/$app"
call owner GET "$A/Part('chain')/\$history"
call owner GET "$A/Part('chain')/\$offered"
call owner GET "/apps/$app/\$commits"
note "---- an invoice with terms of 3 seconds: its timer, and its message to the customer"
call owner POST "$A/Invoice('i1')/App.raise_it" '{"job":"j1","customer":"asha","amount":4200,"reference":"inv-1","terms":3000}'
sleep 8
call owner GET "$A/Invoice('i1')"
call owner GET "$A/Customer('asha')"
note "---- the outside call"
call owner POST "$A/Invoice('i2')/App.raise_it" '{"job":"j1","customer":"asha","amount":1000,"reference":"inv-2","terms":3600000}'
call owner POST "$A/Invoice('i2')/App.charge" '{}'
sleep 8
note "---- eight seconds on, and what the gateway heard: $(cat "$base/out/gateway" 2>/dev/null | wc -l) requests"
call owner GET "$A/Invoice('i2')"
note "---- a second version of the app, over a deployed one"
sed 's/A customer has an email/A customer must have an email/' "$spec" >"$base/out/second.qnt"
callf owner POST "/apps/$app/bundles" "$base/out/second.qnt"
note "---- what an operator may ask"
call platform GET "/status"
call platform GET "/status/$app"
note "---- 40 mechanics, one by one, each with how long it took"
printf 'header = "Authorization: Bearer %s"\n' "$(cat "$base/keys/owner.token")" >"$base/keys/curl.conf"
for i in $(seq 1 40); do
  t=$(now); code=$(curl -sS --config "$base/keys/curl.conf" -o /dev/null -w '%{http_code}' -X POST -H "Idempotency-Key: m$i" --data-binary '{"name":"M"}' "http://127.0.0.1:$port$A/Mechanic('m$i')/App.hire"); printf '%s:%s ' "$code" "$(took "$t")"
done | tee -a "$log"; note ""
uptime | tee -a "$log"
