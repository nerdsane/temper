//! End-to-end integration tests for direct single-file upload credentials (`POST /$value` + `Bearer tup1.<...>`)
//! and upload CORS (`OPTIONS /$value` + `--allow-origin` + `?origin_grant=tog1.<...>`) (S-READ-08, S-DOOR-06).

use core::cell::RefCell;
use core::future::Future;
use std::collections::BTreeMap;

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::http::framed_for;
use temper_api::json::parse;
use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{Admitting, Api, ApiAnswer, ApiRequest, AskedFor, BrowserOrigin, NodeHeard, UploadRead};
use temper_ir::hash::sha256;
use temper_ir::json::{BASE64_URL, Json, base64_in, base64_of, bytes_of_base64};
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, BundleLimit};
use temper_ir::limits::Bytes;
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Type, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::commit::Serving;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, Grant};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::{
    CLUSTER_LOG, IssuerAudience, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, app_in, field,
    tenant_in, tenant_value,
};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::seal::{KeyMaterial, Nonce, NonceBytes};
use temper_kernel::served::{FindsTables, HeldBundle};
use temper_kernel::start::BundleUnreadable;
use temper_kernel::status::NodeReport;
use temper_kernel::{ActorMachine, InFiles, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizers;
use temper_step::TransitionTable;

const BUNDLE: &str = "00000000000000000000000000000000000000000000000000000000000000aa";
const ROOT_KEY: [u8; 32] = [0x42; 32];
const OTHER_ROOT_KEY: [u8; 32] = [0x99; 32];
const ISSUER_NAME: &str = "https://idp.example";
const AUDIENCE: &str = "temper-v2-test";
const DOC_BUDGET: u64 = 65_536;

fn name(text: &str) -> Name {
    Name::parse(text).unwrap_or_else(|why| panic!("bad name {text}: {why:?}"))
}

fn app_hex_of(app: AppId) -> String {
    format!("{:032x}", app.bits())
}

fn tenant_hex_of(tenant: TenantId) -> String {
    format!("{:032x}", tenant.bits())
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn b64url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let shift = 3usize.saturating_sub(chunk.len()).saturating_mul(8);
        let bits = chunk.iter().fold(0u32, |acc, byte| (acc << 8) | u32::from(*byte)) << shift;
        for at in 0..=chunk.len() {
            let down = 18usize.saturating_sub(at.saturating_mul(6));
            let idx = usize::try_from((bits >> down) & 63).unwrap_or(0);
            out.push(char::from(TABLE[idx]));
        }
    }
    out
}

struct TestIssuer {
    kid: String,
    signing: SigningKey,
}

impl TestIssuer {
    fn new(secret_byte: u8) -> Self {
        let signing = SigningKey::from_slice(&[secret_byte; 32]).expect("valid P-256 scalar");
        Self {
            kid: String::from("k1"),
            signing,
        }
    }

    fn keys_value(&self) -> Value {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        let mut rec = BTreeMap::new();
        rec.insert(name("kid"), Value::Text(self.kid.clone().into()));
        rec.insert(name("crv"), Value::Text(String::from("P-256").into()));
        rec.insert(name("x"), Value::Text(hex_of(x).into()));
        rec.insert(name("y"), Value::Text(hex_of(y).into()));
        Value::List(vec![Value::Record(rec.into())])
    }

    fn sign_person(&self, sub: &str, exp_secs: u64) -> String {
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, self.kid);
        let payload = format!(r#"{{"iss":"{ISSUER_NAME}","aud":"{AUDIENCE}","sub":"{sub}","exp":{exp_secs}}}"#);
        let signing_input = format!("{}.{}", b64url(header.as_bytes()), b64url(payload.as_bytes()));
        let sig: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", b64url(sig.to_bytes().as_slice()))
    }
}

fn to_status(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }
}

