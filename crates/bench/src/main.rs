//! Headless probe: render one URL to PNG and print timings + memory as JSON.

use mote_engine::{RenderOptions, encode_png, parse_url, render, write_file};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Default)]
struct Mem {
    working_set: u64,
    peak_working_set: u64,
    private_bytes: u64,
    peak_private_bytes: u64,
}

#[cfg(windows)]
fn memory() -> Mem {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) == 0 {
            return Mem::default();
        }
        Mem {
            working_set: pmc.WorkingSetSize as u64,
            peak_working_set: pmc.PeakWorkingSetSize as u64,
            private_bytes: pmc.PagefileUsage as u64,
            peak_private_bytes: pmc.PeakPagefileUsage as u64,
        }
    }
}

#[cfg(target_os = "linux")]
fn memory() -> Mem {
    // Linux: RSS from /proc; no private-byte or peak numbers.
    let rss = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages * 4096)
        .unwrap_or(0);
    Mem {
        working_set: rss,
        peak_working_set: rss,
        ..Default::default()
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn memory() -> Mem {
    Mem::default()
}

fn usage() -> ! {
    eprintln!(
        "usage:\n  mote-bench render <url> [-o out.png] [--width N] [--height N] [--scale S] [--max-height N] [--scroll-y N]\n  mote-bench fetch <url>"
    );
    std::process::exit(2);
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("fetch") {
        if args.len() < 2 {
            usage();
        }
        let url = parse_url(&args[1]).unwrap_or_else(|e| {
            eprintln!("error: {e}");
            std::process::exit(1);
        });
        match mote_engine::fetch_html(&url).await {
            Ok((html, final_url)) => {
                let preview: String = html.chars().take(300).collect();
                println!(
                    "final_url: {final_url}\nbytes: {}\npreview: {:?}",
                    html.len(),
                    preview
                );
            }
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.first().map(String::as_str) != Some("render") || args.len() < 2 {
        usage();
    }
    let mut url_arg = None;
    let mut out: Option<PathBuf> = None;
    let mut opts = RenderOptions::default();

    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = |i: &mut usize| -> String {
            *i += 1;
            args.get(*i).cloned().unwrap_or_else(|| usage())
        };
        match flag {
            "-o" => out = Some(PathBuf::from(next(&mut i))),
            "--width" => opts.width = next(&mut i).parse().unwrap_or_else(|_| usage()),
            "--height" => opts.height = next(&mut i).parse().unwrap_or_else(|_| usage()),
            "--scale" => opts.scale = next(&mut i).parse().unwrap_or_else(|_| usage()),
            "--max-height" => opts.max_height = next(&mut i).parse().unwrap_or_else(|_| usage()),
            "--scroll-y" => opts.scroll_y = next(&mut i).parse().unwrap_or_else(|_| usage()),
            _ if url_arg.is_none() && !flag.starts_with('-') => url_arg = Some(args[i].clone()),
            _ => usage(),
        }
        i += 1;
    }
    let url_arg = url_arg.unwrap_or_else(|| usage());

    let url = parse_url(&url_arg).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(1);
    });
    let frame = match render(&url, &opts).await {
        Ok(frame) => frame,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };

    let mut encode_ms = 0.0;
    let mut png_bytes = 0usize;
    if let Some(path) = &out {
        let t = Instant::now();
        let png = encode_png(&frame.buffer, frame.width, frame.height).unwrap_or_else(|e| {
            eprintln!("error: {e}");
            std::process::exit(1);
        });
        write_file(path, &png).unwrap_or_else(|e| {
            eprintln!("error: {e}");
            std::process::exit(1);
        });
        encode_ms = t.elapsed().as_secs_f64() * 1000.0;
        png_bytes = png.len();
    }

    let mem = memory();
    let t = frame.timings;
    let output = out.as_ref().map(|p| p.display().to_string());
    println!(
        "{{\"url\":\"{}\",\"output\":{},\"width\":{},\"height\":{},\"content_height\":{:.1},\"scroll_y\":{:.1},\"asset_rounds\":{},\"png_bytes\":{},\"timings_ms\":{{\"fetch\":{:.1},\"parse\":{:.1},\"assets\":{:.1},\"layout\":{:.1},\"paint\":{:.1},\"encode\":{:.1},\"total\":{:.1}}},\"memory_bytes\":{{\"working_set\":{},\"peak_working_set\":{},\"private\":{},\"peak_private\":{}}}}}",
        json_escape(url.as_str()),
        output
            .map(|s| format!("\"{}\"", json_escape(&s)))
            .unwrap_or_else(|| "null".into()),
        frame.width,
        frame.height,
        t.content_height,
        opts.scroll_y,
        t.asset_rounds,
        png_bytes,
        t.fetch_ms,
        t.parse_ms,
        t.assets_ms,
        t.layout_ms,
        t.paint_ms,
        encode_ms,
        t.total_ms + encode_ms,
        mem.working_set,
        mem.peak_working_set,
        mem.private_bytes,
        mem.peak_private_bytes
    );
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
