# The authoring pilot (B-15)

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: an app with rules is admitted since `df51d385`, and admission's last step, the vacuity and seed checks, runs (`docs/used-as-a-user/README.md`). The sessions have not run again: `checks/authoring-pilot/ratchet.txt` is as it was on 9 November.

Can a fresh agent write a v2 app from a plain description? What follows is what ran, on what, and what did not. The numbers are in `checks/authoring-pilot/ratchet.txt`, and `checks/83-authoring-pilot` prints them as `judged elsewhere: ` lines, the one kind of line `temper-v2` shows of a check that passes, so they are in the checks' output. They are in no record the ledger counts, and `temper-v2 status` does not show them.

## What it found

**Written to what the install checks can admit today, Quint is about level with v1 TOML on two apps of three, and worse on the third.** A bundle with no rule and no module is what the install checks admit today, so that is the first set: the description alone.

| App | Quint: median tries, sessions passed | v1 TOML: median tries, sessions passed |
|---|---|---|
| pages | 4, 3 of 3 | 5, 3 of 3 |
| leave | 6, 3 of 3 | 6, 3 of 3 |
| orders | 13, 1 of 3 (the one that passed took 8) | 2, 3 of 3 |

**With what must always hold in the description, two apps of three did not pass in Quint, in any of these sessions: five of the six ran out of admission's budget at the rules' step, and the sixth never reached it. Nothing here tested whether some bundle of those apps could pass.** The rules get actual verdicts from the production explorer, solvers and checker here, and passing means the file declares a rule, every verdict admits the app and admission stops only at the evolution check, which has not landed. `sessions.py` holds to the first of those only since these sessions ran: read again from their records, each of the three that passed had two rules with verdicts, so no number here came from dropping them.

| App | Quint: median tries, sessions passed | v1 TOML: median tries, sessions passed |
|---|---|---|
| pages+rules | 4, 3 of 3, each rule proven | 5, 3 of 3 |
| leave+rules | 13, 0 of 3 | 5, 3 of 3 |
| orders+rules | 13, 0 of 3 | 2, 3 of 3 |

Five of those six sessions got through the skin in 5 to 10 tries, reached the rules' step, and spent the rest of their 12 tries there. The rules are as plain as "an order's total is never below 0", and the record says `explored to depth 4: 218 states, 15000 moves tried; cvc5 0 z3 0 checker 0; ran out of states per rule`. No solver is asked once the search runs out (`crates/temper-admission/src/rules.rs`), and nothing the author reads says what to do about it, so the sessions kept changing their rules and their moves, with no change in what they were told. The sixth session never got past `FieldOfNoRecord`.

**Sesh's to decide**, as G-44 asks when agents fail far more in Quint. Whether B-04's budgets are the ones to keep is already his, in `promises/held.txt`: this is what they come to for an agent writing a small app. The first set says a bundle admission takes can be written, which is not yet an app that runs as described: see "What a pass does not say". The second says that apps of about ten moves, with two simple rules each, got no passing verdicts in any of these sessions, while one of four moves with two such rules did, in all of them.

## What cost tries

Refused tries over every Quint session, by the reason admission gave.

| Reason | Without rules | With rules | What was written |
|---|---|---|---|
| out of states per rule | | 24 | Above |
| `FieldOfNoRecord` | 14 | 7 | `l.quantity`, a field of a lambda's parameter over a list of records, in `foldl` or `select`. A session took up to 6 tries in a row, and the two that failed in the first set ended here, and both had tried child records on the way |
| `UnknownName` | 12 | 14 | Mostly the value a timer arms, `DoExpire(Nothing)`: the library says `input: a`, and the small app has no timer, so sessions guessed `Expire`, `AutoCancel`, `Do_auto_cancel` |
| `LabelsDiffer` | 8 | 9 | `input: Nothing` for the same, among others. It names nothing, only a line and a column, and one session spent 8 tries on it |
| `Parse` | 6 | 5 | `(acc: int, l: Line) => ...`, a lambda's parameter with a type, and `type Msg = line_record::Do` |
| `UnknownType` | 5 | 5 | `type Status = Open`, one status written with no leading bar, and a child's id type |

v1's sessions lost theirs to TOML its parser refused and, with several entities, to dropped reactions.

## What ran

