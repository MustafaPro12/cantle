//! A small TOML reader for `Cantle.toml` and `Cantle.lock`.
//!
//! Supported syntax is the subset the package manager writes and reads:
//! `[section]` headers, `[[array-of-tables]]` headers, `key = value` pairs
//! with strings, integers, floats, booleans, arrays and inline tables, plus
//! `#` comments. Anything else is reported as an error with a line number.

/// A TOML value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Array(Vec<Value>),
    Table(Vec<(String, Value)>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }

    /// Looks up a key in an inline table.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_table()
            .and_then(|t| t.iter().find(|(k, _)| k == key).map(|(_, v)| v))
    }
}

/// One `[header]` block (or the implicit root block when `header` is empty).
#[derive(Clone, Debug)]
pub struct Section {
    pub header: String,
    /// True for `[[header]]` blocks (arrays of tables).
    pub array: bool,
    pub entries: Vec<(String, Value)>,
}

impl Section {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| v.as_str())
    }
}

/// A parsed TOML document.
#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub sections: Vec<Section>,
}

impl Doc {
    /// Parses TOML text; `file` is only used in error messages.
    pub fn parse(file: &str, text: &str) -> Result<Doc, String> {
        let lines: Vec<&str> = text.lines().collect();
        let mut doc = Doc {
            sections: vec![Section {
                header: String::new(),
                array: false,
                entries: Vec::new(),
            }],
        };
        let mut i = 0usize;
        while i < lines.len() {
            let line_no = i + 1;
            let raw = lines[i];
            let line = strip_comment(raw).trim().to_string();
            i += 1;
            if line.is_empty() {
                continue;
            }
            if line.starts_with("[[") {
                if !line.ends_with("]]") || line.len() < 5 {
                    return Err(format!("{}:{}: invalid table header `{}`", file, line_no, line));
                }
                let name = line[2..line.len() - 2].trim().to_string();
                if name.is_empty() {
                    return Err(format!("{}:{}: empty table header", file, line_no));
                }
                doc.sections.push(Section { header: name, array: true, entries: Vec::new() });
                continue;
            }
            if line.starts_with('[') {
                if !line.ends_with(']') || line.len() < 3 {
                    return Err(format!("{}:{}: invalid table header `{}`", file, line_no, line));
                }
                let name = line[1..line.len() - 1].trim().to_string();
                if name.is_empty() {
                    return Err(format!("{}:{}: empty table header", file, line_no));
                }
                doc.sections.push(Section { header: name, array: false, entries: Vec::new() });
                continue;
            }
            let Some(eq) = find_top_level(&line, '=') else {
                return Err(format!(
                    "{}:{}: expected `key = value`, found `{}`",
                    file, line_no, line
                ));
            };
            let key_raw = line[..eq].trim();
            let key = unquote_key(key_raw)
                .ok_or_else(|| format!("{}:{}: invalid key `{}`", file, line_no, key_raw))?;
            let mut val_text = line[eq + 1..].trim().to_string();
            // Multi-line arrays: keep reading until the brackets balance.
            while val_text.starts_with('[') && bracket_balance(&val_text) > 0 {
                if i >= lines.len() {
                    return Err(format!("{}:{}: unterminated array", file, line_no));
                }
                val_text.push(' ');
                val_text.push_str(strip_comment(lines[i]).trim());
                i += 1;
            }
            let value = parse_value(&val_text)
                .map_err(|e| format!("{}:{}: {} in `{}`", file, line_no, e, raw.trim()))?;
            let section = doc.sections.last_mut().expect("root section");
            if section.get(&key).is_some() {
                return Err(format!("{}:{}: duplicate key `{}`", file, line_no, key));
            }
            section.entries.push((key, value));
        }
        Ok(doc)
    }

    /// The implicit root section (top-level keys before any header).
    pub fn root(&self) -> &Section {
        &self.sections[0]
    }

    /// The first `[name]` section.
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| !s.array && s.header == name)
    }

    /// All `[[name]]` sections in order.
    pub fn array_sections(&self, name: &str) -> Vec<&Section> {
        self.sections
            .iter()
            .filter(|s| s.array && s.header == name)
            .collect()
    }
}

