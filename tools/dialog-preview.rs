#[cfg(test)]
mod preview {
    use super::*;
    use egui::{Context, Rect, pos2};
    fn render(ctx: &Context, output: egui::FullOutput, path: &Path,textures:&std::collections::HashMap<egui::TextureId,Arc<egui::ColorImage>>) -> std::io::Result<()> {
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
            let img=textures.get(&m.texture_id);let atlas=img.map_or(&atlas,|t|t.as_ref());let clip = clipped.clip_rect;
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
                        let sample=atlas[(uvx,uvy)];
                        let val = |k: usize| {
                            (f32::from(sample[k])/255.) * (f32::from(a.color[k]) * u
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

            let mut textures=std::collections::HashMap::new();
            for scene in ["tree","error","manager","text","delete","preview"] {
                let mut app = RustdownApp::default();
                let mut a = Account::new();
                a.name = "İstanbul".into();
                a.host = "test.example.org".into();
                let id=a.id.clone();
                let mut b=Account::new();
                b.name="Arşiv".into();
                b.protocol=Protocol::Ftps;
                a.user="web".into();
                b.host="archive.example.org".into();
                b.port=21;
                b.user="backup".into();
                app.remote.accounts=vec![a,b];
                app.remote.active=Some(id.clone());
                app.show_explorer=true;
                app.explorer.pinned=true;
                let mut v=View::default();
                v.dir="/www".into();
                let entries=|list:&[(&str,bool)]| list.iter().map(|&(name,dir)|Entry{name:name.into(),dir,size:345}).collect::<Vec<_>>();
                v.rows=entries(&[("assets",true),("config",true),("public",true),("src",true),("index.html",false),("notlar2.txt",false),("notlar10.txt",false),("README.md",false)]);
                v.branches.insert("/www/assets".into(),entries(&[("photos",true),("main.css",false),("shop.js",false)]));
                v.selected="/www/assets/shop.js".into();
                app.remote.views.insert(id.clone(),v);
                app.remote.history.push_back(TransferLog{account:"İstanbul".into(),operation:"Yükle",path:"/www/assets/shop.js".into(),error:None});
                app.remote.history.push_back(TransferLog{account:"İstanbul".into(),operation:"İndir",path:"/www/assets/main.css".into(),error:None});
                app.remote.show_queue=true;
                if scene=="manager"{app.remote.manager=true;}
                if scene=="text"||scene=="preview"{
                    app.remote.manager=true;
                    let mut edit=profiles_text::Edit::new(&app.remote.accounts,false).map_err(std::io::Error::other)?;
                    if scene=="preview"{edit.preview=Some(app.remote.accounts.clone());}
                    app.remote.text_edit=Some(edit);
                }
                if scene=="delete"{app.remote.confirm=Some(Job{account:id.clone(),path:"/www/assets".into(),action:Action::Delete(true)});}
                if scene=="error" {
                    app.remote.failed=Some(Job{account:id,path:"/www".into(),action:Action::List});
                    app.remote.failure_notice=Some("Sunucu adını ve internet bağlantınızı kontrol edin.".into());
                }
                for i in 0..10 {
                    let screen=Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(740.,740.));
                    let output=ctx.run(egui::RawInput{screen_rect:Some(screen),..Default::default()},|ctx|{
                        app.remote_status(ctx);
                        app.show_explorer_panel(ctx);
                        egui::CentralPanel::default().show(ctx,|_|{});
                        app.remote_dialogs(ctx);
                    });
                    for (id,delta) in &output.textures_delta.set{
                        if *id!=egui::TextureId::default(){let egui::ImageData::Color(data)=&delta.image; textures.insert(*id,data.clone());}
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    if i==9{render(&ctx,output,&dest.join(format!("{mode}-{scene}.png")),&textures)?;}
                }
            }
        }
        Ok(())
    }
}