fn field_plain(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

/// App with:
/// - `Doc` (open to any Person): `Attach` (non-imported upload, optional `note` input),
///   `AttachAlt` (imported upload, requires explicit action), `Rename` (regular move).
/// - `Note` (restricted to `editor` role): `UploadNote` (non-imported upload).
fn upload_test_app() -> App {
    let doc = name("Doc");
    let note = name("Note");
    let photo = name("Photo");
    let editor = name("editor");
    let status_ty = Type::Sum([(name("Ready"), None)].into());

    let doc_record = Record {
        name: doc.clone(),
        status: name("status"),
        fields: vec![
            field_plain("status", status_ty.clone()),
            field_plain("file", Type::Blob),
            field_plain("note", Type::Text),
        ],
        alternate_ids: Vec::new(),
        parent: None,
        superstates: Vec::new(),
        status_sentences: BTreeMap::new().into(),
    };

    let note_record = Record {
        name: note.clone(),
        status: name("status"),
        fields: vec![
            field_plain("status", status_ty.clone()),
            field_plain("file", Type::Blob),
        ],
        alternate_ids: Vec::new(),
        parent: None,
        superstates: Vec::new(),
        status_sentences: BTreeMap::new().into(),
    };

    let photo_record = Record {
        name: photo.clone(),
        status: name("status"),
        fields: vec![
            field_plain("status", status_ty),
            field_plain("file", Type::Blob),
            field_plain("note", Type::Text),
        ],
        alternate_ids: Vec::new(),
        parent: None,
        superstates: Vec::new(),
        status_sentences: BTreeMap::new().into(),
    };

    let attach = Action {
        name: name("Attach"),
        record: doc.clone(),
        sources: Sources::Absent,
        input: InputSchema {
            keys: vec![InputKey {
                name: name("file"),
                ty: Type::Blob,
                source: InputSource::Server(ServerSource::StoredBytes),
            }],
        },
        guard: Vec::new(),
        effects: vec![
            to_status("Ready"),
            Effect::Set {
                on: Target::This,
                field: name("file"),
                value: Expr::Input(name("file")),
            },
        ],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };

    let attach_alt = Action {
        name: name("AttachAlt"),
        record: doc.clone(),
        sources: Sources::Imported,
        input: InputSchema {
            keys: vec![
                InputKey {
                    name: name("file"),
                    ty: Type::Blob,
                    source: InputSource::Server(ServerSource::StoredBytes),
                },
                InputKey {
                    name: name("note"),
                    ty: Type::Text,
                    source: InputSource::Caller,
                },
            ],
        },
        guard: Vec::new(),
        effects: vec![
            to_status("Ready"),
            Effect::Set {
                on: Target::This,
                field: name("file"),
                value: Expr::Input(name("file")),
            },
            Effect::Set {
                on: Target::This,
                field: name("note"),
                value: Expr::Input(name("note")),
            },
        ],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };

    let rename = Action {
        name: name("Rename"),
        record: doc.clone(),
        sources: Sources::Statuses(vec![name("Ready")]),
        input: InputSchema {
            keys: vec![InputKey {
                name: name("note"),
                ty: Type::Text,
                source: InputSource::Caller,
            }],
        },
        guard: Vec::new(),
        effects: vec![Effect::Set {
            on: Target::This,
            field: name("note"),
            value: Expr::Input(name("note")),
        }],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };

    let upload_note = Action {
        name: name("UploadNote"),
        record: note.clone(),
        sources: Sources::Absent,
        input: InputSchema {
            keys: vec![InputKey {
                name: name("file"),
                ty: Type::Blob,
                source: InputSource::Server(ServerSource::StoredBytes),
            }],
        },
        guard: Vec::new(),
        effects: vec![
            to_status("Ready"),
            Effect::Set {
                on: Target::This,
                field: name("file"),
                value: Expr::Input(name("file")),
            },
        ],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };

    let upload_photo = Action {
        name: name("UploadPhoto"),
        record: photo.clone(),
        sources: Sources::Absent,
        input: InputSchema {
            keys: vec![
                InputKey {
                    name: name("file"),
                    ty: Type::Blob,
                    source: InputSource::Server(ServerSource::StoredBytes),
                },
                InputKey {
                    name: name("note"),
                    ty: Type::Text,
                    source: InputSource::Caller,
                },
            ],
        },
        guard: Vec::new(),
        effects: vec![
            to_status("Ready"),
            Effect::Set {
                on: Target::This,
                field: name("file"),
                value: Expr::Input(name("file")),
            },
            Effect::Set {
                on: Target::This,
                field: name("note"),
                value: Expr::Input(name("note")),
            },
        ],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };

    let statements = vec![
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Moves {
                record: RecordRef(doc.clone()),
                actions: vec![
                    ActionRef(name("Attach")),
                    ActionRef(name("AttachAlt")),
                    ActionRef(name("Rename")),
                ],
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(doc.clone()),
                fields: ReadFields::All,
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Moves {
                record: RecordRef(photo.clone()),
                actions: vec![ActionRef(name("UploadPhoto"))],
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(photo),
                fields: ReadFields::All,
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Role(RoleRef(editor.clone())),
            what: What::Moves {
                record: RecordRef(note.clone()),
                actions: vec![ActionRef(name("UploadNote"))],
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Role(RoleRef(editor.clone())),
            what: What::Reads {
                record: RecordRef(note),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];

    App {
        records: vec![doc_record, note_record, photo_record],
        actions: vec![attach, attach_alt, rename, upload_note, upload_photo],
        rules: Vec::new(),
        timers: Vec::new(),
        integrations: Vec::new(),
        imports: Vec::new(),
        policy: Policy {
            groups: Vec::new(),
            roles: vec![editor],
            statements,
        },
        module_contracts: Vec::new(),
        converters: Vec::new(),
        limits: vec![BundleLimit::BlobSize {
            record: doc,
            field: name("file"),
            size: Bytes(DOC_BUDGET),
        }],
    }
}

#[derive(Clone, Default)]
struct Seam {
    now_ms: u64,
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    running: Option<RunningScope>,
    pointer: Option<Vec<u8>>,
}

impl OnNode for Seam {
    fn running(&self) -> Option<&RunningScope> {
        self.running.as_ref()
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        if row == NodeRow::Pointer {
            return self.pointer.clone();
        }
        None
    }
    fn tell_node(&mut self, _row: NodeRow, _value: &[u8]) {}
}

impl Txn for Seam {
    fn in_files(&self) -> Result<InFiles, MachineError> {
        Ok(InFiles::AT_ONCE)
    }
    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        Ok(self
            .rows
            .iter()
            .filter(|(k, _)| k.starts_with(prefix) && k.as_slice() >= start)
            .take(most)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(
        &mut self,
        _timer: &str,
        _deadline_ms: u64,
        _payload: &[u8],
        _retries: u32,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _timer: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

struct TestTables {
    held: HeldBundle,
    grants: RefCell<AdoptedGrants>,
}

impl TestTables {
    fn new(app: App) -> Self {
        let serving = Serving {
            bundle: BUNDLE.to_owned(),
            control_position: 1,
        };
        Self {
            held: HeldBundle::of(app, serving).deciding_by_its_grants(),
            grants: RefCell::new(AdoptedGrants {
                position: 1,
                grants: Vec::new(),
            }),
        }
    }

    fn set_grants(&self, grants: Vec<Grant>) {
        let mut guard = self.grants.borrow_mut();
        guard.position = guard.position.saturating_add(1);
        guard.grants = grants;
    }
}

impl FindsTables for TestTables {
    fn held(&self, _app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        Some(&self.held)
    }
    fn follows(&self, _app: &ScopeHandle<AppScope>) -> bool {
        false
    }
    fn table_of(
        &self,
        _app: &ScopeHandle<AppScope>,
        _bundle: &str,
    ) -> Option<Result<TransitionTable, BundleUnreadable>> {
        None
    }
    fn grants_of(&self, _app: &ScopeHandle<AppScope>, _wants: bool) -> Option<Option<AdoptedGrants>> {
        Some(Some(self.grants.borrow().clone()))
    }
}

struct LiveActor {
    machine: PlatformMachine,
    seam: Seam,
}

struct TestWorld {
    now_ms: RefCell<u64>,
    stream_delay_ms: RefCell<u64>,
    nonce_seq: RefCell<u64>,
    tables: TestTables,
    pointer_bytes: Vec<u8>,
    actors: RefCell<BTreeMap<String, LiveActor>>,
    files: RefCell<BTreeMap<String, Vec<u8>>>,
    tenant_id: TenantId,
    tenant_log: String,
    app_id: AppId,
    other_app_id: AppId,
    issuer: TestIssuer,
    platform: Principal,
}

impl TestWorld {
    fn new() -> Self {
        let app = upload_test_app();
        let tables = TestTables::new(app);
        let pointer_bytes = ControlReply::Pointer {
            bundle: BUNDLE.to_owned(),
            position: 1,
        }
        .to_bytes()
        .expect("pointer encodes");
        let issuer = TestIssuer::new(7);
        let platform = Principal::verified(CallerKind::Platform, OpaqueId::new(String::from("platform")), None);

        let mut world = Self {
            now_ms: RefCell::new(100_000),
            stream_delay_ms: RefCell::new(0),
            nonce_seq: RefCell::new(1),
            tables,
            pointer_bytes,
            actors: RefCell::new(BTreeMap::new()),
            files: RefCell::new(BTreeMap::new()),
            tenant_id: TenantId::new(1),
            tenant_log: String::new(),
            app_id: AppId::new(1),
            other_app_id: AppId::new(2),
            issuer,
            platform,
        };

        // 1. Create tenant on CLUSTER_LOG.
        let reply = world.platform_call(CLUSTER_LOG, 1, PlatformAction::CreateTenant, Vec::new());
        let PlatformReply::Applied { made, .. } = reply else {
            panic!("CreateTenant failed: {reply:?}");
        };
        let Some(tid_val) = made.get(&name(field::TENANT)) else {
            panic!("no tenant in made: {made:?}");
        };
        let Some(Value::Text(tlog_text)) = made.get(&name(field::LOG)) else {
            panic!("no log in made: {made:?}");
        };
        world.tenant_id = tenant_in(tid_val).expect("valid tenant id");
        world.tenant_log = tlog_text.as_str().to_owned();

        // 2. Claim (issuer, audience) on CLUSTER_LOG.
        let reply = world.platform_call(
            CLUSTER_LOG,
            2,
            PlatformAction::ClaimPair,
            vec![
                (field::ISSUER.to_owned(), Value::Text(ISSUER_NAME.to_owned().into())),
                (field::AUDIENCE.to_owned(), Value::Text(AUDIENCE.to_owned().into())),
                (field::TENANT.to_owned(), tenant_value(world.tenant_id)),
            ],
        );
        let PlatformReply::Applied {
            position: claim_pos, ..
        } = reply
        else {
            panic!("ClaimPair failed: {reply:?}");
        };

        // 3. Bind issuer on tenant log.
        let reply = world.platform_call(
            &world.tenant_log.clone(),
            3,
            PlatformAction::BindIssuer,
            vec![
                (field::ISSUER.to_owned(), Value::Text(ISSUER_NAME.to_owned().into())),
                (field::AUDIENCE.to_owned(), Value::Text(AUDIENCE.to_owned().into())),
                (field::KEYS.to_owned(), world.issuer.keys_value()),
                (
                    field::CLAIM_POSITION.to_owned(),
                    Value::Int(Int::from_i128(i128::from(claim_pos))),
                ),
                (field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)),
                (field::MANAGES_APPS.to_owned(), Value::Bool(true)),
            ],
        );
        assert!(matches!(reply, PlatformReply::Applied { .. }), "BindIssuer: {reply:?}");

        // 4. Create two apps on tenant log (so we can test cross-app refusal).
        let alice = Principal::verified(CallerKind::Person, OpaqueId::new(String::from("alice-maker")), None);
        let under = Some(IssuerAudience {
            issuer: ISSUER_NAME.to_owned(),
            audience: AUDIENCE.to_owned(),
        });
        let reply = world.platform_call_as(
            &world.tenant_log.clone(),
            4,
            PlatformAction::CreateApp,
            vec![(
                field::READABLE_NAME.to_owned(),
                Value::Text(String::from("docs").into()),
            )],
            alice.clone(),
            under.clone(),
        );
        let PlatformReply::Applied { made, .. } = reply else {
            panic!("CreateApp 1 failed: {reply:?}");
        };
        let Some(app_val) = made.get(&name(field::APP)) else {
            panic!("no app id in made: {made:?}");
        };
        world.app_id = app_in(app_val).expect("valid app id");

        let reply = world.platform_call_as(
            &world.tenant_log.clone(),
            5,
            PlatformAction::CreateApp,
            vec![(
                field::READABLE_NAME.to_owned(),
                Value::Text(String::from("other").into()),
            )],
            alice,
            under,
        );
        let PlatformReply::Applied { made, .. } = reply else {
            panic!("CreateApp 2 failed: {reply:?}");
        };
        let Some(other_val) = made.get(&name(field::APP)) else {
            panic!("no other app id in made: {made:?}");
        };
        world.other_app_id = app_in(other_val).expect("valid other app id");

        world
    }

    fn platform_call(&self, log: &str, key: u64, action: PlatformAction, input: Vec<(String, Value)>) -> PlatformReply {
        self.platform_call_as(log, key, action, input, self.platform.clone(), None)
    }

    fn platform_call_as(
        &self,
        log: &str,
        key: u64,
        action: PlatformAction,
        input: Vec<(String, Value)>,
        principal: Principal,
        verified_under: Option<IssuerAudience>,
    ) -> PlatformReply {
        let req = PlatformRequest {
            key,
            action,
            input,
            principal,
            verified_under,
        };
        let bytes = req.to_bytes().expect("platform request encodes");
        let reply = self.dispatch_actor(log, &bytes);
        PlatformReply::from_bytes(&reply).expect("platform reply decodes")
    }

    fn dispatch_actor(&self, actor: &str, body: &[u8]) -> Vec<u8> {
        if actor.ends_with(CONTROL_ACTOR) {
            return self.pointer_bytes.clone();
        }
        let now_ms = *self.now_ms.borrow();
        let mut actors = self.actors.borrow_mut();
        let entry = actors.entry(actor.to_owned()).or_insert_with(|| {
            let parsed = mint_running(actor);
            let running = parsed.clone().ok();
            let mut machine = PlatformMachine::default();
            machine.runs_in(parsed).expect("runs_in");
            if let Some(RunningScope::Actor(scope)) = &running {
                machine.serves(&self.tables, scope);
                if let Some(ref r) = running {
                    machine.answers_through(&CedarAuthorizers, r);
                }
            }
            let mut seam = Seam {
                now_ms,
                rows: BTreeMap::new(),
                running: running.clone(),
                pointer: Some(self.pointer_bytes.clone()),
            };
            machine.start(&mut seam).expect("start");
            machine.recovered(running.as_ref(), &mut seam).expect("recovered");
            LiveActor { machine, seam }
        });
        entry.seam.now_ms = now_ms;
        // Refresh adopted grants on record actors before every call (mirrors live grant adoption).
        entry.machine.hears_its_grants(&self.tables, &mut entry.seam);
        entry
            .machine
            .handle(body, &mut entry.seam)
            .unwrap_or_else(|e| panic!("actor {actor} handle (len {}): {e:?}", body.len()))
    }

    fn make_api(&self, origins: &[&str]) -> Api {
        let mut api = Api::new(KeyMaterial::from_bytes(ROOT_KEY)).with_allowed_origins(
            origins
                .iter()
                .map(|o| BrowserOrigin::parse(o).expect("valid test origin"))
                .collect(),
        );
        api.hold(BUNDLE, upload_test_app(), None, BTreeMap::new());
        api
    }

    fn call(&self, api: &Api, req: ApiRequest) -> ApiAnswer {
        temper_io::listen::on_this_thread(shell::answer(api, self, &req))
    }

    fn jws_for(&self, sub: &str) -> String {
        let exp = (*self.now_ms.borrow())
            .checked_div(1_000)
            .unwrap_or(0)
            .saturating_add(3_600);
        format!("Bearer {}", self.issuer.sign_person(sub, exp))
    }

    fn advance_ms(&self, delta: u64) {
        let mut now = self.now_ms.borrow_mut();
        *now = now.saturating_add(delta);
    }

    fn revoke_user(&self, user_id: &str) {
        let reply = self.platform_call(
            &self.tenant_log.clone(),
            900,
            PlatformAction::RevokeIdentity,
            vec![(field::USER.to_owned(), Value::User(OpaqueId::new(user_id.to_owned())))],
        );
        assert!(
            matches!(reply, PlatformReply::Applied { .. }),
            "RevokeIdentity: {reply:?}"
        );
    }

    fn discover_user_id(&self, auth_header: &str) -> OpaqueId {
        use temper_kernel::caller::{Arrival, Authenticator, Verification, Verifying};
        let authenticator = Authenticator::new(KeyMaterial::from_bytes(ROOT_KEY));
        let arrival = Arrival {
            headers: vec![(String::from("authorization"), auth_header.to_owned())],
            named_tenants: Vec::new(),
            route_owner: None,
            app: Some(self.app_id),
            from_node: None,
        };
        let mut step = authenticator.begin(&arrival, *self.now_ms.borrow());
        loop {
            match step {
                Verifying::Ask(ask) => {
                    let reply = self.dispatch_actor(&ask.log, &ask.body);
                    step = authenticator.heard(ask, Some(reply.as_slice()));
                }
                Verifying::Done(Verification::Verified(caller)) => return caller.principal.id().clone(),
                other => panic!("unexpected verification outcome: {other:?}"),
            }
        }
    }
}

impl ShellsNode for TestWorld {
    fn now_ms(&self) -> u64 {
        *self.now_ms.borrow()
    }
    fn nonce(&self) -> Nonce {
        let mut seq = self.nonce_seq.borrow_mut();
        let current = *seq;
        *seq = seq.saturating_add(1);
        let mut bytes = NonceBytes::default();
        let le = current.to_le_bytes();
        bytes[..8].copy_from_slice(&le);
        Nonce(bytes)
    }
    fn wait_ms(&self, _ms: u64) -> impl Future<Output = ()> {
        core::future::ready(())
    }
    fn ask(&self, actor: &str, body: &[u8], _asked_for: AskedFor) -> impl Future<Output = AskEnded> {
        let reply = self.dispatch_actor(actor, body);
        core::future::ready(AskEnded::Replied(reply))
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        let reply = self.dispatch_actor(log, body);
        core::future::ready(AskEnded::Replied(reply))
    }
    fn keeps_a_vault(&self) -> bool {
        false
    }
    fn carry_out(&self, _change: Journaled, _value: &[u8]) -> impl Future<Output = bool> {
        core::future::ready(true)
    }
    fn read_upload(&self, limit: Bytes, body: &[u8]) -> impl Future<Output = UploadRead> {
        let delay = *self.stream_delay_ms.borrow();
        if delay > 0 {
            self.advance_ms(delay);
        }
        let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
        if size > limit.0 {
            return core::future::ready(UploadRead::TooLarge);
        }
        core::future::ready(UploadRead::Ready(Blob {
            hash: sha256(body).0.to_vec(),
            size: Bytes(size),
        }))
    }
    fn store_file(&self, object: &str, bytes: &[u8]) -> impl Future<Output = bool> {
        self.files.borrow_mut().insert(object.to_owned(), bytes.to_vec());
        core::future::ready(true)
    }
    fn file(&self, object: &str, _size: u64) -> impl Future<Output = Option<Option<Vec<u8>>>> {
        core::future::ready(Some(self.files.borrow().get(object).cloned()))
    }
    fn verdicts_of(&self, _asked: &Admitting, _hash: &str) -> Option<Vec<VerdictRecord>> {
        None
    }
    fn heard_no_verdict(&self, _asked: &Admitting, _hash: &str) {}
    fn heard_a_move(&self, _actor: &str, _ended: temper_kernel::outcome::CallEnded<'_>) {}
    fn reports(&self, _apps: &[String]) -> Option<Vec<NodeReport>> {
        None
    }
    fn heard_count(&self) -> u64 {
        0
    }
    fn hold_until(
        &self,
        _apps: &[String],
        _since: Option<u64>,
        _moved: &dyn Fn(&NodeHeard<'_>) -> bool,
    ) -> impl Future<Output = ()> {
        core::future::ready(())
    }
    fn kept(&self, _actor: &str, _body: &[u8], _claim: bool) -> Option<Vec<u8>> {
        None
    }
    fn adopted_pointer(&self, control: &str) -> Option<Vec<u8>> {
        control.ends_with(CONTROL_ACTOR).then(|| self.pointer_bytes.clone())
    }
    fn heard_reply(&self, _actor: &str, _body: &[u8], _reply: &[u8], _asked: (bool, u64)) {}
    fn mono_ms(&self) -> u64 {
        *self.now_ms.borrow()
    }
    fn verifies(&self, _control: &str, _check: &temper_api::HookCheck) -> impl Future<Output = Option<bool>> {
        core::future::ready(None)
    }
    fn simulate(&self, _request: &[u8]) -> impl Future<Output = Option<Vec<u8>>> {
        core::future::ready(None)
    }
}

fn json_obj(body: &[u8]) -> Vec<(String, Json)> {
    match parse(body) {
        Some(Json::Object(fields)) => fields,
        other => panic!(
            "expected JSON object, got {other:?} from {}",
            String::from_utf8_lossy(body)
        ),
    }
}

fn str_field<'a>(fields: &'a [(String, Json)], key: &str) -> &'a str {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| match v {
            Json::Text(s) => Some(s.as_str()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing string field {key} in {fields:?}"))
}

fn u64_field(fields: &[(String, Json)], key: &str) -> u64 {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| match v {
            Json::Number(n) => n.to_decimal().parse::<u64>().ok(),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing u64 field {key} in {fields:?}"))
}

fn header_map(fields: &[(String, Json)]) -> Vec<(String, String)> {
    let headers = fields
        .iter()
        .find(|(k, _)| k == "headers")
        .and_then(|(_, v)| match v {
            Json::Object(h) => Some(h),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing headers object in {fields:?}"));
    headers
        .iter()
        .map(|(k, v)| match v {
            Json::Text(s) => (k.clone(), s.clone()),
            other => panic!("non-string header {k}: {other:?}"),
        })
        .collect()
}

fn header_of<'a>(answer: &'a ApiAnswer, name: &str) -> Option<&'a str> {
    answer
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn decode_b64url(text: &str) -> Vec<u8> {
    let mut standard: String = text
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    while standard.len().checked_rem(4).is_some_and(|left| left > 0) {
        standard.push('=');
    }
    bytes_of_base64(&standard).expect("valid base64url")
}

fn is_b64url_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_')
}

fn assert_seed_credential_shape(bearer: &str) {
    let token = bearer.strip_prefix("Bearer ").expect("Bearer prefix");
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "expected 3-segment Seed credential shape: {token}");
    assert_eq!(parts[0], "tup1upload", "unexpected prefix segment: {token}");
    assert!(parts[0].len() >= 8 && parts[0].chars().all(is_b64url_char));
    assert!(parts[1].len() >= 16 && parts[1].chars().all(is_b64url_char));
    assert!(parts[2].len() >= 16 && parts[2].chars().all(is_b64url_char));
}

#[test]
fn direct_upload_grant_mint_put_retry_conflict_and_read_back() {
    let world = TestWorld::new();
    let api = world.make_api(&[]);
    let app_hex = app_hex_of(world.app_id);
    let alice_auth = world.jws_for("alice");
    let path = format!("/apps/{app_hex}/tdata/Doc('d1')/$value");

    // 1. Mint default upload grant with empty body.
    let minted = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: Vec::new(),
        },
    );
    assert_eq!(
        minted.status,
        200,
        "mint failed: {}",
        String::from_utf8_lossy(&minted.body)
    );
    let obj = json_obj(&minted.body);
    assert_eq!(str_field(&obj, "upload_path"), path);
    assert_eq!(str_field(&obj, "action"), "Attach");
    assert_eq!(u64_field(&obj, "expires_at_ms"), 100_000u64.saturating_add(300_000));
    assert_eq!(u64_field(&obj, "most_bytes"), DOC_BUDGET);
    let headers = header_map(&obj);
    let bearer = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
        .map(|(_, v)| v.as_str())
        .expect("authorization header");
    assert!(bearer.starts_with("Bearer tup1upload."), "unexpected bearer: {bearer}");
    assert_seed_credential_shape(bearer);
    assert!(
        headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("idempotency-key")),
        "missing idempotency-key"
    );

    // 2. Upload bytes directly using ONLY the returned grant headers (no issuer JWS!).
    let payload = b"hello direct streaming upload!".to_vec();
    let uploaded = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: str_field(&obj, "upload_path").to_owned(),
            headers: headers.clone(),
            body: payload.clone(),
        },
    );
    assert_eq!(
        uploaded.status,
        200,
        "put failed: {}",
        String::from_utf8_lossy(&uploaded.body)
    );

    // 3. Idempotent retry with identical bytes -> 200.
    let retried = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: str_field(&obj, "upload_path").to_owned(),
            headers: headers.clone(),
            body: payload.clone(),
        },
    );
    assert_eq!(
        retried.status,
        200,
        "retry failed: {}",
        String::from_utf8_lossy(&retried.body)
    );

    // 4. Same key with different bytes -> 409 conflict.
    let conflict = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: str_field(&obj, "upload_path").to_owned(),
            headers: headers.clone(),
            body: b"different bytes!".to_vec(),
        },
    );
    assert_eq!(
        conflict.status,
        409,
        "expected 409: {}",
        String::from_utf8_lossy(&conflict.body)
    );

    // 5. Read back bytes via GET, HEAD, and ranged GET /$value -> exact bytes + RFC 9530 Repr-Digest of whole file.
    let expected_digest = format!("sha-256=:{}:", base64_of(&sha256(&payload).0));
    let read_back = world.call(
        &api,
        ApiRequest {
            method: String::from("GET"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: Vec::new(),
        },
    );
    assert_eq!(read_back.status, 200);
    assert_eq!(read_back.body, payload);
    assert_eq!(
        header_of(&read_back, "repr-digest"),
        Some(expected_digest.as_str()),
        "GET /$value must emit RFC 9530 Repr-Digest"
    );

    let head_back = world.call(
        &api,
        ApiRequest {
            method: String::from("HEAD"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: Vec::new(),
        },
    );
    assert_eq!(head_back.status, 200);
    assert!(head_back.body.is_empty());
    assert_eq!(
        header_of(&head_back, "repr-digest"),
        Some(expected_digest.as_str()),
        "HEAD /$value must emit RFC 9530 Repr-Digest"
    );

    let range_back = world.call(
        &api,
        ApiRequest {
            method: String::from("GET"),
            path: path.clone(),
            headers: vec![
                (String::from("authorization"), alice_auth.clone()),
                (String::from("range"), String::from("bytes=0-4")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(range_back.status, 206);
    assert_eq!(range_back.body, b"hello");
    assert_eq!(
        header_of(&range_back, "repr-digest"),
        Some(expected_digest.as_str()),
        "206 Partial Content must still emit RFC 9530 Repr-Digest of the complete representation"
    );

    // 5b. Legacy 2-segment Bearer tup1.<sealed_b64url> continues to be accepted during rollout window.
    let legacy_path = format!("/apps/{app_hex}/tdata/Doc('d-legacy')/$value");
    let legacy_minted = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: legacy_path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: Vec::new(),
        },
    );
    assert_eq!(legacy_minted.status, 200);
    let legacy_headers = header_map(&json_obj(&legacy_minted.body));
    let new_bearer = legacy_headers
        .iter()
        .find(|(k, _)| k == "authorization")
        .map(|(_, v)| v.as_str())
        .expect("authorization");
    let new_key = legacy_headers
        .iter()
        .find(|(k, _)| k == "idempotency-key")
        .map(|(_, v)| v.clone())
        .expect("idempotency-key");
    let mut parts = new_bearer
        .strip_prefix("Bearer tup1upload.")
        .expect("tup1upload")
        .split('.');
    let mut combined = decode_b64url(parts.next().expect("body"));
    combined.extend_from_slice(&decode_b64url(parts.next().expect("tag")));
    let legacy_bearer = format!("Bearer tup1.{}", base64_in(&combined, BASE64_URL));
    let legacy_put = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: legacy_path,
            headers: vec![
                (String::from("authorization"), legacy_bearer),
                (String::from("idempotency-key"), new_key),
            ],
            body: b"legacy-rollout-bytes".to_vec(),
        },
    );
    assert_eq!(
        legacy_put.status,
        200,
        "legacy tup1.<b64> must stay accepted during rollout: {}",
        String::from_utf8_lossy(&legacy_put.body)
    );

    // 6. Mint with explicit action, idempotency_key, expires_in, and input -> returns x-temper-action & x-temper-input.
    let path2 = format!("/apps/{app_hex}/tdata/Photo('p2')/$value");
    let minted2 = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: path2.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body:
                br#"{"action":"UploadPhoto","idempotency_key":"custom-k2","expires_in":60,"input":{"note":"caption-2"}}"#
                    .to_vec(),
        },
    );
    assert_eq!(
        minted2.status,
        200,
        "mint2 failed: {}",
        String::from_utf8_lossy(&minted2.body)
    );
    let obj2 = json_obj(&minted2.body);
    assert_eq!(u64_field(&obj2, "expires_at_ms"), 100_000u64.saturating_add(60_000));
    let headers2 = header_map(&obj2);
    assert!(
        headers2
            .iter()
            .any(|(k, v)| k == "x-temper-action" && v == "UploadPhoto")
    );
    assert!(headers2.iter().any(|(k, _)| k == "x-temper-input"));
    assert!(headers2.iter().any(|(k, v)| k == "idempotency-key" && v == "custom-k2"));

    let put2 = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: path2,
            headers: headers2,
            body: b"doc2-bytes".to_vec(),
        },
    );
    assert_eq!(put2.status, 200, "put2 failed: {}", String::from_utf8_lossy(&put2.body));

    // Verify the committed record has both server-computed blob hash and the input note.
    let rec2 = world.call(
        &api,
        ApiRequest {
            method: String::from("GET"),
            path: format!("/apps/{app_hex}/tdata/Photo('p2')"),
            headers: vec![(String::from("authorization"), alice_auth)],
            body: Vec::new(),
        },
    );
    assert_eq!(rec2.status, 200);
    let rec2_text = String::from_utf8_lossy(&rec2.body);
    assert!(rec2_text.contains("caption-2"), "missing note field: {rec2_text}");
    assert!(
        rec2_text.contains(&hex_of(&sha256(b"doc2-bytes").0)),
        "missing computed blob hash: {rec2_text}"
    );
}

