//! Package registry access: the index, downloads, the local cache, installs
//! and publishing.
//!
//! The registry is a directory (or an HTTP base URL) that contains
//! `index.json`:
//!
//! ```json
//! {
//!   "schema": 1,
//!   "packages": [
//!     {
//!       "name": "json",
//!       "version": "1.0.0",
//!       "description": "JSON parser and printer",
//!       "tags": ["json", "parser"],
//!       "path": "json",
//!       "checksum": "sha256:...",
//!       "files": ["Cantle.toml", "src/json.cnt", "tests/json_test.cnt"]
//!     }
//!   ]
//! }
//! ```
//!
//! `path` is relative to the registry root. Packages are downloaded into
//! `$CANTLE_HOME/packages/<name>/<version>/` and verified against the
//! checksum recorded in the index.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use crate::json::Json;
use crate::project::{
    self, normalize_path, package_cache_dir, package_checksum, package_files, parse_version,
    version_matches, DepSpec, Lock, LockedPackage, Manifest, Project, LOCK_FILE, MANIFEST_FILE,
};

/// Registry used when nothing else is configured.
pub const DEFAULT_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/packages";

/// Where packages and the index are read from.
#[derive(Clone, Debug)]
pub enum Registry {
    /// A directory containing `index.json` and the package directories.
    Local(PathBuf),
    /// A base URL serving `index.json` and the package files.
    Remote(String),
}

impl Registry {
    pub fn describe(&self) -> String {
        match self {
            Registry::Local(p) => p.display().to_string(),
            Registry::Remote(u) => u.clone(),
        }
    }
}

/// Resolves the registry: explicit flag, `CANTLE_REGISTRY`, a local checkout
/// with `packages/index.json`, or the default GitHub-hosted registry.
pub fn resolve_registry(explicit: Option<&str>) -> Registry {
    if let Some(e) = explicit {
        return parse_registry(e);
    }
    if let Ok(env) = std::env::var("CANTLE_REGISTRY") {
        if !env.trim().is_empty() {
            return parse_registry(env.trim());
        }
    }
    if let Some(dir) = find_local_checkout() {
        return Registry::Local(dir);
    }
    Registry::Remote(DEFAULT_REGISTRY_URL.to_string())
}

fn parse_registry(s: &str) -> Registry {
    if s.starts_with("http://") || s.starts_with("https://") {
        Registry::Remote(s.trim_end_matches('/').to_string())
    } else {
        Registry::Local(PathBuf::from(s))
    }
}

/// Looks for `packages/index.json` in the current directory's ancestors and
/// next to the running executable (a source checkout of the repository).
fn find_local_checkout() -> Option<PathBuf> {
    let mut starts = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    for start in starts {
        let mut dir = normalize_path(&start);
        loop {
            let candidate = dir.join("packages");
            if candidate.join("index.json").is_file() {
                return Some(candidate);
            }
            if !dir.pop() {
                break;
            }
        }
    }
    None
}

/// One published package version.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexEntry {
    pub name: String,
    pub version: String,
    pub description: String,
    pub tags: Vec<String>,
    /// Directory relative to the registry root.
    pub path: String,
    pub checksum: String,
    pub files: Vec<String>,
}

impl IndexEntry {
    fn from_json(v: &Json) -> Result<IndexEntry, String> {
        let s = |key: &str| -> Result<String, String> {
            v.get(key)
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("registry index entry is missing string field `{}`", key))
        };
        let files = v
            .get("files")
            .and_then(|f| f.as_arr())
            .map(|a| {
                a.iter()
                    .filter_map(|f| f.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if files.is_empty() {
            return Err(format!("registry index entry `{}` has no `files` list", s("name")?));
        }
        let tags = v
            .get("tags")
            .and_then(|t| t.as_arr())
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        Ok(IndexEntry {
            name: s("name")?,
            version: s("version")?,
            description: v
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string(),
            tags,
            path: s("path")?,
            checksum: s("checksum")?,
            files,
        })
    }

    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("name".into(), Json::Str(self.name.clone())),
            ("version".into(), Json::Str(self.version.clone())),
            ("description".into(), Json::Str(self.description.clone())),
            (
                "tags".into(),
                Json::Arr(self.tags.iter().map(|t| Json::Str(t.clone())).collect()),
            ),
            ("path".into(), Json::Str(self.path.clone())),
            ("checksum".into(), Json::Str(self.checksum.clone())),
            (
                "files".into(),
                Json::Arr(self.files.iter().map(|f| Json::Str(f.clone())).collect()),
            ),
        ])
    }
}

