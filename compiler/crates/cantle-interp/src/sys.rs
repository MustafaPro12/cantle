//! `std.sys`: low-level operating-system access for systems programming, plus
//! the filesystem, I/O, time, environment and process helpers that complete
//! `std.fs`, `std.io`, `std.time`, `std.env` and `std.process`.
//!
//! `std.sys.syscall` performs a raw Linux system call (x86_64 and aarch64)
//! and returns the raw kernel result: non-negative values are results, negative
//! values are `-errno`. The `mmap`/`munmap`/`mprotect`/`fork`/`exec`/
//! `waitpid`/`getpid`/`kill` wrappers call the C library on Unix systems and
//! report failures as `Err(message)`. On other platforms they return a clear
//! "not supported on this platform" error.

use std::io::{Read, Write};

use cantle_diag::Span;

use crate::error::Signal;
use crate::native::{
    arg_count, need_bytes, need_int, need_list, need_str, need_string_map, string_map,
};
use crate::value::Value;

/// Canonical built-in names provided by this module (`std.sys.*`).
pub const SYS_FNS: &[&str] = &[
    "std.sys.syscall",
    "std.sys.mmap",
    "std.sys.munmap",
    "std.sys.mprotect",
    "std.sys.fork",
    "std.sys.exec",
    "std.sys.waitpid",
    "std.sys.exit_status",
    "std.sys.getpid",
    "std.sys.getuid",
    "std.sys.geteuid",
    "std.sys.kill",
    "std.sys.strerror",
];

/// Additional `std.fs.*` functions.
pub const FS_FNS: &[&str] = &[
    "std.fs.list_dir",
    "std.fs.remove",
    "std.fs.remove_dir_all",
    "std.fs.create_dir",
    "std.fs.create_dir_all",
    "std.fs.rename",
    "std.fs.copy",
    "std.fs.metadata",
    "std.fs.size",
    "std.fs.read_bytes",
    "std.fs.write_bytes",
];

/// Additional `std.io.*` functions.
pub const IO_FNS: &[&str] = &[
    "std.io.flush",
    "std.io.eprint",
    "std.io.read_stdin_bytes",
];

/// Additional `std.time.*` functions.
pub const TIME_FNS: &[&str] = &["std.time.sleep_ms"];

/// Additional `std.env.*` functions.
pub const ENV_FNS: &[&str] = &["std.env.set_var", "std.env.remove_var", "std.env.vars"];

/// Additional `std.process.*` functions.
pub const PROCESS_FNS: &[&str] = &["std.process.run", "std.process.run_with_env"];

/// Platform constants exposed as `std.sys.*` constants.
pub fn consts() -> Vec<(&'static str, i64)> {
    #[allow(unused_mut)]
    let mut out = vec![
        ("std.sys.PROT_NONE", 0),
        ("std.sys.PROT_READ", 1),
        ("std.sys.PROT_WRITE", 2),
        ("std.sys.PROT_EXEC", 4),
        ("std.sys.MAP_SHARED", 1),
        ("std.sys.MAP_PRIVATE", 2),
        ("std.sys.MAP_FIXED", 0x10),
        ("std.sys.SIGHUP", 1),
        ("std.sys.SIGINT", 2),
        ("std.sys.SIGKILL", 9),
        ("std.sys.SIGTERM", 15),
        ("std.sys.O_RDONLY", 0),
        ("std.sys.O_WRONLY", 1),
        ("std.sys.O_RDWR", 2),
    ];
    #[cfg(target_os = "linux")]
    {
        out.push(("std.sys.MAP_ANONYMOUS", 0x20));
        out.push(("std.sys.O_CREAT", 0x40));
        out.push(("std.sys.O_TRUNC", 0x200));
        out.push(("std.sys.O_APPEND", 0x400));
        out.push(("std.sys.SIGUSR1", 10));
        out.push(("std.sys.SIGUSR2", 12));
    }
    #[cfg(target_os = "macos")]
    {
        out.push(("std.sys.MAP_ANONYMOUS", 0x1000));
        out.push(("std.sys.O_CREAT", 0x200));
        out.push(("std.sys.O_TRUNC", 0x400));
        out.push(("std.sys.O_APPEND", 0x8));
        out.push(("std.sys.SIGUSR1", 30));
        out.push(("std.sys.SIGUSR2", 31));
    }
    out
}

