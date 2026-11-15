"""The reach floors of each storm over its seed set (decision 208's landing 6, temperd's REACHED lists: "paths the
storm must reach, or its passing audit is vacuous", vendor/temperd/crates/dst/tests/storm.rs). It reads the floors
(checks/storm-reach/floors.txt) and, for each storm they name, a directory of that storm's seeds as checks/62-storm-reach
leaves them: `<seed>.err`, the seed's stderr from `temper-scenarios --coverage <storm> --seed <seed>`, and `<seed>.rc`,
its exit, when the run wrote one. It builds and runs nothing. Run it as `python3 -I`.

usage: python3 -I reach.py <floors> <storm>=<dir> [<storm>=<dir> ...]
       python3 -I reach.py --storms <floors>    each storm the floors name and its seed count, one a line

A seed has finished when its stderr holds its coverage line (`coverage seed=...`, crates/temper-sim/src/lib.rs
`Sim::fault_coverage`, which the binary says as each run it made ends). A seed with no coverage line has not finished:
the check's 300 s bound stopped it (exit 124 or 137, a speed finding), or it ended some other way the line was never
said (its exit is named), or it was not run here (no stderr file). For each floor, K is how many finished seeds reached
its tag and U how many of its N seeds did not finish:
- K at or above the floor L: it holds.
- K and U together below L: it is below its floor.
- otherwise it can't be told: the unfinished seeds could bring it to L, or not. That fails too, since an unfinished
  seed is a red of its own until the speed stream fixes it.
A floor is never lowered to fit a seed.

Exit 0 when every floor holds, 1 when one is below its floor or can't be told, 2 when this could not read what it
reads: a floors line not in its form, a storm given no directory, or a coverage, reach or judged line not in the form
below.
"""
import os
import re
import sys

FLOOR = re.compile(r'(?P<storm>\S+) (?P<tag>\S.*?) (?P<least>\d+) of (?P<seeds>\d+)')
WHY = re.compile(r'decision (?P<decision>\d+): (?P<why>\S.*)')

# The coverage line, by lib.rs `Sim::fault_coverage`: `fired=` names each kind that did harm on the run, as
# `<Kind>:<a>/<b>,`, where a is how often it landed (`Sim::landed`: the harness's harm records, and what the run saw land
# that the harness keeps no harm for) and b how many of those a hit a node during its own recovery, so b is part of a. A
# kind is in `fired=` only once it landed, so a seed reached it when a is 1 or more; b is not read, since a landing in a
# recovery is a landing. `never=` names each kind the run had on that never landed: fault kinds, not paths.
# `paths_reached=<n>:` names every path the code and the harness recorded taking, each ended by `;`.
COVERAGE = re.compile(
    r'coverage seed=(?P<seed>\d+) transitions=(?P<transitions>\d+) fired=(?P<fired>\S*) never=(?P<never>\S*) '
    r'windows=(?P<windows>\S*)(?: outside_failed=(?P<outside>\d+))? paths_reached=(?P<paths>\d+):(?P<names>.*)')
LANDED = re.compile(r'(?P<kind>[A-Za-z]+):(?P<times>\d+)/(?P<in_recovery>\d+)')
KIND = re.compile(r'[A-Za-z]+')

# The storm's reach line, by scenarios/suite/storm.rs `Reach::summary`, said once its storm's steps have drained, by the
# storms that ask again in their quiet phase. Each count is named by its own words; a line not in this form stops this.
# A storm that steps a new holder's clock back (storm.rs `Storm::steps_a_new_holder_back`, the commits storm) says two
# more at its end, how many times S-COMMIT-01's race stepped a new holder's clock back, once a bump was told committed
# there, and on how many the race was placed; another storm's line has neither, and reads as 0 of each.
REACH_LINE = re.compile(r'note: seed (?P<seed>\d+) reach: (?P<said>.*)')
REACH = re.compile(
    r'storm writes (?P<writes>\d+), reached their record (?P<reached>\d+), committed under faults (?P<committed>\d+); '
    r'key again: the same request (?P<same>\d+) \((?P<same_committed>\d+) on a committed key\), '
    r'other input (?P<input>\d+) \((?P<input_committed>\d+)\), '
    r'another action (?P<action>\d+) \((?P<action_committed>\d+)\); '
    r'new records made (?P<makes>\d+) \((?P<makes_committed>\d+) committed\)'
    r'(?:; a new holder\'s clock stepped back (?P<backs>\d+) \((?P<backs_placed>\d+) placed\))?')