/// The parsed registry index.
#[derive(Clone, Debug, Default)]
pub struct Index {
    pub schema: i64,
    pub packages: Vec<IndexEntry>,
}

impl Index {
    pub fn parse(text: &str) -> Result<Index, String> {
        let v = Json::parse(text).map_err(|e| format!("invalid registry index JSON: {}", e))?;
        let schema = v.get("schema").and_then(|s| s.as_f64()).unwrap_or(1.0) as i64;
        let list = v
            .get("packages")
            .and_then(|p| p.as_arr())
            .ok_or_else(|| "registry index has no `packages` array".to_string())?;
        let mut packages = Vec::new();
        for item in list {
            packages.push(IndexEntry::from_json(item)?);
        }
        Ok(Index { schema, packages })
    }

    /// Loads `index.json` from a local registry directory or a remote URL.
    pub fn load(reg: &Registry) -> Result<Index, String> {
        match reg {
            Registry::Local(dir) => {
                let path = dir.join("index.json");
                let text = std::fs::read_to_string(&path).map_err(|e| {
                    format!("cannot read registry index `{}`: {}", path.display(), e)
                })?;
                Index::parse(&text).map_err(|e| format!("{}: {}", path.display(), e))
            }
            Registry::Remote(url) => {
                let text = curl_get(&format!("{}/index.json", url))?;
                Index::parse(&text).map_err(|e| format!("{}: {}", url, e))
            }
        }
    }

    /// All versions of `name`, newest first.
    pub fn versions(&self, name: &str) -> Vec<&IndexEntry> {
        let mut v: Vec<&IndexEntry> = self.packages.iter().filter(|p| p.name == name).collect();
        v.sort_by(|a, b| version_cmp(&b.version, &a.version));
        v
    }

    /// The newest version of `name`.
    pub fn latest(&self, name: &str) -> Option<&IndexEntry> {
        self.versions(name).into_iter().next()
    }

    /// The newest version of `name` that satisfies `req`.
    pub fn find(&self, name: &str, req: &str) -> Option<&IndexEntry> {
        self.versions(name)
            .into_iter()
            .find(|e| version_matches(req, &e.version))
    }

    /// The exact version `name@version`.
    pub fn find_exact(&self, name: &str, version: &str) -> Option<&IndexEntry> {
        self.packages
            .iter()
            .find(|p| p.name == name && p.version == version)
    }

    /// Inserts `entry`, replacing an existing entry with the same name and
    /// version.
    pub fn upsert(&mut self, entry: IndexEntry) {
        if let Some(slot) = self
            .packages
            .iter_mut()
            .find(|p| p.name == entry.name && p.version == entry.version)
        {
            *slot = entry;
        } else {
            self.packages.push(entry);
        }
        self.packages
            .sort_by(|a, b| a.name.cmp(&b.name).then(version_cmp(&a.version, &b.version)));
    }

    /// Renders the index as indented JSON (stable order, trailing newline).
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("{\n  \"schema\": ");
        out.push_str(&self.schema.to_string());
        out.push_str(",\n  \"packages\": [");
        for (i, p) in self.packages.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("\n    {\n");
            out.push_str(&format!(
                "      \"name\": {},\n",
                cantle_diag::json_string(&p.name)
            ));
            out.push_str(&format!(
                "      \"version\": {},\n",
                cantle_diag::json_string(&p.version)
            ));
            out.push_str(&format!(
                "      \"description\": {},\n",
                cantle_diag::json_string(&p.description)
            ));
            let tags: Vec<String> = p.tags.iter().map(|t| cantle_diag::json_string(t)).collect();
            out.push_str(&format!("      \"tags\": [{}],\n", tags.join(", ")));
            out.push_str(&format!(
                "      \"path\": {},\n",
                cantle_diag::json_string(&p.path)
            ));
            out.push_str(&format!(
                "      \"checksum\": {},\n",
                cantle_diag::json_string(&p.checksum)
            ));
            out.push_str("      \"files\": [\n");
            for (j, f) in p.files.iter().enumerate() {
                let comma = if j + 1 == p.files.len() { "" } else { "," };
                out.push_str(&format!("        {}{}\n", cantle_diag::json_string(f), comma));
            }
            out.push_str("      ]\n    }");
        }
        if self.packages.is_empty() {
            out.push_str("]\n}\n");
        } else {
            out.push_str("\n  ]\n}\n");
        }
        out
    }
}

