//! Windows 11 DWM system backdrops: `cargo run --example system_backdrop -- [acrylic|mica|mica-alt|blurred]`.
//! Keys 1-4 switch the backdrop at runtime.

use gpui::{
    App, Application, Bounds, Context, KeyBinding, Window, WindowBackgroundAppearance,
    WindowBounds, WindowControlArea, WindowOptions, actions, div, hsla, prelude::*, px, size,
};

actions!(system_backdrop, [Acrylic, Mica, MicaAlt, Blurred]);

struct BackdropView {
    current: WindowBackgroundAppearance,
}

impl BackdropView {
    fn set(
        &mut self,
        appearance: WindowBackgroundAppearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.current = appearance;
        window.set_background_appearance(appearance);
        cx.notify();
    }
}

impl Render for BackdropView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("root")
            .key_context("SystemBackdrop")
            .on_action(cx.listener(|this, _: &Acrylic, w, cx| {
                this.set(WindowBackgroundAppearance::AcrylicBackdrop, w, cx)
            }))
            .on_action(cx.listener(|this, _: &Mica, w, cx| {
                this.set(WindowBackgroundAppearance::MicaBackdrop, w, cx)
            }))
            .on_action(cx.listener(|this, _: &MicaAlt, w, cx| {
                this.set(WindowBackgroundAppearance::MicaAltBackdrop, w, cx)
            }))
            .on_action(cx.listener(|this, _: &Blurred, w, cx| {
                this.set(WindowBackgroundAppearance::Blurred, w, cx)
            }))
            .size_full()
            .flex()
            .flex_col()
            .text_color(hsla(0., 0., 0.92, 1.))
            .child(
                // 1px marker on the very first client row: it must stay visible.
                div().h(px(1.)).w_full().bg(hsla(0., 0., 1., 1.)),
            )
            .child(
                div()
                    .h(px(39.))
                    .w_full()
                    .window_control_area(WindowControlArea::Drag)
                    .px_4()
                    .flex()
                    .items_center()
                    .text_sm()
                    .child(format!("backdrop: {:?}   keys 1-4", self.current)),
            )
            .child(
                div()
                    .flex_1()
                    .m_4()
                    .rounded(px(14.))
                    .bg(hsla(0., 0., 0.08, 0.45))
                    .border_1()
                    .border_color(hsla(0., 0., 1., 0.10)),
            )
    }
}

fn main() {
    let appearance = match std::env::args().nth(1).as_deref() {
        Some("mica") => WindowBackgroundAppearance::MicaBackdrop,
        Some("mica-alt") => WindowBackgroundAppearance::MicaAltBackdrop,
        Some("blurred") => WindowBackgroundAppearance::Blurred,
        _ => WindowBackgroundAppearance::AcrylicBackdrop,
    };
    Application::new().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("1", Acrylic, None),
            KeyBinding::new("2", Mica, None),
            KeyBinding::new("3", MicaAlt, None),
            KeyBinding::new("4", Blurred, None),
        ]);
        let bounds = Bounds::centered(None, size(px(720.), px(440.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("system_backdrop".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_background: appearance,
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| BackdropView {
                    current: appearance,
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