REACH_NAMES = {
    'storm writes': 'writes',
    'reached their record': 'reached',
    'committed under faults': 'committed',
    'key again: the same request': 'same',
    'key again: the same request on a committed key': 'same_committed',
    'key again: other input': 'input',
    'key again: other input on a committed key': 'input_committed',
    'key again: another action': 'action',
    'key again: another action on a committed key': 'action_committed',
    'new records made': 'makes',
    'new records made, told committed': 'makes_committed',
    "a new holder's clock stepped back": 'backs',
    "a new holder's clock stepped back, placed": 'backs_placed',
}

# `judged: <invariant> <count>`, by storm.rs `Judge::report` (and tools/temper-v2/src/dst.rs `judged_said`): said at the
# run's end look, only for an invariant whose covers name a SPEC ID.
JUDGED = re.compile(r'judged: (?P<invariant>\S+) (?P<count>\d+)')
# `note: seed <n> judged: <invariant> judged ...`, by scenarios/suite/invariant.rs `said_of`: said at the end look for
# every invariant that names what it judges, a SPEC ID or not. "<invariant> judged nothing (0 <kind>, ...)" when every
# count is 0; otherwise each kind as "<count> <kind>" or "<kind>: judged nothing", joined by ", ", and what it counted
# but did not judge after "; ".
NOTED = re.compile(r'note: seed (?P<seed>\d+) judged: (?P<invariant>\S+) judged (?P<said>.*)')
# `note: seed <n> judged under faults: <invariant> judged <count> <kind>, ...`, by scenarios/suite/storm.rs
# `Run::storm` (`Judge::judged_since`): said once the storm's steps have drained, by every storm that sets up before its
# faults, for each invariant that names what it judges: how much of each kind it judged from the faults' beginning to
# the storm's end, so neither the setup's work before them nor the quiet phase's after counts. Each of its kinds is
# named, as "<count> <kind>", 0 among them.
FAULTED = re.compile(r'note: seed (?P<seed>\d+) judged under faults: (?P<invariant>\S+) judged (?P<said>.*)')

TAGS = ('fired', 'judged', 'noted', 'faulted', 'reach', 'path')


class Unreadable(Exception):
    pass


def ranges(seeds):
    """Seeds as short runs: 0-3, 7, 9-12."""
    seeds = sorted(seeds)
    out, at = [], 0
    while at < len(seeds):
        end = at
        while end + 1 < len(seeds) and seeds[end + 1] == seeds[end] + 1:
            end += 1
        out.append(str(seeds[at]) if end == at else f'{seeds[at]}-{seeds[end]}')
        at = end + 1
    return ', '.join(out)


class Floor:
    def __init__(self, at, storm, tag, least, seeds, decision, why):
        self.at, self.storm, self.tag, self.least, self.seeds = at, storm, tag, least, seeds
        self.decision, self.why = decision, why
        self.kind, _, self.name = tag.partition(':')
        self.what = None
        if self.kind in ('noted', 'faulted'):
            invariant, _, what = self.name.partition(':')
            self.name, self.what = invariant, what or None


def read_floors(path):
    try:
        text = open(path, encoding='utf-8').read()
    except OSError as e:
        raise Unreadable(f'{path}: {e}')
    floors, seen, counts = [], set(), {}
    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith('#'):
            continue
        at = f'{path}:{number}'
        left, bar, right = line.partition(' | ')
        floor, why = FLOOR.fullmatch(left), WHY.fullmatch(right)
        if not bar or not floor or not why:
            raise Unreadable(f'{at}: not `<storm> <tag> <least seeds> of <seeds> | decision <n>: <why>`: {line}')
        storm, tag = floor['storm'], floor['tag']
        least, seeds = int(floor['least']), int(floor['seeds'])
        one = Floor(at, storm, tag, least, seeds, int(why['decision']), why['why'])
        if one.kind not in TAGS or not one.name:
            raise Unreadable(f'{at}: {tag} is none of the tags {", ".join(t + ":" for t in TAGS)} with a name')
        if one.kind == 'reach' and one.name not in REACH_NAMES:
            raise Unreadable(f'{at}: the reach line names no count {one.name!r}; it names {", ".join(REACH_NAMES)}')
        if one.kind == 'fired' and not KIND.fullmatch(one.name):
            raise Unreadable(f'{at}: {one.name!r} is not a fault kind\'s name')
        if not 1 <= least <= seeds:
            raise Unreadable(f'{at}: a floor of {least} of {seeds} seeds holds nothing or can\'t be met')
        if (storm, tag) in seen:
            raise Unreadable(f'{at}: {storm} {tag} has a floor already')
        seen.add((storm, tag))
        if counts.setdefault(storm, seeds) != seeds:
            raise Unreadable(f'{at}: {storm}\'s floors are over {counts[storm]} seeds, and this one over {seeds}')
        floors.append(one)
    if not floors:
        raise Unreadable(f'{path}: no floor')
    return floors, counts


