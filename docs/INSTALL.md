# Installing Cantle

The `cantle` command is a single binary that contains the lexer, parser,
interpreter, REPL and package manager. It installs with one line on Linux,
macOS and Termux (`curl ... | sh`), on Windows PowerShell (`irm ... | iex`) and
on Windows CMD (`install.cmd`), and it can also be built from source with
Cargo.

## One-line install

Linux, macOS and Termux (POSIX `sh`):
```sh
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh
```

Windows 10/11, 64-bit, PowerShell 5.1 or newer:
```powershell
irm https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.ps1 | iex
```

Windows 10/11, 64-bit, Command Prompt (CMD):
```bat
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.cmd -o "%TEMP%\cantle-install.cmd" && "%TEMP%\cantle-install.cmd"
```

The script is plain POSIX `sh` and does this:

1. Detects the operating system and processor (`Linux`/`Darwin` × `x86_64`/`aarch64`).
2. Downloads the matching prebuilt release from GitHub
   (`cantle-<target>.tar.gz` from the latest release, or from release `v<version>`
   when `--version` is given).
3. If no prebuilt binary is available for the machine, clones the repository and
   builds `compiler/` with `cargo build --release`. Cargo is installed through
   `rustup` (minimal profile, no shell changes) when it is missing.
4. Copies the binary to `$CANTLE_HOME/bin/cantle` (default `~/.cantle/bin/cantle`)
   and makes it executable.
5. Adds that directory to `PATH` in the shell configuration file
   (`~/.bashrc`, `~/.zshrc`, `~/.config/fish/config.fish`, or `~/.profile`).
6. Runs `cantle --version` to check the installation.

The script is safe to run again: the `PATH` block is written once between
`# >>> cantle >>>` and `# <<< cantle <<<` markers, and the binary is replaced
atomically.

### Options

Pass options through `sh`:

```sh
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh -s -- --version 0.3.0
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh -s -- --no-modify-path
```

| Option | Meaning |
|---|---|
| `--version <v>` | Install release `v<v>` instead of the latest release. |
| `--from <dir>` | Build from a local Cantle checkout instead of downloading (useful for development or offline machines). |
| `--no-modify-path` | Install the binary but leave shell configuration files alone. |
| `-h`, `--help` | Print the installer's help. |

| Environment variable | Meaning |
|---|---|
| `CANTLE_HOME` | Install root, default `$HOME/.cantle`. The binary goes to `$CANTLE_HOME/bin/cantle` and installed packages are cached in `$CANTLE_HOME/packages/`. |

```console
$ curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh
Cantle installer: Linux x86_64 -> x86_64-unknown-linux-gnu
Looking for a prebuilt binary: https://github.com/UltraStudios-Company/cantle/releases/latest/download/cantle-x86_64-unknown-linux-gnu.tar.gz
No prebuilt binary is available for x86_64-unknown-linux-gnu; building from source instead.
Fetching the source from https://github.com/UltraStudios-Company/cantle (main)...
Building the compiler in release mode (this takes a minute)...
Installed /home/ada/.cantle/bin/cantle
Added /home/ada/.cantle/bin to PATH in /home/ada/.bashrc
cantle 0.3.0

Cantle is installed. Open a new terminal, or run:
    export PATH="/home/ada/.cantle/bin:$PATH"
Then try:
    cantle new hello && cd hello && cantle run
    cantle repl
```

### Building from a local checkout

```sh
sh install.sh --from /path/to/cantle
```

This skips the download and runs `cargo build --release` in
`/path/to/cantle/compiler`, then installs the resulting binary the same way. It
works without network access as long as the Cargo dependencies are already
downloaded (`~/.cargo`).

### After installing

Open a new terminal (or run the `export PATH=...` line the installer prints), then:

```sh
cantle --version
cantle new hello
cd hello
cantle run
cantle repl
```

The binary installed this way looks for packages in the public registry
(`https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/packages`) unless
`--registry` or `CANTLE_REGISTRY` says otherwise. To use the packages that ship
with the repository, point it at a checkout:

```sh
export CANTLE_REGISTRY=/path/to/cantle/packages
cantle search
```

See [PACKAGES.md](PACKAGES.md) for the registry rules, `cantle add`, `install`,
`publish` and the module system.

## Windows
`install.ps1` (PowerShell 5.1+ or PowerShell 7) detects 64-bit Windows and
downloads `cantle-x86_64-pc-windows-gnu.zip` from the latest release (or `v<version>`
with `-Version`), unpacks `cantle.exe` to `%CANTLE_HOME%\bin\cantle.exe`
(default `%USERPROFILE%\.cantle\bin\cantle.exe`), adds that directory to the
user `PATH` (no administrator rights needed; the user registry value is updated)
and runs `cantle.exe --version`. On Windows on Arm the x64 build is installed and
runs under the system's x64 emulation. 32-bit Windows is not supported.
`install.cmd` is a small wrapper for CMD: it downloads `install.ps1` with the
PowerShell that ships with Windows and runs it with the same arguments.

```powershell
# PowerShell: latest release
irm https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.ps1 | iex
# a specific release
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.ps1))) -Version 0.3.0
# from a local checkout (run inside the checkout)
.\install.ps1 -From C:\src\cantle
.\install.ps1 -Help
```

