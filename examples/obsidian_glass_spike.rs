//! Obsidian Glass spike for hrn-desk: frameless window over the DWM Acrylic backdrop, a feed of
//! 500 cards auto-scrolling at 2000 px/s and three dual Kawase glass layers on top (approval
//! tray, composer, Ctrl+K palette). Frame intervals and GPU timings are measured live.
//!
//! cargo run --release --example obsidian_glass_spike
//! cargo run --release --example obsidian_glass_spike -- --benchmark-frames 240
//!
//! Flags: --benchmark-frames N (measure N frames after warmup, print a report, exit),
//! --warmup-frames N (default 120), --speed PX_PER_S (default 2000), --no-blur, --no-palette.
//! Keys: Ctrl+K palette, Space pause scroll, B toggle blur, Esc close palette, Ctrl+Q quit.

use std::time::{Duration, Instant};

use gpui::{
    App, Application, Bounds, BoxShadow, Context, Div, FocusHandle, Hsla, KeyBinding, Pixels,
    SharedString, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowControlArea, WindowOptions, actions, div, hsla, point, prelude::*, px, size,
};

actions!(
    obsidian_glass_spike,
    [TogglePalette, ClosePalette, TogglePause, ToggleBlur, Quit]
);

const CARD_COUNT: usize = 500;
const CARD_HEIGHT: f32 = 112.0;
const CARD_GAP: f32 = 12.0;
const ROW: f32 = CARD_HEIGHT + CARD_GAP;
const RAIL_WIDTH: f32 = 236.0;
const TITLEBAR_HEIGHT: f32 = 40.0;
const COLUMN_WIDTH: f32 = 740.0;
const GLASS_BLUR: f32 = 28.0;

const SANS: &str = "Segoe UI Variable Text";
const MONO: &str = "Cascadia Mono";
const ICONS: &str = "Segoe Fluent Icons";

fn ink(l: f32) -> Hsla {
    hsla(0., 0., l, 1.)
}
fn white(a: f32) -> Hsla {
    hsla(0., 0., 1., a)
}
const W1: f32 = 0.96;
const W2: f32 = 0.78;
const W3: f32 = 0.58;
const W4: f32 = 0.42;
const W5: f32 = 0.30;

#[derive(Clone, Debug)]
struct Config {
    benchmark_frames: Option<usize>,
    warmup_frames: usize,
    speed: f32,
    blur: bool,
    palette: bool,
}

impl Config {
    fn from_args() -> Self {
        let mut config = Config {
            benchmark_frames: None,
            warmup_frames: 120,
            speed: 2000.0,
            blur: true,
            palette: true,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = |name: &str| -> f64 {
                args.next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| panic!("{name} expects a number"))
            };
            match arg.as_str() {
                "--benchmark-frames" => config.benchmark_frames = Some(value(&arg) as usize),
                "--warmup-frames" => config.warmup_frames = value(&arg) as usize,
                "--speed" => config.speed = value(&arg) as f32,
                "--no-blur" => config.blur = false,
                "--no-palette" => config.palette = false,
                other => panic!("unknown flag {other}"),
            }
        }
        config
    }
}

#[derive(Default)]
struct Stats {
    frame_ms: Vec<f32>,
    gpu_frame_ms: Vec<f32>,
    gpu_blur_ms: Vec<f32>,
    gpu_blur_regions: Vec<u32>,
}

