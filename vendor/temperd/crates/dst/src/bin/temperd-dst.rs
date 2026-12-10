//! Run, replay and record simulated clusters.
use serde::Serialize;
use std::collections::BTreeMap;
use std::{env, fs, process::ExitCode};
use temperd_dst::{
    Cluster, Fault, Step, StoredFiles, execution_mbt, execution_observations, mbt::drive_itf,
    messaging_mbt, messaging_observations, replay as replayed, scenarios, storage_mbt, timers_mbt,
    timers_observations,
};
use temperd_storage::ltx::{ChangeFile, LOCK_PAGE, PAGE_SIZE, PageSums, image_pages, rebuild};

const USAGE: &str = "usage: temperd-dst storm SEED STEPS [SCHEDULE.json]
       temperd-dst soak SEEDS STEPS
       temperd-dst export SEED STEPS DIR
       temperd-dst lock-page-file FILE
       temperd-dst replay SCHEDULE.json
       temperd-dst drive MODEL.itf.json ...
       temperd-dst drive-storage MODEL.itf.json ...
       temperd-dst drive-pipeline MODEL.itf.json ...
       temperd-dst drive-execution MODEL.itf.json ...
       temperd-dst drive-messaging MODEL.itf.json ...
       temperd-dst soak-execution SEEDS STEPS
       temperd-dst soak-messaging SEEDS STEPS
       temperd-dst soak-timers SEEDS STEPS
       temperd-dst soak-wakes SEEDS STEPS
       temperd-dst drive-timer-firing MODEL.itf.json ...
       temperd-dst drive-timer-entries MODEL.itf.json ...
       temperd-dst capture-timer-firing SEED SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-timer-entries SEED SCHEDULE.json OBSERVATIONS.json
       temperd-dst restore-choice MODEL.itf.json ...
       temperd-dst capture SEED|race:SEED|lost-claim|late-read|late-upload SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-unaudited SEED|race:SEED|lost-claim|late-read|late-upload SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-fault forged-check|unchecked-read SCHEDULE.json OBSERVATIONS.json
       temperd-dst observe SCHEDULE.json OBSERVATIONS.json ACTOR
       temperd-dst capture-storage SEED|evict|restart|gap|superseded|read-during-check SCHEDULE.json OBSERVATIONS.json
       temperd-dst run-storage SEED|evict|restart|gap|superseded|read-during-check|spill-reset|startup-refused|startup-foreign|startup-recovers
       temperd-dst capture-storage-fault forged-check|unchecked-read|restore-empty SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-pipeline SEED SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-execution SEED SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-execution-flow SEED SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-execution-fault SEED SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-messaging SEED|NAME SCHEDULE.json OBSERVATIONS.json
       temperd-dst capture-messaging-fault NAME SCHEDULE.json OBSERVATIONS.json";
type Result<T> = std::result::Result<T, String>;

