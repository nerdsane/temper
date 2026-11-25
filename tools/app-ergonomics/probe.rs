//! Run the production Quint lowerer and module builder for the two prototype ports.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use temper_admission::modules::{ModuleBuilder, ModuleToolPaths, build_file, proof_file, trusted_lines};
use temper_check::gate::{ModuleStepFailed, ModuleTools};
use temper_quint::{Reason, SpecRead, read_spec, write_generated};

fn lower(path: &Path) -> SpecRead {
    let text = fs::read_to_string(path).unwrap();
    let source = write_generated(&text).unwrap_or_else(|why| panic!("{} generate: {why:?}", path.display()));
    read_spec(&source).unwrap_or_else(|why| panic!("{} read: {why:?}", path.display()))
}

fn compare_quint(fixtures: &Path, name: &str) -> SpecRead {
    let original = lower(&fixtures.join(format!("{name}-original.qnt")));
    let wrapped = lower(&fixtures.join(format!("{name}-wrapped.qnt")));
    assert_eq!(original, wrapped, "{name} changed after wrapping");
    println!("{name}: original and split/wrapped specs lower to identical IR");
    original
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').unwrap().0
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let [_, fixtures, verus, rustc, module_compile] = args.as_slice() else {
        panic!("usage: probe <fixtures> <verus> <rustc> <module_compile>");
    };
    let fixtures = Path::new(fixtures);
    let axia = compare_quint(fixtures, "axia");
    compare_quint(fixtures, "arniops");
    let outside = fs::read_to_string(fixtures.join("axia-original.qnt"))
        .unwrap()
        .replacen("import alert as alert", "import alert as alert from \"./alert\"", 1);
    let outside = write_generated(&outside).unwrap();
    assert!(matches!(read_spec(&outside), Err(refusal) if refusal.reason == Reason::ImportFromOutsideTheBundle));
    println!("Quint: same-file app import with a 'from' path is refused");

    let tools = ModuleToolPaths::beside((verus, directory(verus)), (rustc, directory(rustc)), module_compile);
    let mut builder = ModuleBuilder {
        tools,
        store: fixtures.join("store").display().to_string(),
        artefacts: fixtures.join("artefacts").display().to_string(),
        given: BTreeMap::new(),
    };

    for name in ["dream_den", "dream_cluster"] {
        let mut contract = axia
            .app
            .module_contracts
            .iter()
            .find(|contract| contract.name.as_str() == name)
            .unwrap()
            .clone();
        let original = fs::read_to_string(fixtures.join("original").join(format!("{name}.rs"))).unwrap();
        let port = fs::read_to_string(fixtures.join("ports").join(format!("{name}.rs"))).unwrap();
        contract.source_hash = temper_ir::hash::sha256(port.as_bytes()).0.to_vec();
        assert_eq!(
            proof_file(&contract, &original).unwrap(),
            proof_file(&contract, &port).unwrap()
        );
        assert_eq!(
            build_file(&contract, &original).unwrap(),
            build_file(&contract, &port).unwrap()
        );
        assert_eq!(trusted_lines(&contract, &original), trusted_lines(&contract, &port));
        let bad_pin = format!(
            "// temper-guest-kit-sha256: {}\n{}",
            "0".repeat(64),
            port.split_once('\n').unwrap().1
        );
        assert!(matches!(
            build_file(&contract, &bad_pin),
            Err(ModuleStepFailed::Source("unknown guest kit hash"))
        ));
        assert!(matches!(
            proof_file(&contract, &bad_pin),
            Err(ModuleStepFailed::Source("unknown guest kit hash"))
        ));
        println!("{name}: identical Verus and rustc inputs and trust notes, unknown pin refused, proving port");
        builder
            .prove_and_build(&contract, &port)
            .unwrap_or_else(|why| panic!("{name}: {why}"));
        let (digest, _) = builder
            .compile_for_a_node(&contract)
            .unwrap_or_else(|why| panic!("{name}: {why}"));
        println!("{name}: Verus proved, rustc built and module_compile precompiled {digest}");
    }
}
