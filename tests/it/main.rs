//! Integration tests for `async-tempfile`.
//!
//! All integration tests build into this one test binary. Each module is
//! behind the feature of the I/O traits and of the runtime that it uses.

#[cfg(feature = "tokio")]
mod adversarial_affixes;
#[cfg(feature = "tokio")]
mod basics;
#[cfg(any(feature = "tokio", feature = "async-fs"))]
mod branded;
#[cfg(feature = "tokio")]
mod builder;
#[cfg(feature = "tokio")]
mod coverage;
#[cfg(all(feature = "tokio", feature = "async-fs"))]
mod cross_backend;
#[cfg(feature = "tokio")]
mod drop_safety;
#[cfg(feature = "async-fs")]
mod futures_io;
#[cfg(any(feature = "tokio", feature = "async-fs"))]
mod in_flight;
mod temp_path;