/// Removes a `#` comment that is not inside a string.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        match in_str {
            Some(q) => {
                if q == b'"' && c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q {
                    in_str = None;
                }
            }
            None => {
                if c == b'"' || c == b'\'' {
                    in_str = Some(c);
                } else if c == b'#' {
                    return &line[..i];
                }
            }
        }
        i += 1;
    }
    line
}

/// Finds the first `needle` outside strings and brackets.
fn find_top_level(s: &str, needle: char) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_str: Option<u8> = None;
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        match in_str {
            Some(q) => {
                if q == b'"' && c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q {
                    in_str = None;
                }
            }
            None => {
                if c == b'"' || c == b'\'' {
                    in_str = Some(c);
                } else if c == b'[' || c == b'{' {
                    depth += 1;
                } else if c == b']' || c == b'}' {
                    depth = depth.saturating_sub(1);
                } else if depth == 0 && c == needle as u8 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn bracket_balance(s: &str) -> i32 {
    let bytes = s.as_bytes();
    let mut in_str: Option<u8> = None;
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        match in_str {
            Some(q) => {
                if q == b'"' && c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q {
                    in_str = None;
                }
            }
            None => {
                if c == b'"' || c == b'\'' {
                    in_str = Some(c);
                } else if c == b'[' || c == b'{' {
                    depth += 1;
                } else if c == b']' || c == b'}' {
                    depth -= 1;
                }
            }
        }
        i += 1;
    }
    depth
}

fn unquote_key(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2 {
        return unescape_basic(&raw[1..raw.len() - 1]).ok();
    }
    if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
        return Some(raw[1..raw.len() - 1].to_string());
    }
    if raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        Some(raw.to_string())
    } else {
        None
    }
}

fn unescape_basic(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('0') => out.push('\0'),
            Some(other) => return Err(format!("unsupported escape `\\{}`", other)),
            None => return Err("dangling backslash".to_string()),
        }
    }
    Ok(out)
}

fn parse_value(text: &str) -> Result<Value, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("missing value".to_string());
    }
    if let Some(rest) = t.strip_prefix('"') {
        let Some(end) = closing_quote(rest) else {
            return Err("unterminated string".to_string());
        };
        if rest[end + 1..].trim() != "" {
            return Err("unexpected text after string".to_string());
        }
        return Ok(Value::Str(unescape_basic(&rest[..end])?));
    }
    if let Some(rest) = t.strip_prefix('\'') {
        let Some(end) = rest.find('\'') else {
            return Err("unterminated literal string".to_string());
        };
        if rest[end + 1..].trim() != "" {
            return Err("unexpected text after string".to_string());
        }
        return Ok(Value::Str(rest[..end].to_string()));
    }
    if t == "true" {
        return Ok(Value::Bool(true));
    }
    if t == "false" {
        return Ok(Value::Bool(false));
    }
    if t.starts_with('[') {
        if !t.ends_with(']') {
            return Err("unterminated array".to_string());
        }
        let inner = t[1..t.len() - 1].trim();
        if inner.is_empty() {
            return Ok(Value::Array(Vec::new()));
        }
        let mut items = Vec::new();
        let mut rest = inner;
        loop {
            let rest_trim = rest.trim_start();
            if rest_trim.is_empty() {
                break;
            }
            let (item, tail) = take_value(rest_trim)?;
            items.push(item);
            let tail = tail.trim_start();
            if let Some(t2) = tail.strip_prefix(',') {
                rest = t2;
            } else if tail.is_empty() {
                break;
            } else {
                return Err("expected `,` between array items".to_string());
            }
        }
        return Ok(Value::Array(items));
    }
    if t.starts_with('{') {
        if !t.ends_with('}') {
            return Err("unterminated inline table".to_string());
        }
        let inner = t[1..t.len() - 1].trim();
        let mut entries = Vec::new();
        if inner.is_empty() {
            return Ok(Value::Table(entries));
        }
        let mut rest = inner;
        loop {
            let rest_trim = rest.trim_start();
            if rest_trim.is_empty() {
                break;
            }
            let Some(eq) = find_top_level(rest_trim, '=') else {
                return Err("expected `key = value` in inline table".to_string());
            };
            let key = unquote_key(rest_trim[..eq].trim())
                .ok_or_else(|| "invalid key in inline table".to_string())?;
            let (val, tail) = take_value(rest_trim[eq + 1..].trim_start())?;
            entries.push((key, val));
            let tail = tail.trim_start();
            if let Some(t2) = tail.strip_prefix(',') {
                rest = t2;
            } else if tail.is_empty() {
                break;
            } else {
                return Err("expected `,` between inline table entries".to_string());
            }
        }
        return Ok(Value::Table(entries));
    }
    let cleaned: String = t.chars().filter(|c| *c != '_').collect();
    if let Ok(i) = cleaned.parse::<i64>() {
        return Ok(Value::Int(i));
    }
    if let Ok(f) = cleaned.parse::<f64>() {
        return Ok(Value::Float(f));
    }
    Err(format!("unsupported value `{}`", t))
}

