# Projects, packages and modules

A Cantle **project** is a directory with a `Cantle.toml` manifest. A **package** is
the unit that a project publishes to or installs from a **registry**: a directory
with `Cantle.toml`, a source entry file and tests. The `cantle` command creates
projects, installs packages from the registry into a local cache, runs and tests
them, and lets `use` import code from other files and from installed packages.

This page covers the manifest and lockfile formats, the registry index, every
project and package command, how to write and publish a package, the module
resolution rules, and the packages that ship in [`packages/`](../packages/).

## Quick start

```console
$ cantle new hello
Created package `hello` in ./hello
  Cantle.toml
  src/main.cnt
  tests/main_test.cnt
Next steps:
  cd hello
  cantle run
  cantle test
$ cd hello
$ cantle add json
Added `json` ^1.0.0 to Cantle.toml
  installed json 1.0.0 (registry, sha256:e57b6e05fd17)
$ cantle install
  cached    json 1.0.0 (registry, sha256:e57b6e05fd17)
Wrote /home/ada/hello/Cantle.lock
$ cantle run
Hello from hello!
$ cantle test
test package loads ... ok
1 passed, 0 failed
$ cantle remove json
Removed `json` from Cantle.toml and Cantle.lock
```

In `src/main.cnt` the installed package is now a module:

```cnt
use std.io.println
use json

fn main() {
    let doc = json.parse("{{"count": 2}}").unwrap()
    println(json.stringify(doc))
    println(json.get_int(doc, "count").unwrap_or(0))
}
```

```console
$ cantle run
{"count":2}
2
```

## Commands

