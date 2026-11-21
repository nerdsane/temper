use temper_api::source::{AppSource, NotResolved, PinnedRef, Resolved, SourceRef, names_a_pin};
use temper_io::{ExitCode, FinishedBytes, arguments, find_on_path, run_for_bytes, say};
use temper_ir::bundle::{BundleFile, bundle_of_files};
use temper_ir::hash::hex_of;

const KIND: &str = "git";
const PROGRAM: &str = "git";
const PROMISOR: &str = "^(extensions\\.partialclone|remote\\..*\\.promisor)$";
const USAGE: &str = "usage: temper-source <git directory> <branch, tag or commit> <the bundle's directory in it>, or \
                     temper-source <https URL of a git repository> <commit id> <the bundle's directory in it> <git \
                     credentials file> <a directory that is not there yet>: it says what it pinned, the hash it claims, \
                     and the bundle's bytes in hex";
/// A remote repository is read over HTTPS alone (Tensorlake Git, decision 190).
const REMOTE: &str = "https://";

/// A git repository: a directory on this machine, or one reached over HTTPS and copied whole into a new directory first.
struct GitDirectory {
    git: String,
    /// For a remote repository: the git credentials file (`git credential-store`'s form) that holds a read-only token
    /// for it, which only git reads, and the new directory its copy goes in.
    remote: Option<(String, String)>,
}

fn not_resolved(why: String) -> NotResolved {
    NotResolved { why }
}

impl GitDirectory {
    fn ran(&self, args: &[&str]) -> Result<FinishedBytes, NotResolved> {
        // A replace ref would give another object's bytes under the id asked for, so git reads none; by git 2.41's
        // source, a git before 2.42 reads them again under core.useReplaceRefs, so that is set off too.
        let mut asked = Vec::from(["--no-replace-objects", "-c", "core.useReplaceRefs=false"].map(str::to_owned));
        asked.extend(args.iter().map(|arg| (*arg).to_owned()));
        run_for_bytes(&self.git, &asked)
            .map_err(|failure| not_resolved(format!("git did not run: {} ({})", failure.doing, failure.kind)))
    }

    fn output(&self, args: &[&str]) -> Result<Vec<u8>, NotResolved> {
        let ran = self.ran(args)?;
        if matches!(ran.code, Some(0)) {
            return Ok(ran.output);
        }
        Err(not_resolved(format!(
            "git {} ended {:?}: {}",
            args.join(" "),
            ran.code,
            ran.errors.trim()
        )))
    }

    fn line(&self, args: &[&str]) -> Result<String, NotResolved> {
        let output = self.output(args)?;
        let text = String::from_utf8(output)
            .map_err(|_| not_resolved(format!("git {} printed what is not text", args.join(" "))))?;
        Ok(text.trim().to_owned())
    }
}

impl GitDirectory {
    /// The whole remote repository, copied into a new directory: every branch, at no depth. A fetch at depth 1 leaves
    /// out trees a commit shares with its parent on Tensorlake Git, and it refuses a want by object id, so a commit is
    /// had only through a branch that holds it. Git checks each object against its id as it comes. Its credentials come
    /// from the operator's file, never an argument or the environment; it follows no redirect and speaks only HTTPS.
    fn copied(&self, url: &str, version: &str) -> Result<String, NotResolved> {
        let Some((credentials, into)) = &self.remote else {
            return Err(not_resolved(format!(
                "{url} is remote, and no credentials file and new directory were given"
            )));
        };
        if !names_a_pin(&format!("git {url} . {version}")) {
            return Err(not_resolved(format!(
                "{version} is not a whole commit id, and a remote's branch or tag can move: only an id is pinned"
            )));
        }
        let helper = format!("credential.helper=store --file={credentials}");
        let settings = [
            "credential.helper=",
            helper.as_str(),
            "http.followRedirects=false",
            "protocol.allow=never",
            "protocol.https.allow=always",
            "transfer.fsckObjects=true",
        ];
        let mut args = Vec::new();
        for setting in settings {
            args.extend(["-c", setting]);
        }
        args.extend(["clone", "--bare", "--no-tags", "--quiet", "--", url, into]);
        self.output(&args)?;
        Ok(into.clone())
    }
}

