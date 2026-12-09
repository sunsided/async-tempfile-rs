//! Tests for `TempPath`, and for `TempDir` and `TempPath` without a tokio runtime.
//!
//! These tests need no crate feature and start no tokio runtime. Without the
//! `async-fs` feature the crate then uses `std::fs` on the calling thread, so
//! each future must complete on the first poll. With the `async-fs` feature
//! the work runs on a thread pool, and a minimal executor drives the future.

use async_tempfile::{Error, Ownership, TempDir, TempPath};
use std::future::Future;

/// Polls `future` one time without a runtime and returns its output.
///
/// # Panics
///
/// Panics if the future is not ready on the first poll.
#[cfg(not(feature = "async-fs"))]
fn now<F: Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};

    let mut context = Context::from_waker(Waker::noop());

    match std::pin::pin!(future).poll(&mut context) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the future must complete without a runtime"),
    }
}

/// Runs `future` to completion on a minimal executor that is not tokio.
#[cfg(feature = "async-fs")]
fn now<F: Future>(future: F) -> F::Output {
    futures_lite::future::block_on(future)
}

#[test]
fn path_lifecycle_without_runtime() {
    let path = now(TempPath::new()).unwrap();
    let location = path.to_path_buf();
    assert!(location.is_file(), "the empty file must exist");
    assert_eq!(path.ownership(), Ownership::Owned);

    std::fs::write(&path, b"data").unwrap();
    drop(path);

    assert!(!location.exists(), "drop must delete the file");
}

#[test]
fn dir_lifecycle_without_runtime() {
    let dir = now(TempDir::new()).unwrap();
    let location = dir.dir_path().clone();
    assert!(location.is_dir());

    let inner = now(TempPath::new_in(&location)).unwrap();
    assert_eq!(inner.parent(), Some(location.as_path()));

    now(inner.drop_async());
    now(dir.drop_async());
    assert!(!location.exists(), "drop_async must delete the directory");
}

#[test]
fn clone_defers_deletion_to_last_reference() {
    let path = now(TempPath::new()).unwrap();
    let location = path.to_path_buf();
    let clone = path.clone();

    path.close().unwrap();
    assert!(location.is_file(), "a clone still refers to the file");

    now(clone.drop_async());
    assert!(!location.exists());
}

#[test]
fn keep_and_from_existing() {
    let location = now(TempPath::new()).unwrap().keep();
    assert!(location.is_file(), "keep must stop the deletion");

    let borrowed = now(TempPath::from_existing(&location, Ownership::Borrowed)).unwrap();
    assert_eq!(borrowed.path(), location.as_path());
    drop(borrowed);
    assert!(location.is_file(), "a borrowed path is not deleted");

    let owned = now(TempPath::from_existing(location.clone(), Ownership::Owned)).unwrap();
    assert_eq!(format!("{owned:?}"), format!("{location:?}"));
    owned.close().unwrap();
    assert!(!location.exists());

    let missing = now(TempPath::from_existing(location, Ownership::Owned));
    assert!(matches!(missing, Err(Error::InvalidFile)));
}

#[test]
fn persist_moves_the_file_and_reports_failure() {
    let dir = now(TempDir::new()).unwrap();
    let target = dir.dir_path().join("kept.txt");

    let path = now(TempPath::new_in(dir.dir_path())).unwrap();
    let moved = now(path.persist(&target)).unwrap();
    assert_eq!(moved, target);
    assert!(target.is_file());

    let path = now(TempPath::new_in(dir.dir_path())).unwrap();
    let location = path.to_path_buf();
    let error = now(path.persist(dir.dir_path().join("missing").join("x"))).unwrap_err();
    assert_eq!(error.path, location);
    assert!(location.is_file(), "a failed persist must keep the file");
}

#[test]
fn builder_creates_a_path_and_rejects_unsafe_affixes() {
    let dir = now(TempDir::new()).unwrap();

    let path = now(TempPath::builder()
        .prefix("pre_")
        .suffix(".bin")
        .dir(dir.dir_path())
        .create_path())
    .unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("pre_"), "name was {name}");
    assert_eq!(path.extension().unwrap(), "bin");

    let rejected = now(TempPath::builder()
        .prefix("a/b")
        .dir(dir.dir_path())
        .create_path());
    assert!(matches!(rejected, Err(Error::InvalidAffix)));

    let no_dir = now(TempPath::new_in(dir.dir_path().join("missing")));
    assert!(matches!(no_dir, Err(Error::InvalidDirectory)));
}

/// Inside a tokio runtime the same calls must also work, with either backend.
#[tokio::test]
async fn path_lifecycle_inside_tokio() {
    let path = TempPath::new().await.unwrap();
    let location = path.to_path_buf();
    assert!(location.is_file());

    path.drop_async().await;
    assert!(!location.exists());
}
