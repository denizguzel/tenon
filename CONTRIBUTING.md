# Contributing to Tenon

Thanks for your interest in contributing to Tenon.

## Ways to contribute

- **Report bugs** using the [bug report form](https://github.com/handcut-sh/tenon/issues/new?template=bug_report.yml).
- **Suggest features or share workflows** in [Issues](https://github.com/handcut-sh/tenon/issues) or [Discussions](https://github.com/handcut-sh/tenon/discussions).
- **Help with translations** under `crates/tenon/i18n/`.
- **Submit pull requests** for fixes, docs, or features. For larger changes, open an issue or discussion first so we can align on the approach.

## Building from source

Tenon is a Rust workspace built with GPUI ([gpui-kit](https://github.com/longbridge/gpui-kit)). You need the Rust toolchain pinned in `rust-toolchain.toml` and Git 2.34 or newer.

```sh
# Run the test suite (uses the real git CLI in temp directories)
cargo test --workspace

# Build Tenon on macOS, Windows, or Linux (run scripts/linux-deps.sh first on Linux)
cargo build -p tenon

# Build Windows with the embedded Linux WSL companion from WSL
scripts/build-windows.sh
```

See [docs/DESIGN.md](docs/DESIGN.md) for the architecture and [docs/ROADMAP.md](docs/ROADMAP.md) for planned work.

## Code conventions

- Keep code, comments, commit messages, and diagnostics in English (translations live under `crates/tenon/i18n/<locale>/`).
- Workspace lints forbid `unsafe_code` and warn on `unwrap()` outside tests.
- Run formatting and lints before opening a pull request:
  ```sh
  cargo fmt --all
  cargo clippy --workspace --all-targets
  cargo test --workspace
  ```
- Every user-visible string in `crates/tenon` goes through Fluent (`fl!`). Keep all locales in sync; a test verifies parity.
- If your change updates `Cargo.lock`, rerun `scripts/third-party-licenses.py` so `THIRD_PARTY_LICENSES.md` stays up to date (CI checks this).

## License

By contributing, you agree that your contributions will be licensed under the [Apache-2.0](LICENSE) license.