fn percentile(values: &[f32], p: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let rank = ((p / 100.0) * (sorted.len() - 1) as f32).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

struct Spike {
    config: Config,
    focus: FocusHandle,
    offset: f32,
    paused: bool,
    blur: bool,
    palette: bool,
    frame: usize,
    last_frame: Option<Instant>,
    started: Instant,
    stats: Stats,
    live: Stats,
    live_label: SharedString,
    live_updated: Instant,
    stream_chars: usize,
    finished: bool,
}

impl Spike {
    fn new(config: Config, cx: &mut Context<Self>) -> Self {
        Self {
            blur: config.blur,
            palette: config.palette,
            config,
            focus: cx.focus_handle(),
            offset: 0.0,
            paused: false,
            frame: 0,
            last_frame: None,
            started: Instant::now(),
            stats: Stats::default(),
            live: Stats::default(),
            live_label: "measuring".into(),
            live_updated: Instant::now(),
            stream_chars: 0,
            finished: false,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|last| now - last)
            .unwrap_or(Duration::ZERO);
        self.last_frame = Some(now);
        self.frame += 1;

        if !self.paused {
            let total = CARD_COUNT as f32 * ROW;
            self.offset = (self.offset + self.config.speed * dt.as_secs_f32()) % total;
            self.stream_chars = (self.stream_chars + 20) % STREAM.len();
        }

        let gpu = gpui::take_gpu_timings();
        let frame_ms = dt.as_secs_f32() * 1000.0;
        if self.frame > 1 {
            self.live.frame_ms.push(frame_ms);
        }
        for t in &gpu {
            self.live.gpu_frame_ms.push(t.frame_ms);
            self.live.gpu_blur_ms.push(t.backdrop_blur_ms);
        }

        if let Some(target) = self.config.benchmark_frames {
            if self.frame == self.config.warmup_frames {
                self.started = now;
            } else if self.frame > self.config.warmup_frames && !self.finished {
                self.stats.frame_ms.push(frame_ms);
                for t in &gpu {
                    self.stats.gpu_frame_ms.push(t.frame_ms);
                    self.stats.gpu_blur_ms.push(t.backdrop_blur_ms);
                    self.stats.gpu_blur_regions.push(t.backdrop_blur_regions);
                }
                if self.stats.frame_ms.len() >= target {
                    self.finished = true;
                    self.report(now - self.started);
                    cx.quit();
                }
            }
        }

        if now - self.live_updated > Duration::from_millis(500) && !self.live.frame_ms.is_empty() {
            let p50 = percentile(&self.live.frame_ms, 50.0);
            let p99 = percentile(&self.live.frame_ms, 99.0);
            let blur = percentile(&self.live.gpu_blur_ms, 50.0);
            let gpu = percentile(&self.live.gpu_frame_ms, 50.0);
            self.live_label = format!(
                "{:.0} fps · p99 {:.2} ms · gpu {:.2} ms · blur {:.2} ms",
                1000.0 / p50,
                p99,
                gpu,
                blur
            )
            .into();
            self.live = Stats::default();
            self.live_updated = now;
        }
    }

    fn report(&self, wall: Duration) {
        let s = &self.stats;
        let p = |v: &[f32], q| percentile(v, q);
        let median = p(&s.frame_ms, 50.0);
        let long = s.frame_ms.iter().filter(|&&f| f > median * 1.5).count();
        let regions = s.gpu_blur_regions.iter().copied().max().unwrap_or(0);
        let per_region = |q| p(&s.gpu_blur_ms, q) / regions.max(1) as f32;
        println!("obsidian_glass_spike benchmark");
        println!(
            "  setup: {} cards, scroll {} px/s, blur {}, palette {}, glass radius {} px",
            CARD_COUNT,
            self.config.speed,
            if self.blur { "on" } else { "off" },
            if self.palette { "on" } else { "off" },
            GLASS_BLUR
        );
        println!(
            "  frames: {} measured after {} warmup, {:.2} s wall, {:.1} fps average",
            s.frame_ms.len(),
            self.config.warmup_frames,
            wall.as_secs_f32(),
            s.frame_ms.len() as f32 / wall.as_secs_f32()
        );
        println!(
            "  frame interval ms: p50 {:.2}  p95 {:.2}  p99 {:.2}  max {:.2}  long(>1.5x p50) {}",
            median,
            p(&s.frame_ms, 95.0),
            p(&s.frame_ms, 99.0),
            p(&s.frame_ms, 100.0),
            long
        );
        println!(
            "  gpu frame ms:      p50 {:.3}  p95 {:.3}  p99 {:.3}  ({} samples)",
            p(&s.gpu_frame_ms, 50.0),
            p(&s.gpu_frame_ms, 95.0),
            p(&s.gpu_frame_ms, 99.0),
            s.gpu_frame_ms.len()
        );
        println!(
            "  gpu blur ms ({} regions): p50 {:.3}  p95 {:.3}  p99 {:.3}  per region p99 {:.3}",
            regions,
            p(&s.gpu_blur_ms, 50.0),
            p(&s.gpu_blur_ms, 95.0),
            p(&s.gpu_blur_ms, 99.0),
            per_region(99.0)
        );
    }

    fn glass(&self) -> Div {
        let panel = div()
            .rounded(px(16.))
            .border_1()
            .border_color(white(0.085))
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.42),
                offset: point(px(0.), px(18.)),
                blur_radius: px(44.),
                spread_radius: px(-6.),
            }]);
        if self.blur {
            panel
                .backdrop_blur(px(GLASS_BLUR))
                .backdrop_saturation(0.15)
                .backdrop_tint(hsla(0., 0., 0.085, 0.36))
                .backdrop_noise(0.018)
                .backdrop_highlight(0.42)
        } else {
            panel.bg(hsla(0., 0., 0.12, 0.97))
        }
    }

    fn titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let caption = |id: &'static str, glyph: &'static str, area: WindowControlArea| {
            div()
                .id(id)
                .occlude()
                .w(px(46.))
                .h(px(TITLEBAR_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .font_family(ICONS)
                .text_size(px(10.))
                .text_color(ink(W3))
                .hover(|s| s.bg(white(0.06)).text_color(ink(W1)))
                .window_control_area(area)
                .child(glyph)
        };
        div()
            .h(px(TITLEBAR_HEIGHT))
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(RAIL_WIDTH))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pl(px(18.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .size(px(14.))
                            .rounded_full()
                            .border_1()
                            .border_color(ink(W1))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().size(px(5.)).rounded_full().bg(ink(W1))),
                    )
                    .child(div().text_size(px(13.)).text_color(ink(W1)).child("hrn"))
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(ink(W5))
                            .child("desk spike"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.5))
                            .text_color(ink(W4))
                            .child("#0 director → #10 harness → #12 · opus 5.5 · gen 3"),
                    )
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(ink(W3))
                            .child(self.live_label.clone()),
                    ),
            )
            .child(
                caption("min", "\u{E921}", WindowControlArea::Min).on_click(|_, window, cx| {
                    window.minimize_window();
                    cx.stop_propagation();
                }),
            )
            .child(
                caption("max", "\u{E922}", WindowControlArea::Max).on_click(|_, window, cx| {
                    if !window.is_maximized() {
                        window.zoom_window();
                        cx.stop_propagation();
                    }
                }),
            )
            .child(
                caption("close", "\u{E8BB}", WindowControlArea::Close)
                    .hover(|s| s.bg(hsla(0., 0., 0.85, 0.16)).text_color(ink(1.)))
                    .on_click(cx.listener(|_, _, window, cx| {
                        window.remove_window();
                        cx.stop_propagation();
                    })),
            )
    }

    fn rail(&self) -> impl IntoElement {
        let section = |title: &'static str, count: usize| {
            div()
                .mt(px(14.))
                .mb(px(4.))
                .px(px(10.))
                .flex()
                .justify_between()
                .text_size(px(11.))
                .text_color(ink(W4))
                .child(title)
                .child(
                    div()
                        .font_family(MONO)
                        .text_color(ink(W5))
                        .child(count.to_string()),
                )
        };
        let row = |name: &'static str, meta: &'static str, active: bool, working: bool| {
            div()
                .h(px(30.))
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(active, |d| d.bg(white(0.055)))
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .when(working, |d| d.bg(ink(W2)))
                        .when(!working, |d| d.border_1().border_color(ink(W4))),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.5))
                        .text_color(if active { ink(W1) } else { ink(W3) })
                        .child(name),
                )
                .child(
                    div()
                        .font_family(MONO)
                        .text_size(px(10.5))
                        .text_color(ink(W5))
                        .child(meta),
                )
        };
        div()
            .w(px(RAIL_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(10.))
            .border_r_1()
            .border_color(white(0.06))
            .child(
                div()
                    .h(px(30.))
                    .mx(px(4.))
                    .mt(px(6.))
                    .px(px(10.))
                    .rounded(px(9.))
                    .bg(white(0.03))
                    .border_1()
                    .border_color(white(0.07))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(ink(W4))
                    .child("Найти вкладку")
                    .child(div().font_family(MONO).text_size(px(10.5)).child("Ctrl K")),
            )
            .child(section("Ждут тебя", 2))
            .child(row("#12 mux-ws", "approve", true, true))
            .child(row("#14 relay", "ask", false, false))
            .child(section("Активные", 3))
            .child(row("#10 harness", "4 sub", false, true))
            .child(row("#11 hrn W0-W4", "push", false, true))
            .child(row("#8 timbre", "anim", false, true))
            .child(section("Готово", 4))
            .child(row("#28 previews", "2h", false, false))
            .child(row("#30 blend fix", "3h", false, false))
            .child(row("#9 vault", "1d", false, false))
            .child(row("#7 arqau", "1d", false, false))
    }

    fn card(index: usize) -> Div {
        let (tool, title) = CARD_KINDS[index % CARD_KINDS.len()];
        let progress = ((index * 37) % 100) as f32 / 100.0;
        div()
            .h(px(CARD_HEIGHT))
            .w_full()
            .rounded(px(12.))
            .bg(white(0.03))
            .border_1()
            .border_color(white(0.065))
            .px(px(16.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(ink(W5))
                            .child(format!("{index:03}")),
                    )
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(ink(W3))
                            .child(tool),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.))
                            .text_color(ink(W1))
                            .child(title),
                    )
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(ink(W4))
                            .child(format!("{}.{}s", index % 9, (index * 7) % 10)),
                    ),
            )
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .text_color(ink(W2))
                    .child(DIFF_ADD[index % DIFF_ADD.len()]),
            )
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .text_color(ink(W4))
                    .child(DIFF_DEL[index % DIFF_DEL.len()]),
            )
            .child(
                div()
                    .mt(px(4.))
                    .h(px(2.))
                    .w_full()
                    .rounded(px(1.))
                    .bg(white(0.07))
                    .child(div().h_full().w(px(300. * progress)).bg(ink(W2))),
            )
    }

    fn feed(&self, viewport: gpui::Size<Pixels>) -> impl IntoElement {
        let height = f32::from(viewport.height) - TITLEBAR_HEIGHT;
        let first = (self.offset / ROW).floor() as usize;
        let visible = (height / ROW).ceil() as usize + 1;
        let cards = (first..first + visible)
            .filter(|i| *i < CARD_COUNT)
            .map(|i| {
                div()
                    .absolute()
                    .top(px(i as f32 * ROW - self.offset + 12.))
                    .left_0()
                    .right_0()
                    .child(Self::card(i))
            });
        let stream_end = self.stream_chars.max(1);
        div()
            .flex_1()
            .h_full()
            .relative()
            .overflow_hidden()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(COLUMN_WIDTH))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        // Live "thinking" line: new text every frame, so shaping never caches.
                        div()
                            .h(px(44.))
                            .flex_shrink_0()
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .border_b_1()
                            .border_color(white(0.06))
                            .child(div().size(px(6.)).rounded_full().bg(ink(W2)))
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(px(11.5))
                                    .text_color(ink(W3))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(
                                        STREAM[stream_end.saturating_sub(90)..stream_end]
                                            .to_string(),
                                    )),
                            ),
                    )
                    .child(div().flex_1().relative().overflow_hidden().children(cards)),
            )
    }

    fn keycap(label: &'static str) -> Div {
        div()
            .px(px(6.))
            .py(px(2.))
            .rounded(px(4.))
            .border_1()
            .border_color(white(0.12))
            .font_family(MONO)
            .text_size(px(10.5))
            .text_color(ink(W2))
            .child(label)
    }

    fn approval(&self, left: f32, bottom: f32) -> impl IntoElement {
        let button = |label: &'static str, key: &'static str, primary: bool| {
            div()
                .h(px(30.))
                .px(px(12.))
                .rounded(px(9.))
                .flex()
                .items_center()
                .gap(px(8.))
                .when(primary, |d| d.bg(ink(W1)).text_color(ink(0.08)))
                .when(!primary, |d| {
                    d.bg(white(0.055))
                        .border_1()
                        .border_color(white(0.08))
                        .text_color(ink(W2))
                })
                .text_size(px(12.5))
                .child(label)
                .child(Self::keycap(key))
        };
        self.glass()
            .absolute()
            .left(px(left))
            .bottom(px(bottom))
            .w(px(660.))
            .h(px(170.))
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(ink(W4))
                    .child("#12 просит выполнить")
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .child("exec · разблокирует 3"),
                    ),
            )
            .child(
                div()
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .bg(hsla(0., 0., 0., 0.28))
                    .border_1()
                    .border_color(white(0.06))
                    .font_family(MONO)
                    .text_size(px(12.5))
                    .text_color(ink(W1))
                    .child("$ cargo test -p hrn-engine-mux --lib -- pty_ws"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(button("Разрешить", "Y", true))
                    .child(button("Всегда", "A", false))
                    .child(button("Отклонить", "N", false)),
            )
    }

    fn composer(&self, left: f32, bottom: f32) -> impl IntoElement {
        self.glass()
            .absolute()
            .left(px(left))
            .bottom(px(bottom))
            .w(px(660.))
            .h(px(56.))
            .px(px(18.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(ink(W4))
                    .child("Сообщение для #12"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .font_family(MONO)
                    .text_size(px(11.))
                    .text_color(ink(W5))
                    .child("⏎ #12")
                    .child("Ctrl ⏎ #10"),
            )
    }

    fn palette(&self, left: f32, top: f32) -> impl IntoElement {
        let item = |name: &'static str, hint: &'static str, active: bool| {
            div()
                .h(px(34.))
                .px(px(12.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .when(active, |d| d.bg(white(0.07)))
                .text_size(px(13.))
                .text_color(if active { ink(W1) } else { ink(W3) })
                .child(name)
                .child(
                    div()
                        .font_family(MONO)
                        .text_size(px(10.5))
                        .text_color(ink(W5))
                        .child(hint),
                )
        };
        self.glass()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(560.))
            .h(px(380.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .h(px(42.))
                    .px(px(12.))
                    .mb(px(6.))
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(white(0.07))
                    .text_size(px(15.))
                    .text_color(ink(W2))
                    .child("switch transport"),
            )
            .child(item("Переключить #12 на structured", "gen 3 → 4", true))
            .child(item("Открыть терминал #12", "Ctrl `", false))
            .child(item("Разрешить все exec в #12", "A", false))
            .child(item("Перейти к #10 harness", "g h", false))
            .child(item("Показать diff по шагу", "d", false))
            .child(item("Сжать контекст #12", "71%", false))
            .child(item("Остановить subagent #12.3", "Ctrl C", false))
            .child(item("Копировать turn как markdown", "y", false))
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(cx);
        window.request_animation_frame();

        let viewport = window.viewport_size();
        let main_width = f32::from(viewport.width) - RAIL_WIDTH;
        let column_left = RAIL_WIDTH + (main_width - 660.) / 2.;
        let palette_left = (f32::from(viewport.width) - 560.) / 2.;

        div()
            .id("spike")
            .key_context("Spike")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &TogglePalette, _, cx| {
                this.palette = !this.palette;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ClosePalette, _, cx| {
                this.palette = false;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TogglePause, _, cx| {
                this.paused = !this.paused;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleBlur, _, cx| {
                this.blur = !this.blur;
                cx.notify();
            }))
            .on_action(|_: &Quit, _, cx| cx.quit())
            .size_full()
            .relative()
            .font_family(SANS)
            // Smoked base over DWM Acrylic: keeps colorful wallpapers near monochrome.
            .bg(hsla(0., 0., 0.035, 0.74))
            .text_color(ink(W1))
            .flex()
            .flex_col()
            .child(self.titlebar(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .overflow_hidden()
                    .child(self.rail())
                    .child(self.feed(viewport)),
            )
            .child(self.approval(column_left, 24. + 56. + 12.))
            .child(self.composer(column_left, 24.))
            .when(self.palette, |root| {
                root.child(self.palette(palette_left, TITLEBAR_HEIGHT + 56.))
            })
    }
}

const CARD_KINDS: &[(&str, &str)] = &[
    ("exec", "cargo test -p hrn-engine-mux"),
    ("edit", "crates/engine/mux/src/manager.rs"),
    ("read", "crates/edge/ipc/src/mux_server.rs"),
    ("think", "Resync frame is indistinguishable from output"),
    ("diff", "directx_renderer.rs +731 -0"),
    ("exec", "hrn tool check --command cargo clippy"),
    ("find", "attachment.initial_state"),
    ("edit", "src/platform/windows/shaders.hlsl"),
];

const DIFF_ADD: &[&str] = &[
    "+ PrimitiveBatch::BackdropBlurs(blurs) => self.draw_backdrop_blurs(blurs),",
    "+ desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;",
    "+ let attachment = mux.attach_pane_pty(pane_id.clone()).await?;",
    "+ PtyWsControl::Resize { cols, rows } => mux.pane_resize(id, cols, rows),",
    "+ set_system_backdrop(hwnd, DWMSBT_TRANSIENTWINDOW, dark);",
];

const DIFF_DEL: &[&str] = &[
    "- desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ONE;",
    "- set_window_composition_attribute(hwnd, Some((0, 0, 0, 0)), 4);",
    "- let chat_history = tab.chat_history.clone();",
    "- AddressU: D3D11_TEXTURE_ADDRESS_WRAP,",
];

const STREAM: &str = "considering the pty websocket resync path: the daemon sends a fresh vt100 snapshot after a lagged broadcast receiver, but the client cannot tell it apart from regular output, so the terminal element has to reset before replaying; a text frame marker before the snapshot fixes that without breaking the mobile pwa, which ignores unknown text frames; next, scrollback on attach and a byte sequence for reconnects. ";

fn main() {
    let config = Config::from_args();
    gpui::set_gpu_timing_enabled(true);

    Application::new().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("ctrl-k", TogglePalette, None),
            KeyBinding::new("escape", ClosePalette, None),
            KeyBinding::new("space", TogglePause, None),
            KeyBinding::new("b", ToggleBlur, None),
            KeyBinding::new("ctrl-q", Quit, None),
        ]);
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let config = config.clone();
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(980.), px(640.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("obsidian_glass_spike".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    window_background: WindowBackgroundAppearance::AcrylicBackdrop,
                    app_id: Some("hrn.desk.spike".into()),
                    ..Default::default()
                },
                |_, cx| cx.new(|cx| Spike::new(config, cx)),
            )
            .unwrap();
        window
            .update(cx, |spike, window, cx| {
                window.focus(&spike.focus);
                cx.notify();
            })
            .unwrap();
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.activate(true);
    });
}
