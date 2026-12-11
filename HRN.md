# gpui-hrn

Local fork of gpui 0.2.2 for hrn-desk and timbre-client. See NOTICE for the change list.

## Run

    cargo run --release --example obsidian_glass_spike
    cargo run --release --example obsidian_glass_spike -- --benchmark-frames 240

Keys: Ctrl+K palette, Space pause scroll, B blur on/off, Esc close palette, Ctrl+Q quit.
Flags: --benchmark-frames N, --warmup-frames N (120), --speed PX_PER_S (2000), --no-blur, --no-palette.

Other examples: system_backdrop (keys 1-4 switch Acrylic / Mica / Mica Alt / Blurred),
backdrop_blur (8 / 24 / 64 px panels over color stripes).

fxc.exe is looked up via GPUI_FXC_PATH, PATH, then Windows Kits 10.0.26100.0.

## Measured 2026-12-11

Win11 26300, RTX 5080, 180 Hz, 1440x900 window at scale 1.0, 500 cards at 2000 px/s,
3 glass regions (palette 560x380, approval 660x170, composer 660x56), radius 28 px.

| run | fps | frame p50 / p95 / p99 / max ms | GPU frame p99 ms | GPU blur p99 ms (3 regions) |
|---|---|---|---|---|
| 2400 frames, blur on | 180.0 | 5.56 / 6.34 / 6.83 / 8.09 | 0.097 | 0.056 |
| 2400 frames, blur off | 180.0 | 5.54 / 6.26 / 6.73 / 8.14 | 0.046 | - |

Private memory flat at ~112 MB over 13 s with blur (~97 MB without), exit code 0.
