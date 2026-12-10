//! What the module checks ask of the program that compiles (`tools/module-compile`): a node's engine has no compiler, so what
//! it loads comes from there, as it does on a production node. A check that can't get as far as asking exits 2.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, exit};
use std::sync::atomic::{AtomicU64, Ordering};

use temper_ir::hash::{Hash, sha256};
use temper_ir::kinds::module::ModuleForm;

/// What the program compiled, and the hash a verdict would name it by.
pub struct Artefact {
    pub bytes: Vec<u8>,
    pub named: Hash,
}

/// What admission's reading of a module says of it.
#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Taken,
    /// It imports this.
    Refused(String),
    NotAComponent(String),
}

pub struct Compiler {
    program: PathBuf,
    place: PathBuf,
    next: AtomicU64,
}

fn stopped(why: String) -> ! {
    eprintln!("the program that compiles did not answer: {why}");
    exit(2)
}

impl Compiler {
    pub fn new(program: PathBuf, built: &Path) -> Self {
        Self {
            program,
            place: built.to_path_buf(),
            next: AtomicU64::new(0),
        }
    }

    /// A new file in this check's own directory, holding this module.
    fn written(&self, text: &[u8]) -> PathBuf {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let file = self.place.join(format!("module-{number}.wat"));
        fs::write(&file, text).unwrap_or_else(|why| stopped(format!("{}: {why}", file.display())));
        file
    }

    /// What this module compiles to, and the hash the program printed for it. A module that does not compile is this
    /// check's mistake.
    pub fn compile(&self, text: &[u8]) -> Artefact {
        let module = self.written(text);
        let artefact = module.with_extension("cwasm");
        let run = Command::new(&self.program)
            .arg("compile")
            .args([&module, &artefact])
            .output()
            .unwrap_or_else(|why| stopped(format!("{}: {why}", self.program.display())));
        let said = String::from_utf8_lossy(&run.stdout);
        if !run.status.success() {
            stopped(format!("{}: {said}", String::from_utf8_lossy(text)));
        }
        let bytes = fs::read(&artefact).unwrap_or_else(|why| stopped(format!("{}: {why}", artefact.display())));
        let named = sha256(&bytes);
        let printed: String = named.0.iter().map(|byte| format!("{byte:02x}")).collect();
        if said.trim() != printed {
            stopped(format!("it printed {said}, and what it wrote hashes to {printed}"));
        }
        Artefact { bytes, named }
    }

    /// Admission's reading of what this module imports, for a module of this form.
    pub fn read(&self, form: &ModuleForm, text: &[u8]) -> Read {
        let form = match form {
            // Signing and verifying middleware import what a pure module does: nothing.
            ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => "pure",
            ModuleForm::Calling { .. } => "calling",
        };
        let module = self.written(text);
        let run = Command::new(&self.program)
            .args(["read", form])
            .arg(&module)
            .output()
            .unwrap_or_else(|why| stopped(format!("{}: {why}", self.program.display())));
        let said = String::from_utf8_lossy(&run.stdout);
        if run.status.success() {
            return Read::Taken;
        }
        if let Some(import) = said.trim().strip_prefix("import ") {
            return Read::Refused(import.to_owned());
        }
        if let Some(why) = said.trim().strip_prefix("not-a-component ") {
            return Read::NotAComponent(why.to_owned());
        }
        stopped(said.into_owned())
    }
}
