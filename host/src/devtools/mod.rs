//! Development performance instrumentation, kept separate from the application UI.
use crate::hermes::Hermes;

unsafe extern "C" {
    fn ganymede_devtools_heap(runtime: *mut std::ffi::c_void) -> u64;
    fn ganymede_devtools_rss() -> u64;
}

impl Hermes {
    pub fn heap_used_bytes(&mut self) -> Option<u64> {
        // SAFETY: the live runtime is exclusively borrowed on its owning thread.
        nonzero(unsafe { ganymede_devtools_heap(self.runtime.as_ptr()) })
    }
}

pub fn resident_bytes() -> Option<u64> {
    // SAFETY: this reads process statistics without borrowing runtime state.
    nonzero(unsafe { ganymede_devtools_rss() })
}

fn nonzero(bytes: u64) -> Option<u64> {
    (bytes != 0).then_some(bytes)
}

#[cfg(feature = "desktop")]
mod panel;
#[cfg(feature = "desktop")]
pub use panel::{Devtools, JsMetrics};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_live_heap_across_reload() {
        let mut runtime = Hermes::new().unwrap();
        let before = runtime.heap_used_bytes().unwrap();
        runtime
            .evaluate(
                "globalThis.retained = Array.from({length: 100000}, (_, i) => ({i}));",
                "memory.js",
            )
            .unwrap();
        assert!(runtime.heap_used_bytes().unwrap() > before);
        runtime.reload("1", "reload.js").unwrap();
        assert!(runtime.heap_used_bytes().unwrap() < before + 1_000_000);
        assert!(resident_bytes().unwrap() > 0);
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;

    #[test]
    fn heap_agrees_with_hermes_internal_statistics() {
        let mut runtime = Hermes::new().unwrap();
        for count in [0, 100_000, 300_000] {
            runtime
                .evaluate(
                    &format!(
                        "globalThis.retained = Array.from({{length: {count}}}, (_, i) => ({{i}}));"
                    ),
                    "heap-load.js",
                )
                .unwrap();
            // Query through Hermes's independent JS API, rather than the FFI.
            let internal: u64 = runtime
                .evaluate(
                    "HermesInternal.getInstrumentedStats().js_allocatedBytes",
                    "heap-reference.js",
                )
                .unwrap()
                .parse()
                .unwrap();
            let bridge = runtime.heap_used_bytes().unwrap();
            // Querying from JS allocates a stats object and result strings.
            let difference = bridge.abs_diff(internal);
            println!(
                "objects={count}: HermesInternal={internal} B, bridge={bridge} B, difference={difference} B"
            );
            assert!(difference < 64 * 1024, "heap readings disagree");
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn rss_agrees_with_os_and_tracks_touched_memory() {
        fn compare_with_ps() -> u64 {
            let before = resident_bytes().unwrap();
            let output = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .unwrap();
            assert!(output.status.success());
            let os_bytes = std::str::from_utf8(&output.stdout)
                .unwrap()
                .trim()
                .parse::<u64>()
                .unwrap()
                * 1024;
            let after = resident_bytes().unwrap();
            println!("RSS: bridge before={before} B, ps={os_bytes} B, bridge after={after} B");
            // ps rounds to KiB; allow small allocations by the test/Command code.
            assert!(os_bytes >= before.min(after).saturating_sub(1024 * 1024));
            assert!(os_bytes <= before.max(after) + 1024 * 1024);
            after
        }
        let before = compare_with_ps();
        // Write every page: reserving virtual address space alone is not RSS.
        let mut allocation = vec![0_u8; 32 * 1024 * 1024];
        for byte in allocation.iter_mut().step_by(4096) {
            *byte = 0xff;
        }
        std::hint::black_box(&allocation);
        let after = compare_with_ps();
        println!(
            "32 MiB touched allocation: RSS increased by {} B",
            after.saturating_sub(before)
        );
        assert!(after > before + 24 * 1024 * 1024);
    }
}
