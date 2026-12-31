//! Fangs. wgpu plumbing and nothing else.
use crate::paint::{Frame, Quad};
use sim::{World, map::N, spectrum::tables};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct View { pub cam: [f32; 2], pub half: [f32; 2], pub screen: [f32; 2], pub sun: f32, pub time: f32, pub adapt: f32, pub exposure: f32, pub size: f32, pub late: f32, pub wet: f32, pub rain: f32, pub lens: f32, pub pad: f32, pub shut: [u32; 8] }

pub struct Gpu {
    pub device: wgpu::Device, pub queue: wgpu::Queue,
    scene: wgpu::RenderPipeline, beam: wgpu::RenderPipeline,
    ubo: wgpu::Buffer, bind: wgpu::BindGroup, beam_layout: wgpu::BindGroupLayout,
    beams: Option<(u32, u32, wgpu::TextureView, wgpu::BindGroup)>,
}

fn half(v: f32) -> u16 {
    // good enough for light: no negatives, no infinities, no denormals
    if v < 6.2e-5 { return 0; }
    let b = v.min(60000.0).to_bits();
    ((((b >> 23) as i32 - 112) << 10) as u32 | (b >> 13 & 0x3ff)) as u16
}

/// Painted by tools/paint.py. Layer order is the shader's order.
const WORKS: [&[u8]; 8] = [
    include_bytes!("../textures/asphalt.png"), include_bytes!("../textures/pavement.png"), include_bytes!("../textures/yard.png"), include_bytes!("../textures/grass.png"),
    include_bytes!("../textures/brick.png"), include_bytes!("../textures/render.png"), include_bytes!("../textures/felt.png"), include_bytes!("../textures/tin.png"),
];
const CANVAS: usize = 2048;

/// One layer with all its mips: (tone, second material) pairs.
fn hang(work: &[u8]) -> Vec<u8> {
    let mut r = png::Decoder::new(std::io::Cursor::new(work)).read_info().expect("texture");
    let mut out = vec![0; r.output_buffer_size().expect("texture size")];
    let info = r.next_frame(&mut out).expect("texture data");
    assert!(info.width as usize == CANVAS && info.height as usize == CANVAS && info.color_type == png::ColorType::GrayscaleAlpha, "repaint with tools/paint.py");
    let (mut from, mut n) = (0, CANVAS);
    while n > 1 {
        let h = n / 2;
        for y in 0..h { for x in 0..h { for k in 0..2 {
            let at = |x: usize, y: usize| out[from + (y * n + x) * 2 + k] as u32;
            let v = (at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1) + 2) / 4;
            out.push(v as u8);
        } } }
        from += n * n * 2;
        n = h;
    }
    out
}