fn save(path: &str, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn read_schedule(path: &str) -> Result<Vec<Step>> {
    let bytes = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{path}: {e}"))
}

type Driver = fn(&mut Cluster, &str) -> Result<usize>;

fn drive(files: &[String], follow: Driver) -> Result<()> {
    let mut total = 0;
    for file in files {
        let data = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let mut cluster = Cluster::new();
        match follow(&mut cluster, &data) {
            Ok(n) => total += n,
            Err(e) => {
                let prefix = format!("{file}.failure.schedule.json");
                save(&prefix, &cluster.trace)
                    .map_err(|io| format!("{file}: {e}\nCould not save concrete prefix: {io}"))?;
                return Err(format!("{file}: {e}\nConcrete replay prefix: {prefix}"));
            }
        }
    }
    println!(
        "{} Quint traces, {total} Rust checkpoints matched",
        files.len()
    );
    Ok(())
}

fn restore_choice(files: &[String]) -> Result<()> {
    let mut total = 0;
    for file in files {
        let data = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        total += storage_mbt::check_restore_choices(&data).map_err(|e| format!("{file}: {e}"))?;
    }
    println!("plan_restore matched the model on {total} listings");
    Ok(())
}

fn replay(path: &str) -> Result<()> {
    let mut cluster = Cluster::new();
    for (index, step) in read_schedule(path)?.into_iter().enumerate() {
        let number = index + 1;
        println!("{number} {step:?}");
        let before = cluster.notices.len();
        cluster
            .step(step)
            .map_err(|e| format!("step {number}: {e}"))?;
        for (node, effect) in &cluster.notices[before..] {
            println!("    node {node}: {effect:?}");
        }
    }
    println!("{} steps; audit passed", cluster.trace.len());
    Ok(())
}

fn storm(seed: &str, steps: &str, schedule: Option<&String>) -> Result<()> {
    let seed = seed.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut cluster = Cluster::new();
    let result = scenarios::storm(&mut cluster, seed, steps);
    if let Some(path) = schedule {
        save(path, &cluster.trace)?;
    }
    result?;
    println!("swarm: {:?}", scenarios::Swarm::storm(seed));
    println!(
        "seed {seed}: {} steps; audit passed; reached {:?}",
        cluster.trace.len(),
        cluster.coverage
    );
    Ok(())
}

/// A tour on a fresh cluster, and the journal of what it did.
fn capture_timers(
    seed: &str,
    schedule: &str,
    path: &str,
    tour: fn(&mut Cluster, u64) -> Result<()>,
) -> Result<()> {
    let seed = seed.parse().map_err(|_| USAGE)?;
    let mut cluster = Cluster::new();
    let result = tour(&mut cluster, seed);
    save(schedule, &cluster.trace)?;
    result?;
    let facts = cluster
        .timer_journal()
        .map_or(&[][..], |j| j.facts.as_slice());
    save(path, &facts)?;
    println!("{} facts", facts.len());
    Ok(())
}

/// Timer storms, with their recovery phases, over many seeds.
fn soak_timers(seeds: &str, steps: &str) -> Result<()> {
    let seeds: u64 = seeds.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut reached = BTreeMap::<&str, u64>::new();
    let (mut total_steps, mut fired, mut longest) = (0, 0, 0);
    for seed in 0..seeds {
        let mut cluster = Cluster::new();
        match temperd_dst::timers_scenarios::storm(&mut cluster, seed, steps) {
            Ok(result) => longest = longest.max(result.recovery_ms),
            Err(e) => {
                let path = format!("timers-seed-{seed}.schedule.json");
                save(&path, &cluster.trace)?;
                return Err(format!("seed {seed}: {e}\nschedule: {path}"));
            }
        }
        total_steps += cluster.trace.len();
        fired += cluster.timers_fired();
        for path in &cluster.coverage {
            *reached.entry(path).or_default() += 1;
        }
    }
    println!(
        "{seeds} seeds, {total_steps} steps, {fired} firings, audit clean, every timer ended; longest recovery {longest} ms"
    );
    report_paths(&reached, temperd_dst::all_probes(true));
    let never: Vec<_> = temperd_dst::timer_probes()
        .into_iter()
        .filter(|p| !reached.contains_key(p))
        .collect();
    println!("{} timer probes never taken:", never.len());
    for probe in never {
        println!("       0 {probe}");
    }
    Ok(())
}

/// Timer storms over `Router`, with their recovery phases, over many seeds.
fn soak_wakes(seeds: &str, steps: &str) -> Result<()> {
    let seeds: u64 = seeds.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut reached = BTreeMap::<&str, u64>::new();
    let (mut total_steps, mut fired, mut wakes, mut longest) = (0, 0, 0, 0);
    for seed in 0..seeds {
        let mut cluster = Cluster::new();
        match temperd_dst::timers_scenarios::routed_storm(&mut cluster, seed, steps) {
            Ok(result) => longest = longest.max(result.recovery_ms),
            Err(e) => {
                let path = format!("wakes-seed-{seed}.schedule.json");
                save(&path, &cluster.trace)?;
                return Err(format!("seed {seed}: {e}\nschedule: {path}"));
            }
        }
        total_steps += cluster.trace.len();
        fired += cluster.timers_fired();
        wakes += cluster.sends.wakes_ended;
        for path in &cluster.coverage {
            *reached.entry(path).or_default() += 1;
        }
    }
    println!(
        "{seeds} seeds, {total_steps} steps, {fired} firings, {wakes} wakes ended, audit clean, every timer ended; longest recovery {longest} ms"
    );
    report_paths(&reached, temperd_dst::all_probes(true));
    for (name, probes) in [
        ("timer", temperd_dst::timer_probes()),
        ("messaging", temperd_dst::messaging_probes()),
    ] {
        let never: Vec<_> = probes
            .into_iter()
            .filter(|p| !reached.contains_key(p))
            .collect();
        println!("{} {name} probes never taken:", never.len());
        for probe in never {
            println!("       0 {probe}");
        }
    }
    Ok(())
}

/// Run many seeds and report how many reached each protocol path.
/// Execution's storms, with their recovery phases, over many seeds.
fn soak_execution(seeds: &str, steps: &str) -> Result<()> {
    let seeds: u64 = seeds.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut reached = BTreeMap::<&str, u64>::new();
    let mut total_steps = 0;
    for seed in 0..seeds {
        let mut cluster = Cluster::new();
        if let Err(e) = scenarios::exec_storm(&mut cluster, seed, steps) {
            let path = format!("execution-storm-{seed}.schedule.json");
            save(&path, &cluster.trace)?;
            return Err(format!("seed {seed}: {e}\nConcrete replay: {path}"));
        }
        total_steps += cluster.trace.len();
        for path in &cluster.coverage {
            *reached.entry(path).or_default() += 1;
        }
    }
    println!("{seeds} seeds, {total_steps} steps; audit passed");
    report_paths(&reached, temperd_dst::all_probes(true));
    Ok(())
}

/// Each path with the number of runs that reached it, then the code probes no run took.
fn report_paths(reached: &BTreeMap<&str, u64>, probes: Vec<&'static str>) {
    for (path, runs) in reached {
        println!("{runs:>8} {path}");
    }
    let never: Vec<_> = probes
        .into_iter()
        .filter(|p| !reached.contains_key(p))
        .collect();
    println!("{} probes never taken:", never.len());
    for probe in never {
        println!("       0 {probe}");
    }
}

/// Messaging's storms, with their recovery phases, over many seeds.
fn soak_messaging(seeds: &str, steps: &str) -> Result<()> {
    let seeds: u64 = seeds.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut reached = BTreeMap::<&str, u64>::new();
    let mut total_steps = 0;
    let mut measures = temperd_dst::messaging::Measures::default();
    let (mut replies, mut never_ran, mut unknown) = (0, 0, 0);
    for seed in 0..seeds {
        let mut cluster = Cluster::new();
        if let Err(e) = scenarios::messaging_storm(&mut cluster, seed, steps) {
            let path = format!("messaging-storm-{seed}.schedule.json");
            save(&path, &cluster.trace)?;
            return Err(format!("seed {seed}: {e}\nConcrete replay: {path}"));
        }
        total_steps += cluster.trace.len();
        for path in &cluster.coverage {
            *reached.entry(path).or_default() += 1;
        }
        let m = cluster.messaging_measures();
        measures.lookup_reads += m.lookup_reads;
        measures.lease_reads += m.lease_reads;
        measures.over_peer_limit += m.over_peer_limit;
        measures.over_arrival_limit += m.over_arrival_limit;
        measures.handler_send_errors += m.handler_send_errors;
        measures.refusal_limit_ended += m.refusal_limit_ended;
        measures.client_retries += m.client_retries;
        measures.highest_peer_waiting = measures.highest_peer_waiting.max(m.highest_peer_waiting);
        measures.highest_arrivals_held =
            measures.highest_arrivals_held.max(m.highest_arrivals_held);
        replies += cluster.sends.ok;
        never_ran += cluster.sends.never_ran;
        unknown += cluster.sends.unknown;
    }
    println!("{seeds} seeds, {total_steps} steps; audit passed");
    println!("sends: {replies} replies, {never_ran} never ran, {unknown} unknown");
    println!("{measures:?}");
    let mut probes = temperd_dst::all_probes(true);
    probes.extend(temperd_dst::messaging_probes());
    report_paths(&reached, probes);
    Ok(())
}

fn soak(seeds: &str, steps: &str) -> Result<()> {
    let seeds: u64 = seeds.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut reached = BTreeMap::<&str, u64>::new();
    let mut total_steps = 0;
    let mut sizes = StoredFiles::default();
    for seed in 0..seeds {
        let mut cluster = Cluster::new();
        if let Err(e) = scenarios::storm(&mut cluster, seed, steps) {
            let path = format!("storm-{seed}.schedule.json");
            save(&path, &cluster.trace)?;
            return Err(format!("seed {seed}: {e}\nConcrete replay: {path}"));
        }
        total_steps += cluster.trace.len();
        let size = cluster.stored_files()?;
        sizes.files += size.files;
        sizes.snapshots += size.snapshots;
        sizes.bytes += size.bytes;
        sizes.pages += size.pages;
        for path in &cluster.coverage {
            *reached.entry(path).or_default() += 1;
        }
    }
    println!("{seeds} seeds, {total_steps} steps; audit passed");
    println!(
        "stored {} change files ({} snapshots), {} pages, {} bytes",
        sizes.files, sizes.snapshots, sizes.pages, sizes.bytes
    );
    report_paths(&reached, temperd_dst::all_probes(false));
    Ok(())
}

/// One folder's files by TXID, with whether each is a snapshot.
type Folder<'a> = BTreeMap<u64, (bool, &'a [u8])>;

