## Linting

Use `bun run lint` for native lint and type checking, and `bun fmt` for formatting.
Use `bun lint --no-script --doctor` to audit native coverage. Suppressions must
name a rule and a reason (`// oxlint-disable-next-line <rule> -- <reason>`).

## Repository Specifics

`@stll/aho-corasick` is a Node/Bun package backed by a Rust Aho-Corasick engine, with native and WASM package outputs.

### Commands

- `bun install`
- `bun run lint`
- `bun run typecheck` (`bun check -i --no-pretty --all --project=tsconfig.json`)
- `bun test`
- `bun run test:props`
- `bun run test:runtime:bun`
- `bun run test:runtime:node`
- `bun run build:js`
- `bun run version:check`

### Native Package Rules

- Keep Rust engine behavior, TypeScript API types, native loader files, and WASM compatibility in sync.
- Use property tests for matcher invariants and regression tests for Unicode, offsets, streaming, and buffer/string equivalence.
- Treat generated package metadata and platform packages as public release surface; avoid speculative changes outside the requested target.

### Releases

- Every pull request that changes published runtime code must add a Changesets entry; use `bun run changeset --empty` for an intentional no-release change.
- Changesets owns `CHANGELOG.md` and the version PR. The version command synchronizes `VERSION`, every npm package, Cargo manifests and lock metadata, and the generated native loader guard.
- Keep `.github/workflows/release.yml` as the trusted-publishing caller. Do not add another changelog generator or publish from the Changesets workflow.

### TypeScript Tooling

Use `bun run typecheck` for type checking. Editors keep the TypeScript language service because Bun has no language server. Bun builds ESM and declarations together. Preserve the external NAPI loader and browser fetch guard.
