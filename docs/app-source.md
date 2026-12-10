# App sources: Tensorlake Git

Decision 190: an app comes in through a pluggable app source, and UniKon's comes from Tensorlake Git. This note says
what a source must give, how a Tensorlake Git repository is named and read, and what the node takes from it.

## What a source gives

`AppSource::resolve` (crates/temper-api/src/source.rs) turns a ref into a pinned ref (kind, locator, the bundle's
directory, one immutable id), the bundle's bytes, and the hash it claims for them. The source is a program outside the
node (`temper-source`), and no node links it.

- **An exact id.** A remote is read only at a whole commit id (40 or 64 hex digits). A branch, a tag or a short id can
  move or be ambiguous, so `temper-source` refuses one for a remote, and the node refuses a pinned ref that names one.
- **Verifiable content.** The bundle is the files under the directory at that commit's tree, read from git's own
  objects, which git checks against their ids as they arrive (`transfer.fsckObjects`). The claim is the bundle hash of
  those bytes; the bundle route recomputes it and refuses a mismatch (`claimed_hash_differs`).
- **No mutable ref trusted.** Branches are only the way objects arrive (below); nothing is read through one.

## Tensorlake Git

- **Name.** A repository is `https://git.tensorlake.ai/<project>/<repo>` for git (the locator as given);
  `https://git.tensorlake.ai/project/<project>/repos/<repo>/...` is its REST API, which git does not speak (404). The
  kind is `git`: Tensorlake Git is plain git, so the same source reads GitHub or a local mirror.
- **Authentication.** A read-only token scoped to that one repository (`POST
  api.tensorlake.ai/artifact-storage/v1/token` with `{"repo": ..., "read_only": true}`; check the answered scopes say
  only `git:read`, since a repository that does not exist yet answers write scopes). The operator keeps it in a git
  credentials file (`https://t:<token>@git.tensorlake.ai`, mode 600), whose path is the source's fourth argument. Only
  git reads it, through `credential.helper=store`: the token is never an argument, a flag or an environment value.
- **How it is read.** `git clone --bare --no-tags` into a directory that is not there yet: every branch, at no depth.
  Two Tensorlake Git traps decide this. A fetch at depth 1 can leave out trees the commit shares with its parent
  (Garden: tensorlake-git-depth1-leaves-tree-out), and a want by object id is refused, so a commit is had only through a
  branch that holds it, and the whole repository comes. A fresh directory each time means a commit is found only if this
  repository holds it now. Git follows no redirect (`http.followRedirects=false`) and speaks only HTTPS
  (`protocol.allow=never`, `protocol.https.allow=always`); any credential helper set elsewhere is cleared first.
- **Refused.** A commit id the repository does not hold (`not resolved`), a branch or tag for a remote, a directory
  that already exists, and a path at that commit that is a file or holds no files.

## What the node takes

Nothing from the network. The node never reaches Tensorlake Git and holds no git credential: it is given bytes, the
claim and the pinned ref on `POST /apps/<app>/bundles`, as headers `x-temper-claimed-bundle` and `x-temper-source`
(`git <locator> <path> <id>`, as `temper-source` printed it).

- It recomputes the hash and refuses a mismatch; admission's verdict names those bytes' hash.
- A pinned ref is taken only beside a claim, and only naming a whole object id; otherwise `400 malformed_source`.
- The ref is journaled on the proposal's row of the app's control log, beside its proposer, and gives no identity or
  power (S-EVOLVE-08). The deploy's answer names it with its proposal, and `GET /apps/<app>/bundles/<proposal>` reads it
  back from the log.

## Why the token is not in the vault

The lead's brief asked for credentials in v2's sealed vault and egress model. The vault opens a value only inside a
node, for the egress adapter's outside calls, and decision 190 and docs/ARCHITECTURE.md keep the source outside every
node, so no source could reach it. Making the node fetch would put a git client and repository credentials in the
node. The token is the operator's, in a file only git reads (logged for Sesh in needs-sesh.md, W-source).

## Checks

- `a_pinned_ref_names_one_commit` (scenarios/lists/sources.rs, `U-SOURCE-01`): the node's part under the
  storm's faults, and a whole pinned ref proposed signed for an app the run made, journaled and read back the same.
- `checks/44-serve-app-source`: the local-directory source end to end.
- Live: a test app pushed to a Tensorlake Git repository, pinned by commit id, admitted and installed on the staging node;
  an unknown commit and a tampered bundle are refused (W-source's report in the overnight state).
