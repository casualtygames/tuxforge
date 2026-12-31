//! Reads the SavedVariables files WoW writes (`WTF/.../SavedVariables/*.lua`):
//! top-level assignments of plain Lua values. Tables become JSON objects
//! with string keys (array entries are keyed "1", "2", ...). Nothing is run;
//! anything other than literals and tables is an error.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{Map, Value};

/// `Name = value` assignments -> `{ "Name": value }`.
pub fn parse(text: &str) -> Result<Value> {
    let mut p = Parser { s: text.as_bytes(), i: 0, depth: 0 };
    let mut out = Map::new();
    loop {
        p.space();
        if p.i >= p.s.len() {
            break;
        }
        let name = p.name().context("Expected a variable name")?;
        p.space();
        p.expect(b'=')?;
        let value = p.value()?;
        out.insert(name, value);
        p.space();
        if p.peek() == Some(b';') {
            p.i += 1;
        }
    }
    Ok(Value::Object(out))
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    /// Skips whitespace and comments (`-- ...` and `--[[ ... ]]`).
    fn space(&mut self) {
        loop {
            while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"--") {
                self.i += 2;
                if self.s[self.i..].starts_with(b"[[") {
                    match find(&self.s[self.i..], b"]]") {
                        Some(end) => self.i += end + 2,
                        None => self.i = self.s.len(),
                    }
                } else {
                    while self.peek().is_some_and(|c| c != b'\n') {
                        self.i += 1;
                    }
                }
                continue;
            }
            break;
        }
    }

    fn expect(&mut self, c: u8) -> Result<()> {
        ensure!(self.peek() == Some(c), "Expected '{}' at byte {}", c as char, self.i);
        self.i += 1;
        Ok(())
    }

    fn name(&mut self) -> Option<String> {
        let start = self.i;
        if !self.peek().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_') {
            return None;
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
            self.i += 1;
        }
        Some(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
    }

    fn value(&mut self) -> Result<Value> {
        self.space();
        match self.peek().context("Unexpected end of file")? {
            b'{' => self.table(),
            b'"' | b'\'' => Ok(Value::String(self.string()?)),
            b'-' | b'0'..=b'9' | b'.' => self.number(),
            _ => match self.name().as_deref() {
                Some("true") => Ok(Value::Bool(true)),
                Some("false") => Ok(Value::Bool(false)),
                Some("nil") => Ok(Value::Null),
                _ => bail!("Unexpected value at byte {}", self.i),
            },
        }
    }

    fn table(&mut self) -> Result<Value> {
        self.depth += 1;
        ensure!(self.depth <= 32, "Tables nested too deeply");
        self.expect(b'{')?;
        let mut out = Map::new();
        let mut next = 1;
        loop {
            self.space();
            if self.peek() == Some(b'}') {
                self.i += 1;
                break;
            }
            let key = if self.peek() == Some(b'[') {
                self.i += 1;
                let key = match self.value()? {
                    Value::String(s) => s,
                    Value::Number(n) => key_of(&n),
                    Value::Bool(b) => b.to_string(),
                    _ => bail!("Unsupported table key at byte {}", self.i),
                };
                self.space();
                self.expect(b']')?;
                self.space();
                self.expect(b'=')?;
                key
            } else {
                // `name = value`, or an array entry.
                let start = self.i;
                match self.name() {
                    Some(n) if !matches!(n.as_str(), "true" | "false" | "nil") && {
                        self.space();
                        self.peek() == Some(b'=')
                    } =>
                    {
                        self.i += 1;
                        n
                    }
                    _ => {
                        self.i = start;
                        let k = next.to_string();
                        next += 1;
                        k
                    }
                }
            };
            let value = self.value()?;
            out.insert(key, value);
            self.space();
            match self.peek() {
                Some(b',' | b';') => self.i += 1,
                Some(b'}') => {}
                _ => bail!("Expected ',' or '}}' at byte {}", self.i),
            }
        }
        self.depth -= 1;
        Ok(Value::Object(out))
    }

    fn string(&mut self) -> Result<String> {
        let quote = self.peek().context("Expected a string")?;
        self.i += 1;
        let mut out = vec![];
        loop {
            let c = self.peek().context("Unfinished string")?;
            self.i += 1;
            match c {
                c if c == quote => break,
                b'\\' => {
                    let e = self.peek().context("Unfinished string")?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'\n' => out.push(b'\n'),
                        b'0'..=b'9' => {
                            // \ddd: up to three decimal digits.
                            let mut n = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'9') => {
                                        n = n * 10 + (d - b'0') as u32;
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(u8::try_from(n).context("Bad string escape")?);
                        }
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'+' || c == b'-') {
            // A sign only right after an exponent.
            if matches!(self.peek(), Some(b'+' | b'-')) && !matches!(self.s[self.i - 1], b'e' | b'E') {
                break;
            }
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.i])?;
        if let Ok(n) = text.parse::<i64>() {
            return Ok(Value::from(n));
        }
        if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            return Ok(Value::from(i64::from_str_radix(hex, 16)?));
        }
        let f: f64 = text.parse().with_context(|| format!("Bad number {text}"))?;
        Ok(serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number))
    }
}

fn key_of(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
        _ => n.to_string(),
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[test]
fn reads_saved_variables() -> Result<()> {
    // As the game writes them.
    let text = r#"
ForeverAnvilDB = {
["characters"] = {
["Jaina-Forever"] = {
["name"] = "Jaina",
["level"] = 25,
["time"] = 1766563200,
["specs"] = {
{
[105933] = 5,
[105927] = 1,
}, -- [1]
{
}, -- [2]
},
["note"] = "say \"hi\"\\ \233t\n",
["ok"] = true,
},
},
["minimapAngle"] = -12.5,
["hidden"] = false,
}
Other = nil
"#;
    let v = parse(text)?;
    let c = &v["ForeverAnvilDB"]["characters"]["Jaina-Forever"];
    assert_eq!(c["name"], "Jaina");
    assert_eq!(c["level"], 25);
    assert_eq!(c["specs"]["1"]["105933"], 5);
    assert!(c["specs"]["2"].as_object().unwrap().is_empty());
    assert_eq!(c["note"], "say \"hi\"\\ \u{fffd}t\n");
    assert_eq!(v["ForeverAnvilDB"]["minimapAngle"], -12.5);
    assert_eq!(v["ForeverAnvilDB"]["hidden"], false);
    assert!(v["Other"].is_null());
    // Code is never run: anything but literals is refused.
    assert!(parse("X = os.execute('rm -rf /')").is_err());
    assert!(parse("X = { a = function() end }").is_err());
    Ok(())
}
