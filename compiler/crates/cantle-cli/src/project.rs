//! Projects: `Cantle.toml` manifests, `Cantle.lock` lockfiles and the module
//! search environment handed to the interpreter.
//!
//! A project is a directory with a `Cantle.toml`:
//!
//! ```toml
//! [package]
//! name = "hello"
//! version = "0.1.0"
//! entry = "src/main.cnt"
//! description = "My first Cantle program"
//! license = "MIT"
//! authors = ["Your Name"]
//!
//! [dependencies]
//! json = "^1.0.0"
//! text = { path = "../text" }
//! ```
//!
//! `cantle install` resolves the dependencies and writes `Cantle.lock`; the
//! interpreter uses the lockfile to find installed packages when a module
//! writes `use json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cantle_interp::ModuleEnv;

use crate::sha256;
use crate::toml::{self, Doc, Value};

pub const MANIFEST_FILE: &str = "Cantle.toml";
pub const LOCK_FILE: &str = "Cantle.lock";
pub const DEFAULT_ENTRY: &str = "src/main.cnt";

/// A dependency declared in `Cantle.toml`.
#[derive(Clone, Debug, PartialEq)]
pub enum DepSpec {
    /// A version requirement from the registry (`"^1.0.0"`, `"1.2.3"`, `"*"`).
    Registry(String),
    /// A package directory on disk (`{ path = "../text" }`).
    Path(String),
}

impl DepSpec {
    /// Text written into `Cantle.toml`.
    pub fn to_toml(&self) -> String {
        match self {
            DepSpec::Registry(req) => toml::quote(req),
            DepSpec::Path(p) => format!("{{ path = {} }}", toml::quote(p)),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            DepSpec::Registry(req) => req.clone(),
            DepSpec::Path(p) => format!("path:{}", p),
        }
    }
}

/// The `[package]` section of `Cantle.toml` plus its dependencies.
#[derive(Clone, Debug)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub description: Option<String>,
    pub license: Option<String>,
    pub authors: Vec<String>,
    pub dependencies: BTreeMap<String, DepSpec>,
}

impl Manifest {
    /// Parses `Cantle.toml` text.
    pub fn parse(file: &str, text: &str) -> Result<Manifest, String> {
        let doc = Doc::parse(file, text)?;
        let pkg = doc
            .section("package")
            .ok_or_else(|| format!("{}: missing `[package]` section", file))?;
        let name = pkg
            .get_str("name")
            .ok_or_else(|| format!("{}: missing `name` in `[package]`", file))?
            .to_string();
        if !valid_package_name(&name) {
            return Err(format!(
                "{}: invalid package name `{}` (use lowercase letters, digits and `_`, starting with a letter)",
                file, name
            ));
        }
        let version = pkg.get_str("version").unwrap_or("0.1.0").to_string();
        if parse_version(&version).is_none() {
            return Err(format!(
                "{}: invalid version `{}` (expected `MAJOR.MINOR.PATCH`)",
                file, version
            ));
        }
        let entry = pkg.get_str("entry").unwrap_or(DEFAULT_ENTRY).to_string();
        let description = pkg.get_str("description").map(|s| s.to_string());
        let license = pkg.get_str("license").map(|s| s.to_string());
        let authors = pkg
            .get("authors")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let mut dependencies = BTreeMap::new();
        if let Some(deps) = doc.section("dependencies") {
            for (name, value) in &deps.entries {
                if !valid_package_name(name) {
                    return Err(format!(
                        "{}: invalid dependency name `{}` in `[dependencies]`",
                        file, name
                    ));
                }
                match value {
                    Value::Str(req) => {
                        dependencies.insert(name.clone(), DepSpec::Registry(req.clone()));
                    }
                    Value::Table(_) => {
                        let path = value
                            .get("path")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| {
                                format!(
                                    "{}: dependency `{}` must be a version string or `{{ path = \"...\" }}`",
                                    file, name
                                )
                            })?;
                        dependencies.insert(name.clone(), DepSpec::Path(path.to_string()));
                    }
                    _ => {
                        return Err(format!(
                            "{}: dependency `{}` must be a version string or `{{ path = \"...\" }}`",
                            file, name
                        ))
                    }
                }
            }
        }
        Ok(Manifest {
            name,
            version,
            entry,
            description,
            license,
            authors,
            dependencies,
        })
    }

    /// Renders the manifest in canonical form.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("[package]\n");
        out.push_str(&format!("name = {}\n", toml::quote(&self.name)));
        out.push_str(&format!("version = {}\n", toml::quote(&self.version)));
        out.push_str(&format!("entry = {}\n", toml::quote(&self.entry)));
        if let Some(d) = &self.description {
            out.push_str(&format!("description = {}\n", toml::quote(d)));
        }
        if let Some(l) = &self.license {
            out.push_str(&format!("license = {}\n", toml::quote(l)));
        }
        if !self.authors.is_empty() {
            let list: Vec<String> = self.authors.iter().map(|a| toml::quote(a)).collect();
            out.push_str(&format!("authors = [{}]\n", list.join(", ")));
        }
        if self.dependencies.is_empty() {
            out.push_str("\n[dependencies]\n");
        } else {
            out.push_str("\n[dependencies]\n");
            for (name, spec) in &self.dependencies {
                out.push_str(&format!("{} = {}\n", name, spec.to_toml()));
            }
        }
        out
    }

    /// Loads `<dir>/Cantle.toml`.
    pub fn load(dir: &Path) -> Result<Manifest, String> {
        let path = dir.join(MANIFEST_FILE);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read `{}`: {}", path.display(), e))?;
        Manifest::parse(&path.display().to_string(), &text)
    }

    /// Writes `<dir>/Cantle.toml`.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join(MANIFEST_FILE);
        std::fs::write(&path, self.render())
            .map_err(|e| format!("cannot write `{}`: {}", path.display(), e))
    }
}

