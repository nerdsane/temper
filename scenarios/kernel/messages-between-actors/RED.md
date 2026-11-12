# Red

Every follow-on ends in a journaled outcome (S-WORK-09), and runs from the log and never from the request (S-WORK-15), on the one real machine through the simulator (`MachineFrom<ParcelsApp>`). Each scenario ran at the commit below, where `MoveMachine` puts a move's intents and messages in its commit and nothing delivers them, and failed on its own assertion on all five seeds from 0 to 4. The lines are for seed 0, and `work_outlives_the_caller_who_hung_up` has seed 1 as well, since even seeds kill the holder too and odd ones only the caller. S-WORK-05's route is proven, so it has no scenario here.

scenario=refusal_behind_a_success_is_journaled seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1423: o-closed's call was answered with success at position 1, and its log holds 0 outcomes of its message: ["Open", "ShipToClosed"]
scenario=refused_intent_and_fire_are_journaled_with_their_cause seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1319: o-doubt's commit at 1 left a IntentDelivery, and 0 commits end it: ["Open", "Doubt", "WhenBounced"]
scenario=failed_receiver_is_never_a_refusal seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1243: o-waits sent d-broken a message at 1, and after 300000 ms no handler has run it: nothing tried
scenario=message_no_receiver_answers_ends_unknown seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 5725: d-broken never answered o-lost's message, and 610285000 ms in o-lost's log holds 0 outcomes of it: ["Open", "ShipToBroken"]
scenario=fan_out_is_not_cut_at_an_invented_limit seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1207: o-spreads's commit at 1 sent a message to Id { record: Name("Depot"), id: OpaqueId("d-spread-0") }, and its log holds 0 outcomes of it: it holds ["Open", "Spread"]
scenario=work_outlives_the_caller_who_hung_up seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 3602: o-hung's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=work_outlives_the_caller_who_hung_up seed=1 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1084: o-hung's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=retried_request_repeats_no_follow_on seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1363: o-retried's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=stalled_reader_delays_no_follow_on seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 1087: o-read's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=every_follow_on_ends_once_under_faults seed=0 commit=1872e916b6c0c50555ff9fdf5ebcdbb71ff94cca assertion=transition 10101: f0's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "ShipToNowhere", "Reminded"]

What that commit added for these to read, with nothing doing the work yet: `CommitRecord::message_outcome`, with `MessageOutcome` and `MessageEnded`, where a sender's log journals how a message ended, naming the position of the commit that holds it and its step, its index in that commit's `follow_ons` and `follow_on_keys`; and `ALLOWED_CLOCK_SKEW` and `MESSAGE_RESEND_BOUND` in `limits.rs`. Those two values can change, since the scenarios read them from there.

What these scenarios read of a finished machine, which the builder can say is wrong:

- A receiver's decision is a commit under `Cause::Message` and the key its sender's commit stored at that step. A refused one wrote nothing and left nothing.
- An intent's move commits under `Cause::IntentDelivery`, under the stored key, with `caused_by` naming the commit that left it.
- A sender's outcome names its cause by `caused_by` too. A declared path runs in that same commit, as its `action`, as the model's M-3 has it. A message that ended unknown waited at least the bound and twice the skew in commit time.
- Under no faults a follow-on ends within `SOON_MS`, and a message whose receiver was mended within `WATCHED_MS`. So a resend's backoff has to stay under that.

What they don't reach yet, since no machine for it exists on main, so S-WORK-09 and S-WORK-15 aren't wholly covered here:

- S-WORK-09's charge to the app's budget and a reached budget. `BundleLimit` holds no budget of follow-ons (S-TENANT-03). "Counted by that cause" is read from the logs, where each outcome names its cause, and no counter exists.
- A reached chain bound, which is S-WORK-16's. `fan_out_is_not_cut_at_an_invented_limit` holds only that a bound on fan-out, when it comes, journals what it refuses.
- Module and effect answers, and in S-WORK-15 the outside effect its plant names (S-MODULE-11, S-WORK-07).
- The default that a deleted app's message lands with its outcome dropped and counted (S-WORK-06, S-TENANT-09).