/// Write a storm's change files out under their object keys, for a reader that isn't
/// ours. Beside each epoch folder, `e7.image` is the database its unbroken run from
/// TXID 1 rebuilds to, and the two decoders in this repository have to agree on it.
fn export(seed: &str, steps: &str, dir: &str) -> Result<()> {
    let seed = seed.parse().map_err(|_| USAGE)?;
    let steps = steps.parse().map_err(|_| USAGE)?;
    let mut cluster = Cluster::new();
    scenarios::storm(&mut cluster, seed, steps)?;
    let mut folders = BTreeMap::<(String, u64), Folder<'_>>::new();
    for (key, bytes) in cluster.stored_objects("actors/") {
        if let Some(name) = replayed::parse_file_key(key) {
            let path = format!("{dir}/{key}");
            let parent = path.rsplit_once('/').map_or(dir, |(parent, _)| parent);
            fs::create_dir_all(parent).map_err(|e| format!("{parent}: {e}"))?;
            fs::write(&path, bytes).map_err(|e| format!("{path}: {e}"))?;
            folders
                .entry((name.actor_prefix, name.epoch))
                .or_default()
                .insert(name.txid, (name.snapshot, bytes));
        }
    }
    let mut images = 0;
    for ((actor, epoch), folder) in folders {
        let run: Vec<(bool, &[u8])> = (1..).map_while(|t| folder.get(&t).copied()).collect();
        if run.is_empty() {
            continue;
        }
        let newest = run.iter().rposition(|(snapshot, _)| *snapshot).unwrap_or(0);
        let files = run[newest..]
            .iter()
            .map(|(_, bytes)| ChangeFile::decode(bytes))
            .collect::<Result<Vec<_>>>()?;
        let image = rebuild(&files)?;
        if replayed::apply(run[newest..].iter().map(|(_, bytes)| *bytes))? != image {
            return Err(format!("{actor}/e{epoch}: the two decoders disagree"));
        }
        let path = format!("{dir}/{actor}/e{epoch}.image");
        fs::write(&path, image).map_err(|e| format!("{path}: {e}"))?;
        images += 1;
    }
    println!("seed {seed}: {images} epochs exported to {dir}");
    Ok(())
}

