
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use crate::Result;
use crate::json::Json;

const WITH_MIR: &str = "tools/temper-v2/src/structure/rustc-with-mir";
const OUTSIDE_TYPES: [&str; 37] = [
    "Arc",
    "BTreeMap",
    "BTreeSet",
    "Box",
    "Cell",
    "Chain",
    "Context",
    "Cow",
    "Duration",
    "Enumerate",
    "Filter",
    "Formatter",
    "HashMap",
    "HashSet",
    "Infallible",
    "IntoIter",
    "Iter",
    "Map",
    "Mutex",
    "Option",
    "Ordering",
    "PhantomData",
    "Pin",
    "Poll",
    "Range",
    "Rc",
    "RefCell",
    "Result",
    "Rev",
    "Skip",
    "String",
    "Take",
    "TcpStream",
    "Vec",
    "VecDeque",
    "Weak",
    "Zip",
];
const STD_CRATES: [&str; 3] = ["alloc", "core", "std"];
const RUNTIME_HOOKS: [&str; 1] = ["Actor"];
const POINTER_ATOM: &str = "fn(";
const SAME_TRAIT_INSIDE: [&str; 8] = [
    "Clone",
    "Debug",
    "Default",
    "Eq",
    "Hash",
    "Ord",
    "PartialEq",
    "PartialOrd",
];
const CALL_TRAITS: [&str; 3] = ["Fn", "FnMut", "FnOnce"];

pub type Bound = Option<Rc<BTreeSet<String>>>;

struct MirFile {
    package: String,
    krate: String,
    path: PathBuf,
}

pub enum Callee {
    Path(Vec<String>),
    Through {
        type_text: String,
        trait_name: String,
        method: String,
        generics: Option<String>,
    },
    Pointer(Option<String>),
}

pub struct Call {
    pub callee: Callee,
    pub text: String,
}

#[derive(Default)]
pub struct Node {
    pub package: String,
    pub krate: String,
    pub path: Vec<String>,
    implements: Option<(String, String)>,
    blanket: bool,
    unknown_trait: bool,
    any_type: bool,
    pub derived: bool,
    pub impl_at: Option<(String, String)>,
    is_closure: bool,
    is_async_body: bool,
    pub parent: Option<usize>,
    parameters: Vec<String>,
    pub calls: Vec<Call>,
    named: Vec<Call>,
    types_named: Vec<String>,
    own_type: Option<String>,
    locals: BTreeMap<usize, String>,
}

impl Node {
    pub fn name(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }

    pub fn values_named(&self) -> impl Iterator<Item = &Call> {
        self.named.iter()
    }

    pub fn is_free(&self) -> bool {
        self.implements.is_none() && self.impl_at.is_none()
    }
}

pub struct Graph {
    pub nodes: Vec<Node>,
    sees: HashMap<String, BTreeSet<String>>,
    by_name: HashMap<String, Vec<usize>>,
    of_trait: HashMap<(String, String), Vec<usize>>,
    of_type: HashMap<String, Vec<usize>>,
    unknown_trait: HashMap<String, Vec<usize>>,
    made: Vec<Vec<usize>>,
    closure_of_type: HashMap<String, usize>,
    taken: Vec<usize>,
    closures: Vec<usize>,
    known_types: BTreeSet<String>,
    known_traits: BTreeSet<String>,
    associated: HashMap<(String, String), Vec<String>>,
    outside_crates: BTreeSet<String>,
    parameter_names: BTreeSet<String>,
    async_bodies: Vec<usize>,
    pub drops: Vec<usize>,
}

pub fn read(
    root: &Path,
    kernel: &[(String, PathBuf)],
    depends: &HashMap<String, Vec<String>>,
    known_types: BTreeSet<String>,
    known_traits: BTreeSet<String>,
    associated: HashMap<(String, String), Vec<String>>,
    outside_crates: BTreeSet<String>,
    parameter_names: BTreeSet<String>,
) -> Result<Graph> {
    let mut sees: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (package, _) in kernel {
        let mut seen = BTreeSet::new();
        let mut pending = vec![package.clone()];
        while let Some(one) = pending.pop() {
            if seen.insert(one.clone()) {
                pending.extend(depends.get(&one).into_iter().flatten().cloned());
            }
        }
        sees.insert(package.clone(), seen);
    }
    let mut graph = Graph {
        nodes: Vec::new(),
        sees,
        by_name: HashMap::new(),
        of_trait: HashMap::new(),
        of_type: HashMap::new(),
        unknown_trait: HashMap::new(),
        made: Vec::new(),
        closure_of_type: HashMap::new(),
        taken: Vec::new(),
        closures: Vec::new(),
        known_types,
        known_traits,
        associated,
        outside_crates,
        parameter_names,
        async_bodies: Vec::new(),
        drops: Vec::new(),
    };
    let mut sources = Sources::default();
    let mut taken_names = Vec::new();
    let mut closures_cast = Vec::new();
    for file in compile_to_mir(root, kernel)? {
        let text = fs::read_to_string(&file.path).map_err(|e| format!("{}: {e}", file.path.display()))?;
        graph.read_file(root, &file, &text, &mut sources, &mut taken_names, &mut closures_cast)?;
    }
    if graph.nodes.is_empty() {
        return Err("the compiler's output held no function, so its form has changed".to_string());
    }
    graph.index(&taken_names, &closures_cast);
    Ok(graph)
}