| | |
|---|---|
| Sessions | 36, each `claude -p` with no tools, no settings, no MCP and no files, from an empty directory: 3 sessions of each of 3 apps in each of 2 skins, in each of 2 sets. `checks/authoring-pilot/sessions.py`, on the laptop, 9 November 2026. They cost $58.60 |
| The agent | The CLI's `sonnet`, which was `claude-sonnet-5-5` in every session. It is one model, so these numbers say nothing of another |
| What a Quint session is told | The library's own text (`crates/temper-quint/src/library.rs`), one small app (`checks/explorer/gate_apps/all_proven.qnt`, without its rule in the first set), the description, and that a rule or a module can't be admitted today in the first set. Nothing else exists for an author yet |
| What a TOML session is told | v1's `skills/temper-developer/SKILL.md` and `docs/predicates.md`, the specs of its `weather-tracker` reference app, one Cedar policy, and the description |
| Each try | Quint: the pilot's own generator (`checks/authoring-pilot/fill.rs`), then the built `target/debug/temper-admission` with its pinned tools, on a workspace, at `cdc3181c` for the first set and `db2395c9` for the second. TOML: v1's own `temper verify`, with what it said going back word for word |
| v1 | arni-labs/temper at `79fae031`, its `temper-cli` built for release on the laptop: `ws-run` sends only v2's code to a workspace, so v1's binary runs here, against `~/.local/opt/z3-4.15.4.0` |
| The apps | Three of my writing, `checks/authoring-pilot/apps/*/description.txt` and `must-hold.txt`, after v1's `oncall` and `ecommerce` reference apps, and a leave request with a message between two records. They are not UniKon's: that corpus is private and stays off the background checks' machines, and this check and its plant run there. SPEC says "three corpus apps", so no corpus app has been measured: that is Sesh's to rule on, and `promises/held.txt` holds the row until he has |
| A try's count | One reply holding the app is one try. 12 tries, and a session that used them up counts as 13 |
| What goes to Sesh | A rise of more than 2 tries in an app's Quint median, any fall in the sessions that passed, a rise of more than 2 refusal classes or any fall in the share with no module, each over a run of at least 3 sessions, as `checks/authoring-pilot/ratchet.txt` states. A row with no session passed at the cap, `orders+rules` and `leave+rules`, can't get worse in tries or sessions passed, so only its classes can show it |
| A share with no module | Moves that call no module, of all moves in the passing bundle. It is 100% everywhere, and it can't yet be less: the install checks refuse a bundle naming a module, and `temper verify` refuses a module with no compiled file, which a session with no tools can't make. So this says nothing yet |

Sessions' transcripts stay on the laptop, under `~/.cache/temper-authoring-pilot/`, and are not in this repo.

## What a pass does not say

- **No check holds an app to its description, and one that passed does not do what its description says.** A pass says the install checks took a bundle, and not that the app does what was asked. Read against their descriptions, by one reader who wrote those, the three pilot bundles looked right, but for `orders` keying its lines by product name, so two lines of one product are one. Then `pages` ran, once, on the production machine under the production authorizer, with no faults: a scratch scenario at `a738dc84`, seed 0, not on main. A person raised a page, its escalation came due, and the fire committed as `PolicyRefused`, by that person, writing nothing, so that page never escalates. A move the kernel starts goes through the authorizer as the principal of the commit that armed it, and the bundle permits `escalate` to `CallerPlatform` alone. Admission doesn't show this, and nothing a session is told says it. `orders` permits `expire` the same way and `leave` has no statement for `lapse`, `take`, `approved` or `declined`, so they look to come to the same: that is read in them, and did not finish running.
- **Orders' two sides are not the same app.** The one v1 app I read keeps no line at all, only a count and a total the caller works out, and it passed on its first try: `temper verify` doesn't look for "a line belongs to its order". The Quint session that passed kept lines as maps on the order, and no Quint session that passed used child records.
- **The first set has no rule in it.** It measures the language and the policy, not writing a rule.
- **The classes are not comparable across skins,** since each skin's are its own tool's. A class's count compares a skin with its own earlier runs.

## What did not run

- `plants/B-15`: an agent who did not write the check writes it, so the check has not been seen to catch a parser change. It holds three bundles that the parser and loader take now.
- Admission's later steps: a bundle's basis still names the evolution check and the vacuity and seed checks as not run.
- Sessions on any other model, on modules, or on one of the corpus's own apps.
- Anything that runs these sessions again: `docs/NOT-WIRED.md` says so. A rise can only be seen by a run of `sessions.py`, which cost $24 and $35 for the two sets here.
- All the checks: only `checks/83-authoring-pilot` and `checks/50-ledger` ran. The first passed on the merged tree, and it exited 1 when one bundle was changed by hand on a workspace to hold a construct the skin refuses. That shows it can fail, and is no plant. What `sessions.py report` says of a rise was seen on made-up run files on a scratch copy, on the laptop, and no actual run has risen. A try's refusal of a file with no rule was seen with a scripted `admit`, and no session has met it.
- `orders` or `leave` on the production machine: their runs were cut off when the workspaces stopped answering. `pages` ran on one seed, and nothing ran under a fault.
