use gpui::{
    App, Application, Bounds, Context, IntoElement, ParentElement, Render, Styled, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};

struct Ganymede;

impl Render for Ganymede {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().flex().child("test").text_color(rgb(0xf4f4f5))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.open_window(
            WindowOptions {
                ..Default::default()
            },
            |_, cx| cx.new(|_| Ganymede),
        )
        .expect("failed to open the Ganymede window");

        cx.activate(true);
    });
}
