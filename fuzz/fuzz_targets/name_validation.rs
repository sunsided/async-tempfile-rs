//! Fuzz target for caller-supplied names, prefixes and suffixes.
//!
//! The crate deletes the paths that it creates. A name that escapes the target
//! directory would therefore delete a file that the caller does not own. The
//! target gives arbitrary text to the public constructors and checks that each
//! created entry is a direct child of the target directory.

#![no_main]

use async_tempfile::{TempDir, TempFile, TempPath, async_fs};
use libfuzzer_sys::fuzz_target;
use std::path::Path;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

/// Returns the runtime that drives the async constructors.
///
/// One current-thread runtime serves all iterations, because a new runtime per
/// input would dominate the run time.
fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();

    RUNTIME.get_or_init(|| {
        Builder::new_current_thread()
            .build()
            .expect("a current-thread runtime without drivers always builds")
    })
}

/// Panics if `path` is not a direct child of `root`.
fn assert_inside(path: &Path, root: &Path) {
    assert_eq!(
        path.parent(),
        Some(root),
        "created path {} is not a direct child of {}",
        path.display(),
        root.display()
    );
}

/// Gives the text to the constructors of the tokio `TempFile` and of `TempDir`.
async fn check_tokio(first: &str, second: &str, root: &Path) {
    let file = TempFile::builder()
        .prefix(first)
        .suffix(second)
        .dir(root)
        .create()
        .await;
    if let Ok(file) = file {
        assert_inside(file.file_path(), root);
    }

    let dir = TempDir::builder()
        .prefix(first)
        .suffix(second)
        .dir(root)
        .create()
        .await;
    if let Ok(dir) = dir {
        assert_inside(dir.dir_path(), root);
    }

    if let Ok(file) = TempFile::new_with_name_in(first, root).await {
        assert_inside(file.file_path(), root);
    }

    if let Ok(dir) = TempDir::new_with_name_in(second, root).await {
        assert_inside(dir.dir_path(), root);
    }
}

/// Gives the text to the constructors of `TempPath` and of `async_fs::TempFile`.
async fn check_other_backends(first: &str, second: &str, root: &Path) {
    let path = TempPath::builder()
        .prefix(first)
        .suffix(second)
        .dir(root)
        .create_path()
        .await;
    if let Ok(path) = path {
        assert_inside(path.path(), root);
    }

    let file = async_fs::TempFile::builder()
        .prefix(second)
        .suffix(first)
        .dir(root)
        .create_async_fs()
        .await;
    if let Ok(file) = file {
        assert_inside(file.file_path(), root);
    }

    if let Ok(file) = async_fs::TempFile::new_with_name_in(second, root).await {
        assert_inside(file.file_path(), root);
    }
}

/// Creates entries from `first` and `second` in a new root directory and
/// checks the location of each entry that the crate accepts.
///
/// The text serves as a prefix and suffix pair, and as a full name. Rejected
/// input is the expected result for most text.
async fn check_names(first: &str, second: &str) {
    let root = TempDir::new()
        .await
        .expect("the system temporary directory is writable");
    let root_path = root.dir_path().as_path();

    check_tokio(first, second, root_path).await;
    check_other_backends(first, second, root_path).await;
}

fuzz_target!(|input: (String, String)| {
    let (first, second) = input;

    runtime().block_on(check_names(&first, &second));
});
