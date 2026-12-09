//! Integration tests for `async-tempfile`.
//!
//! All integration tests build into this one test binary. The modules that use
//! `TempFile` need the `tokio` feature.

#[cfg(feature = "tokio")]
mod adversarial_affixes;
#[cfg(feature = "async-fs")]
mod async_fs;
#[cfg(feature = "tokio")]
mod basics;
#[cfg(feature = "tokio")]
mod builder;
#[cfg(feature = "tokio")]
mod coverage;
#[cfg(feature = "tokio")]
mod drop_safety;
mod temp_path;
