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
