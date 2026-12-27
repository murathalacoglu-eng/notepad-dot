//! Coordinates are physical pixels relative to the captured virtual screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct P {
    pub x: i32,
    pub y: i32,
}
impl P {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    pub const fn offset(self, x: i32, y: i32) -> Self {
        Self::new(self.x + x, self.y + y)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct R {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl R {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn between(a: P, b: P) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }
    pub const fn right(self) -> i32 {
        self.x + self.w
    }
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub const fn at(self) -> P {
        P::new(self.x, self.y)
    }
    pub const fn mid(self) -> P {
        P::new(self.x + self.w / 2, self.y + self.h / 2)
    }
    pub const fn pad(self, d: i32) -> Self {
        Self::new(self.x - d, self.y - d, self.w + d * 2, self.h + d * 2)
    }
    pub const fn has(self, p: P) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }
    pub fn clamp(self, p: P) -> P {
        P::new(
            p.x.clamp(self.x, self.right()),
            p.y.clamp(self.y, self.bottom()),
        )
    }
    pub fn fit(self, b: Self) -> Self {
        let w = self.w.min(b.w);
        let h = self.h.min(b.h);
        Self::new(
            self.x.clamp(b.x, b.right() - w),
            self.y.clamp(b.y, b.bottom() - h),
            w,
            h,
        )
    }
    pub const fn handles(self) -> [P; 8] {
        let m = self.mid();
        let r = self.right();
        let b = self.bottom();
        [
            self.at(),
            P::new(m.x, self.y),
            P::new(r, self.y),
            P::new(r, m.y),
            P::new(r, b),
            P::new(m.x, b),
            P::new(self.x, b),
            P::new(self.x, m.y),
        ]
    }
    pub fn handle(self, p: P) -> Option<usize> {
        self.handles()
            .iter()
            .position(|v| (v.x - p.x).abs() <= 5 && (v.y - p.y).abs() <= 5)
    }
    fn resize(self, i: usize, p: P) -> Self {
        let mut a = self.at();
        let mut b = P::new(self.right(), self.bottom());
        if matches!(i, 0 | 6 | 7) {
            a.x = p.x.min(b.x - 2);
        }
        if matches!(i, 0..=2) {
            a.y = p.y.min(b.y - 2);
        }
        if matches!(i, 2..=4) {
            b.x = p.x.max(a.x + 2);
        }
        if matches!(i, 4..=6) {
            b.y = p.y.max(a.y + 2);
        }
        Self::between(a, b)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tool {
    #[default]
    Move,
    Pen,
    Line,
    Arrow,
    Box,
    Marker,
    Text,
    Mosaic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Tool(Tool),
    Color,
    Swatch(u32),
    Undo,
    Redo,
    Copy,
    Save,
    Quick,
    Print,
    Ocr,
    Qr,
    Pin,
    Close,
}
impl Action {
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Tool(t) => match t {
                Tool::Move => "Seçimi taşı",
                Tool::Pen => "Kalem",
                Tool::Line => "Çizgi",
                Tool::Arrow => "Ok",
                Tool::Box => "Dikdörtgen",
                Tool::Marker => "Vurgula",
                Tool::Text => "Metin · Enter ile bitir",
                Tool::Mosaic => "Pikselleştir",
            },
            Self::Color | Self::Swatch(_) => "Renk seç",
            Self::Undo => "Geri al · Ctrl+Z",
            Self::Redo => "Yinele · Ctrl+Y",
            Self::Copy => "Kopyala · Ctrl+C",
            Self::Save => "Farklı kaydet",
            Self::Quick => "Kaydet · Ctrl+S",
            Self::Print => "Yazdır · Ctrl+P",
            Self::Ocr => "Metni kopyala",
            Self::Qr => "QR kodunu oku",
            Self::Pin => "Ekrana sabitle",
            Self::Close => "Kapat · Esc",
        }
    }
}
const TOOLS: [Tool; 8] = [
    Tool::Move,
    Tool::Pen,
    Tool::Line,
    Tool::Arrow,
    Tool::Box,
    Tool::Marker,
    Tool::Text,
    Tool::Mosaic,
];
const COMMANDS: [Action; 7] = [
    Action::Ocr,
    Action::Qr,
    Action::Pin,
    Action::Copy,
    Action::Save,
    Action::Print,
    Action::Close,
];
const COLORS: [u32; 8] = [
    0x0026_34ef,
    0x0000_7fff,
    0x0000_e8ff,
    0x0054_b218,
    0x00ff_7711,
    0x00c1_348e,
    0x0020_1910,
    0x00ff_ffff,
];
pub(super) struct Mark {
    pub tool: Tool,
    pub color: u32,
    pub width: i32,
    pub points: Vec<P>,
    pub end: P,
    pub text: String,
}
#[derive(Clone, Copy)]
enum Drag {
    New(P, bool),
    Move(P, R),
    Resize(usize, R),
    Draw,
    Button(Action),
}
pub(super) struct Editor {
    pub bounds: R,
    pub view: R,
    pub dpi: i32,
    pub area: R,
    pub tool: Tool,
    pub color: u32,
    pub width: i32,
    pub marks: Vec<Mark>,
    redo: Vec<Mark>,
    drag: Option<Drag>,
    pub typing: bool,
    pub hover: Option<Action>,
    pub palette: bool,
    pub mouse: P,
}
impl Editor {
    pub fn new(bounds: R, view: R, area: R) -> Self {
        Self {
            bounds,
            view,
            dpi: 96,
            area,
            tool: Tool::Move,
            color: COLORS[0],
            width: 3,
            marks: vec![],
            redo: vec![],
            drag: None,
            typing: false,
            hover: None,
            palette: false,
            mouse: P::default(),
        }
    }
    pub const fn selecting(&self) -> bool {
        matches!(
            self.drag,
            Some(Drag::New(..) | Drag::Move(..) | Drag::Resize(..))
        )
    }
    pub const fn valid(&self) -> bool {
        self.area.w >= 2 && self.area.h >= 2
    }
    pub fn cell(&self) -> i32 {
        (40 * self.dpi / 96)
            .min((self.view.h - 28) / 11)
            .min((self.view.w - 60) / 10)
            .max(16)
    }
    pub fn buttons(&self) -> Vec<(R, Action)> {
        if !self.valid() || self.selecting() {
            return vec![];
        }
        let r = self.area;
        let b = self.view.pad(-14);
        let cell = self.cell();
        let side = if r.right() + cell + 16 <= b.right() {
            r.right() + 16
        } else if r.x >= b.x + cell + 16 {
            r.x - cell - 16
        } else {
            b.right() - cell
        };
        let strip = R::new(side, r.y, cell, cell * 11).fit(b);
        let y = if r.bottom() + cell + 16 <= b.bottom() {
            r.bottom() + 16
        } else if r.y >= b.y + cell + 16 {
            r.y - cell - 16
        } else {
            b.bottom() - cell
        };
        let row = R::new(r.right() - cell * 7, y, cell * 7, cell).fit(b);
        let row = if row.right() > strip.x - 14
            && row.x < strip.right() + 14
            && row.bottom() > strip.y - 14
            && row.y < strip.bottom() + 14
        {
            if strip.x - b.x >= row.w + 16 {
                R::new(strip.x - 16 - row.w, row.y, row.w, cell).fit(b)
            } else {
                R::new(strip.right() + 16, row.y, row.w, cell).fit(b)
            }
        } else {
            row
        };
        let mut buttons = Vec::with_capacity(26);
        for (j, a) in (0..).zip(TOOLS.map(Action::Tool).into_iter().chain([
            Action::Color,
            Action::Undo,
            Action::Redo,
        ])) {
            buttons.push((R::new(strip.x, strip.y + j * cell, cell, cell), a));
        }
        for (j, a) in (0..).zip(COMMANDS) {
            buttons.push((R::new(row.x + j * cell, row.y, cell, cell), a));
        }
        if self.palette {
            let x = if strip.right() + 2 * cell + 16 <= b.right() {
                strip.right() + 16
            } else {
                strip.x - 2 * cell - 16
            };
            let mut y = strip.y + 5 * cell;
            if x < row.right() + 14
                && x + 2 * cell + 14 > row.x
                && y < row.bottom() + 14
                && y + 4 * cell + 14 > row.y
            {
                y = if row.y - b.y >= 4 * cell + 16 {
                    row.y - 4 * cell - 16
                } else {
                    row.bottom() + 16
                };
            }
            for (j, c) in (0..).zip(COLORS) {
                buttons.push((
                    R::new(x + j % 2 * cell, y + j / 2 * cell, cell, cell),
                    Action::Swatch(c),
                ));
            }
        }
        buttons
    }
    fn hit(&self, p: P) -> Option<Action> {
        self.buttons()
            .into_iter()
            .rev()
            .find(|(r, _)| r.has(p))
            .map(|x| x.1)
    }
    pub fn commit(&mut self) {
        if self.typing && self.marks.last().is_some_and(|m| m.text.is_empty()) {
            self.marks.pop();
        }
        self.typing = false;
    }
    pub fn choose(&mut self, action: Action) -> Option<Action> {
        self.commit();
        if action != Action::Color {
            self.palette = false;
        }
        match action {
            Action::Tool(t) => self.tool = t,
            Action::Swatch(c) => self.color = c,
            Action::Color => self.palette = !self.palette,
            Action::Undo => {
                if let Some(m) = self.marks.pop() {
                    self.redo.push(m);
                }
            }
            Action::Redo => {
                if let Some(m) = self.redo.pop() {
                    self.marks.push(m);
                }
            }
            other => return Some(other),
        }
        None
    }
    pub fn down(&mut self, p: P, instant: bool) {
        self.commit();
        self.mouse = p;
        if let Some(a) = self.hit(p) {
            self.drag = Some(Drag::Button(a));
            return;
        }
        self.hover = None;
        self.palette = false;
        let r = self.area;
        if self.valid()
            && let Some(i) = r.handle(p)
        {
            self.drag = Some(Drag::Resize(i, r));
            return;
        }
        if !r.has(p) || !self.valid() {
            self.marks.clear();
            self.redo.clear();
            self.tool = Tool::Move;
            self.area = R::between(p, p);
            self.drag = Some(Drag::New(p, instant));
            return;
        }
        if self.tool == Tool::Move {
            self.drag = Some(Drag::Move(p, r));
            return;
        }
        self.redo.clear();
        self.marks.push(Mark {
            tool: self.tool,
            color: self.color,
            width: self.width,
            points: vec![p],
            end: p,
            text: String::new(),
        });
        self.typing = self.tool == Tool::Text;
        if !self.typing {
            self.drag = Some(Drag::Draw);
        }
    }
    pub fn motion(&mut self, p: P) -> bool {
        self.mouse = p;
        let p = self.bounds.clamp(p);
        match self.drag {
            Some(Drag::New(a, _)) => self.area = R::between(a, p),
            Some(Drag::Move(a, r)) => {
                self.area = R::new(r.x + p.x - a.x, r.y + p.y - a.y, r.w, r.h).fit(self.bounds);
            }
            Some(Drag::Resize(i, r)) => self.area = r.resize(i, p),
            Some(Drag::Draw) => {
                if let Some(m) = self.marks.last_mut() {
                    m.end = self.area.clamp(p);
                    if m.tool == Tool::Pen && m.points.last() != Some(&m.end) {
                        m.points.push(m.end);
                    }
                }
            }
            _ => {
                let h = self.hit(p);
                return std::mem::replace(&mut self.hover, h) != h;
            }
        }
        true
    }
    pub fn up(&mut self, p: P) -> Option<Action> {
        self.motion(p);
        match self.drag.take() {
            Some(Drag::Button(a)) if self.hit(p) == Some(a) => self.choose(a),
            Some(Drag::New(_, true)) if self.valid() => Some(Action::Copy),
            _ => None,
        }
    }
    pub fn character(&mut self, c: char) {
        if self.typing
            && let Some(m) = self.marks.last_mut()
        {
            if c == '\u{8}' {
                m.text.pop();
            } else if !c.is_control() && m.text.len() < 2048 {
                m.text.push(c);
            }
        }
    }
}