/// A snapshot of a database that reaches past the page SQLite never stores. It needs
/// a gigabyte of memory, which is why it isn't a test the reference tool could read.
fn lock_page_file(path: &str) -> Result<()> {
    let image = vec![0; (LOCK_PAGE as usize + 1) * PAGE_SIZE];
    let (db_pages, pages) = image_pages(&image);
    let mut sums = PageSums::default();
    sums.apply(db_pages, &pages);
    let file = ChangeFile {
        min_txid: 1,
        txid: 1,
        timestamp_ms: 0,
        db_pages,
        pre_apply: 0,
        post_apply: sums.rolling(),
        pages,
    };
    fs::write(path, file.encode()).map_err(|e| format!("{path}: {e}"))
}

/// Save the journal even for a failed run, so that its prefix can be inspected.
fn capture(name: &str, schedule: &str, observations: &str, audited: bool) -> Result<()> {
    let mut c = Cluster::new();
    c.audit.record_only = !audited;
    c.record_observations("account-42")?;
    let run = match name {
        "lost-claim" => scenarios::lost_claim(&mut c),
        "late-read" => scenarios::late_read(&mut c),
        "late-upload" => scenarios::late_upload(&mut c),
        _ => match name.strip_prefix("race:") {
            Some(seed) => scenarios::race(&mut c, seed.parse().map_err(|_| USAGE)?),
            None => scenarios::takeover(&mut c, name.parse().map_err(|_| USAGE)?),
        },
    };
    save(schedule, &c.trace)?;
    save(observations, &c.observations().ok_or("no journal")?)?;
    run
}