impl Gpu {
    pub fn new(adapter: &wgpu::Adapter, format: wgpu::TextureFormat, w: &World) -> Gpu {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("gpu device");
        let shader = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
        let ubo = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size_of::<View>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let storage = |d: &[u8]| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: d, usage: wgpu::BufferUsages::STORAGE });
        let t = tables();
        let (paint, white) = (storage(bytemuck::cast_slice(&t.paint)), storage(bytemuck::cast_slice(&t.white)));
        // what a ray needs to know about a house: footprint, then height and wall paint
        let houses: Vec<[f32; 8]> = w.map.buildings.iter().enumerate().map(|(i, b)| {
            let t = sim::map::TILE;
            [b.x as f32 * t, b.y as f32 * t, (b.x + b.w) as f32 * t, (b.y + b.h) as f32 * t, crate::paint::tall(i), crate::paint::wall_of(b.kind) as u32 as f32, 0.0, 0.0]
        }).collect();
        let houses = storage(bytemuck::cast_slice(&houses));
        let tex = |size: (u32, u32), format, data: &[u8]| {
            device.create_texture_with_data(&queue, &wgpu::TextureDescriptor {
                label: None, size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None,
            }, wgpu::util::TextureDataOrder::LayerMajor, data).create_view(&Default::default())
        };
        let lamps: Vec<u16> = w.map.lightmap.iter().flat_map(|l| [half(l[0]), half(l[1]), half(l[2]), 0]).collect();
        let lamps = tex((N as u32, N as u32), wgpu::TextureFormat::Rgba16Float, bytemuck::cast_slice(&lamps));
        // tile kind, house number + 1, lamp kind (and which way its odd metre goes)
        let mut tiles: Vec<[u8; 4]> = w.map.tiles.iter().map(|t| [*t as u8, 0, 0, 0]).collect();
        for (i, b) in w.map.buildings.iter().enumerate() {
            if b.kind == sim::map::Kind::Park { continue; }
            for y in b.y..b.y + b.h { for x in b.x..b.x + b.w { tiles[y * N + x][1] = i as u8 + 1; } }
        }
        for l in &w.map.lamps { tiles[sim::map::idx(l.pos)][2] = l.lamp as u8 - 1 + if l.pos.x as i32 % 2 == 1 { 4 } else { 0 }; }
        let tiles = tex((N as u32, N as u32), wgpu::TextureFormat::Rgba8Uint, bytemuck::cast_slice(&tiles));
        let mut font = vec![0u8; 128 * 64];
        for (c, g) in font8x8::legacy::BASIC_LEGACY.iter().enumerate() {
            for (y, row) in g.iter().enumerate() { for x in 0..8 { font[(c / 16 * 8 + y) * 128 + c % 16 * 8 + x] = (row >> x & 1) * 255; } }
        }
        let font = tex((128, 64), wgpu::TextureFormat::R8Unorm, &font);
        let works: Vec<u8> = std::thread::scope(|s| WORKS.map(|w| s.spawn(move || hang(w))).into_iter().flat_map(|t| t.join().unwrap()).collect());
        let works = device.create_texture_with_data(&queue, &wgpu::TextureDescriptor {
            label: None, size: wgpu::Extent3d { width: CANVAS as u32, height: CANVAS as u32, depth_or_array_layers: WORKS.len() as u32 }, mip_level_count: CANVAS.ilog2() + 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rg8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None,
        }, wgpu::util::TextureDataOrder::LayerMajor, &works).create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let brush = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, ..Default::default()
        });
        let samp = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });

        let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: vf, ty, count: None };
        let buf = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let ro = wgpu::BufferBindingType::Storage { read_only: true };
        let tx = |sample_type| wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let float = |filterable| wgpu::TextureSampleType::Float { filterable };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
            e(0, buf(wgpu::BufferBindingType::Uniform)), e(1, buf(ro)), e(2, buf(ro)), e(3, tx(float(true))),
            e(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)), e(5, tx(wgpu::TextureSampleType::Uint)), e(6, tx(float(false))), e(7, buf(ro)),
            e(8, wgpu::BindingType::Texture { sample_type: float(true), view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }), e(9, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ] });
        let beam_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[e(0, tx(float(false)))] });
        let r = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &[
            r(0, ubo.as_entire_binding()), r(1, paint.as_entire_binding()), r(2, white.as_entire_binding()), r(3, wgpu::BindingResource::TextureView(&lamps)),
            r(4, wgpu::BindingResource::Sampler(&samp)), r(5, wgpu::BindingResource::TextureView(&tiles)), r(6, wgpu::BindingResource::TextureView(&font)), r(7, houses.as_entire_binding()),
            r(8, wgpu::BindingResource::TextureView(&works)), r(9, wgpu::BindingResource::Sampler(&brush)),
        ] });
        let pipe = |groups: &[Option<&wgpu::BindGroupLayout>], fs: &str, format, blend| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: groups, immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None, layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Quad>() as u64, step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Uint32x4],
                })] },
                primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None, cache: None,
            })
        };
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let scene = pipe(&[Some(&layout), Some(&beam_layout)], "fs", format, wgpu::BlendState::ALPHA_BLENDING);
        let beam = pipe(&[Some(&layout)], "beam", wgpu::TextureFormat::R16Float, wgpu::BlendState { color: add, alpha: add });
        Gpu { device, queue, scene, beam, ubo, bind, beam_layout, beams: None }
    }

    pub fn draw(&mut self, target: &wgpu::TextureView, size: (u32, u32), view: View, f: &Frame) {
        if self.beams.as_ref().is_none_or(|b| (b.0, b.1) != size) {
            let t = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None, size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R16Float, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None,
            }).create_view(&Default::default());
            let b = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.beam_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&t) }] });
            self.beams = Some((size.0, size.1, t, b));
        }
        let (_, _, beam_view, beam_bind) = self.beams.as_ref().unwrap();
        self.queue.write_buffer(&self.ubo, 0, bytemuck::bytes_of(&view));
        let all: Vec<Quad> = f.beams.iter().chain(&f.quads).copied().collect();
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&all), usage: wgpu::BufferUsages::VERTEX });
        let split = f.beams.len() as u32;
        let mut enc = self.device.create_command_encoder(&Default::default());
        for (target, scene) in [(beam_view, false), (target, true)] {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None, depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            });
            p.set_vertex_buffer(0, vb.slice(..));
            p.set_bind_group(0, &self.bind, &[]);
            if scene { p.set_pipeline(&self.scene); p.set_bind_group(1, beam_bind, &[]); p.draw(0..6, split..all.len() as u32); }
            else { p.set_pipeline(&self.beam); p.draw(0..6, 0..split); }
        }
        self.queue.submit([enc.finish()]);
    }
}
