//! Multi-file modules: loading, `use` resolution, exports and per-module state.
//!
//! A Cantle program is a tree of modules. The file passed to `cantle run` (or
//! `cantle test`) is the *entry module*; every `use` declaration in a module
//! loads another module once, gives it its own namespace (functions, types,
//! constants, tests and top-level state) and links the names into the
//! importing module.
//!
//! Paths in `use` declarations are resolved like this:
//!
//! 1. `use ./name`, `use ../name`, `use ./sub/name` — relative to the
//!    importing file's directory (`name.cnt` or `name/mod.cnt`).
//! 2. `use name` / `use sub.name` — a file next to the importing file, then
//!    `src/` of the enclosing project (the nearest `Cantle.toml`).
//! 3. `use pkg` / `use pkg.item` — the importing package itself (when `pkg`
//!    is the package name) or a dependency declared in `Cantle.toml`; the
//!    package's entry module is `src/<pkg>.cnt`.
//! 4. `use std.io.println` / `use std.math.*` — built-in standard library
//!    items.
//!
//! Only items marked `pub` are visible outside their module. `use pkg.*`
//! imports every public item of a module.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use cantle_diag::{Diagnostic, LineIndex, Span};
use cantle_parser::{parse, parse_fragment, Tree};

use crate::builtins::{builtin_const, builtin_const_names, builtin_fn_names, is_builtin_fn};
use crate::interp::{Interpreter, TestOutcome};
use crate::program::{Program, UseDecl};
use crate::value::{Binding, Value};

/// Project context the loader uses to find modules outside the importing
/// file's directory. The CLI fills this from `Cantle.toml` / `Cantle.lock`.
#[derive(Clone, Debug, Default)]
pub struct ModuleEnv {
    /// Directory containing `Cantle.toml`.
    pub project_root: Option<PathBuf>,
    /// Source directory of the project (`<project_root>/src`).
    pub src_dir: Option<PathBuf>,
    /// Package name declared in `Cantle.toml`.
    pub package_name: Option<String>,
    /// Entry module of the package (`<project_root>/src/main.cnt` by default).
    pub entry: Option<PathBuf>,
    /// Dependencies: package name and the directory holding its `Cantle.toml`.
    pub deps: Vec<(String, PathBuf)>,
}

impl ModuleEnv {
    pub fn empty() -> ModuleEnv {
        ModuleEnv::default()
    }
}

/// What a name in a module's import table refers to.
#[derive(Clone, Debug)]
pub enum Imported {
    /// Another module (`use json`, `use ./helpers`).
    Module(usize),
    /// A function exported by module `usize`.
    Fn(usize, Rc<str>),
    /// A constant exported by module `usize`.
    Const(usize, Rc<str>),
    /// A struct or enum type exported by module `usize`.
    Type(usize, Rc<str>),
    /// A built-in `std.*` function.
    Builtin(Rc<str>),
    /// A built-in constant such as `std.math.PI`.
    BuiltinConst(Value),
}

/// Execution state of one module. The module that is currently executing keeps
/// its context inside the [`Interpreter`]; all other modules keep it here.
pub struct ModuleCtx {
    pub source: Rc<str>,
    pub file: String,
    pub line_index: LineIndex,
    pub globals: HashMap<String, Binding>,
    pub consts_ready: bool,
}

/// A loaded module.
pub struct ModuleState {
    pub id: usize,
    /// Logical name: file stem for entry modules, `pkg`, `pkg.sub` or the
    /// relative path for other modules.
    pub name: String,
    /// Display path used in diagnostics.
    pub file: String,
    /// Absolute, normalized path (dedupe key).
    pub path: PathBuf,
    /// Directory of the module file (base for relative imports).
    pub dir: PathBuf,
    /// Directory of the owning package, when the module belongs to one.
    pub package_dir: Option<PathBuf>,
    /// Indexed program items of this module.
    pub prog: Rc<Program>,
    pub source: Rc<str>,
    pub line_index: LineIndex,
    /// `None` while the module is being loaded or while it is the active one.
    pub ctx: Option<ModuleCtx>,
    /// Names bound by `use` declarations in this module.
    pub imports: HashMap<String, Imported>,
    /// Public names of this module (items declared `pub` and `pub use`).
    pub exports: HashMap<String, Imported>,
    pub warnings: Vec<String>,
}

impl ModuleState {
    pub fn program(&self) -> Rc<Program> {
        self.prog.clone()
    }
}

/// A diagnostic produced while resolving modules.
#[derive(Clone, Debug)]
pub struct ModuleError {
    pub message: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub help: Option<String>,
}

