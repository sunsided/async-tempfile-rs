//! Tests for `TempFile` with the `futures-io` traits on an executor that is not tokio.

use async_tempfile::{Error, Ownership, TempDir, TempFile};
use futures_lite::future::block_on;
use futures_lite::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use std::io::SeekFrom;

#[test]
fn write_seek_and_read_back() {
    block_on(async {
        let mut file = TempFile::new().await.unwrap();
        let location = file.file_path().clone();
        assert!(location.is_file());
        assert_eq!(file.ownership(), Ownership::Owned);

        file.write_all(b"hello world").await.unwrap();
        file.flush().await.unwrap();
        file.seek(SeekFrom::Start(6)).await.unwrap();

        let mut text = String::new();
        file.read_to_string(&mut text).await.unwrap();
        assert_eq!(text, "world");

        assert_eq!(file.metadata().await.unwrap().len(), 11);

        file.drop_async().await;
        assert!(!location.exists(), "drop_async must delete the file");
    });
}

#[test]
fn drop_deletes_and_second_handle_defers_deletion() {
    block_on(async {
        let file = TempFile::new().await.unwrap();
        let location = file.file_path().clone();

        let mut writer = file.open_rw().await.unwrap();
        writer.write_all(b"shared").await.unwrap();
        writer.flush().await.unwrap();

        drop(file);
        assert!(
            location.is_file(),
            "a second handle still refers to the file"
        );

        let mut reader = writer.open_ro().await.unwrap();
        let mut text = String::new();
        reader.read_to_string(&mut text).await.unwrap();
        assert_eq!(text, "shared");

        drop(writer);
        reader.close().unwrap();
        assert!(!location.exists());
    });
}

#[test]
fn persist_flushes_and_moves_the_file() {
    block_on(async {
        let dir = TempDir::new().await.unwrap();
        let target = dir.dir_path().join("kept.txt");

        let mut file = TempFile::new_in(dir.dir_path().as_path()).await.unwrap();
        // No flush here: `persist` must flush the data itself.
        file.write_all(b"persisted").await.unwrap();

        let moved = file.persist(&target).await.unwrap();
        assert_eq!(moved, target);
        assert_eq!(std::fs::read(&target).unwrap(), b"persisted");
    });
}

#[test]
fn persist_failure_keeps_the_file() {
    block_on(async {
        let dir = TempDir::new().await.unwrap();
        let file = TempFile::new_in(dir.dir_path().as_path()).await.unwrap();
        let location = file.file_path().clone();

        let target = dir.dir_path().join("missing").join("x");
        let error = file.persist(target).await.unwrap_err();

        assert_eq!(error.path, location);
        assert!(location.is_file(), "a failed persist must keep the file");
    });
}

#[test]
fn keep_stops_the_deletion() {
    block_on(async {
        let location = TempFile::new().await.unwrap().keep();
        assert!(location.is_file());

        std::fs::remove_file(location).unwrap();
    });
}

#[test]
fn named_constructor_is_exclusive_and_validates_the_name() {
    block_on(async {
        let dir = TempDir::new().await.unwrap();
        let root = dir.dir_path().as_path();

        let file = TempFile::new_with_name_in("data.bin", root).await.unwrap();
        assert_eq!(*file.file_path(), root.join("data.bin"));

        let again = TempFile::new_with_name_in("data.bin", root).await;
        assert!(
            matches!(again, Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists),
            "an existing name must not be opened"
        );
        assert!(
            file.file_path().is_file(),
            "the failed create must not delete the file"
        );

        for name in ["", ".", "..", "../x", "a/b"] {
            let rejected = TempFile::new_with_name_in(name, root).await;
            assert!(matches!(rejected, Err(Error::InvalidFile)), "name {name:?}");
        }
    });
}

#[test]
fn builder_applies_affixes_and_rejects_unsafe_ones() {
    block_on(async {
        let dir = TempDir::new().await.unwrap();

        let file = TempFile::builder()
            .prefix("pre_")
            .suffix(".bin")
            .dir(dir.dir_path())
            .create()
            .await
            .unwrap();
        let name = file
            .file_path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("pre_"), "name was {name}");
        assert_eq!(file.file_path().extension().unwrap(), "bin");
        assert_eq!(file.file_path().parent(), Some(dir.dir_path().as_path()));

        let rejected = TempFile::builder()
            .suffix("/etc/passwd")
            .dir(dir.dir_path())
            .create()
            .await;
        assert!(matches!(rejected, Err(Error::InvalidAffix)));
    });
}

