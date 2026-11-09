# What the kernel's proofs rest on

C-12's trusted base: what a proven verdict believes without proof, and why each part is there. `checks/49-core-proofs` reads this table against SPEC's list, `checks/crates.txt` and its `uses` lines, so a crate added there has no base until it has a row here. A row's first cell is the part's exact name, and its second is the reason.

Trusting a part means: if it is wrong, a proof here can be wrong with it, and nothing else in the gate is sure to notice.

## The parts SPEC names

| Part | Why it is trusted |
|---|---|
| every kernel crate outside the core | They hold what can't be proved: async shells, sockets, files, and calls into the runtime, wasmtime and Cedar. They decide nothing about a verdict's meaning by the rule of C-02, and simulation and QA check them. Each has its row below. |
| the crates on C-02's list | Outside no_std crates a core crate may depend on. Each `uses` line in `checks/crates.txt` needs its own row below. |
| chacha20poly1305 | RustCrypto's AEAD, on C-02's list for `temper-kernel`'s sealing, and its dependencies with it. No proof here says what it computes: `checks/49-one-log-schema` holds it to the RFC's vector, and a proof of a move says nothing of what a sealed value holds. |
| p256 | RustCrypto's P-256 and ECDSA, on C-02's list for `temper-kernel` to verify an issuer's ES256 signature (S-AUTH-02), and its dependencies with it. Only its verifying half is called, and no key to sign with is ever held. No proof here says what it computes: simulation holds it to real signatures, good and forged, and a proof of a move says nothing of who verified. |
| the pinned runtime | `vendor/temperd` gives ownership, leases, takeover, one handler at a time, durable commits and timers, and it is not ours to prove. The machine relies only on the nine host facts in SPEC section 0, and S-LOG-06's kit checks each. C-13 and B-13 hold what it may carry. |
| Verus with its bundled solver | It says every Verus proof here holds, and it trusts Z3 for that, unlike the small checker, which trusts no solver. Its version is pinned by `checks/49-core-proofs`, and the check runs with `--no-cheating`. |
| rustc | Verus reads Rust through rustc, and the release build is rustc's output: a miscompile breaks what was proved. That includes its derived `Ord` on names, on pairs of them and on values, which `names_are_ordered`, `reads_are_ordered` and `values_are_ordered` take to be lawful orders, its derived `Clone` on values and what they hold, which `what_a_request_holds_copies_as_it_is` in `schema.rs` takes to give what it copied, its derived `Ord` on a sort's node, on text and on `&str`, which `declarations_are_lawful` takes to be lawful orders in which two strings that say one text are one key, its derived `Ord` on a term's `Node`, which `keys_are_lawful` in `terms.rs` takes to be lawful and to read a list's items, and its derived `PartialEq`, `PartialOrd` and `Ord` on the ids that wrap one number. The toolchain is pinned in `rust-toolchain.toml`. |
| cedar-policy | `temper-policy` evaluates the IR's typed policy with it. A proof of a policy rule is about the prover's encoding, and S-VERIFY-05's differential holds Cedar to that, sample by sample and not for all inputs. |
| cedar-policy-core | Cedar's engine, which `cedar-policy` wraps, and what `temper-policy` links, by the `uses` line in `checks/crates.txt`, with its dependencies. `cedar-policy`'s own API builds a policy only from text or JSON, which S-POLICY-02 rules out. Nothing proves what it decides, as the row above says. |
| wasmtime | `temper-wasm` runs modules in it. A module's Verus proof is about its Rust, so what the compiled module does in the sandbox rests on wasmtime's compiler and its limits. |
| Lean with its kernel | It says each Lean proof under `proofs/lean` holds: the checker's rules, the explorer's search and the translation. Each proof's check refuses `sorry` and any axiom past Lean's three standard ones, and the version is pinned by each `lean-toolchain`. |
| the rule table's Lean statement | The theorem that a proof the checker accepts means the claim holds is about the rules as Lean states them. The 104 data rows are generated from `table.rs`, and the 46 by-hand rows are ports. Verus proves the Rust does what `checker/lean.rs` says, row by row but for `arith_poly_norm`, and that `lean.rs` says what the Lean says is compared by reading. Every stored proof running through both checkers narrows this and does not close it. |
| the Lean definition of the IR's meaning | "The rule holds on every run" means what `Translation.Meaning` says an app does. It is a model of the Rust step, and `checks/49-lean-meaning` compares the two on sampled moves, not on all of them. |

## Each kernel crate outside the core

| Part | Why it is trusted |
|---|---|
| temper-host | Maps the machine's transaction onto the runtime's handler context, and has to be async and call the runtime, which Verus can't read. The conformance kit and simulation check it. |
| temper-api | Pure request handling, but over text and HTTP's shapes. It decides what reaches a move, not what a move means. Simulation and QA check it. |
| temper-egress | The one way out, over an HTTP client no proof can reach. Simulation checks its door and QA uses it. |
| temper-wasm | The host of modules, calling into wasmtime, which can't be proved. Simulation checks it. |
| temper-policy | Calls cedar-policy-core, which can't be proved. The differential in S-VERIFY-05 checks it. |
| temper-io | The only crate that calls files, the environment and processes. It moves bytes and decides nothing, so there is nothing of a verdict in it to prove. |
| temper-serve | The serving binary, which wires the others together and links no solver or verifier. QA runs it. |
| temper-admission | The install gate's binary. It pipes text to solvers and translates what they write, and the small checker judges all of that, so a bug here can refuse a rule and can't prove one. It does choose what the checker is asked, and that is what the translation's proof is for. |
| temper-bundle | What an author runs on a bundle's files before proposing it. The install gate reads the result again, so a bug here can't get past admission. |

