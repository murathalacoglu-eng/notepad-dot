use super::*;

fn tables(n: usize) -> Tree {
    Tree::loaded(
        (0..n)
            .map(|i| Object {
                name: format!("table_{i}"),
                db: String::new(),
                schema: "main".into(),
                kind: Kind::Table,
                extra: String::new(),
                info: catalog::Info::default(),
            })
            .collect(),
    )
}

fn render(ctx: &Context, tree: &mut Tree, filter: &str, offset: f32) -> f32 {
    let mut height = 0.;
    let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .vertical_scroll_offset(offset)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    let start = ui.next_widget_position().y;
                    objects(ui, &Profile::default(), tree, "", 1, filter, &mut None);
                    height = ui.next_widget_position().y - start;
                });
        });
    });
    height
}

#[test]
fn scrolling_and_filtering_keep_the_full_tree_height() {
    let ctx = Context::default();
    let mut tree = tables(1000);
    let row = crate::explorer_ui::row_height(&egui::TextStyle::Body.resolve(&ctx.style()));
    let full = 1001. * row;
    for offset in [0., 320. * row, 976. * row] {
        assert!((render(&ctx, &mut tree, "", offset) - full).abs() < 1.);
    }
    let filtered = 2. * row;
    assert!((render(&ctx, &mut tree, "table_999", 0.) - filtered).abs() < 1.);
    assert!((render(&ctx, &mut tree, "", 0.) - full).abs() < 1.);
}

#[test]
#[ignore = "manual timing for a large loaded catalog"]
fn perf_catalog() {
    let ctx = Context::default();
    let mut tree = tables(10000);
    for filter in ["", "table_1"] {
        render(&ctx, &mut tree, filter, 0.);
        let now = std::time::Instant::now();
        for i in 0_u16..20 {
            std::hint::black_box(render(&ctx, &mut tree, filter, f32::from(i) * 500.));
        }
        eprintln!("catalog filter {filter:?} x20 {:?}", now.elapsed());
    }
}
