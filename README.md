
Official CI and release builds target Linux x86_64 and Windows x86_64. macOS is no longer supported. Any macOS archives or instructions below refer to historical releases only.
<p align="center">
  <img src="https://diegopn.github.io/potoo-site/src/assets/images/language-interpreter-icon.svg?v=1c651ca7" alt="Potoo IDE language interpreter icon" width="120" />
</p>

<h1 align="center">Égua Interpreter</h1>

<p align="center">An independent Rust interpreter library and CLI for the Égua programming language.</p>

<p align="center">
  <a href="https://github.com/diegopn/potoo-egua-interpreter/releases/latest">Download</a> ·
  <a href="https://diegopn.github.io/potoo-site/">Website</a> ·
  <a href="https://diegopn.github.io/potoo-site/manual/egua/">User manual</a>
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img alt="Rust" src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white"></a>
  <a href="https://doc.rust-lang.org/cargo/"><img alt="Cargo" src="https://img.shields.io/badge/Cargo-DEA584?style=for-the-badge&logo=rust&logoColor=white"></a>
  <img alt="Rust library" src="https://img.shields.io/badge/Rust_library-4A86CF?style=for-the-badge">
  <img alt="CLI" src="https://img.shields.io/badge/CLI-6A4C93?style=for-the-badge">
</p>

Run Portuguese Égua programs from a CLI or connect the language runtime to a Rust host.

**Key features**

- Follow the pinned Égua 1.3.16 syntax, expression rules, and runtime values.
- Use arrays, dictionaries, first-class functions, closures, and recursion.
- Write classes, methods, modules, conditionals, loops, and returns.
- Load modules through a resolver or the standalone CLI.
- Connect output, HTTP, date, delay, randomness, and module loading through Host.


