#[cfg(feature = "desktop")]
use gpui::{
    App, Application, Context, FocusHandle, IntoElement, KeyBinding, ParentElement, Render, Styled,
    Window, WindowOptions, actions, div, prelude::*, rgb,
};
#[cfg(feature = "desktop")]
use host::devtools::{Devtools, JsMetrics};
use host::hermes::Hermes;
#[cfg(feature = "desktop")]
use std::sync::Arc;

#[cfg(feature = "desktop")]
enum JsRequest {
    Reload {
        url: String,
        reply: futures_channel::oneshot::Sender<Result<String, String>>,
    },
    Frame,
}

#[cfg(feature = "desktop")]
fn start_js_thread(metrics: Arc<JsMetrics>) -> std::io::Result<std::sync::mpsc::Sender<JsRequest>> {
    let (sender, receiver) = std::sync::mpsc::channel::<JsRequest>();
    std::thread::Builder::new()
        .name("ganymede-js".into())
        .spawn(move || {
            let mut runtime = Hermes::new();
            // Closing the window drops the sender. Destroy Hermes here, on its owning thread.
            for request in receiver {
                let JsRequest::Reload { url, reply } = request else {
                    metrics.complete_frame(runtime.as_mut().ok());
                    continue;
                };
                let result = runtime
                    .as_mut()
                    .map_err(|error| error.clone())
                    .and_then(|runtime| {
                        let source = host::hermes::fetch_script(&url)?;
                        runtime.reload(&source, &url)
                    });
                let _ = reply.send(result);
            }
        })?;
    Ok(sender)
}

#[cfg(feature = "desktop")]
actions!(ganymede, [ReloadJavaScript]);

#[cfg(feature = "desktop")]
struct Ganymede {
    js_requests: std::sync::mpsc::Sender<JsRequest>,
    source_url: String,
    focus_handle: FocusHandle,
    status: String,
    loading: bool,
    devtools: Devtools,
}

#[cfg(feature = "desktop")]
impl Ganymede {
    fn reload(&mut self, _: &ReloadJavaScript, _: &mut Window, cx: &mut Context<Self>) {
        self.load_source(cx);
    }

    fn load_source(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.status = "Reloading JavaScript…".into();
        cx.notify();
        let (reply, result) = futures_channel::oneshot::channel();
        let _ = self.js_requests.send(JsRequest::Reload {
            url: self.source_url.clone(),
            reply,
        });
        cx.spawn(async move |this, cx| {
            let result = result
                .await
                .unwrap_or_else(|_| Err("JavaScript thread stopped".into()));
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(_) => {
                        this.status = "JavaScript reloaded. Press R to reload again.".into();
                        println!("Reloaded JavaScript from {}", this.source_url);
                    }
                    Err(error) => {
                        eprintln!("JavaScript reload failed: {error}");
                        this.status = format!("Reload failed: {error}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(feature = "desktop")]
impl Render for Ganymede {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.devtools.on_frame(window) {
            let _ = self.js_requests.send(JsRequest::Frame);
        }
        div()
            .id("ganymede")
            .key_context("Ganymede")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::reload))
            .size_full()
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .bg(rgb(0x18181b))
            .text_color(rgb(0xf4f4f5))
            .child(self.status.clone())
            .child(self.source_url.clone())
            .child(self.devtools.render())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        return run_desktop(None);
    }
    if args.len() != 2 || (args[0] != "--eval" && args[0] != "--url") {
        return Err(
            "usage: host [--eval <script.js|http(s)://url> | --url <http(s)://url>]".into(),
        );
    }
    let location = args[1].to_string_lossy();
    if args[0] == "--url" {
        return run_desktop(Some(location.into_owned()));
    }
    let mut runtime = Hermes::new().map_err(std::io::Error::other)?;
    let value = if location.starts_with("http://") || location.starts_with("https://") {
        runtime.evaluate_url(&location)
    } else {
        let source = std::fs::read_to_string(&args[1])?;
        runtime.evaluate(&source, &location)
    }
    .map_err(std::io::Error::other)?;
    println!("{value}");
    Ok(())
}

#[cfg(not(feature = "desktop"))]
fn run_desktop(_source_url: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    Err("enable the desktop feature to open a window, or use --eval <script.js>".into())
}

#[cfg(feature = "desktop")]
fn run_desktop(source_url: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let load_on_startup = source_url.is_some();
    let metrics = Arc::new(JsMetrics::default());
    let js_requests = start_js_thread(metrics.clone())?;
    let source_url = source_url
        .or_else(|| std::env::var("GANYMEDE_JS_URL").ok())
        .unwrap_or_else(|| "http://localhost:5173/index.ts".into());
    Application::new().run(move |cx: &mut App| {
        cx.bind_keys([KeyBinding::new("r", ReloadJavaScript, Some("Ganymede"))]);
        cx.open_window(
            WindowOptions {
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    let focus_handle = cx.focus_handle();
                    window.focus(&focus_handle);
                    let mut view = Ganymede {
                        js_requests,
                        source_url,
                        focus_handle,
                        loading: false,
                        devtools: Devtools::new(metrics),
                        status: "Press R to load or reload JavaScript.".into(),
                    };
                    if load_on_startup {
                        view.load_source(cx);
                    }
                    view
                })
            },
        )
        .expect("failed to open the Ganymede window");

        cx.activate(true);
    });
    Ok(())
}

#[cfg(all(test, feature = "desktop"))]
mod devtools_validation_tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        time::{Duration, Instant},
    };

    fn wait_reply(
        mut result: futures_channel::oneshot::Receiver<Result<String, String>>,
    ) -> Result<String, String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(result) = result.try_recv().unwrap() {
                return result;
            }
            assert!(Instant::now() < deadline, "JS worker timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn heartbeat_stops_during_reload_and_recovers_afterwards() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/stall.js", listener.local_addr().unwrap());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\n1")
                .unwrap();
        });
        let metrics = Arc::new(JsMetrics::default());
        let requests = start_js_thread(metrics.clone()).unwrap();
        requests.send(JsRequest::Frame).unwrap();
        let (reply, result) = futures_channel::oneshot::channel();
        requests.send(JsRequest::Reload { url, reply }).unwrap();
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(metrics.take_completed_frames(), 1);
        requests.send(JsRequest::Frame).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            metrics.take_completed_frames(),
            0,
            "blocked JS must not report heartbeats"
        );
        release_tx.send(()).unwrap();
        assert!(wait_reply(result).is_ok());
        // A subsequent request acts as a fence for the queued heartbeat.
        let (reply, result) = futures_channel::oneshot::channel();
        requests
            .send(JsRequest::Reload {
                url: "file:///unsupported".into(),
                reply,
            })
            .unwrap();
        assert!(wait_reply(result).is_err());
        assert_eq!(metrics.take_completed_frames(), 1);
        server.join().unwrap();
    }
}
