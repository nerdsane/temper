# Red before green: a credential bound to one app acts only there

What `temper-v2 dst a_pass_acts_only_in_its_app --seed 0 --seeds 8` printed at efef6f952f, before
`POST /tenants/<id>/issuers` took an app, on the warm pool (temper-v2-warm, 16 CPUs), 25 November 2026. Seeds 0 to 7 all
failed the same way, at the platform's binding of the runs issuer to the app `here`.

## The binding route takes no app (S-AUTH-02)

scenario=a_pass_acts_only_in_its_app seed=0 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 14082: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=1 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 9262: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=2 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 13134: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=3 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 13198: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=4 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 9235: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=5 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 9284: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=6 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 8715: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done
scenario=a_pass_acts_only_in_its_app seed=7 commit=efef6f952f0aca300ad5a43429afd20b87cda521 assertion=transition 13659: the platform's binding of https://runs.example/ was told 400 {"code":"malformed_body"}, where it should be done

## A pass bound to one app gives grants in it (S-AUTH-02)

What `temper-v2 dst a_pass_acts_only_in_its_app --seed 0 --seeds 8` printed at e23bf6e376, main 8405e15079 with this
scenario, on the warm pool (temper-v2-warm-10), 28 November 2026. Seeds 0 to 7 all failed the same way: the tenant's
person and an agent managing apps for them gave the role owner (done), and the pass bound to `here` acting for that
person was told 200 where it should be refused 403. The grant route with no tenant read the app as the platform
(ReadApp), so S-AUTH-02's rule never ran there. With the grant route asking ReadAppToChange as the caller, all 8 pass.

scenario=a_pass_acts_only_in_its_app seed=0 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 27948: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"ba1775a06fcf8e9ed43806b2eff0a096cde12c4fe1114c6d1c7f7f1adf4f407b"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=1 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 13624: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"93c08f06f2239a2329b68bb9dcd78c01df2a5d0235164d3afa8f4affd66d1ec5"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=2 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 16859: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"21161285e4f4b5fccdd63e5061e42e3dfab447c4b45dc69d432c16dd7cc5567e"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=3 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 14596: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"d4566aea0358fb6f8ad867b4da6a87de3ed9669223cdf6c0b6ed6aacd3018ca7"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=4 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 10660: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"0089a3b230470e4e2a8e5177e700ba8832d2158a6fccbd61f24fc3d2af6dba3c"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=5 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 19756: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"1818a21d515ae0d5019f120803cdf47ad7e207a9611f190b0b49ad8c3be520a3"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=6 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 11615: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"b5877fc2c1ab9bae0a86a719cb57fb1f17e10cdda054a6e79e1b5bb4a303aa57"}, where it should be refused 403
scenario=a_pass_acts_only_in_its_app seed=7 commit=e23bf6e376c4284e927a2ec1ffb91afc8674b063 assertion=transition 33081: a pass bound to here, acting for the tenant's person, giving the role owner in here, was told 200 {"position":7,"chain_head":"5859fe1196de79b84a611a2f785a935eddeff3691ff7ee15fccfd7fcac816664"}, where it should be refused 403

What `temper-v2 dst an_app_permits_only_itself_as_the_app --seeds 3` printed at 36702c71bd, before a permit to
`CallerApp` was narrowed to the app itself, on the warm pool (temper-v2-warm-7, job v2-storm-reach-1796149700-12581),
1 December 2026. Seeds 0 to 2 all failed the same way: the door made for the seed's app permitted a bump by another
app of its tenant, since `Who::Caller(App)` compiled to `principal is Platform::App`. That run ended at its first wrong
answer; from 8d571eca12 the scenario makes all three asks, so a failure also names the app of another tenant let in.
At the landing merge all 3 seeds pass, twice.

scenario=an_app_permits_only_itself_as_the_app seed=0 commit=36702c71bd2b938b0be1a1a82fe08acde454c913 assertion=a bump by another app of its tenant, principal Platform::App::"a90001", was answered Permit where Refuse was wanted, by the door of app a90000 of tenant 7e0000, whose policy permits bump to CallerApp
scenario=an_app_permits_only_itself_as_the_app seed=1 commit=36702c71bd2b938b0be1a1a82fe08acde454c913 assertion=a bump by another app of its tenant, principal Platform::App::"a90002", was answered Permit where Refuse was wanted, by the door of app a90001 of tenant 7e0001, whose policy permits bump to CallerApp
scenario=an_app_permits_only_itself_as_the_app seed=2 commit=36702c71bd2b938b0be1a1a82fe08acde454c913 assertion=a bump by another app of its tenant, principal Platform::App::"a90003", was answered Permit where Refuse was wanted, by the door of app a90002 of tenant 7e0002, whose policy permits bump to CallerApp