fn compile_to_mir(root: &Path, kernel: &[(String, PathBuf)]) -> Result<Vec<MirFile>> {
    let mut build = Command::new("cargo");
    build.args(["build", "--locked", "--message-format=json"]);
    for (member, _) in kernel {
        build.args(["-p", member]);
    }
    let out = build
        .env("RUSTC_WORKSPACE_WRAPPER", root.join(WITH_MIR))
        .env("CARGO_TARGET_DIR", mir_target(&root))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "building the kernel crates for their MIR: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut files = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        if message.get("reason").str() != Some("compiler-artifact") {
            continue;
        }
        let kinds = message.get("target").get("kind");
        if kinds.arr().iter().any(|kind| kind.str() == Some("custom-build")) {
            continue;
        }
        let manifest = PathBuf::from(message.get("manifest_path").str().unwrap_or_default());
        let dir = manifest
            .parent()
            .unwrap_or(Path::new("."))
            .canonicalize()
            .unwrap_or_default();
        let Some((package, _)) = kernel.iter().find(|(_, member)| *member == dir) else {
            continue;
        };
        files.push(MirFile {
            package: package.clone(),
            krate: message
                .get("target")
                .get("name")
                .str()
                .unwrap_or_default()
                .replace('-', "_"),
            path: mir_of_artifact(&message)?,
        });
    }
    if files.is_empty() {
        return Err("the build named no MIR file".to_string());
    }
    Ok(files)
}

fn mir_of_artifact(message: &Json) -> Result<PathBuf> {
    let names = message.get("filenames").arr().iter().filter_map(Json::str);
    let names: Vec<&Path> = names.map(Path::new).collect();
    let in_deps = names.iter().find(|p| p.parent().is_some_and(|d| d.ends_with("deps")));
    let found = match (in_deps, names.first()) {
        (Some(file), _) => with_mir_extension(file),
        (None, Some(binary)) => {
            let inode = fs::metadata(binary)
                .map_err(|e| format!("{}: {e}", binary.display()))?
                .ino();
            let deps = binary.parent().unwrap_or(Path::new(".")).join("deps");
            let entries = fs::read_dir(&deps).map_err(|e| format!("{}: {e}", deps.display()))?;
            let same_file = entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .find(|path| fs::metadata(path).is_ok_and(|m| m.ino() == inode));
            same_file.as_deref().map(with_mir_extension).unwrap_or_default()
        }
        (None, None) => PathBuf::new(),
    };
    if found.is_file() {
        return Ok(found);
    }
    Err(format!("no MIR file was written beside {names:?}"))
}

fn with_mir_extension(file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let is_library = matches!(
        file.extension().and_then(|e| e.to_str()),
        Some("rlib" | "rmeta" | "so" | "dylib")
    );
    let stem = if is_library {
        stem.strip_prefix("lib").unwrap_or(&stem)
    } else {
        &stem
    };
    file.with_file_name(format!("{stem}.mir"))
}

#[derive(Default)]
struct Sources(HashMap<String, Vec<String>>);

impl Sources {
    fn read_span(&mut self, root: &Path, span: &str) -> Result<(String, String)> {
        let cannot = || format!("can't read the span {span}");
        let (start, end) = span.rsplit_once(": ").ok_or_else(cannot)?;
        let mut start_parts = start.rsplitn(3, ':');
        let start_column: usize = start_parts.next().and_then(|n| n.parse().ok()).ok_or_else(cannot)?;
        let start_line: usize = start_parts.next().and_then(|n| n.parse().ok()).ok_or_else(cannot)?;
        let file = start_parts.next().ok_or_else(cannot)?.to_string();
        let (end_line, end_column) = end.split_once(':').ok_or_else(cannot)?;
        let end_line: usize = end_line.parse().map_err(|_| cannot())?;
        let end_column: usize = end_column.parse().map_err(|_| cannot())?;
        if !root.join(&file).starts_with(root) {
            return Ok((file, String::new()));
        }
        if !self.0.contains_key(&file) {
            let text = fs::read_to_string(root.join(&file)).map_err(|e| format!("{file}: {e}"))?;
            self.0.insert(file.clone(), text.lines().map(str::to_string).collect());
        }
        let lines = &self.0[&file];
        let mut found = String::new();
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            if number < start_line || number > end_line {
                continue;
            }
            let from = if number == start_line { start_column - 1 } else { 0 };
            let to = if number == end_line {
                end_column - 1
            } else {
                line.chars().count()
            };
            found.extend(line.chars().skip(from).take(to.saturating_sub(from)));
            found.push(' ');
        }
        Ok((file, found.split_whitespace().collect::<Vec<_>>().join(" ")))
    }
}