impl AppSource for GitDirectory {
    fn resolve(&self, asked: &SourceRef) -> Result<Resolved, NotResolved> {
        let remote = asked.locator.starts_with(REMOTE);
        let copy = if remote {
            Some(self.copied(&asked.locator, &asked.version)?)
        } else {
            None
        };
        let at = copy.as_deref().unwrap_or(&asked.locator);
        let mut locator = self.line(&["-C", at, "rev-parse", "--absolute-git-dir"])?;
        if remote {
            locator.clone_from(&asked.locator);
        }
        let promised = self.ran(&["-C", at, "config", "--get-regexp", PROMISOR])?;
        if !promised.output.is_empty() || !matches!(promised.code, Some(0 | 1)) {
            return Err(not_resolved(format!(
                "{locator} names a promisor remote, or its settings don't read: it may fetch what it lacks, and this \
                 source reaches no network"
            )));
        }
        let commit = format!("{}^{{commit}}", asked.version);
        let id = self.line(&["-C", at, "rev-parse", "--verify", "--end-of-options", &commit])?;
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(not_resolved(format!("{} named no commit by its id", asked.version)));
        }
        let listed = self.output(&[
            "--literal-pathspecs",
            "-C",
            at,
            "ls-tree",
            "-r",
            "-z",
            "--name-only",
            "--full-tree",
            &id,
            "--",
            &asked.path,
        ])?;
        let under = format!("{}/", asked.path);
        let mut files = Vec::new();
        for named in listed.split(|byte| *byte == 0).filter(|named| !named.is_empty()) {
            let named = core::str::from_utf8(named).map_err(|_| {
                not_resolved(format!(
                    "a file under {} at {id} has a name that is not text",
                    asked.path
                ))
            })?;
            let inside = named
                .strip_prefix(under.as_str())
                .ok_or_else(|| not_resolved(format!("{} at {id} is a file, not a bundle's directory", asked.path)))?;
            let object = format!("{id}:{named}");
            let bytes = self.output(&["-C", at, "cat-file", "blob", &object])?;
            let text = String::from_utf8(bytes)
                .map_err(|_| not_resolved(format!("{named} at {id} is not text, and every file of a bundle is")))?;
            files.push(BundleFile {
                path: inside.to_owned(),
                text,
            });
        }
        if files.is_empty() {
            return Err(not_resolved(format!("nothing is under {} at {id}", asked.path)));
        }
        let pinned = PinnedRef {
            kind: KIND.to_owned(),
            locator,
            path: asked.path.clone(),
            id,
        };
        Ok(Resolved::of(pinned, bundle_of_files(&files)))
    }
}

fn main() -> ExitCode {
    let args = arguments();
    let (locator, version, path, remote) = match args.as_slice() {
        [locator, version, path] => (locator, version, path, None),
        [locator, version, path, credentials, into] => {
            (locator, version, path, Some((credentials.clone(), into.clone())))
        }
        _ => {
            say(&format!("source: will not run: {USAGE}"));
            return ExitCode::FAILURE;
        }
    };
    let Some((_, git)) = find_on_path(PROGRAM) else {
        say("source: will not run: there is no git on the search path");
        return ExitCode::FAILURE;
    };
    let asked = SourceRef {
        locator: locator.clone(),
        path: path.clone(),
        version: version.clone(),
    };
    let resolved = match (GitDirectory { git, remote }).resolve(&asked) {
        Ok(resolved) => resolved,
        Err(not) => {
            say(&format!("source: not resolved: {}", not.why));
            return ExitCode::FAILURE;
        }
    };
    let pinned = &resolved.pinned;
    say(&format!(
        "source: pinned {} {} {} {}",
        pinned.kind, pinned.locator, pinned.path, pinned.id
    ));
    say(&format!("source: claimed {}", resolved.claimed));
    say(&format!("source: bundle {}", hex_of(&resolved.bundle)));
    ExitCode::SUCCESS
}
