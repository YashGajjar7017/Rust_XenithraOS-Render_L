mod font_atlas;
mod ipc;
mod renderer;

use std::sync::Arc;
use std::time::Instant;

use serde_json::json;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::font_atlas::GlyphAtlas;
use crate::ipc::{AiStatus, DirEntry, IpcBridgeClient, ProcEntry};
use crate::renderer::{PrismGpuRenderer, QuadInstance};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppKind {
    Finder,
    Terminal,
    Monitor,
    SettingsIsland,
    EditorIsland,
}

#[allow(dead_code)]
struct NativeWindow {
    id: u32,
    kind: AppKind,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scale_anim: f32,
    minimized: bool,
}

struct PrismShellApp {
    window: Option<Arc<Window>>,
    renderer: Option<PrismGpuRenderer>,
    _atlas: GlyphAtlas,
    ipc: Arc<IpcBridgeClient>,
    start_time: Instant,
    windows: Vec<NativeWindow>,
    theme_light: bool,
    cursor_x: f32,
    cursor_y: f32,
    dragging_win: Option<(u32, f32, f32)>,
    finder_entries: Vec<DirEntry>,
    procs: Vec<ProcEntry>,
    ai_status: Option<AiStatus>,
}

impl PrismShellApp {
    fn new() -> Self {
        let ipc = Arc::new(IpcBridgeClient::new("/tmp/xenithra-ui.sock"));
        let _ = ipc.try_connect();
        Self {
            window: None,
            renderer: None,
            _atlas: GlyphAtlas::new(15.0),
            ipc,
            start_time: Instant::now(),
            windows: vec![
                NativeWindow {
                    id: 1,
                    kind: AppKind::Finder,
                    x: 110.0,
                    y: 72.0,
                    w: 620.0,
                    h: 410.0,
                    scale_anim: 0.85,
                    minimized: false,
                },
                NativeWindow {
                    id: 2,
                    kind: AppKind::Monitor,
                    x: 490.0,
                    y: 130.0,
                    w: 500.0,
                    h: 360.0,
                    scale_anim: 0.85,
                    minimized: false,
                },
            ],
            theme_light: false,
            cursor_x: 640.0,
            cursor_y: 400.0,
            dragging_win: None,
            finder_entries: Vec::new(),
            procs: Vec::new(),
            ai_status: None,
        }
    }

    fn sync_kernel_state(&mut self) {
        if let Ok(v) = self.ipc.call("vfsd.list_dir", json!({ "path": "/" })) {
            if let Ok(entries) = serde_json::from_value::<Vec<DirEntry>>(v) {
                self.finder_entries = entries;
            }
        }
        if let Ok(v) = self.ipc.call("procd.list", json!({})) {
            if let Ok(list) = serde_json::from_value::<Vec<ProcEntry>>(v) {
                self.procs = list;
            }
        }
        if let Ok(v) = self.ipc.call("ai_policyd.status", json!({})) {
            if let Ok(st) = serde_json::from_value::<AiStatus>(v) {
                self.ai_status = Some(st);
            }
        }
    }

    fn launch_webview_island(&self, island: &str) {
        // Launches the frameless TypeScript WebView island (`web-islands/`) connected to `ipc_bridge`.
        let url = format!("http://localhost:5174/?island={}", island);
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }

