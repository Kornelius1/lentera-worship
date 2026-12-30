use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::Arc;
use winit::window::Window;

const STRIDE: u64 = 256;
const MAX_DRAWS: u64 = 256;
const DRAW_SIZE: u64 = 64;

pub struct Target {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

pub struct VideoTex {
    planes: [wgpu::Texture; 4],
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
}

pub struct ImageTex {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    pub size: (f32, f32),
}

pub enum Kind<'a> {
    Solid([f32; 4]),
    Video {
        tex: &'a VideoTex,
        mode: u32,
        opacity: f32,
    },
    Image {
        tex: &'a ImageTex,
        opacity: f32,
    },
    Live {
        tex: &'a ImageTex,
        opacity: f32,
    },
}

pub struct DrawItem<'a> {
    pub corners: [[f32; 2]; 4],
    pub uv: [f32; 4],
    pub kind: Kind<'a>,
    pub clip: Option<(u32, u32, u32, u32)>,
    pub blur: [f32; 2],
}

pub struct Offscreen {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    bpr: u32,
    pub w: u32,
    pub h: u32,
    bgr: bool,
    ready: Arc<AtomicBool>,
    pub in_flight: bool,
    pub transparent: bool,
}

pub struct Readback {
    pub w: u32,
    pub h: u32,
    pub bgr: bool,
    pub rgba: Vec<u8>,
}
pub struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    format: wgpu::TextureFormat,
    alpha_mode: wgpu::CompositeAlphaMode,
    device: wgpu::Device,
    queue: wgpu::Queue,
    solid: wgpu::RenderPipeline,
    video: wgpu::RenderPipeline,
    draw_buf: wgpu::Buffer,
    draw_group: wgpu::BindGroup,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    image: wgpu::RenderPipeline,
    img_layout: wgpu::BindGroupLayout,
    live: wgpu::RenderPipeline,
}

fn plane_texture(device: &wgpu::Device, size: (u32, u32)) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R16Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

