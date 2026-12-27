//! `std.crypto`: hashing, message authentication, password key derivation,
//! base64/hex codecs, constant-time comparison and OS randomness.
//!
//! Everything here is implemented with the Rust standard library only, so the
//! module works on every target the interpreter supports. Digest functions
//! return lowercase hexadecimal strings. Binary inputs may be passed either as
//! a `String` (its UTF-8 bytes are hashed) or as a `List<Int>` of byte values
//! (`0..=255`).

#[cfg(unix)]
use std::io::Read;

use cantle_diag::Span;

use crate::error::Signal;
use crate::native::{arg_count, need_bytes};
use crate::value::Value;

/// Canonical built-in names provided by this module.
pub const FNS: &[&str] = &[
    "std.crypto.sha256",
    "std.crypto.sha1",
    "std.crypto.md5",
    "std.crypto.hmac_sha256",
    "std.crypto.pbkdf2_sha256",
    "std.crypto.base64_encode",
    "std.crypto.base64_decode",
    "std.crypto.base64_decode_bytes",
    "std.crypto.base64url_encode",
    "std.crypto.base64url_decode",
    "std.crypto.base64url_decode_bytes",
    "std.crypto.hex_encode",
    "std.crypto.hex_decode",
    "std.crypto.hex_decode_bytes",
    "std.crypto.ct_eq",
    "std.crypto.random_bytes",
    "std.crypto.random_token",
    "std.crypto.random_hex",
    "std.crypto.to_bytes",
    "std.crypto.from_bytes",
];

