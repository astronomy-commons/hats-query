# hats-query Development Guide

## Design Goals

- **Correctness comes first.** Test behavior thoroughly. Document any approximations and explain their impact to users.
- **Design for performance.** Consider CPU time, memory use and I/O for the expected workload.
  Look for simple changes that reduce these costs. Do not sacrifice performance for minor implementation
  conveniences.
- **Keep code modular and APIs consistent.** Common tasks should need little setup. Let users compose the same
  APIs for complex tasks.

## Rust Coding Principles

### Use idiomatic Rust

Prefer standard Rust idioms, the standard library and widely used crates. Check existing dependencies first.
Use the structured APIs they provide. For example, [`TopToLimit`](hats-query-core/src/adql/top.rs) rewrites
the parsed syntax tree, so a quoted string containing `TOP` stays intact.

Parse external text once at the boundary with `FromStr`, `TryFrom` or Serde. Avoid passing sets of string
constants between modules or repeatedly parsing formatted output. For example,
[`ResponseFormat`](hats-query-core/src/tap/query_params.rs) accepts several spellings for VOTable.
Downstream code only needs to handle the enum variant.

Use absolute import paths everywhere (`crate::` for local items and the crate name for external items).
The only exception is `use super::*;` in unit tests to import the module under test.

### Make dependencies explicit

Avoid designs that require developers to remember which pieces of code must change together. For example,
derive column names and types from one schema instead of maintaining parallel lists. Tests can catch some
mismatches, but passing tests do not remove the hidden dependency.

Use Rust's type system to catch mistakes at compile time. Use newtypes to distinguish values that are easy to
swap, private fields and checked constructors to enforce invariants, and exhaustive matches so the compiler
flags missing cases when a variant is added.

If hidden coupling is unavoidable, keep both sides next to each other in one module and document what must
stay in sync. The only exception is a Python wrapper around Rust code. Put the wrapper in a dedicated Python
module under `hats-query-python/python/hats_query/` and import the wrapped symbols explicitly from `._extension`.

### Write safe, panic-free code

- Do not write `unsafe` Rust.
- Production code must handle failures without panicking. Return `Result` and propagate errors with `?`.
  Watch for implicit panics such as indexing a slice with an unchecked offset.
- Prefer `match`, `if let` or `let ... else` when handling optional or fallible values. Use `unwrap()` or
  `expect()` only when a preceding check in the same code path guarantees success. A `debug_assert!` alone
  cannot provide that guarantee in release builds.
- Consider a panic only if corrupt configuration prevents the server from starting. Even then,
  prefer returning an error from `main` with the configuration path and cause. Keep configuration parsing fallible
  so library and Python callers can handle the error.
- Preserve error types and causes until the server or Python bindings translate them into responses or exceptions.
  Choose the translation by matching error variants. Never parse an error message to decide how to handle it.

## Documentation

Use Rust doc comments and Python docstrings to explain the inputs, results and failure modes of public APIs.
When a protocol rule drives a non-obvious decision, cite the specification version and section near the code.

## Preparing Changes for Review

- Keep each change focused. For a bug fix, add a regression test that fails before the fix and exercises the
  behavior through the affected API.

## Common Commands

```bash
# Create .venv with all Python packages and dev dependencies, building the Rust extension in debug mode.
# `uv run` re-syncs it and rebuilds the extension if its Rust code has changed.
uv sync --all-packages --all-groups
# Rebuild the extension showing the full Cargo output
(cd hats-query-python && uv run maturin develop --uv)
# Update the locked Python dependencies
uv lock --upgrade

# Run the server placeholder
cargo run -p hats-query

# Rust tests, lints and formatting for all workspace crates
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt

# All Python tests: unit tests of the bindings and integration tests of the server, add `-m ""` to run STILTS tests
uv run pytest
# Only some of them
uv run pytest hats-query-tests

# Lint and format (let the linter fix style — do not hand-tune)
uv run ruff check hats-query-python/ hats-query-tests/
uv run ruff format hats-query-python/ hats-query-tests/
# Pre-commit (runs ruff lint/format, workflow/pyproject schema checks, pytest, etc.)
uv run pre-commit run --all-files

# Build docs
uv run sphinx-build -M html ./docs ./_readthedocs

# Run the server
cargo run --package hats-query -- --config hats-query.toml
```

## Repository Structure

