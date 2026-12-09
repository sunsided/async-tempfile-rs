//! Tests for the drop-safety contract: temporary files/directories are always
//! cleaned up (even under cancellation or panic) and dropping never deadlocks.
//!
//! See the project plan's "Drop-safety contract" for the invariants exercised
//! here:
//!   1. lock-free core → `Drop` cannot deadlock on a lock
//!   2. synchronous `Drop` never re-enters the runtime
//!   3. the synchronous `Drop` is the always-armed backstop; async paths disarm
//!      only after success → cancellation/panic always falls back to cleanup
//!   4. field order closes handles before deletion

use std::time::Duration;

mod behavior;
mod cancellation;
mod deadlock;
mod panic;
mod stress;

/// Longest time that a test waits before it reports a deadlock.
const WATCHDOG: Duration = Duration::from_secs(5);
