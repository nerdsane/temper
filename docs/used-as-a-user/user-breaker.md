# user-breaker: Temper used by someone whose machines and network are bad

One agent, using Temper as a person would, learning from `docs/FIRST-RUN.md`, `docs/first-run/spec.qnt` and `tools/first-run/run.sh`. Everything below is real HTTP from a separate process to a real `temper-serve`, on a real SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`), real disk and real admission, on one workspace, `workspace-temper-v2-2`, whose load stayed between 40 and 100 on 16 threads the whole time. Keys were made for the run, in files, and never printed. The apps are invented: `tally` (a counter whose `bump` adds exactly one, so "done twice" shows as a number) and `seat` (a seat only one person can book). Their text is at the end.

Findings are numbered as in `docs/DST-FINDINGS.md`.

## Getting started, as a person

| Tried | Answer | Commit |
|---|---|---|
| `temper-admission --bundle docs/first-run/spec.qnt --store <dir>`, tools as `run.sh` sets them | `admission: will not run: the proof checker is not the one this release's key names`, of every bundle. **Finding 57**, fixed | 1aaa8c75 |
| The same, after the fix | `admission: admitted b9a553982cc3...`, verdict `1-1-5-0-3.verdict` | 6207b3e8 |