```
Cargo.toml                  Cargo workspace: shared version, dependencies and lints
pyproject.toml              uv workspace of the Python projects, dev dependencies, pytest settings for all Python tests
uv.lock                     Locked Python dependencies
hats-query/                 Rust server binary
hats-query-core/            Rust library with the code common to the server and the Python bindings
hats-query-python/          Python package `hats-query`, built with maturin
  pyproject.toml
  Cargo.toml                Rust extension module `hats_query._extension`
  rust/                     Rust sources of the extension module
  python/hats_query/        Python sources
  tests/                    Python unit tests
hats-query-tests/           Integration tests of the server, in Python, build and run the Rust server with cargo
  pyproject.toml            Test dependencies, not a package
  tests/
test-data/                  Test data shared by Rust and Python tests
  ivoa-schemas/             IVOA XML schemas to validate VOSI responses
  git-submodules/           Git submodules, excluded from pytest collection and ruff
    hats/                   HATS library (https://github.com/astronomy-commons/hats), see tests/data/ for example catalogs
    lyonetia/               IVOA ADQL test queries (https://github.com/ivoa/lyonetia), see src/adql/ivoa/
hats-query.example.toml     Example config, used by tests
docs/                       Sphinx documentation sources
```


## Errors

Rust errors use [snafu](https://docs.rs/snafu), see its guide for context selectors.

- **A module, an error:** each module has its own snafu enum, e.g. `HatsError` in `hats/error.rs`, with a
  `HatsResult`-like alias if it is used a lot. Names are prefixed, never a bare `Error` or `Result` shadowing
  the prelude.
- **Variants say what failed,** with typed fields, e.g. `LoadTable { name, source }`, and record where:
  `#[snafu(implicit)] location: snafu::Location`. Errors of the request rather than the code, like
  `TapQueryParamsError`, have no location.
- **No `map_err`** to wrap errors: use `.context(LoadTableSnafu { name })`, `ensure!`, and `OptionExt::context`.
  `#[snafu(transparent)]` is for wrapping an error with nothing to add, e.g. another module's.
- **`Display` is the own message only,** never the source's. Show the whole chain with `CoreError::report`, or
  `CoreErrorReport::new` for errors wrapping `CoreError`.
- **Keep errors small** for `clippy::result_large_err`: box large sources with
  `#[snafu(source(from(T, Box::new)))]`, keep URLs as `String`.
- **Category:** each error has `kind() -> CoreErrorKind`, telling what went wrong: invalid input, invalid data,
  not found, etc. The server picks the HTTP status and the Python bindings the exception class from it.

Crate errors:

- **`hats-query-core`:** the public API returns `CoreResult`. `CoreError` wraps the module errors transparently,
  and DataFusion errors as `CoreError::DataFusion`, with their contexts as `CoreError::Context`. A new module error
  needs a `CoreError` variant, with its `kind`, `Display`, `source` and `From`, and a
  `From<ModuleError> for DataFusionError` through `CoreError`.
- **DataFusion boundary:** implementations of DataFusion traits return `DataFusionError`, our errors travel through
  DataFusion as `DataFusionError::External` and come back as themselves with `CoreError::from`. Don't build
  `DataFusionError` for our own failures.
- **`hats-query-python`:** `PythonError` wraps `CoreError` and the bindings' own errors, and converts to the
  closest Python exception with the report as the message.
- **`hats-query`:** handlers return `ApiError`, a 400 with the report for invalid requests, or a 500 logged with
  the locations, whose details are shown in developer mode only. Startup errors use `anyhow`.


## Testing Conventions

- **File naming:** `hats-query-python/tests/<SUBDIR>/test_<name>.py`, mirroring the `python/hats_query/` layout.
  Server tests over its HTTP interface go to `hats-query-tests/tests/`.
- **Rust unit tests:** go to a `{module}_tests.rs` file next to the module file, declared at the end of the module as
  `#[cfg(test)] #[path = "{module}_tests.rs"] mod tests;`. Shared test helpers live in `hats-query-core/src/tests/`.
- **Fixtures:** defined in `tests/conftest.py` of each project. Use existing fixtures, do not duplicate test data.
- Default test run: `uv run pytest`, which runs both Python test suites with the settings from the root `pyproject.toml`
- **Third-party test data:** git submodules in `test-data/git-submodules/`, fetch them with `git submodule update --init`.
  Do not modify them; they are excluded from pytest collection and ruff. To bump one, run
  `git submodule update --remote test-data/git-submodules/<name>` and commit the new pointer.
  - **Example HATS catalogs:** come from `tests/data/` of the `hats` submodule.
  - **ADQL test queries:** come from `src/adql/ivoa/` of the `lyonetia` submodule.