impl ModuleError {
    /// Plain-text rendering: `error: message` plus `--> file:line:col`.
    pub fn render(&self) -> String {
        let mut out = format!("error: {}\n", self.message);
        if let (Some(file), Some(line)) = (&self.file, self.line) {
            out.push_str(&format!("  --> {}:{}:{}\n", file, line, self.column.unwrap_or(1)));
        }
        if let Some(help) = &self.help {
            out.push_str(&format!("  = help: {}\n", help));
        }
        out
    }
}

/// Why loading a program failed.
#[derive(Debug)]
pub enum LoadFailure {
    /// A module (or the entry file) has syntax errors.
    Parse {
        file: String,
        source: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// A `use` declaration could not be resolved, or a file could not be read.
    Module(ModuleError),
}

impl LoadFailure {
    pub fn render(&self) -> String {
        match self {
            LoadFailure::Module(e) => e.render(),
            LoadFailure::Parse { file, diagnostics, .. } => {
                let mut out = String::new();
                for d in diagnostics.iter().filter(|d| d.is_error()) {
                    out.push_str(&format!("error[{}]: {}\n  --> {}\n", d.code, d.message, file));
                }
                out
            }
        }
    }
}

/// The module graph of one program.
pub struct ModuleHost {
    pub modules: Vec<ModuleState>,
    pub env: ModuleEnv,
    /// Id of the entry module.
    pub entry: usize,
    by_path: HashMap<PathBuf, usize>,
    loading: Vec<PathBuf>,
}

/// Result of a successful load: the shared host plus the entry module id.
pub struct Loaded {
    pub host: Rc<RefCell<ModuleHost>>,
    pub entry: usize,
    pub warnings: Vec<String>,
}

impl Loaded {
    pub fn module_count(&self) -> usize {
        self.host.borrow().modules.len()
    }
}

/// Canonicalizes `path` when possible, otherwise makes it absolute and
/// removes `.` / `..` components lexically.
fn normalize(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        crate::web::fs_cwd().join(path)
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

fn canonical_or_normalized(path: &Path) -> PathBuf {
    if crate::web::virtual_fs_installed() {
        return normalize(path);
    }
    std::fs::canonicalize(path).unwrap_or_else(|_| normalize(path))
}

/// Path shown in diagnostics: relative to the current directory when the file
/// lives inside it, absolute otherwise.
fn display_path(path: &Path) -> String {
    let cwd = crate::web::fs_cwd();
    let abs = normalize(path);
    if let Ok(rel) = abs.strip_prefix(&cwd) {
        if !rel.as_os_str().is_empty() {
            return rel.display().to_string();
        }
    }
    abs.display().to_string()
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module")
        .to_string()
}

/// `base.cnt` or `base/mod.cnt`, whichever exists.
fn find_module_file(base: &Path) -> Option<PathBuf> {
    let mut file = base.to_path_buf();
    file.set_extension("cnt");
    if crate::web::file_exists(&file) {
        return Some(file);
    }
    let dir_file = base.join("mod.cnt");
    if crate::web::file_exists(&dir_file) {
        return Some(dir_file);
    }
    None
}

/// Entry module of a package directory: `src/<name>.cnt`, `src/lib.cnt`,
/// `src/main.cnt`, then `<name>.cnt`.
fn find_package_root(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidates = [
        dir.join("src").join(format!("{}.cnt", name)),
        dir.join("src").join("lib.cnt"),
        dir.join("src").join("main.cnt"),
        dir.join(format!("{}.cnt", name)),
    ];
    candidates.into_iter().find(|p| crate::web::file_exists(p))
}

fn push_segs(base: &Path, segs: &[String]) -> PathBuf {
    let mut p = base.to_path_buf();
    for s in segs {
        p.push(s);
    }
    p
}

impl ModuleHost {
    /// Loads the program whose entry file is `entry_file`.
    pub fn load(entry_file: &Path, env: ModuleEnv) -> Result<Loaded, LoadFailure> {
        let mut host = ModuleHost {
            modules: Vec::new(),
            env,
            entry: 0,
            by_path: HashMap::new(),
            loading: Vec::new(),
        };
        let pkg_dir = host.env.project_root.clone();
        let entry = host.load_file(entry_file, None, pkg_dir)?;
        host.entry = entry;
        Ok(host.finish())
    }

    /// Loads an in-memory entry module (used by `cantle eval`). Relative
    /// imports are resolved from `dir`.
    pub fn load_source(
        display: &str,
        dir: &Path,
        source: String,
        env: ModuleEnv,
    ) -> Result<Loaded, LoadFailure> {
        let mut host = ModuleHost {
            modules: Vec::new(),
            env,
            entry: 0,
            by_path: HashMap::new(),
            loading: Vec::new(),
        };
        let fake_path = normalize(&dir.join(format!("<{}>", display)));
        let entry = host.build_module(
            fake_path,
            display.to_string(),
            dir.to_path_buf(),
            None,
            display.to_string(),
            source,
        )?;
        host.entry = entry;
        Ok(host.finish())
    }

    /// Loads an in-memory module for `cantle eval` and the REPL.
    ///
    /// When `source` is a valid module (items and functions) it is loaded as
    /// is. Otherwise only its `use` lines are kept and the rest is treated as
    /// a statement fragment evaluated by [`Interpreter::eval_fragment`] or
    /// [`Interpreter::eval_repl`]. The module keeps the full source text so
    /// diagnostics and name lookups use the original offsets.
    pub fn load_eval(
        display: &str,
        dir: &Path,
        source: String,
        env: ModuleEnv,
    ) -> Result<Loaded, LoadFailure> {
        let masked = mask_uses(&source);
        let full = parse(&source, display);
        let prog = if !full.has_errors() {
            Rc::new(Program::build(&full.tree.root, &source))
        } else {
            // Statements are not items, so the fragment parser reads the
            // masked source (`use` lines blanked out, offsets preserved).
            let partial = parse_fragment(&masked, display);
            // The module program only needs the `use` header, which is parsed
            // as an item list from a copy of the source with everything else
            // blanked out.
            let header_src = keep_uses(&source);
            let header = parse(&header_src, display);
            if partial.has_errors() || header.has_errors() {
                return Err(LoadFailure::Parse {
                    file: display.to_string(),
                    source,
                    diagnostics: full.diagnostics,
                });
            }
            Rc::new(Program::build(&header.tree.root, &header_src))
        };
        let mut host = ModuleHost {
            modules: Vec::new(),
            env,
            entry: 0,
            by_path: HashMap::new(),
            loading: Vec::new(),
        };
        let fake_path = normalize(&dir.join(format!("<{}>", display)));
        let entry = host.build_module_from_prog(
            fake_path,
            display.to_string(),
            dir.to_path_buf(),
            None,
            display.to_string(),
            source,
            prog,
        )?;
        host.entry = entry;
        Ok(host.finish())
    }

    /// Adds a `use ...` line typed at the REPL prompt to the entry module's
    /// import table.
    pub fn repl_add_use(&mut self, entry: usize, line: &str) -> Result<(), LoadFailure> {
        let src = format!("{}\n", line.trim());
        let parsed = parse(&src, "<repl>");
        if parsed.has_errors() {
            return Err(LoadFailure::Parse {
                file: "<repl>".to_string(),
                source: src,
                diagnostics: parsed.diagnostics,
            });
        }
        let prog = Program::build(&parsed.tree.root, &src);
        for u in &prog.uses {
            let bindings = self.resolve_use(entry, u)?;
            let state = &mut self.modules[entry];
            for (bound, target) in bindings {
                state.imports.insert(bound, target);
            }
        }
        Ok(())
    }

    /// Adds the items of a REPL chunk (`fn`, `struct`, `enum`, `impl`,
    /// `const`, `test`, `use`) to the entry module of the session.
    ///
    /// `full_source` is the whole REPL session source and `tree` is the parse
    /// of the chunk placed at its final offset in `full_source` (the earlier
    /// source replaced by spaces, newlines kept), so every span in the tree
    /// points into `full_source` and error messages keep correct locations.
    pub fn repl_add_items(
        &mut self,
        entry: usize,
        full_source: String,
        tree: &Tree,
    ) -> Result<(), LoadFailure> {
        let prog = Program::build(&tree.root, &full_source);
        let mut bindings: Vec<(String, Imported)> = Vec::new();
        for u in &prog.uses {
            bindings.extend(self.resolve_use(entry, u)?);
        }
        let state = &mut self.modules[entry];
        let mut merged = (*state.prog).clone();
        for (name, def) in prog.fns {
            merged.fns.insert(name, def);
        }
        for (name, def) in prog.structs {
            merged.structs.insert(name, def);
        }
        for (name, def) in prog.enums {
            merged.enums.insert(name, def);
        }
        for (name, variants) in prog.variant_index {
            let slot = merged.variant_index.entry(name).or_default();
            for v in variants {
                if !slot.contains(&v) {
                    slot.push(v);
                }
            }
        }
        for (ty, methods) in prog.methods {
            let slot = merged.methods.entry(ty).or_default();
            for (name, def) in methods {
                slot.insert(name, def);
            }
        }
        for (ty, items) in prog.assoc {
            let slot = merged.assoc.entry(ty).or_default();
            for (name, def) in items {
                slot.insert(name, def);
            }
        }
        merged.consts.extend(prog.consts);
        merged.uses.extend(prog.uses);
        merged.pub_fns.extend(prog.pub_fns);
        merged.pub_structs.extend(prog.pub_structs);
        merged.pub_enums.extend(prog.pub_enums);
        merged.pub_consts.extend(prog.pub_consts);
        merged.tests.extend(prog.tests);
        merged.benches.extend(prog.benches);
        merged.warnings.extend(prog.warnings);
        state.prog = Rc::new(merged);
        state.source = Rc::from(full_source.as_str());
        state.line_index = LineIndex::new(&state.source);
        for (bound, target) in bindings {
            state.imports.insert(bound, target);
        }
        Ok(())
    }
    fn finish(self) -> Loaded {
        let entry = self.entry;
        let mut warnings = Vec::new();
        for m in &self.modules {
            for w in &m.warnings {
                if m.id == entry {
                    warnings.push(w.clone());
                } else {
                    warnings.push(format!("{}: {}", m.file, w));
                }
            }
        }
        Loaded {
            host: Rc::new(RefCell::new(self)),
            entry,
            warnings,
        }
    }

    fn load_file(
        &mut self,
        path: &Path,
        name: Option<String>,
        package_dir: Option<PathBuf>,
    ) -> Result<usize, LoadFailure> {
        let abs = canonical_or_normalized(path);
        let display = display_path(&abs);
        if self.loading.contains(&abs) {
            let mut chain: Vec<String> = self.loading.iter().map(|p| display_path(p)).collect();
            chain.push(display);
            return Err(LoadFailure::Module(ModuleError {
                message: format!("circular module dependency: {}", chain.join(" -> ")),
                file: None,
                line: None,
                column: None,
                help: Some(
                    "break the cycle by moving the shared code into a third module".to_string(),
                ),
            }));
        }
        if let Some(&id) = self.by_path.get(&abs) {
            return Ok(id);
        }
        let source = match crate::web::read_module_source(&abs) {
            Ok(s) => s,
            Err(e) => {
                return Err(LoadFailure::Module(ModuleError {
                    message: format!("cannot read module `{}`: {}", display, e),
                    file: None,
                    line: None,
                    column: None,
                    help: None,
                }))
            }
        };
        let name = name.unwrap_or_else(|| file_stem(&abs));
        let dir = abs.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        self.build_module(abs, name, dir, package_dir, display, source)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_module(
        &mut self,
        abs: PathBuf,
        name: String,
        dir: PathBuf,
        package_dir: Option<PathBuf>,
        display: String,
        source: String,
    ) -> Result<usize, LoadFailure> {
        let parsed = parse(&source, &display);
        if parsed.has_errors() {
            return Err(LoadFailure::Parse {
                file: display,
                source,
                diagnostics: parsed.diagnostics,
            });
        }
        let prog = Rc::new(Program::build(&parsed.tree.root, &source));
        self.build_module_from_prog(abs, name, dir, package_dir, display, source, prog)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_module_from_prog(
        &mut self,
        abs: PathBuf,
        name: String,
        dir: PathBuf,
        package_dir: Option<PathBuf>,
        display: String,
        source: String,
        prog: Rc<Program>,
    ) -> Result<usize, LoadFailure> {
        let src_rc: Rc<str> = Rc::from(source.as_str());
        let id = self.modules.len();
        self.modules.push(ModuleState {
            id,
            name,
            file: display.clone(),
            path: abs.clone(),
            dir,
            package_dir,
            prog: prog.clone(),
            source: src_rc.clone(),
            line_index: LineIndex::new(&source),
            ctx: None,
            imports: HashMap::new(),
            exports: HashMap::new(),
            warnings: prog.warnings.clone(),
        });
        self.by_path.insert(abs.clone(), id);
        self.loading.push(abs);

        let uses = prog.uses.clone();
        let mut imports: HashMap<String, Imported> = HashMap::new();
        let mut exports: HashMap<String, Imported> = HashMap::new();
        for u in &uses {
            let bindings = match self.resolve_use(id, u) {
                Ok(b) => b,
                Err(e) => {
                    self.loading.pop();
                    return Err(e);
                }
            };
            for (bound, target) in bindings {
                imports.insert(bound.clone(), target.clone());
                if u.reexport {
                    exports.insert(bound, target);
                }
            }
        }
        for f in &prog.pub_fns {
            exports.insert(f.clone(), Imported::Fn(id, Rc::from(f.as_str())));
        }
        for s in &prog.pub_structs {
            exports.insert(s.clone(), Imported::Type(id, Rc::from(s.as_str())));
        }
        for e in &prog.pub_enums {
            exports.insert(e.clone(), Imported::Type(id, Rc::from(e.as_str())));
        }
        for c in &prog.pub_consts {
            exports.insert(c.clone(), Imported::Const(id, Rc::from(c.as_str())));
        }
        self.loading.pop();

        let state = &mut self.modules[id];
        state.imports = imports;
        state.exports = exports;
        state.ctx = Some(ModuleCtx {
            source: src_rc.clone(),
            file: display,
            line_index: LineIndex::new(&source),
            globals: HashMap::new(),
            consts_ready: false,
        });
        Ok(id)
    }

    fn locate(&self, importer: usize, span: Span) -> (String, usize, usize) {
        let m = &self.modules[importer];
        let (line, col) = m.line_index.line_col(&m.source, span.start);
        (m.file.clone(), line, col)
    }

    fn use_err(
        &self,
        importer: usize,
        u: &UseDecl,
        message: String,
        help: Option<String>,
    ) -> LoadFailure {
        let (file, line, column) = self.locate(importer, u.span);
        LoadFailure::Module(ModuleError {
            message,
            file: Some(file),
            line: Some(line),
            column: Some(column),
            help,
        })
    }

    /// Adds the location of a `use` declaration to an error that has none.
    fn at_use(&self, importer: usize, span: Span, mut e: ModuleError) -> ModuleError {
        if e.file.is_none() {
            let (file, line, column) = self.locate(importer, span);
            e.file = Some(file);
            e.line = Some(line);
            e.column = Some(column);
        }
        e
    }

    fn lift(&self, importer: usize, span: Span, res: Result<usize, LoadFailure>) -> Result<usize, LoadFailure> {
        match res {
            Ok(id) => Ok(id),
            Err(LoadFailure::Module(e)) => Err(LoadFailure::Module(self.at_use(importer, span, e))),
            Err(other) => Err(other),
        }
    }

    fn try_file(
        &mut self,
        importer: usize,
        u: &UseDecl,
        base: &Path,
        segs: &[String],
        package_dir: Option<PathBuf>,
    ) -> Result<Option<usize>, LoadFailure> {
        let cand = push_segs(base, segs);
        let Some(file) = find_module_file(&cand) else {
            return Ok(None);
        };
        let name = segs.join(".");
        let loaded = self.load_file(&file, Some(name), package_dir);
        let id = self.lift(importer, u.span, loaded)?;
        Ok(Some(id))
    }

    /// Tries `segs[..len-1]` as a module file; when it exists the caller binds
    /// the last segment as an item of that module (`use util.text.capitalize`).
    fn try_file_item(
        &mut self,
        importer: usize,
        u: &UseDecl,
        base: &Path,
        segs: &[String],
        package_dir: Option<PathBuf>,
    ) -> Result<Option<usize>, LoadFailure> {
        if segs.len() < 2 || u.glob {
            return Ok(None);
        }
        let head = &segs[..segs.len() - 1];
        let cand = push_segs(base, head);
        let Some(file) = find_module_file(&cand) else {
            return Ok(None);
        };
        let name = head.join(".");
        let loaded = self.load_file(&file, Some(name), package_dir);
        let id = self.lift(importer, u.span, loaded)?;
        Ok(Some(id))
    }

    fn resolve_use(&mut self, importer: usize, u: &UseDecl) -> Result<Vec<(String, Imported)>, LoadFailure> {
        let path = u.path.clone();
        if u.relative {
            let base = self.modules[importer].dir.clone();
            let mut target = base.clone();
            let mut segs: Vec<String> = Vec::new();
            for seg in &path {
                match seg.as_str() {
                    "." => {}
                    ".." => {
                        target.pop();
                    }
                    other => {
                        target.push(other);
                        segs.push(other.to_string());
                    }
                }
            }
            if segs.is_empty() {
                return Err(self.use_err(
                    importer,
                    u,
                    format!("invalid relative import `use {}`", render_use_path(&path)),
                    Some("write the module name after the path, for example `use ./helpers`".to_string()),
                ));
            }
            let mut cand = base.clone();
            for s in &segs {
                cand.push(s);
            }
            if let Some(file) = find_module_file(&cand) {
                let loaded = self.load_file(&file, Some(segs.join(".")), None);
        let id = self.lift(importer, u.span, loaded)?;
                return self.bind_target(importer, u, Imported::Module(id), &[]);
            }
            if segs.len() >= 2 {
                // `use ./helpers.parse`: the last segment may be an item.
                let mut file_base = base.clone();
                for s in &segs[..segs.len() - 1] {
                    file_base.push(s);
                }
                if let Some(file) = find_module_file(&file_base) {
                    let loaded = self.load_file(&file, Some(segs[..segs.len() - 1].join(".")), None);
        let id = self.lift(importer, u.span, loaded)?;
                    let last = segs[segs.len() - 1..].to_vec();
                    return self.bind_target(importer, u, Imported::Module(id), &last);
                }
            }
            return Err(self.use_err(
                importer,
                u,
                format!("cannot find module `{}`", render_use_path(&path)),
                Some(format!(
                    "looked for `{}.cnt` and `{}/mod.cnt`",
                    cand.display(),
                    cand.display()
                )),
            ));
        }

        if path[0] == "std" {
            return self.resolve_std(importer, u);
        }

        let first = path[0].clone();

        // 1. A file next to the importing file.
        let dir = self.modules[importer].dir.clone();
        if let Some(id) = self.try_file(importer, u, &dir, &path, None)? {
            return self.bind_target(importer, u, Imported::Module(id), &[]);
        }
        if let Some(id) = self.try_file_item(importer, u, &dir, &path, None)? {
            let last = path[path.len() - 1..].to_vec();
            return self.bind_target(importer, u, Imported::Module(id), &last);
        }

        // 2. A file under the project's `src/` directory.
        if let Some(src_dir) = self.env.src_dir.clone() {
            if src_dir != dir {
                if let Some(id) = self.try_file(importer, u, &src_dir, &path, self.env.project_root.clone())? {
                    return self.bind_target(importer, u, Imported::Module(id), &[]);
                }
                if let Some(id) = self.try_file_item(importer, u, &src_dir, &path, self.env.project_root.clone())? {
                    let last = path[path.len() - 1..].to_vec();
                    return self.bind_target(importer, u, Imported::Module(id), &last);
                }
            }
        }

        // 3. The package that contains the importing module.
        if self.env.package_name.as_deref() == Some(first.as_str()) {
            // `use pkg.sub` is the module `sub` under the package's `src/`.
            if path.len() >= 2 {
                if let Some(src_dir) = self.env.src_dir.clone() {
                    let rest = &path[1..];
                    if let Some(id) = self.try_file(importer, u, &src_dir, rest, self.env.project_root.clone())? {
                        return self.bind_target(importer, u, Imported::Module(id), &[]);
                    }
                }
            }
            if let Some(entry) = self.env.entry.clone() {
                let entry_abs = canonical_or_normalized(&entry);
                if entry_abs != self.modules[importer].path {
                    let pkg_dir = self.env.project_root.clone();
                    let loaded = self.load_file(&entry, Some(first.clone()), pkg_dir);
                    let id = self.lift(importer, u.span, loaded)?;
                    return self.bind_target(importer, u, Imported::Module(id), &path[1..]);
                }
            }
            return Err(self.use_err(
                importer,
                u,
                format!("cannot find module `{}` in package `{}`", render_use_path(&path), first),
                Some(format!("looked under `{}`", self.env.src_dir.clone().map(|d| d.display().to_string()).unwrap_or_else(|| "src/".to_string()))),
            ));
        }

        // 4. A dependency package.
        if let Some((_, dep_dir)) = self.env.deps.iter().find(|(n, _)| *n == first).cloned() {
            match find_package_root(&dep_dir, &first) {
                Some(root_file) => {
                    let loaded =
                        self.load_file(&root_file, Some(first.clone()), Some(dep_dir.clone()));
                    let id = self.lift(importer, u.span, loaded)?;
                    return self.bind_target(importer, u, Imported::Module(id), &path[1..]);
                }
                None => {
                    return Err(self.use_err(
                        importer,
                        u,
                        format!("package `{}` has no entry module", first),
                        Some(format!(
                            "looked for `src/{}.cnt`, `src/lib.cnt` and `src/main.cnt` in `{}`",
                            first,
                            dep_dir.display()
                        )),
                    ))
                }
            }
        }

        // Nothing matched: explain what was tried.
        let mut tried: Vec<String> = Vec::new();
        tried.push(format!("{}.cnt", push_segs(&dir, &path).display()));
        if let Some(src_dir) = &self.env.src_dir {
            tried.push(format!("{}.cnt", push_segs(src_dir, &path).display()));
        }
        tried.push(format!("package `{}` (not a dependency)", first));
        Err(self.use_err(
            importer,
            u,
            format!("cannot find module `{}`", path.join(".")),
            Some(format!("looked for: {}", tried.join(", "))),
        ))
    }

    fn resolve_std(&mut self, importer: usize, u: &UseDecl) -> Result<Vec<(String, Imported)>, LoadFailure> {
        let full = u.path.join(".");
        if u.glob {
            let prefix = format!("{}.", full);
            let mut out: Vec<(String, Imported)> = Vec::new();
            for name in builtin_fn_names() {
                if let Some(rest) = name.strip_prefix(&prefix) {
                    if !rest.contains('.') {
                        out.push((rest.to_string(), Imported::Builtin(Rc::from(name))));
                    }
                }
            }
            for name in builtin_const_names() {
                if let Some(rest) = name.strip_prefix(&prefix) {
                    if let Some(v) = builtin_const(name) {
                        out.push((rest.to_string(), Imported::BuiltinConst(v)));
                    }
                }
            }
            if out.is_empty() {
                return Err(self.use_err(
                    importer,
                    u,
                    format!("unknown standard library module `{}`", full),
                    Some(
                        "available modules: std.io, std.fs, std.math, std.time, std.env, std.process, std.net, std.http, std.crypto, std.sys, std.cell, std.tensor, std.grad, std.core, std.test, std.dom, std.web, std.py"
                            .to_string(),
                    ),
                ));
            }
            return Ok(out);
        }
        let Some(bound) = u.bound_name() else {
            return Err(self.use_err(importer, u, format!("invalid import `use {}`", full), None));
        };
        if is_builtin_fn(&full) {
            return Ok(vec![(bound, Imported::Builtin(Rc::from(full.as_str())))]);
        }
        if let Some(v) = builtin_const(&full) {
            return Ok(vec![(bound, Imported::BuiltinConst(v))]);
        }
        if full == "std.ui" {
            // `use std.ui` binds the module as a namespace value, so Cantle
            // code can write `ui.app(...)`, `ui.button("Save")`, and so on.
            return Ok(vec![(bound, Imported::BuiltinConst(crate::ui::namespace()))]);
        }
        let prefix = format!("{}.", full);
        let fn_names = builtin_fn_names();
        let const_names = builtin_const_names();
        if fn_names.iter().any(|n| n.starts_with(&prefix)) || const_names.iter().any(|n| n.starts_with(&prefix)) {
            let example = fn_names
                .iter()
                .chain(const_names.iter())
                .find(|n| n.starts_with(&prefix))
                .map(|n| n.rsplit('.').next().unwrap_or("item"))
                .unwrap_or("item");
            return Err(self.use_err(
                importer,
                u,
                format!("`{}` is a standard library module, not an item", full),
                Some(format!("import its items with `use {}.*` or name one item, for example `use {}.{}`", full, full, example)),
            ));
        }
        Err(self.use_err(
            importer,
            u,
            format!("unknown standard library item `{}`", full),
            Some(
                "the standard library lives under `std.io`, `std.fs`, `std.math`, `std.time`, `std.env`, `std.process`, `std.net`, `std.http`, `std.crypto`, `std.sys`, `std.cell`, `std.tensor`, `std.grad`, `std.core`, `std.test`, `std.dom` and `std.web`"
                    .to_string(),
            ),
        ))
    }

    /// Applies `rest` (path segments after the module part) to `target` and
    /// produces the names the `use` declaration binds.
    fn bind_target(
        &mut self,
        importer: usize,
        u: &UseDecl,
        mut target: Imported,
        rest: &[String],
    ) -> Result<Vec<(String, Imported)>, LoadFailure> {
        if !rest.is_empty() {
            target = self.descend(importer, u, target, rest)?;
        }
        if u.glob {
            match target {
                Imported::Module(m) => {
                    let exports = self.modules[m].exports.clone();
                    return Ok(exports.into_iter().collect());
                }
                _ => {
                    return Err(self.use_err(
                        importer,
                        u,
                        format!("`{}` is not a module; only modules can be glob-imported", u.path.join(".")),
                        Some("write `use module.*` where `module` is a module name".to_string()),
                    ))
                }
            }
        }
        let Some(bound) = u.bound_name() else {
            return Err(self.use_err(importer, u, format!("invalid import `use {}`", u.path.join(".")), None));
        };
        Ok(vec![(bound, target)])
    }

    fn descend(
        &mut self,
        importer: usize,
        u: &UseDecl,
        mut target: Imported,
        segs: &[String],
    ) -> Result<Imported, LoadFailure> {
        let mut i = 0usize;
        while i < segs.len() {
            let seg = segs[i].clone();
            match target.clone() {
                Imported::Module(m) => {
                    if let Some(t) = self.modules[m].exports.get(&seg).cloned() {
                        target = t;
                        i += 1;
                        continue;
                    }
                    // A submodule file inside a package: `use json.parser`.
                    if let Some(pkg_dir) = self.modules[m].package_dir.clone() {
                        let mut cand = pkg_dir.join("src");
                        for s in &segs[i..] {
                            cand.push(s);
                        }
                        if let Some(file) = find_module_file(&cand) {
                            let mname = self.modules[m].name.clone();
                            let sub_name = format!("{}.{}", mname, segs[i..].join("."));
                            let loaded = self.load_file(&file, Some(sub_name), Some(pkg_dir));
        let id = self.lift(importer, u.span, loaded)?;
                            target = Imported::Module(id);
                            i = segs.len();
                            continue;
                        }
                    }
                    let mname = self.modules[m].name.clone();
                    let mut msg = format!("module `{}` has no public item `{}`", mname, seg);
                    let mut help = Some("only items declared with `pub` are visible outside their module".to_string());
                    {
                        let p = &self.modules[m].prog;
                        let is_private = (p.fns.contains_key(&seg) && !p.pub_fns.contains(&seg))
                            || (p.structs.contains_key(&seg) && !p.pub_structs.contains(&seg))
                            || (p.enums.contains_key(&seg) && !p.pub_enums.contains(&seg))
                            || (p.consts.iter().any(|(n, _, _)| &**n == seg.as_str()) && !p.pub_consts.contains(&seg));
                        if is_private {
                            msg = format!("`{}` is private in module `{}`", seg, mname);
                            help = Some(format!("declare it with `pub` to export it from `{}`", mname));
                        }
                    }
                    return Err(self.use_err(importer, u, msg, help));
                }
                other => {
                    let what = match other {
                        Imported::Fn(..) => "a function",
                        Imported::Const(..) => "a constant",
                        Imported::Type(..) => "a type",
                        Imported::Builtin(..) | Imported::BuiltinConst(..) => "a built-in item",
                        Imported::Module(..) => "a module",
                    };
                    return Err(self.use_err(
                        importer,
                        u,
                        format!("`{}` is {}, not a module", segs[..i].join("."), what),
                        None,
                    ));
                }
            }
        }
        Ok(target)
    }

    /// Runs the `test` blocks of every loaded module. Tests of imported
    /// modules are prefixed with the module name (`json::parses numbers`).
    pub fn run_all_tests(host: &Rc<RefCell<ModuleHost>>) -> Vec<TestOutcome> {
        let (entry, count) = {
            let h = host.borrow();
            (h.entry, h.modules.len())
        };
        let mut out = Vec::new();
        for m in 0..count {
            let (name, tests) = {
                let h = host.borrow();
                let md = &h.modules[m];
                let tests = md.program().tests.clone();
                (md.name.clone(), tests)
            };
            for tb in &tests {
                let interp = Interpreter::with_host(host.clone(), m, Vec::new());
                let res = interp.run_one_test(tb);
                let full = if m == entry {
                    tb.name.clone()
                } else {
                    format!("{}::{}", name, tb.name)
                };
                out.push(TestOutcome {
                    name: full,
                    failure: res.failure,
                });
            }
        }
        out
    }
}

/// Replaces every `use` item line with spaces, keeping line breaks and
/// offsets intact. Used to parse the statements of a source fragment
/// (`cantle eval`, REPL) while its `use` header is resolved separately as a
/// module.
pub fn mask_uses(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_use = trimmed.starts_with("use ") || trimmed.starts_with("pub use ");
        if is_use {
            for ch in line.chars() {
                if ch == '\n' || ch == '\r' {
                    out.push(ch);
                } else {
                    out.push(' ');
                }
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Replaces every line that is not a `use` item with spaces, keeping line
/// breaks and offsets intact (the inverse of [`mask_uses`]).
fn keep_uses(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_use = trimmed.starts_with("use ") || trimmed.starts_with("pub use ");
        if is_use {
            out.push_str(line);
        } else {
            for ch in line.chars() {
                if ch == '\n' || ch == '\r' {
                    out.push(ch);
                } else {
                    out.push(' ');
                }
            }
        }
    }
    out
}

fn render_use_path(path: &[String]) -> String {
    if path.first().map(|s| s.as_str()) == Some(".") || path.first().map(|s| s.as_str()) == Some("..") {
        let mut out = String::new();
        for seg in path {
            match seg.as_str() {
                "." => out.push_str("./"),
                ".." => out.push_str("../"),
                other => out.push_str(other),
            }
        }
        out
    } else {
        path.join(".")
    }
}