impl Graph {
    fn read_file(
        &mut self,
        root: &Path,
        file: &MirFile,
        mir: &str,
        sources: &mut Sources,
        taken_names: &mut Vec<(String, Call)>,
        closures_cast: &mut Vec<String>,
    ) -> Result<()> {
        let mut current: Option<usize> = None;
        let mut in_data = false;
        let mut by_full: HashMap<String, usize> = HashMap::new();
        let mut parents: Vec<(usize, String)> = Vec::new();
        for line in mir.lines() {
            if line.contains("ClosureFnPointer")
                && let Some(start) = line.find("{closure@")
                && let Some(end) = line[start..].find('}')
            {
                closures_cast.push(line[start..=start + end].to_string());
            }
            if let Some(header) = line.strip_prefix("fn ") {
                let open = opening_paren(header).unwrap_or(header.len());
                let full = &header[..open];
                let parameters = header[open..].split(") ->").next().unwrap_or_default();
                let node = self.read_header(root, file, full, parameters, sources)?;
                let at = self.nodes.len();
                by_full.insert(full.to_string(), at);
                if let Some(outer) = full.rfind("::{") {
                    parents.push((at, full[..outer].to_string()));
                }
                self.nodes.push(node);
                current = Some(at);
                in_data = false;
            } else if line.starts_with("const ") || line.starts_with("static ") {
                current = None;
                in_data = line.ends_with('{');
            } else if line == "}" {
                current = None;
                in_data = false;
            } else if in_data {
                if line.contains("fn(") {
                    for callee in named_as_values(line) {
                        taken_names.push((file.package.clone(), callee));
                    }
                }
            } else if let Some(at) = current {
                read_body_line(&mut self.nodes[at], line.trim_start());
            }
        }
        for (at, outer) in parents {
            self.nodes[at].parent = by_full.get(&outer).copied();
            if self.nodes[at].parent.is_none() {
                self.drops.push(at);
            }
        }
        Ok(())
    }

