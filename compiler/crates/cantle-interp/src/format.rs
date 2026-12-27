//! Format specifications for string interpolation (`{x:>10.3}`, `{n:#x}`,
//! `{p:%}`, ...), following the 0.1 reference grammar:
//! `[[fill]align][sign][#][0][width][.precision][type]`.

use crate::value::{show, Value};

#[derive(Clone, Debug, Default)]
pub struct FormatSpec {
    pub fill: Option<char>,
    pub align: Option<char>,
    pub sign: Option<char>,
    pub alternate: bool,
    pub zero: bool,
    pub width: Option<usize>,
    pub precision: Option<usize>,
    pub ty: Option<char>,
}

/// Parses a format spec such as `">10.3"`, `"^10"`, `"010.3"`, `"#x"`, `"%"`.
pub fn parse_spec(spec: &str) -> FormatSpec {
    let chars: Vec<char> = spec.chars().collect();
    let mut out = FormatSpec::default();
    let mut i = 0usize;
    let n = chars.len();
    // fill + align, or just align
    if n >= 2 && matches!(chars[1], '<' | '>' | '^') {
        out.fill = Some(chars[0]);
        out.align = Some(chars[1]);
        i = 2;
    } else if n >= 1 && matches!(chars[0], '<' | '>' | '^') {
        out.align = Some(chars[0]);
        i = 1;
    }
    if i < n && matches!(chars[i], '+' | '-' | ' ') {
        out.sign = Some(chars[i]);
        i += 1;
    }
    if i < n && chars[i] == '#' {
        out.alternate = true;
        i += 1;
    }
    if i < n && chars[i] == '0' {
        out.zero = true;
        i += 1;
    }
    let wstart = i;
    while i < n && chars[i].is_ascii_digit() {
        i += 1;
    }
    if i > wstart {
        let s: String = chars[wstart..i].iter().collect();
        out.width = s.parse::<usize>().ok();
    }
    if i < n && chars[i] == '.' {
        i += 1;
        let pstart = i;
        while i < n && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i > pstart {
            let s: String = chars[pstart..i].iter().collect();
            out.precision = s.parse::<usize>().ok();
        } else {
            out.precision = Some(0);
        }
    }
    if i < n {
        out.ty = Some(chars[i]);
    }
    out
}

fn pad(text: &str, spec: &FormatSpec, numeric: bool, negative_prefix: bool) -> String {
    let Some(width) = spec.width else {
        return text.to_string();
    };
    let len = text.chars().count();
    if len >= width {
        return text.to_string();
    }
    let padn = width - len;
    let fill = spec.fill.unwrap_or(' ');
    let align = spec.align.unwrap_or(if numeric { '>' } else { '<' });
    if spec.zero && numeric && spec.align.is_none() {
        // Zero padding goes after a leading sign or radix prefix.
        let (prefix, rest) = split_sign_prefix(text);
        let _ = negative_prefix;
        let mut s = String::new();
        s.push_str(prefix);
        for _ in 0..padn {
            s.push('0');
        }
        s.push_str(rest);
        return s;
    }
    let mut s = String::new();
    match align {
        '<' => {
            s.push_str(text);
            for _ in 0..padn {
                s.push(fill);
            }
        }
        '^' => {
            let left = padn / 2;
            let right = padn - left;
            for _ in 0..left {
                s.push(fill);
            }
            s.push_str(text);
            for _ in 0..right {
                s.push(fill);
            }
        }
        _ => {
            for _ in 0..padn {
                s.push(fill);
            }
            s.push_str(text);
        }
    }
    s
}

fn split_sign_prefix(text: &str) -> (&str, &str) {
    if let Some(rest) = text.strip_prefix('-') {
        return ("-", rest);
    }
    if let Some(rest) = text.strip_prefix('+') {
        return ("+", rest);
    }
    if let Some(rest) = text.strip_prefix(' ') {
        return (" ", rest);
    }
    for prefix in ["0x", "0X", "0b", "0o"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return (&text[..prefix.len()], rest);
        }
    }
    ("", text)
}

fn format_int(i: i64, spec: &FormatSpec) -> String {
    let ty = spec.ty;
    let mut digits = match ty {
        Some('x') => format!("{:x}", i.unsigned_abs()),
        Some('X') => format!("{:X}", i.unsigned_abs()),
        Some('b') => format!("{:b}", i.unsigned_abs()),
        Some('o') => format!("{:o}", i.unsigned_abs()),
        _ => format!("{}", i.unsigned_abs()),
    };
    if let Some(p) = spec.precision {
        if digits.len() < p {
            digits = format!("{}{}", "0".repeat(p - digits.len()), digits);
        }
    }
    let mut prefix = String::new();
    if i < 0 {
        prefix.push('-');
    } else if spec.sign == Some('+') {
        prefix.push('+');
    } else if spec.sign == Some(' ') {
        prefix.push(' ');
    }
    if spec.alternate {
        match ty {
            Some('x') => prefix.push_str("0x"),
            Some('X') => prefix.push_str("0X"),
            Some('b') => prefix.push_str("0b"),
            Some('o') => prefix.push_str("0o"),
            _ => {}
        }
    }
    format!("{}{}", prefix, digits)
}

fn format_float(f: f64, spec: &FormatSpec) -> String {
    let mut s = match spec.ty {
        Some('%') => {
            let p = spec.precision.unwrap_or(2);
            format!("{:.*}%", p, f * 100.0)
        }
        Some('e') => {
            let p = spec.precision.unwrap_or(6);
            format!("{:.*e}", p, f)
        }
        Some('E') => {
            let p = spec.precision.unwrap_or(6);
            format!("{:.*E}", p, f)
        }
        _ => match spec.precision {
            Some(p) => format!("{:.*}", p, f),
            None => crate::value::format_float(f),
        },
    };
    if spec.ty != Some('%') {
        if f.is_sign_negative() && !s.starts_with('-') && f != 0.0 {
            s = format!("-{}", s);
        } else if !s.starts_with('-') && f >= 0.0 {
            if spec.sign == Some('+') {
                s = format!("+{}", s);
            } else if spec.sign == Some(' ') {
                s = format!(" {}", s);
            }
        }
    }
    s
}

/// Formats `value` with the given spec text (the part after `:` in `{expr:spec}`).
pub fn format_with_spec(value: &Value, spec_text: &str) -> String {
    let spec = parse_spec(spec_text);
    let numeric = matches!(value, Value::Int(_) | Value::Float(_));
    let mut text = match value {
        Value::Int(i) => format_int(*i, &spec),
        Value::Float(f) => format_float(*f, &spec),
        _ => {
            let mut s = show(value);
            if let Some(p) = spec.precision {
                if matches!(value, Value::Str(_) | Value::StrBuilder(_) | Value::Char(_)) {
                    s = s.chars().take(p).collect();
                }
            }
            s
        }
    };
    if let Some(p) = spec.precision {
        if matches!(value, Value::Str(_) | Value::StrBuilder(_)) {
            text = text.chars().take(p).collect();
        }
    }
    pad(&text, &spec, numeric, false)
}