/// Dispatches a `std.sys.*` call.
pub fn call(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.sys.syscall" => {
            arg_count(name, args, 1, 7, span)?;
            let nr = need_int(name, &args[0], span)?;
            let mut a = [0i64; 6];
            for (i, slot) in a.iter_mut().enumerate() {
                if let Some(v) = args.get(i + 1) {
                    *slot = need_int(name, v, span)?;
                }
            }
            match raw_syscall(nr, a) {
                Some(ret) => Ok(Value::Int(ret)),
                None => Err(Signal::error(
                    "`std.sys.syscall` is only supported on Linux (x86_64 and aarch64); use the mmap/fork/exec/waitpid wrappers on other platforms",
                    Some(span),
                )),
            }
        }
        "std.sys.mmap" => {
            arg_count(name, args, 6, 6, span)?;
            let addr = need_int(name, &args[0], span)?;
            let len = need_int(name, &args[1], span)?;
            let prot = need_int(name, &args[2], span)?;
            let flags = need_int(name, &args[3], span)?;
            let fd = need_int(name, &args[4], span)?;
            let offset = need_int(name, &args[5], span)?;
            if len <= 0 {
                return Ok(Value::err(Value::string("mmap: length must be positive")));
            }
            match os_mmap(addr, len as usize, prot as i32, flags as i32, fd as i32, offset) {
                Ok(p) => Ok(Value::ok(Value::Int(p))),
                Err(e) => Ok(Value::err(Value::string(format!("mmap: {}", e)))),
            }
        }
        "std.sys.munmap" => {
            arg_count(name, args, 2, 2, span)?;
            let addr = need_int(name, &args[0], span)?;
            let len = need_int(name, &args[1], span)?;
            if len <= 0 {
                return Ok(Value::err(Value::string("munmap: length must be positive")));
            }
            match os_munmap(addr, len as usize) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(Value::err(Value::string(format!("munmap: {}", e)))),
            }
        }
        "std.sys.mprotect" => {
            arg_count(name, args, 3, 3, span)?;
            let addr = need_int(name, &args[0], span)?;
            let len = need_int(name, &args[1], span)?;
            let prot = need_int(name, &args[2], span)?;
            if len <= 0 {
                return Ok(Value::err(Value::string("mprotect: length must be positive")));
            }
            match os_mprotect(addr, len as usize, prot as i32) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(Value::err(Value::string(format!("mprotect: {}", e)))),
            }
        }
        "std.sys.fork" => {
            arg_count(name, args, 0, 0, span)?;
            match os_fork() {
                Ok(pid) => Ok(Value::ok(Value::Int(pid as i64))),
                Err(e) => Ok(Value::err(Value::string(format!("fork: {}", e)))),
            }
        }
        "std.sys.exec" => {
            arg_count(name, args, 2, 3, span)?;
            let path = need_str(name, &args[0], span)?;
            let argv_items = need_list(name, &args[1], span)?;
            let mut argv: Vec<String> = Vec::with_capacity(argv_items.len());
            for item in argv_items.iter() {
                argv.push(need_str(name, item, span)?.to_string());
            }
            let envp = if args.len() == 3 {
                let items = need_list(name, &args[2], span)?;
                let mut out = Vec::with_capacity(items.len());
                for item in items.iter() {
                    out.push(need_str(name, item, span)?.to_string());
                }
                Some(out)
            } else {
                None
            };
            match os_exec(&path, &argv, envp.as_deref()) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(Value::err(Value::string(format!("exec {}: {}", path, e)))),
            }
        }
        "std.sys.waitpid" => {
            arg_count(name, args, 1, 1, span)?;
            let pid = need_int(name, &args[0], span)?;
            match os_waitpid(pid as i32) {
                Ok(status) => Ok(Value::ok(Value::Int(status as i64))),
                Err(e) => Ok(Value::err(Value::string(format!("waitpid: {}", e)))),
            }
        }
        "std.sys.exit_status" => {
            arg_count(name, args, 1, 1, span)?;
            let status = need_int(name, &args[0], span)?;
            Ok(Value::Int(decode_exit_status(status as i32)))
        }
        // A wasm module has no process id of its own; report it instead of trapping.
        "std.sys.getpid" if cfg!(target_arch = "wasm32") => Err(Signal::error(
            format!("`{}` is not supported on this platform", name),
            Some(span),
        )),
        "std.sys.getpid" => {
            arg_count(name, args, 0, 0, span)?;
            Ok(Value::Int(std::process::id() as i64))
        }
        "std.sys.getuid" | "std.sys.geteuid" => {
            arg_count(name, args, 0, 0, span)?;
            match os_uid(name == "std.sys.geteuid") {
                Some(uid) => Ok(Value::Int(uid as i64)),
                None => Err(Signal::error(
                    format!("`{}` is not supported on this platform", name),
                    Some(span),
                )),
            }
        }
        "std.sys.kill" => {
            arg_count(name, args, 2, 2, span)?;
            let pid = need_int(name, &args[0], span)?;
            let sig = need_int(name, &args[1], span)?;
            match os_kill(pid as i32, sig as i32) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(Value::err(Value::string(format!("kill({}, {}): {}", pid, sig, e)))),
            }
        }
        "std.sys.strerror" => {
            arg_count(name, args, 1, 1, span)?;
            let code = need_int(name, &args[0], span)?;
            if !(0..=4095).contains(&code) {
                return Err(Signal::error(
                    format!("`std.sys.strerror` expects an errno in 0..=4095, got {}", code),
                    Some(span),
                ));
            }
            let text = std::io::Error::from_raw_os_error(code as i32).to_string();
            let cleaned = match text.rfind(" (os error ") {
                Some(pos) => text[..pos].to_string(),
                None => text,
            };
            Ok(Value::string(cleaned))
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

/// Decodes a raw `waitpid` status into an exit code (or `128 + signal`).
pub fn decode_exit_status(status: i32) -> i64 {
    #[cfg(unix)]
    {
        let sig = status & 0x7f;
        if sig == 0 {
            ((status >> 8) & 0xff) as i64
        } else if sig != 0x7f {
            (128 + sig) as i64
        } else {
            ((status >> 8) & 0xff) as i64
        }
    }
    #[cfg(not(unix))]
    {
        status as i64
    }
}

// ---------------------------------------------------------------------------
// raw syscalls (Linux)
// ---------------------------------------------------------------------------

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn raw_syscall(nr: i64, a: [i64; 6]) -> Option<i64> {
    let ret: i64;
    unsafe {
        std::arch::asm!(
            "svc 0",
            in("x8") nr,
            inlateout("x0") a[0] => ret,
            in("x1") a[1],
            in("x2") a[2],
            in("x3") a[3],
            in("x4") a[4],
            in("x5") a[5],
            options(nostack)
        );
    }
    Some(ret)
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn raw_syscall(nr: i64, a: [i64; 6]) -> Option<i64> {
    let ret: i64;
    unsafe {
        std::arch::asm!(
            "syscall",
            inlateout("rax") nr => ret,
            in("rdi") a[0],
            in("rsi") a[1],
            in("rdx") a[2],
            in("r10") a[3],
            in("r8") a[4],
            in("r9") a[5],
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
    }
    Some(ret)
}

#[cfg(not(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64"))))]
fn raw_syscall(_nr: i64, _a: [i64; 6]) -> Option<i64> {
    None
}

// ---------------------------------------------------------------------------
// libc wrappers (Unix)
// ---------------------------------------------------------------------------

#[cfg(unix)]
mod unix {
    use std::ffi::CString;
    use std::io;
    use std::os::raw::{c_char, c_int, c_long, c_void};

    extern "C" {
        fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> c_int;
        fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
        fn fork() -> c_int;
        fn execv(path: *const c_char, argv: *const *const c_char) -> c_int;
        fn execve(
            path: *const c_char,
            argv: *const *const c_char,
            envp: *const *const c_char,
        ) -> c_int;
        fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
        fn kill(pid: c_int, sig: c_int) -> c_int;
        fn getuid() -> u32;
        fn geteuid() -> u32;
    }

    pub fn mmap_raw(addr: i64, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> Result<i64, String> {
        let p = unsafe {
            mmap(
                addr as usize as *mut c_void,
                len,
                prot,
                flags,
                fd,
                offset as c_long as i64,
            )
        };
        if p as isize == -1 {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(p as isize as i64)
        }
    }

    pub fn munmap_raw(addr: i64, len: usize) -> Result<(), String> {
        let r = unsafe { munmap(addr as usize as *mut c_void, len) };
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().to_string())
        }
    }

    pub fn mprotect_raw(addr: i64, len: usize, prot: i32) -> Result<(), String> {
        let r = unsafe { mprotect(addr as usize as *mut c_void, len, prot) };
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().to_string())
        }
    }

    pub fn fork_raw() -> Result<i32, String> {
        let r = unsafe { fork() };
        if r < 0 {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(r)
        }
    }

    fn c_strings(items: &[String]) -> Result<Vec<CString>, String> {
        let mut out = Vec::with_capacity(items.len());
        for s in items {
            match CString::new(s.as_str()) {
                Ok(c) => out.push(c),
                Err(_) => return Err(format!("argument `{}` contains an interior NUL byte", s)),
            }
        }
        Ok(out)
    }

    pub fn exec_raw(path: &str, argv: &[String], envp: Option<&[String]>) -> Result<(), String> {
        let path_c = CString::new(path).map_err(|_| "path contains an interior NUL byte".to_string())?;
        let mut args: Vec<CString> = Vec::with_capacity(argv.len() + 1);
        args.push(path_c.clone());
        args.extend(c_strings(argv)?);
        let mut arg_ptrs: Vec<*const c_char> = args.iter().map(|s| s.as_ptr()).collect();
        arg_ptrs.push(std::ptr::null());
        let rc = match envp {
            None => unsafe { execv(path_c.as_ptr(), arg_ptrs.as_ptr()) },
            Some(env) => {
                let env_c = c_strings(env)?;
                let mut env_ptrs: Vec<*const c_char> = env_c.iter().map(|s| s.as_ptr()).collect();
                env_ptrs.push(std::ptr::null());
                unsafe { execve(path_c.as_ptr(), arg_ptrs.as_ptr(), env_ptrs.as_ptr()) }
            }
        };
        if rc == -1 {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(())
        }
    }

    pub fn waitpid_raw(pid: i32) -> Result<i32, String> {
        let mut status: c_int = 0;
        loop {
            let r = unsafe { waitpid(pid, &mut status as *mut c_int, 0) };
            if r == -1 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e.to_string());
            }
            return Ok(status);
        }
    }

    pub fn kill_raw(pid: i32, sig: i32) -> Result<(), String> {
        let r = unsafe { kill(pid, sig) };
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().to_string())
        }
    }

    pub fn uid(effective: bool) -> u32 {
        unsafe {
            if effective {
                geteuid()
            } else {
                getuid()
            }
        }
    }
}

