//! Feature/behavior.

use async_tempfile::{Ownership, TempDir, TempFile};

#[tokio::test]
async fn keep_prevents_deletion() {
    let file = TempFile::new().await.unwrap();
    assert_eq!(file.ownership(), Ownership::Owned);
    let path = file.keep();

    assert!(path.is_file(), "kept file must survive the dropped handle");
    tokio::fs::remove_file(path).await.unwrap();
}

#[tokio::test]
async fn keep_affects_clones_sharing_the_core() {
    let file = TempFile::new().await.unwrap();
    let clone = file.open_rw().await.unwrap();
    let path = file.file_path().clone();

    // Keeping via one handle disables deletion for the shared underlying file.
    let _ = file.keep();
    drop(clone);

    assert!(path.is_file(), "clone must not delete a kept file");
    tokio::fs::remove_file(path).await.unwrap();
}

#[tokio::test]
async fn close_deletes_owned_file_and_reports_ok() {
    let file = TempFile::new().await.unwrap();
    let path = file.file_path().clone();
    assert!(path.is_file());

    file.close().expect("closing an owned file should succeed");

    assert!(!path.exists(), "close must delete the owned file");
}

#[tokio::test]
async fn close_via_clone_leaves_file_for_remaining_reference() {
    let file = TempFile::new().await.unwrap();
    let clone = file.open_rw().await.unwrap();
    let path = file.file_path().clone();

    // Closing one handle while another reference is alive must not delete the
    // file: cleanup falls to the surviving reference's `Drop`.
    file.close().expect("close with live clones returns Ok");
    assert!(
        path.is_file(),
        "file must survive while a clone references it"
    );

    drop(clone);
    assert!(!path.exists(), "last reference dropping deletes the file");
}

#[tokio::test]
async fn close_on_borrowed_file_is_a_noop() {
    let file = TempFile::new().await.unwrap();
    let path = file.keep(); // disarm: now borrowed
    let borrowed = TempFile::from_existing(path.clone(), Ownership::Borrowed)
        .await
        .unwrap();

    borrowed
        .close()
        .expect("closing a borrowed file returns Ok");
    assert!(path.is_file(), "borrowed file must not be deleted by close");

    tokio::fs::remove_file(path).await.unwrap();
}

#[tokio::test]
async fn close_deletes_owned_dir_recursively() {
    let dir = TempDir::new().await.unwrap();
    let path = dir.dir_path().clone();
    // Leave a file inside so the removal must recurse. `keep()` closes the
    // handle but leaves the file on disk, so this stays correct on Windows,
    // where an open handle inside the directory would block `remove_dir_all`.
    let inner_path = TempFile::new_in(path.as_path()).await.unwrap().keep();
    assert!(inner_path.is_file());

    dir.close().expect("closing an owned dir should succeed");

    assert!(!path.exists(), "close must remove the dir and its contents");
}

#[tokio::test]
async fn persist_moves_and_survives() {
    let file = TempFile::new().await.unwrap();
    let original = file.file_path().clone();
    let target = std::env::temp_dir().join(format!("persist_test_{}.bin", std::process::id()));
    let _ = tokio::fs::remove_file(&target).await;

    let persisted = file.persist(&target).await.unwrap();
    assert_eq!(persisted, target);
    assert!(persisted.is_file(), "persisted file must exist");
    assert!(
        !original.exists(),
        "original temp path must be gone after move"
    );

    tokio::fs::remove_file(target).await.unwrap();
}

#[tokio::test]
async fn builder_honors_prefix_and_suffix() {
    let file = TempFile::builder()
        .prefix("pfx_")
        .suffix(".sfx")
        .create()
        .await
        .unwrap();

    let name = file
        .file_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("pfx_"), "name was {name}");
    assert!(name.strip_suffix(".sfx").is_some(), "name was {name}");
}

#[tokio::test]
async fn dir_builder_and_persist() {
    let dir = TempDir::builder().prefix("dirpfx_").create().await.unwrap();
    let name = dir
        .dir_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("dirpfx_"), "name was {name}");

    let target = std::env::temp_dir().join(format!("persist_dir_{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&target).await;
    let persisted = dir.persist(&target).await.unwrap();
    assert!(persisted.is_dir());
    tokio::fs::remove_dir_all(persisted).await.unwrap();
}