/// Journal a late read with an injected defect and the audit in record-only mode.
/// Trace validation has to reject the result by itself.
fn capture_fault(name: &str, schedule: &str, observations: &str) -> Result<()> {
    let fault = match name {
        "forged-check" => Fault::ForgePassingChecks,
        "unchecked-read" => Fault::ReleaseUncheckedReads,
        _ => return Err(USAGE.into()),
    };
    let mut c = Cluster::with_fault(fault);
    c.audit.record_only = true;
    c.record_observations("account-42")?;
    let run = scenarios::late_read(&mut c);
    save(schedule, &c.trace)?;
    save(observations, &c.observations().ok_or("no journal")?)?;
    println!("audit saw {:?}; run ended {run:?}", c.audit.overruled);
    Ok(())
}

const ACTOR: &str = "account-42";

fn storage_schedule(c: &mut Cluster, name: &str) -> Result<()> {
    match name {
        "evict" => scenarios::evict_and_reuse(c),
        "restart" => scenarios::restart_after_eviction(c),
        "gap" => scenarios::listing_gap(c),
        "superseded" => scenarios::superseded_owner(c),
        "read-during-check" => scenarios::read_during_check(c),
        "spill-reset" => scenarios::spill_onto_a_reset_log(c),
        "startup-refused" => scenarios::startup_refused(c),
        "startup-foreign" => scenarios::startup_foreign(c),
        "startup-recovers" => scenarios::startup_recovers(c),
        seed => scenarios::tour(c, seed.parse().map_err(|_| USAGE)?),
    }
}

/// A storage schedule with no journal, for one whose steps `storage.qnt` does not describe, such as a checkpoint
/// (`spill-reset`).
fn run_storage(name: &str) -> Result<()> {
    let mut c = Cluster::new();
    storage_schedule(&mut c, name)?;
    println!("{name}: {} steps; audit passed", c.trace.len());
    Ok(())
}

fn capture_storage(name: &str, schedule: &str, observations: &str) -> Result<()> {
    let mut c = Cluster::new();
    c.record_storage_observations(ACTOR)?;
    let run = storage_schedule(&mut c, name);
    save(schedule, &c.trace)?;
    run?;
    save(observations, &c.storage_observations().ok_or("no journal")?)
}

/// Journal a run with an injected defect and the audit in record-only mode. Trace
/// validation has to reject the result by itself.
fn capture_storage_fault(name: &str, schedule: &str, observations: &str) -> Result<()> {
    let (fault, scenario) = match name {
        "forged-check" => (Fault::ForgePassingChecks, "superseded"),
        "unchecked-read" => (Fault::ReleaseUncheckedReads, "read-during-check"),
        "restore-empty" => (Fault::RestoreEmpty, "evict"),
        _ => return Err(USAGE.into()),
    };
    let mut c = Cluster::with_fault(fault);
    c.audit.record_only = true;
    c.record_storage_observations(ACTOR)?;
    let run = storage_schedule(&mut c, scenario);
    save(schedule, &c.trace)?;
    save(observations, &c.storage_observations().ok_or("no journal")?)?;
    println!("audit saw {:?}; run ended {run:?}", c.audit.overruled);
    Ok(())
}

fn capture_pipeline(seed: &str, schedule: &str, observations: &str) -> Result<()> {
    let mut c = Cluster::new();
    c.record_pipeline_observations(ACTOR)?;
    let run = scenarios::pipeline_tour(&mut c, seed.parse().map_err(|_| USAGE)?);
    save(schedule, &c.trace)?;
    run?;
    save(
        observations,
        &c.pipeline_observations().ok_or("no journal")?,
    )
}

fn capture_execution(
    seed: &str,
    schedule: &str,
    observations: &str,
    fault: Option<Fault>,
    tour: fn(&mut Cluster, u64) -> Result<()>,
) -> Result<()> {
    let mut c = fault.map_or_else(Cluster::new, Cluster::with_fault);
    c.audit.record_only = fault.is_some();
    c.record_execution_observations()?;
    let run = tour(&mut c, seed.parse().map_err(|_| USAGE)?);
    save(schedule, &c.trace)?;
    save(
        observations,
        &c.execution_observations().ok_or("no journal")?,
    )?;
    run
}

fn capture_messaging(
    seed: &str,
    schedule: &str,
    observations: &str,
    fault: Option<Fault>,
) -> Result<()> {
    let mut c = fault.map_or_else(Cluster::new, Cluster::with_fault);
    c.audit.record_only = fault.is_some();
    c.record_messaging_observations()?;
    let run = match seed.parse() {
        Ok(seed) => messaging_observations::messaging_tour(&mut c, seed),
        Err(_) => messaging_observations::messaging_schedule(&mut c, seed),
    };
    save(schedule, &c.trace)?;
    save(
        observations,
        &c.messaging_observations().ok_or("no journal")?,
    )?;
    run
}