/// Compares two `MAJOR.MINOR.PATCH` versions.
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    let pa = parse_version(a).unwrap_or((0, 0, 0));
    let pb = parse_version(b).unwrap_or((0, 0, 0));
    pa.cmp(&pb)
}

fn trim_stderr(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    let t = s.trim();
    if t.chars().count() > 300 {
        t.chars().take(300).collect::<String>() + "..."
    } else {
        t.to_string()
    }
}

/// Runs `curl` and returns the body of a successful request.
fn curl_get(url: &str) -> Result<String, String> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "30", url])
        .output();
    match out {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(
            "cannot reach the registry: `curl` was not found in PATH (install curl, or point CANTLE_REGISTRY at a local registry directory)"
                .to_string(),
        ),
        Err(e) => Err(format!("cannot run `curl` for {}: {}", url, e)),
        Ok(o) if o.status.success() => String::from_utf8(o.stdout)
            .map_err(|_| format!("{} did not return UTF-8 text", url)),
        Ok(o) => Err(format!(
            "cannot fetch `{}`: {}",
            url,
            trim_stderr(&o.stderr)
        )),
    }
}

fn curl_download(url: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
    }
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "120", "-o"])
        .arg(dest)
        .arg(url)
        .output();
    match out {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(
            "cannot download packages: `curl` was not found in PATH (install curl, or point CANTLE_REGISTRY at a local registry directory)"
                .to_string(),
        ),
        Err(e) => Err(format!("cannot run `curl` for {}: {}", url, e)),
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "cannot download `{}`: {}",
            url,
            trim_stderr(&o.stderr)
        )),
    }
}

