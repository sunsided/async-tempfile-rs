//! Tests for the branded aliases `TokioTempFile` and `AsyncFsTempFile`, and
//! for the conversions between them and `TempFile`.

use async_tempfile::TempFile;

/// The tokio brand: forced backend, `Deref`, conversions and the builder.
#[cfg(feature = "tokio")]
mod tokio_brand {
    use super::TempFile;
    use async_tempfile::TokioTempFile;
    use std::borrow::{Borrow, BorrowMut};
    use tokio::fs::File;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn derefs_to_the_tokio_file() {
        let mut file = TokioTempFile::new().await.unwrap();
        let location = file.file_path().clone();

        file.write_all(b"abc").await.unwrap();
        file.flush().await.unwrap();

        // `set_permissions` is a method of `tokio::fs::File` only.
        let permissions = file.metadata().await.unwrap().permissions();
        file.set_permissions(permissions).await.unwrap();

        let _: &File = &file;
        let _: &mut File = &mut file;
        let _: &File = file.as_ref();
        let _: &File = Borrow::<File>::borrow(&file);
        let _: &mut File = BorrowMut::<File>::borrow_mut(&mut file);

        // The handles that come from a branded file keep the brand.
        let second: TokioTempFile = file.open_rw().await.unwrap();
        let third: TokioTempFile = file.try_clone().await.unwrap();
        drop((second, third));

        file.drop_async().await;
        assert!(!location.exists());
    }

    #[tokio::test]
    async fn converts_from_and_to_the_dynamic_type() {
        let file = TempFile::new().await.unwrap();
        let location = file.file_path().clone();

        let branded = file
            .into_tokio()
            .expect("inside tokio the file is a tokio file");
        assert_eq!(branded.metadata().await.unwrap().len(), 0);

        let dynamic: TempFile = branded.into_dynamic();
        assert!(dynamic.as_tokio_file().is_some());
        #[cfg(feature = "async-fs")]
        let dynamic = dynamic
            .into_async_fs()
            .expect_err("a tokio file is not an async-fs file");

        drop(dynamic);
        assert!(!location.exists(), "the last value deleted the file");
    }

    #[tokio::test]
    async fn builder_creates_a_branded_file() {
        let file: TokioTempFile = TempFile::builder()
            .prefix("brand_")
            .create_on()
            .await
            .unwrap();

        let name = file.file_path().file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("brand_"), "name was {name}");
    }
}

/// The `async-fs` brand: forced backend also inside tokio, and `Deref`.
#[cfg(feature = "async-fs")]
mod async_fs_brand {
    use super::TempFile;
    use async_tempfile::AsyncFsTempFile;
    use futures_lite::future::block_on;
    use futures_lite::io::AsyncWriteExt;
    use std::borrow::{Borrow, BorrowMut};

    #[test]
    fn derefs_to_the_async_fs_file() {
        block_on(async {
            let mut file = AsyncFsTempFile::new().await.unwrap();
            let location = file.file_path().clone();

            file.write_all(b"abc").await.unwrap();
            file.flush().await.unwrap();

            // `set_permissions` is a method of `async_fs::File` only.
            let permissions = file.metadata().await.unwrap().permissions();
            file.set_permissions(permissions).await.unwrap();

            let _: &async_fs::File = &file;
            let _: &mut async_fs::File = &mut file;
            let _: &async_fs::File = file.as_ref();
            let _: &async_fs::File = Borrow::<async_fs::File>::borrow(&file);
            let _: &mut async_fs::File = BorrowMut::<async_fs::File>::borrow_mut(&mut file);

            let dynamic: TempFile = file.into_dynamic();
            let branded = dynamic.into_async_fs().expect("the file keeps its backend");
            #[cfg(feature = "tokio")]
            assert!(branded.into_dynamic().into_tokio().is_err());
            #[cfg(not(feature = "tokio"))]
            drop(branded);

            assert!(!location.exists());
        });
    }

    /// The brand forces the backend. The dynamic type selects tokio here.
    #[tokio::test]
    async fn forces_the_backend_inside_a_tokio_runtime() {
        let file = AsyncFsTempFile::new().await.unwrap();
        assert!(file.as_async_fs_file().is_some());

        let reopened: AsyncFsTempFile = file.open_ro().await.unwrap();
        assert_eq!(reopened.metadata().await.unwrap().len(), 0);
    }
}
