//! The vampire. Owns the window, feeds the sim input and time, and otherwise only ever holds `&World`.
//!
//! vampire [seed] [hour]
//! vampire --shot out.png [seed] [hour] [script]   one frame, no window
mod gpu;
mod paint;

use gpu::*;
use paint::*;
use sim::{DAY, HOUR, Input, World, geom::*, life::Act};
use std::{collections::HashSet, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler, event::*, event_loop::*, keyboard::{KeyCode, PhysicalKey}, window::*,
};

fn view(w: &World, k: &Look, adapt: f32) -> View {
    let half = k.screen * (0.5 / k.zoom);
    let sun = w.sun();
    let mut shut = [0u32; 8];
    for (i, f) in w.firms.iter().enumerate() { if f.as_ref().is_some_and(|f| f.closed) { shut[i / 32] |= 1 << (i % 32); } }
    View { cam: [k.cam.x, k.cam.y], half: [half.x, half.y], screen: [k.screen.x, k.screen.y], sun, time: (w.tick % 72000) as f32 + k.alpha, adapt, exposure: 2.3 - 1.2 * sun, size: sim::map::SIZE, late: late(w), wet: w.wet(), rain: w.rain(), lens: LENS, pad: 0.0, shut }
}
/// Let the city live its day so there is something to steal.
fn wake(seed: u64, hour: f32) -> World {
    let mut w = World::new(seed, true);
    let until = (hour * HOUR as f32) as u64 + if hour < 5.0 { DAY } else { 0 };
    while w.tick < until { w.step(Input::default()); }
    w
}
fn focus(w: &World, g: &Ghost, a: f32) -> V2 {
    let p = w.player.unwrap_or(0);
    let (o, n) = (g.people.get(p).copied().unwrap_or(w.people[p].pos), w.people[p].pos);
    if o.dist(n) > 6.0 { n } else { o + (n - o) * a }
}
/// Whoever is staring at your crime right now, else nobody.
fn snitch(w: &World) -> Option<usize> {
    let mine = w.people[w.player?].driving()?;
    w.looks.iter().find(|l| l.car == mine && l.window.is_none()).map(|l| l.who)
}

struct App { world: World, old: Ghost, win: Option<Win>, keys: HashSet<KeyCode>, act: bool, lights: bool, last: Instant, debt: f32, zoom: f32, eye: Option<usize>, auto: (Option<usize>, u64), full: bool, paused: bool, help: bool, fps: (u32, Instant) }
struct Win { window: Arc<Window>, surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration, gpu: Gpu }

impl App {
    fn frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let on = |k: &[KeyCode]| k.iter().any(|k| self.keys.contains(k));
        let speed = if on(&[KeyCode::KeyT]) { 12 } else { 1 };
        let axis = |a: bool, b: bool| b as u8 as f32 - a as u8 as f32;
        let mut input = Input {
            x: axis(on(&[KeyCode::KeyA, KeyCode::ArrowLeft]), on(&[KeyCode::KeyD, KeyCode::ArrowRight])),
            y: axis(on(&[KeyCode::KeyW, KeyCode::ArrowUp]), on(&[KeyCode::KeyS, KeyCode::ArrowDown])),
            brake: on(&[KeyCode::Space]), sprint: on(&[KeyCode::ShiftLeft]), act: false, lights: false,
        };
        if !self.paused { self.debt += dt * speed as f32; }
        let mut budget = 24;
        while self.debt >= sim::DT && budget > 0 {
            self.debt -= sim::DT;
            budget -= 1;
            input.act = std::mem::take(&mut self.act);
            input.lights = std::mem::take(&mut self.lights);
            self.old = Ghost::of(&self.world);
            self.world.step(input);
            if let Some(s) = snitch(&self.world) { self.auto = (Some(s), self.world.tick + 60); }
        }
        if budget == 0 { self.debt = 0.0; }
        let Some(win) = &mut self.win else { return };
        let w = &self.world;
        let alpha = (self.debt / sim::DT).clamp(0.0, 1.0);
        let me = &w.people[w.player.unwrap_or(0)];
        let v = me.driving().map_or(0.0, |c| w.cars[c].vel.len());
        let base = win.conf.height as f32 / 46.0;
        self.zoom += (base / (1.0 + v * 0.022) - self.zoom) * (dt * 2.0).min(1.0);
        let eye = self.eye.or(self.auto.0.filter(|_| w.tick < self.auto.1));
        let look = Look { cam: focus(w, &self.old, alpha), zoom: self.zoom, screen: v2(win.conf.width as f32, win.conf.height as f32), alpha, eye, help: self.help, speed };
        let frame = drain(w, &self.old, &look);
        let tex = match win.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => { win.surface.configure(&win.gpu.device, &win.conf); return; }
            _ => return,
        };
        let tv = tex.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(win.conf.format.add_srgb_suffix()), ..Default::default() });
        win.gpu.draw(&tv, (win.conf.width, win.conf.height), view(w, &look, if self.full { 1.0 } else { 0.7 }), &frame);
        win.gpu.queue.present(tex);
        self.fps.0 += 1;
        if self.fps.1.elapsed().as_secs() >= 1 {
            win.window.set_title(&format!("dwarf theft auto - {} fps", self.fps.0));
            self.fps = (0, now);
        }
    }
    fn press(&mut self, k: KeyCode, el: &ActiveEventLoop) {
        match k {
            KeyCode::KeyF | KeyCode::Enter => self.act = true,
            KeyCode::KeyL => self.lights = true,
            KeyCode::KeyV => self.full ^= true,
            KeyCode::KeyP => self.paused ^= true,
            KeyCode::KeyH => self.help ^= true,
            KeyCode::KeyQ => { self.eye = None; self.auto.0 = None; }
            KeyCode::Escape => el.exit(),
            KeyCode::Tab => {
                let w = &self.world;
                let at = w.people[w.player.unwrap_or(0)].pos;
                let mut near: Vec<usize> = (0..w.people.len()).filter(|&i| Some(i) != w.player && w.people[i].outside() && w.people[i].act != Act::Dead && w.people[i].pos.dist(at) < 60.0).collect();
                near.sort_by(|&a, &b| w.people[a].pos.dist(at).total_cmp(&w.people[b].pos.dist(at)));
                let next = self.eye.and_then(|e| near.iter().position(|&n| n == e)).map_or(0, |i| i + 1);
                self.eye = near.get(next).or(near.first()).copied();
            }
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() { return; }
        let window = Arc::new(el.create_window(Window::default_attributes().with_title("dwarf theft auto").with_inner_size(winit::dpi::LogicalSize::new(1280, 720))).expect("window"));
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = inst.create_surface(window.clone()).expect("surface");
        let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).expect("gpu");
        let s = window.inner_size();
        let mut conf = surface.get_default_config(&adapter, s.width.max(1), s.height.max(1)).expect("surface config");
        let srgb = conf.format.add_srgb_suffix();
        if srgb != conf.format { conf.view_formats.push(srgb); }
        conf.present_mode = wgpu::PresentMode::AutoVsync;
        let gpu = Gpu::new(&adapter, srgb, &self.world);
        surface.configure(&gpu.device, &conf);
        window.request_redraw();
        self.last = Instant::now();
        self.win = Some(Win { window, surface, conf, gpu });
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Focused(false) => self.keys.clear(),
            WindowEvent::Resized(s) => if let Some(w) = &mut self.win { if s.width > 0 && s.height > 0 { w.conf.width = s.width; w.conf.height = s.height; w.surface.configure(&w.gpu.device, &w.conf); } },
            WindowEvent::MouseWheel { delta, .. } => { let y = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0 }; self.zoom = (self.zoom * 1.1f32.powf(y)).clamp(3.0, 60.0); }
            WindowEvent::KeyboardInput { event: KeyEvent { physical_key: PhysicalKey::Code(k), state, repeat, .. }, .. } => {
                if state == ElementState::Pressed { self.keys.insert(k); if !repeat { self.press(k, el); } } else { self.keys.remove(&k); }
            }
            WindowEvent::RedrawRequested => { self.frame(); if let Some(w) = &self.win { w.window.request_redraw(); } }
            _ => {}
        }
    }
}

