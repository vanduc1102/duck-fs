# Contributing to duck-fs

Thanks for helping improve duck-fs. Bug reports, documentation fixes, and
focused pull requests are all welcome.

## Reporting issues

- Search [existing issues and pull requests](https://github.com/vanduc1102/duck-fs/issues?q=is%3Aissue)
  first to avoid duplicates.
- Use the issue templates under `.github/ISSUE_TEMPLATE/`.
  - **Bug reports:** include the exact CLI command or config, relevant logs,
    and environment details (duck-fs version, OS, browser/WebDAV client, proxy).
  - **Feature requests:** describe the problem or use case and your suggested
    implementation.
- Do **not** report security vulnerabilities in public issues. Follow
  [SECURITY.md](SECURITY.md) and use GitHub's private advisory form.

## Development setup

duck-fs is a Rust binary crate (edition 2021). Install a stable Rust toolchain
and the formatting/linting components:

```sh
rustup component add rustfmt clippy
```

`rsync` is optional and only needed if you want to exercise the external
background copy/move engine locally.

Run the full local check before committing:

```sh
scripts/check.sh
```

It runs:

- `cargo fmt --all --check`
- `cargo clippy --locked --all --all-targets --all-features -- -D warnings`
- `cargo test --locked --all --all-features`

The same checks run in CI on Linux, macOS, and Windows. While iterating you can
run a subset with `cargo test <name>` (integration tests live in `tests/`) or
check a single integration file with `cargo test --test <file>`.

### Code and test conventions

- Keep modules under roughly 800 lines; split large modules into directories
  with `mod.rs` plus submodules and re-export public items from `mod.rs`.
- Integration tests spawn the real binary using the `server` fixture in
  `tests/fixtures.rs`; add coverage next to the closest existing test file.
- Add unit tests in the owning source file where practical.
- Prefer `anyhow::Result` internally and respond with `DuckFsErrorCode` in HTTP
  handlers. `todo!`, `dbg!`, `unimplemented!`, and undocumented `unsafe` are
  denied by lint configuration.
- Update documentation when you change user-facing behavior: CLI help in
  `src/args.rs`, [docs/usage.md](docs/usage.md), [docs/api.md](docs/api.md),
  and [README.md](README.md) as appropriate.
- See [AGENTS.md](AGENTS.md) for the module layout and additional conventions.

## Workflow

These steps are mandatory for feature and bug-fix changes:

1. **Find or create a ticket.** Check open and closed issues/PRs for duplicates.
   If none exists, open an issue first. The issue number is the ticket code,
   e.g. `#67`.
2. **Branch from up-to-date `main`** using the ticket code:
   `feat/#67-short-slug` or `fix/#67-short-slug` (docs changes may use
   `docs/#67-short-slug`).
3. **Implement and verify** with `scripts/check.sh`.
4. **Commit** with a conventional subject that includes the ticket code, for
   example `docs(readme): improve install instructions (#67)`.
5. **Open a pull request** whose title includes `(#67)` and whose body has a
   summary, the `scripts/check.sh` result, and `Closes #67` when it resolves the
   ticket.
6. **Releases** are cut separately by maintainers in batches following
   [docs/releasing.md](docs/releasing.md); contributors do not need to bump
   versions or tag releases.

If the user or maintainer explicitly requests a direct commit to `main`, follow
that instruction while still referencing the ticket where one exists.

## License

By contributing, you agree that your contributions are licensed under the
project's dual MIT OR Apache-2.0 license (see [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE)).