class Seed:
    """What one finished seed said."""

    def __init__(self, seed):
        self.seed = seed
        self.fired = {}
        self.never = set()
        self.paths = set()
        self.paths_read = True
        self.reach = None
        self.judged = {}
        self.noted = {}
        self.faulted = None


def landed(field, at):
    parts = [part for part in field.split(',') if part]
    if field and not field.endswith(','):
        raise Unreadable(f'{at}: fired= does not end its list with a comma: {field[:200]}')
    out = {}
    for part in parts:
        one = LANDED.fullmatch(part)
        if not one or int(one['in_recovery']) > int(one['times']):
            raise Unreadable(f'{at}: fired= holds {part!r}, not <Kind>:<landed>/<in recovery>')
        out[one['kind']] = out.get(one['kind'], 0) + int(one['times'])
    return out


def read_seed(path, seed):
    """The seed's coverage, reach and judged lines, or None when it holds no coverage line."""
    try:
        text = open(path, encoding='utf-8', errors='replace').read()
    except OSError as e:
        raise Unreadable(f'{path}: {e}')
    said, finished = Seed(seed), False
    for number, line in enumerate(text.splitlines(), 1):
        at = f'{path}:{number}'
        if line.startswith('coverage '):
            cov = COVERAGE.fullmatch(line)
            if not cov:
                raise Unreadable(f'{at}: a coverage line not in lib.rs `Sim::fault_coverage`\'s form: {line[:300]}')
            if int(cov['seed']) != seed:
                raise Unreadable(f'{at}: the coverage line is of seed {cov["seed"]}, in the file of seed {seed}')
            finished = True
            for kind, times in landed(cov['fired'], at).items():
                said.fired[kind] = said.fired.get(kind, 0) + times
            for kind in filter(None, cov['never'].split(',')):
                if not KIND.fullmatch(kind):
                    raise Unreadable(f'{at}: never= holds {kind!r}, not a fault kind')
                said.never.add(kind)
            names = cov['names']
            paths = [name for name in names.split(';')[:-1]] if names.endswith(';') or not names else None
            if paths is None or len(paths) != int(cov['paths']) or len(set(paths)) != len(paths):
                said.paths_read = False
            else:
                said.paths.update(paths)
            continue
        reach = REACH_LINE.fullmatch(line)
        if reach:
            counts = REACH.fullmatch(reach['said'])
            if int(reach['seed']) != seed or not counts:
                raise Unreadable(f'{at}: a reach line not in storm.rs `Reach::summary`\'s form, or of another seed: '
                                 f'{line[:300]}')
            said.reach = said.reach or dict.fromkeys(REACH_NAMES.values(), 0)
            for name, count in counts.groupdict().items():
                said.reach[name] += int(count or 0)
            continue
        if line.startswith('judged: '):
            judged = JUDGED.fullmatch(line.strip())
            if not judged:
                raise Unreadable(f'{at}: a judged line not `judged: <invariant> <count>`: {line[:300]}')
            name = judged['invariant']
            said.judged[name] = said.judged.get(name, 0) + int(judged['count'])
            continue
        faulted = FAULTED.fullmatch(line)
        if faulted:
            if int(faulted['seed']) != seed:
                raise Unreadable(f'{at}: a note of seed {faulted["seed"]}, in the file of seed {seed}')
            said.faulted = said.faulted or {}
            said.faulted.setdefault(faulted['invariant'], []).append((at, faulted['said']))
            continue
        noted = NOTED.fullmatch(line)
        if noted:
            if int(noted['seed']) != seed:
                raise Unreadable(f'{at}: a note of seed {noted["seed"]}, in the file of seed {seed}')
            said.noted.setdefault(noted['invariant'], []).append((at, noted['said']))
    return said if finished else None