```bat
:: CMD
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.cmd -o "%TEMP%\cantle-install.cmd" && "%TEMP%\cantle-install.cmd"
```

Open a new terminal afterwards so `PATH` is reloaded, then run `cantle --version`,
`cantle new hello`, `cd hello` and `cantle run`.

Windows notes:
- `std.process.run` works. POSIX process calls without a Windows equivalent
  (`std.sys.fork`, `exec`, `waitpid`, `kill`, `getuid`, `geteuid`) return an
  error; use `std.process.run` instead.
- `std.sys.mmap`/`munmap`/`mprotect` are backed by `VirtualAlloc`/`VirtualFree`/
  `VirtualProtect`; `std.crypto.random_*` uses `BCryptGenRandom`.
- The native x86 code generator (`cantle build`) needs GNU `as` and `ld`
  (for example from MSYS2 or MinGW-w64) on `PATH`, or `CANTLE_AS`/`CANTLE_LD`
  pointing at them; `cantle run`, `check`, `test`, `repl`, `build --target web`
  and `cantle ui` do not need them.
- The prebuilt `cantle.exe` is compiled with the GNU toolchain
  (`x86_64-pc-windows-gnu`) and links only Windows system DLLs.

## Termux (Android)
In Termux on an arm64 Android device (Android 7.0 / API 24 or newer):
```sh
pkg install curl
curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.sh | sh
```
`install.sh` recognises Termux (`TERMUX_VERSION`, `PREFIX`, or the Termux
prefix directory), downloads `cantle-aarch64-linux-android.tar.gz`, installs
`~/.cantle/bin/cantle` (override the root with `CANTLE_HOME`) and adds it to
`~/.bashrc` (and `~/.profile` or the fish config when present). Open a new
Termux session or run the `export PATH=...` line it prints.

Termux notes:
- The prebuilt binary is built for Android's bionic C library (API 24+) and
  links only `libc`, `libm` and `libdl`; no other Termux packages are required.
- Cantle UI has no native desktop window on Android: `cantle ui run` prints a
  hint and exits. Render interfaces headlessly instead:
  `cantle ui render app.cnt --screenshot out.png` (also `--svg`, `--html`).
- `cantle build` (the native x86 code generator) needs GNU `as`/`ld` for
  aarch64, which Termux does not ship by default; use `cantle run`, `cantle test`,
  `cantle check`, `cantle repl` and `cantle build --target web` instead.
- 32-bit (`arm`) and `x86_64` Android devices have no prebuilt binary; the
  installer stops with a message asking for an arm64 device.

## Building from source

Requires Rust 1.75 or newer and Cargo.

```sh
cd compiler
cargo build --release
./target/release/cantle --version
```

The binary has no runtime dependencies beyond the system C library; it uses
`curl` (or `wget`) only when it talks to a remote registry.

To run the test suite:

```sh
cargo test --workspace
```

## Platforms

| Platform | Prebuilt release | Build from source |
|---|---|---|
| Linux x86_64 | `cantle-x86_64-unknown-linux-gnu.tar.gz` | Yes |
| Linux aarch64 | `cantle-aarch64-unknown-linux-gnu.tar.gz` | Yes |
| macOS x86_64 | `cantle-x86_64-apple-darwin.tar.gz` | Yes |
| macOS Apple silicon | `cantle-aarch64-apple-darwin.tar.gz` | Yes |
| Windows x86_64 (10/11) | `cantle-x86_64-pc-windows-gnu.zip` (`cantle.exe`) | Yes, with Rust and a C linker (MSVC Build Tools or MinGW) |
| Termux / Android arm64 | `cantle-aarch64-linux-android.tar.gz` | Yes, with Rust and the Android NDK |

A prebuilt archive is expected to contain a single executable named `cantle` at
the top level. When no archive exists for the platform, the installer builds from
source, so the one-line install works on every Linux/macOS machine with `curl`,
`git` and (possibly auto-installed) Cargo.

## Uninstalling

Remove the install directory and the `PATH` block:

```sh
rm -rf "${CANTLE_HOME:-$HOME/.cantle}"
```

Then delete the lines between `# >>> cantle >>>` and `# <<< cantle <<<` from your
shell configuration file (`~/.bashrc`, `~/.zshrc`, `~/.config/fish/config.fish`
or `~/.profile`).

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `cantle: command not found` after installing | The current shell has not read the updated configuration. Open a new terminal or run the `export PATH="...:$PATH"` line printed at the end of the install. |
| `error: cannot fetch ...: curl: (22) ... 404` from `cantle search`/`add`/`install` | The public registry URL did not return `index.json` (for example when the repository has not published `packages/index.json` on `main` yet). Use `--registry <dir>` or `CANTLE_REGISTRY=<dir>` with a local registry, such as the `packages/` directory of a checkout. |
| `unsupported operating system` / `unsupported processor` | The installer has no prebuilt target for the machine. Build with `--from <dir>` on a supported OS, or use Cargo directly. |
| `Cargo was not found; installing the Rust toolchain...` then a network error | `rustup` needs `curl` and network access. Install Rust manually (`https://rustup.rs`) and run the installer again. |
| `error: git is required to fetch the source` | Install `git`, or download a checkout and pass `--from <dir>`. |
