# Contributing

Thank you for your interest in contributing to
`@stll/aho-corasick`.

## CLA

All contributors must sign the
[Contributor License Agreement](https://github.com/stella/cla/blob/main/CLA.md).
You will be prompted automatically when you open
a pull request.

## Architecture

The package uses a two-layer publishing model:

- **Umbrella package** (`@stll/aho-corasick`): ships
  `dist/` (JS/TS) and `index.cjs` (napi native loader).
  Platform-specific binaries are installed via
  `optionalDependencies`.
- **Sub-packages** (`npm/*/`): one per target platform.
  Native sub-packages contain a `.node` binary; the
  `wasm32-wasi` sub-package contains the `.wasm` binary
  plus JS glue files and depends on `@napi-rs/wasm-runtime`.

CI builds each target in parallel, `napi artifacts` copies
binaries into the corresponding `npm/` sub-package, and
the manual release workflow packages them for GitHub/npm.

## Development setup

```bash
# Prerequisites: Rust toolchain, Bun
bun install
bun run build       # native module (.node)
bun run build:wasm  # WASM module (.wasm, uses --platform)
bun run build:js    # TypeScript -> dist/
bun test            # run tests
bun run lint        # Bun lint and type checking
bun run format      # bun fmt + rustfmt
cargo clippy --workspace --all-targets --all-features -- -D warnings
bun run rust:hawk   # Rust visibility lints
```

To test the WASM build locally, use `napi artifacts` to
place build outputs into the correct sub-packages:

```bash
bun run build:wasm
bun x @napi-rs/cli artifacts
```

## Pull requests

- One logical change per PR.
- Include tests for bug fixes and new features.
- Run `bun test && bun run lint && bun run format`
  before submitting.
- Use [Conventional Commits](https://www.conventionalcommits.org/):
  `feat:`, `fix:`, `chore:`, `docs:`.
- Squash merge is enforced; keep the PR title clean.

## Benchmarks

If your change affects performance, include
benchmark results:

```bash
bun run bench:download  # one-time
bun run bench:all
```

## Reporting issues

Open a [GitHub issue](https://github.com/stella/aho-corasick/issues).
For security vulnerabilities, see
[SECURITY.md](./SECURITY.md).

## Rust policy

Edit workspace members, dependencies and package metadata in Cargo manifests.
Put policy exceptions and their reasons in `stll-rust-policy.json`. Generation
replaces TOML comments, so record design notes here. Use a sibling checkout of
`stella/tooling` at the commit pinned by `check-rust-policy` in the CI workflow.

```sh
(cd ../tooling && bun install --frozen-lockfile)
bun ../tooling/packages/oxlint-config/src/rust-policy-cli.ts
bun ../tooling/packages/oxlint-config/src/rust-policy-cli.ts --check
```

Commit the generated files together. CI checks for drift without rewriting them.
