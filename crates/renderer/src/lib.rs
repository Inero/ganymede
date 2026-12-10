//! The initial GPUI root view, extracted from the playground.

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div, rgb};

pub struct Ganymede;

impl Render for Ganymede {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().flex().child("test").text_color(rgb(0xf4f4f5))
    }
}
