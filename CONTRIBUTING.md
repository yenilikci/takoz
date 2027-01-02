# Contributing

Thanks for your interest in takoz.

## Before you start

- For a bug, open an issue with steps to reproduce.
- For a larger change, open an issue first so we can agree on the approach.
- Security issues go through [SECURITY.md](SECURITY.md), never public issues.

## Workflow

1. Fork the repository and create a branch from `main`.
2. Make your change, with tests for new behaviour. Add a line under `Unreleased` in `CHANGELOG.md` for a change users notice.
3. Run the checks:

   ```sh
   cargo fmt --all
   scripts/check.sh   # every check; it says what to install if a tool is missing
   ```

4. Commit with [Conventional Commits](https://www.conventionalcommits.org/): `feat: ...`, `fix: ...`, `docs: ...`, `chore: ...`. Mark a breaking change with `!`, for example `feat!: ...`.
5. Open a pull request and fill in the template.

## Code rules

- Tests must reach 90% of the lines. The checks measure it with `scripts/coverage.sh`, which lists the lines that no test reaches.
- No `unsafe` code outside `src/clock.rs` and `src/wait_windows.rs`, which call the operating system. Explain each use with a `SAFETY` comment.
- No `unwrap`, `expect` or `panic!` outside tests. Return errors instead.
- Public items need doc comments, with `# Errors` and `# Panics` sections where they apply, and examples that use `?`, not `unwrap`.
- A new dependency must have a licence that `deny.toml` allows. Prefer `default-features = false`.

By contributing, you agree that your work is licensed under the project's licence (MIT OR Apache-2.0) and that you follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## For maintainers

### Releasing

1. Bump `version` in `Cargo.toml` and run `cargo build` to update `Cargo.lock`.
2. In `CHANGELOG.md`, move the `Unreleased` entries under a heading for the new version.
3. Commit, merge to `main`, then tag that commit: `git tag v0.2.0 && git push origin v0.2.0`.
4. Create the GitHub release: `gh release create v0.2.0 --generate-notes`.
5. Run `cargo publish -p takoz`. A version on crates.io cannot be replaced or deleted. If `macros` changed, bump its version in step 1 too and run `cargo publish --workspace`. Keep the version of `takoz-macros` in `Cargo.toml` equal to the one in `macros/Cargo.toml`.