/// Render one frame to a file. `script` is comma separated: key letters held for a number of ticks, e.g. "f1,w80,wd20".
fn shot(path: &str, a: &[String]) {
    let num = |i: usize, d: f32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let mut w = wake(num(0, 1.0) as u64, num(1, 21.5));
    let (mut eye, mut old, mut zoom) = (None, Ghost::of(&w), 16.0);
    for part in a.get(2).map_or("", |s| s).split(',').filter(|s| !s.is_empty()) {
        let cut = part.find(|c: char| c.is_ascii_digit()).unwrap_or(part.len());
        let (k, n) = (&part[..cut], part[cut..].parse::<f32>().unwrap_or(1.0));
        if k == "z" { zoom = n; continue; }
        if k == "goto" { // walk to the nearest car of a paint, for people who are in a hurry
            let me = w.player.unwrap();
            let at = w.people[me].pos;
            let c = (0..w.cars.len()).filter(|&c| w.cars[c].spot.is_some() && w.cars[c].paint as usize == n as usize)
                .min_by(|&x, &y| w.cars[x].pos.dist(at).total_cmp(&w.cars[y].pos.dist(at))).unwrap();
            w.people[me].pos = w.cars[c].pos + V2::from_angle(w.cars[c].heading).right() * 2.0;
            continue;
        }
        if k == "butcher" { // hours of it
            let mut bot = sim::butcher::Butcher::default();
            for _ in 0..n as u64 * HOUR { let i = bot.play(&w); w.step(i); }
            continue;
        }
        for t in 0..n as u32 {
            let h = |c| k.contains(c) as u8 as f32;
            old = Ghost::of(&w);
            w.step(Input { x: h('d') - h('a'), y: h('s') - h('w'), brake: k.contains('b'), sprint: k.contains('r'), act: k.contains('f') && t == 0, lights: k.contains('l') && t == 0 });
            eye = snitch(&w).or(eye);
        }
    }
    let size = (1280u32, 720u32);
    let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(inst.request_adapter(&Default::default())).expect("gpu");
    let fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut gpu = Gpu::new(&adapter, fmt, &w);
    let ext = wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor { label: None, size: ext, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: fmt, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[], texture_binding_view_dimension: None, });
    let look = Look { cam: focus(&w, &old, 1.0), zoom, screen: v2(size.0 as f32, size.1 as f32), alpha: 1.0, eye, help: true, speed: 1 };
    gpu.draw(&tex.create_view(&Default::default()), size, view(&w, &look, 0.7), &drain(&w, &old, &look));
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (size.0 * size.1 * 4) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: None } }, ext);
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().unwrap().to_vec();
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), size.0, size.1);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&data).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|s| s == "--shot") { return shot(&a[1], &a[2..]); }
    let num = |i: usize, d: f32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    println!("waking the city up...");
    let world = wake(num(0, 1.0) as u64, num(1, 21.5));
    let el = EventLoop::new().unwrap();
    el.set_control_flow(ControlFlow::Poll);
    let old = Ghost::of(&world);
    el.run_app(&mut App { world, old, win: None, keys: HashSet::new(), act: false, lights: false, last: Instant::now(), debt: 0.0, zoom: 16.0, eye: None, auto: (None, 0), full: false, paused: false, help: true, fps: (0, Instant::now()) }).unwrap();
}
