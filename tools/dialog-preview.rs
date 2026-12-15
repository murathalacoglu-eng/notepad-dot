#[cfg(test)]
mod preview {
    use super::*;
    use egui::{Context, Rect, pos2};
    fn render(ctx: &Context, output: egui::FullOutput, path: &Path) -> std::io::Result<()> {
        let width = if path.to_string_lossy().contains("narrow") {
            378_usize
        } else {
            740
        };
        const H: usize = 740;
        let atlas = ctx.fonts(|f| f.image());
        let mut pixels = vec![218_u8; width * H * 3];
        for clipped in ctx.tessellate(output.shapes, output.pixels_per_point) {
            let egui::epaint::Primitive::Mesh(m) = clipped.primitive else {
                continue;
            };
            let clip = clipped.clip_rect;
            for tri in m.indices.chunks_exact(3) {
                let [a, b, c] = [
                    m.vertices[tri[0] as usize],
                    m.vertices[tri[1] as usize],
                    m.vertices[tri[2] as usize],
                ];
                let mut bounds = Rect::from_two_pos(a.pos, b.pos);
                bounds.extend_with(c.pos);
                let bounds = bounds.intersect(clip);
                let det = |a: egui::Vec2, b: egui::Vec2| a.x * b.y - a.y * b.x;
                let area = det(b.pos - a.pos, c.pos - a.pos);
                if area.abs() < 1e-5 {
                    continue;
                }
                for y in bounds.top().floor() as usize..(bounds.bottom().ceil() as usize).min(H) {
                    for x in
                        bounds.left().floor() as usize..(bounds.right().ceil() as usize).min(width)
                    {
                        let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let v = det(p - a.pos, c.pos - a.pos) / area;
                        let w = det(b.pos - a.pos, p - a.pos) / area;
                        let u = 1. - v - w;
                        let outside = |d: f32, a: egui::Pos2, b: egui::Pos2| {
                            d < -1e-6
                                || (bounds.width() > 700.
                                    && d.abs() <= 1e-6
                                    && (a.y > b.y || (a.y == b.y && a.x > b.x)))
                        };
                        if outside(u, b.pos, c.pos)
                            || outside(v, c.pos, a.pos)
                            || outside(w, a.pos, b.pos)
                        {
                            continue;
                        }
                        let uv = a.uv.to_vec2() * u + b.uv.to_vec2() * v + c.uv.to_vec2() * w;
                        let uvx = ((uv.x * atlas.size[0] as f32) as usize).min(atlas.size[0] - 1);
                        let uvy = ((uv.y * atlas.size[1] as f32) as usize).min(atlas.size[1] - 1);
                        let mask = f32::from(atlas[(uvx, uvy)].a()) / 255.;
                        let val = |k: usize| {
                            mask * (f32::from(a.color[k]) * u
                                + f32::from(b.color[k]) * v
                                + f32::from(c.color[k]) * w)
                        };
                        for k in 0..3 {
                            let idx = (y * width + x) * 3 + k;
                            pixels[idx] =
                                (val(k) + (1. - val(3) / 255.) * f32::from(pixels[idx])) as u8;
                        }
                    }
                }
            }
        }
        let mut encoder = png::Encoder::new(fs::File::create(path)?, width as u32, H as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }
    #[test]
    fn render_remote_sheets() -> std::io::Result<()> {
        let dest = PathBuf::from(std::env::var_os("PREVIEW_DIR").unwrap_or_default());
        fs::create_dir_all(&dest)?;
        for (theme, mode) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let ctx = crate::test_harness::Harness::new().ctx;
            ctx.set_theme(theme);
            for scene in [
                "new", "edit", "empty", "manager", "backup", "diff", "login", "key", "remove",
                "narrow",
            ] {
                let mut app = RustdownApp::default();
                let mut a = Account::new();
                a.name = "Mağaza · İstanbul".to_string();
                a.host = "istanbul.example.com".into();
                a.user = "editor".into();
                a.secret = "illustration".into();
                a.live = true;
                let mut b = Account::new();
                b.name = "Test sunucusu".into();
                b.host = "test.example.com".into();
                b.port = 21;
                b.protocol = Protocol::Ftps;
                let remote = &mut app.remote;
                remote.loaded = true;
                remote.accounts = vec![a.clone(), b];
                remote.manager = true;
                let job = Job {
                    account: a.id.clone(),
                    path: "/public_html/dil/tr.php".into(),
                    action: Action::Open,
                };
                match scene {
                    "empty" => remote.accounts.clear(),
                    "new" | "narrow" => remote.draft = Some(Account::new()),
                    "edit" => remote.draft = Some(a.clone()),
                    "backup" => remote.archive = true,
                    "remove" => remote.remove = Some(a.id.clone()),
                    "diff" => {
                        remote.manager = false;
                        let tab = &mut app.tabs[0];
                        tab.doc.base_text =
                            Arc::new("İade koşulları\nTeslimat süresi 3 gün".into());
                        remote.confirm = Some(Job {
                            action: Action::Save(
                                tab.id,
                                Arc::new("İade ve değişim koşulları\nTeslimat süresi 2 gün".into()),
                                Encoding::Other("Windows-1254"),
                                [0; 32],
                            ),
                            ..job
                        });
                    }
                    "key" => {
                        remote.manager = false;
                        remote.trust = Some((
                            job,
                            "SHA256:bE8QxvmtTspY0rUPfXUPp4SYXIEoWzQnGd4YdSMxIEo".into(),
                        ));
                    }
                    "login" => {
                        remote.manager = false;
                        remote.login = Some(job);
                    }
                    _ => {}
                }
                for i in 0..8 {
                    let screen = Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(if scene == "narrow" { 378. } else { 740. }, 740.),
                    );
                    let output = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            time: Some((ctx.cumulative_frame_nr() as f64) * 0.2),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |_| {});
                            app.remote_dialogs(ctx);
                        },
                    );
                    if i == 7 {
                        render(&ctx, output, &dest.join(format!("{mode}-{scene}.png")))?;
                    }
                }
            }
        }
        Ok(())
    }
}