#[cfg(unix)]
fn os_mmap(addr: i64, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> Result<i64, String> {
    unix::mmap_raw(addr, len, prot, flags, fd, offset)
}

#[cfg(unix)]
fn os_munmap(addr: i64, len: usize) -> Result<(), String> {
    unix::munmap_raw(addr, len)
}

#[cfg(unix)]
fn os_mprotect(addr: i64, len: usize, prot: i32) -> Result<(), String> {
    unix::mprotect_raw(addr, len, prot)
}

#[cfg(unix)]
fn os_fork() -> Result<i32, String> {
    unix::fork_raw()
}

#[cfg(unix)]
fn os_exec(path: &str, argv: &[String], envp: Option<&[String]>) -> Result<(), String> {
    unix::exec_raw(path, argv, envp)
}

#[cfg(unix)]
fn os_waitpid(pid: i32) -> Result<i32, String> {
    unix::waitpid_raw(pid)
}

#[cfg(unix)]
fn os_kill(pid: i32, sig: i32) -> Result<(), String> {
    unix::kill_raw(pid, sig)
}

#[cfg(unix)]
fn os_uid(effective: bool) -> Option<u32> {
    Some(unix::uid(effective))
}

// ---------------------------------------------------------------------------
// Windows virtual memory (VirtualAlloc / VirtualFree / VirtualProtect)
// ---------------------------------------------------------------------------
#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn VirtualAlloc(addr: *mut c_void, size: usize, alloc_type: u32, protect: u32) -> *mut c_void;
        fn VirtualFree(addr: *mut c_void, size: usize, free_type: u32) -> i32;
        fn VirtualProtect(addr: *mut c_void, size: usize, new_protect: u32, old: *mut u32) -> i32;
        fn GetLastError() -> u32;
    }
    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const MEM_RELEASE: u32 = 0x8000;
    const PAGE_NOACCESS: u32 = 0x01;
    const PAGE_READONLY: u32 = 0x02;
    const PAGE_READWRITE: u32 = 0x04;
    const PAGE_EXECUTE: u32 = 0x10;
    const PAGE_EXECUTE_READ: u32 = 0x20;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    fn last_error() -> String {
        format!("Windows error {}", unsafe { GetLastError() })
    }
    /// Maps POSIX protection bits to a Windows page protection.
    fn protect(prot: i32) -> u32 {
        let r = prot & 1 != 0;
        let w = prot & 2 != 0;
        let x = prot & 4 != 0;
        match (r, w, x) {
            (false, _, false) => PAGE_NOACCESS,
            (true, false, false) => PAGE_READONLY,
            (true, true, false) => PAGE_READWRITE,
            (false, _, true) => PAGE_EXECUTE,
            (true, false, true) => PAGE_EXECUTE_READ,
            (true, true, true) => PAGE_EXECUTE_READWRITE,
        }
    }
    pub fn mmap(addr: i64, len: usize, prot: i32, _flags: i32, _fd: i32, _offset: i64) -> Result<i64, String> {
        let base = addr as usize as *mut c_void;
        let p = unsafe { VirtualAlloc(base, len, MEM_COMMIT | MEM_RESERVE, protect(prot)) };
        if p.is_null() {
            return Err(last_error());
        }
        Ok(p as usize as i64)
    }
    pub fn munmap(addr: i64, _len: usize) -> Result<(), String> {
        let ok = unsafe { VirtualFree(addr as usize as *mut c_void, 0, MEM_RELEASE) };
        if ok == 0 {
            return Err(last_error());
        }
        Ok(())
    }
    pub fn mprotect(addr: i64, len: usize, prot: i32) -> Result<(), String> {
        let mut old = 0u32;
        let ok = unsafe { VirtualProtect(addr as usize as *mut c_void, len, protect(prot), &mut old) };
        if ok == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}