    fn read_header(
        &self,
        root: &Path,
        file: &MirFile,
        full: &str,
        parameters: &str,
        sources: &mut Sources,
    ) -> Result<Node> {
        let name = full.split("::{").next().unwrap_or(full);
        let mut node = Node {
            package: file.package.clone(),
            krate: file.krate.clone(),
            ..Node::default()
        };
        let is_closure_like = full.contains("::{");
        let declared = signature_types(parameters);
        node.is_async_body = is_closure_like
            && declared
                .first()
                .is_some_and(|first| first.contains("{async ") || first.contains("{coroutine"));
        node.is_closure = is_closure_like && !node.is_async_body;
        if let Some(first) = declared.first().filter(|_| is_closure_like)
            && let Some(start) = first.find("{closure@")
            && let Some(end) = first[start..].find('}')
        {
            node.own_type = Some(first[start..=start + end].to_string());
        }
        node.parameters = if is_closure_like {
            declared.iter().skip(1).cloned().collect()
        } else {
            declared
        };
        let Some(start) = name.find("<impl at ") else {
            node.path = split_path(name);
            return Ok(node);
        };
        let module = split_path(name[..start].trim_end_matches("::"));
        let rest = &name[start + "<impl at ".len()..];
        let (span, method) = rest.split_once('>').ok_or_else(|| format!("can't read {name}"))?;
        let method = split_path(method.trim_start_matches("::")).pop().unwrap_or_default();
        let (file_name, text) = sources.read_span(root, span)?;
        node.impl_at = Some((file_name, text.clone()));
        let Some(after_keyword) = text.strip_prefix("impl") else {
            let receiver = parameters
                .trim_start_matches('(')
                .split_once(": ")
                .map(|(_, rest)| rest)
                .unwrap_or_default();
            let receiver = &receiver[..at_top_level(receiver, ", ").unwrap_or(receiver.len())];
            let is_a_derive = !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':');
            let trait_name = last_segment(&text);
            node.path = vec![trait_name.clone(), method];
            node.unknown_trait = !is_a_derive;
            node.implements = Some((trait_name, last_segment(receiver)));
            node.derived = true;
            return Ok(node);
        };
        let after_generics = skip_generics(after_keyword.trim_start());
        let generics = &after_keyword.trim_start()[..after_keyword.trim_start().len() - after_generics.len()];
        let header = after_generics.split(" where ").next().unwrap_or_default().trim();
        if let Some(at) = at_top_level(header, " for ") {
            let trait_name = last_segment(&header[..at]);
            let type_text = &header[at + " for ".len()..];
            let of_type = last_segment(type_text);
            node.blanket = type_words(generics).any(|generic| generic == of_type);
            node.path = vec![trait_name.clone(), method];
            node.any_type = of_type.starts_with('$');
            node.implements = Some((trait_name, of_type));
            return Ok(node);
        }
        let type_name = last_segment(header);
        node.any_type = type_name.starts_with('$');
        let mut path = if header.contains("::") { Vec::new() } else { module };
        path.extend([type_name, method]);
        node.path = path;
        Ok(node)
    }

    fn index(&mut self, taken_names: &[(String, Call)], closures_cast: &[String]) {
        self.made = vec![Vec::new(); self.nodes.len()];
        for at in 0..self.nodes.len() {
            let node = &self.nodes[at];
            let name = node.name().to_string();
            if let Some(parent) = node.parent {
                self.made[parent].push(at);
                if node.is_async_body {
                    self.async_bodies.push(at);
                }
                if node.is_closure {
                    self.closures.push(at);
                    if let Some(own_type) = &node.own_type {
                        self.closure_of_type.insert(own_type.clone(), at);
                    }
                }
                continue;
            }
            if let Some((trait_name, type_name)) = &node.implements {
                self.of_type.entry(type_name.clone()).or_default().push(at);
                if trait_name == "Drop" {
                    self.drops.push(at);
                }
                if node.unknown_trait {
                    self.unknown_trait.entry(name).or_default().push(at);
                } else {
                    self.of_trait.entry((trait_name.clone(), name)).or_default().push(at);
                }
                continue;
            }
            if let [.., owner, _] = &node.path[..] {
                self.of_trait.entry((owner.clone(), name.clone())).or_default().push(at);
            }
            self.by_name.entry(name).or_default().push(at);
        }
        let named: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .flat_map(|(at, node)| node.named.iter().map(move |value| (at, value)))
            .flat_map(|(at, value)| self.named_targets(&self.nodes[at], &value.callee, &None))
            .collect();
        self.taken.extend(named);
        let from_data: Vec<usize> = taken_names
            .iter()
            .flat_map(|(package, value)| self.path_targets(package, &value.callee))
            .collect();
        self.taken.extend(from_data);
        let cast: Vec<usize> = closures_cast
            .iter()
            .filter_map(|closure| self.closure_of_type.get(closure).copied())
            .collect();
        self.taken.extend(cast);
        self.taken.sort_unstable();
        self.taken.dedup();
    }

    fn path_targets(&self, package: &str, callee: &Callee) -> Vec<usize> {
        let node = Node {
            package: package.to_string(),
            ..Node::default()
        };
        self.named_targets(&node, callee, &None)
    }

    fn named_targets(&self, from: &Node, callee: &Callee, bound: &Bound) -> Vec<usize> {
        match callee {
            Callee::Path(path) => self.by_path(from, path),
            Callee::Through {
                type_text,
                trait_name,
                method,
                generics,
            } => self.through_trait(from, type_text, trait_name, method, generics.as_deref(), bound),
            Callee::Pointer(signature) => self.fitting(&self.taken, signature.as_deref().and_then(pointer_parameters)),
        }
    }

    fn by_path(&self, from: &Node, path: &[String]) -> Vec<usize> {
        let Some(last) = path.last() else { return Vec::new() };
        let Some(candidates) = self.by_name.get(last) else {
            return Vec::new();
        };
        let (in_crate, within): (Option<&str>, &[String]) = match path {
            [first, rest @ ..] if !rest.is_empty() && self.is_a_crate(first) => (Some(first), rest),
            [first, ..] if STD_CRATES.contains(&first.as_str()) => return Vec::new(),
            _ => (None, path),
        };
        let goes_outside = path.len() > 1 && self.outside_crates.contains(&path[0]);
        let found: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&at| {
                let node = &self.nodes[at];
                let in_view = in_crate.map_or_else(|| self.can_name(from, node), |krate| node.krate == krate);
                in_view
                    && (node.any_type || is_named_by(within, &node.path))
                    && !(goes_outside && node.path.len() < path.len())
            })
            .collect();
        match in_crate {
            Some(krate) if found.is_empty() => candidates
                .iter()
                .copied()
                .filter(|&at| self.nodes[at].krate == krate)
                .collect(),
            _ => found,
        }
    }

    pub fn names_of(&self, call: &Call) -> Vec<String> {
        match &call.callee {
            Callee::Path(path) => {
                let goes_outside = path
                    .first()
                    .is_some_and(|first| STD_CRATES.contains(&first.as_str()) || self.outside_crates.contains(first));
                if goes_outside {
                    return path.clone();
                }
                let mut said: Vec<String> = path.iter().rev().take(2).cloned().collect();
                if said.len() == 2 && !said[1].starts_with(char::is_uppercase) {
                    said.pop();
                }
                said
            }
            Callee::Through {
                type_text,
                trait_name,
                method,
                ..
            } => vec![last_segment(type_text), trait_name.clone(), method.clone()],
            Callee::Pointer(_) => Vec::new(),
        }
    }

    fn can_name(&self, from: &Node, node: &Node) -> bool {
        self.sees
            .get(&from.package)
            .is_none_or(|sees| sees.contains(&node.package))
    }

    fn is_a_crate(&self, name: &str) -> bool {
        self.sees.keys().any(|package| package.replace('-', "_") == name)
    }

    fn through_trait(
        &self,
        from: &Node,
        type_text: &str,
        trait_name: &str,
        method: &str,
        generics: Option<&str>,
        bound: &Bound,
    ) -> Vec<usize> {
        if CALL_TRAITS.contains(&trait_name) && method.starts_with("call") {
            return self.call_of_a_callable(from, type_text, generics, bound);
        }
        let mut found = Vec::new();
        let of_trait = self
            .of_trait
            .get(&(trait_name.to_string(), method.to_string()))
            .map_or(&[][..], Vec::as_slice);
        let head = last_segment(type_text);
        let exact: Vec<usize> = of_trait
            .iter()
            .copied()
            .filter(|&at| {
                let node = &self.nodes[at];
                !node.blanket
                    && !self.parameter_names.contains(&head)
                    && self.can_name(from, node)
                    && node.implements.as_ref().is_some_and(|(_, of_type)| *of_type == head)
            })
            .collect();
        found.extend(self.unknown_trait.get(method).into_iter().flatten().copied());
        if !exact.is_empty() {
            found.extend(exact);
        } else if type_text.contains("dyn ") {
            found.extend(of_trait);
        } else if self.can_be_anything(type_text) {
            let said = bound.as_ref().filter(|_| !says_nothing_of_itself(type_text));
            found.extend(of_trait.iter().copied().filter(|&at| {
                let node = &self.nodes[at];
                said.is_none_or(|said| {
                    node.blanket
                        || node.any_type
                        || node
                            .implements
                            .as_ref()
                            .is_none_or(|(_, of_type)| said.contains(of_type))
                })
            }));
        } else {
            found.extend(of_trait.iter().copied().filter(|&at| {
                let node = &self.nodes[at];
                node.implements.is_none() || node.blanket || node.any_type
            }));
            found.extend(self.of_type.get(&head).into_iter().flatten().copied().filter(|&at| {
                self.nodes[at]
                    .implements
                    .as_ref()
                    .is_some_and(|(of_trait, _)| of_trait == trait_name)
            }));
        }
        if trait_name == "Future"
            && (type_text.contains("dyn ") || (self.can_be_anything(type_text) && bound.is_none()))
        {
            found.extend(&self.async_bodies);
        }
        if let Some(made) = generics {
            let handed = match (trait_name, method) {
                ("Into", "into") => Some(("From", "from")),
                ("TryInto", "try_into") => Some(("TryFrom", "try_from")),
                ("Iterator", "collect") => Some(("FromIterator", "from_iter")),
                _ => None,
            };
            if let Some((to_trait, to_method)) = handed {
                let mut made = made;
                while to_trait == "FromIterator" && matches!(last_segment(made).as_str(), "Result" | "Option") {
                    let Some(inner) = inside_generics(made) else { break };
                    made = &inner[..at_top_level(inner, ", ").unwrap_or(inner.len())];
                }
                found.extend(self.through_trait(from, made, to_trait, to_method, None, bound));
            }
        }
        found
    }

    fn can_be_anything(&self, type_text: &str) -> bool {
        let mut text = type_text.trim();
        loop {
            let before = text;
            text = text.trim_start_matches(['&', '(']).trim_start();
            if text.starts_with('\'') {
                text = text.split_once(' ').map_or("", |(_, rest)| rest);
            }
            text = text.strip_prefix("mut ").unwrap_or(text);
            if text == before {
                break;
            }
        }
        if text.starts_with("dyn ") || text.starts_with("impl ") || text.starts_with('<') {
            return true;
        }
        let head = split_path(text).pop().unwrap_or_default();
        let plain_word = !text.contains("::") && !text.starts_with(['[', '(', '{', '*']);
        plain_word && self.is_a_parameter(&head) && head.chars().all(|c| c.is_alphanumeric() || c == '_')
    }

    fn call_of_a_callable(&self, from: &Node, type_text: &str, generics: Option<&str>, bound: &Bound) -> Vec<usize> {
        if let Some(start) = type_text.find("{closure@")
            && let Some(end) = type_text[start..].find('}')
            && let Some(&closure) = self.closure_of_type.get(&type_text[start..=start + end])
        {
            return vec![closure];
        }
        let named = named_as_values(type_text);
        if !named.is_empty() {
            return named
                .iter()
                .flat_map(|value| self.named_targets(from, &value.callee, bound))
                .collect();
        }
        let is_said = bound.as_ref().is_some_and(|said| {
            !said.contains(POINTER_ATOM) && !type_text.contains("dyn ") && !type_text.contains("fn(")
        });
        if is_said {
            return Vec::new();
        }
        let wanted = generics.map(top_level_list);
        let mut found = self.fitting(&self.taken, wanted.clone());
        found.extend(self.fitting(&self.closures, wanted));
        found
    }

    fn fitting(&self, these: &[usize], wanted: Option<Vec<String>>) -> Vec<usize> {
        let fits = |&at: &usize| {
            wanted
                .as_ref()
                .is_none_or(|wanted| self.fits(&self.nodes[at].parameters, wanted))
        };
        these.iter().copied().filter(fits).collect()
    }

    fn fits(&self, parameters: &[String], wanted: &[String]) -> bool {
        parameters.len() == wanted.len()
            && parameters
                .iter()
                .zip(wanted)
                .all(|(one, other)| self.could_be_the_same(&type_tokens(one), &type_tokens(other)))
    }

    fn could_be_the_same(&self, one: &[String], other: &[String]) -> bool {
        let (mut i, mut j) = (0, 0);
        while i < one.len() && j < other.len() {
            if one[i] == other[j] {
                i += 1;
                j += 1;
                continue;
            }
            let says_nothing =
                |tokens: &[String], at: usize| matches!(tokens[at].as_str(), "impl" | "dyn" | "<" | "_" | "Self");
            if says_nothing(one, i) || says_nothing(other, j) {
                return true;
            }
            if self.is_a_parameter(&one[i]) {
                i += 1;
                j = past_one_type(other, j);
            } else if self.is_a_parameter(&other[j]) {
                j += 1;
                i = past_one_type(one, i);
            } else {
                return false;
            }
        }
        i == one.len() && j == other.len()
    }

    fn is_a_parameter(&self, word: &str) -> bool {
        self.parameter_names.contains(word)
            || (word.starts_with(char::is_uppercase)
                && !OUTSIDE_TYPES.contains(&word)
                && !self.known_types.contains(word))
    }

    fn bound_after(&self, text: &str, caller: &Bound) -> Bound {
        if text.contains("dyn ") {
            return None;
        }
        let scanned = if text.starts_with('<') {
            closing_angle(text)
                .and_then(|close| at_top_level(&text[1..close], " as "))
                .map_or_else(
                    || text.to_string(),
                    |at| {
                        let (left, right) = text[1..].split_at(at);
                        let past_trait = right.find('<').map_or("", |open| &right[open..]);
                        format!("{left} {past_trait}")
                    },
                )
        } else {
            text.find('<').map_or_else(String::new, |open| text[open..].to_string())
        };
        let mut said = BTreeSet::new();
        let mut unknown = scanned.contains("impl ") || text.starts_with("<<");
        let mut rest = scanned.as_str();
        while !rest.is_empty() {
            let (plain, after) = rest.split_at(rest.find('{').unwrap_or(rest.len()));
            for (at, word) in words_with_places(plain) {
                let is_pathed = plain[..at].ends_with("::");
                unknown |= !is_pathed && self.is_a_parameter(word);
                if word == "fn" && plain[at + word.len()..].starts_with('(') {
                    said.insert(POINTER_ATOM.to_string());
                }
                if self.of_type.contains_key(word) {
                    said.insert(word.to_string());
                }
            }
            let Some(close) = after.find('}') else { break };
            if after.starts_with("{closure@") {
                said.insert(after[..=close].to_string());
            } else if !after.starts_with("{async ") {
                said.remove(POINTER_ATOM);
            }
            rest = &after[close + 1..];
        }
        for (of_trait, name) in projections(text) {
            let said_of_it = self.associated.get(&(of_trait, name))?;
            for word in said_of_it {
                unknown |= self.is_a_parameter(word);
                if self.of_type.contains_key(word) {
                    said.insert(word.clone());
                }
            }
        }
        if unknown {
            let inherited = caller.as_ref()?;
            said.extend(inherited.iter().cloned());
        }
        Some(Rc::new(said))
    }

    pub fn reached_by(&self, at: usize, bound: &Bound) -> Vec<(usize, Bound)> {
        let node = &self.nodes[at];
        let mut found: Vec<(usize, Bound)> = self.made[at].iter().map(|&made| (made, bound.clone())).collect();
        for call in &node.calls {
            let after = self.bound_after(&call.text, bound);
            let targets = self.named_targets(node, &call.callee, &after);
            if targets.is_empty() {
                let only_of = match &call.callee {
                    Callee::Through { trait_name, .. } if SAME_TRAIT_INSIDE.contains(&trait_name.as_str()) => {
                        Some(trait_name.as_str())
                    }
                    _ => None,
                };
                found.extend(
                    self.mentioned(node, &call.text, only_of)
                        .into_iter()
                        .map(|at| (at, after.clone())),
                );
            }
            found.extend(targets.into_iter().map(|at| (at, after.clone())));
        }
        for value in &node.named {
            let after = self.bound_after(&value.text, bound);
            let targets = self.named_targets(node, &value.callee, &after);
            found.extend(targets.into_iter().map(|at| (at, after.clone())));
        }
        for text in &node.types_named {
            let after = self.bound_after(text, bound);
            found.extend(
                self.mentioned(node, text, None)
                    .into_iter()
                    .map(|at| (at, after.clone())),
            );
        }
        found
    }

    fn mentioned(&self, from: &Node, text: &str, only_of: Option<&str>) -> Vec<usize> {
        let can_be_called = |at: &&usize| {
            let node = &self.nodes[**at];
            self.can_name(from, node)
                && node.implements.as_ref().is_some_and(|(of_trait, _)| {
                    !self.known_traits.contains(of_trait)
                        && !RUNTIME_HOOKS.contains(&of_trait.as_str())
                        && only_of.is_none_or(|only_of| of_trait == only_of)
                })
        };
        type_words(text)
            .filter(|word| word.starts_with(char::is_uppercase))
            .flat_map(|word| {
                self.of_type
                    .get(word)
                    .into_iter()
                    .flatten()
                    .filter(can_be_called)
                    .copied()
            })
            .collect()
    }

    pub fn walk(&self, starts: &[usize]) -> HashMap<usize, Option<usize>> {
        let mut first: HashMap<usize, Option<usize>> = starts.iter().map(|&at| (at, None)).collect();
        let mut seen: HashSet<(usize, Bound)> = HashSet::new();
        let mut pending: VecDeque<(usize, Bound)> = starts.iter().map(|&at| (at, None)).collect();
        while let Some(here) = pending.pop_front() {
            if !seen.insert(here.clone()) {
                continue;
            }
            for next in self.reached_by(here.0, &here.1) {
                first.entry(next.0).or_insert(Some(here.0));
                if !seen.contains(&next) {
                    pending.push_back(next);
                }
            }
        }
        first
    }

    pub fn route(&self, first: &HashMap<usize, Option<usize>>, at: usize) -> String {
        let mut route = vec![self.shown(at)];
        let mut here = at;
        while let Some(Some(from)) = first.get(&here) {
            route.push(self.shown(*from));
            here = *from;
            if route.len() > 16 {
                route.push("..".to_string());
                break;
            }
        }
        route.reverse();
        route.join(" -> ")
    }

    pub fn shown(&self, at: usize) -> String {
        let node = &self.nodes[at];
        let of = |at: usize| {
            let node = &self.nodes[at];
            match &node.implements {
                Some((trait_name, of_type)) => format!("<{of_type} as {trait_name}>::{}", node.name()),
                None => node.path.join("::"),
            }
        };
        match node.parent {
            Some(parent) => format!(
                "{}'s {}",
                of(parent),
                if node.is_async_body { "body" } else { "closure" }
            ),
            None => format!("{}::{}", node.krate, of(at)),
        }
    }
}