/// Takes one value from the start of `s` and returns it with the remaining
/// text (used for array items and inline tables).
fn take_value(s: &str) -> Result<(Value, &str), String> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return Err("missing value".to_string());
    }
    match bytes[0] {
        b'"' | b'\'' => {
            let q = bytes[0];
            let mut i = 1usize;
            while i < bytes.len() {
                if q == b'"' && bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    let v = parse_value(&s[..=i])?;
                    return Ok((v, &s[i + 1..]));
                }
                i += 1;
            }
            Err("unterminated string".to_string())
        }
        b'[' | b'{' => {
            let open = bytes[0];
            let close = if open == b'[' { b']' } else { b'}' };
            let mut depth = 0i32;
            let mut in_str: Option<u8> = None;
            let mut i = 0usize;
            while i < bytes.len() {
                let c = bytes[i];
                match in_str {
                    Some(q) => {
                        if q == b'"' && c == b'\\' {
                            i += 2;
                            continue;
                        }
                        if c == q {
                            in_str = None;
                        }
                    }
                    None => {
                        if c == b'"' || c == b'\'' {
                            in_str = Some(c);
                        } else if c == open {
                            depth += 1;
                        } else if c == close {
                            depth -= 1;
                            if depth == 0 {
                                let v = parse_value(&s[..=i])?;
                                return Ok((v, &s[i + 1..]));
                            }
                        }
                    }
                }
                i += 1;
            }
            Err("unterminated array or table".to_string())
        }
        _ => {
            let end = s
                .find(|c| c == ',' || c == ']' || c == '}')
                .unwrap_or(s.len());
            let v = parse_value(&s[..end])?;
            Ok((v, &s[end..]))
        }
    }
}

fn closing_quote(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// Renders a basic TOML string with escapes.
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_and_arrays() {
        let doc = Doc::parse(
            "Cantle.toml",
            "# comment\n[package]\nname = \"demo\"\nversion = \"0.1.0\"\nauthors = [\"A\", \"B\"]\n\n[dependencies]\njson = \"^1.0.0\"\ntext = { path = \"../text\" }\n",
        )
        .unwrap();
        let pkg = doc.section("package").unwrap();
        assert_eq!(pkg.get_str("name"), Some("demo"));
        assert_eq!(
            pkg.get("authors").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(2)
        );
        let deps = doc.section("dependencies").unwrap();
        assert_eq!(deps.get_str("json"), Some("^1.0.0"));
        assert_eq!(
            deps.get("text").and_then(|v| v.get("path")).and_then(|v| v.as_str()),
            Some("../text")
        );
    }

    #[test]
    fn parses_array_of_tables() {
        let doc = Doc::parse(
            "Cantle.lock",
            "version = 1\n\n[[package]]\nname = \"json\"\nversion = \"1.0.0\"\nsource = \"registry\"\nchecksum = \"sha256:abc\"\n",
        )
        .unwrap();
        assert_eq!(doc.root().get("version").and_then(|v| v.as_int()), Some(1));
        let pkgs = doc.array_sections("package");
        assert_eq!(pkgs.len(), 1);
        assert_eq!(pkgs[0].get_str("name"), Some("json"));
    }

    #[test]
    fn reports_line_errors() {
        let e = Doc::parse("Cantle.toml", "[package]\nname = \n").unwrap_err();
        assert!(e.contains("Cantle.toml:2:"), "{}", e);
    }
}
