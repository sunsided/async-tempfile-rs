//! Cleanup under cancellation (invariant 3).

use async_tempfile::{Ownership, TempFile};

#[tokio::test]
async fn drop_async_cancelled_still_deletes() {
    let file = TempFile::new().await.unwrap();
    let path = file.file_path().clone();
    assert!(path.is_file());

    // Drive `drop_async` until it parks at the `remove_file` await, then drop
    // the future without completing it. The synchronous backstop in `Drop` must
    // still delete the file.
    let mut fut = tokio_test::task::spawn(file.drop_async());
    let _ = fut.poll();
    drop(fut);

    assert!(
        !path.exists(),
        "a cancelled drop_async must still delete the file via the sync backstop"
    );
}

#[tokio::test]
async fn persist_failure_preserves_file_and_reports_path() {
    let file = TempFile::new().await.unwrap();
    let original = file.file_path().clone();

    // A fresh, non-existent directory under temp_dir() → the rename fails
    // reliably because the target's parent directory is missing.
    let missing_dir =
        std::env::temp_dir().join(format!("async_tempfile_missing_{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&missing_dir).await;
    let bad_target = missing_dir.join("target.bin");

    let err = file
        .persist(&bad_target)
        .await
        .expect_err("persist into a missing directory must fail");

    // The data is not lost: the temporary still exists at the reported path.
    assert_eq!(err.path, original);
    assert!(
        original.exists(),
        "a failed persist must NOT delete the original temp file"
    );
    assert!(!bad_target.exists());

    // The caller can recover it; re-adopting restores automatic cleanup.
    let recovered = TempFile::from_existing(original.clone(), Ownership::Owned)
        .await
        .unwrap();
    drop(recovered);
    assert!(!original.exists());
}