`every_follow_on_ends_once_under_faults` runs without a full disk, as the timers' scenarios do and for their reason: a due timer on a full disk spends no retry and runs again with no time passing, and a timer is what a pending message wakes by.

`messages_land_in_their_senders_log_order` names S-WORK-05, whose route is proven, as `a_delivery_fires_only_a_live_due_arming` names S-WORK-02: it is what `checks/49-messages-between-actors` runs of the program, since the proof and the model say nothing of the code. It ran at the commit below, with nothing delivering a message yet, and failed on its own assertion on seeds 0 to 2. It has an app of its own, since no message in `parcels.rs` can fail on a receiver that takes the next one.

scenario=messages_land_in_their_senders_log_order seed=0 commit=eb1bd2abc39dbff1339b0ad16bb1c86a1b89dfe2 assertion=transition 5839: k-together was freed and sent two messages, and its log holds ["Stick", "Free"]

The lines above can no longer count. The builder found two mistakes in these scenarios, which are fixed now. `pass_days` in `parcels.rs`, which every scenario here shares, jumped past every lease and brought no node back, so no timer ran for the rest of the week and a correct machine could not end a message. `retried_request_repeats_no_follow_on` asked once over the connection the crash had broken, and that first request rightly hears the connection broke, so it now asks again with `ask_again`. The builder also added `an_intent_that_cannot_run_yet_is_not_lost` and a `Hold` action to `messages_land_in_their_senders_log_order`, which have no red of their own until the lines below.

So every scenario here ran again at the commit below, on a branch from `c3a8364`, the last commit before the machine, with main merged in and these edits on top. Nothing delivers a message there, so each is a first kind of red, and failed on its own assertion on all three seeds from 0 to 2.

scenario=refusal_behind_a_success_is_journaled seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1423: o-closed's call was answered with success at position 1, and its log holds 0 outcomes of its message: ["Open", "ShipToClosed"]
scenario=refused_intent_and_fire_are_journaled_with_their_cause seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1319: o-doubt's commit at 1 left a IntentDelivery, and 0 commits end it: ["Open", "Doubt", "WhenBounced"]
scenario=failed_receiver_is_never_a_refusal seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1243: o-waits sent d-broken a message at 1, and after 300000 ms no handler has run it: nothing tried
scenario=message_no_receiver_answers_ends_unknown seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 23985: d-broken never answered o-lost's message, and 613665000 ms in o-lost's log holds 0 outcomes of it: ["Open", "ShipToBroken"]
scenario=fan_out_is_not_cut_at_an_invented_limit seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1207: o-spreads's commit at 1 sent a message to Id { record: Name("Depot"), id: OpaqueId("d-spread-0") }, and its log holds 0 outcomes of it: it holds ["Open", "Spread"]
scenario=work_outlives_the_caller_who_hung_up seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 3602: o-hung's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=work_outlives_the_caller_who_hung_up seed=1 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1084: o-hung's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=retried_request_repeats_no_follow_on seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1363: o-retried's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=stalled_reader_delays_no_follow_on seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 1087: o-read's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "Reminded"]
scenario=every_follow_on_ends_once_under_faults seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 10101: f0's commit at 1 left an intent, and its log holds 0 moves under its key: it holds ["Open", "Ship", "ShipToNowhere", "Reminded"]
scenario=an_intent_that_cannot_run_yet_is_not_lost seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 2312: k-held left an intent that can't run, and in 600000 ms 1 runs tried it
scenario=messages_land_in_their_senders_log_order seed=0 commit=0996f493171c8f83b1d00bc8870a23055c687618 assertion=transition 5839: k-together was freed and sent two messages, and its log holds ["Stick", "Free"]

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=messages_land_in_their_senders_log_order seed=0 commit=401efc9e46664ede165883dd05f60e279a2e23fb assertion=transition 170: Stick on k-together never reached its log: it holds []