Égua is an interpreted programming language with Portuguese syntax, designed for teaching programming. It has first-class functions, classes, modules, and standard libraries. This interpreter targets [Égua v1.3.16](https://github.com/eguadev/egua/tree/v1.3.16).

## Original language references

- [Official Égua language documentation](https://egua.dev/)
- [Égua v1.3.16 source](https://github.com/eguadev/egua/tree/v1.3.16/src)
- [Égua v1.3.16 MIT license](https://github.com/eguadev/egua/blob/v1.3.16/LICENSE)

See [reference coverage](REFERENCE-COVERAGE.md) for the selected version, tested areas, and host-dependent behavior.

## Source example

```egua
var total = 2 + 3;
escreva(total);
```

## Development

Use Rust 1.93 or later for local development. Run these commands from the repository root:

```sh
cargo fmt --all -- --check
cargo check --locked
cargo test --locked --all-targets
```

## Standalone command-line runner

### Run a source file or open the console

Pass one UTF-8 source file to execute it, or run without arguments to open the interactive console:

```sh
potoo-egua programa.egua
potoo-egua
```

The console evaluates one submitted line at a time and keeps global variables in a shared session. Program output goes to standard output. Diagnostics go to standard error with a phase, line, and column and, for file execution, the source path. Passing more than one argument prints usage and returns status 64.

The CLI resolves entry-program and interactive console imports from the working directory.
While executing an imported module, it uses that module's directory. The CLI uses `curl`
on the system path for HTTP and the system's local time zone for dates. Install `curl` to use
the `requisição` HTTP functions in the CLI; requests are limited to HTTP and HTTPS and have
a 30-second timeout.

## Install a prebuilt runner

The v0.4.0 release provides native CLI packages for Linux x86_64 (GNU), Windows x86_64 (MSVC), Intel macOS x86_64, and Apple silicon macOS arm64. Download your platform's archive and `SHA256SUMS` from the [latest release](https://github.com/diegopn/potoo-egua-interpreter/releases/latest), then run the commands below from the folder containing both files. Each archive contains `potoo-egua` (or `potoo-egua.exe` on Windows) and the repository license. Replace `programa.egua` with your source file; the release package does not include a sample file.

The CLI can also open an interactive console when run without a source file. Its HTTP functions require the system's `curl` command on `PATH`; requests support HTTP and HTTPS and time out after 30 seconds.

### Linux x86_64 (GNU)

```sh
set -euo pipefail
asset="potoo-egua-interpreter-v0.4.0-x86_64-unknown-linux-gnu.tar.gz"
grep -F "  $asset" SHA256SUMS | sha256sum --check -
tar -xzf "$asset"
mkdir -p "$HOME/.local/bin"
install -m 755 "${asset%.tar.gz}/potoo-egua" "$HOME/.local/bin/potoo-egua"
export PATH="$HOME/.local/bin:$PATH"
potoo-egua programa.egua
```

To keep the command available in new Linux sessions, add the `export PATH="$HOME/.local/bin:$PATH"` line to your shell profile.

### Windows x86_64 (MSVC, PowerShell)

```powershell
$archive = "potoo-egua-interpreter-v0.4.0-x86_64-pc-windows-msvc.zip"
$line = Get-Content .\SHA256SUMS | Where-Object { $_.EndsWith("  $archive") } | Select-Object -First 1
if (-not $line) { throw "No SHA256SUMS entry found for $archive" }
$expected = ($line -split '\s+')[0]
$actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) { throw "SHA-256 mismatch for $archive" }
$installDir = Join-Path $env:USERPROFILE ".local\bin"
New-Item -ItemType Directory -Force $installDir | Out-Null
Expand-Archive -LiteralPath $archive -DestinationPath $installDir
$exe = Join-Path $installDir "potoo-egua-interpreter-v0.4.0-x86_64-pc-windows-msvc\potoo-egua.exe"
& $exe .\programa.egua
```

To run `potoo-egua.exe` from any folder, add `$env:USERPROFILE\.local\bin\potoo-egua-interpreter-v0.4.0-x86_64-pc-windows-msvc` to your user `Path` environment variable in Windows Settings.

### Intel macOS x86_64

```sh
set -euo pipefail
asset="potoo-egua-interpreter-v0.4.0-x86_64-apple-darwin.tar.gz"
grep -F "  $asset" SHA256SUMS | shasum -a 256 -c -
tar -xzf "$asset"
mkdir -p "$HOME/.local/bin"
install -m 755 "${asset%.tar.gz}/potoo-egua" "$HOME/.local/bin/potoo-egua"
export PATH="$HOME/.local/bin:$PATH"
potoo-egua programa.egua
```

### Apple silicon macOS arm64

```sh
set -euo pipefail
asset="potoo-egua-interpreter-v0.4.0-aarch64-apple-darwin.tar.gz"
grep -F "  $asset" SHA256SUMS | shasum -a 256 -c -
tar -xzf "$asset"
mkdir -p "$HOME/.local/bin"
install -m 755 "${asset%.tar.gz}/potoo-egua" "$HOME/.local/bin/potoo-egua"
export PATH="$HOME/.local/bin:$PATH"
potoo-egua programa.egua
```

On macOS, add the `export PATH="$HOME/.local/bin:$PATH"` line to `~/.zprofile` to keep the command available in future sessions.

## Install from source

Install [Rust and Cargo](https://www.rust-lang.org/tools/install) first. This project requires Rust 1.93 or newer.

```sh
git clone --branch main https://github.com/diegopn/potoo-egua-interpreter.git
cd potoo-egua-interpreter
cargo install --path . --locked --bin potoo-egua
```

Cargo places the executable in its configured binary directory, usually `~/.cargo/bin`. Add that directory to your `PATH` if the `potoo-egua` command is not found.

To build without installing:

```sh
cargo build --release --locked --bin potoo-egua
```

The executable is written to `target/release/` (`potoo-egua.exe` on Windows).

## Use as a Rust library

Use `parse` and `ParsedProgram::resolve` to prepare source, or `check` to validate
it without execution. `run` writes output to a Rust stream. `run_with_host` accepts a
`Host` for output, imports, HTTP, time, waiting, random seeds, and execution callbacks.
`Session` retains globals between submissions and can execute a resolved `Program`.

Add a local checkout as a path dependency:

```toml
[dependencies]
potoo-egua-interpreter = { path = "../potoo-egua-interpreter" }
```

This minimal example executes a program and captures its output:

```rust
use potoo_egua_interpreter::{check, run};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "var total = 2 + 3;\nescreva(total);";
    check(source)?;

    let mut output = Vec::new();
    run(source, &mut output)?;
    print!("{}", String::from_utf8(output)?);
    Ok(())
}
```

The host can inspect variables at statement boundaries and cancel execution. The library
leaves file and HTTP access to the host: implement `Host::load_module` for file imports and
`Host::request` for HTTP. It caps function-call nesting at 128, file-import nesting at 64,
and HTTP JSON nesting at 128 levels to bound runaway programs and serialization work.
`Session` is the entry point for an interactive console that retains global variables.

## License

This project is licensed under [GPL-3.0-or-later](LICENSE).

## Support

If this interpreter is useful in your work, you can support its continued development:

<p align="left">
  <a href="https://github.com/sponsors/diegopn"><img alt="Become a sponsor" src="https://img.shields.io/badge/Become_a_sponsor-EA4AAA?style=for-the-badge&logo=githubsponsors&logoColor=white"></a>
</p>

## Project policies

- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Contributing](CONTRIBUTING.md)
- [Security Policy](SECURITY.md)

## DOI and citation

No Figshare DOI is assigned for this project. Use the repository's [main branch](https://github.com/diegopn/potoo-egua-interpreter/tree/main) as the source.

Suggested reference (ABNT NBR 6023:2018):

> NASCIMENTO, Diego Pereira do. *Égua Interpreter*. 2026. Programa de computador. Disponível em: https://github.com/diegopn/potoo-egua-interpreter/tree/main. Acesso em: 3 dez. 2026.