/// One resolved dependency recorded in `Cantle.lock`.
#[derive(Clone, Debug, PartialEq)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    /// `"registry"` or `"path"`.
    pub source: String,
    pub checksum: String,
    /// Relative path for `path` dependencies.
    pub path: Option<String>,
}

/// The parsed `Cantle.lock` file.
#[derive(Clone, Debug)]
pub struct Lock {
    pub version: u32,
    pub packages: Vec<LockedPackage>,
}

impl Lock {
    pub fn parse(file: &str, text: &str) -> Result<Lock, String> {
        let doc = Doc::parse(file, text)?;
        let version = doc
            .root()
            .get("version")
            .and_then(|v| v.as_int())
            .unwrap_or(1) as u32;
        let mut packages = Vec::new();
        for sec in doc.array_sections("package") {
            let name = sec
                .get_str("name")
                .ok_or_else(|| format!("{}: `[[package]]` entry without `name`", file))?
                .to_string();
            let version = sec
                .get_str("version")
                .ok_or_else(|| format!("{}: package `{}` has no `version`", file, name))?
                .to_string();
            let source = sec.get_str("source").unwrap_or("registry").to_string();
            let checksum = sec.get_str("checksum").unwrap_or("").to_string();
            let path = sec.get_str("path").map(|s| s.to_string());
            packages.push(LockedPackage {
                name,
                version,
                source,
                checksum,
                path,
            });
        }
        Ok(Lock { version, packages })
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("# Generated by `cantle install`. Do not edit by hand.\n");
        out.push_str(&format!("version = {}\n", self.version));
        for p in &self.packages {
            out.push_str("\n[[package]]\n");
            out.push_str(&format!("name = {}\n", toml::quote(&p.name)));
            out.push_str(&format!("version = {}\n", toml::quote(&p.version)));
            out.push_str(&format!("source = {}\n", toml::quote(&p.source)));
            out.push_str(&format!("checksum = {}\n", toml::quote(&p.checksum)));
            if let Some(path) = &p.path {
                out.push_str(&format!("path = {}\n", toml::quote(path)));
            }
        }
        out
    }

    pub fn load(dir: &Path) -> Result<Option<Lock>, String> {
        let path = dir.join(LOCK_FILE);
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read `{}`: {}", path.display(), e))?;
        Ok(Some(Lock::parse(&path.display().to_string(), &text)?))
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join(LOCK_FILE);
        std::fs::write(&path, self.render())
            .map_err(|e| format!("cannot write `{}`: {}", path.display(), e))
    }

    pub fn get(&self, name: &str) -> Option<&LockedPackage> {
        self.packages.iter().find(|p| p.name == name)
    }
}

