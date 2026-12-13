# gpui-hrn

A fork of [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) 0.2.2, the GPU-accelerated UI framework from Zed Industries, with patches for Windows 11. It is the UI layer of [hrn-desk](https://github.com/hrn-rs/hrn-desk). The crate keeps the name `gpui`, so code written against upstream GPUI 0.2.2 builds unchanged.

Upstream base: `crates/gpui` at zed-industries/zed commit `69e2130295c2649963eb639fc70b4f2ee8ea1624` (the published `gpui` 0.2.2 crate). macOS and Linux code is upstream apart from small API plumbing; the patches target the Windows DirectX backend.

## Changes over upstream 0.2.2

- **System backdrops.** `WindowBackgroundAppearance::{MicaBackdrop, MicaAltBackdrop, AcrylicBackdrop}` set `DWMWA_SYSTEMBACKDROP_TYPE` on Windows 11 22621+ and follow the system dark mode. Older builds and other platforms fall back to `Blurred`.
- **Remote desktop.** DWM swaps every backdrop material for an opaque fill in an RDP session. Backdrop windows switch to plain glass there and back on `WM_ACTIVATE` when the session moves between console and RDP. `Window::backdrop_blurs()` tells the app whether what is behind the window is actually blurred, so it can paint itself opaque when it is not.
- **Premultiplied alpha.** `DestBlendAlpha` is `INV_SRC_ALPHA` instead of `ONE`, so stacked translucent layers no longer saturate to opaque in the composition swap chain.
- **Backdrop blur.** A `BackdropBlur` scene primitive (dual Kawase, 1-4 levels by radius) with style API `backdrop_blur`, `backdrop_saturation`, `backdrop_tint`, `backdrop_noise`, `backdrop_highlight`. DirectX only; Metal and Blade skip it. Opt-in GPU timings via `set_gpu_timing_enabled` / `take_gpu_timings`.
- **Frameless windows.** Caption drag works when focus handlers call `prevent_default`, `WM_NCHITTEST` uses the live cursor and resize edges win over app drag areas, and foreground tasks keep running inside the move/size loop.
- **Smooth wheel scroll.** `ListState::smooth_wheel` eases wheel notches at the display refresh rate (touchpad deltas pass through), and a bottom-pinned list scrolls up from the end again.
- **Inactive windows.** `WindowOptions { focus: false, .. }` opens the window with `SW_SHOWNOACTIVATE` instead of taking the foreground.
- **Frame dump.** With `GPUI_FRAME_DUMP=<dir>`, creating `<dir>/request` writes the next drawn frame to `<dir>/frame.bmp`, read back from the swap chain, which works while the session is locked or disconnected.
- **App-chosen frame theme.** `Window::set_frame_dark(Some(bool))` draws the title bar and the DWM backdrop material dark or light regardless of the Windows app theme (`DWMWA_USE_IMMERSIVE_DARK_MODE`), so an app with its own Light or Dark setting gets a matching Acrylic. `None` follows the system again; `Window::appearance()` keeps reporting the system theme.
- **Chords on non-Latin layouts.** For ctrl, alt and win chords on Windows, a key the active layout maps outside ASCII resolves to the US key at the same virtual-key position, so ``ctrl-` `` and `ctrl-,` match on Russian and similar layouts (which report `ё` and `б` there). Plain keys and Latin layouts are unchanged; typed text still comes from `WM_CHAR`.
- **Text truncation.** Truncated nowrap text is re-measured when its width changes, and each measurement truncates a fresh copy of the runs (fixes a "not a char boundary" panic on Cyrillic text).

Every modified upstream file starts with a `Modified for gpui-hrn (see NOTICE).` line.

## Usage

Depend on it as a git dependency pinned to a tag or revision:

```toml
[dependencies]
gpui = { git = "https://github.com/hrn-rs/gpui-hrn", tag = "v0.2.2-hrn.3" }
# or: rev = "<commit sha>"
```

To patch a dependency tree that already uses `gpui` 0.2.2 from crates.io:

```toml
[patch.crates-io]
gpui = { git = "https://github.com/hrn-rs/gpui-hrn", tag = "v0.2.2-hrn.3" }
```

Building on Windows needs `fxc.exe` from the Windows 10/11 SDK. It is looked up via `GPUI_FXC_PATH`, then `PATH`, then Windows Kits 10.0.26100.0.

## Examples

```sh
cargo run --release --example system_backdrop        # keys 1-4: Acrylic / Mica / Mica Alt / Blurred
cargo run --release --example backdrop_blur          # 8 / 24 / 64 px glass panels
cargo run --release --example obsidian_glass_spike   # frameless glass UI benchmark
cargo run --release --example obsidian_glass_spike -- --benchmark-frames 240
```

`obsidian_glass_spike` keys: Ctrl+K palette, Space pauses scrolling, B toggles blur, Esc closes the palette, Ctrl+Q quits. Flags: `--benchmark-frames N`, `--warmup-frames N` (120), `--speed PX_PER_S` (2000), `--no-blur`, `--no-palette`.

Measured on Windows 11 26300, RTX 5080 at 180 Hz, 1440x900 at scale 1.0, 500 cards scrolling at 2000 px/s, three glass regions with 28 px radius:

| run (2400 frames) | fps | frame p50 / p95 / p99 / max ms | GPU frame p99 ms | GPU blur p99 ms |
|---|---|---|---|---|
| blur on | 180.0 | 5.56 / 6.34 / 6.83 / 8.09 | 0.097 | 0.056 |
| blur off | 180.0 | 5.54 / 6.26 / 6.73 / 8.14 | 0.046 | - |

## Tests

```sh
cargo test --lib --tests --features test-support
```

`platform::windows::keyboard::tests::test_keyboard_mapper` depends on the active keyboard layout and fails on non-US layouts; that is upstream behaviour.

## License

Apache License 2.0, see [LICENSE-APACHE](LICENSE-APACHE) and [NOTICE](NOTICE). GPUI is Copyright Zed Industries, Inc.; this fork is a derivative work and is not affiliated with or endorsed by Zed Industries.

## Upstream GPUI overview

The rest of this file is the upstream GPUI README.

### The Big Picture

GPUI offers three different [registers](<https://en.wikipedia.org/wiki/Register_(sociolinguistics)>) depending on your needs:

- State management and communication with `Entity`'s. Whenever you need to store application state that communicates between different parts of your application, you'll want to use GPUI's entities. Entities are owned by GPUI and are only accessible through an owned smart pointer similar to an `Rc`. See the `app::context` module for more information.

- High level, declarative UI with views. All UI in GPUI starts with a view. A view is simply an `Entity` that can be rendered, by implementing the `Render` trait. At the start of each frame, GPUI will call this render method on the root view of a given window. Views build a tree of `elements`, lay them out and style them with a tailwind-style API, and then give them to GPUI to turn into pixels. See the `div` element for an all purpose swiss-army knife of rendering.

- Low level, imperative UI with Elements. Elements are the building blocks of UI in GPUI, and they provide a nice wrapper around an imperative API that provides as much flexibility and control as you need. Elements have total control over how they and their child elements are rendered and can be used for making efficient views into large lists, implement custom layouting for a code editor, and anything else you can think of. See the `element` module for more information.

Each of these registers has one or more corresponding contexts that can be accessed from all GPUI services. This context is your main interface to GPUI, and is used extensively throughout the framework.

### Other Resources

In addition to the systems above, GPUI provides a range of smaller services that are useful for building complex applications:

- Actions are user-defined structs that are used for converting keystrokes into logical operations in your UI. Use this for implementing keyboard shortcuts, such as cmd-q. See the `action` module for more information.

- Platform services, such as `quit the app` or `open a URL` are available as methods on the `app::App`.

- An async executor that is integrated with the platform's event loop. See the `executor` module for more information.,

- The `[gpui::test]` macro provides a convenient way to write tests for your GPUI applications. Tests also have their own kind of context, a `TestAppContext` which provides ways of simulating common platform input. See `app::test_context` and `test` modules for more details.

Currently, the best way to learn about these APIs is to read the Zed source code, ask us about it at a fireside hack, or drop a question in the [Zed Discord](https://zed.dev/community-links). We're working on improving the documentation, creating more examples, and will be publishing more guides to GPUI on our [blog](https://zed.dev/blog).
