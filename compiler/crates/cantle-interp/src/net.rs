//! `std.net`: TCP listeners, TCP streams and UDP sockets built on the Rust
//! standard library.
//!
//! Every constructor returns `Result<T, String>`: failures (address in use,
//! connection refused, closed handles) are reported as English `Err` messages
//! instead of panics. Socket handles are reference-counted values; dropping
//! the last reference closes the operating-system socket. `close()` closes it
//! eagerly and makes later calls on the handle fail with `... is closed`.
//!
//! This module is available on every target that has operating-system sockets
//! (Linux, macOS, Windows); in the browser build the functions return a clear
//! "not available" error.

use cantle_diag::Span;

use crate::error::Signal;
use crate::native::{arg_count, need_bool, need_bytes, need_int, need_str};
use crate::value::Value;

/// Canonical built-in names provided by this module.
pub const FNS: &[&str] = &[
    "std.net.tcp_listen",
    "std.net.tcp_connect",
    "std.net.tcp_connect_timeout",
    "std.net.udp_bind",
    "std.net.resolve",
];

/// Dispatches a `std.net.*` call.
#[cfg(not(target_arch = "wasm32"))]
pub fn call(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.net.tcp_listen" => {
            arg_count(name, args, 1, 1, span)?;
            let addr = need_str(name, &args[0], span)?;
            match std::net::TcpListener::bind(&*addr) {
                Ok(l) => Ok(Value::ok(Value::Native(std::rc::Rc::new(
                    crate::native::NativeObj::TcpListener(std::cell::RefCell::new(Some(l))),
                )))),
                Err(e) => Ok(Value::err(Value::string(format!(
                    "cannot listen on {}: {}",
                    addr, e
                )))),
            }
        }
        "std.net.tcp_connect" => {
            arg_count(name, args, 1, 1, span)?;
            let addr = need_str(name, &args[0], span)?;
            match std::net::TcpStream::connect(&*addr) {
                Ok(s) => Ok(Value::ok(stream_value(s))),
                Err(e) => Ok(Value::err(Value::string(format!(
                    "cannot connect to {}: {}",
                    addr, e
                )))),
            }
        }
        "std.net.tcp_connect_timeout" => {
            arg_count(name, args, 2, 2, span)?;
            let addr = need_str(name, &args[0], span)?;
            let ms = need_int(name, &args[1], span)?;
            if !(1..=86_400_000).contains(&ms) {
                return Err(Signal::error(
                    format!("`{}` expects a timeout of 1 to 86400000 ms, got {}", name, ms),
                    Some(span),
                ));
            }
            let timeout = std::time::Duration::from_millis(ms as u64);
            let resolved = match std::net::ToSocketAddrs::to_socket_addrs(&*addr) {
                Ok(it) => it.collect::<Vec<_>>(),
                Err(e) => {
                    return Ok(Value::err(Value::string(format!(
                        "cannot resolve {}: {}",
                        addr, e
                    ))))
                }
            };
            let mut last_err: Option<String> = None;
            for sock in resolved {
                match std::net::TcpStream::connect_timeout(&sock, timeout) {
                    Ok(s) => return Ok(Value::ok(stream_value(s))),
                    Err(e) => last_err = Some(e.to_string()),
                }
            }
            Ok(Value::err(Value::string(format!(
                "cannot connect to {}: {}",
                addr,
                last_err.unwrap_or_else(|| "no addresses found".to_string())
            ))))
        }
        "std.net.udp_bind" => {
            arg_count(name, args, 1, 1, span)?;
            let addr = need_str(name, &args[0], span)?;
            match std::net::UdpSocket::bind(&*addr) {
                Ok(u) => Ok(Value::ok(Value::Native(std::rc::Rc::new(
                    crate::native::NativeObj::UdpSocket(std::cell::RefCell::new(Some(u))),
                )))),
                Err(e) => Ok(Value::err(Value::string(format!(
                    "cannot bind UDP socket on {}: {}",
                    addr, e
                )))),
            }
        }
        "std.net.resolve" => {
            arg_count(name, args, 1, 1, span)?;
            let host = need_str(name, &args[0], span)?;
            let query = if host.contains(':') && !host.ends_with(']') {
                host.to_string()
            } else {
                format!("{}:0", host)
            };
            match std::net::ToSocketAddrs::to_socket_addrs(&query) {
                Ok(it) => {
                    let mut seen: Vec<String> = Vec::new();
                    for a in it {
                        let ip = a.ip().to_string();
                        if !seen.contains(&ip) {
                            seen.push(ip);
                        }
                    }
                    Ok(Value::ok(Value::list(
                        seen.into_iter().map(Value::string).collect(),
                    )))
                }
                Err(e) => Ok(Value::err(Value::string(format!(
                    "cannot resolve {}: {}",
                    host, e
                )))),
            }
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

/// In the browser build there are no sockets; report that honestly.
#[cfg(target_arch = "wasm32")]
pub fn call(name: &str, _args: &[Value], span: Span) -> Result<Value, Signal> {
    Err(Signal::error(
        format!(
            "`{}` needs operating-system sockets, which are not available in the browser build",
            name
        ),
        Some(span),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
use crate::native::NativeObj;
#[cfg(not(target_arch = "wasm32"))]
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::net::{Shutdown, TcpListener, TcpStream, UdpSocket};
#[cfg(not(target_arch = "wasm32"))]
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

/// Maximum number of bytes a single `read`/`read_line` call will buffer.
const MAX_READ: usize = 16 * 1024 * 1024;
/// Maximum length of a line returned by `read_line`.
const MAX_LINE: usize = 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
fn stream_value(stream: TcpStream) -> Value {
    Value::Native(Rc::new(NativeObj::TcpStream(RefCell::new(
        crate::native::TcpStreamState {
            stream: Some(stream),
            buf: Vec::new(),
        },
    ))))
}

#[cfg(not(target_arch = "wasm32"))]
fn listener_err(what: &str, e: &std::io::Error) -> Value {
    Value::err(Value::string(format!("{}: {}", what, e)))
}

/// Methods of `TcpListener`:
/// `accept()`, `accept_timeout(ms)`, `local_addr()`, `port()`,
/// `set_nonblocking(bool)`, `close()`, `is_closed()`.
#[cfg(not(target_arch = "wasm32"))]
pub fn listener_method(
    cell: &RefCell<Option<TcpListener>>,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<Value, Signal> {
    let label = format!("TcpListener.{}", name);
    match name {
        "accept" => {
            arg_count(&label, args, 0, 0, span)?;
            let accepted = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string("TcpListener.accept: listener is closed"))),
                Some(l) => l.accept(),
            };
            match accepted {
                Ok((stream, _addr)) => Ok(Value::ok(stream_value(stream))),
                Err(e) => Ok(listener_err("TcpListener.accept", &e)),
            }
        }
        "accept_timeout" => {
            arg_count(&label, args, 1, 1, span)?;
            let ms = need_int(&label, &args[0], span)?;
            if !(0..=86_400_000).contains(&ms) {
                return Err(Signal::error(
                    format!("`{}` expects a timeout of 0 to 86400000 ms, got {}", label, ms),
                    Some(span),
                ));
            }
            let deadline = Instant::now() + Duration::from_millis(ms as u64);
            loop {
                let attempt = {
                    let borrow = cell.borrow();
                    let Some(l) = borrow.as_ref() else {
                        return Ok(Value::err(Value::string(
                            "TcpListener.accept_timeout: listener is closed",
                        )));
                    };
                    if let Err(e) = l.set_nonblocking(true) {
                        return Ok(listener_err("TcpListener.accept_timeout", &e));
                    }
                    let r = l.accept();
                    let _ = l.set_nonblocking(false);
                    r
                };
                match attempt {
                    Ok((stream, _addr)) => return Ok(Value::ok(Value::some(stream_value(stream)))),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if Instant::now() >= deadline {
                            return Ok(Value::ok(Value::none()));
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => return Ok(listener_err("TcpListener.accept_timeout", &e)),
                }
            }
        }
        "local_addr" => {
            arg_count(&label, args, 0, 0, span)?;
            let addr = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string("TcpListener.local_addr: listener is closed"))),
                Some(l) => l.local_addr(),
            };
            match addr {
                Ok(a) => Ok(Value::ok(Value::string(a.to_string()))),
                Err(e) => Ok(listener_err("TcpListener.local_addr", &e)),
            }
        }
        "port" => {
            arg_count(&label, args, 0, 0, span)?;
            let addr = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string("TcpListener.port: listener is closed"))),
                Some(l) => l.local_addr(),
            };
            match addr {
                Ok(a) => Ok(Value::ok(Value::Int(a.port() as i64))),
                Err(e) => Ok(listener_err("TcpListener.port", &e)),
            }
        }
        "set_nonblocking" => {
            arg_count(&label, args, 1, 1, span)?;
            let on = need_bool(&label, &args[0], span)?;
            let res = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string("TcpListener.set_nonblocking: listener is closed"))),
                Some(l) => l.set_nonblocking(on),
            };
            match res {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(listener_err("TcpListener.set_nonblocking", &e)),
            }
        }
        "close" => {
            arg_count(&label, args, 0, 0, span)?;
            *cell.borrow_mut() = None;
            Ok(Value::Unit)
        }
        "is_closed" => {
            arg_count(&label, args, 0, 0, span)?;
            Ok(Value::Bool(cell.borrow().is_none()))
        }
        _ => Err(Signal::error(
            format!(
                "TcpListener has no method `{}`; available: accept, accept_timeout, local_addr, port, set_nonblocking, close, is_closed",
                name
            ),
            Some(span),
        )),
    }
}