/// Returns the cache directory of `entry`, downloading the package when it
/// is not cached yet or the cached copy fails the checksum.
pub fn fetch_package(reg: &Registry, entry: &IndexEntry) -> Result<(PathBuf, bool), String> {
    let dir = package_cache_dir(&entry.name, &entry.version);
    if dir.join(MANIFEST_FILE).is_file() {
        if let Ok(files) = package_files(&dir) {
            if let Ok(sum) = package_checksum(&dir, &files) {
                if sum == entry.checksum {
                    return Ok((dir, false));
                }
            }
        }
        // Stale or corrupted cache entry: replace it.
        let _ = std::fs::remove_dir_all(&dir);
    }
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot create cache directory `{}`: {}", dir.display(), e))?;
    let result = (|| -> Result<(), String> {
        for file in &entry.files {
            let dest = dir.join(file);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
            }
            match reg {
                Registry::Local(root) => {
                    let src = root.join(&entry.path).join(file);
                    std::fs::copy(&src, &dest).map_err(|e| {
                        format!(
                            "package `{}` {}: cannot read `{}` from the registry: {}",
                            entry.name,
                            entry.version,
                            src.display(),
                            e
                        )
                    })?;
                }
                Registry::Remote(url) => {
                    let url_file = format!(
                        "{}/{}/{}",
                        url,
                        entry.path.trim_matches('/'),
                        file
                    );
                    curl_download(&url_file, &dest).map_err(|e| {
                        format!("package `{}` {}: {}", entry.name, entry.version, e)
                    })?;
                }
            }
        }
        let files = package_files(&dir)?;
        let sum = package_checksum(&dir, &files)?;
        if sum != entry.checksum {
            return Err(format!(
                "checksum mismatch for package `{}` {}: the registry index says `{}` but the downloaded files hash to `{}`; the download may be corrupt",
                entry.name, entry.version, entry.checksum, sum
            ));
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok((dir, true))
}

/// What happened to one dependency during `cantle install`.
#[derive(Clone, Debug)]
pub struct InstallOutcome {
    pub name: String,
    pub version: String,
    pub source: String,
    /// `"installed"`, `"cached"`, `"linked"` or `"updated"`.
    pub status: &'static str,
    pub checksum: String,
    pub path: Option<String>,
}

/// Resolves every dependency of `project` and writes the lockfile.
///
/// `only` restricts the work to one dependency, `refresh` ignores the
/// versions already recorded in `Cantle.lock` (used by `cantle update`).
pub fn install(
    project: &mut Project,
    reg: &Registry,
    only: Option<&str>,
    refresh: bool,
) -> Result<Vec<InstallOutcome>, String> {
    if let Some(name) = only {
        if !project.manifest.dependencies.contains_key(name) {
            return Err(format!(
                "package `{}` is not a dependency of `{}` (see `[dependencies]` in {})",
                name, project.manifest.name, MANIFEST_FILE
            ));
        }
    }
    let mut index: Option<Index> = None;
    let mut outcomes = Vec::new();
    let mut locked_packages: Vec<LockedPackage> = Vec::new();
    let old_lock = project.lock.clone();
    for (name, spec) in &project.manifest.dependencies {
        if let Some(only) = only {
            if name != only {
                if let Some(old) = old_lock.as_ref().and_then(|l| l.get(name)) {
                    locked_packages.push(old.clone());
                }
                continue;
            }
        }
        match spec {
            DepSpec::Path(rel) => {
                let dir = normalize_path(&project.root.join(rel));
                if !dir.join(MANIFEST_FILE).is_file() {
                    return Err(format!(
                        "path dependency `{}` not found: `{}` has no {}",
                        name,
                        dir.display(),
                        MANIFEST_FILE
                    ));
                }
                let dep_manifest = Manifest::load(&dir)?;
                if dep_manifest.name != *name {
                    return Err(format!(
                        "path dependency `{}` points at `{}`, whose package name is `{}`",
                        name,
                        dir.display(),
                        dep_manifest.name
                    ));
                }
                let files = package_files(&dir)?;
                let checksum = package_checksum(&dir, &files)?;
                outcomes.push(InstallOutcome {
                    name: name.clone(),
                    version: dep_manifest.version.clone(),
                    source: "path".into(),
                    status: "linked",
                    checksum: checksum.clone(),
                    path: Some(rel.clone()),
                });
                locked_packages.push(LockedPackage {
                    name: name.clone(),
                    version: dep_manifest.version,
                    source: "path".into(),
                    checksum,
                    path: Some(rel.clone()),
                });
            }
            DepSpec::Registry(req) => {
                if index.is_none() {
                    index = Some(Index::load(reg)?);
                }
                let idx = index.as_ref().expect("index loaded");
                let prev = old_lock
                    .as_ref()
                    .and_then(|l| l.get(name))
                    .filter(|p| p.source == "registry" && version_matches(req, &p.version));
                let entry = match (refresh, prev) {
                    (false, Some(prev)) => idx
                        .find_exact(name, &prev.version)
                        .ok_or_else(|| {
                            format!(
                                "package `{}` {} is recorded in {} but is no longer in the registry `{}`; run `cantle update` or remove the lockfile entry",
                                name, prev.version, LOCK_FILE, reg.describe()
                            )
                        })?,
                    _ => match idx.find(name, req) {
                        Some(e) => e,
                        None => {
                            if idx.versions(name).is_empty() {
                                return Err(format!(
                                    "package `{}` was not found in the registry `{}`",
                                    name,
                                    reg.describe()
                                ));
                            }
                            return Err(format!(
                                "no version of `{}` matches `{}` in the registry `{}` (available: {})",
                                name,
                                req,
                                reg.describe(),
                                idx.versions(name)
                                    .iter()
                                    .map(|e| e.version.clone())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ));
                        }
                    },
                };
                let changed = prev.map(|p| p.version != entry.version).unwrap_or(true);
                let (_, downloaded) = fetch_package(reg, entry)?;
                let status = if downloaded {
                    if changed { "installed" } else { "installed" }
                } else {
                    "cached"
                };
                outcomes.push(InstallOutcome {
                    name: name.clone(),
                    version: entry.version.clone(),
                    source: "registry".into(),
                    status,
                    checksum: entry.checksum.clone(),
                    path: None,
                });
                locked_packages.push(LockedPackage {
                    name: name.clone(),
                    version: entry.version.clone(),
                    source: "registry".into(),
                    checksum: entry.checksum.clone(),
                    path: None,
                });
            }
        }
    }
    locked_packages.sort_by(|a, b| a.name.cmp(&b.name));
    let lock = Lock {
        version: 1,
        packages: locked_packages,
    };
    lock.save(&project.root)?;
    project.lock = Some(lock);
    Ok(outcomes)
}

/// Registry entries matching `query` (case-insensitive name, description or
/// tag match), newest version of each package, sorted by name.
pub fn search(index: &Index, query: &str) -> Vec<IndexEntry> {
    let q = query.trim().to_lowercase();
    let mut names: Vec<String> = Vec::new();
    for p in &index.packages {
        if !names.contains(&p.name) {
            names.push(p.name.clone());
        }
    }
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let Some(latest) = index.latest(&name) else {
            continue;
        };
        let matches = q.is_empty()
            || latest.name.to_lowercase().contains(&q)
            || latest.description.to_lowercase().contains(&q)
            || latest.tags.iter().any(|t| t.to_lowercase().contains(&q));
        if matches {
            out.push(latest.clone());
        }
    }
    out
}

/// Result of `cantle publish`.
pub struct PublishOutcome {
    pub entry: IndexEntry,
    /// Path of the updated `index.json`, when the registry is local and the
    /// package lives inside it.
    pub index_path: Option<PathBuf>,
    pub registry: String,
}

/// Picks up to six lowercase keywords from a description for registry search.
pub fn derive_tags(description: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for word in description.split(|c: char| !c.is_alphanumeric()) {
        if word.len() < 4 {
            continue;
        }
        let lower = word.to_lowercase();
        if !tags.contains(&lower) {
            tags.push(lower);
        }
        if tags.len() == 6 {
            break;
        }
    }
    tags
}

/// Validates a package directory and registers it in the registry index.
pub fn publish(dir: &Path, reg: &Registry) -> Result<PublishOutcome, String> {
    let dir = normalize_path(dir);
    let manifest = Manifest::load(&dir)?;
    let description = manifest
        .description
        .clone()
        .filter(|d| !d.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "{} needs a `description` in `[package]` before the package can be published",
                MANIFEST_FILE
            )
        })?;
    let entry_file = dir.join(&manifest.entry);
    if !entry_file.is_file() {
        return Err(format!(
            "entry file `{}` not found in `{}`; create it or set `entry` in {}",
            manifest.entry,
            dir.display(),
            MANIFEST_FILE
        ));
    }
    let files = package_files(&dir)?;
    if !files.iter().any(|f| f == MANIFEST_FILE) {
        return Err(format!("`{}` is missing from the package", MANIFEST_FILE));
    }
    let checksum = package_checksum(&dir, &files)?;
    let tags = derive_tags(&description);
    let mut entry = IndexEntry {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        description,
        tags,
        path: String::new(),
        checksum,
        files,
    };
    match reg {
        Registry::Local(root) => {
            if !root.is_dir() {
                return Err(format!(
                    "registry directory `{}` does not exist; create it and add an `index.json`, or set CANTLE_REGISTRY",
                    root.display()
                ));
            }
            let root_norm = normalize_path(root);
            let Ok(rel) = dir.strip_prefix(&root_norm) else {
                return Err(format!(
                    "package directory `{}` is not inside the registry directory `{}`; move the package there or pass `--registry`",
                    dir.display(),
                    root_norm.display()
                ));
            };
            let rel_str = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if rel_str.is_empty() {
                return Err(format!(
                    "the package directory cannot be the registry directory itself (`{}`)",
                    root_norm.display()
                ));
            }
            entry.path = rel_str;
            let index_path = root_norm.join("index.json");
            let mut index = if index_path.exists() {
                Index::load(reg)?
            } else {
                Index {
                    schema: 1,
                    packages: Vec::new(),
                }
            };
            index.upsert(entry.clone());
            std::fs::write(&index_path, index.render())
                .map_err(|e| format!("cannot write `{}`: {}", index_path.display(), e))?;
            Ok(PublishOutcome {
                entry,
                index_path: Some(index_path),
                registry: root_norm.display().to_string(),
            })
        }
        Registry::Remote(url) => {
            entry.path = manifest.name.clone();
            Ok(PublishOutcome {
                entry,
                index_path: None,
                registry: url.clone(),
            })
        }
    }
}