#[cfg(windows)]
fn os_mmap(addr: i64, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> Result<i64, String> {
    win::mmap(addr, len, prot, flags, fd, offset)
}
#[cfg(windows)]
fn os_munmap(addr: i64, len: usize) -> Result<(), String> {
    win::munmap(addr, len)
}
#[cfg(windows)]
fn os_mprotect(addr: i64, len: usize, prot: i32) -> Result<(), String> {
    win::mprotect(addr, len, prot)
}
#[cfg(not(any(unix, windows)))]
fn unsupported<T>() -> Result<T, String> {
    Err("not supported on this platform (Unix and Windows only)".to_string())
}
#[cfg(not(any(unix, windows)))]
fn os_mmap(_: i64, _: usize, _: i32, _: i32, _: i32, _: i64) -> Result<i64, String> {
    unsupported()
}
#[cfg(not(any(unix, windows)))]
fn os_munmap(_: i64, _: usize) -> Result<(), String> {
    unsupported()
}
#[cfg(not(any(unix, windows)))]
fn os_mprotect(_: i64, _: usize, _: i32) -> Result<(), String> {
    unsupported()
}
#[cfg(not(unix))]
fn os_fork() -> Result<i32, String> {
    Err("`std.sys.fork` is not available on Windows; use `std.process.run` to start a program".to_string())
}
#[cfg(not(unix))]
fn os_exec(_: &str, _: &[String], _: Option<&[String]>) -> Result<(), String> {
    Err("`std.sys.exec` is not available on Windows; use `std.process.run` to start a program".to_string())
}
#[cfg(not(unix))]
fn os_waitpid(_: i32) -> Result<i32, String> {
    Err("`std.sys.waitpid` is not available on Windows; `std.process.run` waits for the program itself".to_string())
}
#[cfg(not(unix))]
fn os_kill(_: i32, _: i32) -> Result<(), String> {
    Err("`std.sys.kill` is not available on Windows".to_string())
}
#[cfg(not(unix))]
fn os_uid(_: bool) -> Option<u32> {
    None
}

// ---------------------------------------------------------------------------
// std.fs additions
// ---------------------------------------------------------------------------

fn fs_err(context: &str, e: &std::io::Error) -> Value {
    Value::err(Value::string(format!("{}: {}", context, e)))
}

/// Dispatches the `std.fs.*` additions (`list_dir`, `remove`, ...).
pub fn call_fs(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.fs.list_dir" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::read_dir(&*path) {
                Ok(rd) => {
                    let mut names: Vec<String> = Vec::new();
                    for entry in rd {
                        match entry {
                            Ok(e) => names.push(e.file_name().to_string_lossy().into_owned()),
                            Err(e) => return Ok(fs_err(&format!("cannot read {}: ", path), &e)),
                        }
                    }
                    names.sort();
                    Ok(Value::ok(Value::list(
                        names.into_iter().map(Value::string).collect(),
                    )))
                }
                Err(e) => Ok(fs_err(&format!("cannot list {}", path), &e)),
            }
        }
        "std.fs.remove" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::remove_file(&*path) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(fs_err(&format!("cannot remove {}", path), &e)),
            }
        }
        "std.fs.remove_dir_all" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::remove_dir_all(&*path) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(fs_err(&format!("cannot remove directory {}", path), &e)),
            }
        }
        "std.fs.create_dir" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::create_dir(&*path) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(fs_err(&format!("cannot create directory {}", path), &e)),
            }
        }
        "std.fs.create_dir_all" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::create_dir_all(&*path) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(fs_err(&format!("cannot create directory {}", path), &e)),
            }
        }
        "std.fs.rename" => {
            arg_count(name, args, 2, 2, span)?;
            let from = need_str(name, &args[0], span)?;
            let to = need_str(name, &args[1], span)?;
            match std::fs::rename(&*from, &*to) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(fs_err(&format!("cannot rename {} to {}", from, to), &e)),
            }
        }
        "std.fs.copy" => {
            arg_count(name, args, 2, 2, span)?;
            let from = need_str(name, &args[0], span)?;
            let to = need_str(name, &args[1], span)?;
            match std::fs::copy(&*from, &*to) {
                Ok(n) => Ok(Value::ok(Value::Int(n as i64))),
                Err(e) => Ok(fs_err(&format!("cannot copy {} to {}", from, to), &e)),
            }
        }
        "std.fs.metadata" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::metadata(&*path) {
                Ok(m) => {
                    let modified_ms = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    Ok(Value::ok(Value::map(vec![
                        (Value::str("size"), Value::Int(m.len() as i64)),
                        (Value::str("is_file"), Value::Bool(m.is_file())),
                        (Value::str("is_dir"), Value::Bool(m.is_dir())),
                        (Value::str("readonly"), Value::Bool(m.permissions().readonly())),
                        (Value::str("modified_ms"), Value::Int(modified_ms)),
                    ])))
                }
                Err(e) => Ok(fs_err(&format!("cannot read metadata of {}", path), &e)),
            }
        }
        "std.fs.size" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::metadata(&*path) {
                Ok(m) => Ok(Value::ok(Value::Int(m.len() as i64))),
                Err(e) => Ok(fs_err(&format!("cannot read size of {}", path), &e)),
            }
        }
        "std.fs.read_bytes" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::read(&*path) {
                Ok(bytes) => Ok(Value::ok(crate::crypto::bytes_value(&bytes))),
                Err(e) => Ok(fs_err(&format!("cannot read {}", path), &e)),
            }
        }
        "std.fs.write_bytes" => {
            arg_count(name, args, 2, 2, span)?;
            let path = need_str(name, &args[0], span)?;
            let bytes = need_bytes(name, &args[1], span)?;
            match std::fs::write(&*path, &bytes) {
                Ok(()) => Ok(Value::ok(Value::Unit)),
                Err(e) => Ok(fs_err(&format!("cannot write {}", path), &e)),
            }
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

// ---------------------------------------------------------------------------
// std.io / std.time / std.env additions
// ---------------------------------------------------------------------------

/// Dispatches the `std.io.*` additions (`flush`, `eprint`, `read_stdin_bytes`).
pub fn call_io(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.io.flush" => {
            arg_count(name, args, 0, 0, span)?;
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().flush();
            Ok(Value::Unit)
        }
        "std.io.eprint" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            crate::builtins::write_stream(s.as_bytes(), true);
            Ok(Value::Unit)
        }
        "std.io.read_stdin_bytes" => {
            arg_count(name, args, 0, 0, span)?;
            let mut buf = Vec::new();
            match std::io::stdin().read_to_end(&mut buf) {
                Ok(_) => Ok(Value::ok(crate::crypto::bytes_value(&buf))),
                Err(e) => Ok(Value::err(Value::string(format!("cannot read standard input: {}", e)))),
            }
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

/// Dispatches the `std.time.*` additions (`sleep_ms`).
pub fn call_time(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        // A wasm module cannot block the browser's thread; report it instead of trapping.
        "std.time.sleep_ms" if cfg!(target_arch = "wasm32") => Err(Signal::error(
            format!("`{}` is not supported on this platform", name),
            Some(span),
        )),
        "std.time.sleep_ms" => {
            arg_count(name, args, 1, 1, span)?;
            let ms = need_int(name, &args[0], span)?;
            if !(0..=3_600_000).contains(&ms) {
                return Err(Signal::error(
                    format!("`std.time.sleep_ms` expects 0 to 3600000 ms, got {}", ms),
                    Some(span),
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(ms as u64));
            Ok(Value::Unit)
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

/// Dispatches the `std.env.*` additions (`set_var`, `remove_var`, `vars`).
pub fn call_env(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        // A wasm module has no writable environment block; report it instead of trapping.
        "std.env.set_var" | "std.env.remove_var" if cfg!(target_arch = "wasm32") => Err(Signal::error(
            format!("`{}` is not supported on this platform", name),
            Some(span),
        )),
        "std.env.set_var" => {
            arg_count(name, args, 2, 2, span)?;
            let k = need_str(name, &args[0], span)?;
            let v = need_str(name, &args[1], span)?;
            if k.is_empty() || k.contains('=') || k.contains('\0') {
                return Err(Signal::error(
                    format!("`std.env.set_var`: `{}` is not a valid environment variable name", k),
                    Some(span),
                ));
            }
            if v.contains('\0') {
                return Err(Signal::error(
                    "`std.env.set_var`: the value must not contain NUL bytes",
                    Some(span),
                ));
            }
            std::env::set_var(&*k, &*v);
            Ok(Value::Unit)
        }
        "std.env.remove_var" => {
            arg_count(name, args, 1, 1, span)?;
            let k = need_str(name, &args[0], span)?;
            std::env::remove_var(&*k);
            Ok(Value::Unit)
        }
        "std.env.vars" => {
            arg_count(name, args, 0, 0, span)?;
            let mut pairs: Vec<(String, String)> = std::env::vars().collect();
            pairs.sort();
            Ok(string_map(pairs))
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

/// Dispatches the `std.process.*` additions (`run`, `run_with_env`).
pub fn call_process(name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.process.run" | "std.process.run_with_env" => {
            let want_env = name == "std.process.run_with_env";
            let max = if want_env { 3 } else { 2 };
            arg_count(name, args, 2, max, span)?;
            let program = need_str(name, &args[0], span)?;
            let arg_items = need_list(name, &args[1], span)?;
            let mut cmd_args: Vec<String> = Vec::with_capacity(arg_items.len());
            for a in arg_items.iter() {
                cmd_args.push(need_str(name, a, span)?.to_string());
            }
            let mut cmd = std::process::Command::new(&*program);
            cmd.args(&cmd_args);
            if want_env && args.len() == 3 {
                cmd.env_clear();
                for (k, v) in env_pairs(name, &args[2], span)? {
                    cmd.env(k, v);
                }
            }
            match cmd.output() {
                Ok(out) => {
                    let status = out.status.code().unwrap_or(-1) as i64;
                    Ok(Value::ok(crate::native::native_struct(
                        "ProcessOutput",
                        vec![
                            ("status", Value::Int(status)),
                            (
                                "stdout",
                                Value::string(String::from_utf8_lossy(&out.stdout).into_owned()),
                            ),
                            (
                                "stderr",
                                Value::string(String::from_utf8_lossy(&out.stderr).into_owned()),
                            ),
                        ],
                    )))
                }
                Err(e) => Ok(Value::err(Value::string(format!(
                    "cannot run {}: {}",
                    program, e
                )))),
            }
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}


/// Environment for `std.process.run_with_env`: either a `Map<String, String>`
/// or a list of `"KEY=VALUE"` strings (the same shape `std.sys.exec` takes).
fn env_pairs(name: &str, v: &Value, span: Span) -> Result<Vec<(String, String)>, Signal> {
    if let Value::Map(_) = v.deref_ref() {
        return need_string_map(name, v, span);
    }
    let items = need_list(name, v, span)?;
    let mut out = Vec::with_capacity(items.len());
    for item in items.iter() {
        let text = need_str(name, item, span)?;
        let (k, val) = text.split_once('=').ok_or_else(|| {
            Signal::error(
                format!(
                    "`{}` expects entries shaped `KEY=VALUE`, got `{}`",
                    name, text
                ),
                Some(span),
            )
        })?;
        out.push((k.to_string(), val.to_string()));
    }
    Ok(out)
}
