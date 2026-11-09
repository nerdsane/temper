# Red

S-DOOR-02 and S-DOOR-03. Each scenario ran at the commit below through real platform logs on real nodes under the seed's faults, with the kernel's one client over the simulator's outside world. The production signatures are real and their bodies are not yet doing the work: `Vault::make_key`, `destroy_key`, `write` and `read` in `crates/temper-egress/src/vault.rs` each answer `NoSuchValue`, `EgressDoor::call_with_key` refuses every call as `NotDeclared`, and the platform log's `WriteVaultKey` refuses every request as `NotAllowed`. `KeyHandle::in_header` holds neither the destination nor the prefix it is given, since a handle has nowhere to put them yet.

Each failed on seeds 1, 2 and 3 on the same assertion: all nine meet the unfinished vault at the first step they share, storing a new app's data key on the store, so nothing past that step has run yet. That is red on the missing behaviour, and it says nothing yet of the assertions after it.

scenario=a_secret_stays_inside_when_the_door_fails seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=an_echoed_secret_goes_no_further seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=no_template_or_variable_reads_a_secret seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=a_presented_credential_stays_inside seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=a_vault_value_opens_only_where_it_was_sealed seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=a_vault_key_resolves_only_in_its_scope seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=writers_are_a_person_or_the_platform seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=a_vault_write_compares_and_sets seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue
scenario=the_vault_outlives_any_node seed=1 commit=34c73013764f177d6a2cd431ecdb4fc3a7763797 assertion=storing an app's data key had to work, and it said NoSuchValue

S-DOOR-02's scenarios run no module, since `temper-scenarios` doesn't link `temper-wasm`, so a module's trap is not in the scan: `docs/NOT-WIRED.md` says so. This binary has no environment, so `no_template_or_variable_reads_a_secret` shows no expansion happens by the text a far side hears, and no canary goes into a variable. S-DOOR-03's L2-149 is named by the entry with nothing said of it there, so no assertion here is written for it by name.
