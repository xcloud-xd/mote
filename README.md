# mote

Small Rust browser project. Still in early development.

## Current status

- Renders HTML/CSS to PNG using Blitz (no JavaScript engine).
- Headless benchmark probe: `mote-bench`.
- Windows, Linux, macOS targets planned.

## Build

```sh
cargo build --release -p mote-bench
```

## Run

```sh
cargo run --release -p mote-bench -- render https://example.com -o page.png
```

## License

MIT OR Apache-2.0
