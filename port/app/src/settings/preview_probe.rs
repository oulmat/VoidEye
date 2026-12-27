//! Manual GPU test (runs without opening or reading a desktop).
use super::*;
use eframe::egui_wgpu;
fn read(r: &RenderState, tex: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
    let stride = (4 * w).div_ceil(256) * 256;
    let b = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = r.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &b,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    r.queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    b.slice(..).map_async(wgpu::MapMode::Read, move |v| {
        let _ = tx.send(v);
    });
    let start = Instant::now();
    loop {
        r.device.poll(wgpu::Maintain::Poll);
        if let Ok(result) = rx.try_recv() {
            result.expect("map");
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "readback timeout"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let bytes = b.slice(..).get_mapped_range();
    let result = bytes
        .chunks(stride as usize)
        .flat_map(|row| &row[..(4 * w) as usize])
        .copied()
        .collect();
    drop(bytes);
    b.unmap();
    result
}
#[test]
#[ignore = "run explicitly on a GPU or a software Vulkan adapter"]
fn embedded_preview_roundtrips_position_and_gamma() {
    let cfg = super::super::native_options().wgpu_options;
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });
    let r = pollster::block_on(RenderState::create(&cfg, &instance, None, None, 1, false))
        .expect("egui render state");
    let ctx = egui::Context::default();
    let mut preview = Preview::new(r.clone());
    let config = Config::default();
    let out = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(384., 256.),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(24.);
                ui.horizontal(|ui| {
                    ui.add_space(40.);
                    preview.ui(ui, &config, 256.);
                });
            });
        },
    );
    assert!(
        preview.error.is_none(),
        "preview error: {:?}",
        preview.error
    );
    let target = preview.target.as_ref().unwrap();
    let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
    let mesh = jobs
        .iter()
        .find_map(|j| match &j.primitive {
            egui::epaint::Primitive::Mesh(m) if m.texture_id == target.id => Some(m),
            _ => None,
        })
        .unwrap();
    let x = mesh.vertices.iter().map(|v| v.pos.x as i32).min().unwrap() as usize;
    let y = mesh.vertices.iter().map(|v| v.pos.y as i32).min().unwrap() as usize;
    assert!(x >= 40 && y >= 24);
    assert_eq!(target.size, [256, 144]);
    let extent = wgpu::Extent3d {
        width: 384,
        height: 256,
        depth_or_array_layers: 1,
    };
    let composed = r.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: r.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = composed.create_view(&Default::default());
    let mut enc = r.device.create_command_encoder(&Default::default());
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [384, 256],
        pixels_per_point: 1.,
    };
    let mut renderer = r.renderer.write();
    for (id, delta) in out.textures_delta.set {
        renderer.update_texture(&r.device, &r.queue, id, &delta);
    }
    let mut cmds = renderer.update_buffers(&r.device, &r.queue, &mut enc, &jobs, &screen);
    {
        let mut pass = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            })
            .forget_lifetime();
        renderer.render(&mut pass, &jobs, &screen);
    }
    cmds.push(enc.finish());
    r.queue.submit(cmds);
    drop(renderer);
    let input = read(&r, &target.source, 256, 144);
    let image = read(&r, &composed, 384, 256);
    let bgra = matches!(
        r.target_format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );
    let mut lit = 0usize;
    let mut bad = 0usize;
    let mut diff = 0usize;
    for py in 1..143 {
        for px in 1..255 {
            let p = 4 * (py * 256 + px);
            let q = 4 * ((y + py) * 384 + x + px);
            if input[p..p + 3].iter().copied().max().unwrap_or(0) < 12 {
                continue;
            }
            lit += 1;
            let mut biggest = 0;
            for i in 0..3 {
                let d =
                    u8::abs_diff(input[p + i], image[q + if bgra { 2 - i } else { i }]) as usize;
                diff += d;
                biggest = biggest.max(d);
            }
            if biggest > 5 {
                bad += 1;
            }
        }
    }
    let mae = diff as f32 / (3 * lit.max(1)) as f32;
    println!(
        "adapter={} {:?} origin=({x},{y}) active_pixels={lit} outliers={bad} RGB_MAE={mae:.3}",
        r.adapter.get_info().name,
        r.adapter.get_info().backend
    );
    assert!(
        lit > 150 && bad * 100 < lit * 3 && mae < 1.6,
        "preview lost its position, contrast or colors"
    );
}
