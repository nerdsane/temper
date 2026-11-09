//! Just enough JSON to read Quint's traces, booleans included.

use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number,
    Text(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    pub fn parse(text: &str) -> Result<Json, String> {
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value()?;
        reader.spaces();
        if reader.at == reader.bytes.len() {
            Ok(value)
        } else {
            Err(format!("trailing text at byte {}", reader.at))
        }
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.get(key),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(holds) => Some(*holds),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn spaces(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn word(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(format!("no value at byte {}", self.at))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.spaces();
        match self.bytes.get(self.at) {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::Text),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(_) => {
                let start = self.at;
                while self
                    .bytes
                    .get(self.at)
                    .is_some_and(|byte| !b",]} \n\r\t".contains(byte))
                {
                    self.at += 1;
                }
                if start == self.at {
                    return Err(format!("no value at byte {start}"));
                }
                Ok(Json::Number)
            }
            None => Err("the text ends where a value should be".to_owned()),
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut fields = BTreeMap::new();
        loop {
            self.spaces();
            if self.bytes.get(self.at) == Some(&b'}') {
                self.at += 1;
                return Ok(Json::Object(fields));
            }
            if self.bytes.get(self.at) == Some(&b',') {
                self.at += 1;
                continue;
            }
            let key = self.string()?;
            self.spaces();
            if self.bytes.get(self.at) != Some(&b':') {
                return Err(format!("no colon at byte {}", self.at));
            }
            self.at += 1;
            fields.insert(key, self.value()?);
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut items = Vec::new();
        loop {
            self.spaces();
            if self.bytes.get(self.at) == Some(&b']') {
                self.at += 1;
                return Ok(Json::Array(items));
            }
            if self.bytes.get(self.at) == Some(&b',') {
                self.at += 1;
                continue;
            }
            items.push(self.value()?);
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.bytes.get(self.at) != Some(&b'"') {
            return Err(format!("no string at byte {}", self.at));
        }
        self.at += 1;
        let start = self.at;
        let mut made = String::new();
        let mut from = start;
        while let Some(byte) = self.bytes.get(self.at) {
            match byte {
                b'"' => {
                    made.push_str(std::str::from_utf8(&self.bytes[from..self.at]).map_err(|e| e.to_string())?);
                    self.at += 1;
                    return Ok(made);
                }
                b'\\' => {
                    made.push_str(std::str::from_utf8(&self.bytes[from..self.at]).map_err(|e| e.to_string())?);
                    let escaped = *self.bytes.get(self.at + 1).ok_or("the text ends in an escape")?;
                    made.push(match escaped {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        other => char::from(other),
                    });
                    self.at += 2;
                    from = self.at;
                }
                _ => self.at += 1,
            }
        }
        Err("a string does not end".to_owned())
    }
}
