# Used as a user

What agents did with Temper from outside, as a person or agent would, and what it answered: HTTP over TCP against a running `temper-serve`, with the commit. See "Built isn't done" in `AGENTS.md`.

Each file is a record of runs on 9 and 10 November 2026, at the commits it names, written as it ran. "Today" and "now" in a file mean that day. Main has moved since, and no one has rerun these against it. What changed since that a reader would trip on:

- **App owners.** The kernel holds no app owners since 11 November (decision 191 (l)). Where a record has the app's owner give or take a role, the same routes now take whom the policy of the version the app serves permits.
- **Rules.** An app with rules is admitted since `df51d385`, on the evening of 9 November. A record that says no app with a rule can be admitted is older than that.
- **The vacuity and seed checks.** They run as admission's last step since the unit `vacuity-and-seeds.md` records. A verdict names them as not run only when that step did not run whole.
- **A second version.** A new version over a deployed one is admitted when admission compared it with the version it replaces, and `checks/44-serve-evolves` deploys one on a running node. `new_version_not_checked_yet` now answers only a version admission didn't compare.

For what holds on main, read `docs/NOT-WIRED.md` and `docs/VERIFICATION.md`, not these records.
