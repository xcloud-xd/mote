# mote

Small Rust browser project. Still in early development.

## Current status

- Renders HTML/CSS to PNG using Blitz (no JavaScript engine).
- Headless benchmark probe: `mote-bench`.
- Desktop app window: `mote-app` (M1 start, renders a URL).
- Windows, Linux, macOS CI builds enabled.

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