fn says_nothing_of_itself(type_text: &str) -> bool {
    type_text.contains("dyn ")
}

fn projections(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(">::") {
        let after = &text[at + ">::".len()..];
        let name: String = after.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if !name.starts_with(char::is_uppercase) {
            continue;
        }
        let mut depth = 0;
        let mut open = None;
        let chars: Vec<(usize, char)> = text[..=at].char_indices().collect();
        for (i, &(place, c)) in chars.iter().enumerate().rev() {
            match c {
                '>' if i == 0 || chars[i - 1].1 != '-' => depth += 1,
                '<' => {
                    depth -= 1;
                    if depth == 0 {
                        open = Some(place);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(open) = open else { continue };
        let inner = &text[open + 1..at];
        if let Some(as_at) = at_top_level(inner, " as ") {
            found.push((last_segment(&inner[as_at + " as ".len()..]), name));
        }
    }
    found
}

fn is_named_by(path: &[String], own: &[String]) -> bool {
    let shorter = path.len().min(own.len());
    if shorter == 0 || path[path.len() - shorter..] != own[own.len() - shorter..] {
        return false;
    }
    path[..path.len() - shorter]
        .iter()
        .all(|segment| segment.starts_with(|c: char| c.is_lowercase() || c == '_'))
}

fn read_body_line(node: &mut Node, line: &str) {
    if line.starts_with("debug ")
        || line.starts_with("scope ")
        || line.starts_with("Storage")
        || line.starts_with("bb")
        || line.starts_with("coroutine debug ")
    {
        return;
    }
    if let Some(declared) = line.strip_prefix("let ") {
        let declared = declared.strip_prefix("mut ").unwrap_or(declared);
        if let Some((local, kind)) = declared.split_once(": ")
            && let Some(local) = local_number(local)
        {
            node.locals.insert(local, kind.trim_end_matches(';').to_string());
        }
        return;
    }
    if line.contains("fn(") || line.contains("FnPointer") {
        node.named.extend(named_as_values(line));
    }
    if line.contains("PointerCoercion(Unsize") {
        if let Some(local) = line.split_once(" = ").map(|(_, value)| value).and_then(first_local)
            && let Some(kind) = node.locals.get(&local)
        {
            let kind = kind.clone();
            node.types_named.push(kind);
        }
    }
    if let Some(call) = call_of(line, node) {
        node.calls.push(call);
    }
}

fn first_local(text: &str) -> Option<usize> {
    let code = text.split('"').step_by(2);
    let mut words = code.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'));
    words.find_map(local_number)
}

fn local_number(word: &str) -> Option<usize> {
    word.strip_prefix('_')?.parse().ok()
}

fn call_of(line: &str, node: &Node) -> Option<Call> {
    let at = line.rfind(") -> ")?;
    let then = &line[at + ") -> ".len()..];
    if !(then.starts_with('[') || then.starts_with("unwind") || then.starts_with("bb") || then.starts_with("return")) {
        return None;
    }
    let call = at_top_level(line, " = ").map_or(line, |equals| &line[equals + " = ".len()..]);
    let name = &call[..opening_paren(call)?];
    if matches!(
        name,
        "assert" | "drop" | "switchInt" | "yield" | "falseEdge" | "falseUnwind" | "goto" | "return"
    ) {
        return None;
    }
    if let Some(local) = name.strip_prefix("copy ").or_else(|| name.strip_prefix("move ")) {
        let kind = first_local(local).and_then(|local| node.locals.get(&local).cloned());
        return Some(Call {
            callee: Callee::Pointer(kind),
            text: name.to_string(),
        });
    }
    let name = name.strip_prefix("const ").unwrap_or(name);
    Some(Call {
        callee: parse_callee(name),
        text: name.to_string(),
    })
}

fn parse_callee(name: &str) -> Callee {
    if name.starts_with('<')
        && let Some(close) = closing_angle(name)
        && let Some(at) = at_top_level(&name[1..close], " as ")
    {
        let inner = &name[1..close];
        let of_trait = &inner[at + " as ".len()..];
        let method = &name[close + 1..];
        let trait_name = last_segment(of_trait);
        let says_what_it_makes = if trait_name == "Iterator" { method } else { of_trait };
        return Callee::Through {
            type_text: inner[..at].to_string(),
            trait_name,
            method: split_path(method).pop().unwrap_or_default(),
            generics: inside_generics(says_what_it_makes).map(str::to_string),
        };
    }
    Callee::Path(split_path(name))
}

fn named_as_values(line: &str) -> Vec<Call> {
    let as_call = |text: &str| Call {
        callee: parse_callee(text),
        text: text.to_string(),
    };
    let mut named = Vec::new();
    let mut rest = line;
    while let Some(signature) = rest.find("fn(") {
        rest = &rest[signature..];
        let Some(open) = rest.find('{') else { break };
        let Some(close) = rest[open..].find('}') else { break };
        let inside = &rest[open + 1..open + close];
        if !rest[..open].contains(';') && !inside.contains(['@', '#']) {
            named.push(as_call(inside));
        }
        rest = &rest[open + close + 1..];
    }
    if line.contains("ReifyFnPointer")
        && let Some(equals) = at_top_level(line, " = ")
    {
        let value = &line[equals + " = ".len()..];
        if let Some(at) = at_top_level(value, " as ") {
            named.push(as_call(value[..at].trim_start_matches("const ")));
        }
    }
    named
}

fn signature_types(parameters: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = parameters.trim_start_matches('(');
    while !rest.is_empty() {
        let end = at_top_level(rest, ", ").unwrap_or(rest.len());
        if let Some((local, kind)) = rest[..end].split_once(": ")
            && local_number(local).is_some()
        {
            found.push(kind.to_string());
        }
        rest = rest.get(end + ", ".len()..).unwrap_or_default();
    }
    found
}

fn pointer_parameters(kind: &str) -> Option<Vec<String>> {
    let open = kind.find("fn(")? + "fn".len();
    let mut depth = 0;
    let chars = kind[open..].char_indices();
    for (at, c) in chars {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(top_level_list(&kind[open..open + at + 1]));
                }
            }
            _ => {}
        }
    }
    None
}

fn top_level_list(text: &str) -> Vec<String> {
    let inner = text
        .trim()
        .strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'))
        .unwrap_or(text);
    let mut found = Vec::new();
    let mut rest = inner;
    while !rest.trim().is_empty() {
        let end = at_top_level(rest, ",").unwrap_or(rest.len());
        found.push(rest[..end].trim().to_string());
        rest = rest.get(end + 1..).unwrap_or_default();
    }
    found
}

fn type_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() || c == '_' || c == '\'' {
            word.push(c);
            continue;
        }
        if c == ':' && chars.peek() == Some(&':') {
            chars.next();
            word.clear();
            continue;
        }
        if !word.is_empty() && !word.starts_with('\'') {
            tokens.push(std::mem::take(&mut word));
        }
        word.clear();
        if !c.is_whitespace() {
            tokens.push(c.to_string());
        }
    }
    if !word.is_empty() && !word.starts_with('\'') {
        tokens.push(word);
    }
    tokens
}