    fn build_scene_quads(&mut self, sw: f32, sh: f32) -> Vec<QuadInstance> {
        let mut q = Vec::with_capacity(64);

        // 1. Aurora Borealis GPU Wallpaper
        q.push(QuadInstance {
            rect: [0.0, 0.0, sw, sh],
            color: [0.0, 0.0, 0.0, 1.0],
            rim_color: [0.0, 0.0, 0.0, 0.0],
            params: [0.0, 0.0, 0.0, 2.0],
        });

        // 2. Top Menu Bar (28px)
        let bar_col = if self.theme_light {
            [0.94, 0.96, 0.99, 0.78]
        } else {
            [0.04, 0.06, 0.10, 0.78]
        };
        q.push(QuadInstance {
            rect: [0.0, 0.0, sw, 28.0],
            color: bar_col,
            rim_color: [1.0, 1.0, 1.0, 0.25],
            params: [0.0, 0.0, 1.0, 0.0],
        });

        // 3. Left Floating Glass Dock
        let dock_h = 310.0;
        let dock_y = (sh - dock_h) * 0.5;
        q.push(QuadInstance {
            rect: [12.0, dock_y, 56.0, dock_h],
            color: [0.0, 0.0, 0.0, 0.45],
            rim_color: [0.0, 0.0, 0.0, 0.0],
            params: [18.0, 18.0, 0.0, 1.0],
        });
        q.push(QuadInstance {
            rect: [12.0, dock_y, 56.0, dock_h],
            color: bar_col,
            rim_color: [0.55, 0.92, 0.85, 0.45],
            params: [18.0, 0.0, 1.0, 0.0],
        });

        // Dock Icons
        let dock_colors = [
            [0.24, 0.65, 0.98, 0.95], // Finder
            [0.12, 0.16, 0.22, 0.95], // Terminal
            [0.16, 0.84, 0.72, 0.95], // AI Monitor
            [0.58, 0.42, 0.98, 0.95], // Settings Island
            [0.36, 0.78, 0.64, 0.95], // Editor Island
        ];
        for (i, c) in dock_colors.iter().enumerate() {
            q.push(QuadInstance {
                rect: [21.0, dock_y + 14.0 + (i as f32) * 56.0, 38.0, 38.0],
                color: *c,
                rim_color: [1.0, 1.0, 1.0, 0.45],
                params: [10.0, 0.0, 0.0, 0.0],
            });
        }

        // 4. Windows (Shadow + Glass Body + Titlebar + Traffic Lights)
        let win_bg = if self.theme_light {
            [0.96, 0.97, 0.99, 0.82]
        } else {
            [0.08, 0.11, 0.17, 0.82]
        };
        let count = self.windows.len();
        for (idx, w) in self.windows.iter_mut().enumerate() {
            if w.minimized {
                continue;
            }
            w.scale_anim += (1.0 - w.scale_anim) * 0.22;
            let cx = w.x + w.w * 0.5;
            let cy = w.y + w.h * 0.5;
            let rw = w.w * w.scale_anim;
            let rh = w.h * w.scale_anim;
            let rx = cx - rw * 0.5;
            let ry = cy - rh * 0.5;
            let focused = idx + 1 == count;

            // Multi-stop ambient + contact shadow
            q.push(QuadInstance {
                rect: [rx, ry + 6.0, rw, rh],
                color: [0.0, 0.0, 0.0, if focused { 0.55 } else { 0.35 }],
                rim_color: [0.0, 0.0, 0.0, 0.0],
                params: [14.0, 26.0, 0.0, 1.0],
            });

            // Frosted Glass Window Body with 1px Specular Rim
            q.push(QuadInstance {
                rect: [rx, ry, rw, rh],
                color: win_bg,
                rim_color: if focused {
                    [0.45, 0.88, 1.0, 0.65]
                } else {
                    [1.0, 1.0, 1.0, 0.25]
                },
                params: [14.0, 0.0, 1.0, 0.0],
            });

            // Titlebar Strip
            q.push(QuadInstance {
                rect: [rx + 1.0, ry + 1.0, rw - 2.0, 34.0],
                color: [1.0, 1.0, 1.0, 0.06],
                rim_color: [1.0, 1.0, 1.0, 0.12],
                params: [13.0, 0.0, 0.0, 0.0],
            });

            // Traffic Light Orbs
            let orbs = [
                [0.95, 0.32, 0.32, 1.0],
                [0.96, 0.72, 0.22, 1.0],
                [0.24, 0.82, 0.46, 1.0],
            ];
            for (oi, oc) in orbs.iter().enumerate() {
                q.push(QuadInstance {
                    rect: [rx + 14.0 + (oi as f32) * 20.0, ry + 11.0, 12.0, 12.0],
                    color: *oc,
                    rim_color: [1.0, 1.0, 1.0, 0.4],
                    params: [6.0, 0.0, 0.0, 0.0],
                });
            }
        }
        q
    }
}

