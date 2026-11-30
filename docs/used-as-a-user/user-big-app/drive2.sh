# ---- the shop's second day: timers, the outside call, a restart, a second version, many at once
note "---- set up"
call owner POST "$A/Customer('asha')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha"}'
call owner POST "$A/Part('chain')/App.list_part" '{"sku":"CHN-9","price":2500}'
call owner POST "$A/Part('chain')/App.receive" '{"count":20}'
call owner POST "$A/Mechanic('mo')/App.hire" '{"name":"Mo"}'
note "---- an invoice with terms of 3 seconds: its timer, and its message to the customer"
call owner POST "$A/Invoice('i1')/App.raise_it" '{"job":"j1","customer":"asha","amount":4200,"reference":"inv-1","terms":3000}'
call owner GET "$A/Invoice('i1')"
sleep 8
note "---- eight seconds on"
call owner GET "$A/Invoice('i1')"
call owner GET "$A/Customer('asha')"
note "---- the outside call"
call owner POST "$A/Invoice('i2')/App.raise_it" '{"job":"j1","customer":"asha","amount":1000,"reference":"inv-2","terms":3600000}'
call owner POST "$A/Invoice('i2')/App.charge" '{}'
call owner GET "$A/Invoice('i2')"
sleep 8
note "---- eight seconds on, and what the gateway heard: $(wc -l <"$base/out/gateway" 2>/dev/null) requests"
call owner GET "$A/Invoice('i2')"
note "---- the same key again gets the same answer, and moves nothing"
key_prefix=fixed; n=500
call owner POST "$A/Part('chain')/App.receive" '{"count":1}'
n=500
call owner POST "$A/Part('chain')/App.receive" '{"count":1}'
n=500
call owner POST "$A/Part('chain')/App.receive" '{"count":99}'
call owner GET "$A/Part('chain')"
key_prefix=k
note "---- kill -9, on the same disk and bucket"
stop_node
start_node "${serving[@]}" || exit 1
call owner GET "$A/Part('chain')"
call owner POST "$A/Part('chain')/App.receive" '{"count":1}'
sleep 6
call owner GET "$A/Invoice('i1')"
note "---- a second version of the app, over a deployed one"
sed 's/A customer has an email/A customer must have an email/' "$spec" >"$base/out/second.qnt"
$(dirname "$spec")/../bin/fill "$base/out/second.qnt" "$base/out/second-filled.qnt" "$base/out/second.read"
callf owner POST "/apps/$app/bundles" "$base/out/second-filled.qnt"
note "---- what an operator may ask"
call platform GET "/status"
call platform GET "/status/$app"
note "---- many at once: 30 take 1 from a part holding 21 or so, on 10 threads"
for i in $(seq 1 30); do printf 'POST\t%s\tc%s\t{"count":1}\n' "$A/Part('chain')/App.take" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 10 "$base/out/lines" | tee -a "$log"
call owner GET "$A/Part('chain')"
note "---- one email, ten ids, at once: one wins"
for i in $(seq 1 10); do printf 'POST\t%s\tu%s\t{"email":"race@shop.invalid","name":"R"}\n' "$A/Customer('race$i')/App.sign_up" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 10 "$base/out/lines" | tee -a "$log"
note "---- 200 customers, one by one"
for i in $(seq 1 200); do printf 'POST\t%s\ts%s\t{"email":"c%s@shop.invalid","name":"C"}\n' "$A/Customer('c$i')/App.sign_up" "$i" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 1 "$base/out/lines" | tee -a "$log"
note "---- 200 more on 16 threads"
for i in $(seq 201 400); do printf 'POST\t%s\ts%s\t{"email":"c%s@shop.invalid","name":"C"}\n' "$A/Customer('c$i')/App.sign_up" "$i" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 16 "$base/out/lines" | tee -a "$log"
note "---- 300 moves on one record, one by one"
for i in $(seq 1 300); do printf 'POST\t%s\tr%s\t{"count":1}\n' "$A/Part('chain')/App.receive" "$i"; done >"$base/out/lines"
python3 -I "$here/load.py" "$port" "$base/keys/owner.token" 1 "$base/out/lines" | tee -a "$log"
call owner GET "$A/Part('chain')"
note "---- what the bucket holds, and the disk"
du -sh "$base/data" "$base/s3" | tee -a "$log"
