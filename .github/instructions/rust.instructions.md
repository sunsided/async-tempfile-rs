---
title: Rust code
applyTo: "**/*.rs"
summary: House style: docs on every item, no mod.rs, no separators, blank lines, helper extraction, pedantic clippy, no unsafe, explicit numerics, no panics on input, bounded resources, STE text.
---

# Rust code

- Every module (`//!`), type, field, variant, function, constant and macro has a doc
  comment. This includes private and `pub(crate)` items. Docs give the intent, invariants,
  units and error/panic conditions (`# Errors`, `# Panics`, `# Safety`). Docs do not repeat
  the name.
- Do not use `mod.rs` files. A module with children is `foo.rs` plus `foo/`. Put
  integration tests under `tests/it/`.
- Do not use separator comments (`// -----`, `// =====`). If a file needs sections, split
  it into submodules.
- Put a blank line after the closing `}` of a block statement if another statement follows.
  Also put a blank line between the logical phases of a function. Do not lump code together.
- Each function has one level of abstraction. If a block needs a "what" comment, extract
  the block into a function. Name the function after that comment.
- `clippy::pedantic` gives no warnings. Suppress a lint only with a scoped
  `#[expect(lint, reason = "...")]`. Never use `#[allow]`. Never suppress a lint at crate
  level.
- Do not use `unsafe`. The crate root has `#![forbid(unsafe_code)]`.
- Path operations go through `src/fs.rs`. Do not call `tokio::fs` for a path operation
  outside that module. Code that names tokio is behind the `tokio` feature.
  Code that names `async-fs` or `futures-io` is behind the `async-fs` feature.
- The features are additive. `TempFile` is one type for the two backends: a new method
  must work with the tokio file and with the `async-fs` file. Only the branded aliases
  (`TokioTempFile`, `AsyncFsTempFile`) have `Deref` to a file type. A constructor of a
  branded alias must force its backend.
- `Drop` implementations delete with `std::fs`. They must not block on a lock and must not
  enter the async runtime.
- A caller-supplied name, prefix or suffix must pass `name_is_safe` or `affixes_are_safe`
  before the code joins it onto a directory. A new constructor needs a case in
  `fuzz/fuzz_targets/name_validation.rs`.
- Do not use lossy `as` casts. Use `From` to widen. Use `TryFrom` plus an error to narrow.
  Choose the overflow semantics for each operation (`checked_`, `saturating_`, `wrapping_`).
  Do not leave them to the build profile. Do not use float `==` except for exact values.
  Document the NaN behavior and the tolerances.
- On paths that external input can reach, do not use `unwrap`, `panic!`, `todo!` or
  unchecked indexing. At the boundary, change untrusted input into `Result` and into types
  that carry invariants. `expect` messages and `#[expect]` reasons give the invariant that
  makes them safe.
- If work or memory grows with the input, a documented limit bounds it. The code checks the
  limit before it allocates. Recursion has a documented maximum depth that the code
  enforces. If not, replace the recursion with iteration.
- Write doc comments, code comments, `// SAFETY:` comments, `#[expect]` reasons and
  `expect`/`assert!` messages in ASD-STE100 Simplified Technical English (STE). Flag text
  that breaks STE: long sentences, passive voice, -ing forms, or two ideas in one sentence.