/// A loaded project: root directory, manifest and optional lockfile.
#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub lock: Option<Lock>,
}

impl Project {
    pub fn load(root: &Path) -> Result<Project, String> {
        let manifest = Manifest::load(root)?;
        let lock = Lock::load(root)?;
        Ok(Project {
            root: root.to_path_buf(),
            manifest,
            lock,
        })
    }

    pub fn src_dir(&self) -> PathBuf {
        self.root.join("src")
    }

    pub fn entry_path(&self) -> PathBuf {
        self.root.join(&self.manifest.entry)
    }

    pub fn lock_path(&self) -> PathBuf {
        self.root.join(LOCK_FILE)
    }

    /// Builds the module search environment for the interpreter.
    ///
    /// Every dependency in the manifest must be resolved: `path` dependencies
    /// point into the project tree, registry dependencies come from the
    /// package cache at the version recorded in `Cantle.lock`.
    pub fn module_env(&self) -> Result<ModuleEnv, String> {
        let mut deps = Vec::new();
        for (name, spec) in &self.manifest.dependencies {
            match spec {
                DepSpec::Path(rel) => {
                    let dir = normalize_path(&self.root.join(rel));
                    if !dir.join(MANIFEST_FILE).is_file() {
                        return Err(format!(
                            "path dependency `{}` not found: `{}` has no {}",
                            name,
                            dir.display(),
                            MANIFEST_FILE
                        ));
                    }
                    deps.push((name.clone(), dir));
                }
                DepSpec::Registry(_) => {
                    let Some(locked) = self.lock.as_ref().and_then(|l| l.get(name)) else {
                        return Err(format!(
                            "dependency `{}` is not installed; run `cantle install`",
                            name
                        ));
                    };
                    let dir = package_cache_dir(name, &locked.version);
                    if !dir.join(MANIFEST_FILE).is_file() {
                        return Err(format!(
                            "dependency `{}` {} is not installed; run `cantle install`",
                            name, locked.version
                        ));
                    }
                    deps.push((name.clone(), dir));
                }
            }
        }
        Ok(ModuleEnv {
            project_root: Some(self.root.clone()),
            src_dir: Some(self.src_dir()),
            package_name: Some(self.manifest.name.clone()),
            entry: Some(self.entry_path()),
            deps,
        })
    }
}

