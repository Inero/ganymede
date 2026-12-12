use gpui::{App, AppContext, Context, Render, TaskExt, WindowOptions};
use gpui_platform::application;

/// Start GPUI and open a window with an application-provided root view.
pub fn run<V: Render + 'static>(build_root: impl FnOnce(&mut Context<V>) -> V + 'static) {
    application().run(move |cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| cx.new(build_root))
            .detach_and_log_err(cx);
        cx.activate(true);

        cx.spawn(async |_| {
            let mut runtime = ganymede_hermes::Runtime::new()
                .await
                .expect("failed to create Hermes runtime");
            // TODO add bridge here for return values
            let result = runtime
                .evaluate("console.log('6 * 7'); 9 + 10;")
                .await
                .expect("failed to run startup JavaScript");
            println!("Hermes: {result}");
        })
        .detach();
    });
}
