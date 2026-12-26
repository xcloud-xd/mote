use std::num::NonZeroU32;
use std::sync::Arc;

use mote_engine::{RenderOptions, parse_url, render};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

struct App {
    window: Option<Arc<Window>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    pixels: Vec<u32>,
    size: (u32, u32),
    url: String,
}

impl App {
    fn new(url: String) -> Self {
        Self {
            window: None,
            surface: None,
            pixels: Vec::new(),
            size: (1200, 800),
            url,
        }
    }

    fn render_page(&mut self) {
        let Ok(url) = parse_url(&self.url) else {
            return;
        };
        let (w, h) = self.size;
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
        self.size = (frame.width, frame.height);
        self.pixels = frame
            .buffer
            .chunks_exact(4)
            .map(|px| ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32))
            .collect();
        if let Some(window) = &self.window {
            window.set_title(&format!("mote - {}", self.url));
        }
    }

    fn draw(&mut self) {
        let (Some(_window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let (w, h) = self.size;
        let (Some(w), Some(h)) = (NonZeroU32::new(w), NonZeroU32::new(h)) else {
            return;
        };
        if surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buf) = surface.buffer_mut() else {
            return;
        };
        let n = buf.len().min(self.pixels.len());
        buf[..n].copy_from_slice(&self.pixels[..n]);
        for px in buf[n..].iter_mut() {
            *px = 0x00FF_FFFF;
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
            .with_inner_size(LogicalSize::new(self.size.0, self.size.1));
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
                if size.width > 0 && size.height > 0 && self.surface.is_some() {
                    let (Some(w), Some(h)) =
                        (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                    else {
                        return;
                    };
                    if let Some(surface) = &mut self.surface {
                        let _ = surface.resize(w, h);
                    }
                    self.draw();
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