/// Dispatches a `std.crypto.*` call.
pub fn call(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.crypto.sha256" => {
            arg_count(name, args, 1, 1, span)?;
            let data = need_bytes(name, &args[0], span)?;
            Ok(Value::string(hex_encode(&sha256(&data))))
        }
        "std.crypto.sha1" => {
            arg_count(name, args, 1, 1, span)?;
            let data = need_bytes(name, &args[0], span)?;
            Ok(Value::string(hex_encode(&sha1(&data))))
        }
        "std.crypto.md5" => {
            arg_count(name, args, 1, 1, span)?;
            let data = need_bytes(name, &args[0], span)?;
            Ok(Value::string(hex_encode(&md5(&data))))
        }
        "std.crypto.hmac_sha256" => {
            arg_count(name, args, 2, 2, span)?;
            let key = need_bytes(name, &args[0], span)?;
            let data = need_bytes(name, &args[1], span)?;
            Ok(Value::string(hex_encode(&hmac_sha256(&key, &data))))
        }
        "std.crypto.pbkdf2_sha256" => {
            arg_count(name, args, 4, 4, span)?;
            let password = need_bytes(name, &args[0], span)?;
            let salt = need_bytes(name, &args[1], span)?;
            let iterations = need_int(name, &args[2], span)?;
            let dk_len = need_int(name, &args[3], span)?;
            if !(1..=10_000_000).contains(&iterations) {
                return Err(Signal::error(
                    format!(
                        "`{}` expects 1 to 10000000 iterations, got {}",
                        name, iterations
                    ),
                    Some(span),
                ));
            }
            if !(1..=1024).contains(&dk_len) {
                return Err(Signal::error(
                    format!("`{}` expects a key length of 1 to 1024 bytes, got {}", name, dk_len),
                    Some(span),
                ));
            }
            let dk = pbkdf2_sha256(&password, &salt, iterations as u32, dk_len as usize);
            Ok(Value::string(hex_encode(&dk)))
        }
        "std.crypto.base64_encode" => {
            arg_count(name, args, 1, 1, span)?;
            let data = need_bytes(name, &args[0], span)?;
            Ok(Value::string(base64_encode(&data, true)))
        }
        "std.crypto.base64_decode" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            let bytes = match base64_decode(&s, false) {
                Ok(bytes) => bytes,
                Err(e) => return Ok(Value::err(Value::string(e))),
            };
            match String::from_utf8(bytes) {
                Ok(text) => Ok(Value::ok(Value::string(text))),
                Err(_) => Ok(Value::err(Value::string(
                    "base64 data is not valid UTF-8; use base64_decode_bytes for binary data",
                ))),
            }
        }
        "std.crypto.base64_decode_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            match base64_decode(&s, false) {
                Ok(bytes) => Ok(Value::ok(bytes_value(&bytes))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.base64url_encode" => {
            arg_count(name, args, 1, 1, span)?;
            let data = need_bytes(name, &args[0], span)?;
            Ok(Value::string(base64_encode(&data, false)))
        }
        "std.crypto.base64url_decode" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            let bytes = match base64_decode(&s, true) {
                Ok(bytes) => bytes,
                Err(e) => return Ok(Value::err(Value::string(e))),
            };
            match String::from_utf8(bytes) {
                Ok(text) => Ok(Value::ok(Value::string(text))),
                Err(_) => Ok(Value::err(Value::string(
                    "base64url data is not valid UTF-8; use base64url_decode_bytes for binary data",
                ))),
            }
        }
        "std.crypto.base64url_decode_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            match base64_decode(&s, true) {
                Ok(bytes) => Ok(Value::ok(bytes_value(&bytes))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.hex_encode" => {
            arg_count(name, args, 1, 1, span)?;
            let data = need_bytes(name, &args[0], span)?;
            Ok(Value::string(hex_encode(&data)))
        }
        "std.crypto.hex_decode" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            match hex_decode(&s) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(text) => Ok(Value::ok(Value::string(text))),
                    Err(_) => Ok(Value::err(Value::string(
                        "hex data is not valid UTF-8; use hex_decode_bytes for binary data",
                    ))),
                },
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.hex_decode_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            match hex_decode(&s) {
                Ok(bytes) => Ok(Value::ok(bytes_value(&bytes))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.ct_eq" => {
            arg_count(name, args, 2, 2, span)?;
            let a = need_bytes(name, &args[0], span)?;
            let b = need_bytes(name, &args[1], span)?;
            Ok(Value::Bool(ct_eq(&a, &b)))
        }
        "std.crypto.random_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let n = need_int(name, &args[0], span)?;
            if !(0..=1_048_576).contains(&n) {
                return Err(Signal::error(
                    format!("`{}` expects 0 to 1048576 bytes, got {}", name, n),
                    Some(span),
                ));
            }
            match os_random(n as usize) {
                Ok(bytes) => Ok(Value::ok(bytes_value(&bytes))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.random_token" => {
            arg_count(name, args, 1, 1, span)?;
            let n = need_int(name, &args[0], span)?;
            if !(1..=4096).contains(&n) {
                return Err(Signal::error(
                    format!("`{}` expects 1 to 4096 bytes of entropy, got {}", name, n),
                    Some(span),
                ));
            }
            match os_random(n as usize) {
                Ok(bytes) => Ok(Value::ok(Value::string(base64_encode(&bytes, false)))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.random_hex" => {
            arg_count(name, args, 1, 1, span)?;
            let n = need_int(name, &args[0], span)?;
            if !(1..=4096).contains(&n) {
                return Err(Signal::error(
                    format!("`{}` expects 1 to 4096 bytes of entropy, got {}", name, n),
                    Some(span),
                ));
            }
            match os_random(n as usize) {
                Ok(bytes) => Ok(Value::ok(Value::string(hex_encode(&bytes)))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.crypto.to_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            Ok(bytes_value(s.as_bytes()))
        }
        "std.crypto.from_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let bytes = need_bytes(name, &args[0], span)?;
            match String::from_utf8(bytes) {
                Ok(text) => Ok(Value::ok(Value::string(text))),
                Err(_) => Ok(Value::err(Value::string("bytes are not valid UTF-8"))),
            }
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

fn need_str(name: &str, v: &Value, span: Span) -> Result<std::rc::Rc<str>, Signal> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(Signal::error(
            format!(
                "`{}` expects a String argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

fn need_int(name: &str, v: &Value, span: Span) -> Result<i64, Signal> {
    v.as_int().ok_or_else(|| {
        Signal::error(
            format!(
                "`{}` expects an Int argument, found `{}`",
                name,
                v.type_name()
            ),
            Some(span),
        )
    })
}

/// Builds a `List<Int>` of byte values.
pub fn bytes_value(bytes: &[u8]) -> Value {
    Value::list(bytes.iter().map(|b| Value::Int(*b as i64)).collect())
}

/// Reads randomness from the operating system: `/dev/urandom` on Unix
/// (Linux, macOS, Android/Termux) and `BCryptGenRandom` on Windows.
#[cfg(unix)]
pub fn os_random(n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; n];
    if n == 0 {
        return Ok(buf);
    }
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("cannot open /dev/urandom: {}", e))?;
    f.read_exact(&mut buf)
        .map_err(|e| format!("cannot read /dev/urandom: {}", e))?;
    Ok(buf)
}
/// Reads randomness from the operating system's CSPRNG
/// (`BCryptGenRandom` with `BCRYPT_USE_SYSTEM_PREFERRED_RNG`).
#[cfg(windows)]
pub fn os_random(n: usize) -> Result<Vec<u8>, String> {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    let mut buf = vec![0u8; n];
    if n == 0 {
        return Ok(buf);
    }
    let mut done = 0usize;
    while done < n {
        let chunk = (n - done).min(0x1000_0000) as u32;
        let status = unsafe {
            BCryptGenRandom(
                core::ptr::null_mut(),
                buf[done..].as_mut_ptr(),
                chunk,
                0x0000_0002, // BCRYPT_USE_SYSTEM_PREFERRED_RNG
            )
        };
        if status < 0 {
            return Err(format!(
                "BCryptGenRandom failed (NTSTATUS 0x{:08x})",
                status as u32
            ));
        }
        done += chunk as usize;
    }
    Ok(buf)
}
/// Fallback for targets that are neither Unix nor Windows (for example
/// `wasm32-unknown-unknown` in the browser playground): a deterministic
/// xorshift seeded from the clock, good enough for tests and demos only.
#[cfg(not(any(unix, windows)))]
pub fn os_random(n: usize) -> Result<Vec<u8>, String> {
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        | 1;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push((state >> 24) as u8);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// hex
// ---------------------------------------------------------------------------

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Encodes bytes as lowercase hexadecimal.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decodes hexadecimal text (an optional `0x` prefix and whitespace are not
/// accepted; the number of digits must be even).
pub fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(format!(
            "invalid hex string: expected an even number of digits, got {}",
            bytes.len()
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_digit(bytes[i]).ok_or_else(|| {
            format!(
                "invalid hex string: unexpected character `{}` at position {}",
                bytes[i] as char, i
            )
        })?;
        let lo = hex_digit(bytes[i + 1]).ok_or_else(|| {
            format!(
                "invalid hex string: unexpected character `{}` at position {}",
                bytes[i + 1] as char,
                i + 1
            )
        })?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// base64
// ---------------------------------------------------------------------------

const B64_STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const B64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Encodes bytes as base64. `padded` uses the standard `+`/`/` alphabet with
/// `=` padding; otherwise the URL-safe alphabet without padding is used.
pub fn base64_encode(data: &[u8], padded: bool) -> String {
    let table = if padded { B64_STD } else { B64_URL };
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    let mut i = 0;
    while i + 3 <= data.len() {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | data[i + 2] as u32;
        out.push(table[((n >> 18) & 63) as usize] as char);
        out.push(table[((n >> 12) & 63) as usize] as char);
        out.push(table[((n >> 6) & 63) as usize] as char);
        out.push(table[(n & 63) as usize] as char);
        i += 3;
    }
    let rest = data.len() - i;
    if rest == 1 {
        let n = (data[i] as u32) << 16;
        out.push(table[((n >> 18) & 63) as usize] as char);
        out.push(table[((n >> 12) & 63) as usize] as char);
        if padded {
            out.push_str("==");
        }
    } else if rest == 2 {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8);
        out.push(table[((n >> 18) & 63) as usize] as char);
        out.push(table[((n >> 12) & 63) as usize] as char);
        out.push(table[((n >> 6) & 63) as usize] as char);
        if padded {
            out.push('=');
        }
    }
    out
}

/// Decodes base64 text. `url_safe` selects the URL-safe alphabet; both padded
/// and unpadded input are accepted.
pub fn base64_decode(text: &str, url_safe: bool) -> Result<Vec<u8>, String> {
    let mut cleaned: Vec<u8> = Vec::with_capacity(text.len());
    for (i, b) in text.bytes().enumerate() {
        match b {
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            b'=' => break,
            _ => cleaned.push(b),
        }
        let _ = i;
    }
    // Reject anything after padding or invalid characters.
    let trimmed = text.trim_end_matches(|c: char| c == '=' || c.is_whitespace());
    let body_len = trimmed.bytes().filter(|b| !b" \n\r\t".contains(b)).count();
    if cleaned.len() != body_len {
        return Err("invalid base64 string: padding in the middle of the input".to_string());
    }
    if cleaned.len() % 4 == 1 {
        return Err(format!(
            "invalid base64 string: {} data characters is not a valid length",
            cleaned.len()
        ));
    }
    let mut out = Vec::with_capacity(cleaned.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for (pos, ch) in cleaned.iter().enumerate() {
        let v = b64_value(*ch, url_safe).ok_or_else(|| {
            format!(
                "invalid base64 character `{}` at position {}",
                *ch as char, pos
            )
        })?;
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn b64_value(b: u8, url_safe: bool) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' if !url_safe => Some(62),
        b'/' if !url_safe => Some(63),
        b'-' if url_safe => Some(62),
        b'_' if url_safe => Some(63),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// constant-time comparison
// ---------------------------------------------------------------------------

/// Compares two byte strings without short-circuiting on the first mismatch.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ---------------------------------------------------------------------------
// SHA-256
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Computes SHA-256.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let msg = pad_message(data, 64, true);
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

/// HMAC-SHA-256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let d = sha256(key);
        k[..32].copy_from_slice(&d);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    for b in k.iter() {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    for b in k.iter() {
        outer.push(b ^ 0x5c);
    }
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

/// PBKDF2 with HMAC-SHA-256 as the pseudorandom function (RFC 8018).
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dk_len);
    let mut block_index: u32 = 1;
    while out.len() < dk_len {
        let mut input = Vec::with_capacity(salt.len() + 4);
        input.extend_from_slice(salt);
        input.extend_from_slice(&block_index.to_be_bytes());
        let mut u = hmac_sha256(password, &input);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for i in 0..32 {
                t[i] ^= u[i];
            }
        }
        out.extend_from_slice(&t);
        block_index = block_index.wrapping_add(1);
    }
    out.truncate(dk_len);
    out
}

/// Appends the Merkle–Damgård padding used by MD5, SHA-1 and SHA-256.
/// `big_endian` selects the 64-bit bit-length encoding (SHA) or the 64-bit
/// little-endian one (MD5).
fn pad_message(data: &[u8], block: usize, big_endian: bool) -> Vec<u8> {
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % block != block - 8 {
        msg.push(0);
    }
    let bits = (data.len() as u64).wrapping_mul(8);
    if big_endian {
        msg.extend_from_slice(&bits.to_be_bytes());
    } else {
        msg.extend_from_slice(&bits.to_le_bytes());
    }
    msg
}

// ---------------------------------------------------------------------------
// SHA-1
// ---------------------------------------------------------------------------

/// Computes SHA-1 (kept for legacy protocols such as WebSocket handshakes;
/// do not use it for new signatures).
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let msg = pad_message(data, 64, true);
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for i in 0..5 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

// ---------------------------------------------------------------------------
// MD5
// ---------------------------------------------------------------------------

const MD5_S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const MD5_K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

/// Computes MD5 (kept for legacy checksums only; it is not collision resistant).
pub fn md5(data: &[u8]) -> [u8; 16] {
    let mut h: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    let msg = pad_message(data, 64, false);
    for block in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a
                .wrapping_add(f)
                .wrapping_add(MD5_K[i])
                .wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(MD5_S[i]));
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for i in 0..4 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex_encode(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn sha1_and_md5_known_vectors() {
        assert_eq!(hex_encode(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex_encode(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex_encode(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex_encode(&md5(b"The quick brown fox jumps over the lazy dog")),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn hmac_and_pbkdf2_known_vectors() {
        assert_eq!(
            hex_encode(&hmac_sha256(b"key", b"The quick brown fox jumps over the lazy dog")),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        // RFC 4231 test case 2.
        assert_eq!(
            hex_encode(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // RFC 6070-style vector for PBKDF2-HMAC-SHA256.
        assert_eq!(
            hex_encode(&pbkdf2_sha256(b"password", b"salt", 1, 32)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex_encode(&pbkdf2_sha256(b"password", b"salt", 2, 32)),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
    }

    #[test]
    fn base64_round_trips() {
        assert_eq!(base64_encode(b"hello", true), "aGVsbG8=");
        assert_eq!(base64_encode(b"hello", false), "aGVsbG8");
        assert_eq!(base64_decode("aGVsbG8=", false).unwrap(), b"hello");
        assert_eq!(base64_decode("aGVsbG8", false).unwrap(), b"hello");
        let bin: Vec<u8> = (0..=255u8).collect();
        let enc = base64_encode(&bin, true);
        assert_eq!(base64_decode(&enc, false).unwrap(), bin);
        let enc_url = base64_encode(&[251, 255, 254], false);
        assert_eq!(enc_url, "-__-");
        assert_eq!(base64_decode(enc_url.as_str(), true).unwrap(), vec![251, 255, 254]);
        assert!(base64_decode("a", false).is_err());
        assert!(base64_decode("!!!!", false).is_err());
        assert!(base64_decode("ab=cd", false).is_err());
    }

    #[test]
    fn hex_and_ct_eq() {
        assert_eq!(hex_decode("68656c6c6f").unwrap(), b"hello");
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
    }
}