fn past_one_type(tokens: &[String], at: usize) -> usize {
    let mut i = at;
    while matches!(tokens.get(i).map(String::as_str), Some("&" | "mut" | "*" | "const")) {
        i += 1;
    }
    let mut depth = 0;
    while let Some(token) = tokens.get(i) {
        match token.as_str() {
            "<" | "(" | "[" | "{" => depth += 1,
            ">" | ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
                if depth < 0 {
                    return i;
                }
            }
            "," if depth == 0 => return i,
            _ if depth == 0 && tokens.get(i + 1).is_none_or(|next| next != "<") => return i + 1,
            _ => {}
        }
        i += 1;
    }
    i
}

fn opening_paren(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if previous != '-' => depth -= 1,
            '(' if depth == 0 => return Some(at),
            _ => {}
        }
        previous = c;
    }
    None
}

fn inside_generics(text: &str) -> Option<&str> {
    let open = text.find('<')?;
    text[open + 1..].strip_suffix('>')
}

fn split_path(path: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut segment = String::new();
    let mut depth = 0;
    let mut previous = ' ';
    for c in path.chars() {
        match c {
            '<' => depth += 1,
            '>' if previous != '-' => depth -= 1,
            ':' if depth == 0 => {
                if !segment.is_empty() {
                    segments.push(std::mem::take(&mut segment));
                }
            }
            _ if depth == 0 => segment.push(c),
            _ => {}
        }
        previous = c;
    }
    if !segment.is_empty() {
        segments.push(segment);
    }
    segments
}