impl ApplicationHandler for PrismShellApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("XenithraOS Native wgpu Compositor")
                .with_inner_size(LogicalSize::new(1280, 800));
            let win = Arc::new(event_loop.create_window(attrs).unwrap());
            let renderer = PrismGpuRenderer::new(win.clone());
            self.window = Some(win);
            self.renderer = Some(renderer);
            self.sync_kernel_state();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(sz.width, sz.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_x = position.x as f32;
                self.cursor_y = position.y as f32;
                if let Some((wid, ox, oy)) = self.dragging_win {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == wid) {
                        w.x = self.cursor_x - ox;
                        w.y = (self.cursor_y - oy).max(28.0);
                    }
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if state == ElementState::Pressed {
                    let sh = self.renderer.as_ref().map(|r| r.config.height as f32).unwrap_or(800.0);
                    let dock_y = (sh - 310.0) * 0.5;
                    // Dock hit-test
                    if self.cursor_x >= 12.0 && self.cursor_x <= 68.0 && self.cursor_y >= dock_y && self.cursor_y <= dock_y + 310.0 {
                        let idx = ((self.cursor_y - dock_y - 14.0) / 56.0) as usize;
                        match idx {
                            0 => {
                                let _ = self.ipc.call("procd.spawn", json!({ "name": "finder" }));
                                self.windows.push(NativeWindow {
                                    id: (self.windows.len() as u32) + 10,
                                    kind: AppKind::Finder,
                                    x: 140.0,
                                    y: 90.0,
                                    w: 620.0,
                                    h: 400.0,
                                    scale_anim: 0.8,
                                    minimized: false,
                                });
                            }
                            1 => {
                                let _ = self.ipc.call("termd.exec", json!({ "cmd": "uname" }));
                                self.windows.push(NativeWindow {
                                    id: (self.windows.len() as u32) + 10,
                                    kind: AppKind::Terminal,
                                    x: 200.0,
                                    y: 120.0,
                                    w: 580.0,
                                    h: 360.0,
                                    scale_anim: 0.8,
                                    minimized: false,
                                });
                            }
                            2 => {
                                self.sync_kernel_state();
                            }
                            3 => self.launch_webview_island("settings"),
                            4 => self.launch_webview_island("editor"),
                            _ => {}
                        }
                    } else if let Some(pos) = self.windows.iter().rposition(|w| {
                        !w.minimized && self.cursor_x >= w.x && self.cursor_x <= w.x + w.w && self.cursor_y >= w.y && self.cursor_y <= w.y + 36.0
                    }) {
                        let w = self.windows.remove(pos);
                        let wid = w.id;
                        let ox = self.cursor_x - w.x;
                        let oy = self.cursor_y - w.y;
                        self.windows.push(w);
                        self.dragging_win = Some((wid, ox, oy));
                    }
                } else {
                    self.dragging_win = None;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Key::Named(NamedKey::F2) = event.logical_key {
                        self.theme_light = !self.theme_light;
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let (sw, sh) = self
                    .renderer
                    .as_ref()
                    .map(|r| (r.config.width as f32, r.config.height as f32))
                    .unwrap_or((1280.0, 800.0));
                let quads = self.build_scene_quads(sw, sh);
                let elapsed = self.start_time.elapsed().as_secs_f32();
                if let Some(r) = &self.renderer {
                    r.render_quads(elapsed, self.theme_light, &quads);
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().unwrap();
    let mut app = PrismShellApp::new();
    let _ = event_loop.run_app(&mut app);
}