The builder of unique keys found a message went to an actor named by its receiver's id alone, and came back to one named by the sender's, when the door names an actor `<Set>-<id>`. So a record a message made or moved was one the door could not read. `a_message_reaches_the_name_the_door_gives_its_receiver` holds that, and at the commit below it fails on its own assertion on four seeds of four, through `ws-run`.

scenario=a_message_reaches_the_name_the_door_gives_its_receiver seed=1 commit=18bdfa73b7f3335cda09aae7e299d81c619085f2 assertion=transition 1684: a message went to an actor named by its id alone, d-ready, whose log holds ["Receive"], and the door reads Depot-d-ready


## Asked as a node's door asks (DST-FINDINGS 110)

Every send now goes to the actor the door names for its receiver's type and id, `<Set>-<id>`, as on a node (`work/lang-names`, 2fd0cacbc, DST-FINDINGS 110). These scenarios asked each record by its id alone and read its log under that name, so their messages went to actors nothing read. Each now asks and reads each record as a node's door does, through `at_the_door` in `parcels.rs`, which calls the kernel's `name_at_the_door`, and the workload asks the same way. No assertion changed its point. So a scenario asked that way passes before the fix too: there a sender the door named already sent to the door's name. Each red is at the commit below, which takes the door's naming out of `name_to_send_to` for that one commit, as it was before 7f4f1a651, so every send goes to its receiver's id alone. Each failed there on its own assertion on seeds 0, 1 and 2, through `ws-run`. Two commits later the line is back byte for byte.

`a_message_to_an_id_two_types_share_reaches_its_own_type` is new. An order asked by its id alone, `twin`, tells the depot `twin`, which must decide it in `Depot-twin`. Where a sender named by its id alone sends to an id alone, as on main, the message lands in the order's own log and is refused there, which is the line it fails on below.

