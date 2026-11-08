//! Just enough TOML to read a manifest with std only: every key as `table.key`, every string without
//! its quotes, so a comment or the inside of a string is never taken for a setting.

/// Every key with its value, arrays as one entry per element and inline tables spread out.
pub fn entries(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut reader = Reader {
        chars: text.chars().collect(),
        at: 0,
    };
    let mut found = Vec::new();
    let mut table = String::new();
    loop {
        reader.blank(true);
        match reader.peek() {
            None => return Ok(found),
            Some('[') => {
                reader.at += 1;
                let array = reader.eat('[');
                table = reader.key()?;
                reader.expect(']')?;
                if array {
                    reader.expect(']')?;
                }
            }
            Some(_) => reader.pair(&table, &mut found)?,
        }
    }
}

struct Reader {
    chars: Vec<char>,
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += 1;
        }
        found
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.eat(c) {
            return Ok(());
        }
        Err(format!("expected {c:?} at character {}", self.at))
    }

    /// Past spaces and comments, and past line ends too when `lines`.
    fn blank(&mut self, lines: bool) {
        while let Some(c) = self.peek() {
            match c {
                ' ' | '\t' | '\r' => self.at += 1,
                '\n' if lines => self.at += 1,
                '#' => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                _ => return,
            }
        }
    }

    fn key(&mut self) -> Result<String, String> {
        let mut parts = Vec::new();
        loop {
            self.blank(false);
            parts.push(match self.peek() {
                Some('"' | '\'') => self.string()?,
                _ => self.word(|c| c.is_alphanumeric() || c == '-' || c == '_')?,
            });
            self.blank(false);
            if !self.eat('.') {
                return Ok(parts.join("."));
            }
        }
    }

    fn word(&mut self, within: impl Fn(char) -> bool) -> Result<String, String> {
        let start = self.at;
        while self.peek().is_some_and(&within) {
            self.at += 1;
        }
        if start == self.at {
            return Err(format!("unexpected input at character {start}"));
        }
        Ok(self.chars[start..self.at].iter().collect())
    }

    fn pair(&mut self, table: &str, found: &mut Vec<(String, String)>) -> Result<(), String> {
        let key = self.key()?;
        self.expect('=')?;
        self.blank(false);
        let path = if table.is_empty() {
            key
        } else {
            format!("{table}.{key}")
        };
        self.value(&path, found)
    }

    fn value(&mut self, path: &str, found: &mut Vec<(String, String)>) -> Result<(), String> {
        match self.peek() {
            Some('"' | '\'') => {
                let text = self.string()?;
                found.push((path.to_string(), text));
            }
            Some('[') => {
                self.at += 1;
                loop {
                    self.blank(true);
                    if self.eat(']') {
                        return Ok(());
                    }
                    self.value(path, found)?;
                    self.blank(true);
                    self.eat(',');
                }
            }
            Some('{') => {
                self.at += 1;
                loop {
                    self.blank(true);
                    if self.eat('}') {
                        return Ok(());
                    }
                    self.pair(path, found)?;
                    self.blank(true);
                    self.eat(',');
                }
            }
            _ => {
                let text = self.word(|c| !c.is_whitespace() && !matches!(c, ',' | ']' | '}' | '#'))?;
                found.push((path.to_string(), text));
            }
        }
        Ok(())
    }

    /// Any of TOML's four string forms, at its opening quote.
    fn string(&mut self) -> Result<String, String> {
        let quote = self.peek().unwrap_or('"');
        let triple = self.chars.get(self.at + 1) == Some(&quote) && self.chars.get(self.at + 2) == Some(&quote);
        self.at += if triple { 3 } else { 1 };
        let mut text = String::new();
        loop {
            let c = self.peek().ok_or("unterminated string")?;
            if c == quote {
                let closes = !triple
                    || (self.chars.get(self.at + 1) == Some(&quote) && self.chars.get(self.at + 2) == Some(&quote));
                if closes {
                    self.at += if triple { 3 } else { 1 };
                    return Ok(text);
                }
            }
            if c == '\\' && quote == '"' {
                self.at += 1;
            }
            text.push(self.peek().ok_or("unterminated string")?);
            self.at += 1;
        }
    }
}