impl Gpu {
    pub fn new(window: Arc<Window>) -> (Self, Target) {
        let size = window.inner_size();
        let backends = match std::env::var("LENTERA_BACKEND").ok().as_deref() {
            Some("dx12") => wgpu::Backends::DX12,
            Some("vulkan") => wgpu::Backends::VULKAN,
            Some("gl") => wgpu::Backends::GL,
            _ if cfg!(windows) => wgpu::Backends::DX12,
            _ => wgpu::Backends::PRIMARY,
        };
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let surface = instance.create_surface(window).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("adapter");
        let info = adapter.get_info();
        println!("info: GPU {} ({:?})", info.name, info.backend);
        if !adapter
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
        {
            eprintln!("error: GPU ini tidak mendukung tekstur R16Unorm");
            std::process::exit(1);
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: wgpu::Features::TEXTURE_FORMAT_16BIT_NORM,
            ..Default::default()
        }))
        .expect("device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let target = Target { surface, config };

        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(DRAW_SIZE),
                },
                count: None,
            }],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
                texture_entry(4),
            ],
        });
        let draw_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: STRIDE * MAX_DRAWS,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_buf,
                    offset: 0,
                    size: NonZeroU64::new(DRAW_SIZE),
                }),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(include_str!("layers.wgsl").into()),
        });
        let solid_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&draw_layout],
            push_constant_ranges: &[],
        });
        let video_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&draw_layout, &tex_layout],
            push_constant_ranges: &[],
        });
        let solid = make_pipeline(&device, &solid_layout, &shader, "fs_solid", format);
        let video = make_pipeline(&device, &video_layout, &shader, "fs_video", format);

        let img_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(1),
            ],
        });
        let image_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&draw_layout, &img_layout],
            push_constant_ranges: &[],
        });
        let image = make_pipeline(&device, &image_pl, &shader, "fs_image", format);
        let live = make_pipeline(&device, &image_pl, &shader, "fs_live", format);

        (
            Self {
                instance,
                adapter,
                format,
                alpha_mode,
                device,
                queue,
                solid,
                video,
                draw_buf,
                draw_group,
                tex_layout,
                sampler,
                image,
                img_layout,
                live,
            },
            target,
        )
    }

    pub fn create_target(&self, window: Arc<Window>) -> Result<Target, String> {
        let size = window.inner_size();
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|e| e.to_string())?;
        let caps = surface.get_capabilities(&self.adapter);
        if !caps.formats.contains(&self.format) {
            return Err("format surface tidak cocok dengan pipeline".into());
        }
        let alpha_mode = if caps.alpha_modes.contains(&self.alpha_mode) {
            self.alpha_mode
        } else {
            caps.alpha_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&self.device, &config);
        Ok(Target { surface, config })
    }

    pub fn resize(&self, target: &mut Target, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        target.config.width = w;
        target.config.height = h;
        target.surface.configure(&self.device, &target.config);
    }

    pub fn new_video_tex(&self, w: u32, h: u32) -> VideoTex {
        let planes: [wgpu::Texture; 4] =
            std::array::from_fn(|_| plane_texture(&self.device, (w, h)));
        let views: Vec<wgpu::TextureView> = planes
            .iter()
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()))
            .collect();
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.tex_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&views[2]),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&views[3]),
                },
            ],
        });
        VideoTex {
            planes,
            bind_group,
            size: (w, h),
        }
    }

    pub fn upload(&self, tex: &VideoTex, data: &[u8]) {
        let plane = tex.size.0 as usize * tex.size.1 as usize * 2;
        if data.len() < plane * 4 {
            return;
        }
        for (i, texture) in tex.planes.iter().enumerate() {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &data[i * plane..(i + 1) * plane],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(2 * tex.size.0),
                    rows_per_image: Some(tex.size.1),
                },
                wgpu::Extent3d {
                    width: tex.size.0,
                    height: tex.size.1,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    pub fn new_image_tex(&self, w: u32, h: u32, rgba: &[u8]) -> ImageTex {
        let extent = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            extent,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.img_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        ImageTex {
            texture: texture,
            bind_group,
            size: (w as f32, h as f32),
        }
    }

    fn write_draws(&self, items: &[DrawItem]) -> usize {
        let count = items.len().min(MAX_DRAWS as usize);
        if count == 0 {
            return 0;
        }
        let mut data = vec![0u8; count * STRIDE as usize];
        for (i, it) in items.iter().take(count).enumerate() {
            let extra = match &it.kind {
                Kind::Solid(c) => *c,
                Kind::Video { mode, opacity, .. } => {
                    [*opacity, *mode as f32, it.blur[0], it.blur[1]]
                }
                Kind::Image { opacity, .. } => [*opacity, 0.0, it.blur[0], it.blur[1]],
                Kind::Live { opacity, .. } => [*opacity, 0.0, it.blur[0], it.blur[1]],
            };
            let v: [f32; 16] = [
                it.corners[0][0],
                it.corners[0][1],
                it.corners[1][0],
                it.corners[1][1],
                it.corners[2][0],
                it.corners[2][1],
                it.corners[3][0],
                it.corners[3][1],
                it.uv[0],
                it.uv[1],
                it.uv[2],
                it.uv[3],
                extra[0],
                extra[1],
                extra[2],
                extra[3],
            ];
            let base = i * STRIDE as usize;
            for (j, f) in v.iter().enumerate() {
                data[base + j * 4..base + j * 4 + 4].copy_from_slice(&f.to_ne_bytes());
            }
        }
        self.queue.write_buffer(&self.draw_buf, 0, &data);
        count
    }

    fn draw_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        scissor: (u32, u32, u32, u32),
        items: &[DrawItem],
        count: usize,
        clear: wgpu::Color,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        for (i, it) in items.iter().take(count).enumerate() {
            let sc = it.clip.unwrap_or(scissor);
            pass.set_scissor_rect(sc.0, sc.1, sc.2, sc.3);
            let offset = (i as u64 * STRIDE) as u32;
            match &it.kind {
                Kind::Solid(_) => {
                    pass.set_pipeline(&self.solid);
                    pass.set_bind_group(0, &self.draw_group, &[offset]);
                }
                Kind::Video { tex, .. } => {
                    pass.set_pipeline(&self.video);
                    pass.set_bind_group(0, &self.draw_group, &[offset]);
                    pass.set_bind_group(1, &tex.bind_group, &[]);
                }
                Kind::Image { tex, .. } => {
                    pass.set_pipeline(&self.image);
                    pass.set_bind_group(0, &self.draw_group, &[offset]);
                    pass.set_bind_group(1, &tex.bind_group, &[]);
                }
                Kind::Live { tex, .. } => {
                    pass.set_pipeline(&self.live);
                    pass.set_bind_group(0, &self.draw_group, &[offset]);
                    pass.set_bind_group(1, &tex.bind_group, &[]);
                }
            }
            pass.draw(0..6, 0..1);
        }
    }

    pub fn render(
        &self,
        target: &Target,
        scissor: (u32, u32, u32, u32),
        items: &[DrawItem],
    ) -> Result<(), wgpu::SurfaceError> {
        let count = self.write_draws(items);
        let frame = target.surface.get_current_texture()?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.draw_pass(&mut encoder, &view, scissor, items, count, wgpu::Color::BLACK);
        self.queue.submit(Some(encoder.finish()));
        frame.present();
        Ok(())
    }

    pub fn upload_image(&self, tex: &ImageTex, rgba: &[u8]) {
        let w = tex.size.0 as u32;
        let h = tex.size.1 as u32;
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn new_offscreen(&self, w: u32, h: u32) -> Offscreen {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bpr = (w * 4 + 255) / 256 * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (bpr * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bgr = matches!(
            self.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        Offscreen {
            texture,
            view,
            buffer,
            bpr,
            w,
            h,
            bgr,
            ready: Arc::new(AtomicBool::new(false)),
            in_flight: false,
            transparent: false,
        }
    }

    pub fn offscreen_submit(
        &self,
        off: &mut Offscreen,
        scissor: (u32, u32, u32, u32),
        items: &[DrawItem],
    ) {
        let count = self.write_draws(items);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let clear = if off.transparent {
            wgpu::Color::TRANSPARENT
        } else {
            wgpu::Color::BLACK
        };
        self.draw_pass(&mut encoder, &off.view, scissor, items, count, clear);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &off.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &off.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(off.bpr),
                    rows_per_image: Some(off.h),
                },
            },
            wgpu::Extent3d {
                width: off.w,
                height: off.h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        off.ready.store(false, AtomicOrdering::Relaxed);
        let flag = off.ready.clone();
        off.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                if r.is_ok() {
                    flag.store(true, AtomicOrdering::Relaxed);
                }
            });
        off.in_flight = true;
    }

    pub fn offscreen_poll(&self) {
        let _ = self.device.poll(wgpu::PollType::Wait);
    }

    pub fn offscreen_take(&self, off: &mut Offscreen) -> Option<Readback> {
        if !off.in_flight || !off.ready.load(AtomicOrdering::Relaxed) {
            return None;
        }
        let data = off.buffer.slice(..).get_mapped_range();
        let row = (off.w * 4) as usize;
        let mut rgba = Vec::with_capacity(row * off.h as usize);
        for y in 0..off.h as usize {
            let start = y * off.bpr as usize;
            rgba.extend_from_slice(&data[start..start + row]);
        }
        drop(data);
        off.buffer.unmap();
        off.in_flight = false;
        off.ready.store(false, AtomicOrdering::Relaxed);
        Some(Readback {
            w: off.w,
            h: off.h,
            bgr: off.bgr,
            rgba,
        })
    }

    pub fn new_live_tex(&self, w: u32, h: u32) -> ImageTex {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.img_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        ImageTex {
            texture,
            bind_group,
            size: (w as f32, h as f32),
        }
    }
}