fn closing_angle(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if previous != '-' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
        previous = c;
    }
    None
}

fn skip_generics(text: &str) -> &str {
    match closing_angle(text) {
        Some(close) if text.starts_with('<') => text[close + 1..].trim_start(),
        _ => text,
    }
}

fn at_top_level(text: &str, word: &str) -> Option<usize> {
    let mut depth = 0;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '>' if previous != '-' => depth -= 1,
            _ if depth == 0 && text[at..].starts_with(word) => return Some(at),
            _ => {}
        }
        previous = c;
    }
    None
}

fn last_segment(text: &str) -> String {
    let mut text = text.trim();
    loop {
        let before = text;
        text = text.trim_start_matches(['&', '(']).trim_start();
        if text.starts_with('\'') {
            text = text.split_once(' ').map_or("", |(_, rest)| rest);
        }
        text = text.strip_prefix("mut ").unwrap_or(text);
        text = text.strip_prefix("dyn ").unwrap_or(text);
        if text == before {
            break;
        }
    }
    let text = text.split(" + ").next().unwrap_or(text);
    split_path(text).pop().unwrap_or_default()
}

fn words_with_places(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let is_part = c.is_alphanumeric() || c == '_';
        match (start, is_part) {
            (None, true) => start = Some(at),
            (Some(from), false) => {
                found.push((from, &text[from..at]));
                start = None;
            }
            _ => {}
        }
    }
    found
}

fn type_words(text: &str) -> impl Iterator<Item = &str> {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\'');
    let words = text.split(move |c: char| !is_part(c));
    words.filter(|word| word.starts_with(|c: char| c.is_alphabetic() || c == '_'))
}

fn mir_target(root: &std::path::Path) -> std::path::PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), std::path::PathBuf::from);
    root.join(target).join("mir")
}