/// Formats a `Cantle.toml` template for a new project.
pub fn new_manifest(name: &str, description: &str) -> String {
    format!(
        "[package]\nname = {}\nversion = \"0.1.0\"\nentry = \"src/main.cnt\"\ndescription = {}\nlicense = \"MIT\"\nauthors = []\n\n[dependencies]\n",
        crate::toml::quote(name),
        crate::toml::quote(description)
    )
}

/// Template of `src/main.cnt` written by `cantle new` / `cantle init`.
pub fn new_main_source(name: &str) -> String {
    format!(
        "use std.io.println\n\nfn main() {{\n    println(\"Hello from {name}!\")\n}}\n"
    )
}

/// Template of `tests/main_test.cnt` written by `cantle new`.
pub fn new_test_source(name: &str) -> String {
    format!(
        "use {name}\n\ntest \"package loads\" {{\n    expect true, \"the package module imported\"\n}}\n"
    )
}


/// Removes a dependency from the manifest and the lockfile.
pub fn remove_dependency(dir: &Path, name: &str) -> Result<bool, String> {
    let mut manifest = Manifest::load(dir)?;
    let removed = manifest.dependencies.remove(name).is_some();
    if removed {
        manifest.save(dir)?;
        if let Some(mut lock) = Lock::load(dir)? {
            lock.packages.retain(|p| p.name != name);
            lock.save(dir)?;
        }
    }
    Ok(removed)
}

