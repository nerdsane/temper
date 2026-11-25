# Red before green: a binding's keys follow the set the platform last named

What `temper-v2 dst keys_follow_the_binding --seed 0 --seeds 8` printed at f756f22131, before
`POST /tenants/<id>/issuers/keys` existed, on a Tensorlake box (16 CPUs), 25 November 2026. Seeds 0 to 7 all failed the
same way, each when the platform first named the pair's keys a and b.

## Setting a binding's keys has no route (S-AUTH-02)

scenario=keys_follow_the_binding seed=0 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 15147: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=1 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 9393: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=2 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 12841: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=3 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 12973: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=4 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 8864: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=5 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 11004: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=6 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 8531: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
scenario=keys_follow_the_binding seed=7 commit=f756f22131b20c1db85a3290a870d49baf61870e assertion=transition 13549: the platform's rotate_keys naming keys a and b was told 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/issuers/keys"}, where it should be done
