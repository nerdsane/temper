//! The text of the JSON a request's body holds and an answer says. `temper_ir::json` holds what it means, and this
//! reads and writes its text. Reading is bounded and fails closed (S-TENANT-06): a key twice, a fraction, or a level
//! past the limit is no JSON this reads, so no request means two things to two readers.

use std::collections::BTreeMap;

use temper_ir::json::Json;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Int, Name, Value};

/// This JSON as the kernel holds a value, with no type to read it by: a binding's keys, which no app declares and
/// `is_a_key_set` then reads. A move's input is never read this way: its machine reads it by what its app declares. An
/// object's keys are names, as a record's fields are.
pub fn as_value(json: Json) -> Option<Value> {
    value_within(json, DepthLeft::of(RECURSION))
}

fn value_within(json: Json, depth: DepthLeft) -> Option<Value> {
    let below = depth.deeper().ok()?;
    Some(match json {
        Json::Null => return None,
        Json::Bool(value) => Value::Bool(value),
        Json::Number(value) => Value::Int(value),
        Json::Text(value) => Value::Text(value.into()),
        Json::Array(values) => {
            let mut list = Vec::new();
            for value in values {
                list.push(value_within(value, below.child())?);
            }
            Value::List(list)
        }
        Json::Object(fields) => {
            let mut record = BTreeMap::new();
            for (key, value) in fields {
                record.insert(Name::parse(&key).ok()?, value_within(value, below.child())?);
            }
            Value::Record(record.into())
        }
    })
}

/// The one JSON value these bytes are, if they are one.
pub fn parse(bytes: &[u8]) -> Option<Json> {
    let mut reader = Reader { bytes, at: 0 };
    let value = reader.next_value(DepthLeft::of(RECURSION))?;
    reader.skip_space();
    reader.peek().is_none().then_some(value)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    const fn advance(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    fn next_byte(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.advance();
        Some(byte)
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.advance();
        }
    }

    fn take(&mut self, wanted: u8) -> Option<()> {
        (self.next_byte()? == wanted).then_some(())
    }

    fn past_word(&mut self, word: &[u8]) -> Option<()> {
        let to = self.at.saturating_add(word.len());
        (self.bytes.get(self.at..to)? == word).then(|| self.at = to)
    }

    fn next_value(&mut self, depth: DepthLeft) -> Option<Json> {
        let below = depth.deeper().ok()?;
        self.skip_space();
        match self.peek()? {
            b'{' => self.object(below.child()),
            b'[' => self.list(below.child()),
            b'"' => self.text().map(Json::Text),
            b't' => self.past_word(b"true").map(|()| Json::Bool(true)),
            b'f' => self.past_word(b"false").map(|()| Json::Bool(false)),
            b'n' => self.past_word(b"null").map(|()| Json::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn object(&mut self, depth: DepthLeft) -> Option<Json> {
        let below = depth.deeper().ok()?;
        self.take(b'{')?;
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.skip_space();
        if self.peek()? == b'}' {
            self.advance();
            return Some(Json::Object(fields));
        }
        loop {
            self.skip_space();
            let key = self.text()?;
            self.skip_space();
            self.take(b':')?;
            let value = self.next_value(below.child())?;
            if fields.iter().any(|(held, _)| *held == key) {
                return None;
            }
            fields.push((key, value));
            self.skip_space();
            match self.next_byte()? {
                b',' => {}
                b'}' => return Some(Json::Object(fields)),
                _ => return None,
            }
        }
    }

    fn list(&mut self, depth: DepthLeft) -> Option<Json> {
        let below = depth.deeper().ok()?;
        self.take(b'[')?;
        let mut values = Vec::new();
        self.skip_space();
        if self.peek()? == b']' {
            self.advance();
            return Some(Json::Array(values));
        }
        loop {
            values.push(self.next_value(below.child())?);
            self.skip_space();
            match self.next_byte()? {
                b',' => {}
                b']' => return Some(Json::Array(values)),
                _ => return None,
            }
        }
    }

    /// A whole number, in the one form the kernel's own reader takes.
    fn number(&mut self) -> Option<Json> {
        let from = self.at;
        if self.peek()? == b'-' {
            self.advance();
        }
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.advance();
        }
        let text = std::str::from_utf8(self.bytes.get(from..self.at)?).ok()?;
        Int::from_decimal(text).ok().map(Json::Number)
    }

    fn text(&mut self) -> Option<String> {
        self.take(b'"')?;
        let mut letters = Vec::new();
        loop {
            match self.next_byte()? {
                b'"' => return String::from_utf8(letters).ok(),
                b'\\' => {
                    let escaped = self.next_byte()?;
                    letters.push(match escaped {
                        b'"' | b'\\' | b'/' => escaped,
                        b'b' => b'\x08',
                        b'f' => b'\x0c',
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'u' => {
                            let letter = self.unicode_escape()?;
                            letters.extend_from_slice(letter.encode_utf8(&mut [0; size_of::<u32>()]).as_bytes());
                            continue;
                        }
                        _ => return None,
                    });
                }
                byte if byte < b' ' => return None,
                byte => letters.push(byte),
            }
        }
    }

    /// One `\u` escape, four hex digits, which a pair of surrogates is not: a request has no need of one.
    fn unicode_escape(&mut self) -> Option<char> {
        let to = self.at.saturating_add(size_of::<u32>());
        let digits = std::str::from_utf8(self.bytes.get(self.at..to)?).ok()?;
        self.at = to;
        char::from_u32(u32::from(u16::from_str_radix(digits, 16).ok()?))
    }
}

/// One value's JSON form as text, unless it goes deeper than a value may.
pub fn written(json: &Json, depth: DepthLeft) -> Option<String> {
    let below = depth.deeper().ok()?;
    Some(match json {
        Json::Null => "null".to_owned(),
        Json::Bool(value) => value.to_string(),
        Json::Number(value) => value.to_decimal(),
        Json::Text(value) => quoted(value),
        Json::Array(values) => {
            let parts: Option<Vec<String>> = values.iter().map(|value| written(value, below.child())).collect();
            format!("[{}]", parts?.join(","))
        }
        Json::Object(fields) => {
            let parts: Option<Vec<String>> = fields
                .iter()
                .map(|(key, value)| Some(format!("{}:{}", quoted(key), written(value, below.child())?)))
                .collect();
            format!("{{{}}}", parts?.join(","))
        }
    })
}

/// One text as JSON writes it.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < ' ' => {
                let code = u32::from(control);
                out.push_str(&format!("\\u{code:04x}"));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// One answer's fields as a JSON object, each value already written.
pub fn object(fields: &[(&str, String)]) -> Vec<u8> {
    written_object(fields).into_bytes()
}

/// The same, as a value of another object.
pub fn written_object(fields: &[(&str, String)]) -> String {
    let parts: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{}:{value}", quoted(key)))
        .collect();
    format!("{{{}}}", parts.join(","))
}

/// These values, already written, as a JSON list.
pub fn written_list(values: &[String]) -> String {
    format!("[{}]", values.join(","))
}