| Command | What it does |
|---|---|
| `cantle new <name>` | Creates `<name>/` with `Cantle.toml`, `src/main.cnt` and `tests/main_test.cnt`. The name must be a valid package name (lowercase letters, digits, `_`, starting with a letter). |
| `cantle init [dir]` | Adds a `Cantle.toml` to an existing directory (default: the current one), using the directory name as the package name, and creates `src/main.cnt` when it is missing. |
| `cantle add <name>[@<version>]` | Adds the dependency to `Cantle.toml` and installs it immediately. Without a version the newest registry version is recorded as `^<version>`; `cantle add json@^1.0.0` and `cantle add text@1.2.0` also work. |
| `cantle remove <name>` | Removes the dependency from `Cantle.toml` and `Cantle.lock`. Cached files stay in the package cache. |
| `cantle install` | Resolves every dependency of the project, downloads missing packages into the cache, verifies checksums and writes `Cantle.lock`. |
| `cantle list [--json]` | Shows the dependencies with their requirement, locked version, source and whether they are installed. |
| `cantle search [query]` | Lists registry packages (newest version of each) whose name, description or tags match the query (case-insensitive). Without a query it lists every package. |
| `cantle update [name]` | Re-resolves registry dependencies against the current registry index (ignoring the versions in `Cantle.lock`), installs the new versions and rewrites the lockfile. |
| `cantle info <name> [--json]` | Shows a package's description, tags, versions, registry, checksum and files, plus what the current project requires and has locked. |
| `cantle publish [dir]` | Validates a package, computes its checksum and registers the new version in the registry index (for a local registry; see [Publishing](#publishing-a-package)). |

Every command accepts `-h` / `--help` for its own help text. The global options
`--json` (for `lex`, `parse`, `check`, `list`, `search`, `info`) and
`--registry <dir|url>` go before or after the command name.

`cantle run`, `cantle test` and `cantle repl` work inside a project without a
file argument:

- `cantle run` runs the `entry` from `Cantle.toml` (default `src/main.cnt`).
- `cantle test` runs `tests/` when it exists, otherwise the package entry.
- `cantle repl` opens a session that can `use` the project's own modules and its
  installed dependencies. If a dependency is missing the REPL warns on stderr
  and continues with the standard library only.

### Sample output

```console
$ cantle list
dependencies of `hello` 0.1.0:
  json       ^1.0.0         1.0.0 (installed)
$ cantle list --json
{"package":"hello","version":"0.1.0","dependencies":[{"name":"json","requirement":"^1.0.0","locked":"1.0.0","source":"registry","installed":true}]}
$ cantle search json
NAME         VERSION  DESCRIPTION
json         1.0.0    JSON reader and writer: parse, stringify, pretty-print and access values
$ cantle info json
json 1.0.0
  JSON reader and writer: parse, stringify, pretty-print and access values
  tags: json, parser, serialization, data
  versions: 1.0.0
  registry: /home/ada/cantle/packages
  checksum: sha256:e57b6e05fd17f0623d66c8cd0c9e3d13f026ff9b10a5680e55dbe9d2892bc6d5
  this project: requires `^1.0.0`, locked to 1.0.0 (installed)
```

`cantle list --json` is a single JSON object; `cantle search --json` returns
`{"registry","query","packages":[...]}` and `cantle info --json` returns
`{"name","description","tags","latest","versions","registry","checksum","files"}`.

## `Cantle.toml`

```toml
[package]
name = "hello"
version = "0.1.0"
entry = "src/main.cnt"
description = "My first Cantle program"
license = "MIT"
authors = ["Ada Lovelace"]

[dependencies]
json = "^1.0.0"
text = { path = "../text" }
```

| Field | Meaning | Required |
|---|---|---|
| `name` | Package and module name: lowercase letters, digits and `_`, starting with a letter. `use <name>` imports the package. | Yes |
| `version` | `MAJOR.MINOR.PATCH`. Defaults to `0.1.0`. | No (recommended) |
| `entry` | Entry module of the package, relative to the project root. Defaults to `src/main.cnt`. | No |
| `description` | One-line description shown by `search`/`info`. Required by `cantle publish`. | For publishing |
| `license` | SPDX expression or short name. | No |
| `authors` | List of strings. | No |
| `[dependencies]` | `name = "<requirement>"` for registry packages, `name = { path = "<dir>" }` for a package directory on disk. | No |

Version requirements: an exact version (`"1.2.3"`), a caret requirement
(`"^1.2.3"` means `>=1.2.3` with the same major version), `">=1.2.3"`, or `"*"` /
`"latest"` for any version. The newest matching version in the registry wins.

A `path` dependency is not copied: the interpreter loads the package straight
from that directory, and `Cantle.lock` records it with `source = "path"`. This
is the way to develop a package and its consumer side by side.

## `Cantle.lock`

`cantle install`, `cantle add`, `cantle update` and `cantle remove` write
`Cantle.lock` next to the manifest. Check it into version control.

```toml
# Generated by `cantle install`. Do not edit by hand.
version = 1

[[package]]
name = "json"
version = "1.0.0"
source = "registry"
checksum = "sha256:e57b6e05fd17f0623d66c8cd0c9e3d13f026ff9b10a5680e55dbe9d2892bc6d5"

[[package]]
name = "text"
version = "0.2.0"
source = "path"
checksum = "sha256:..."
path = "../text"
```

`cantle install` keeps the versions already recorded in the lockfile as long as
they still satisfy the manifest requirement; `cantle update` ignores the lockfile
and resolves against the registry again. When a program runs, a registry
dependency must be present in the cache at the locked version, otherwise the
command stops with:

```
error: dependency `json` 1.0.0 is not installed; run `cantle install`
```

## Registry

A registry is a directory (or a base URL) that contains `index.json` and the
package directories it points at. The repository's own registry is
[`packages/`](../packages/): the fifteen standard packages and a generated
`index.json`.

### `index.json`

```json
{
  "schema": 1,
  "packages": [
    {
      "name": "json",
      "version": "1.0.0",
      "description": "JSON reader and writer: parse, stringify, pretty-print and access values",
      "tags": ["json", "parser", "serialization", "data"],
      "path": "json",
      "checksum": "sha256:e57b6e05fd17f0623d66c8cd0c9e3d13f026ff9b10a5680e55dbe9d2892bc6d5",
      "files": ["Cantle.toml", "src/json.cnt", "tests/json_test.cnt"]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `schema` | Index format version; currently `1`. |
| `name`, `version` | Package name and exact version. A package may appear several times with different versions. |
| `description`, `tags` | Free text used by `search`. |
| `path` | Directory of the package, relative to the registry root (`json`, `algo`, ...). |
| `checksum` | `sha256:` + the SHA-256 of the package contents (see below). |
| `files` | Every file of the package, as sorted relative paths with `/` separators. |

The package checksum is the SHA-256 of the concatenation of
`"<relative path>\n<sha256 of the file contents>\n"` records, sorted by path.
Hidden entries (`.git`, `.DS_Store`, ...), `target/` and `Cantle.lock` are not
part of a package. The same rule is used by `cantle publish`, `cantle install`
and [`scripts/build-index.py`](../scripts/build-index.py).

### Where the registry comes from

`cantle` picks the registry in this order:

1. `--registry <dir|url>` on the command line (a value starting with `http://` or
   `https://` is a remote registry, anything else is a directory).
2. The `CANTLE_REGISTRY` environment variable (same syntax).
3. A source checkout: `cantle` walks up from the current directory and from the
   directory of the running binary looking for `packages/index.json`. Running
   the binary built from this repository therefore uses the repository's
   packages without any configuration.
4. The public registry URL:
   `https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/packages`.

Remote registries are read with `curl`: `cantle` fetches
`<url>/index.json` and then each file as `<url>/<path>/<file>`. There is no
upload endpoint; a remote registry is whatever a Git repository or web server
serves at that URL. When the index cannot be fetched the command stops with a
clear message:

```
error: cannot fetch `https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/packages/index.json`: curl: (22) The requested URL returned error: 404
```

To try the toolchain completely offline, point `--registry` or `CANTLE_REGISTRY`
at a local directory (or use the repository checkout, which is found
automatically).

### Cache layout

Downloaded packages live in `$CANTLE_HOME/packages/<name>/<version>/`:

```
~/.cantle/                      # or $CANTLE_HOME
└─ packages/
   ├─ json/
   │  └─ 1.0.0/
   │     ├─ Cantle.toml
   │     ├─ src/json.cnt
   │     └─ tests/json_test.cnt
   └─ mathx/
      └─ 1.0.0/
```

`CANTLE_HOME` defaults to `~/.cantle` (the installer uses the same directory for
the binary). A cached package is reused only when its checksum still matches the
index; a damaged or outdated cache entry is replaced on the next install, and a
download whose checksum does not match the index is rejected:

```
error: checksum mismatch for package `json` 1.0.0: the registry index says `sha256:...` but the downloaded files hash to `sha256:...`; the download may be corrupt
```

## Writing a package

```
my_package/
├─ Cantle.toml
├─ src/
│  └─ my_package.cnt      # the entry module (or src/main.cnt with `entry = "src/main.cnt"`)
└─ tests/
   └─ my_package_test.cnt
```

1. **Manifest.** `name` must be the module name people will write in `use`, and
   the entry file is `src/<name>.cnt` unless `entry` says otherwise. Add a
   `description`; `cantle publish` requires it.
2. **Public API.** Everything a consumer may use is marked `pub`: `pub fn`,
   `pub struct`, `pub enum`, `pub const`, `pub use`. Anything without `pub`
   stays private to its module; importing it is an error
   (`` `helper` is private in module `my_package` ``).
3. **Doc comments.** `///` documents the item below it, `//!` at the top of the
   file documents the module. They are ordinary comments to the interpreter and
   are there for readers.
4. **Tests.** Put `test "name" { ... }` blocks in `tests/` (or at the end of the
   module). `cantle test` inside the package directory runs them; a consumer
   that imports the package does not run them.
5. **Dependencies.** A package may depend on other packages; they are declared
   in its own `Cantle.toml` and imported with `use other`.

```cnt
//! Small text helpers.

/// Returns the text with its first letter upper-cased.
pub fn capitalize(text: String) -> String {
    if text.is_empty() {
        return text
    }
    let first = text.slice(0, 1).to_uppercase()
    let rest = text.slice(1, text.len())
    "{first}{rest}"
}

fn helper() -> Int { 1 }   // private

test "capitalize" {
    expect capitalize("cantle") == "Cantle", "capitalizes the first letter"
}
```

## Publishing a package

`cantle publish [dir]` (default: the current directory) validates the package
and registers it:

1. `Cantle.toml` must parse and have a non-empty `description`.
2. The entry file must exist.
3. The file list and checksum are computed with the same rules as `install`.
4. Tags for search are derived from the description: up to six distinct
   lowercase words of four or more characters.

For a **local registry** the package directory must be inside the registry
directory (for example `packages/my_package` in this repository), and
`index.json` is updated in place (created if missing):

```console
$ cp -r my_package packages/my_package
$ cantle publish packages/my_package --registry packages
Published my_package 0.1.0 to the registry `/home/ada/cantle/packages`
  checksum: sha256:2aeca8d62c570a44da6b7334a7f8df1d8e6919593fc829f2153ff9a417fdec4c
  files: 3
  updated: /home/ada/cantle/packages/index.json
```

Publishing a new version of an existing package replaces the index entry with
the same name and version and keeps the other versions.

For a **remote registry** nothing is uploaded: `cantle publish` prints the index
entry so it can be added to the repository's `packages/index.json`. In this
repository, run `python3 scripts/build-index.py` after adding or changing a
package; it regenerates `packages/index.json` for all packages under
`packages/` (curated tags, sorted files, the same checksum algorithm) and
`--check` verifies that the checked-in index is up to date.

```console
$ python3 scripts/build-index.py
wrote /home/ada/cantle/packages/index.json with 9 packages:
  algo 1.0.0  sha256:2aeca8d62c57…  (3 files)
  cli 1.0.0  sha256:73d68375fb85…  (3 files)
  ...
$ python3 scripts/build-index.py --check
/home/ada/cantle/packages/index.json is up to date (9 packages)
```

## Modules and `use`

A Cantle program is a tree of modules; each `.cnt` file is one module with its
own functions, types, constants, tests and top-level state. The file passed to
`cantle run` (or the package entry) is the entry module. A `use` declaration
loads another module once and brings names from it into the current file.

```cnt
use std.io.println          // a standard library item
use greeter                 // a file next to this one (greeter.cnt)
use ./util/text             // a relative path: util/text.cnt
use ../shared               // a parent directory: ../shared.cnt
use sub.mod                 // sub/mod.cnt, or src/sub/mod.cnt in a project
use json                    // an installed package (or the package itself)
use json.parse              // one public item of a package
use json.*                  // every public item of a package
use util.text as text       // an alias; the module is then `text.capitalize(...)`
pub use util.text           // re-export: importers of this module see `text` too
```

Resolution rules, in order:

1. **Relative paths.** `use ./name`, `use ../name`, `use ./sub/name` resolve
   against the importing file's directory. `name.cnt` or `name/mod.cnt` are
   accepted.
2. **Plain paths.** `use name` / `use sub.name` look for `name.cnt` next to the
   importing file, then in the `src/` directory of the enclosing project (the
   nearest `Cantle.toml`), with sub-paths as directories (`sub/name.cnt`).
3. **Packages.** `use pkg` / `use pkg.item` loads the package's entry module
   `src/<pkg>.cnt` when `pkg` is the name of the importing package or a
   dependency declared in `Cantle.toml`.
4. **Standard library.** `use std.io.println`, `use std.math.*` and the other
   built-ins (see [compiler/README.md](../compiler/README.md#standard-library))
   resolve without a file.

Rules that apply everywhere:

- **Only `pub` items are visible** outside their module. `pub use` re-exports
  the imported names; `use` alone keeps them private to the importing module.
- **Modules have their own namespaces.** Importing a module does not leak its
  other names into the importer, and two modules may define functions with the
  same name. Access is through the module (`text.capitalize("a")`) or through a
  selective import (`use util.text.capitalize` brings the function into scope).
- **Each file is loaded once**, even if several modules import it; its state is
  shared by all importers.
- **Modules may import other modules**, including in a chain
  (`main → greeter → util.text`).
- **Cycles are errors.** `a.cnt` using `b.cnt` which uses `a.cnt` stops with
  `circular module dependency: a.cnt -> b.cnt -> a.cnt`.
- **Errors point at the `use` line** in the importing file:

  ```
  error: cannot find module `./nope`
    --> src/main.cnt:2:1
  error: `hidden` is private in module `secret`
    --> src/main.cnt:3:1
  error: cannot find module `x` in package `json`
  ```

- **`cantle check`, `cantle run`, `cantle eval`, `cantle test` and `cantle repl`**
  all understand modules. `cantle test` runs the `test` blocks of imported
  modules too and prefixes them with the module name (`text::capitalize`).
  `cantle run` and `cantle test` type check every module they load before
  running anything; `--no-check` skips the checker.
- **Runtime errors inside a module** report the module's file, line and column.

A complete multi-file example lives in
[`examples/modules/`](../examples/modules/):

```
examples/modules/
├─ main.cnt          # use greeter; use util.text as text
├─ greeter.cnt       # const GREETING; pub fn greet; pub fn summary (uses util.text)
└─ util/
   └─ text.cnt       # pub fn capitalize; pub fn repeat
```

```console
$ cantle run examples/modules/main.cnt
Hello, Ada!
Hello, Grace!
Hello, Linus!
------------------------------
Hello, Ada! | Hello, Grace! | Hello, Linus!
```

## Standard packages

Fifteen packages ship in [`packages/`](../packages/): the core libraries (`json`, `mathx`, `random`, `time`, `strings`, `collections`, `term`, `cli`, `algo`), the AI packages (`tensor`, `ml`), the server packages (`http`, `auth`, `db`) and the 2D game package (`game`). Each has a `Cantle.toml`, an
entry module under `src/`, a test file under `tests/` and `///` documentation on
its public items. All of them are written in Cantle and pass `cantle test` in
their own directory (178 test blocks in total). See also [AI.md](AI.md), [SERVER.md](SERVER.md) and [GAMES.md](GAMES.md).

| Package | Description | Highlights |
|---|---|---|
| [`json`](../packages/json) | JSON reader and writer | `parse`, `parse_detailed`, `stringify`, `pretty`, `quote`, `escape`, `array`, `object`, `of_*` constructors, `get`, `index`, `at`, `as_int/float/string/bool/array/object`, `get_string/int/float/bool/array/object`, `is_null`, `kind_of`, `len_of`; `Json` enum |
| [`mathx`](../packages/mathx) | Integer and float math helpers | `gcd`, `lcm`, `is_prime`, `primes_up_to`, `prime_factors`, `factorial`, `fib`, `isqrt`, `pow_int`, `digit_sum`, `digit_count`, `reverse_int`, `clamp`, `clamp_int`, `lerp`, `inverse_lerp`, `to_radians`, `to_degrees`, `hypot`, `round_half_up`, `round_to`, `sum_of`, `mean`, `median`, `variance`, `stddev`, `min_of`, `max_of`, `remap`; `PI`, `TAU`, `E` |
| [`random`](../packages/random) | Deterministic pseudo-random numbers | `Rng` (seeded generator), `create`, `shuffle`, `pick`; reproducible sequences, ranges and sampling |
| [`time`](../packages/time) | UTC dates and times | `now_ms`, `now_ns`, `now_s`, `DateTime`, `format_iso`, `format_timestamp`, `format_duration`, `Stopwatch`, `start_stopwatch`, `sleep_ms`, `civil_from_days`, `days_from_civil`, `weekday_name`, `month_name`, `is_leap_year`, `days_in_month`, `add_days`, `start_of_day_ms`; `SECOND_MS` ... `DAY_MS` |
| [`strings`](../packages/strings) | Text helpers | `lines`, `words`, `join`, `reverse`, `reverse_words`, `capitalize`, `title_case`, `camel_case`, `pascal_case`, `snake_case`, `kebab_case`, `pad_left`, `pad_right`, `center`, `truncate`, `truncate_with`, `count`, `strip_prefix`, `strip_suffix`, `is_blank`, `repeat`, `squish`, `slugify`, `indent`, `between`, `wrap` |
| [`collections`](../packages/collections) | List and map utilities | `range`, `range_step`, `chunk`, `windows`, `unique`, `flatten`, `zip`, `unzip`, `frequencies`, `frequencies_int`, `sorted_copy`, `is_sorted`, `binary_search`, `find_index`, `sum`, `sum_floats`, `average`, `min_of`, `max_of`, `take_first`, `drop_first`, `concat`, `rotate_left`, `rotate_right`, `merge_sorted`, `repeat_list`, `reversed`, `filled` |
| [`term`](../packages/term) | Terminal text styling | ANSI `style`, colors (`red`, `green`, ...), `bold`, `dim`, `italic`, `underline`, `inverse`, `heading`, `ok`, `warn`, `fail`, `info`, `badge`, `strip_ansi`, `visible_len`, `pad_visible`, `box`, `table`, `progress_bar`, `term_width`, `clear_screen`, `clear_line`, `move_to`, `spinner_frame`; `RESET` |
| [`cli`](../packages/cli) | Command-line argument parsing and plain-text output | `Args` (`parse`, `from_env`, `has`, `value`, `value_or`, `positional`, `positional_or`, `command`, `count`, `is_empty`, `all`), `is_flag_token`, `flag_name`, `option_value`, `usage`, `error`, `warn`, `info`, `success`, `require_positional`, `require_value`, `int_value` |
| [`algo`](../packages/algo) | Classic algorithms | `linear_search`, `binary_search`, `bubble_sort`, `insertion_sort`, `merge_sort`, `quick_sort`, `levenshtein`, `normalize_text`, `is_palindrome`, `is_anagram`, `two_sum`, `max_subarray_sum`, `caesar_shift`, `run_length_encode`, `run_length_decode`, `longest_common_prefix` |

```console
$ cd packages/json && cantle test
test parses scalar values ... ok
...
10 passed, 0 failed
```

The package tests are the best usage examples: every function has a `test` block
in `packages/<name>/tests/<name>_test.cnt`, and the `///` comment above each
public function shows its contract.

## Limits

- **No transitive resolution.** `cantle install` resolves the direct
  dependencies listed in `Cantle.toml`; a dependency's own dependencies are not
  installed automatically. A package that needs another package either declares
  it in its consumer or is consumed as a `path` dependency next to it.
- **One version per package.** There is no version-conflict solver: the lockfile
  records one version per name and `cantle install` keeps locked versions while
  they satisfy the requirement.
- **No upload, no accounts.** A remote registry is read-only static files
  (`index.json` plus package files) fetched with `curl`; publishing to it means
  committing the files and index entry to that repository. Local registries are
  updated in place by `cantle publish`.
- **No private registries or authentication.** Only plain directories and
  `http(s)` URLs served without credentials are supported.
- **No build step.** Packages are interpreted from source; there are no
  compiled artifacts, features, optional dependencies or target-specific
  sections.
