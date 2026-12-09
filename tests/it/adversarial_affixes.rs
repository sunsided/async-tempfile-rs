//! Adversarial `prefix` / `suffix` handling.
//!
//! Affixes are composed into a single path component
//! (`{prefix}{random}{suffix}`). These tests pin down the behavior for hostile
//! affixes:
//!
//! * Path separators / traversal must be **rejected** so a name can never escape
//!   the target directory (`../` traversal, or an absolute prefix that would
//!   otherwise replace the target via `Path::join`).
//! * Names the OS itself rejects (an embedded NUL, an over-long component) must
//!   surface as a clean `Err`, never a panic or an infinite retry loop.
//! * Ordinary affixes keep working and stay inside the target directory.

use async_tempfile::{Error, TempDir, TempFile};

// --- path separators / traversal are rejected -------------------------------

#[tokio::test]
async fn file_prefix_with_path_separator_is_rejected() {
    let dir = TempDir::new().await.unwrap();
    let result = TempFile::builder()
        .prefix("sub/evil_")
        .dir(dir.dir_path().clone())
        .create()
        .await;
    assert!(result.is_err(), "separator in prefix must be rejected");
}

#[tokio::test]
async fn file_suffix_with_path_separator_is_rejected() {
    let dir = TempDir::new().await.unwrap();
    let result = TempFile::builder()
        .suffix("/etc/passwd")
        .dir(dir.dir_path().clone())
        .create()
        .await;
    assert!(result.is_err(), "separator in suffix must be rejected");
}

#[tokio::test]
async fn file_traversal_prefix_cannot_escape_target_dir() {
    // A nested target dir so an escape would be observable: `../` would land the
    // file in the parent (`root`) instead of `target`.
    let root = TempDir::new().await.unwrap();
    let target = TempDir::new_in(root.dir_path().as_path()).await.unwrap();

    let result = TempFile::builder()
        .prefix("../")
        .dir(target.dir_path().clone())
        .create()
        .await;

    assert!(result.is_err(), "`../` traversal must be rejected");

    // Nothing leaked one level up into `root`.
    let mut entries = tokio::fs::read_dir(root.dir_path()).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        assert_eq!(
            entry.path(),
            *target.dir_path(),
            "unexpected entry escaped into the parent dir: {:?}",
            entry.path()
        );
    }
}

#[tokio::test]
async fn file_absolute_prefix_is_rejected() {
    let dir = TempDir::new().await.unwrap();
    let result = TempFile::builder()
        .prefix("/tmp/abs_")
        .dir(dir.dir_path().clone())
        .create()
        .await;
    assert!(
        result.is_err(),
        "absolute (separator-bearing) prefix must be rejected"
    );
}

#[tokio::test]
async fn dir_prefix_with_path_separator_is_rejected() {
    let root = TempDir::new().await.unwrap();
    let result = TempDir::builder()
        .prefix("../escaped_")
        .dir(root.dir_path().clone())
        .create()
        .await;
    assert!(result.is_err(), "separator in dir prefix must be rejected");
}

// --- OS-rejected names surface as a clean `Err`, never a panic --------------

#[tokio::test]
async fn file_nul_byte_in_suffix_errors_without_panic() {
    let dir = TempDir::new().await.unwrap();
    let result = TempFile::builder()
        .suffix("\0bad")
        .dir(dir.dir_path().clone())
        .create()
        .await;
    assert!(result.is_err(), "embedded NUL must error, not panic");
}

#[tokio::test]
async fn file_overlong_prefix_errors_without_panic() {
    let dir = TempDir::new().await.unwrap();
    let result = TempFile::builder()
        .prefix("a".repeat(5000))
        .dir(dir.dir_path().clone())
        .create()
        .await;
    assert!(result.is_err(), "over-long name must error, not panic");
}

// --- ordinary affixes keep working and stay contained -----------------------

#[tokio::test]
async fn ordinary_affixes_still_work_and_stay_contained() {
    let dir = TempDir::new().await.unwrap();
    let file = TempFile::builder()
        .prefix("ok_")
        .suffix(".log")
        .dir(dir.dir_path().clone())
        .create()
        .await
        .unwrap();

    let name = file
        .file_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("ok_"), "name was {name}");
    assert!(name.strip_suffix(".log").is_some(), "name was {name}");

    // The file lives directly inside the requested directory.
    assert_eq!(file.file_path().parent().unwrap(), dir.dir_path());
}

/// A caller-supplied name must stay a single component of the target dir.
/// Before the fix an empty name made the "temporary" the root itself, and a
/// traversing or absolute name adopted (and on drop deleted) an outside path.
#[tokio::test]
async fn unsafe_names_are_rejected_and_delete_nothing() {
    let root = TempDir::new().await.unwrap();
    let inner = TempDir::new_in(root.dir_path().as_path()).await.unwrap();
    let victim_dir = root.dir_path().join("victim_dir");
    let victim_file = root.dir_path().join("victim_file");
    std::fs::create_dir(&victim_dir).unwrap();
    std::fs::write(&victim_file, b"important").unwrap();

    let absolute_dir = victim_dir.to_string_lossy().into_owned();
    for name in ["", ".", "..", "../victim_dir", absolute_dir.as_str()] {
        let result = TempDir::new_with_name_in(name, inner.dir_path().as_path()).await;
        assert!(
            matches!(result, Err(Error::InvalidDirectory)),
            "dir name {name:?} was not rejected: {result:?}"
        );
    }

    let absolute_file = victim_file.to_string_lossy().into_owned();
    for name in ["", ".", "..", "../victim_file", absolute_file.as_str()] {
        let result = TempFile::new_with_name_in(name, inner.dir_path().as_path()).await;
        assert!(
            matches!(result, Err(Error::InvalidFile)),
            "file name {name:?} was not rejected: {result:?}"
        );
    }

    assert!(inner.dir_path().is_dir());
    assert!(victim_dir.is_dir());
    assert_eq!(std::fs::read(&victim_file).unwrap(), b"important");
}

/// Named constructors create exclusively: an existing file, directory or
/// symlink of that name is neither adopted, written through, nor deleted.
#[tokio::test]
async fn named_constructors_never_adopt_existing_entries() {
    let root = TempDir::new().await.unwrap();
    let root_path = root.dir_path().as_path();

    std::fs::create_dir(root_path.join("dir")).unwrap();
    std::fs::write(root_path.join("dir").join("data"), b"x").unwrap();
    let result = TempDir::new_with_name_in("dir", root_path).await;
    assert!(
        matches!(&result, Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists),
        "existing dir was adopted: {result:?}"
    );
    assert!(root_path.join("dir").join("data").is_file());

    let first = TempFile::new_with_name_in("file", root_path).await.unwrap();
    let result = TempFile::new_with_name_in("file", root_path).await;
    assert!(
        matches!(&result, Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists),
        "existing file was adopted: {result:?}"
    );
    assert!(first.file_path().is_file());

    #[cfg(unix)]
    {
        let target = root_path.join("target");
        std::fs::write(&target, b"ORIGINAL").unwrap();
        std::os::unix::fs::symlink(&target, root_path.join("link")).unwrap();
        let result = TempFile::new_with_name_in("link", root_path).await;
        assert!(result.is_err(), "symlink was followed: {result:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"ORIGINAL");
    }
}
