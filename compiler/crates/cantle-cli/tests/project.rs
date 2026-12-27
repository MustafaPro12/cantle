//! End-to-end tests for projects, packages and the REPL.
//!
//! Every test drives the real `cantle` binary in a scratch directory with its
//! own `CANTLE_HOME`, so the user's real cache is never touched. The registry
//! is either the `packages/` directory of this repository (`CANTLE_REGISTRY`)
//! or a registry created by the test itself.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn repo_packages() -> String {
    repo_root()
        .join("packages")
        .to_str()
        .expect("repository path is UTF-8")
        .to_string()
}

/// A scratch directory that is removed when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "cantle-project-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("cannot create the scratch directory");
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, rel: &str) -> PathBuf {
        self.path.join(rel)
    }

    /// Writes `content` to `rel`, creating parent directories as needed.
    fn write(&self, rel: &str, content: &str) {
        let p = self.path.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("cannot create the parent directory");
        }
        fs::write(&p, content).expect("cannot write the scratch file");
    }

    fn home(&self) -> PathBuf {
        let h = self.path.join(".cantle-home");
        fs::create_dir_all(&h).expect("cannot create the scratch CANTLE_HOME");
        h
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn base_command(cwd: &Path, home: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .current_dir(cwd)
        .env("CANTLE_HOME", home)
        .env_remove("CANTLE_REGISTRY")
        .env_remove("CANTLE_TRACE_CALLS");
    cmd
}

/// Runs `cantle` in `cwd` with the given environment and returns its output.
fn cantle_with(cwd: &Path, home: &Path, envs: &[(&str, &str)], args: &[&str]) -> Output {
    let mut cmd = base_command(cwd, home, args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().expect("cannot run cantle")
}

fn cantle(cwd: &Path, home: &Path, args: &[&str]) -> Output {
    cantle_with(cwd, home, &[], args)
}

fn cantle_stdin(cwd: &Path, home: &Path, args: &[&str], input: &str) -> Output {
    let mut child = base_command(cwd, home, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start cantle");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("cannot write to stdin");
    child.wait_with_output().expect("cannot wait for cantle")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn assert_ok(o: &Output, what: &str) {
    assert_eq!(
        code(o),
        0,
        "{} failed\nstdout:\n{}\nstderr:\n{}",
        what,
        stdout(o),
        stderr(o)
    );
}

fn assert_has_line(haystack: &str, line: &str, what: &str) {
    assert!(
        haystack.lines().any(|l| l.trim_end() == line),
        "{}: expected a line `{}` in:\n{}",
        what,
        line,
        haystack
    );
}

fn assert_contains(haystack: &str, needle: &str, what: &str) {
    assert!(
        haystack.contains(needle),
        "{}: expected to find `{}` in:\n{}",
        what,
        needle,
        haystack
    );
}

const MAIN_USES_JSON: &str = "use std.io.println\nuse json\nuse collections\n\nfn main() {\n    let doc = json.parse(\"{{\\\"name\\\":\\\"cantle\\\",\\\"tags\\\":[1,2,3]}}\").unwrap()\n    let name = json.get_string(doc, \"name\").unwrap_or(\"?\")\n    let tags = json.get_array(doc, \"tags\").unwrap_or([])\n    var total = 0\n    for t in tags { total = total + json.as_int(t).unwrap_or(0) }\n    println(\"{name} scores {collections.sum([total, 1])}\")\n}\n";

const TEST_USES_JSON: &str = "use std.test.assert_eq\nuse json\n\ntest \"json parses an array\" {\n    let doc = json.parse(\"[1, 2, 3]\").unwrap()\n    assert_eq(json.as_int(json.index(doc, 2).unwrap_or(doc)).unwrap_or(0), 3)\n}\n";

#[test]
fn new_creates_a_runnable_project() {
    let t = TempDir::new("new");
    let home = t.home();
    let o = cantle(t.path(), &home, &["new", "hello"]);
    assert_ok(&o, "cantle new hello");
    assert_contains(&stdout(&o), "Created package `hello` in ./hello", "new output");

    let proj = t.join("hello");
    assert!(proj.join("Cantle.toml").is_file(), "Cantle.toml must exist");
    assert!(proj.join("src/main.cnt").is_file(), "src/main.cnt must exist");
    assert!(
        proj.join("tests/main_test.cnt").is_file(),
        "tests/main_test.cnt must exist"
    );

    let run = cantle(&proj, &home, &["run"]);
    assert_ok(&run, "cantle run in a fresh project");
    assert_contains(&stdout(&run), "Hello from hello!", "fresh project output");

    let test = cantle(&proj, &home, &["test"]);
    assert_ok(&test, "cantle test in a fresh project");
    assert_contains(&stdout(&test), "1 passed, 0 failed", "fresh project tests");

    let check = cantle(&proj, &home, &["check", "src/main.cnt"]);
    assert_ok(&check, "cantle check on the entry file");
    assert_contains(&stdout(&check), "no errors", "check output");

    // Creating the same project twice is refused.
    let again = cantle(t.path(), &home, &["new", "hello"]);
    assert_eq!(code(&again), 1);
    assert_contains(&stderr(&again), "already exists", "duplicate project");

    // A name that is not a valid package name is a usage error.
    let bad = cantle(t.path(), &home, &["new", "Bad-Name"]);
    assert_eq!(code(&bad), 2);
    assert_contains(&stderr(&bad), "invalid package name", "invalid name");
}

#[test]
fn init_wraps_an_existing_directory() {
    let t = TempDir::new("init");
    let home = t.home();
    t.write(
        "notes_app/src/main.cnt",
        "use std.io.println\n\nfn main() {\n    println(\"custom main\")\n}\n",
    );
    let dir = t.join("notes_app");
    let o = cantle(&dir, &home, &["init"]);
    assert_ok(&o, "cantle init");
    assert_contains(&stdout(&o), "Initialized package `notes_app`", "init output");
    assert!(dir.join("Cantle.toml").is_file(), "Cantle.toml must be created");

    // The existing entry file is kept as it was.
    let run = cantle(&dir, &home, &["run"]);
    assert_ok(&run, "cantle run after init");
    assert_contains(&stdout(&run), "custom main", "existing main is kept");

    let again = cantle(&dir, &home, &["init"]);
    assert_eq!(code(&again), 1);
    assert_contains(&stderr(&again), "already contains a Cantle.toml", "second init");

    let missing = cantle(t.path(), &home, &["init", "no_such_dir"]);
    assert_eq!(code(&missing), 1);
    assert_contains(&stderr(&missing), "is not a directory", "init on a missing directory");
}

#[test]
fn add_install_run_test_update_remove_flow() {
    let t = TempDir::new("flow");
    let home = t.home();
    let reg = repo_packages();
    let envs: &[(&str, &str)] = &[("CANTLE_REGISTRY", reg.as_str())];

    let new = cantle(t.path(), &home, &["new", "demo"]);
    assert_ok(&new, "cantle new demo");
    let proj = t.join("demo");
    fs::write(proj.join("src/main.cnt"), MAIN_USES_JSON).expect("cannot write main.cnt");
    fs::write(proj.join("tests/main_test.cnt"), TEST_USES_JSON).expect("cannot write the test");

    let add = cantle_with(&proj, &home, envs, &["add", "json"]);
    assert_ok(&add, "cantle add json");
    assert_contains(&stdout(&add), "Added `json` ^1.0.0 to Cantle.toml", "add output");
    assert_contains(&stdout(&add), "installed json 1.0.0", "add installs immediately");
    let manifest = fs::read_to_string(proj.join("Cantle.toml")).expect("Cantle.toml");
    assert_contains(&manifest, "json = \"^1.0.0\"", "manifest lists json");

    let add2 = cantle_with(&proj, &home, envs, &["add", "collections"]);
    assert_ok(&add2, "cantle add collections");

    // Installing again reports every package as already cached.
    let install = cantle_with(&proj, &home, envs, &["install"]);
    assert_ok(&install, "cantle install");
    let out = stdout(&install);
    assert_contains(&out, "cached    collections 1.0.0", "second install is a cache hit");
    assert_contains(&out, "cached    json 1.0.0", "second install is a cache hit");
    assert_contains(&out, "Wrote", "install writes the lock file");

    // The global cache holds one directory per package and version.
    let cached = home.join("packages/json/1.0.0/Cantle.toml");
    assert!(cached.is_file(), "json 1.0.0 must be cached in CANTLE_HOME");
    let lock = fs::read_to_string(proj.join("Cantle.lock")).expect("Cantle.lock");
    assert_contains(&lock, "version = 1", "lock format version");
    assert_contains(&lock, "name = \"json\"", "lock lists json");
    assert_contains(&lock, "source = \"registry\"", "lock records the source");
    assert_contains(&lock, "checksum = \"sha256:", "lock records a checksum");

    let run = cantle(&proj, &home, &["run"]);
    assert_ok(&run, "cantle run with dependencies");
    assert_eq!(stdout(&run).trim(), "cantle scores 7");

    let test = cantle(&proj, &home, &["test"]);
    assert_ok(&test, "cantle test with dependencies");
    assert_contains(&stdout(&test), "1 passed, 0 failed", "project tests");

    let check = cantle(&proj, &home, &["check", "src/main.cnt"]);
    assert_ok(&check, "cantle check with dependencies");
    assert_contains(&stdout(&check), "no errors", "check with dependencies");

    let list = cantle(&proj, &home, &["list"]);
    assert_ok(&list, "cantle list");
    let list_out = stdout(&list);
    assert_contains(&list_out, "collections", "list shows collections");
    assert_contains(&list_out, "json", "list shows json");
    assert_contains(&list_out, "installed", "list shows the install state");

    let list_json = cantle(&proj, &home, &["list", "--json"]);
    assert_ok(&list_json, "cantle list --json");
    let lj = stdout(&list_json);
    assert!(lj.trim_start().starts_with('{'), "list --json must print a JSON object: {}", lj);
    assert_contains(&lj, "\"json\"", "list --json names json");

    let update = cantle_with(&proj, &home, envs, &["update"]);
    assert_ok(&update, "cantle update");
    assert_contains(&stdout(&update), "Wrote", "update rewrites the lock file");

    let remove = cantle(&proj, &home, &["remove", "json"]);
    assert_ok(&remove, "cantle remove json");
    assert_contains(&stdout(&remove), "Removed `json`", "remove output");
    let manifest = fs::read_to_string(proj.join("Cantle.toml")).expect("Cantle.toml");
    assert!(!manifest.contains("json ="), "json must be gone from Cantle.toml:\n{}", manifest);
    let lock = fs::read_to_string(proj.join("Cantle.lock")).expect("Cantle.lock");
    assert!(!lock.contains("name = \"json\""), "json must be gone from Cantle.lock:\n{}", lock);
    assert_contains(&lock, "name = \"collections\"", "collections stays locked");

    let install_again = cantle_with(&proj, &home, envs, &["install"]);
    assert_ok(&install_again, "cantle install after remove");
    assert!(!stdout(&install_again).contains("json"), "json is no longer installed");
}

#[test]
fn dependencies_are_required_at_runtime() {
    let t = TempDir::new("missing");
    let home = t.home();
    let new = cantle(t.path(), &home, &["new", "needs"]);
    assert_ok(&new, "cantle new needs");
    let proj = t.join("needs");
    fs::write(
        proj.join("src/main.cnt"),
        "use std.io.println\nuse json\n\nfn main() {\n    println(\"{json.kind_of(json.null())}\")\n}\n",
    )
    .expect("cannot write main.cnt");
    fs::write(
        proj.join("Cantle.toml"),
        "[package]\nname = \"needs\"\nversion = \"0.1.0\"\nentry = \"src/main.cnt\"\n\n[dependencies]\njson = \"^1.0.0\"\n",
    )
    .expect("cannot write Cantle.toml");

    // Nothing is installed yet: running explains what to do.
    let run = cantle(&proj, &home, &["run"]);
    assert_eq!(code(&run), 2, "running with a missing dependency fails");
    let err = stderr(&run);
    assert_contains(&err, "json", "the missing package is named");
    assert_contains(&err, "cantle install", "the error suggests how to fix it");
}

#[test]
fn publish_registers_a_package_in_a_local_registry() {
    let t = TempDir::new("publish");
    let home = t.home();
    t.write("registry/index.json", "{\n  \"schema\": 1,\n  \"packages\": []\n}\n");
    t.write(
        "registry/units/Cantle.toml",
        "[package]\nname = \"units\"\nversion = \"0.1.0\"\nentry = \"src/units.cnt\"\ndescription = \"Tiny unit conversion helpers for the test registry\"\nlicense = \"MIT\"\nauthors = [\"Cantle tests\"]\n",
    );
    t.write(
        "registry/units/src/units.cnt",
        "/// Doubles a number.\npub fn double(n: Int) -> Int { n * 2 }\n\n/// Converts kilometers to whole miles.\npub fn km_to_miles(km: Int) -> Int { (km * 621) / 1000 }\n",
    );
    t.write(
        "registry/units/tests/units_test.cnt",
        "use std.test.assert_eq\nuse units\n\ntest \"double\" {\n    assert_eq(units.double(21), 42)\n}\n",
    );
    let reg = t.join("registry");
    let reg_str = reg.to_str().expect("registry path is UTF-8");

    let publish = cantle(&reg.join("units"), &home, &["publish", "--registry", reg_str]);
    assert_ok(&publish, "cantle publish");
    let out = stdout(&publish);
    assert_contains(&out, "Published units 0.1.0", "publish output");
    assert_contains(&out, "files: 3", "publish lists the packaged files");

    let index = fs::read_to_string(reg.join("index.json")).expect("index.json");
    assert_contains(&index, "\"name\": \"units\"", "index entry name");
    assert_contains(&index, "\"path\": \"units\"", "index entry path");
    assert_contains(&index, "\"checksum\": \"sha256:", "index entry checksum");
    assert_contains(&index, "\"src/units.cnt\"", "index entry files");
    assert_contains(&index, "\"tests/units_test.cnt\"", "index entry files");

    // Publishing again updates the same entry instead of duplicating it.
    let again = cantle(&reg.join("units"), &home, &["publish", "--registry", reg_str]);
    assert_ok(&again, "second publish");
    let index = fs::read_to_string(reg.join("index.json")).expect("index.json");
    assert_eq!(index.matches("\"name\": \"units\"").count(), 1, "one entry per package");

    // A consumer project installs the published package from that registry.
    let new = cantle(t.path(), &home, &["new", "consumer"]);
    assert_ok(&new, "cantle new consumer");
    let proj = t.join("consumer");
    let add = cantle(&proj, &home, &["add", "units", "--registry", reg_str]);
    assert_ok(&add, "cantle add units --registry");
    assert_contains(&stdout(&add), "Added `units` ^0.1.0", "add output");

    fs::write(
        proj.join("src/main.cnt"),
        "use std.io.println\nuse units\n\nfn main() {\n    println(\"{units.double(21)} {units.km_to_miles(10)}\")\n}\n",
    )
    .expect("cannot write main.cnt");
    let run = cantle(&proj, &home, &["run"]);
    assert_ok(&run, "cantle run with a published package");
    assert_eq!(stdout(&run).trim(), "42 6");

    let info = cantle(&proj, &home, &["info", "units", "--registry", reg_str]);
    assert_ok(&info, "cantle info units");
    let info_out = stdout(&info);
    assert_contains(&info_out, "units 0.1.0", "info header");
    assert_contains(&info_out, "this project", "info mentions the project requirement");

    // Publishing a package that is not inside the registry is refused clearly.
    let outside = cantle(&proj, &home, &["publish", "--registry", reg_str]);
    assert_eq!(code(&outside), 1);
    assert_contains(&stderr(&outside), "is not inside the registry directory", "publish outside registry");
}

#[test]
fn search_and_info_read_the_registry() {
    let t = TempDir::new("search");
    let home = t.home();
    let reg = repo_packages();
    let envs: &[(&str, &str)] = &[("CANTLE_REGISTRY", reg.as_str())];

    let search = cantle_with(t.path(), &home, envs, &["search", "json"]);
    assert_ok(&search, "cantle search json");
    let out = stdout(&search);
    assert_contains(&out, "json", "search finds json");
    assert_contains(&out, "1.0.0", "search shows versions");

    let all = cantle_with(t.path(), &home, envs, &["search"]);
    assert_ok(&all, "cantle search without a query");
    let all_out = stdout(&all);
    for name in ["algo", "cli", "collections", "json", "mathx", "random", "strings", "term", "time"] {
        assert_contains(&all_out, name, "the registry lists every shipped package");
    }

    let json_out = cantle_with(t.path(), &home, envs, &["search", "--json", "term"]);
    assert_ok(&json_out, "cantle search --json");
    let text = stdout(&json_out);
    assert!(text.trim_start().starts_with('{'), "search --json prints a JSON object: {}", text);
    assert_contains(&text, "\"registry\"", "search --json names the registry");

    let info = cantle_with(t.path(), &home, envs, &["info", "json"]);
    assert_ok(&info, "cantle info json");
    let info_out = stdout(&info);
    assert_contains(&info_out, "json 1.0.0", "info header");
    assert_contains(&info_out, "tags:", "info lists tags");
    assert_contains(&info_out, "versions: 1.0.0", "info lists versions");

    let info_json = cantle_with(t.path(), &home, envs, &["info", "--json", "json"]);
    assert_ok(&info_json, "cantle info --json");
    let info_json_out = stdout(&info_json);
    assert!(info_json_out.trim_start().starts_with('{'), "info --json prints a JSON object");
    assert_contains(&info_json_out, "\"checksum\"", "info --json includes the checksum");

    let missing = cantle_with(t.path(), &home, envs, &["info", "nope"]);
    assert_eq!(code(&missing), 1);
    assert_contains(&stderr(&missing), "was not found in the registry", "unknown package");

    let bad = cantle_with(t.path(), &home, &[("CANTLE_REGISTRY", "/definitely/not/a/registry")], &["search"]);
    assert_eq!(code(&bad), 1);
    assert_contains(&stderr(&bad), "index.json", "a broken registry path names the missing file");
}

#[test]
fn package_commands_outside_a_project_explain_themselves() {
    let t = TempDir::new("outside");
    let home = t.home();
    for args in [
        vec!["list"],
        vec!["install"],
        vec!["add", "json"],
        vec!["remove", "json"],
        vec!["update"],
    ] {
        let o = cantle(t.path(), &home, &args);
        assert_eq!(code(&o), 1, "`cantle {}` outside a project must fail", args.join(" "));
        let err = stderr(&o);
        assert_contains(&err, "not inside a Cantle project", "error for a missing project");
        assert_contains(&err, "cantle new", "the error suggests how to create a project");
    }
}

#[test]
fn unknown_package_is_reported_clearly() {
    let t = TempDir::new("unknown");
    let home = t.home();
    let reg = repo_packages();
    let envs: &[(&str, &str)] = &[("CANTLE_REGISTRY", reg.as_str())];
    let new = cantle(t.path(), &home, &["new", "wants"]);
    assert_ok(&new, "cantle new wants");
    let proj = t.join("wants");

    let add = cantle_with(&proj, &home, envs, &["add", "nosuchpkg"]);
    assert_eq!(code(&add), 1);
    let err = stderr(&add);
    assert_contains(&err, "nosuchpkg", "the missing name is shown");
    assert_contains(&err, "was not found in the registry", "the error explains the cause");

    // The failed add must not touch the manifest.
    let manifest = fs::read_to_string(proj.join("Cantle.toml")).expect("Cantle.toml");
    assert!(!manifest.contains("nosuchpkg"), "a failed add leaves Cantle.toml alone");

    let remove = cantle(&proj, &home, &["remove", "nosuchpkg"]);
    assert_eq!(code(&remove), 1);
    assert_contains(&stderr(&remove), "not a dependency", "removing an unknown dependency");
}

#[test]
fn project_supports_local_modules() {
    let t = TempDir::new("modules");
    let home = t.home();
    let new = cantle(t.path(), &home, &["new", "greeter"]);
    assert_ok(&new, "cantle new greeter");
    let proj = t.join("greeter");
    fs::create_dir_all(proj.join("src/util")).expect("cannot create src/util");
    fs::write(
        proj.join("src/util/text.cnt"),
        "/// Uppercases a greeting.\npub fn shout(name: String) -> String {\n    \"HELLO, {name.to_uppercase()}!\"\n}\n",
    )
    .expect("cannot write src/util/text.cnt");
    fs::write(
        proj.join("src/greeter.cnt"),
        "// Module that uses another module.\nuse util.text\n\npub fn greet(name: String) -> String {\n    text.shout(name)\n}\n",
    )
    .expect("cannot write src/greeter.cnt");
    fs::write(
        proj.join("src/main.cnt"),
        "use std.io.println\nuse greeter\n\nfn main() {\n    println(greeter.greet(\"cantle\"))\n}\n",
    )
    .expect("cannot write src/main.cnt");

    let run = cantle(&proj, &home, &["run"]);
    assert_ok(&run, "cantle run with local modules");
    assert_eq!(stdout(&run).trim(), "HELLO, CANTLE!");

    let check = cantle(&proj, &home, &["check", "src/main.cnt"]);
    assert_ok(&check, "cantle check with local modules");
    assert_contains(&stdout(&check), "no errors", "check output");

    fs::write(
        proj.join("tests/greeter_test.cnt"),
        "use std.test.assert_eq\nuse greeter\n\ntest \"greet shouts\" {\n    assert_eq(greeter.greet(\"ada\"), \"HELLO, ADA!\")\n}\n",
    )
    .expect("cannot write tests/greeter_test.cnt");
    let test = cantle(&proj, &home, &["test"]);
    assert_ok(&test, "cantle test with local modules");
    let test_out = stdout(&test);
    assert_contains(&test_out, "greet shouts ... ok", "module tests run");
    assert_contains(&test_out, "0 failed", "module tests pass");

    // A missing import is reported with the file that asked for it.
    fs::write(
        proj.join("src/main.cnt"),
        "use missing_module\n\nfn main() {\n}\n",
    )
    .expect("cannot write src/main.cnt");
    let broken = cantle(&proj, &home, &["run"]);
    assert_eq!(code(&broken), 1);
    let err = stderr(&broken);
    assert_contains(&err, "missing_module", "the missing module is named");
    assert_contains(&err, "src/main.cnt", "the importing file is shown");
}

#[test]
fn run_forwards_arguments_to_the_program() {
    let t = TempDir::new("args");
    let home = t.home();
    let new = cantle(t.path(), &home, &["new", "args"]);
    assert_ok(&new, "cantle new args");
    let proj = t.join("args");
    fs::write(
        proj.join("src/main.cnt"),
        "use std.io.println\n\nfn main() {\n    println(\"argc={std.env.args().len()}\")\n}\n",
    )
    .expect("cannot write main.cnt");
    let none = cantle(&proj, &home, &["run"]);
    assert_ok(&none, "cantle run without arguments");
    assert_eq!(stdout(&none).trim(), "argc=0");
    let three = cantle(&proj, &home, &["run", "--", "a", "b", "c"]);
    assert_ok(&three, "cantle run -- a b c");
    assert_eq!(stdout(&three).trim(), "argc=3");
}

#[test]
fn repl_evaluates_statements_and_survives_errors() {
    let t = TempDir::new("repl");
    let home = t.home();
    let o = cantle_stdin(
        t.path(),
        &home,
        &["repl"],
        "1 + 2\nlet x = 5\nx * 2\nfn twice(n: Int) -> Int { n * 2 }\ntwice(x)\n:help\nlet = 1\n1 + 1\n:quit\n",
    );
    assert_ok(&o, "cantle repl");
    let out = stdout(&o);
    assert_has_line(&out, "3", "expressions print their value");
    assert_has_line(&out, "10", "bindings stay available");
    assert_contains(&out, "REPL commands", ":help lists the commands");
    assert_contains(&out, ":load", ":help mentions :load");
    let err = stderr(&o);
    assert_contains(&err, "error[E0023]", "a bad line reports a diagnostic");
    assert_has_line(&out, "2", "the session continues after an error");
    // The broken line is reported with the REPL line number it was typed on.
    assert_contains(&err, "<repl>:7", "diagnostics point at the typed line");

    let env = cantle_stdin(t.path(), &home, &["repl"], ":env\n:quit\n");
    assert_ok(&env, "cantle repl :env");
    let env_out = stdout(&env);
    assert_contains(&env_out, "cwd: ", ":env shows the working directory");
    assert_contains(&env_out, "no Cantle.toml found", ":env reports a missing project");

    let quit = cantle_stdin(t.path(), &home, &["repl"], ":exit\n");
    assert_ok(&quit, "cantle repl :exit");
}

#[test]
fn repl_runtime_errors_point_at_the_typed_line() {
    let t = TempDir::new("replerr");
    let home = t.home();
    let o = cantle_stdin(
        t.path(),
        &home,
        &["repl"],
        "let a = 1\nlet b = a + true\n:quit\n",
    );
    assert_ok(&o, "cantle repl with a runtime error");
    let err = stderr(&o);
    assert_contains(&err, "error:", "a runtime error is reported");
    assert_contains(&err, "<repl>:2", "the error points at the line it was typed on");
    assert_contains(&err, "let b = a + true", "the error shows the source line");
}

#[test]
fn repl_uses_project_modules_when_installed() {
    let t = TempDir::new("replproj");
    let home = t.home();
    let reg = repo_packages();
    let envs: &[(&str, &str)] = &[("CANTLE_REGISTRY", reg.as_str())];
    let new = cantle(t.path(), &home, &["new", "shell"]);
    assert_ok(&new, "cantle new shell");
    let proj = t.join("shell");
    let add = cantle_with(&proj, &home, envs, &["add", "mathx"]);
    assert_ok(&add, "cantle add mathx");

    let o = cantle_stdin(
        &proj,
        &home,
        &["repl"],
        "use mathx\nmathx.gcd(12, 18)\nmathx.is_prime(97)\n:quit\n",
    );
    assert_ok(&o, "cantle repl in a project");
    let out = stdout(&o);
    assert_has_line(&out, "6", "installed packages are importable in the REPL");
    assert_contains(&out, "true", "boolean results are printed");

    // A project whose dependencies are missing still opens a session, with a warning.
    let empty_home = t.join("empty-home");
    fs::create_dir_all(&empty_home).expect("cannot create the empty home");
    let warn = cantle_stdin(&proj, &empty_home, &["repl"], "1 + 1\n:quit\n");
    assert_ok(&warn, "cantle repl with missing dependencies");
    assert_contains(&stderr(&warn), "cantle install", "the warning suggests how to install");
    assert_has_line(&stdout(&warn), "2", "the session still works");
}
#[test]
fn every_command_prints_its_own_help() {
    let t = TempDir::new("help");
    let home = t.home();
    let commands = [
        "run", "eval", "test", "repl", "lex", "parse", "check", "new", "init", "add", "remove",
        "install", "list", "search", "update", "info", "publish",
    ];
    for cmd in commands {
        for flag in ["--help", "-h"] {
            let o = cantle(t.path(), &home, &[cmd, flag]);
            assert_ok(&o, &format!("cantle {} {}", cmd, flag));
            let out = stdout(&o);
            assert_contains(&out, "USAGE", &format!("`cantle {} {}` prints usage", cmd, flag));
            assert_contains(&out, &format!("cantle {}", cmd), &format!("`cantle {}` help names the command", cmd));
            assert!(stderr(&o).is_empty(), "`cantle {} {}` wrote to stderr", cmd, flag);
        }
    }
    // The top-level help lists every command.
    let top = cantle(t.path(), &home, &["--help"]);
    assert_ok(&top, "cantle --help");
    let text = stdout(&top);
    for cmd in commands {
        assert_contains(&text, &format!("    {} ", cmd), &format!("top-level help lists `{}`", cmd));
    }
}
