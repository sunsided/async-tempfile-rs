# Changelog

All notable changes to this project will be documented in this file.
This project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

## [0.9.0](https://github.com/sunsided/async-tempfile-rs/compare/v0.8.0...v0.9.0) - 2026-12-09

### Added

- Add runnable examples for tokio and for async-fs
- Add mutable file accessors and test a drop during a write
- Add branded TempFile aliases with Deref to the file
- Add an async-fs backend with futures-io traits
- Add the strict lint table, clippy.toml and rustfmt.toml
- Add release-plz and tag-driven publishing to crates.io
- Add CONTRIBUTING.md
- Add git hooks and Copilot review instructions
- Add a fuzz target for name validation
- Add REUSE metadata for the MIT license
- Add cargo-deny and group Dependabot updates
- Add Codecov configuration

### Changed

- Check the backend in the one function that changes a marker
- Unify TempFile into one type for every runtime
- State in the README that there are two TempFile types
- Document the cost of the TempDir drop
- Make the name in the forwarding test unique
- Test the trait forwarding of the async-fs TempFile
- Build the docs also without the tokio feature
- Make tokio an optional feature and add the TempPath guard
- Route path operations through a private fs shim ([#21](https://github.com/sunsided/async-tempfile-rs/pull/21))
- Build the fuzz targets for the glibc target in CI
- Clear the pedantic and documentation lint findings
- Move the integration tests into one tests/it crate
- Test the README examples and add the missing README sections
- Reject drive prefixes in affixes and add name properties
- Replace rust.yml with hardened CI and mirror it in the Taskfile
- Make named constructors exclusive and reject unsafe names ([#18](https://github.com/sunsided/async-tempfile-rs/pull/18))
- Backfill 0.8.0 changelog (close, InvalidAffix, coverage) ([#17](https://github.com/sunsided/async-tempfile-rs/pull/17))

### Fixed

- `TempFile::new_with_name*` and `TempDir::new_with_name*` now reject names that
  are not a single path component (empty, `.`, `..`, absolute, or containing a
  path separator) with `Error::InvalidFile` / `Error::InvalidDirectory`.
  Previously such a name could resolve to the target directory itself or to a
  path outside it, which was then deleted on drop.

### Added

- `TempFile` works with every executor. The `async-fs` feature adds the
  `futures-io` traits and a backend that needs no tokio runtime. The type selects
  the backend when it opens the file.
- `TempPath`, a temporary file without an open handle, and
  `TempFileBuilder::create_path`.
- `TempFile::sync_all`, `sync_data`, `set_len`, `metadata`, `as_tokio_file` and
  `as_async_fs_file`.
- `TokioTempFile` and `AsyncFsTempFile`: the same type with a fixed backend and
  with `Deref` to the file of that backend. `TempFileBuilder::create_on` and
  `into_tokio`, `into_async_fs`, `into_dynamic` convert between them.

### Changed

- **Breaking:** `tokio` is now an optional feature, on by default. With
  `default-features = false`, `TempFile` needs the `tokio` or the `async-fs`
  feature.
- **Breaking:** `TempFile` no longer implements `Deref`, `DerefMut`, `Borrow`,
  `BorrowMut` and `AsRef` to `tokio::fs::File`. `TokioTempFile` has them: change
  the import to `use async_tempfile::TokioTempFile as TempFile;`.
- **Breaking:** `TempFile` is now a type alias of `TempFileOn<Dynamic>`.
- `TempFile::persist` flushes the file before the move.
- **Breaking:** the named constructors (`new_with_name*`, `new_with_uuid*`) now
  create exclusively and return an `AlreadyExists` I/O error if the name is
  taken, instead of opening an existing file (following symlinks) or adopting an
  existing directory and deleting it on drop. `TempDir::new_with_name*` no
  longer creates missing parent directories.

### Internal

- CI now fails on clippy warnings and checks the declared MSRV (1.85).

## [0.8.0] - 2026-06-03

[0.8.0]: https://github.com/sunsided/async-tempfile-rs/releases/tag/v0.8.0

### Added

- [#11](https://github.com/sunsided/async-tempfile-rs/issues/11):
  Added `TempFile::builder()` and `TempDir::builder()` for configuring the name
  prefix, suffix and target directory before creation.
- [#12](https://github.com/sunsided/async-tempfile-rs/issues/12):
  Added `keep` to disable automatic deletion and `persist` to move a temporary
  file or directory to a permanent location. On failure `persist` leaves the
  temporary intact and reports its path via `PersistError` (see below).
- [#1](https://github.com/sunsided/async-tempfile-rs/issues/1):
  `drop_async` now removes the file or directory via `tokio::fs` directly when it
  is the sole owner, rather than offloading a synchronous drop to a blocking
  thread. The synchronous `Drop` remains an always-armed backstop.
- [#15](https://github.com/sunsided/async-tempfile-rs/pull/15):
  Added `close` to `TempFile` and `TempDir`: a synchronous, error-observable
  deletion returning `io::Result<()>`, complementing `drop_async`. On a deletion
  error it disarms automatic cleanup and leaves the file or directory in place
  for the caller to handle.

### Changed

- The crate now declares `#![forbid(unsafe_code)]`. The previous `ManuallyDrop` /
  `unsafe` drop machinery was replaced by safe code that relies on struct field
  drop order to close the file handle before the file is deleted.
- `persist` now returns a `PersistError` on failure that carries the path of
  the still-intact temporary, so a failed move (for example cross-device) no
  longer deletes the data. The local handle is closed before the rename so the
  move also succeeds on Windows.
- Automatically generated temporary names are now unpredictable (seeded from the
  OS RNG via `RandomState`, with a per-process counter for guaranteed local
  uniqueness) and created with an exclusive (`O_EXCL`) create, closing a
  predictable-name / preexisting-file race. User-supplied names keep their
  previous create-or-open behavior.
- [#14](https://github.com/sunsided/async-tempfile-rs/pull/14):
  A name `prefix` or `suffix` containing a path separator is now rejected with
  the new `Error::InvalidAffix`, so a composed name can no longer escape the
  target directory via `../` traversal or an absolute-path replacement.
- Bumped the crate to Rust edition 2024 with a declared MSRV of 1.85.

### Internal

- [#16](https://github.com/sunsided/async-tempfile-rs/pull/16):
  Raised test coverage from ~67% to ~94%.

## [0.7.0] - 2025-02-22

[0.7.0]: https://github.com/sunsided/async-tempfile-rs/releases/tag/v0.7.0

### Added

- Added the `drop_async` functions to provide controlled and `async` dropping.

## [0.6.0] - 2024-06-30

[0.6.0]: https://github.com/sunsided/async-tempfile-rs/releases/tag/v0.6.0

### Added

- [#7](https://github.com/sunsided/async-tempfile-rs/pull/7):
  Added `TempDir` for automatically deleted temporary directories.

### Internal

- Refactored temporary file name generation.
- Run tests on Linux, MacOS and Windows.

### Changed

- Changed function signatures to take `Borrow<Path>` instead of `PathBuf`.

## [0.5.0] - 2023-12-06

[0.5.0]: https://github.com/sunsided/async-tempfile-rs/releases/tag/0.5.0

### Changed

- The `new` and `new_in` functions now do not rely on the `uuid` feature anymore
  for the generation of temporary file names.
- The `uuid` feature is now not enabled by default anymore.

### Internal

- Some unnecessary heap allocations were removed.

## [0.4.0] - 2023-06-16

[0.4.0]: https://github.com/sunsided/async-tempfile-rs/releases/tag/0.4.0

### Added

- Added `uuid` as a default crate feature and feature gated all `uuid` crate related functionality.
- Added the `new_with_name` and `new_with_name_in` methods to use a provided file name.
- Added the `new_with_uuid` and `new_with_uuid_in` methods to use a provided UUID
  as the file suffix.
- The library now explicitly declares `allow(unsafe_code)`.

## 0.3.0 - 2023-06-12

### Added

- Added the `open_ro` method to create a new clone in read-only mode.

## 0.2.0 - 2022-10-22

### Added

- Added the functionality to create both borrowed and owned `TempFile` instances
  from an existing file. Previously, only borrowed instances were possible this way.
- The `TempFile` methods are now returning a crate specific error type.

## 0.1.0 - 2022-10-22

### Internal

- 🎉 Initial release.