#[test]
fn upload_credential_strictly_scoped_and_cannot_escape_or_remint() {
    let world = TestWorld::new();
    let api = world.make_api(&[]);
    let app_hex = app_hex_of(world.app_id);
    let other_app_hex = app_hex_of(world.other_app_id);
    let alice_auth = world.jws_for("alice");
    let path = format!("/apps/{app_hex}/tdata/Doc('d1')/$value");

    let minted = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth)],
            body: br#"{"expires_in":120}"#.to_vec(),
        },
    );
    assert_eq!(minted.status, 200);
    let obj = json_obj(&minted.body);
    let headers = header_map(&obj);
    let bearer = headers
        .iter()
        .find(|(k, _)| k == "authorization")
        .map(|(_, v)| v.clone())
        .expect("bearer");
    let key = headers
        .iter()
        .find(|(k, _)| k == "idempotency-key")
        .map(|(_, v)| v.clone())
        .expect("key");

    let auth_only = vec![(String::from("authorization"), bearer.clone())];

    // Cannot read record, read blob, list set, re-mint, run non-upload action, call authorize, or hit /api/routes.
    for (method, bad_path, extra_headers, body) in [
        (
            "GET",
            format!("/apps/{app_hex}/tdata/Doc('d1')"),
            auth_only.clone(),
            Vec::new(),
        ),
        ("GET", path.clone(), auth_only.clone(), Vec::new()),
        (
            "GET",
            format!("/apps/{app_hex}/tdata/Doc"),
            auth_only.clone(),
            Vec::new(),
        ),
        ("POST", path.clone(), auth_only.clone(), Vec::new()),
        (
            "POST",
            format!("/apps/{app_hex}/tdata/Doc('d1')/{app_hex}.Rename"),
            vec![
                (String::from("authorization"), bearer.clone()),
                (String::from("idempotency-key"), key.clone()),
            ],
            br#"{"note":"hijack"}"#.to_vec(),
        ),
        (
            "POST",
            String::from("/api/authorize"),
            auth_only.clone(),
            format!(r#"{{"app":"{app_hex}","moves":[]}}"#).into_bytes(),
        ),
        ("GET", String::from("/api/routes"), auth_only.clone(), Vec::new()),
    ] {
        let ans = world.call(
            &api,
            ApiRequest {
                method: method.to_owned(),
                path: bad_path.clone(),
                headers: extra_headers,
                body,
            },
        );
        assert_eq!(
            ans.status,
            403,
            "{method} {bad_path} should be 403, got {} ({})",
            ans.status,
            String::from_utf8_lossy(&ans.body)
        );
    }

    // Cannot PUT to another app, another set, another record, another key, another upload action, or another tenant.
    for (bad_path, extra_headers) in [
        (format!("/apps/{other_app_hex}/tdata/Doc('d1')/$value"), headers.clone()),
        (format!("/apps/{app_hex}/tdata/Note('d1')/$value"), headers.clone()),
        (format!("/apps/{app_hex}/tdata/Doc('d2')/$value"), headers.clone()),
        (
            path.clone(),
            vec![
                (String::from("authorization"), bearer.clone()),
                (String::from("idempotency-key"), String::from("different-key")),
            ],
        ),
        (
            path.clone(),
            vec![
                (String::from("authorization"), bearer.clone()),
                (String::from("idempotency-key"), key.clone()),
                (String::from("x-temper-action"), String::from("AttachAlt")),
            ],
        ),
        (
            path.clone(),
            vec![
                (String::from("authorization"), bearer.clone()),
                (String::from("idempotency-key"), key.clone()),
                (String::from("x-tenant-id"), tenant_hex_of(TenantId::new(999))),
            ],
        ),
    ] {
        let ans = world.call(
            &api,
            ApiRequest {
                method: String::from("PUT"),
                path: bad_path.clone(),
                headers: extra_headers,
                body: b"nope".to_vec(),
            },
        );
        assert_eq!(
            ans.status,
            403,
            "PUT {bad_path} should be 403, got {} ({})",
            ans.status,
            String::from_utf8_lossy(&ans.body)
        );
    }

    // Malformed tup1upload shapes -> 401 malformed.
    for bad_auth in [
        "Bearer tup1upload.onlyonepart",
        "Bearer tup1upload.part1.part2.extra",
        "Bearer tup1upload.AAAAAAAAAAAAAAAAAAAAAA.AAAA",
    ] {
        let ans = world.call(
            &api,
            ApiRequest {
                method: String::from("PUT"),
                path: path.clone(),
                headers: vec![
                    (String::from("authorization"), bad_auth.to_owned()),
                    (String::from("idempotency-key"), key.clone()),
                ],
                body: b"nope".to_vec(),
            },
        );
        assert_eq!(ans.status, 401, "{bad_auth} should be 401");
        assert_eq!(str_field(&json_obj(&ans.body), "code"), "malformed");
    }

    // Tampered token -> 401 bad_signature.
    let mut tampered = bearer.clone();
    let last = tampered.pop().expect("non-empty");
    tampered.push(if last == 'A' { 'B' } else { 'A' });
    let ans = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: path.clone(),
            headers: vec![
                (String::from("authorization"), tampered),
                (String::from("idempotency-key"), key.clone()),
            ],
            body: b"nope".to_vec(),
        },
    );
    assert_eq!(ans.status, 401);
    assert_eq!(str_field(&json_obj(&ans.body), "code"), "bad_signature");

    // Different cluster root key -> 401 bad_signature.
    let mut other_key_api = Api::new(KeyMaterial::from_bytes(OTHER_ROOT_KEY));
    other_key_api.hold(BUNDLE, upload_test_app(), None, BTreeMap::new());
    let ans = world.call(
        &other_key_api,
        ApiRequest {
            method: String::from("PUT"),
            path: path.clone(),
            headers: headers.clone(),
            body: b"nope".to_vec(),
        },
    );
    assert_eq!(ans.status, 401);
    assert_eq!(str_field(&json_obj(&ans.body), "code"), "bad_signature");

    // Expired token -> 401 expired.
    world.advance_ms(120_000);
    let ans = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path,
            headers,
            body: b"too-late".to_vec(),
        },
    );
    assert_eq!(ans.status, 401);
    assert_eq!(str_field(&json_obj(&ans.body), "code"), "expired");
    assert!(world.files.borrow().is_empty(), "no bytes should have been stored");
}

