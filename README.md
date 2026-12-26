# mote

Small Rust browser project. Still in early development (building phase).

## Current status

- Renders HTML/CSS using Blitz (no JavaScript engine, Blitz-backed).
- Headless benchmark probe: `mote-bench` (renders to PNG).
- Desktop app: `mote-app` (window + render + basic navigation + scroll).

### Keys (`mote-app`)

- `BrowserBack` / `BrowserForward`: back / forward
- `F5` / Refresh: reload
- `Home`: home
- `Esc`: quit
- `Wheel` / `ArrowUp` / `ArrowDown` / `PageUp` / `PageDown`: scroll

## Roadmap

- [x] M0: probe done
- [x] M1: window + render + basic nav done
- [x] M1: scroll viewport
- [ ] Next: URL bar, links, tabs

## Build

```sh
cargo build --release -p mote-bench -p mote-app
```

## Run

```sh
cargo run --release -p mote-bench -- render https://example.com -o page.png
cargo run --release -p mote-app -- https://example.com
```

## License

MIT OR Apache-2.0
