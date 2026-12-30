use std::sync::{Arc, RwLock};
use std::time::Instant;

use ai_modeld::{spawn_ai_service, AiModelConfig, ModelStatus};
use bytemuck::{Pod, Zeroable};
use svchostd::SvcHostManager;
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Uniforms {
    screen_size: [f32; 2],
    parallax: [f32; 2],
    time_sec: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct QuadInstance {
    rect: [f32; 4],
    color: [f32; 4],
    rim_color: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct UnitVert {
    pos: [f32; 2],
}

struct DesktopWindow {
    id: u32,
    title: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    minimized: bool,
    maximized: bool,
}

struct DwmApp {
    win: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    config: Option<wgpu::SurfaceConfiguration>,
    pipeline: Option<wgpu::RenderPipeline>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
    unit_vb: Option<wgpu::Buffer>,
    unit_ib: Option<wgpu::Buffer>,
    compute_pipeline: Option<wgpu::ComputePipeline>,
    compute_bg: Option<wgpu::BindGroup>,
    start_time: Instant,
    cursor: [f32; 2],
    windows: Vec<DesktopWindow>,
    start_open: bool,
    dragging: Option<(u32, f32, f32)>,
    _svcmgr: SvcHostManager,
    ai_status: Arc<RwLock<ModelStatus>>,
}

impl DwmApp {
    fn new() -> Self {
        let mut svcmgr = SvcHostManager::load_from_toml("services.toml")
            .unwrap_or_else(|_| SvcHostManager {
                services: Default::default(),
                order: Vec::new(),
            });
        svcmgr.start_group(None);

        let ai_cfg = AiModelConfig::load("ai_model.toml");
        let ai_status = spawn_ai_service(ai_cfg);

        Self {
            win: None,
            surface: None,
            device: None,
            queue: None,
            config: None,
            pipeline: None,
            uniform_buf: None,
            bind_group: None,
            unit_vb: None,
            unit_ib: None,
            compute_pipeline: None,
            compute_bg: None,
            start_time: Instant::now(),
            cursor: [640.0, 400.0],
            windows: vec![
                DesktopWindow {
                    id: 1,
                    title: "File Explorer (vfsd)",
                    x: 110.0,
                    y: 68.0,
                    w: 600.0,
                    h: 400.0,
                    minimized: false,
                    maximized: false,
                },
                DesktopWindow {
                    id: 2,
                    title: "Task Manager & AI Console (ai_modeld)",
                    x: 470.0,
                    y: 120.0,
                    w: 520.0,
                    h: 360.0,
                    minimized: false,
                    maximized: false,
                },
            ],
            start_open: false,
            dragging: None,
            _svcmgr: svcmgr,
            ai_status,
        }
    }

    /// Loads `assets/wallpaper.jpg` (or `../build/assets/nature_src.jpg`) with a procedural fallback.
    fn load_wallpaper_rgba() -> (u32, u32, Vec<u8>) {
        let candidates = [
            "assets/wallpaper.jpg",
            "assets/wallpaper.png",
            "../build/assets/nature_src.jpg",
        ];
        for p in candidates {
            if let Ok(img) = image::open(p) {
                let rgba = img.to_rgba8();
                return (rgba.width(), rgba.height(), rgba.into_raw());
            }
        }
        // Fallback 512x512 aurora gradient
        let (w, h) = (512u32, 512u32);
        let mut data = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                data[off] = 16;
                data[off + 1] = (40 + (y * 160 / h)) as u8;
                data[off + 2] = (70 + (x * 120 / w)) as u8;
                data[off + 3] = 255;
            }
        }
        (w, h, data)
    }

    fn init_gpu(&mut self, window: Arc<Window>) {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).unwrap();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .unwrap();
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap();

        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let (wp_w, wp_h, wp_bytes) = Self::load_wallpaper_rgba();
        let wp_tex = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("wallpaper_tex"),
                size: wgpu::Extent3d { width: wp_w, height: wp_h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &wp_bytes,
        );
        let blurred_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("blurred_wp_tex"),
            size: wgpu::Extent3d { width: wp_w, height: wp_h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        // Compute Blur Pipeline
        let cs_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("compute_blur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/compute_blur.wgsl").into()),
        });
        let cs_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cs_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });
        let cs_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cs_layout"),
            bind_group_layouts: &[&cs_bgl],
            push_constant_ranges: &[],
        });
        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cs_blur"),
            layout: Some(&cs_layout),
            module: &cs_mod,
            entry_point: Some("cs_blur"),
            compilation_options: Default::default(),
            cache: None,
        });
        let compute_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cs_bg"),
            layout: &cs_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&wp_tex.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&blurred_tex.create_view(&Default::default())),
                },
            ],
        });

        // Main DWM Render Pipeline
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("dwm.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/dwm.wgsl").into()),
        });
        let uniforms = Uniforms {
            screen_size: [config.width as f32, config.height as f32],
            parallax: [0.0, 0.0],
            time_sec: 0.0,
            _pad: 0.0,
        };
        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("uniforms"),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dwm_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dwm_bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&wp_tex.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("dwm_pipe_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("dwm_pipeline"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<UnitVert>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<QuadInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4
                        ],
                    },
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let unit_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vb"),
            contents: bytemuck::cast_slice(&[
                UnitVert { pos: [0.0, 0.0] },
                UnitVert { pos: [1.0, 0.0] },
                UnitVert { pos: [1.0, 1.0] },
                UnitVert { pos: [0.0, 1.0] },
            ]),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let unit_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ib"),
            contents: bytemuck::cast_slice(&[0u16, 1, 2, 0, 2, 3]),
            usage: wgpu::BufferUsages::INDEX,
        });

        // Dispatch initial GPU compute blur job
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut cpass = enc.begin_compute_pass(&Default::default());
            cpass.set_pipeline(&compute_pipeline);
            cpass.set_bind_group(0, &compute_bg, &[]);
            cpass.dispatch_workgroups((wp_w + 7) / 8, (wp_h + 7) / 8, 1);
        }
        queue.submit(Some(enc.finish()));

        self.win = Some(window);
        self.surface = Some(surface);
        self.device = Some(device);
        self.queue = Some(queue);
        self.config = Some(config);
        self.pipeline = Some(pipeline);
        self.uniform_buf = Some(uniform_buf);
        self.bind_group = Some(bind_group);
        self.unit_vb = Some(unit_vb);
        self.unit_ib = Some(unit_ib);
        self.compute_pipeline = Some(compute_pipeline);
        self.compute_bg = Some(compute_bg);
    }

    fn render(&self) {
        let (Some(surface), Some(device), Some(queue), Some(cfg), Some(pipe), Some(ubuf), Some(bg), Some(vb), Some(ib)) = (
            &self.surface, &self.device, &self.queue, &self.config, &self.pipeline,
            &self.uniform_buf, &self.bind_group, &self.unit_vb, &self.unit_ib,
        ) else {
            return;
        };
        let (sw, sh) = (cfg.width as f32, cfg.height as f32);
        let uniforms = Uniforms {
            screen_size: [sw, sh],
            parallax: [(self.cursor[0] / sw) - 0.5, (self.cursor[1] / sh) - 0.5],
            time_sec: self.start_time.elapsed().as_secs_f32(),
            _pad: 0.0,
        };
        queue.write_buffer(ubuf, 0, bytemuck::bytes_of(&uniforms));

        let mut quads = vec![QuadInstance {
            rect: [0.0, 0.0, sw, sh],
            color: [0.0, 0.0, 0.0, 1.0],
            rim_color: [0.0, 0.0, 0.0, 0.0],
            params: [0.0, 0.0, 0.0, 2.0],
        }];

        // Windows 11-style Glass Windows
        let count = self.windows.len();
        for (i, w) in self.windows.iter().enumerate() {
            if w.minimized { continue; }
            let focused = i + 1 == count;
            let (rx, ry, rw, rh) = if w.maximized {
                (0.0, 0.0, sw, sh - 56.0)
            } else {
                (w.x, w.y, w.w, w.h)
            };
            quads.push(QuadInstance {
                rect: [rx, ry + 6.0, rw, rh],
                color: [0.0, 0.0, 0.0, if focused { 0.55 } else { 0.35 }],
                rim_color: [0.0, 0.0, 0.0, 0.0],
                params: [12.0, 24.0, 0.0, 1.0],
            });
            quads.push(QuadInstance {
                rect: [rx, ry, rw, rh],
                color: [0.08, 0.11, 0.17, 0.84],
                rim_color: if focused { [0.4, 0.85, 1.0, 0.7] } else { [1.0, 1.0, 1.0, 0.25] },
                params: [12.0, 0.0, 1.0, 0.0],
            });
        }

        // Centered Windows 11 Taskbar
        quads.push(QuadInstance {
            rect: [0.0, sh - 52.0, sw, 52.0],
            color: [0.05, 0.07, 0.12, 0.82],
            rim_color: [1.0, 1.0, 1.0, 0.22],
            params: [0.0, 0.0, 1.0, 0.0],
        });

        // Start Menu if open
        if self.start_open {
            quads.push(QuadInstance {
                rect: [(sw - 460.0) * 0.5, sh - 460.0, 460.0, 396.0],
                color: [0.07, 0.10, 0.16, 0.90],
                rim_color: [0.5, 0.88, 1.0, 0.55],
                params: [14.0, 0.0, 1.0, 0.0],
            });
        }

        let Ok(frame) = surface.get_current_texture() else { return; };
        let view = frame.texture.create_view(&Default::default());
        let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quads"),
            contents: bytemuck::cast_slice(&quads),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dwm_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bg, &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_vertex_buffer(1, ibuf.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..6, 0, 0..quads.len() as u32);
        }
        queue.submit(Some(enc.finish()));
        frame.present();

        // Update window title with live ai_modeld status
        if let Some(w) = &self.win {
            let ai = self.ai_status.read().unwrap();
            let tag = match &*ai {
                ModelStatus::LoadedGguf { tensor_count, n_gpu_layers, .. } => {
                    format!("XenithraOS DWM — GGUF Loaded ({} tensors, {} GPU layers)", tensor_count, n_gpu_layers)
                }
                ModelStatus::Downloading { downloaded_bytes, total_bytes } => {
                    format!("XenithraOS DWM — HF Downloading {}/{} bytes", downloaded_bytes, total_bytes)
                }
                ModelStatus::HeuristicFallback { reason } => {
                    format!("XenithraOS DWM — Heuristic Fallback ({})", reason)
                }
                _ => String::from("XenithraOS DWM — Initializing ai_modeld..."),
            };
            w.set_title(&tag);
        }
    }
}