/// Adds or replaces a dependency in the manifest.
pub fn add_dependency(dir: &Path, name: &str, spec: DepSpec) -> Result<Manifest, String> {
    if !project::valid_package_name(name) {
        return Err(format!(
            "invalid package name `{}` (use lowercase letters, digits and `_`, starting with a letter)",
            name
        ));
    }
    let mut manifest = Manifest::load(dir)?;
    manifest.dependencies.insert(name.to_string(), spec);
    manifest.save(dir)?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_round_trip() {
        let index = Index {
            schema: 1,
            packages: vec![IndexEntry {
                name: "json".into(),
                version: "1.0.0".into(),
                description: "JSON parser".into(),
                tags: vec!["json".into()],
                path: "json".into(),
                checksum: "sha256:abc".into(),
                files: vec!["Cantle.toml".into(), "src/json.cnt".into()],
            }],
        };
        let text = index.render();
        let back = Index::parse(&text).unwrap();
        assert_eq!(back.packages, index.packages);
        assert_eq!(back.schema, 1);
    }

    #[test]
    fn search_matches_name_and_description() {
        let index = Index {
            schema: 1,
            packages: vec![
                IndexEntry {
                    name: "json".into(),
                    version: "1.0.0".into(),
                    description: "JSON parser and printer".into(),
                    tags: vec!["parser".into()],
                    path: "json".into(),
                    checksum: "sha256:a".into(),
                    files: vec!["Cantle.toml".into()],
                },
                IndexEntry {
                    name: "mathx".into(),
                    version: "1.0.0".into(),
                    description: "Extra math helpers".into(),
                    tags: vec!["math".into()],
                    path: "mathx".into(),
                    checksum: "sha256:b".into(),
                    files: vec!["Cantle.toml".into()],
                },
            ],
        };
        assert_eq!(search(&index, "json").len(), 1);
        assert_eq!(search(&index, "math").len(), 1);
        assert_eq!(search(&index, "").len(), 2);
        assert_eq!(search(&index, "zzz").len(), 0);
    }
}
