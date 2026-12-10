//! Native application startup shared by Ganymede apps.

use gpui::{App, AppContext, Application, Context, Render, WindowOptions};

/// Start GPUI and open a window with an application-provided root view.
pub fn run<V: Render + 'static>(build_root: impl FnOnce(&mut Context<V>) -> V + 'static) {
    Application::new().run(move |cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| cx.new(build_root))
            .expect("failed to open the Ganymede window");
        cx.activate(true);
    });
}
