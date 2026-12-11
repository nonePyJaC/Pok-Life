# PokéLife agent notes

## Build and verify (Windows, PowerShell)

The project path contains Chinese characters, so keep the target dir in TEMP:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'pokelife-build'
cargo test --locked          # unit, regression and native window tests (run on a private desktop)
cargo build --release --locked
& (Join-Path $env:CARGO_TARGET_DIR 'debug/pokelife-probe.exe') --ui-preview $env:TEMP\pl-preview
```

`--ui-preview DIR` renders every panel page in every theme to BMP from a demo save; use it to check UI changes visually.
clippy is not installed on the local toolchain.

## Layout

- `src/game.rs` rules, `src/storage.rs` save files, `src/session.rs` loaded state, `src/content.rs` + `data/content.json` content.
- `src/clock.rs` local-time display and day grouping (`Content::utc_offset`; tests keep 0 = UTC).
- `src/theme.rs` + `data/themes.json` region themes; user themes in `<data>/themes/*.json` (see `docs/主题.md`).
- `src/native.rs` app loop, input, commands, `update_panel` builds a `views::View` snapshot.
- `src/native/views.rs` page layout/drawing and owner-drawn buttons, `paint.rs` GDI primitives, `icons.rs` 10×10 pixel icons.

## Conventions

- Files use LF line endings and UTF-8. Python on Windows writes CRLF in text mode: open with `newline=''` or write bytes.
- No new runtime dependencies or UI frameworks; UI is pure GDI drawn in 96-DPI logical pixels.
- All panel coordinates must stay inside 600 × 484 (`page_buttons_fit_inside_the_window` test).
