# async-tempfile

[![Crates.io](https://img.shields.io/crates/v/async-tempfile)](https://crates.io/crates/async-tempfile)
[![Crates.io](https://img.shields.io/crates/l/async-tempfile)](https://crates.io/crates/async-tempfile)
[![CI](https://github.com/sunsided/async-tempfile-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/sunsided/async-tempfile-rs/actions/workflows/ci.yml)
[![docs.rs](https://img.shields.io/docsrs/async-tempfile)](https://docs.rs/async-tempfile/)
[![codecov](https://codecov.io/gh/sunsided/async-tempfile-rs/graph/badge.svg?token=LSY85I6M8Y)](https://codecov.io/gh/sunsided/async-tempfile-rs)
[![MSRV](https://img.shields.io/crates/msrv/async-tempfile)](https://crates.io/crates/async-tempfile)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)

Temporary files and directories for async code. Each one is deleted automatically when
the last reference to it is dropped. `TempFile` is an asynchronous wrapper based on
`tokio::fs`; `TempDir` and `TempPath` work with every executor.

```rust
use async_tempfile::TempFile;

#[tokio::main]
async fn main() {
    let parent = TempFile::new().await.unwrap();

    // The cloned reference will not delete the file when dropped.
    {
        let nested = parent.open_rw().await.unwrap();
        assert_eq!(nested.file_path(), parent.file_path());
        assert!(nested.file_path().is_file());
    }

    // The file still exists; it will be deleted when `parent` is dropped.
    assert!(parent.file_path().is_file());
}
```

## Builder, keep and persist

```rust
use async_tempfile::TempFile;

#[tokio::main]
async fn main() {
    // Configure a name via prefix/suffix; the file is created with an
    // exclusive (`O_EXCL`), unpredictable, collision-resistant name.
    let file = TempFile::builder()
        .prefix("session_")
        .suffix(".log")
        .create()
        .await
        .unwrap();

    // Turn the temporary file into a permanent one, or move it elsewhere:
    // let path = file.keep();                       // disables auto-deletion
    // let path = file.persist("/data/out.log").await.unwrap(); // moves it

    // Drop it explicitly on an async runtime without blocking the executor.
    file.drop_async().await;

    // `drop_async` consumes `file`, so the following is an *alternative* to the
    // line above (not an addition): close synchronously and observe any error.
    //   file.close().unwrap();
}
```

## Async runtimes

`TempFile` is an open file based on [tokio](https://crates.io/crates/tokio) and needs the
`tokio` feature, which is on by default.

`TempDir` and `TempPath` work with every executor. `TempPath` is a temporary file without
an open handle: create the path with this crate, then open the file with the file type of
your runtime.

```rust
use async_tempfile::TempPath;

#[tokio::main]
async fn main() {
    let path = TempPath::new().await.unwrap();

    // Any file API can open the path. The file is deleted when `path` is dropped.
    std::fs::write(&path, b"hello").unwrap();
}
```

Inside a tokio runtime, and with the `tokio` feature, the async functions of `TempDir` and
`TempPath` use `tokio::fs`. In all other cases they use `std::fs` on the calling thread.
The cleanup in `Drop` and in `close()` always uses `std::fs` and needs no runtime.

To use the crate without tokio:

```toml
async-tempfile = { version = "0.9", default-features = false }
```

## Features

| Feature | Default | Effect |
|---|---|---|
| `tokio` | yes | Adds `TempFile`, and uses `tokio::fs` inside a tokio runtime. |
| `uuid` | no | Uses UUIDv4 names from the [`uuid`](https://crates.io/crates/uuid) crate and adds the `new_with_uuid*` constructors. |

## MSRV

The minimum supported Rust version is 1.85. A minor release can raise it.

## License

Licensed under the [MIT license](https://github.com/sunsided/async-tempfile-rs/blob/main/LICENSE).

Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in this work by you shall be licensed as above, without any additional terms or
conditions.

## Contributing

See [CONTRIBUTING.md](https://github.com/sunsided/async-tempfile-rs/blob/main/CONTRIBUTING.md).
