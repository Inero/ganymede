use super::{Hermes, resident_bytes};
use gpui::{IntoElement, ParentElement, Styled, Window, div, rgb};
use std::{
    sync::Arc,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant},
};

/// Shared counters only: the Hermes runtime never leaves the JS thread.
#[derive(Default)]
pub struct JsMetrics {
    pending: AtomicBool,
    frames: AtomicU64,
    heap: AtomicU64,
}

impl JsMetrics {
    fn request_frame(&self) -> bool {
        !self.pending.swap(true, Relaxed)
    }

    /// Drain completed heartbeats for one measurement interval.
    pub fn take_completed_frames(&self) -> u64 {
        self.frames.swap(0, Relaxed)
    }

    pub fn complete_frame(&self, runtime: Option<&mut Hermes>) {
        if let Some(runtime) = runtime {
            self.heap
                .store(runtime.heap_used_bytes().unwrap_or(0), Relaxed);
            self.frames.fetch_add(1, Relaxed);
        } else {
            self.heap.store(0, Relaxed);
        }
        self.pending.store(false, Relaxed);
    }
}

pub struct Devtools {
    js: Arc<JsMetrics>,
    since: Instant,
    frames: u64,
    gpui_fps: Option<f64>,
    js_heartbeats_per_second: Option<f64>,
    rss: Option<u64>,
    heap: Option<u64>,
}

impl Devtools {
    pub fn new(js: Arc<JsMetrics>) -> Self {
        Self {
            js,
            since: Instant::now(),
            frames: 0,
            gpui_fps: None,
            js_heartbeats_per_second: None,
            rss: None,
            heap: None,
        }
    }

    /// Keep a display-paced probe running. Coalescing bounds the JS queue to one
    /// heartbeat even when a reload or long-running script blocks the worker.
    pub fn on_frame(&mut self, window: &mut Window) -> bool {
        window.request_animation_frame();
        self.frames += 1;
        self.sample_at(Instant::now());
        self.js.request_frame()
    }

    fn sample_at(&mut self, now: Instant) {
        let elapsed = now.duration_since(self.since);
        if elapsed >= Duration::from_millis(500) {
            self.gpui_fps = Some(self.frames as f64 / elapsed.as_secs_f64());
            self.js_heartbeats_per_second =
                Some(self.js.take_completed_frames() as f64 / elapsed.as_secs_f64());
            self.rss = resident_bytes();
            self.heap = super::nonzero(self.js.heap.load(Relaxed));
            self.frames = 0;
            // Use the same timestamp as the denominator, retaining time spent
            // sampling RSS in the next interval rather than silently dropping it.
            self.since = now;
        }
    }

    pub fn render(&self) -> impl IntoElement {
        let row = |name: &'static str,
                   fps: Option<f64>,
                   unit: &'static str,
                   memory: Option<u64>,
                   label: &'static str| {
            div()
                .flex()
                .justify_between()
                .gap_4()
                .child(div().text_color(rgb(0xf4f4f5)).child(name))
                .child(format!(
                    "{} {unit}  ·  {} {label}",
                    rate(fps),
                    memory_size(memory)
                ))
        };
        div()
            .mt_auto()
            .p_3()
            .gap_2()
            .flex()
            .flex_col()
            .rounded_md()
            .border_1()
            .border_color(rgb(0x3f3f46))
            .bg(rgb(0x27272a))
            .text_sm()
            .text_color(rgb(0xa1a1aa))
            .child(
                div()
                    .text_color(rgb(0xf4f4f5))
                    .child("Devtools · Performance"),
            )
            .child(row(
                "GPUI",
                self.gpui_fps,
                "render FPS",
                self.rss,
                "host RSS",
            ))
            .child(row(
                "JavaScript",
                self.js_heartbeats_per_second,
                "heartbeats/s",
                self.heap,
                "heap used",
            ))
            .child(
                "Host RSS includes JS. Heartbeats measure JS responsiveness, not rendered frames.",
            )
    }
}

fn rate(fps: Option<f64>) -> String {
    fps.map(|fps| format!("{fps:.0}"))
        .unwrap_or_else(|| "—".into())
}

fn memory_size(bytes: Option<u64>) -> String {
    bytes
        .map(|bytes| format!("{:.1} MiB", bytes as f64 / 1_048_576.0))
        .unwrap_or_else(|| "—".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_frames_while_js_is_busy() {
        let metrics = JsMetrics::default();
        assert!(metrics.request_frame());
        assert!(!metrics.request_frame());
        assert!(!metrics.request_frame());
        let mut runtime = Hermes::new().unwrap();
        metrics.complete_frame(Some(&mut runtime));
        assert_eq!(metrics.frames.load(Relaxed), 1);
        assert!(metrics.heap.load(Relaxed) > 0);
        assert!(metrics.request_frame());
        metrics.complete_frame(None);
        assert_eq!(metrics.frames.load(Relaxed), 1);
        assert_eq!(metrics.heap.load(Relaxed), 0);
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;

    #[test]
    fn rates_use_actual_elapsed_time_and_fall_to_zero_during_a_stall() {
        let js = Arc::new(JsMetrics::default());
        let mut panel = Devtools::new(js.clone());
        let start = panel.since;
        // A 120 Hz GPUI producer with a JS worker servicing half the probes.
        panel.frames = 120;
        js.frames.store(60, Relaxed);
        panel.sample_at(start + Duration::from_secs(1));
        assert_eq!(panel.gpui_fps, Some(120.0));
        assert_eq!(panel.js_heartbeats_per_second, Some(60.0));
        // GPUI continues at 60 Hz while JS is blocked for the entire interval.
        panel.frames = 30;
        panel.sample_at(start + Duration::from_millis(1500));
        assert_eq!(panel.gpui_fps, Some(60.0));
        assert_eq!(panel.js_heartbeats_per_second, Some(0.0));
        // An irregular, delayed sample must divide by 1.5 s, not the target 0.5 s.
        panel.frames = 45;
        js.frames.store(15, Relaxed);
        panel.sample_at(start + Duration::from_secs(3));
        assert_eq!(panel.gpui_fps, Some(30.0));
        assert_eq!(panel.js_heartbeats_per_second, Some(10.0));
        assert_eq!(memory_size(Some(1_048_576)), "1.0 MiB");
    }
}
