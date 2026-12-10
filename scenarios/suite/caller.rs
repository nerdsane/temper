//! A caller from outside v2, as a user's program is one: an issuer with a key of its own signs the credentials its
//! callers present, and v2 only ever verifies what it signs. Moved from scenarios/read/real-app-inputs/world.rs (its
//! world is frozen, decision 189), as what a user's client does, not production's logic.
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use std::collections::BTreeMap;
use temper_ir::values::{Name, Value};
use temper_sim::Schedule;

/// How long a credential an issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            let index = (bits >> (18 - 6 * at)) & 63;
            out.push(char::from(LETTERS[usize::try_from(index).unwrap_or(0)]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An issuer: a program outside v2, with a key of its own.
#[derive(Clone, Debug)]
pub struct Issuer {
    pub name: String,
    pub kid: String,
    signing: SigningKey,
}

impl Issuer {
    /// An issuer by this name, with a key the seed draws for this name and version.
    #[must_use]
    pub fn drawn(seed: u64, called: &str, version: u64) -> Self {
        let mut draws = Schedule::stream(seed, &format!("{called}/{version}"));
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return Self {
                    name: called.to_owned(),
                    kid: format!("k{version}"),
                    signing,
                };
            }
        }
    }

    fn point(&self) -> (String, String) {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        (hex(x), hex(y))
    }

    /// The one key it publishes, as a platform log holds a key.
    #[must_use]
    pub fn keys_value(&self) -> Value {
        let (x, y) = self.point();
        let member = |called: &str, value: &str| {
            Name::parse(called)
                .ok()
                .map(|called| (called, Value::Text(value.into())))
        };
        let fields = [
            member("kid", &self.kid),
            member("crv", "P-256"),
            member("x", &x),
            member("y", &y),
        ];
        Value::List(vec![Value::Record(
            fields.into_iter().flatten().collect::<BTreeMap<_, _>>().into(),
        )])
    }

    /// The one key it publishes, as a request says it.
    #[must_use]
    pub fn key_json(&self) -> String {
        let (x, y) = self.point();
        format!(r#"{{"kid":"{}","crv":"P-256","x":"{x}","y":"{y}"}}"#, self.kid)
    }

    /// What binds it to a tenant for this audience, as the platform's request to `POST /tenants/<id>/issuers` says it:
    /// it signs people in.
    #[must_use]
    pub fn binding(&self, audience: &str) -> String {
        format!(
            r#"{{"issuer":"{}","audience":"{audience}","keys":[{}],"signs_people_in":true}}"#,
            self.name,
            self.key_json()
        )
    }

    /// What it signs: header, then claims, then signature, under its own key.
    #[must_use]
    pub fn signed(&self, claims: &Claims) -> String {
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, self.kid);
        let payload = claims.json(&self.name);
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

/// A credential's claims. The issuer's name is always its `iss`.
#[derive(Clone, Debug)]
pub struct Claims {
    audience: String,
    subject: String,
    /// Seconds, on the clock an authenticator reads in milliseconds.
    expires: u64,
    /// The program it was given to, which makes its holder an agent acting for its subject.
    client_id: Option<String>,
}

impl Claims {
    /// Good for the issuer's credential life from `now_ms`.
    #[must_use]
    pub fn of(audience: &str, subject: &str, now_ms: u64) -> Self {
        Self {
            audience: audience.to_owned(),
            subject: subject.to_owned(),
            expires: (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S),
            client_id: None,
        }
    }

    /// The same, given to this program, which acts for its subject: an agent for a person (S-AUTH-01).
    #[must_use]
    pub fn by_program(mut self, client_id: &str) -> Self {
        self.client_id = Some(client_id.to_owned());
        self
    }

    fn json(&self, issuer: &str) -> String {
        let program = self
            .client_id
            .as_ref()
            .map_or_else(String::new, |client_id| format!(r#","client_id":"{client_id}""#));
        format!(
            r#"{{"iss":"{issuer}","aud":"{}","sub":"{}","exp":{}{program}}}"#,
            self.audience, self.subject, self.expires
        )
    }
}
