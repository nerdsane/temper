# ---- a timer, looked at closely
call owner POST "$A/Customer('asha')/App.sign_up" '{"email":"asha@shop.invalid","name":"Asha"}'
call owner POST "$A/Invoice('i1')/App.raise_it" '{"job":"j1","customer":"asha","amount":4200,"reference":"inv-1","terms":3000}'
call owner GET "$A/Invoice('i1')/\$history"
sleep 1
call owner GET "$A/Invoice('i1')"
sleep 8
call owner GET "$A/Invoice('i1')"
call owner GET "$A/Invoice('i1')/\$history"
sleep 20
call owner GET "$A/Invoice('i1')"
note "---- the same on a job, whose timer is seven days: nothing should move"
call owner POST "$A/Job('j1')/App.quote" '{"customer":"asha","part":"p","mechanic":"m","count":1,"labour":1}'
sleep 5
call owner GET "$A/Job('j1')/\$history"
grep -n 'Invoice-i1' "$base/out/node.log" | cut -c1-500 | tee -a "$log"