#[test]
fn upload_credential_enforces_live_revocation_and_live_cedar_policy() {
    let world = TestWorld::new();
    let api = world.make_api(&[]);
    let app_hex = app_hex_of(world.app_id);
    let alice_auth = world.jws_for("alice");
    let bob_auth = world.jws_for("bob");
    let note_path = format!("/apps/{app_hex}/tdata/Note('n1')/$value");

    // Unauthenticated caller -> 401.
    let unauth = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: note_path.clone(),
            headers: Vec::new(),
            body: Vec::new(),
        },
    );
    assert_eq!(unauth.status, 401);

    // Unprivileged Bob -> 403 at mint time (never issues credential).
    let bob_mint = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: note_path.clone(),
            headers: vec![(String::from("authorization"), bob_auth)],
            body: Vec::new(),
        },
    );
    assert_eq!(bob_mint.status, 403, "bob should be refused at mint time");

    // First discover Alice's derived OpaqueId through Authenticator and record her identity on the tenant log.
    let doc_mint = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: format!("/apps/{app_hex}/tdata/Doc('discover')/$value"),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: Vec::new(),
        },
    );
    assert_eq!(doc_mint.status, 200);
    let alice_id = world.discover_user_id(&alice_auth);

    // Grant `editor` role to Alice, then mint upload grant for Note('n1').
    world.tables.set_grants(vec![Grant {
        holder: alice_id.clone(),
        gives: Grantable::Role(RoleRef(name("editor"))),
        scope: None,
        expiry: None,
        budget: None,
        given_by: world.platform.clone(),
        given_at: 1,
    }]);
    let minted = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: note_path.clone(),
            headers: vec![(String::from("authorization"), alice_auth)],
            body: Vec::new(),
        },
    );
    assert_eq!(
        minted.status,
        200,
        "alice with editor should mint: {}",
        String::from_utf8_lossy(&minted.body)
    );
    let headers = header_map(&json_obj(&minted.body));

    // Remove Alice's `editor` role AFTER minting -> PUT with already-minted tup1 is immediately refused 403!
    world.tables.set_grants(Vec::new());
    let refused_by_cedar = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: note_path.clone(),
            headers: headers.clone(),
            body: b"secret-note".to_vec(),
        },
    );
    assert_eq!(
        refused_by_cedar.status,
        403,
        "revoked Cedar role must block already-minted upload grant: {}",
        String::from_utf8_lossy(&refused_by_cedar.body)
    );
    assert!(world.files.borrow().is_empty(), "refused upload must store 0 bytes");

    // Restore `editor` role, then revoke Alice's identity on the tenant log -> PUT is immediately refused 401 revoked!
    world.tables.set_grants(vec![Grant {
        holder: alice_id.clone(),
        gives: Grantable::Role(RoleRef(name("editor"))),
        scope: None,
        expiry: None,
        budget: None,
        given_by: world.platform.clone(),
        given_at: 2,
    }]);
    world.revoke_user(alice_id.as_str());
    let refused_by_revocation = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: note_path,
            headers,
            body: b"secret-note".to_vec(),
        },
    );
    assert_eq!(refused_by_revocation.status, 401);
    assert_eq!(str_field(&json_obj(&refused_by_revocation.body), "code"), "revoked");
    assert!(world.files.borrow().is_empty(), "revoked caller must store 0 bytes");
}

