//! VNC preferences belong to the connection, not the last open viewer.
use crate::ui_style::controls::{Choice, Controls as _};
use egui::Ui;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Encoding {
    #[default]
    Tight,
    Zrle,
    Raw,
}
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Cursor {
    #[default]
    Local,
    Server,
    Hidden,
}
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Shape {
    #[default]
    Arrow,
    Dot,
    SmallDot,
    Hidden,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Options {
    pub encoding: Encoding,
    pub low_color: bool,
    pub compression: Option<u8>,
    pub jpeg: Option<u8>,
    pub copy_rect: bool,
    pub scale: u16,
    pub cover: bool,
    pub bell: bool,
    pub swap: bool,
    pub cursor: Cursor,
    pub shape: Shape,
    pub readonly: bool,
    pub shared: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            encoding: Encoding::Tight,
            low_color: false,
            compression: None,
            jpeg: Some(6),
            copy_rect: true,
            scale: 0,
            cover: false,
            bell: false,
            swap: false,
            cursor: Cursor::Local,
            shape: Shape::Arrow,
            readonly: false,
            shared: true,
        }
    }
}
fn pick<T: Copy + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, choices: &[(T, &str)]) {
    let label = choices
        .iter()
        .find(|(v, _)| v == value)
        .map_or("", |(_, s)| *s);
    Choice::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(label)
        .show_ui(ui, |ui| {
            for &(v, text) in choices {
                ui.selectable_value(value, v, text);
            }
        });
}
fn level(ui: &mut Ui, label: &str, option: &mut Option<u8>, initial: u8) {
    let mut enabled = option.is_some();
    if ui.check(&mut enabled, label).changed() {
        *option = enabled.then_some(initial);
    }
    if let Some(v) = option {
        ui.spacing_mut().slider_width = (ui.available_width() - 54.).max(60.);
        ui.add(egui::Slider::new(v, 0..=9));
    }
}
impl Options {
    pub(super) fn standard(&self) -> bool {
        *self == Self::default()
    }
    pub(super) fn valid(&self) -> bool {
        (self.scale == 0 || (25..=250).contains(&self.scale))
            && self.compression.is_none_or(|v| v <= 9)
            && self.jpeg.is_none_or(|v| v <= 9)
    }
    pub(super) fn ui(&mut self, ui: &mut Ui) {
        ui.collapsing(
            tr!(
                "VNC · Display, speed and mouse",
                "VNC · Görüntü, hız ve fare"
            ),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr!("Balanced", "Dengeli")).clicked() {
                        self.picture(6, None);
                    }
                    if ui.button(tr!("Fast LAN", "Hızlı yerel ağ")).clicked() {
                        self.picture(8, Some(1));
                    }
                    if ui.button(tr!("Low bandwidth", "Düşük bant")).clicked() {
                        self.picture(3, Some(7));
                    }
                });
                ui.separator();
                ui.columns(2, |cols| {
                    let left = &mut cols[0];
                    left.strong(tr!("Encoding", "Kodlama"));
                    pick(
                        left,
                        "vnc-codec",
                        &mut self.encoding,
                        &[
                            (Encoding::Tight, "Tight"),
                            (Encoding::Zrle, "ZRLE"),
                            (Encoding::Raw, "Raw"),
                        ],
                    );
                    left.check(&mut self.low_color, tr!("256 colours", "256 renk"));
                    if self.low_color && self.encoding == Encoding::Tight {
                        left.weak(tr!(
                            "Uses ZRLE in 8-bit mode.",
                            "8 bit modunda ZRLE kullanılır."
                        ));
                    }
                    left.check(&mut self.copy_rect, "CopyRect")
                        .on_hover_text(tr!(
                            "Reuse unchanged areas",
                            "Değişmeyen alanları yeniden kullan"
                        ));
                    left.add_enabled_ui(
                        self.encoding == Encoding::Tight && !self.low_color,
                        |ui| {
                            level(
                                ui,
                                tr!("Compression", "Sıkıştırma"),
                                &mut self.compression,
                                6,
                            );
                            level(ui, tr!("JPEG quality", "JPEG kalitesi"), &mut self.jpeg, 6);
                        },
                    );
                    left.separator();
                    left.strong(tr!("Access", "Erişim"));
                    left.check(&mut self.readonly, tr!("View only", "Salt okunur"));
                    left.check(&mut self.shared, tr!("Shared session", "Paylaşımlı oturum"));
                    if !self.shared {
                        left.colored_label(
                            left.visuals().warn_fg_color,
                            tr!(
                                "Other viewers may disconnect.",
                                "Diğer kullanıcıların bağlantısı kesilebilir."
                            ),
                        );
                    }
                    let right = &mut cols[1];
                    right.strong(tr!("Display", "Görüntü"));
                    let mut fit = self.scale == 0;
                    if right
                        .check(&mut fit, tr!("Fit window", "Pencereye sığdır"))
                        .changed()
                    {
                        self.scale = if fit { 0 } else { 100 };
                    }
                    if !fit {
                        right.spacing_mut().slider_width = (right.available_width() - 65.).max(65.);
                        right.add(egui::Slider::new(&mut self.scale, 25..=250).suffix("%"));
                    }
                    right.check(
                        &mut self.cover,
                        tr!("Start maximized", "Ekranı kaplayarak aç"),
                    );
                    right.check(&mut self.bell, tr!("Restore on bell", "Zilde pencereyi aç"));
                    right.separator();
                    right.strong(tr!("Mouse", "Fare"));
                    right.check(
                        &mut self.swap,
                        tr!("Swap right and middle", "Sağ ve orta tuşu değiştir"),
                    );
                    right.weak(tr!("Remote cursor", "Uzak imleç"));
                    if self.low_color {
                        right.label(tr!("Server (8-bit)", "Sunucu (8 bit)"));
                    } else {
                        pick(
                            right,
                            "remote-pointer",
                            &mut self.cursor,
                            &[
                                (Cursor::Local, tr!("Track locally", "Yerelde izle")),
                                (Cursor::Server, tr!("Server", "Sunucu")),
                                (Cursor::Hidden, tr!("Hidden", "Gizli")),
                            ],
                        );
                    }
                    right.weak(tr!("Local cursor", "Yerel imleç"));
                    pick(
                        right,
                        "local-pointer",
                        &mut self.shape,
                        &[
                            (Shape::Arrow, tr!("Arrow", "Ok")),
                            (Shape::Dot, tr!("Dot", "Nokta")),
                            (Shape::SmallDot, tr!("Small dot", "Küçük nokta")),
                            (Shape::Hidden, tr!("Hidden", "Gizli")),
                        ],
                    );
                });
                ui.weak(tr!(
                    "Reconnect to apply all changes.",
                    "Tüm ayarları uygulamak için yeniden bağlanın."
                ));
            },
        );
    }
    const fn picture(&mut self, quality: u8, compression: Option<u8>) {
        self.encoding = Encoding::Tight;
        self.low_color = false;
        self.copy_rect = true;
        self.jpeg = Some(quality);
        self.compression = compression;
    }
}
