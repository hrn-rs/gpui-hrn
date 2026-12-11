//! In-window dual Kawase backdrop blur: `cargo run --example backdrop_blur`.

use gpui::{
    App, Application, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, div, hsla, prelude::*, px, size,
};

struct BlurDemo;

impl Render for BlurDemo {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let stripes = (0..24).map(|i| {
            div()
                .h(px(28.))
                .w_full()
                .bg(hsla(i as f32 / 24.0, 0.85, 0.55, 1.0))
                .text_color(hsla(0., 0., 0., 1.))
                .px_4()
                .child(format!(
                    "{i:02}  The quick brown fox jumps over the lazy dog"
                ))
        });
        let panel = |radius: f32, saturation: f32| {
            div()
                .w(px(240.))
                .h(px(200.))
                .rounded(px(18.))
                .backdrop_blur(px(radius))
                .backdrop_saturation(saturation)
                .backdrop_tint(hsla(0., 0., 0.06, 0.35))
                .backdrop_noise(0.02)
                .backdrop_highlight(0.35)
                .border_1()
                .border_color(hsla(0., 0., 1., 0.08))
                .p_4()
                .text_color(hsla(0., 0., 0.95, 1.))
                .child(format!("blur {radius}px  sat {saturation}"))
        };
        div()
            .size_full()
            .relative()
            .bg(hsla(0., 0., 0.1, 1.))
            .child(div().flex().flex_col().children(stripes))
            .child(
                div()
                    .absolute()
                    .top(px(80.))
                    .left(px(40.))
                    .flex()
                    .gap(px(24.))
                    .child(panel(8., 1.0))
                    .child(panel(24., 0.15))
                    .child(panel(64., 0.0)),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(860.), px(672.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_background: WindowBackgroundAppearance::Opaque,
                ..Default::default()
            },
            |_, cx| cx.new(|_| BlurDemo),
        )
        .unwrap();
        cx.activate(true);
    });
}