scenario=refusal_behind_a_success_is_journaled seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1668: Depot-d-closed was sent one message, and 0 commits decide it: ["Stock", "Close"]
scenario=refusal_behind_a_success_is_journaled seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1676: Depot-d-closed was sent one message, and 0 commits decide it: ["Stock", "Close"]
scenario=refusal_behind_a_success_is_journaled seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1420: Depot-d-closed was sent one message, and 0 commits decide it: ["Stock", "Close"]
scenario=failed_receiver_is_never_a_refusal seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1319: Order-o-waits sent Depot-d-broken a message at 1, and after 300000 ms no handler has run it: nothing tried
scenario=failed_receiver_is_never_a_refusal seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1327: Order-o-waits sent Depot-d-broken a message at 1, and after 300000 ms no handler has run it: nothing tried
scenario=failed_receiver_is_never_a_refusal seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1063: Order-o-waits sent Depot-d-broken a message at 1, and after 300000 ms no handler has run it: nothing tried
scenario=message_no_receiver_answers_ends_unknown seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 45743: with no answer it should have ended unknown on its path, and it ended Some(Refused { reason: NoSuchRecord }) in Bounced
scenario=message_no_receiver_answers_ends_unknown seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 45727: with no answer it should have ended unknown on its path, and it ended Some(Refused { reason: NoSuchRecord }) in Bounced
scenario=message_no_receiver_answers_ends_unknown seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 51648: with no answer it should have ended unknown on its path, and it ended Some(Refused { reason: NoSuchRecord }) in Bounced
scenario=fan_out_is_not_cut_at_an_invented_limit seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1809: Depot-d-spread-0 was sent one message, and its log decides 0
scenario=fan_out_is_not_cut_at_an_invented_limit seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1809: Depot-d-spread-0 was sent one message, and its log decides 0
scenario=fan_out_is_not_cut_at_an_invented_limit seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1545: Depot-d-spread-0 was sent one message, and its log decides 0
scenario=work_outlives_the_caller_who_hung_up seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 5116: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to Depot-d-ready, and Depot-d-ready's log says None under its key
scenario=work_outlives_the_caller_who_hung_up seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 2591: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to Depot-d-ready, and Depot-d-ready's log says None under its key
scenario=work_outlives_the_caller_who_hung_up seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 4323: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to Depot-d-ready, and Depot-d-ready's log says None under its key
scenario=retried_request_repeats_no_follow_on seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 2920: one write retried three times sent Depot-d-ready 0 messages: ["Stock"]
scenario=retried_request_repeats_no_follow_on seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 2908: one write retried three times sent Depot-d-ready 0 messages: ["Stock"]
scenario=retried_request_repeats_no_follow_on seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 2507: one write retried three times sent Depot-d-ready 0 messages: ["Stock"]
scenario=stalled_reader_delays_no_follow_on seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1448: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to Depot-d-ready, and Depot-d-ready's log says None under its key
scenario=stalled_reader_delays_no_follow_on seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1456: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to Depot-d-ready, and Depot-d-ready's log says None under its key
scenario=stalled_reader_delays_no_follow_on seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1387: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to Depot-d-ready, and Depot-d-ready's log says None under its key
scenario=every_follow_on_ends_once_under_faults seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 8729: Order-f0 journaled a refusal from Depot-d-ready, which nothing here can refuse
scenario=every_follow_on_ends_once_under_faults seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 10520: Order-f0 journaled a refusal from Depot-d-ready, which nothing here can refuse
scenario=every_follow_on_ends_once_under_faults seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 8803: Order-f0 journaled a refusal from Depot-d-ready, which nothing here can refuse
scenario=messages_land_in_their_senders_log_order seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 6097: Sink-k-together was freed and sent two messages, and its log holds ["Stick", "Free"]
scenario=messages_land_in_their_senders_log_order seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 6097: Sink-k-together was freed and sent two messages, and its log holds ["Stick", "Free"]
scenario=messages_land_in_their_senders_log_order seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 4838: Sink-k-together was freed and sent two messages, and its log holds ["Stick", "Free"]
scenario=a_message_to_an_id_two_types_share_reaches_its_own_type seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1295: twin's message to Depot twin should be decided once and applied in Depot-twin, which holds ["Stock"], and the logs that decided a message are [("twin", ["Open", "ShipToTwin", "Receive", "Bounced"])]
scenario=a_message_to_an_id_two_types_share_reaches_its_own_type seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1303: twin's message to Depot twin should be decided once and applied in Depot-twin, which holds ["Stock"], and the logs that decided a message are [("twin", ["Open", "ShipToTwin", "Receive", "Bounced"])]
scenario=a_message_to_an_id_two_types_share_reaches_its_own_type seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1039: twin's message to Depot twin should be decided once and applied in Depot-twin, which holds ["Stock"], and the logs that decided a message are [("twin", ["Open", "ShipToTwin", "Receive", "Bounced"])]

On main's tree, before the naming fix, the same scenario text ran too, at 852b23b7b (origin/main 97d202b10 with these files, a probe kept off every branch that lands): the twelve passed seeds 0 to 2, and `a_message_to_an_id_two_types_share_reaches_its_own_type` failed seeds 0 to 2 on the lines above, with the same traces as at 62be959b2. So the commit before the fix gives the twelve no red, and main fails the new one. At 8a9775495, with the fix, all thirteen passed 20 seeds twice, and so did `a_fire_takes_what_its_arming_stored` and the three here that share `parcels.rs` and `messages_land_in_their_senders_log_order.rs`.

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `messages_land_in_their_senders_log_order` seeds 0,1,2: "Free on Sink-k-together never reached its log: it holds ["St". Cause: under faults in waits (F: reproduce and triage).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `every_follow_on_ends_once_under_faults` seeds 0,1: "Depot-d-ready was asked from node 3 and said NeverRan(NoConn". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 0); under faults in waits (F: reproduce and triage) (seeds 1).