def noted_count(seed, floor):
    """How many the seed's note says the invariant judged: in all, or of the floor's kind; None when it said no note."""
    notes = seed.noted.get(floor.name)
    if not notes:
        return None
    total = 0
    for at, said in notes:
        if said.startswith('nothing'):
            if floor.what and f'0 {floor.what}' not in said:
                raise Unreadable(f'{at}: {floor.name} names no kind {floor.what!r}: {said[:300]}')
            continue
        listed = said.split('; ', 1)[0]
        if floor.what is None:
            total += sum(int(n) for n in re.findall(r'(?:^|, )(\d+) ', listed))
            continue
        kind = re.escape(floor.what)
        count = re.search(rf'(?:^|, )(\d+) {kind}(?=, |$)', listed)
        if count:
            total += int(count[1])
        elif not re.search(rf'(?:^|, ){kind}: judged nothing(?=, |$)', listed):
            raise Unreadable(f'{at}: {floor.name} names no kind {floor.what!r}: {said[:300]}')
    return total


def faulted_count(seed, floor):
    """How many the seed's note says the invariant judged under the faults: in all, or of the floor's kind; None when
    the seed said no such note at all (it ended before its storm's steps drained), 0 when it said none of this one."""
    if seed.faulted is None:
        return None
    total = 0
    for at, said in seed.faulted.get(floor.name, []):
        counts = re.findall(r'(?:^|, )(\d+) ', said)
        if floor.what is None:
            total += sum(int(n) for n in counts)
            continue
        count = re.search(rf'(?:^|, )(\d+) {re.escape(floor.what)}(?=, |$)', said)
        if not count:
            raise Unreadable(f'{at}: {floor.name} names no kind {floor.what!r}: {said[:300]}')
        total += int(count[1])
    return total


def count_of(seed, floor):
    """How far the seed reached the floor's tag: a count, 0 for none, or None when the seed said no line it is read
    from (a reach line, or the end look's judged lines and notes)."""
    if floor.kind == 'fired':
        return seed.fired.get(floor.name, 0)
    if floor.kind == 'path':
        if not seed.paths_read:
            raise Unreadable(f'seed {seed.seed}: its paths_reached list does not read as the count it names, each '
                             f'ended by ";", so {floor.tag} can\'t be read')
        return int(floor.name in seed.paths)
    if floor.kind == 'reach':
        return None if seed.reach is None else seed.reach[REACH_NAMES[floor.name]]
    if floor.kind == 'faulted':
        return faulted_count(seed, floor)
    if floor.kind == 'judged':
        if not seed.judged and not seed.noted:
            return None
        return seed.judged.get(floor.name, 0)
    if not seed.judged and not seed.noted:
        return None
    return noted_count(seed, floor) or 0


def unfinished_why(directory, seed):
    if not os.path.exists(os.path.join(directory, f'{seed}.err')):
        return 'not run here'
    try:
        code = open(os.path.join(directory, f'{seed}.rc'), encoding='utf-8').read().strip()
    except OSError:
        return 'no coverage line'
    if code == '124':
        return f'exit {code}, the 300 s bound'
    if code == '137':
        return f'exit {code}, killed (the bound\'s kill after its term, or another)'
    return f'exit {code}, no coverage line'


