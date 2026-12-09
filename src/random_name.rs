//! Generation of the random core of a temporary name.

#[cfg(not(feature = "uuid"))]
use std::hash::{BuildHasher, Hasher, RandomState};
#[cfg(not(feature = "uuid"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(feature = "uuid"))]
use std::time::SystemTime;

/// Strictly monotonic per-process counter. Guarantees that two names generated
/// within the same process never collide, even when created at the same instant.
#[cfg(not(feature = "uuid"))]
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Generates the unpredictable, collision-resistant random core of a name,
/// without any prefix or suffix. With the `uuid` feature this is a `UUIDv4`.
#[cfg(feature = "uuid")]
pub(crate) fn random_core_name() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Generates the unpredictable, collision-resistant random core of a name,
/// without any prefix or suffix.
#[cfg(not(feature = "uuid"))]
pub(crate) fn random_core_name() -> String {
    let pid = std::process::id();

    // OS-seeded entropy: `RandomState`'s keys are derived from the operating
    // system RNG, so hashing empty input yields ~64 random bits per call.
    // This makes generated names unpredictable (no symlink/preexisting-file
    // races) without pulling in an RNG dependency.
    let entropy = RandomState::new().build_hasher().finish();

    // Strictly monotonic within the process for guaranteed local uniqueness.
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);

    // Wall-clock time for additional cross-process variation.
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or(std::time::Duration::from_secs(0));
    let (secs, subsec_nanos) = (now.as_secs(), now.subsec_nanos());

    format!("{pid:x}{secs:x}{subsec_nanos:x}{entropy:x}{counter:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Property guard for the name generator: across many rapid calls every
    /// name must be distinct. Guards against regressions in the counter /
    /// entropy / format wiring.
    #[test]
    fn names_are_unique_over_many_iterations() {
        use std::collections::HashSet;

        const ITERATIONS: usize = 10_000;
        let mut seen = HashSet::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let name = random_core_name();
            assert_ne!(name, "");
            assert!(
                seen.insert(name.clone()),
                "duplicate name generated: {name}"
            );
        }
    }

    /// Affixes containing a path separator must be flagged unsafe so they can be
    /// rejected before reaching the filesystem (see `crate::affix_is_safe`).
    #[test]
    fn separator_bearing_affixes_are_unsafe() {
        assert!(crate::affix_is_safe("ok_"));
        assert!(crate::affix_is_safe(".log"));
        assert!(crate::affix_is_safe("")); // empty is fine
        assert!(crate::affix_is_safe("..")); // no separator -> still a plain name fragment

        assert!(!crate::affix_is_safe("../"));
        assert!(!crate::affix_is_safe("a/b"));
        assert!(!crate::affix_is_safe("/etc/passwd"));

        // Backslash is a path separator only on Windows. `is_separator` is
        // platform-aware, so the expectation differs by target: rejected on
        // Windows, an ordinary filename character elsewhere.
        #[cfg(windows)]
        assert!(!crate::affix_is_safe("a\\b"));
        #[cfg(not(windows))]
        assert!(crate::affix_is_safe("a\\b"));
    }

    /// Caller-supplied names must be exactly one ordinary path component (see
    /// `crate::name_is_safe`).
    #[test]
    fn only_single_component_names_are_safe() {
        assert!(crate::name_is_safe("file.txt"));
        assert!(crate::name_is_safe("..hidden"));

        assert!(!crate::name_is_safe(""));
        assert!(!crate::name_is_safe("."));
        assert!(!crate::name_is_safe(".."));
        assert!(!crate::name_is_safe("../x"));
        assert!(!crate::name_is_safe("a/b"));
        assert!(!crate::name_is_safe("a/"));
        assert!(!crate::name_is_safe("/etc/passwd"));
    }
}
