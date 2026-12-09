//! Panic-safety (invariant 3).

use async_tempfile::TempFile;

#[test]
fn panic_while_holding_deletes_file() {
    use std::sync::{Arc, Mutex};

    let captured: Arc<Mutex<Option<std::path::PathBuf>>> = Arc::new(Mutex::new(None));
    let captured_clone = captured.clone();

    let handle = std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let file = TempFile::new().await.unwrap();
            *captured_clone.lock().unwrap() = Some(file.file_path().clone());
            panic!("boom while holding a TempFile");
        });
    });

    // The spawned thread panics; unwinding must run the file's `Drop`.
    assert!(handle.join().is_err(), "thread was expected to panic");

    let path = captured.lock().unwrap().clone().expect("path was captured");
    assert!(
        !path.exists(),
        "a TempFile must be deleted while unwinding from a panic"
    );
}