def judge(storm, floors, seeds, directory):
    """Says each of the storm's floors over its seeds' stderr in the directory; the floors not shown held."""
    if not os.path.isdir(directory):
        raise Unreadable(f'{storm}: {directory} is no directory')
    finished, unfinished = {}, {}
    for seed in range(seeds):
        path = os.path.join(directory, f'{seed}.err')
        said = read_seed(path, seed) if os.path.exists(path) else None
        if said is None:
            unfinished[seed] = unfinished_why(directory, seed)
        else:
            finished[seed] = said
    print(f'{storm}: {len(finished)} of {seeds} seeds finished (each said its coverage line)')
    by_why = {}
    for seed, why in unfinished.items():
        by_why.setdefault(why, []).append(seed)
    for why, which in sorted(by_why.items()):
        if why == 'not run here':
            print(f'  not run here, no stderr: seeds {ranges(which)}')
        else:
            speed = ': a speed finding, each a red of its own until the speed stream fixes it' if 'bound' in why else (
                ': each a red of its own')
            print(f'  did not finish ({why}): seeds {ranges(which)}{speed}')
    kinds = {k for s in finished.values() for k in list(s.fired) + list(s.never)}
    wants = {f.kind for f in floors}
    if 'reach' in wants:
        none = [s for s, said in finished.items() if said.reach is None]
        if none:
            print(f'  said no reach line (ended before the storm\'s steps drained), so they reach no reach: tag: '
                  f'seeds {ranges(none)}')
    if 'faulted' in wants:
        none = [s for s, said in finished.items() if said.faulted is None]
        if none:
            print(f'  said no note of what was judged under faults (ended before the storm\'s steps drained), so they '
                  f'reach no faulted: tag: seeds {ranges(none)}')
    if wants & {'judged', 'noted'}:
        none = [s for s, said in finished.items() if not said.judged and not said.noted]
        if none:
            print(f'  said no judged line or note (ended before the end look), so they reach no judged: or noted: '
                  f'tag: seeds {ranges(none)}')
    not_run = sum(1 for why in unfinished.values() if why == 'not run here')
    stopped = len(unfinished) - not_run
    open_seeds = ' and '.join(part for part in (f'{stopped} that did not finish' if stopped else '',
                                               f'{not_run} not run here' if not_run else '') if part)
    failed = []
    for floor in floors:
        counts = {seed: count_of(said, floor) for seed, said in finished.items()}
        reached = sorted(seed for seed, count in counts.items() if count)
        k, u, least = len(reached), len(unfinished), floor.least
        total = sum(count or 0 for count in counts.values())
        line = (f'{storm} {floor.tag}: reached on {k} of {len(finished)} finished seeds (floor {least} of '
                f'{floor.seeds})')
        if k >= least:
            verdict = 'holds'
        elif k + u < least:
            verdict = 'BELOW its floor' + (f': {k + u} even if every seed without a coverage line ({u}) reached it'
                                           if u else '')
            failed.append(floor)
        else:
            verdict = f'CAN\'T BE TOLD: {least - k} more needed, and {open_seeds} could each reach it or not'
            failed.append(floor)
        extra = f'; {total} in all'
        if 0 < k <= 10:
            extra += f', on seeds {ranges(reached)}'
        if floor.kind == 'fired' and k < least:
            on = sum(1 for said in finished.values() if floor.name in said.never)
            extra += f'; on and never landed on {on} finished seeds'
            if floor.name not in kinds:
                extra += f'; no finished seed had {floor.name} on: the storm draws none, or it is no FaultKind'
        if floor.kind == 'judged' and not any(floor.name in said.judged for said in finished.values()):
            extra += (f'; no finished seed said a judged line for {floor.name}: Judge::report says one only for an '
                      f'invariant whose covers name a SPEC ID')
        if floor.kind == 'noted' and not any(floor.name in said.noted for said in finished.values()):
            extra += f'; no finished seed said a note of what {floor.name} judged'
        if floor.kind == 'faulted' and not any(floor.name in (said.faulted or {}) for said in finished.values()):
            extra += f'; no finished seed said a note of what {floor.name} judged under faults'
        print(f'{line}: {verdict}{extra}')
    return failed


def main(argv):
    if len(argv) == 3 and argv[1] == '--storms':
        _, counts = read_floors(argv[2])
        for storm, seeds in counts.items():
            print(storm, seeds)
        return 0
    if len(argv) < 3 or argv[1].startswith('-'):
        print(__doc__.split('\n\n')[1], file=sys.stderr)
        return 2
    floors, counts = read_floors(argv[1])
    dirs = {}
    for arg in argv[2:]:
        storm, eq, directory = arg.partition('=')
        if not eq or storm not in counts:
            raise Unreadable(f'{arg}: not <storm>=<dir> for a storm the floors name ({", ".join(counts)})')
        dirs[storm] = directory
    missing = [storm for storm in counts if storm not in dirs]
    if missing:
        raise Unreadable(f'the floors name {", ".join(missing)}, and no directory of its seeds was given')
    failed = []
    for storm, seeds in counts.items():
        failed += judge(storm, [f for f in floors if f.storm == storm], seeds, dirs[storm])
    held = len(floors) - len(failed)
    print(f'reach floors: {held} of {len(floors)} hold' + ('' if not failed else
          f'; not shown held: {"; ".join(f"{f.storm} {f.tag} (decision {f.decision})" for f in failed)}'))
    return 1 if failed else 0


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv))
    except Unreadable as e:
        print(f'reach floors: could not read what they read: {e}', file=sys.stderr)
        sys.exit(2)