## What these proofs say and how they read the code

| Part | Why it is trusted |
|---|---|
| checks/core-proofs/open_marks.py | It makes what Verus reads from what rustc reads, by taking away the marks of comments, so it decides that the two are the same program. It is small, it only removes marks, and a mark may hold only ghost code or a pinned promise. |
| the commit path's shell | `commit_move` in `temper-kernel` joins what is proved: what the step leaves, what a commit stores of it and the seam's timers. It also reads the log, spells a row and asks the seam, all of which other units are building on, so it isn't proved yet. S-COMMIT-01's scenarios run it. |
| the step's renamings | That the explorer covers every state within its depth is proved for renamings that change nothing it can miss (`renamings_are_lawful` in `explorer/search.rs`), as Lean's proof of the search assumes too. Each run it reports is replayed through the step, so a renaming that breaks this can lose coverage and can't make up a bug. `checks/48-explorer-search` compares it with the unrenamed search. |
| a step's moves and bytes | That a liveness search which finds no run has missed none is proved of a step whose moves compare as what they are and whose states' bytes with no renaming read back as that state (`moves_and_bytes_are_as_they_are` in `explorer/liveness.rs`), beside lawful renamings. No proof shows a step keeps them. Each run the search reports is replayed through the step, so a step that breaks them can lose a run and can't make one up. How it finds its region and its parts needs no proof: `misses_none` checks what they say before it counts. |
| the value side's operations | `means` in `interpret.rs` says what each kind of expression means and `decides_as` what one action does, in terms of what the `ValueSide` operations answer, and `eval` and `transition_within` are proved to give that, over anything they run over. That each operation answers as the trait says, a function of what it is asked and of the move, with a copy of a term being that term and two terms comparing as equal only if they are one, isn't proved of `OnValues`, `OnTerms` or `OnSortedTerms`, which Verus does not read yet, and neither is what each computes. `checks/49-lean-meaning` compares what values give with Lean's meaning on sampled moves, and the scenarios run them. |
| the questions' text | `questions.rs` is proved to ask of every case of every action what that move may assume, what it owes and nothing weaker, in terms of `Texts`: all of these, any of these, not this. What each is as SMT-LIB text is `sorted_terms.rs`, which no proof here reads: the small checker reads every question back, and cvc5, Z3, Ethos and Logos each read it too. |
| the skin's letters | `Letters` and `Spelling` in `temper-quint-parser` are what the proof of its parser can't read of Rust's strings, orders and limits: where a token ends, a name's first letter, the text between quotes, how much has been read again. They promise nothing, so the parser ends within its depth whatever they answer, and a token with no length is refused. `checks/49-quint-parser` holds what they read to Quint's own parser. |
| the reader's cut | `read_sexps` and `read_question` are one line each around what is proved, and hands it `str::get` to cut words with, as Verus has no statement of it. Nothing the reader takes rests on that: it holds each piece to the bytes it asked for, so a wrong cut is refused. Only that the reader takes all that its grammar does rests on `str::get` doing as it says (`cuts_right` in `text.rs`). |
| the small checker's Rust | Until the Verus proof that it applies exactly the rule table lands, its judgment rests on the code as written, the mutation corpus and Lean's checker agreeing with it on every stored proof. Proved so far: how a run ends, the arena of terms it builds in (`terms.rs`), what `assume`, `suppose`, `discharge` and a step do to a run (`Judge` in `judge.rs`), and every row. What reads a question is proved too (`text.rs`), and so is a whole proof's run (`run_proof` in `mod.rs`): what it takes, Lean's `accepts` takes, command by command. `GivenLemmas` too: a lemma counts only if its hash names it, its question as read has the hash its `Acceptance` names and this checker is the one that accepted it. `proofs/lean/checker/README.md` lists it, row by row. |
| what a text hashes to | `Hashing` in `checker/mod.rs` takes SHA-256 of a text, its hex and which checker this is to be functions of what they read, and promises nothing else of them, since no proof here reads `sha256`. That a different question has a different hash is what a hash is for, and no proof says it: it is what makes a lemma's acceptance about that question. `checks/quint-skin/forms.rs` holds it to FIPS 180's own example. |

## What is not in the base

Solvers and agents are not trusted: everything they produce is checked, by the small checker for a proof and by the gate for a build. So cvc5 is here only as a source of proofs, and Z3 only as Verus's solver and a second opinion that can refuse and can't accept. That solvers stay unproven is the default until Sesh answers (section 18 of SPEC).

Lean runs only at the gate and in these proofs. No kernel crate links it or starts it, and `checks/49-core-proofs` holds that.
