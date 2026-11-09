# ---- the shop's first day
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
call owner POST "$A/Job('j1')/App.quote" "{\"customer\":\"asha\",\"part\":\"chain\",\"mechanic\":\"mo\",\"count\":1,\"labour\":3000}"
call owner GET "$A/Job('j1')"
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
