# Writing an actor

This page is what an author needs to write and run an actor on temperd. Read it from the top: each term is defined before it is used, and everything hangs off one example.

**State of this page.** It describes commit `3167a9c`, which merges every branch so far. Rolling deploys (step 8) and a fix to how a node's core thread reaches its timers are in that tree and not finished, so anything marked *step 8* may still move. Nothing here has run against real S3. `scripts/real_s3_tests.py` is ready for when a bucket exists.

## The example

The example moves $10 from one account to another, where the two accounts may be on different machines. The code on this page runs: `crates/temperd/tests/compile_pass/design_example.rs` is included as it stands by two tests.

```sh
cargo test -p temperd --test design_example --profile timed    # two real nodes over loopback, about 31 s
cargo test -p temperd-testing --test design_example            # the same actor on the simulator, under a second
```

Six words first.

| Word | What it means here |
| --- | --- |
| **Actor** | A piece of state and the code that changes it, reached by an address such as `account/1`. It handles one message at a time, and it runs on one node at a time. |
| **Node** | A process running this library. Your application is that process. |
| **Bucket** | The store: one S3 bucket, or one Postgres table (`docs/postgres.md`). It holds everything that lasts, and it is the only thing nodes share. |
| **Message** | A protobuf value sent to an actor. Its type says what type its reply has. |
| **Handler** | The code that runs for one message. |
| **Saved** | In the bucket, with this node's right to the actor confirmed. A reply and any messages a handler sent leave only once its changes are saved. |

### The messages

Everything that crosses the network or is saved is protobuf. These are the design's messages, with two changes: `RetryCredit` carries the destination, and the maps are declared so that they encode in a fixed order (see [the rules](#the-rules-you-must-keep)).

```protobuf
package bank;
message Empty        {}
message Deposit      { int64 amount = 1; }
message Balance      { int64 amount = 1; }
message Transfer     { string id = 1; string to = 2; int64 amount = 3; }
message Credit       { string transfer_id = 1; int64 amount = 2; }
message Credited     { string transfer_id = 1; }
message RetryCredit  { string transfer_id = 1; string to = 2; }
message AccountState { int64 balance = 1; map<string, int64> pending = 2; map<string, bool> applied = 3; }
```

A message's name in the system is its protobuf name, `bank.Credit`, so moving or renaming the Rust type changes nothing. Generate the Rust with `prost-build`, calling `enable_type_names()` and `btree_map(["."])`. No test here runs that generation, because no machine here has `protoc`: `crates/temperd/tests/bank/mod.rs` writes the same types by hand, with `prost::Name` and `btree_map`.

Each message then says what it replies with. A value carried by a timer is a *payload*, and has no reply.

```rust
impl Message for Deposit  { type Reply = Balance; }
impl Message for Transfer { type Reply = Empty; }
impl Message for Credit   { type Reply = Credited; }
impl Payload for RetryCredit {}
```

### The actor

```rust
use temperd::*;

#[actor(name = "account", handles(Deposit, Transfer, Credit, Response<Credit>, Timer<RetryCredit>))]
struct Account {
    state: AccountState,
}

impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        Ok(Account { state: ctx.kv().get("state")?.unwrap_or_default() })
    }
}

impl Handler<Deposit> for Account {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        self.state.balance += msg.amount;
        ctx.kv().put("state", &self.state)?;
        Ok(Balance { amount: self.state.balance })
    }
}

impl Handler<Transfer> for Account {
    // A client retries this only after never-ran, or this handler recognises msg.id as Credit does.
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        self.state.balance -= msg.amount;
        self.state.pending.insert(msg.id.clone(), msg.amount);
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Account>(&msg.to);
        ctx.request(to, &msg.id, Credit { transfer_id: msg.id.clone(), amount: msg.amount })?;
        let retry = RetryCredit { transfer_id: msg.id.clone(), to: msg.to };
        ctx.set_timer(&msg.id, ctx.now() + Duration::from_secs(30), retry, 3)?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        if self.state.applied.insert(msg.transfer_id.clone(), true).is_none() {
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
        }
        Ok(Credited { transfer_id: msg.transfer_id })
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        if let Ok(done) = response.result {
            self.state.pending.remove(&done.transfer_id);
            ctx.kv().put("state", &self.state)?;
            ctx.cancel_timer(&done.transfer_id)?;
        }
        Ok(())
    }
}

impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let id = timer.payload.transfer_id.clone();
        if let Some(amount) = self.state.pending.get(&id).copied() {
            let to = ctx.actor::<Account>(&timer.payload.to);
            ctx.request(to, &id, Credit { transfer_id: id.clone(), amount })?;
            let retry = RetryCredit { transfer_id: id.clone(), to: timer.payload.to };
            ctx.set_timer(&id, ctx.now() + Duration::from_secs(30), retry, 3)?;
        }
        Ok(())
    }
}
```