#[test]
fn upload_cors_static_and_origin_grant_and_wire_framing() {
    // 1. Strict BrowserOrigin::parse checks.
    assert_eq!(
        BrowserOrigin::parse("HTTPS://APPS.EXAMPLE").map(|o| o.as_str().to_owned()),
        Some(String::from("https://apps.example"))
    );
    assert!(BrowserOrigin::parse("http://localhost:3000").is_some());
    assert!(BrowserOrigin::parse("https://[::1]:8443").is_some());
    for bad in [
        "",
        "*",
        "null",
        "https://*.app.example",
        "https://apps.example/",
        "https://apps.example/path",
        "https://user@apps.example",
        "ftp://apps.example",
        "https://apps.example:0",
        "https://apps.example:080",
        "https://apps.example?a=1",
        "https://apps.example#x",
        "https://apps.example\r\nX-Inject: 1",
    ] {
        assert!(BrowserOrigin::parse(bad).is_none(), "origin {bad:?} must be rejected");
    }

    let world = TestWorld::new();
    let api = world.make_api(&["https://apps.example"]);
    let app_hex = app_hex_of(world.app_id);
    let alice_auth = world.jws_for("alice");
    let path = format!("/apps/{app_hex}/tdata/Doc('c1')/$value");

    // 2. Static --allow-origin preflight -> 204, valid CORS headers, never credentials, wire framing omits content-length.
    let preflight = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: path.clone(),
            headers: vec![
                (String::from("origin"), String::from("https://apps.example")),
                (String::from("access-control-request-method"), String::from("PUT")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(preflight.status, 204);
    assert!(preflight.body.is_empty());
    assert_eq!(
        header_of(&preflight, "access-control-allow-origin"),
        Some("https://apps.example")
    );
    assert_eq!(header_of(&preflight, "vary"), Some("Origin"));
    assert_eq!(header_of(&preflight, "access-control-allow-methods"), Some("PUT"));
    assert_eq!(
        header_of(&preflight, "access-control-expose-headers"),
        Some("Idempotency-Key")
    );
    assert_eq!(header_of(&preflight, "access-control-max-age"), Some("600"));
    assert_eq!(header_of(&preflight, "access-control-allow-credentials"), None);
    let wire = String::from_utf8(framed_for("OPTIONS", &preflight)).expect("valid utf8 wire");
    assert!(wire.starts_with("HTTP/1.1 204 -\r\n"), "bad status line: {wire}");
    assert!(
        !wire.to_ascii_lowercase().contains("content-length:"),
        "RFC 9110 forbids content-length on 204: {wire}"
    );

    // Wrong preflight method or unlisted origin -> 403 with NO Access-Control-Allow-Origin.
    let bad_method = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: path.clone(),
            headers: vec![
                (String::from("origin"), String::from("https://apps.example")),
                (String::from("access-control-request-method"), String::from("DELETE")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(bad_method.status, 403);
    assert_eq!(header_of(&bad_method, "access-control-allow-origin"), None);

    let unlisted = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: path.clone(),
            headers: vec![
                (String::from("origin"), String::from("https://evil.example")),
                (String::from("access-control-request-method"), String::from("PUT")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(unlisted.status, 403);
    assert_eq!(header_of(&unlisted, "access-control-allow-origin"), None);

    // 3. Invalid origin or expires_in on POST /$value refused cleanly.
    let bad_origin_mint = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: br#"{"origin":"*"}"#.to_vec(),
        },
    );
    assert_eq!(bad_origin_mint.status, 400);
    assert_eq!(str_field(&json_obj(&bad_origin_mint.body), "code"), "malformed_origin");

    let bad_ttl_mint = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: br#"{"expires_in":901}"#.to_vec(),
        },
    );
    assert_eq!(bad_ttl_mint.status, 400);
    assert_eq!(
        str_field(&json_obj(&bad_ttl_mint.body), "code"),
        "expires_in_past_its_limit"
    );

    // 4. Per-app dynamic origin_grant (e.g. https://a1b2c3.app.example not in static --allow-origin).
    let app_origin = "https://a1b2c3.app.example";
    let minted = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path: path.clone(),
            headers: vec![(String::from("authorization"), alice_auth.clone())],
            body: format!(r#"{{"origin":"{app_origin}","expires_in":120}}"#).into_bytes(),
        },
    );
    assert_eq!(minted.status, 200);
    let obj = json_obj(&minted.body);
    let upload_path = str_field(&obj, "upload_path").to_owned();
    assert!(
        upload_path.contains("?origin_grant=tog1."),
        "missing origin_grant: {upload_path}"
    );
    let headers = header_map(&obj);

    // Matching origin preflight -> 204.
    let dyn_preflight = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: upload_path.clone(),
            headers: vec![
                (String::from("origin"), app_origin.to_owned()),
                (String::from("access-control-request-method"), String::from("PUT")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(dyn_preflight.status, 204);
    assert_eq!(
        header_of(&dyn_preflight, "access-control-allow-origin"),
        Some(app_origin)
    );
    assert_eq!(header_of(&dyn_preflight, "access-control-allow-credentials"), None);

    // Wrong origin on same upload_path -> 403.
    let wrong_origin = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: upload_path.clone(),
            headers: vec![
                (String::from("origin"), String::from("https://other.app.example")),
                (String::from("access-control-request-method"), String::from("PUT")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(wrong_origin.status, 403);
    assert_eq!(header_of(&wrong_origin, "access-control-allow-origin"), None);

    // Reusing origin_grant on a different record -> 403.
    let query_part = upload_path.split_once('?').map(|(_, q)| q).expect("query");
    let wrong_record = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: format!("/apps/{app_hex}/tdata/Doc('c2')/$value?{query_part}"),
            headers: vec![
                (String::from("origin"), app_origin.to_owned()),
                (String::from("access-control-request-method"), String::from("PUT")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(wrong_record.status, 403);
    assert_eq!(header_of(&wrong_record, "access-control-allow-origin"), None);

    // PUT from app_origin using upload_path + grant headers -> 200 with CORS headers, no credentials.
    let mut put_headers = headers;
    put_headers.push((String::from("origin"), app_origin.to_owned()));
    let put_ans = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: upload_path.clone(),
            headers: put_headers,
            body: b"browser-direct-payload".to_vec(),
        },
    );
    assert_eq!(
        put_ans.status,
        200,
        "browser PUT failed: {}",
        String::from_utf8_lossy(&put_ans.body)
    );
    assert_eq!(header_of(&put_ans, "access-control-allow-origin"), Some(app_origin));
    assert_eq!(header_of(&put_ans, "vary"), Some("Origin"));
    assert_eq!(
        header_of(&put_ans, "access-control-expose-headers"),
        Some("Idempotency-Key")
    );
    assert_eq!(header_of(&put_ans, "access-control-allow-credentials"), None);

    // After expiry, origin_grant preflight is refused 403.
    world.advance_ms(120_000);
    let expired_preflight = world.call(
        &api,
        ApiRequest {
            method: String::from("OPTIONS"),
            path: upload_path,
            headers: vec![
                (String::from("origin"), app_origin.to_owned()),
                (String::from("access-control-request-method"), String::from("PUT")),
            ],
            body: Vec::new(),
        },
    );
    assert_eq!(expired_preflight.status, 403);
    assert_eq!(header_of(&expired_preflight, "access-control-allow-origin"), None);
}

#[test]
fn slow_streaming_browser_upload_keeps_cors_after_origin_grant_expires() {
    let world = TestWorld::new();
    let api = world.make_api(&[]);
    let app_hex = app_hex_of(world.app_id);
    let alice_auth = world.jws_for("alice");
    let app_origin = "https://slow-stream.app.example";
    let path = format!("/apps/{app_hex}/tdata/Doc('slow1')/$value");

    // Mint a 60-second upload credential + origin grant.
    let minted = world.call(
        &api,
        ApiRequest {
            method: String::from("POST"),
            path,
            headers: vec![(String::from("authorization"), alice_auth)],
            body: format!(r#"{{"origin":"{app_origin}","expires_in":60}}"#).into_bytes(),
        },
    );
    assert_eq!(minted.status, 200);
    let obj = json_obj(&minted.body);
    let upload_path = str_field(&obj, "upload_path").to_owned();
    let expires_at_ms = u64_field(&obj, "expires_at_ms");
    let mut put_headers = header_map(&obj);
    put_headers.push((String::from("origin"), app_origin.to_owned()));

    // Start the PUT before expires_at_ms, but simulate a 10-minute body stream that finishes well past expires_at_ms.
    *world.stream_delay_ms.borrow_mut() = 600_000;
    let put_ans = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: upload_path.clone(),
            headers: put_headers.clone(),
            body: b"large-slow-stream-payload".to_vec(),
        },
    );
    assert!(
        *world.now_ms.borrow() > expires_at_ms,
        "clock should have advanced past expires_at_ms during stream"
    );
    assert_eq!(
        put_ans.status,
        200,
        "slow streaming upload should succeed: {}",
        String::from_utf8_lossy(&put_ans.body)
    );
    assert_eq!(
        header_of(&put_ans, "access-control-allow-origin"),
        Some(app_origin),
        "completed upload started before expiry must still carry Access-Control-Allow-Origin"
    );
    assert_eq!(header_of(&put_ans, "vary"), Some("Origin"));
    assert_eq!(
        header_of(&put_ans, "access-control-expose-headers"),
        Some("Idempotency-Key")
    );
    assert_eq!(header_of(&put_ans, "access-control-allow-credentials"), None);

    // A brand-new PUT started after expires_at_ms is still rejected 401 expired with no CORS allow header.
    *world.stream_delay_ms.borrow_mut() = 0;
    let late_put = world.call(
        &api,
        ApiRequest {
            method: String::from("PUT"),
            path: upload_path,
            headers: put_headers,
            body: b"late-start".to_vec(),
        },
    );
    assert_eq!(late_put.status, 401);
    assert_eq!(str_field(&json_obj(&late_put.body), "code"), "expired");
    assert_eq!(header_of(&late_put, "access-control-allow-origin"), None);
}