impl ApplicationHandler for DwmApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.win.is_none() {
            let attrs = Window::default_attributes()
                .with_title("XenithraOS DWM")
                .with_inner_size(LogicalSize::new(1280, 800));
            let win = Arc::new(event_loop.create_window(attrs).unwrap());
            self.init_gpu(win);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let (Some(s), Some(d), Some(c)) = (&self.surface, &self.device, &mut self.config) {
                    if sz.width > 0 && sz.height > 0 {
                        c.width = sz.width;
                        c.height = sz.height;
                        s.configure(d, c);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = [position.x as f32, position.y as f32];
                if let Some((wid, ox, oy)) = self.dragging {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == wid) {
                        w.x = self.cursor[0] - ox;
                        w.y = self.cursor[1] - oy;
                    }
                }
                if let Some(w) = &self.win { w.request_redraw(); }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if state == ElementState::Pressed {
                    let sh = self.config.as_ref().map(|c| c.height as f32).unwrap_or(800.0);
                    if self.cursor[1] >= sh - 52.0 {
                        self.start_open = !self.start_open;
                    } else if let Some(pos) = self.windows.iter().rposition(|w| {
                        !w.minimized && self.cursor[0] >= w.x && self.cursor[0] <= w.x + w.w && self.cursor[1] >= w.y && self.cursor[1] <= w.y + 34.0
                    }) {
                        let w = self.windows.remove(pos);
                        let wid = w.id;
                        let ox = self.cursor[0] - w.x;
                        let oy = self.cursor[1] - w.y;
                        self.windows.push(w);
                        self.dragging = Some((wid, ox, oy));
                    }
                } else {
                    self.dragging = None;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Key::Named(NamedKey::Super) = event.logical_key {
                        self.start_open = !self.start_open;
                    }
                }
            }
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().unwrap();
    let mut app = DwmApp::new();
    let _ = event_loop.run_app(&mut app);
}