The file also writes `state_version = 1` in the attribute. It does nothing: see [`#[actor]`](#actor).

### Running it

A node needs a number, a bucket, a port with certificates, and a directory. The application then calls actors through it.

```rust
let system = System::builder()
    .node(1)
    .bucket(bucket)
    .messaging(MessagingOptions::new(listener, tls))
    .data_dir("/var/lib/temperd")
    .register::<Account>()
    .start()?;
system.ready().await?;
system.actor::<Account>("1").send(Transfer { id: "t7".into(), to: "2".into(), amount: 10 }).await?;
```

### What happens to one transfer

1. Application code sends `Transfer` to `account/1` and waits for the reply.
2. Account 1's handler takes $10, records `t7` as pending, asks for a credit from account 2 and sets a timer for 30 s. All of that is one change. Nothing leaves yet.
3. The change is saved. The reply and the request leave together. If the change can't be saved, none of it happened.
4. Account 2's handler applies the credit, remembers `t7` so a repeat changes nothing, and replies with `Credited`.
5. The node that made the request brings that reply back to account 1 as a `Response<Credit>`, a message like any other. Account 1 clears `t7` and cancels the timer.
6. If the credit or its answer is lost, the timer fires after 30 s and account 1 asks again. Account 2 finds `t7` among what it has applied, and only replies.

The test holds the end state: on two nodes, $91 and $10 after the example's extra $1 deposit, one `Response` delivered, and nothing more after the timer's deadline passes. On the simulator, the answer in step 4 is lost, and step 6 ends at $90 and $10 with the credit counted once.

Steps 2, 4 and 6 are the author's work, and the compiler asks for none of them. That's the largest limit on this page, and [the first of the known limits](#known-limits).

## `#[actor]`

```rust
#[actor(name = "account", handles(Deposit, Transfer, Credit, Response<Credit>, Timer<RetryCredit>))]
struct Account { /* ... */ }
```

- **`name`** is what addresses use, as `<name>/<key>`. It may hold `a-z`, `0-9`, `-` and `_`, up to 64 bytes. It must never change: the actors saved under an old name stay in the bucket, out of reach of the new code. Renaming the Rust struct is free, because the name is what counts.
- **`handles(...)`** lists each message, `Response<M>` and `Timer<P>` this actor accepts. Each needs an `impl Handler`. Rust can't find those blocks by itself, so you name each one twice.
- **`state_version`** is accepted, and nothing reads it. There is no version on any record (decision 7, option c), so raising it protects nothing. The rule that protects you is the [two-release rule](#the-rules-you-must-keep).
- A generic actor can't be declared. Declare one concrete wrapper type per instantiation, each with its own name.

What the compiler refuses, each with a message that says what to add:

| You wrote | Compiler says |
| --- | --- |
| A send of a message the actor's list lacks | `` `Account` does not accept `bank::Credit` `` |
| `ctx.request` with no `Response<M>` on your list | `` `Response<bank::Credit>` is not on the `handles(...)` list of `Account` `` |
| `ctx.set_timer` with no `Timer<P>` on your list | The same, for `Timer<P>` |
| An item on the list with no handler | `` `Account` has `bank::Credit` on its list and no handler for it `` |
| A handler that returns the wrong reply type | A type mismatch. It is correct, and long. |

Two things only `start` can see, because the compiler reads one list at a time: two actor types with one name (`StartError::TwoTypesOneName`) and two items on one list with one name (`StartError::TwoItemsOneName`).

Don't write `Accepts` by hand. It compiles, and fails at run time with no handler found.

## Handlers

A handler has two outcomes.

| The handler | What happens |
| --- | --- |
| Returns `Ok` | Its saved values, its timers and its messages take effect together, once saved. The caller gets the reply. |
| Returns `Err`, panics, or runs past its limit | All of it is undone, and its messages never leave. The caller hears the error text. This instance is dropped and the next message gets a new one from `activate`, so whatever the handler changed in `self` is gone too. |

- **Saving is your job.** Changing `self.state` and forgetting `ctx.kv().put` compiles and works until the actor moves. `self` is a cache of what you saved.
- **`activate`** builds an instance from saved state. It may read, and a write, a send or a request there is an error. It has 30 s. If it fails, callers hear never-ran (`LoadFailed`), and the next message tries again.
- **No handler waits for another actor.** It sends and returns. The answer arrives later as a message.
- **A handler that blocks holds a thread.** A node has 16 handler threads by default, and `.threads()` changes that.
- **Limits:** a handler's time limit is a constant on the message, `const LIMIT: Option<Duration>`, and the sender reads it. By default there is none. A timer's handler never has one.
- **Errors are strings**, because they cross the network. A handler that needs a typed failure returns it inside its reply type.
- **Logs overcount.** A handler can't tell that its run will be saved, so a log line in a handler can describe a run that rolled back. In the bank's run, 1,001 `EV transfer` lines covered 1,000 applied transfers (`bank-actor-report.md`, section 5). The saved rows are the truth.

## `Ctx`

`Ctx<Self>` is how a handler reaches the library. It names its actor, so the compiler can check what the handler asks for.

| Call | What it does |
| --- | --- |
| `ctx.kv().get(key)`, `.put(key, &value)`, `.delete(key)`, `.list(prefix)` | This actor's saved protobuf values, in the handler's transaction. `list` returns raw bytes. |
| `ctx.actor::<B>(key)` | The address of an actor of type `B`. |
| `ctx.address()` | This actor's address, such as `account/42`. Nothing turns that back into a key, so strip the prefix yourself. |
| `ctx.now()` | The wall clock, fixed when the handler started. Use this and never a real clock. |
| `ctx.dep::<T>()` | A value given to the builder with `.provide(value)`. This is how a handler reaches an outside client. It fails the handler if nothing of that type was provided. |
| `ctx.send(to, message)` | Deliver a message and drop its reply. |
| `ctx.request(to, label, message)` | Deliver a message and bring how it ended back as a `Response<M>`. |
| `ctx.set_timer(name, deadline, payload, retries)`, `ctx.cancel_timer(name)` | See [timers](#timers). |

`ctx.sql` isn't built. The design's SQL connection doesn't exist yet.

## Requests and `Response`

A **request** is `ctx.request(to, label, message)`. The **label** is your name for it, usually the ID of the work it belongs to. Its `Response<M>` comes back to the actor that asked, wherever that actor is by then, and carries the label and the result.

```rust
pub struct Response<M: Message> {
    pub label: String,
    pub result: Result<M::Reply, RequestError>,
}
```

| `result` | What it means |
| --- | --- |
| `Ok(reply)` | The handler ran, and its changes are saved. |
| `Err(RequestError::Handler(text))` | The handler failed, and its changes rolled back. |
| `Err(RequestError::NeverRan(text))` | No handler ran. The same request is safe to send again. |
| `Err(RequestError::Unknown(text))` | A handler may have run. |
| `Err(RequestError::BadReply(text))` | The handler ran and its changes stand. The reply didn't decode. |

**What a request promises.** It leaves only with its handler's saved changes, or not at all. While the sender's node lives, it ends one way, and one `Response` is sent saying which.

**What it doesn't promise.**

- **A crash of the sender's node forgets the request.** Everything between saving and the `Response` is in memory. The request may never have run, may be in flight, or may have run with its answer lost. In all three, no `Response` ever comes.
- **A `Response` can be lost with the sender alive.** Its 20 s budget can run out, it can end unknown, or its handler can fail. None of these is retried, and `system.request_counts().responses_lost` is the only trace.
- **It doesn't mean exactly once.** `Unknown` means a handler may have run, so sending again can repeat it.
- **Several `Response`s can carry one label,** because each repeat gets its own. Your handler must tolerate that.
- **A request with no timer can wait forever** if its `Response` is lost, and the compiler won't stop you.

So work that must finish needs three things you write yourself, as the example does: a **pending entry** saved with the change, a **timer** that sends again and reads that entry, and a **repeat check** on the receiver.

`ctx.send` has the same limits and no `Response`. A lost send leaves only a count, `sends_lost`.

## Timers

A timer asks for code to run at a future time. It survives the actor being unloaded, its node dying, and the whole cluster restarting.

```rust
ctx.set_timer(&msg.id, ctx.now() + Duration::from_secs(30), retry, 3)?;   // name, deadline, payload, retries
```

The due timer arrives as a message:

```rust
pub struct Timer<P: Payload> {
    pub name: String,        // what it was set under
    pub deadline_ms: u64,    // when it was due, a bare number, while ctx.now() is a Timestamp
    pub attempt: u32,        // how many times this timer has failed so far
    pub payload: P,
}
```

- **It joins the transaction.** A timer set or cancelled in a handler takes effect only if that handler's changes do.
- **A name replaces.** Setting a name again replaces that timer, and resets its retries to the number you pass.
- **Firing.** At or after the deadline, when no other handler is running. A due timer and a waiting message take turns. A firing whose handler succeeds removes the timer in the same save. A crash before that save fires it again, so a timer handler has to tolerate a repeat.
- **Failure.** A failed firing retries after a backoff of 2 s, doubling to 2 min, until its retries run out. Then the timer is **deleted and nothing records it**: no metric, and no log line. Work it was guarding stays pending until someone reconciles it.
- **How late.** An actor that is loaded fires within moments. An unloaded actor needs a node to find it: one elected node lists what is due every 60 s by default, so such a timer can be up to about a minute late, plus 10 s or more if its node has just died. `.timer_scan(...)` changes this.
- **Cost.** A timer earlier than any the actor holds stores an entry in the bucket, and that change waits for it. `docs/timers.md` has the measurements.
- **A timer's handler has no time limit.** A stuck one holds its actor forever.
- **A payload this release can't name** isn't a failure. The firing is set again 60 s later with its retries unspent, and `UnknownNames::timers` counts it. *(step 8)*

## `System`

`System` starts a node and calls actors from outside them. Clones share the node, and dropping the last one stops it.

### Starting a node

| Setting | Default | What it is |
| --- | --- | --- |
| `.node(u64)` | Required | This node's number, which the operator chooses and which stays with it across restarts. Each running node needs its own. |
| `.bucket(store)` | Required | The store: `Bucket::new(aws_config, name, endpoint)` for S3, or any other `ObjectStore`, an `Arc<dyn ObjectStore>` among them. |
| `.messaging(MessagingOptions::new(listener, tls))` | Required | The port other nodes reach this one on, and its certificates. There is no plain-text path. `Tls` holds PEM bytes for the authority, the certificate and the key, with the certificate's name set to `TLS_NAME`. |
| `.data_dir(path)` | Required | Each actor's local files. They are a cache: the bucket is what counts. |
| `.register::<A>()` | | An actor type this node runs. |
| `.provide(value)` | | A value handlers read with `ctx.dep::<T>()`. |
| `.idle_after(Duration)` | 5 minutes | How long an actor stays loaded with nothing to do. |
| `.max_loaded_actors(usize)` | 10,000 | Past this an idle actor is put out, and with none idle the message goes to a node with room. |
| `.mailbox_limit(usize)` | 1,000 | Messages waiting for one actor. Past this, a send ends as never-ran with `MailboxFull`. |
| `.timer_scan(TimerScan)` | Production's | How this node finds timers due on unloaded actors. |
| `.storage(Storage)` | Production's | An actor's database limit, 256 MiB, and how often it uploads a snapshot. |
| `.threads(Threads)` | Production's | `handlers` is the one you usually change. |

`start()` is synchronous, and blocks on the bucket: it raises a counter there that gives this run its **boot number**. A bucket out of reach gives `StartError::NoBootNumber`, after about 12 s. A setting a node can't run with gives `StartError::BadSetting`, and spends no number.

### `ready()`

`start` returns before the node holds its **lease**, the record in the bucket that says it is alive, which it renews and which lasts 10 s. Wait for that:

```rust
system.ready().await?;   // Err(Stopped) if the node stopped first
```

`ready` means this node holds its lease and takes messages. It says nothing about any other node, so a call to an actor on another node can still end as never-ran while that node starts. It has no time limit, so wrap it in your own if a start that hangs must not hang you.

### Calling an actor

```rust
let reply = system.actor::<Account>("1").send(Deposit { amount: 1 }).retrying().timeout(Duration::from_secs(1)).await?;
```

Nothing leaves until the future is first polled. Once it has left, dropping the future drops the reply, and the message still runs. A reference from `ctx.actor` can't make this call: a handler uses `ctx.send` or `ctx.request`.

| Added | What it does |
| --- | --- |
| Nothing | One attempt. A wait has no limit of its own, though a node that goes quiet is noticed after about 20 s. |
| `.retrying()` | Keeps trying through never-ran reasons that can clear up, for the node's budget of 20 s. A call can't choose its own budget. |
| `.timeout(d)` | Stops waiting after `d`. The message may still run. |

How a call ends tells you whether you may send it again.

| `CallError` | What it means | May you send it again? |
| --- | --- | --- |
| `NeverRan(reason)` | No handler ran. | Yes, always. |
| `Handler(text)` | The handler failed, and the actor is as it was. | Yes, if the failure might clear. |
| `Unknown(text)` | A handler may have run. | Only if the handler recognises a repeat. |
| `TimedOut` | You stopped waiting, and a handler may still run. | Only if the handler recognises a repeat. |
| `BadReply(text)` | The handler ran and its changes stand. | No: it worked. |
| `NotRegistered(type)` | This node didn't register that actor type, so nothing retries. | Not from this node. |

`NeverRan` holds one of `Refused(reason)`, `NoConnection`, `BudgetUsed`, `TooLarge` or `TooManyWaiting`. *(step 8)* Two reasons concern a rolling deploy. `Refused(WrongRelease)` means a node holds the actor and lacks this message, and the sender waits if it has a budget. `Refused(CannotRun)` means a node isn't the owner and won't become it, and the sender goes to another node. Both are refused before any claim or handler, which is what makes a retry safe.

A dead node's actors can't be reached until its lease runs out. In the bank's SIGKILL runs a dead node's first account was served again 9.5 to 11.0 s after the kill, at `750dab2`, in `bank-actor-report.md` section 4. Healthy actors keep working in that time, but only if your client's workers don't all sit waiting on the dead ones, so use a `.timeout` and take other work.

### `stopped()`

A node stops by itself when it loses its lease. It logs why, closes its port and ends its calls. It won't run again.

```rust
let stopped = system.stopped().await;   // waits until the node stops by itself, or answers at once if it has
eprintln!("{stopped}");                 // node 7 boot 3 stopped: could not establish the node lease
std::process::exit(3);
```

**You need a supervisor.** A stopped node that exits has done its part, and something else must start it again. A stopped process that doesn't exit stays alive and idle. Waiting on `stopped` is the only way to hear this.

| Reason | What it means |
| --- | --- |
| `could not establish the node lease` | Usually another process with this node number took over. A number whose boot number keeps climbing is what that looks like. |
| `lease expired` | The node couldn't renew in time. |
| `the lease record names another node` | The bucket holds a lease that isn't this node's. |
| `S3 startup conditional-write probe failed` | This boot number has run before, usually because its counter was deleted. |
| `expected ident at line 1 column 2` | The lease in the bucket didn't parse. This is all the reason says. |

Two more are in `crates/ownership/src/lease.rs`, and no run in the reports shows them: `lease response arrived after expiry` and `lease revision exhausted`.

### `shutdown()`

`system.shutdown()` starts a planned handoff of every actor on this node and returns at once. Nothing tells you when it has finished, and `stopped` never answers for it. A `Response` leaving a node that is shutting down can be lost if no other node has claimed its actor yet, so a request with no timer can stay unanswered.

### What you can read

`system.boot()` is this run's boot number. `system.request_counts()` counts `Response`s sent, delivered and lost, and lost plain sends. `system.unknown_names()` counts frames this node had no handler for.

## `TestCluster`

`TestCluster`, in `temperd-testing`, runs several nodes in one test, on a simulated bucket and a simulated clock, with the same actor code as production. One seed gives one run.

```rust
let mut c = TestCluster::builder().nodes(2).seed(seed).register::<Account>().start().unwrap();
let (one, two) = (c.actor::<Account>("1"), c.actor::<Account>("2"));
c.call(1, &one, Deposit { amount: 100 }).unwrap();
c.call(2, &two, Deposit { amount: 0 }).unwrap();
let t7 = Transfer { id: "t7".into(), to: "2".into(), amount: 10 };
c.send(2, &one, &t7, Waits::default()).unwrap();

c.settle_holding(|c, s| answers(c, s, 1));        // run until only answers to node 1 are left, and hold those
assert_eq!(saved(&c, "2").balance, 10);           // the credit is saved
c.apply(Step::NetBreak(1, 2));                    // the connection breaks, so the answer is lost
c.settle();
assert!(saved(&c, "1").pending.contains_key("t7"));
c.pass(Duration::from_secs(150));                 // simulated time: the timer fires and asks again
assert_eq!(saved(&c, "1").pending.len(), 0);
assert_eq!(saved(&c, "2").balance, 10);           // the repeat credited nothing
```

`saved` here is a line around `c.saved::<AccountState>("account/1", "state")`, which reads what a restore would find. This is `crates/testing/tests/design_example.rs`.

| Call | What it does |
| --- | --- |
| `c.call(node, &to, message)` | Send through a node and run the cluster until the call ends. It is synchronous, unlike `System`. |
| `c.send(node, &to, &message, waits)`, then `c.wait_for(&pending)` | Send and come back later. `Waits { retrying, timeout }` says the same as `.retrying()` and `.timeout()` on a real call. |
| `c.settle()`, `c.settle_holding(hold)` | Run until nothing is left to do, or nothing but what `hold` holds back. `schedule::answers`, `carries`, `uploads` and `checks_ownership` name the usual moments. |
| `c.pass(duration)` | Move simulated time. |
| `c.crash(node)`, `c.boot(node)`, `c.shutdown(node)` | A node's life. A crash keeps its disk and loses its memory. |
| `c.apply(step)` | One simulator step, such as `Step::NetBreak(a, b)`. |
| `c.saved::<T>(address, key)` | What a restore of that actor would find. |
| `c.request_counts()`, `c.unknown_names()`, `c.responses()`, `c.requests_ended()` | What happened. |
| `.provide(fake)` on the builder | How a handler gets a fake client through `ctx.dep`. |
| `.release(n, builder)`, `c.use_release(node, n)` | Two releases side by side. *(step 8)* |

- **A plain `cargo test` works.** Clusters in one process take turns on a lock. A second cluster on one thread gets a clear error, and a panic doesn't block the others. Your other tests in that binary share the simulated disk, because SQLite's disk layer is process-wide.
- **Keep it reproducible.** A handler must reach the world only through `ctx`. A real clock or a prost `map` makes a run irreproducible, and nothing in the cluster can see that. Run the determinism linter on your own crate.
- **Nothing outside the simulator runs under it.** Awaiting a real client with no runtime panics, and you see a handler failure with a hint. A handler that spins up its own runtime appears to work, and its run no longer reproduces, with no warning. Give handlers a fake.

## The rules you must keep

The compiler checks none of these.

1. **The two-release rule. A deploy that adds a field to a saved value or a timer payload rolls out in two releases: the first reads the field, the second writes it. Finish the first on every node before starting the second.** Break it and an old node erases the field silently: it loads the value, `prost` drops the field it doesn't know, and it saves the value without it. There is no error, no refusal, no metric and no log line, and the first sign can be a wrong balance weeks later. `buf breaking` doesn't catch it, since adding a field is a compatible change. There is no version on any record to stop this. A rollback past the first release breaks it too. `docs/rolling-deploys.md` has the whole of this.
2. **Never reuse a protobuf field number.** `buf breaking` does catch this one.
3. **Never change an actor's `name`.**
4. **Save before you return.** A change only in `self` is lost when the actor moves.
5. **Work that must finish gets a pending entry, a timer and a repeat check.** See [requests](#requests-and-response).
6. **Send again only after `NeverRan`,** unless the handler recognises a repeat. The example's `Credit` does and its `Transfer` doesn't, so sending `Transfer` again after `Unknown` debits twice. `a_repeated_transfer_debits_twice_on_the_designs_example` shows this.
7. **Tolerate repeats.** A timer can fire twice and a `Response` can come twice under one label.
8. **Use `btree_map` for protobuf maps, not `map`.** `map` encodes a `HashMap` in random order, so the same run leaves different bytes on disk.
9. **Reach the world only through `ctx`.** Use `ctx.now()` for time and `ctx.dep` for clients.
10. **Give each running node its own number.** Two processes with one number stay safe and don't run properly: each start stops the other. A supervisor makes them take turns, every few seconds.
11. **Exit on `stopped()`, under a supervisor.**
12. **Don't send or request from `activate`.** It's an error, and nothing leaves.

## Known limits

These come from what was measured or read in the step reports, each named. Numbers carry the commit they were measured at.

### What the library leaves to you

| Limit | What it means for you | Source |
| --- | --- | --- |
| **No durable request.** | You write the pending entry, the timer and the repeat check by hand. In the bank, removing the timer compiled and lost 1,207 of the money in flight, and removing the repeat check compiled and created 2,385 (`750dab2`). The bank's handlers came to about as many lines on `#[actor]` as without it, because all three stayed. | `bank-actor-report.md` §3; `step4-report.md` §5 |
| **A crash forgets requests.** | No `Response` comes, and your timer finishes the work. A timer's re-send costs more than a re-delivered answer would: 12 such re-sends against 6 on seed 4, one run each. | `step4-report.md` §5; `bank-actor-report.md` §2 |
| **A stopped node needs a supervisor.** | The library tells you and exits nothing. Nothing here tested a real supervisor. | `stop-ready-report.md` |
| **Timers that run out of retries vanish.** | No metric or log line. Work stays pending. | `step5-report.md` §5 |
| **A timer's handler has no time limit.** | A stuck one holds its actor. | Plan, risks |
| **A saved copy is your job, and the whole value is rewritten.** | Saving one `AccountState` rewrites every row on each change. It was small at 100 accounts. Bytes weren't measured. `applied` only grows. | `bank-actor-report.md` §3 |
| **Handler errors are text.** | Return a typed failure inside the reply. | Plan, risks |
| **`.proto` generation hasn't run.** | The tests use hand-written derives, because no machine here has `protoc`. | `bank-actor-report.md` §5 |

### What isn't built

| Missing | What you do now | Source |
| --- | --- | --- |
| `ctx.sql` | Use `ctx.kv()`. | `step5-report.md` §3 |
| A client outside a node | Calls run inside a node. The bank's stopgap is an unauthenticated text port on loopback. | `step9-report.md` §6 |
| A signal that a planned shutdown has finished | Nothing tells you. | `stop-ready-report.md` |
| A version on the ownership record | Keep the two-release rule. | Decision 7(c) |
| A way to choose a call's budget | `.retrying()` is fixed at 20 s. | `bank-actor-report.md` §5 |

### What can surprise you

| Limit | Detail | Source |
| --- | --- | --- |
| **Size.** | A message holds 4 MiB. A reply stops 4 KiB short of that so its `Response` fits. A label longer than that loses the reply, and its `Response` says so. An address holds 256 bytes. An oversized request fails where the handler makes it. | `step5-report.md` §1 and §4 |
| **`ready` is only this node.** | A call to another node can still end as never-ran. | `stop-ready-report.md` |
| **A new actor type during a deploy.** *(step 8)* | Its timers can run late, and an old node holding an actor keeps setting a timer it can't name for as long as that node stays up. | `docs/rolling-deploys.md` |
| **A vague stop reason.** | An unreadable lease reports only `expected ident at line 1 column 2`. | `stop-ready-report.md` |
| **A misleading stop reason.** | `S3 startup conditional-write probe failed` can mean a deleted counter. | `step9-report.md` §5 |
| **Probes accumulate.** | Each start leaves one object at `probes/<node>/<boot>`, and nothing cleans them. | `step9-report.md` §5 |
| **A blocked handler.** | A handler stuck in sync code at a stop runs on until the process exits. It can't commit, and anything it does outside the actor still happens. Behind a storage failure it also keeps every node from that actor until it ends. | `step9-report.md` §7; `docs/execution.md` |
| **Mailboxes count messages, not bytes.** | 64 messages of just under 4 MiB took a node from 35.3 MiB to 565.9 MiB resident. | `docs/messaging.md` |
| **One shared data directory.** | Two processes on one directory passed, and nobody has shown why that is safe at file level. Don't rely on it. | `step9-report.md` §4 |

### Open bugs

These are known, and owned by other work.

| Bug | Effect |
| --- | --- |
| A 409 on a handoff counts as a conflict. `crates/ownership/src/actor.rs`. | The holder keeps the actor, and the next owner waits out the lease. Measured at 8,201 ms through LocalStack, with the 409 injected and a test's short lease. `a_409_on_a_handoff_is_reported` shows it. AWS documents this 409 for concurrent conditional writes, and whether real S3 sends one here is unknown. |
| A connection is kept per node number and isn't replaced when a lease names a new address. `crates/messaging/src/core.rs:711`. | `System` closes a stopped node so that peers see the break. A process outside `System` would still cut peers off from its replacement. |
| A `Response` from a node shutting down is tried only on that node. `crates/messaging/src/core.rs:1002`. | It is lost after 20 s unless another node claims the actor first. Measured at 19.1 s, with the actor's timer then finishing the transfer. |
| A node's core thread can starve its timers under a steady stream of messages, so a live node can lose its lease. | Measured on the lease-loss test, in `retest-report.md`. A fix is in this tree and not finished. |

### What hasn't been run

- **Real S3.** Everything here ran on a loopback bucket, the simulator, or LocalStack, which imitates S3. Real latency, real failures and real conditional-write behaviour are untested. Nobody has real credentials yet.
- **Real machines.** Everything in these reports ran on one machine. A run across three machines is in progress elsewhere, and its results aren't here.
- **Step 8's results and the final soak** aren't in.
- **Faults beyond a process kill on `System`.** No network partition, no slow or failing S3, no lost disk.
