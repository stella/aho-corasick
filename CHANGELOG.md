# Changelog

## 2.1.1

### Patch Changes

- [#316](https://github.com/stella/aho-corasick/pull/316) [`f6ab4ba`](https://github.com/stella/aho-corasick/commit/f6ab4bab93f6dee863e417b3f63f859efb069533) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Expose typed bundles to Bun AOT consumers for the native search and Vite plugin entries.

- [#313](https://github.com/stella/aho-corasick/pull/313) [`7f0c355`](https://github.com/stella/aho-corasick/commit/7f0c35592b6a3f62e197aaf302b2abecd51518da) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Convert match offsets to UTF-16 from checked text spans.

## 2.1.0

### Minor Changes

- [#309](https://github.com/stella/aho-corasick/pull/309) [`882386f`](https://github.com/stella/aho-corasick/commit/882386f5ccd8646d2aef32d52f52f399cb908b08) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Add whichMatch to report unique matching indices in first overlapping occurrence order without collecting every span. Includes repeated patterns, case folding and whole-word boundaries.

### Patch Changes

- [#311](https://github.com/stella/aho-corasick/pull/311) [`9cc37f1`](https://github.com/stella/aho-corasick/commit/9cc37f19225f11b6bcaf2d639807fdf038efdcbe) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Preserve first-occurrence membership order when combining prepared patterns and repeat indices.

## 2.0.4

### Patch Changes

- [#289](https://github.com/stella/aho-corasick/pull/289) [`c7a8d0b`](https://github.com/stella/aho-corasick/commit/c7a8d0bf7ff5197e3e37a8626908724e79821a0a) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Build native and browser ESM packages and their declarations with Bun.

- [#263](https://github.com/stella/aho-corasick/pull/263) [`2fd0cdc`](https://github.com/stella/aho-corasick/commit/2fd0cdcfa43a2ce49fd6d2842ec41b29095d2f7a) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Move the WebAssembly packages to `@emnapi/core` and `@emnapi/runtime` 2.0.0-beta.3 with `@napi-rs/wasm-runtime` 1.2.7.

- [#262](https://github.com/stella/aho-corasick/pull/262) [`e7fb19f`](https://github.com/stella/aho-corasick/commit/e7fb19fd5d76a8cba5e62b205003a4c5c33e7ab0) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Build the native binding with napi 3.16 and napi-derive 3.7.

- [#304](https://github.com/stella/aho-corasick/pull/304) [`4990838`](https://github.com/stella/aho-corasick/commit/499083842b67a4740906c75ee1b5659b5cbd5a28) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Align the WebAssembly loaders and native build tools on emnapi 2.0.0-beta.6 and the N-API WebAssembly runtime 1.3.0.

- [#265](https://github.com/stella/aho-corasick/pull/265) [`98c3c47`](https://github.com/stella/aho-corasick/commit/98c3c478a28486cfa6a304dbe841722eb7fe67d9) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Check pattern lists and single-thread WebAssembly exports without widening them to untyped values.

- [#274](https://github.com/stella/aho-corasick/pull/274) [`b12a06e`](https://github.com/stella/aho-corasick/commit/b12a06ed20cf0d50e301eb168e7d31f7a4a1eae8) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Build native and WebAssembly packages with Rust 1.100.0.

- [#276](https://github.com/stella/aho-corasick/pull/276) [`69ed1e6`](https://github.com/stella/aho-corasick/commit/69ed1e611bdff479bb00dd2dabe54b32aa2a9cf3) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Raise the Rust core crate's minimum supported Rust version to 1.100 and reject unused Cargo dependencies at build time.

- [#307](https://github.com/stella/aho-corasick/pull/307) [`6a06d8f`](https://github.com/stella/aho-corasick/commit/6a06d8fcf33dff1b422dd81d9718caa3cce987c8) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Stop whole-word presence checks at the first qualifying match without allocating the full list of overlapping matches.

## 2.0.3

### Patch Changes

- [#257](https://github.com/stella/aho-corasick/pull/257) [`c0fb3d1`](https://github.com/stella/aho-corasick/commit/c0fb3d1e35e9583286182e6168b0be2e8a108147) Thanks [@jan-kubica](https://github.com/jan-kubica)! - The WebAssembly packages depend on `@napi-rs/wasm-runtime` 1.2.6, the release that matches `@emnapi/core` 2.0.0-beta.2. With 1.2.5, the worker threads of the threaded WebAssembly build failed to start, so importing `@stll/aho-corasick-wasm` in a browser threw `Worker sent an unknown error`.

## 2.0.2

### Patch Changes

- [#253](https://github.com/stella/aho-corasick/pull/253) [`0fc6093`](https://github.com/stella/aho-corasick/commit/0fc60933b2c160de9d5c0796c5174978652b173a) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Overlapping search reports every index of a repeated pattern again, including patterns that repeat after case folding, as 1.x did. 2.0 kept each distinct pattern once under its first index, so `findOverlappingIter` lost the later indexes, with or without `wholeWords`. Prepared automata now carry the repeated-pattern table (format version 2); automata prepared by 2.0.1 or earlier are rejected and must be prepared again.

- [#254](https://github.com/stella/aho-corasick/pull/254) [`2c4917a`](https://github.com/stella/aho-corasick/commit/2c4917af6bcc913ce621e7c09db2b1e7377e14b8) Thanks [@jan-kubica](https://github.com/jan-kubica)! - The browser WebAssembly loader passes its worker options as a static object literal again, so Vite and other bundlers can resolve `new Worker(new URL(...), { type: "module" })` at build time. 2.0 passed a variable that also carried `workerData`, which browser workers ignore; the loader already posts the crash flag to each worker.

## 2.0.1

### Patch Changes

- [#244](https://github.com/stella/aho-corasick/pull/244) [`f8619ce`](https://github.com/stella/aho-corasick/commit/f8619cef6d5c9ee3f23929d5c13a7fc5645c52d6) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Refresh native matching dependencies and the emnapi 2 beta runtime. The Rust core now declares the Rust 1.88 minimum already required by its builder dependency.

## 2.0.0

### Major Changes

- [#218](https://github.com/stella/aho-corasick/pull/218) [`c9ce986`](https://github.com/stella/aho-corasick/commit/c9ce986785d7810f69c0f917de0ec63c8362b41b) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Requires Node 20.19+ / 22.13+ / 23.5+.
  Updates the WebAssembly runtime to emnapi 2.

### Minor Changes

- [#196](https://github.com/stella/aho-corasick/pull/196) [`99df219`](https://github.com/stella/aho-corasick/commit/99df21937fdd4833e78223b7dae3af9b2c09c647) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Add a single-thread WebAssembly entry with explicit initialization from bytes or a URL, and an optional inline entry for synchronous initialization without I/O.

  Normalize string patterns and haystacks to Unicode scalars, retaining UTF-16 offsets in the normalized text.

### Patch Changes

- [#218](https://github.com/stella/aho-corasick/pull/218) [`c9ce986`](https://github.com/stella/aho-corasick/commit/c9ce986785d7810f69c0f917de0ec63c8362b41b) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Normalize generated WASI loaders and preserve cleanup work when scheduling fails.

## 1.1.1

### Patch Changes

- [#174](https://github.com/stella/aho-corasick/pull/174) [`c733c06`](https://github.com/stella/aho-corasick/commit/c733c06b910ceb8bf211ccd6875fbba51afbca16) Thanks [@jan-kubica](https://github.com/jan-kubica)! - License the packages under Apache-2.0 and update the published license metadata.

- [#152](https://github.com/stella/aho-corasick/pull/152) [`7f7f57f`](https://github.com/stella/aho-corasick/commit/7f7f57f3faa70a523c8f9e3db069971caab80138) Thanks [@dependabot](https://github.com/apps/dependabot)! - Update the emnapi WASM runtime and build tooling, then regenerate its loaders.

- [#185](https://github.com/stella/aho-corasick/pull/185) [`a6535f6`](https://github.com/stella/aho-corasick/commit/a6535f68a57615549b52f6fd3da199378402d4dd) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Update the napi and bon crates and the WASM runtime build tooling.

- [#209](https://github.com/stella/aho-corasick/pull/209) [`c0681f1`](https://github.com/stella/aho-corasick/commit/c0681f1af2c58c4b082bbf2aad4661142db54694) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Load the native binding with a static import so `bun build --compile` binaries can bundle it.

- [#195](https://github.com/stella/aho-corasick/pull/195) [`8738cf5`](https://github.com/stella/aho-corasick/commit/8738cf5a0b5b08a33bca5b5c8a7aea13dec90ff9) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Reject empty patterns at construction and preparation with `EmptyPatternError` (`ERR_EMPTY_PATTERN`, including `patternIndex`) in the JavaScript API, and an inspectable empty-pattern index on the existing Rust error type. Empty pattern arrays remain valid. Prepared automata containing empty patterns are rejected too. This changes the previous empty-pattern behavior.

  Keep string search ranges on Unicode scalar boundaries, including case-folded searches.

## 1.1.0

### Minor Changes

- [#101](https://github.com/stella/aho-corasick/pull/101) [`f329c0e`](https://github.com/stella/aho-corasick/commit/f329c0e3c8f9908d017a0e82c3581a2012c976f5) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Add reusable prepared automata that can be serialized once and loaded for repeated searches.

### Patch Changes

- [#124](https://github.com/stella/aho-corasick/pull/124) [`009816e`](https://github.com/stella/aho-corasick/commit/009816e1888f4f535c7647d9d7ce815f58654d41) Thanks [@jan-kubica](https://github.com/jan-kubica)! - Update dependencies and Rust quality tooling.

## 1.0.4

### Features

- Windows support: publish the
  `@stll/aho-corasick-win32-x64-msvc` native binding
  (x86_64). The loader already resolved it; the
  package now exists on the registry.

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.2] - 2026-06-04

### Changed

- Bump rust-napi-ci.yml pin to stella/.github main (#70)
- Bun deps refresh 2026-05-15 (#69)
- Route findIterBuf through packed transport (#71)
- Auto-refresh CHANGELOG.md on release (#72)
- Update deps and adopt shared tooling
- Sync shared ai prompts (#75)
- Update dependencies (#76)
- Bump the actions group across 1 directory with 2 updates (#63)
- Refresh shared tooling and AI setup (#77)

### Fixed

- Pass --no-verify to bun install in provenance-nightly (#68)
- Improve large dictionary matching performance (#78)

## [1.0.1] - 2026-05-13

### Added

- Add post-build WASM browser compat check (#55)

### Changed

- Refresh stable lockfile integrities (#54)
- Migrate publish step to npm-publish-hardened + bun --no-verify (#66)
- Cut v1.0.1 (#67)

## [1.0.0] - 2026-04-18

### Changed

- Init
- Simplify MIT copyright notice
- Correct license holder casing (#50)
- [codex] cut aho-corasick 1.0.0 (#53)

### Fixed

- Restore nightly provenance updater (#49)

[1.0.2]: https://github.com/stella/aho-corasick/compare/v1.0.1..v1.0.2
[1.0.1]: https://github.com/stella/aho-corasick/compare/v1.0.0..v1.0.1
[1.0.0]: https://github.com/stella/aho-corasick/compare/v1.0.0-rc.1..v1.0.0

<!-- generated by git-cliff -->
