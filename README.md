# shotty

A lightweight screenshot tool built with Rust and egui.It capture full screen shot.

## Features

- **Full Screen** — Capture all monitors stitched into one image
- **Region** — Drag to select a custom area on the primary monitor
- Auto-copies screenshots to clipboard
- Save dialog with timestamped filenames

## Usage:

| Action              | Shortcut     |
|---------------------|--------------|
| Full screen capture | `PrtSc`      |
| Region capture      | `Ctrl+PrtSc` |

Click **Capture** for a full-screen screenshot or **Select** to choose a region. When saving is cancelled, the screenshot is still copied to your clipboard.

## Build

```sh
cargo build --release
```

## Dependencies

- [egui](https://github.com/emilk/egui) — immediate-mode GUI
- [xcap](https://github.com/nashaofu/xcap) — screen capture
- [arboard](https://github.com/1Password/arboard) — clipboard access
- [rfd](https://github.com/PolyMeilex/rfd) — native file dialogs

## License

MIT
