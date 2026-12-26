use std::num::NonZeroU32;
use std::sync::Arc;

use mote_engine::{RenderOptions, parse_url, render};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

struct App {
    window: Option<Arc<Window>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    pixels: Vec<u32>,
    viewport: (u32, u32),
    content_size: (u32, u32),
    scroll_y: f64,
    history: Vec<String>,
    index: usize,
}

impl App {
    fn new(url: String) -> Self {
        Self {
            window: None,
            surface: None,
            pixels: Vec::new(),
            viewport: (1200, 800),
            content_size: (1200, 800),
            scroll_y: 0.0,
            history: vec![url],
            index: 0,
        }
    }

    fn current_url(&self) -> &str {
        &self.history[self.index]
    }

    fn navigate(&mut self, url: String) {
        self.history.truncate(self.index + 1);
        self.history.push(url);
        self.index = self.history.len() - 1;
        self.render_page();
        self.draw();
    }

    fn back(&mut self) {
        if self.index > 0 {
            self.index -= 1;
            self.render_page();
            self.draw();
        }
    }

    fn forward(&mut self) {
        if self.index + 1 < self.history.len() {
            self.index += 1;
            self.render_page();
            self.draw();
        }
    }

    fn reload(&mut self) {
        self.render_page();
        self.draw();
    }

    fn max_scroll(&self) -> f64 {
        let max = self.content_size.1.saturating_sub(self.viewport.1);
        max as f64
    }

    fn clamp_scroll(&mut self) {
        let max = self.max_scroll();
        if self.scroll_y < 0.0 {
            self.scroll_y = 0.0;
        } else if self.scroll_y > max {
            self.scroll_y = max;
        }
    }

    fn scroll_by(&mut self, delta: f64) {
        self.scroll_y += delta;
        self.clamp_scroll();
        self.draw();
    }

    fn render_page(&mut self) {
        let Ok(url) = parse_url(self.current_url()) else {
            return;
        };
        let (w, h) = self.viewport;
        let opts = RenderOptions {
            width: w,
            height: h,
            ..Default::default()
        };
        let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let Ok(frame) = rt.block_on(render(&url, &opts)) else {
            return;
        };
        self.content_size = (frame.width, frame.height);
        self.pixels = frame
            .buffer
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32))
            .collect();
        self.scroll_y = 0.0;
        self.clamp_scroll();
        if let Some(window) = &self.window {
            window.set_title(&format!("mote - {}", self.current_url()));
        }
    }

    fn draw(&mut self) {
        let (Some(_window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let (vw, vh) = self.viewport;
        let (Some(vw_nz), Some(vh_nz)) = (NonZeroU32::new(vw), NonZeroU32::new(vh)) else {
            return;
        };
        if surface.resize(vw_nz, vh_nz).is_err() {
            return;
        }
        let Ok(mut buf) = surface.buffer_mut() else {
            return;
        };
        let cw = self.content_size.0 as usize;
        let ch = self.content_size.1 as usize;
        let vw_us = vw as usize;
        let vh_us = vh as usize;
        let scroll = (self.scroll_y as usize).min(ch.saturating_sub(1));
        for row in 0..vh_us {
            let dst_start = row * vw_us;
            let dst_end = dst_start + vw_us;
            if dst_end > buf.len() {
                break;
            }
            let src_y = scroll + row;
            if src_y < ch && cw > 0 {
                let src_start = src_y * cw;
                let copy_w = vw_us.min(cw);
                let src_end = src_start + copy_w;
                if src_end <= self.pixels.len() {
                    buf[dst_start..dst_start + copy_w]
                        .copy_from_slice(&self.pixels[src_start..src_end]);
                    for px in buf[dst_start + copy_w..dst_end].iter_mut() {
                        *px = 0x00FF_FFFF;
                    }
                    continue;
                }
            }
            for px in buf[dst_start..dst_end].iter_mut() {
                *px = 0x00FF_FFFF;
            }
        }
        let _ = buf.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("mote")
            .with_inner_size(LogicalSize::new(self.viewport.0, self.viewport.1));
        let window = Arc::new(event_loop.create_window(attrs).expect("window"));
        let context = softbuffer::Context::new(window.clone()).expect("context");
        let surface = softbuffer::Surface::new(&context, window.clone()).expect("surface");
        self.window = Some(window);
        self.surface = Some(surface);
        self.render_page();
        self.draw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    let new = (size.width, size.height);
                    if new != self.viewport {
                        self.viewport = new;
                        self.render_page();
                        self.draw();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -(y as f64) * 40.0,
                    MouseScrollDelta::PixelDelta(pos) => -pos.y,
                };
                self.scroll_by(dy);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::BrowserBack) => self.back(),
                    Key::Named(NamedKey::BrowserForward) => self.forward(),
                    Key::Named(NamedKey::BrowserRefresh) | Key::Named(NamedKey::F5) => {
                        self.reload()
                    }
                    Key::Named(NamedKey::ArrowUp) => self.scroll_by(-40.0),
                    Key::Named(NamedKey::ArrowDown) => self.scroll_by(40.0),
                    Key::Named(NamedKey::PageUp) => {
                        let step = self.viewport.1 as f64;
                        self.scroll_by(-step);
                    }
                    Key::Named(NamedKey::PageDown) => {
                        let step = self.viewport.1 as f64;
                        self.scroll_by(step);
                    }
                    Key::Named(NamedKey::Home) => self.navigate("https://example.com".to_string()),
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "https://example.com".to_string());
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::new(url);
    event_loop.run_app(&mut app).expect("run");
}