/// Methods of `TcpStream`:
/// `read(n)`, `read_bytes(n)`, `read_line()`, `read_all(max)`, `write(s)`,
/// `write_all(s)`, `write_bytes(list)`, `shutdown()`, `close()`,
/// `peer_addr()`, `local_addr()`, `set_read_timeout(ms)`,
/// `set_write_timeout(ms)`, `set_nodelay(bool)`, `is_closed()`.
#[cfg(not(target_arch = "wasm32"))]
pub fn stream_method(
    cell: &RefCell<crate::native::TcpStreamState>,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<Value, Signal> {
    let label = format!("TcpStream.{}", name);
    match name {
        "read" | "read_bytes" => {
            arg_count(&label, args, 1, 1, span)?;
            let n = need_int(&label, &args[0], span)?;
            if n < 0 {
                return Err(Signal::error(
                    format!("`{}` expects a non-negative byte count, got {}", label, n),
                    Some(span),
                ));
            }
            let n = (n as usize).min(MAX_READ);
            match read_up_to(cell, n) {
                Ok(bytes) => {
                    if name == "read_bytes" {
                        Ok(Value::ok(crate::crypto::bytes_value(&bytes)))
                    } else {
                        Ok(Value::ok(Value::string(
                            String::from_utf8_lossy(&bytes).into_owned(),
                        )))
                    }
                }
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "read_line" => {
            arg_count(&label, args, 0, 0, span)?;
            match read_line(cell) {
                Ok(line) => Ok(Value::ok(Value::string(line))),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "read_all" => {
            arg_count(&label, args, 1, 1, span)?;
            let max = need_int(&label, &args[0], span)?;
            if max < 0 {
                return Err(Signal::error(
                    format!("`{}` expects a non-negative byte limit, got {}", label, max),
                    Some(span),
                ));
            }
            let max = (max as usize).min(MAX_READ);
            match read_up_to(cell, max) {
                Ok(bytes) => Ok(Value::ok(Value::string(
                    String::from_utf8_lossy(&bytes).into_owned(),
                ))),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "write" => {
            arg_count(&label, args, 1, 1, span)?;
            let data = need_bytes(&label, &args[0], span)?;
            let res = with_stream(cell, |s| s.write(&data));
            match res {
                Ok(Ok(n)) => Ok(Value::ok(Value::Int(n as i64))),
                Ok(Err(e)) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
                Err(msg) => Ok(Value::err(Value::string(format!("{}: {}", label, msg)))),
            }
        }
        "write_all" | "write_bytes" => {
            arg_count(&label, args, 1, 1, span)?;
            let data = need_bytes(&label, &args[0], span)?;
            let res = with_stream(cell, |s| s.write_all(&data));
            match res {
                Ok(Ok(())) => Ok(Value::ok(Value::Unit)),
                Ok(Err(e)) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
                Err(msg) => Ok(Value::err(Value::string(format!("{}: {}", label, msg)))),
            }
        }
        "shutdown" => {
            arg_count(&label, args, 0, 0, span)?;
            let res = with_stream(cell, |s| s.shutdown(Shutdown::Both));
            match res {
                Ok(Ok(())) => Ok(Value::ok(Value::Unit)),
                Ok(Err(e)) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
                Err(msg) => Ok(Value::err(Value::string(format!("{}: {}", label, msg)))),
            }
        }
        "close" => {
            arg_count(&label, args, 0, 0, span)?;
            let mut state = cell.borrow_mut();
            state.stream = None;
            state.buf.clear();
            Ok(Value::Unit)
        }
        "is_closed" => {
            arg_count(&label, args, 0, 0, span)?;
            Ok(Value::Bool(cell.borrow().stream.is_none()))
        }
        "peer_addr" | "local_addr" => {
            arg_count(&label, args, 0, 0, span)?;
            let res = {
                let state = cell.borrow();
                match state.stream.as_ref() {
                    None => return Ok(Value::err(Value::string(format!("{}: stream is closed", label)))),
                    Some(s) => {
                        if name == "peer_addr" {
                            s.peer_addr()
                        } else {
                            s.local_addr()
                        }
                    }
                }
            };
            match res {
                Ok(a) => Ok(Value::ok(Value::string(a.to_string()))),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "set_read_timeout" | "set_write_timeout" => {
            arg_count(&label, args, 1, 1, span)?;
            let ms = need_int(&label, &args[0], span)?;
            if !(0..=86_400_000).contains(&ms) {
                return Err(Signal::error(
                    format!("`{}` expects 0 to 86400000 ms (0 disables the timeout), got {}", label, ms),
                    Some(span),
                ));
            }
            let dur = if ms == 0 {
                None
            } else {
                Some(Duration::from_millis(ms as u64))
            };
            let res = {
                let state = cell.borrow();
                match state.stream.as_ref() {
                    None => return Ok(Value::err(Value::string(format!("{}: stream is closed", label)))),
                    Some(s) => {
                        if name == "set_read_timeout" {
                            s.set_read_timeout(dur)
                        } else {
                            s.set_write_timeout(dur)
                        }
                    }
                }
            };
            match res {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "set_nodelay" => {
            arg_count(&label, args, 1, 1, span)?;
            let on = need_bool(&label, &args[0], span)?;
            let res = with_stream(cell, |s| s.set_nodelay(on));
            match res {
                Ok(Ok(())) => Ok(Value::ok(Value::Unit)),
                Ok(Err(e)) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
                Err(msg) => Ok(Value::err(Value::string(format!("{}: {}", label, msg)))),
            }
        }
        _ => Err(Signal::error(
            format!(
                "TcpStream has no method `{}`; available: read, read_bytes, read_line, read_all, write, write_all, write_bytes, shutdown, close, peer_addr, local_addr, set_read_timeout, set_write_timeout, set_nodelay, is_closed",
                name
            ),
            Some(span),
        )),
    }
}

/// Methods of `UdpSocket`: `send_to(data, addr)`, `recv_from(max)`,
/// `local_addr()`, `set_read_timeout(ms)`, `close()`, `is_closed()`.
/// `recv_from` returns `Result<Datagram, String>` where `Datagram` has the
/// fields `data` (lossy UTF-8 text), `bytes` (`List<Int>`) and `addr`.
#[cfg(not(target_arch = "wasm32"))]
pub fn udp_method(
    cell: &RefCell<Option<UdpSocket>>,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<Value, Signal> {
    let label = format!("UdpSocket.{}", name);
    match name {
        "send_to" => {
            arg_count(&label, args, 2, 2, span)?;
            let data = need_bytes(&label, &args[0], span)?;
            let addr = need_str(&label, &args[1], span)?;
            let res = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string(format!("{}: socket is closed", label)))),
                Some(u) => u.send_to(&data, &*addr),
            };
            match res {
                Ok(n) => Ok(Value::ok(Value::Int(n as i64))),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "recv_from" => {
            arg_count(&label, args, 1, 1, span)?;
            let max = need_int(&label, &args[0], span)?;
            if !(1..=65536).contains(&max) {
                return Err(Signal::error(
                    format!("`{}` expects a buffer size of 1 to 65536 bytes, got {}", label, max),
                    Some(span),
                ));
            }
            let mut buf = vec![0u8; max as usize];
            let res = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string(format!("{}: socket is closed", label)))),
                Some(u) => u.recv_from(&mut buf),
            };
            match res {
                Ok((n, from)) => {
                    let bytes = &buf[..n];
                    Ok(Value::ok(crate::native::native_struct(
                        "Datagram",
                        vec![
                            (
                                "data",
                                Value::string(String::from_utf8_lossy(bytes).into_owned()),
                            ),
                            ("bytes", crate::crypto::bytes_value(bytes)),
                            ("addr", Value::string(from.to_string())),
                        ],
                    )))
                }
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "local_addr" => {
            arg_count(&label, args, 0, 0, span)?;
            let res = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string(format!("{}: socket is closed", label)))),
                Some(u) => u.local_addr(),
            };
            match res {
                Ok(a) => Ok(Value::ok(Value::string(a.to_string()))),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "set_read_timeout" => {
            arg_count(&label, args, 1, 1, span)?;
            let ms = need_int(&label, &args[0], span)?;
            if !(0..=86_400_000).contains(&ms) {
                return Err(Signal::error(
                    format!("`{}` expects 0 to 86400000 ms (0 disables the timeout), got {}", label, ms),
                    Some(span),
                ));
            }
            let dur = if ms == 0 {
                None
            } else {
                Some(Duration::from_millis(ms as u64))
            };
            let res = match cell.borrow().as_ref() {
                None => return Ok(Value::err(Value::string(format!("{}: socket is closed", label)))),
                Some(u) => u.set_read_timeout(dur),
            };
            match res {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(Value::err(Value::string(format!("{}: {}", label, e)))),
            }
        }
        "close" => {
            arg_count(&label, args, 0, 0, span)?;
            *cell.borrow_mut() = None;
            Ok(Value::Unit)
        }
        "is_closed" => {
            arg_count(&label, args, 0, 0, span)?;
            Ok(Value::Bool(cell.borrow().is_none()))
        }
        _ => Err(Signal::error(
            format!(
                "UdpSocket has no method `{}`; available: send_to, recv_from, local_addr, set_read_timeout, close, is_closed",
                name
            ),
            Some(span),
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn with_stream<R>(
    cell: &RefCell<crate::native::TcpStreamState>,
    f: impl FnOnce(&mut TcpStream) -> R,
) -> Result<R, &'static str> {
    let mut state = cell.borrow_mut();
    match state.stream.as_mut() {
        Some(s) => Ok(f(s)),
        None => Err("stream is closed"),
    }
}

/// Reads up to `n` bytes, first draining the read-ahead buffer.
#[cfg(not(target_arch = "wasm32"))]
fn read_up_to(
    cell: &RefCell<crate::native::TcpStreamState>,
    n: usize,
) -> Result<Vec<u8>, String> {
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut state = cell.borrow_mut();
    let state = &mut *state;
    if !state.buf.is_empty() {
        let take = state.buf.len().min(n);
        let out: Vec<u8> = state.buf.drain(..take).collect();
        return Ok(out);
    }
    let Some(stream) = state.stream.as_mut() else {
        return Err("stream is closed".to_string());
    };
    let mut buf = vec![0u8; n];
    loop {
        match stream.read(&mut buf) {
            Ok(read) => {
                buf.truncate(read);
                return Ok(buf);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Reads one line (without the trailing `\n` or `\r\n`); returns an empty
/// string at end of stream.
#[cfg(not(target_arch = "wasm32"))]
fn read_line(cell: &RefCell<crate::native::TcpStreamState>) -> Result<String, String> {
    let mut state = cell.borrow_mut();
    let state = &mut *state;
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(pos) = state.buf.iter().position(|b| *b == b'\n') {
            let mut line: Vec<u8> = state.buf.drain(..=pos).collect();
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(String::from_utf8_lossy(&line).into_owned());
        }
        if state.buf.len() > MAX_LINE {
            return Err(format!("line is longer than {} bytes", MAX_LINE));
        }
        let Some(stream) = state.stream.as_mut() else {
            if state.buf.is_empty() {
                return Err("stream is closed".to_string());
            }
            let line: Vec<u8> = state.buf.drain(..).collect();
            return Ok(String::from_utf8_lossy(&line).into_owned());
        };
        match stream.read(&mut chunk) {
            Ok(0) => {
                if state.buf.is_empty() {
                    return Ok(String::new());
                }
                let line: Vec<u8> = state.buf.drain(..).collect();
                return Ok(String::from_utf8_lossy(&line).into_owned());
            }
            Ok(n) => state.buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}