/// Normalizes a path lexically (no filesystem access).
pub fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Walks up from `start` looking for a directory that contains `Cantle.toml`.
pub fn find_project_root(start: &Path) -> Option<PathBuf> {
    let mut dir = normalize_path(start);
    loop {
        if dir.join(MANIFEST_FILE).is_file() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Loads the project that contains `start`, if any.
pub fn load_project(start: &Path) -> Result<Option<Project>, String> {
    match find_project_root(start) {
        Some(root) => Ok(Some(Project::load(&root)?)),
        None => Ok(None),
    }
}

/// The user's home directory: `HOME` on Unix (Termux included), `USERPROFILE`
/// on Windows, falling back to `HOMEDRIVE` + `HOMEPATH` and then `.`.
pub fn home_dir() -> String {
    if let Ok(h) = std::env::var("HOME") {
        if !h.trim().is_empty() {
            return h;
        }
    }
    if let Ok(h) = std::env::var("USERPROFILE") {
        if !h.trim().is_empty() {
            return h;
        }
    }
    match (std::env::var("HOMEDRIVE"), std::env::var("HOMEPATH")) {
        (Ok(d), Ok(p)) if !d.trim().is_empty() => format!("{}{}", d, p),
        _ => ".".to_string(),
    }
}
/// `CANTLE_HOME`, or `~/.cantle` when it is not set.
pub fn cantle_home() -> PathBuf {
    if let Ok(h) = std::env::var("CANTLE_HOME") {
        if !h.trim().is_empty() {
            return PathBuf::from(h);
        }
    }
    let home = home_dir();
    PathBuf::from(home).join(".cantle")
}

/// Directory holding installed registry packages.
pub fn cache_root() -> PathBuf {
    cantle_home().join("packages")
}

/// Cache directory of one package version.
pub fn package_cache_dir(name: &str, version: &str) -> PathBuf {
    cache_root().join(name).join(version)
}

/// Package names are module names: lowercase letters, digits and `_`.
pub fn valid_package_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Parses `MAJOR.MINOR.PATCH`.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.split('.');
    let a = parts.next()?.parse::<u64>().ok()?;
    let b = parts.next()?.parse::<u64>().ok()?;
    let c = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

/// Checks whether `version` satisfies a requirement: `*`, an exact version,
/// or a caret requirement (`^1.2.3` means `>=1.2.3` with the same major).
pub fn version_matches(req: &str, version: &str) -> bool {
    let req = req.trim();
    if req == "*" || req.is_empty() || req == "latest" {
        return true;
    }
    let Some(v) = parse_version(version) else {
        return false;
    };
    if let Some(rest) = req.strip_prefix('^') {
        let Some(r) = parse_version(rest) else {
            return false;
        };
        return v.0 == r.0 && v >= r;
    }
    if let Some(rest) = req.strip_prefix(">=") {
        return parse_version(rest).map(|r| v >= r).unwrap_or(false);
    }
    match parse_version(req) {
        Some(r) => v == r,
        None => false,
    }
}

/// Recursively lists the files of a package directory as sorted relative
/// paths with `/` separators. Hidden entries, `target/` and `Cantle.lock` are
/// skipped.
pub fn package_files(dir: &Path) -> Result<Vec<String>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
        let rd = std::fs::read_dir(dir)
            .map_err(|e| format!("cannot read directory `{}`: {}", dir.display(), e))?;
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" || name == LOCK_FILE {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out)?;
            } else if p.is_file() {
                let rel = p.strip_prefix(base).unwrap_or(&p);
                let rel_str = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(rel_str);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// Checksum of a package directory: `sha256:` followed by the SHA-256 of the
/// sorted `"<relative path>\n<sha256 of contents>\n"` records.
pub fn package_checksum(dir: &Path, files: &[String]) -> Result<String, String> {
    let mut sorted: Vec<&String> = files.iter().collect();
    sorted.sort();
    let mut buf = String::new();
    for rel in sorted {
        let data = std::fs::read(dir.join(rel))
            .map_err(|e| format!("cannot read `{}`: {}", dir.join(rel).display(), e))?;
        buf.push_str(rel);
        buf.push('\n');
        buf.push_str(&sha256::sha256_hex(&data));
        buf.push('\n');
    }
    Ok(format!("sha256:{}", sha256::sha256_hex(buf.as_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_round_trip() {
        let text = "[package]\nname = \"demo\"\nversion = \"0.2.0\"\nentry = \"src/main.cnt\"\ndescription = \"A demo\"\nauthors = [\"Ada\"]\n\n[dependencies]\njson = \"^1.0.0\"\ntext = { path = \"../text\" }\n";
        let m = Manifest::parse("Cantle.toml", text).unwrap();
        assert_eq!(m.name, "demo");
        assert_eq!(m.dependencies.get("json"), Some(&DepSpec::Registry("^1.0.0".into())));
        assert_eq!(m.dependencies.get("text"), Some(&DepSpec::Path("../text".into())));
        let again = Manifest::parse("Cantle.toml", &m.render()).unwrap();
        assert_eq!(again.name, "demo");
        assert_eq!(again.dependencies, m.dependencies);
        assert_eq!(again.authors, vec!["Ada".to_string()]);
    }

    #[test]
    fn lock_round_trip() {
        let lock = Lock {
            version: 1,
            packages: vec![LockedPackage {
                name: "json".into(),
                version: "1.0.0".into(),
                source: "registry".into(),
                checksum: "sha256:abc".into(),
                path: None,
            }],
        };
        let parsed = Lock::parse("Cantle.lock", &lock.render()).unwrap();
        assert_eq!(parsed.packages, lock.packages);
    }

    #[test]
    fn versions_match() {
        assert!(version_matches("^1.0.0", "1.4.2"));
        assert!(!version_matches("^1.0.0", "2.0.0"));
        assert!(version_matches("1.2.3", "1.2.3"));
        assert!(!version_matches("1.2.3", "1.2.4"));
        assert!(version_matches("*", "9.9.9"));
    }

    #[test]
    fn package_names() {
        assert!(valid_package_name("json"));
        assert!(valid_package_name("math_x2"));
        assert!(!valid_package_name("Json"));
        assert!(!valid_package_name("2fast"));
        assert!(!valid_package_name("a-b"));
    }
}