fn run(args: &[String]) -> Result<()> {
    match args {
        [op, seed, steps, rest @ ..] if op == "storm" && rest.len() <= 1 => {
            storm(seed, steps, rest.first())
        }
        [op, seeds, steps] if op == "soak" => soak(seeds, steps),
        [op, seeds, steps] if op == "soak-execution" => soak_execution(seeds, steps),
        [op, seeds, steps] if op == "soak-messaging" => soak_messaging(seeds, steps),
        [op, seeds, steps] if op == "soak-timers" => soak_timers(seeds, steps),
        [op, seeds, steps] if op == "soak-wakes" => soak_wakes(seeds, steps),
        [op, seed, steps, dir] if op == "export" => export(seed, steps, dir),
        [op, file] if op == "lock-page-file" => lock_page_file(file),
        [op, file] if op == "replay" => replay(file),
        [op, files @ ..] if op == "drive" && !files.is_empty() => drive(files, drive_itf),
        [op, files @ ..] if op == "drive-storage" && !files.is_empty() => {
            drive(files, storage_mbt::drive_storage)
        }
        [op, files @ ..] if op == "drive-execution" && !files.is_empty() => {
            drive(files, execution_mbt::drive_execution)
        }
        [op, files @ ..] if op == "drive-messaging" && !files.is_empty() => {
            drive(files, messaging_mbt::drive_messaging)
        }
        [op, seed, schedule, path] if op == "capture-timer-firing" => {
            capture_timers(seed, schedule, path, timers_observations::firing_tour)
        }
        [op, seed, schedule, path] if op == "capture-timer-entries" => {
            capture_timers(seed, schedule, path, timers_observations::entries_tour)
        }
        [op, files @ ..] if op == "drive-timer-firing" && !files.is_empty() => {
            drive(files, timers_mbt::drive_firing)
        }
        [op, files @ ..] if op == "drive-timer-entries" && !files.is_empty() => {
            drive(files, timers_mbt::drive_entries)
        }
        [op, files @ ..] if op == "drive-pipeline" && !files.is_empty() => {
            drive(files, storage_mbt::drive_pipeline)
        }
        [op, files @ ..] if op == "restore-choice" && !files.is_empty() => restore_choice(files),
        [op, name, schedule, observations] if op == "capture" => {
            capture(name, schedule, observations, true)
        }
        [op, name, schedule, observations] if op == "capture-unaudited" => {
            capture(name, schedule, observations, false)
        }
        [op, name, schedule, observations] if op == "capture-fault" => {
            capture_fault(name, schedule, observations)
        }
        [op, name] if op == "run-storage" => run_storage(name),
        [op, name, schedule, observations] if op == "capture-storage" => {
            capture_storage(name, schedule, observations)
        }
        [op, name, schedule, observations] if op == "capture-storage-fault" => {
            capture_storage_fault(name, schedule, observations)
        }
        [op, seed, schedule, observations] if op == "capture-messaging" => {
            capture_messaging(seed, schedule, observations, None)
        }
        [op, name, schedule, observations] if op == "capture-messaging-fault" => capture_messaging(
            name,
            schedule,
            observations,
            Some(Fault::ForgePassingChecks),
        ),
        [op, seed, schedule, observations] if op == "capture-execution" => capture_execution(
            seed,
            schedule,
            observations,
            None,
            execution_observations::execution_tour,
        ),
        [op, seed, schedule, observations] if op == "capture-execution-flow" => capture_execution(
            seed,
            schedule,
            observations,
            None,
            execution_observations::flow_tour,
        ),
        [op, seed, schedule, observations] if op == "capture-execution-fault" => capture_execution(
            seed,
            schedule,
            observations,
            Some(Fault::ForgePassingChecks),
            execution_observations::execution_tour,
        ),
        [op, seed, schedule, observations] if op == "capture-pipeline" => {
            capture_pipeline(seed, schedule, observations)
        }
        [op, schedule, file, actor] if op == "observe" => {
            let mut c = Cluster::new();
            c.record_observations(actor)?;
            c.replay(&read_schedule(schedule)?)?;
            save(file, &c.observations().ok_or("no journal")?)
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