#[test]
fn from_existing_borrows_or_owns() {
    block_on(async {
        let location = TempFile::new().await.unwrap().keep();

        let borrowed = TempFile::from_existing(location.as_path(), Ownership::Borrowed)
            .await
            .unwrap();
        assert_eq!(format!("{borrowed:?}"), format!("{location:?}"));
        drop(borrowed);
        assert!(location.is_file(), "a borrowed file is not deleted");

        let owned = TempFile::from_existing(location.as_path(), Ownership::Owned)
            .await
            .unwrap();
        owned.drop_async().await;
        assert!(!location.exists());

        let missing = TempFile::from_existing(location.as_path(), Ownership::Owned).await;
        assert!(matches!(missing, Err(Error::InvalidFile)));
    });
}

/// Inside a tokio runtime, and with the `tokio` feature, the file is a tokio
/// file. The `futures-io` traits must then work through the adapter.
#[tokio::test]
async fn futures_traits_work_inside_a_tokio_runtime() {
    let mut file = TempFile::new().await.unwrap();
    let location = file.file_path().clone();
    #[cfg(feature = "tokio")]
    assert!(file.as_tokio_file().is_some());

    file.write_all(b"tokio").await.unwrap();
    file.flush().await.unwrap();
    assert_eq!(std::fs::read(&location).unwrap(), b"tokio");

    assert_eq!(file.seek(SeekFrom::Start(2)).await.unwrap(), 2);
    let mut text = String::new();
    file.read_to_string(&mut text).await.unwrap();
    assert_eq!(text, "kio");
    assert_eq!(file.seek(SeekFrom::End(0)).await.unwrap(), 5);
    AsyncWriteExt::close(&mut file).await.unwrap();

    file.drop_async().await;
    assert!(!location.exists());
}

#[cfg(feature = "uuid")]
#[test]
fn uuid_constructors_create_exclusively() {
    block_on(async {
        let id = uuid::Uuid::new_v4();
        let file = TempFile::new_with_uuid(id).await.unwrap();
        assert!(
            file.file_path()
                .to_string_lossy()
                .ends_with(&id.to_string())
        );

        let again = TempFile::new_with_uuid(id).await;
        assert!(again.is_err(), "the same UUID must not open the file again");
    });
}

#[test]
fn trait_forwarding_reaches_the_file() {
    block_on(async {
        // The process ID and the clock make the name unique in the shared directory.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("async_fs_forwarding_{}_{nanos}.bin", std::process::id());
        let mut file = TempFile::new_with_name(&name).await.unwrap();
        let location = file.file_path().clone();
        assert_eq!(location.file_name().unwrap().to_string_lossy(), name);

        let parts = [std::io::IoSlice::new(b"ab"), std::io::IoSlice::new(b"cd")];
        let written = file.write_vectored(&parts).await.unwrap();
        assert!(written > 0, "a vectored write must make progress");
        file.flush().await.unwrap();

        // Outside a tokio runtime the file is an `async-fs` file.
        let raw = file.as_async_fs_file().expect("the backend is async-fs");
        assert_eq!(raw.metadata().await.unwrap().len(), written as u64);
        #[cfg(feature = "tokio")]
        assert!(file.as_tokio_file().is_none());
        #[cfg(feature = "tokio")]
        assert!(file.as_tokio_file_mut().is_none());

        let raw = file
            .as_async_fs_file_mut()
            .expect("the backend is async-fs");
        raw.seek(SeekFrom::Start(0)).await.unwrap();

        let mut first = [0_u8; 1];
        let mut second = [0_u8; 1];
        let mut buffers = [
            std::io::IoSliceMut::new(&mut first),
            std::io::IoSliceMut::new(&mut second),
        ];
        let read = file.read_vectored(&mut buffers).await.unwrap();
        assert!(read > 0, "a vectored read must make progress");
        assert_eq!(first, *b"a");

        // `close` of `AsyncWriteExt` flushes and closes the handle.
        AsyncWriteExt::close(&mut file).await.unwrap();

        drop(file);
        assert!(!location.exists());
    });
}

#[test]
fn file_methods_and_try_clone_share_the_file() {
    block_on(async {
        let mut file = TempFile::new().await.unwrap();

        file.set_len(4).await.unwrap();
        file.sync_data().await.unwrap();
        file.sync_all().await.unwrap();
        assert_eq!(file.metadata().await.unwrap().len(), 4);

        // The clone shares the cursor: its write moves the position of `file`.
        let mut clone = file.try_clone().await.unwrap();
        clone.write_all(b"ab").await.unwrap();
        clone.flush().await.unwrap();
        assert_eq!(file.seek(SeekFrom::Current(0)).await.unwrap(), 2);

        drop(clone);
        let location = file.file_path().clone();
        assert!(
            location.is_file(),
            "the first handle still refers to the file"
        );
        file.drop_async().await;
        assert!(!location.exists());
    });
}
