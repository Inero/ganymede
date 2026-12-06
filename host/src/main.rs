mod network;
mod runtime;
use gpui::{prelude::*, *};
use runtime::{Bundle, Command, Event, Node};
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender},
    time::Duration,
};
struct Desktop {
    commands: Sender<Command>,
    tree: Node,
    error: Option<String>,
}
impl Desktop {
    fn element(n: &Node, cx: &mut Context<Self>) -> AnyElement {
        match n.kind.as_str() {
            "button" => {
                let id = n.id;
                div()
                    .id(id as usize)
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(0x3559a0))
                    .hover(|s| s.bg(rgb(0x4774c7)))
                    .cursor_pointer()
                    .child(n.text.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let _ = this.commands.send(Command::Click(id));
                        cx.notify();
                    }))
                    .into_any_element()
            }
            "text" => div().text_xl().child(n.text.clone()).into_any_element(),
            _ => div()
                .flex()
                .flex_col()
                .gap_3()
                .children(n.children.iter().map(|child| Self::element(child, cx)))
                .into_any_element(),
        }
    }
}
impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap_4()
            .bg(rgb(0x151923))
            .text_color(rgb(0xf4f5f7))
            .child(Self::element(&self.tree, cx));
        if let Some(e) = &self.error {
            content = content.child(e.clone());
        }
        content
    }
}
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let dev = args.iter().any(|arg| arg == "--dev");
    let headless = args.iter().any(|arg| arg == "--headless");
    let bundle = match args
        .iter()
        .find(|arg| !arg.to_string_lossy().starts_with("--"))
    {
        Some(path) => Bundle::File(PathBuf::from(path)),
        None => embedded_bundle(),
    };
    let (commands, events, worker) = runtime::start(bundle, dev);
    if headless {
        worker.join().unwrap();
        return;
    }
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(480.), px(360.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Hermes × React × GPUI".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    SelfUpdates::attach(events, cx);
                    Desktop {
                        commands,
                        tree: Node::loading(),
                        error: None,
                    }
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
struct SelfUpdates;
impl SelfUpdates {
    fn attach(events: Receiver<Event>, cx: &mut Context<Desktop>) {
        cx.spawn(async move |entity, cx| loop {
            Timer::after(Duration::from_millis(16)).await;
            if entity
                .update(cx, |this, cx| {
                    let mut changed = false;
                    while let Ok(event) = events.try_recv() {
                        match event {
                            Event::Tree(tree) => {
                                this.tree = tree;
                                this.error = None;
                            }
                            Event::Error(error) => this.error = Some(error),
                            Event::Recovered => this.error = None,
                        }
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
    }
}

#[cfg(feature = "embedded-app")]
fn embedded_bundle() -> Bundle {
    Bundle::Embedded(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../build/app/app.hbc"
    )))
}
#[cfg(not(feature = "embedded-app"))]
fn embedded_bundle() -> Bundle {
    eprintln!(
        "Use bun run dev for development, or bun run build to create the standalone executable."
    );
    std::process::exit(2);
}
