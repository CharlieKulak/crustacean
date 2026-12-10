//! The look of the game: one theme, one font family, and immediate-mode widgets
//! (buttons, tabs, toggles, sliders, text boxes, scrolling lists, toasts, icons).
//!
//! Everything is laid out in "units" (`ui.u`): one unit is a pixel on a 1280 x 720
//! window, and it scales with the window so the game looks the same from a phone
//! to a 4K screen.

use macroquad::prelude::*;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

// ---- theme

pub const BG_TOP: Color = rgb(16, 24, 34);
pub const BG_BOTTOM: Color = rgb(9, 14, 21);
pub const CARD: Color = rgb(27, 38, 52);
pub const CARD_HI: Color = rgb(36, 50, 68);
pub const LINE: Color = rgb(52, 68, 88);
pub const INK: Color = rgb(236, 242, 248);
pub const MUTED: Color = rgb(146, 162, 182);
pub const FAINT: Color = rgb(96, 112, 132);
pub const ACCENT: Color = rgb(74, 222, 128); // snake green
pub const ACCENT_DARK: Color = rgb(22, 163, 74);
pub const C_BLUE: Color = rgb(96, 165, 250);
pub const C_GOLD: Color = rgb(251, 191, 36);
pub const C_RED: Color = rgb(248, 113, 113);
pub const C_PURPLE: Color = rgb(192, 132, 252);

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

pub fn rgbt(c: (u8, u8, u8)) -> Color {
    rgb(c.0, c.1, c.2)
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

pub fn lighten(c: Color, t: f32) -> Color {
    mix(c, WHITE, t)
}

pub fn darken(c: Color, t: f32) -> Color {
    mix(c, BLACK, t)
}

/// How bright a colour looks (to pick dark or light text on it).
pub fn luma(c: Color) -> f32 {
    0.299 * c.r + 0.587 * c.g + 0.114 * c.b
}

pub fn text_on(c: Color) -> Color {
    if luma(c) > 0.62 { rgb(18, 26, 36) } else { WHITE }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Primary,
    Secondary,
    Ghost,
    Danger,
    Gold,
    Tinted(Color),
}

pub fn id_of<T: Hash + ?Sized>(t: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

pub struct Toast {
    pub text: String,
    pub color: Color,
    pub until: f64,
    pub born: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Theme {
    #[default]
    Default,
    Snake,
    Bank,
    Market,
    Casino,
    Studio,
}

pub struct Ui {
    /// the fonts, one per size drawn (and bold or not): see TEXT_SIZES
    fonts: std::cell::RefCell<HashMap<(u16, bool), Font>>,
    pub theme: Theme,
    pub u: f32,
    pub w: f32,
    pub h: f32,
    pub mouse: Vec2,
    pub clicked: bool,
    pub down: bool,
    pub wheel: f32,
    pub chars: Vec<char>,
    pub keys: Vec<KeyCode>,
    pub time: f64,
    pub dt: f32,
    /// Off while a popup is open, for everything drawn under it.
    pub input: bool,
    pub focus: Option<u64>,
    anims: HashMap<u64, f32>,
    scrolls: HashMap<u64, f32>,
    drag: Option<(u64, f32, f32)>,
    clip_stack: Vec<Rect>,
    pub toasts: Vec<Toast>,
    pub hand: bool,
    pub caret_at: f64,
    /// the screen's DPI scale the fonts were last warmed for
    warmed_dpi: f32,
    /// number boxes being typed in, and when their +/- buttons were pressed
    edits: HashMap<u64, String>,
    held: HashMap<u64, f64>,
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            fonts: Default::default(),
            theme: Theme::Default,
            u: 1.0,
            w: 1280.0,
            h: 720.0,
            mouse: vec2(0.0, 0.0),
            clicked: false,
            down: false,
            wheel: 0.0,
            chars: Vec::new(),
            keys: Vec::new(),
            time: 0.0,
            dt: 0.0,
            input: true,
            focus: None,
            anims: HashMap::new(),
            scrolls: HashMap::new(),
            drag: None,
            clip_stack: Vec::new(),
            toasts: Vec::new(),
            hand: false,
            caret_at: 0.0,
            warmed_dpi: screen_dpi_scale(),
            edits: HashMap::new(),
            held: HashMap::new(),
        }
    }

    /// Read this frame's input. Call once at the start of every frame.
    pub fn begin(&mut self) {
        self.w = screen_width();
        self.h = screen_height();
        self.u = (self.w / 1280.0).min(self.h / 720.0).max(0.45);
        if (screen_dpi_scale() - self.warmed_dpi).abs() > 0.001 {
            // (moved to a screen with another DPI: start the fonts afresh at its sizes)
            self.fonts.borrow_mut().clear();
            self.warmed_dpi = screen_dpi_scale();
        }
        let (mx, my) = mouse_position();
        self.mouse = vec2(mx, my);
        self.clicked = is_mouse_button_pressed(MouseButton::Left);
        self.down = is_mouse_button_down(MouseButton::Left);
        let (_wx, wy) = mouse_wheel();
        self.wheel = if wy.abs() > 0.0 { wy.signum() * (wy.abs().min(3.0)).max(1.0) } else { 0.0 };
        self.chars.clear();
        while let Some(c) = get_char_pressed() {
            if !c.is_control() {
                self.chars.push(c);
            }
        }
        self.keys = get_keys_pressed().into_iter().collect();
        self.dt = get_frame_time().min(0.1);
        self.time = get_time();
        self.input = true;
        self.hand = false;
        if !self.down {
            self.drag = None;
        }
    }

    pub fn end(&mut self) {
        let now = self.time;
        self.toasts.retain(|t| t.until > now);
        self.draw_toasts();
    }

    pub fn key(&self, k: KeyCode) -> bool {
        self.keys.contains(&k)
    }

    /// A key press that isn't going into a text box.
    pub fn hotkey(&self, k: KeyCode) -> bool {
        // (not while a popup has the input, or a text box has the keys)
        self.input && self.focus.is_none() && self.key(k)
    }

    pub fn toast(&mut self, text: impl Into<String>, color: Color) {
        let now = self.time;
        self.toasts.push(Toast { text: text.into(), color, until: now + 4.0, born: now });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    /// An animated value that eases towards `target` (0..1) for widget `id`.
    pub fn anim(&mut self, id: u64, target: f32, speed: f32) -> f32 {
        let dt = self.dt;
        let v = self.anims.entry(id).or_insert(target);
        *v += (target - *v) * (1.0 - (-speed * dt).exp());
        *v
    }

    pub fn hover(&self, r: Rect) -> bool {
        self.input && r.contains(self.mouse) && self.clip_contains(self.mouse)
    }

    fn clip_contains(&self, p: Vec2) -> bool {
        self.clip_stack.last().is_none_or(|c| c.contains(p))
    }

    pub fn pressed(&mut self, r: Rect) -> bool {
        let hit = self.hover(r) && self.clicked;
        if hit {
            self.clicked = false; // (one click, one widget)
        }
        hit
    }

    // ---- text

    /// The font to draw text of this (raster) size with, loaded the first time it's needed.
    fn font(&self, px: u16, bold: bool) -> Font {
        self.fonts
            .borrow_mut()
            .entry((px, bold))
            .or_insert_with(|| {
                let bytes: &[u8] = if bold { include_bytes!("../assets/fonts/Nunito-ExtraBold.ttf") } else { include_bytes!("../assets/fonts/Nunito-SemiBold.ttf") };
                let font = load_ttf_font_from_bytes(bytes).unwrap();
                warm_font(&font, px);
                font
            })
            .clone()
    }

    pub fn measure(&self, s: &str, size: f32, bold: bool) -> f32 {
        let (px, scale) = raster_size(size * self.u);
        measure_text(s, Some(&self.font(px, bold)), px, scale).width
    }

    /// Draws text with its vertical middle at `y`. Sizes are in units; returns the width in pixels.
    pub fn text(&self, s: &str, x: f32, y: f32, size: f32, color: Color, align: Align, bold: bool) -> f32 {
        let (px, scale) = raster_size(size * self.u);
        let font = &self.font(px, bold);
        let dims = measure_text(s, Some(font), px, scale);
        let x = match align {
            Align::Left => x,
            Align::Center => x - dims.width / 2.0,
            Align::Right => x - dims.width,
        };
        let base = y + (size * self.u).max(6.0).round() * 0.36;
        draw_text_ex(s, x.round(), base.round(), TextParams { font: Some(font), font_size: px, font_scale: scale, color, ..Default::default() });
        dims.width
    }

    /// Text cut short with "..." to fit `max` pixels.
    pub fn fit(&self, s: &str, size: f32, bold: bool, max: f32) -> String {
        if self.measure(s, size, bold) <= max {
            return s.to_string();
        }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let t: String = chars.iter().collect::<String>() + "...";
            if self.measure(&t, size, bold) <= max {
                return t;
            }
        }
        String::new()
    }

    /// Word-wrapped text; returns the height used in pixels.
    pub fn wrapped(&self, s: &str, x: f32, y: f32, width: f32, size: f32, color: Color, bold: bool) -> f32 {
        let line_h = size * self.u * 1.35;
        let mut line = String::new();
        let mut yy = y + line_h / 2.0;
        for para in s.split('\n') {
            for word in para.split_whitespace() {
                let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.measure(&candidate, size, bold) > width && !line.is_empty() {
                    self.text(&line, x, yy, size, color, Align::Left, bold);
                    yy += line_h;
                    line = word.to_string();
                } else {
                    line = candidate;
                }
            }
            self.text(&line, x, yy, size, color, Align::Left, bold);
            yy += line_h;
            line.clear();
        }
        yy - y - line_h / 2.0
    }

    // ---- shapes & venue themes

    pub fn theme_accent(&self) -> Color {
        match self.theme {
            Theme::Default | Theme::Snake => ACCENT,
            Theme::Bank => rgb(212, 175, 55),
            Theme::Market => rgb(244, 114, 182),
            Theme::Casino => rgb(245, 188, 66),
            Theme::Studio => rgb(56, 189, 248),
        }
    }

    pub fn theme_card(&self) -> (Color, Color, Color) {
        match self.theme {
            Theme::Default => (CARD, CARD_HI, LINE),
            Theme::Snake => (rgb(20, 38, 34), rgb(28, 52, 46), rgb(44, 92, 70)),
            Theme::Bank => (rgb(16, 35, 30), rgb(24, 52, 44), rgb(176, 145, 68)),
            Theme::Market => (rgb(36, 19, 52), rgb(52, 28, 74), rgb(184, 78, 146)),
            Theme::Casino => (rgb(42, 13, 21), rgb(64, 21, 33), rgb(204, 154, 58)),
            Theme::Studio => (rgb(18, 35, 64), rgb(28, 52, 92), rgb(56, 134, 208)),
        }
    }

    pub fn background(&self) {
        let u = self.u;
        let (top, bot) = match self.theme {
            Theme::Default => (BG_TOP, BG_BOTTOM),
            Theme::Snake => (rgb(13, 30, 26), rgb(8, 14, 18)),
            Theme::Bank => (rgb(10, 30, 25), rgb(5, 12, 12)),
            Theme::Market => (rgb(38, 14, 54), rgb(12, 7, 22)),
            Theme::Casino => (rgb(52, 9, 21), rgb(14, 3, 7)),
            Theme::Studio => (rgb(14, 32, 66), rgb(7, 16, 36)),
        };
        let steps = 24;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let c = mix(top, bot, t);
            draw_rectangle(0.0, self.h * t, self.w, self.h / steps as f32 + 1.0, c);
        }

        match self.theme {
            Theme::Default => {
                let big = self.w.max(self.h) * 0.75;
                for k in 0..40 {
                    let r = big * (1.0 - k as f32 / 40.0);
                    draw_circle(self.w * 0.5, self.h * 0.12, r, Color::new(0.13, 0.77, 0.37, 0.0035));
                }
            }
            Theme::Snake => {
                // Soft arcade checkerboard pattern
                let tile = 44.0 * u;
                let cols = (self.w / tile).ceil() as i32 + 1;
                let rows = (self.h / tile).ceil() as i32 + 1;
                for r in 0..rows {
                    for c in 0..cols {
                        if (r + c) % 2 == 0 {
                            draw_rectangle(c as f32 * tile, r as f32 * tile, tile, tile, Color::new(0.28, 0.86, 0.50, 0.028));
                        }
                    }
                }
                glow(self.w * 0.5, self.h * 0.14, self.w * 0.45, ACCENT, 0.42);
            }
            Theme::Casino => {
                // Vegas Velvet & Gold Art Deco diamond trellis + warm chandelier glow + animated marquee bulbs
                let step = 54.0 * u;
                let lc = Color::new(0.95, 0.74, 0.25, 0.055);
                let mut x = -self.h;
                while x < self.w + self.h {
                    draw_line(x, 0.0, x + self.h, self.h, 1.0, lc);
                    draw_line(x + self.h, 0.0, x, self.h, 1.0, lc);
                    x += step;
                }
                glow(self.w * 0.5, 40.0 * u, self.w * 0.52, rgb(251, 191, 36), 0.55);
                glow(self.w * 0.18, self.h * 0.65, self.w * 0.32, rgb(225, 29, 72), 0.42);
                glow(self.w * 0.82, self.h * 0.65, self.w * 0.32, rgb(225, 29, 72), 0.42);
                // Top crimson-and-gold Vegas marquee strip with chase bulbs
                draw_rectangle(0.0, 0.0, self.w, 6.0 * u, rgb(184, 134, 38));
                let bulb_gap = 28.0 * u;
                let n = (self.w / bulb_gap).ceil() as i32;
                let phase = (self.time * 4.5) as i32;
                for i in 0..=n {
                    let lit = (i + phase) % 3 == 0;
                    let bx = i as f32 * bulb_gap + 10.0 * u;
                    let col = if lit { rgb(255, 232, 130) } else { rgb(135, 86, 26) };
                    draw_circle(bx, 3.5 * u, if lit { 3.2 * u } else { 2.0 * u }, col);
                }
            }
            Theme::Bank => {
                // Wall Street / Federal Reserve classical fluted marble columns & antique brass trim
                let col_w = 78.0 * u;
                let n = (self.w / col_w).ceil() as i32 + 1;
                for i in 0..n {
                    let x = i as f32 * col_w;
                    draw_rectangle(x, 0.0, col_w * 0.45, self.h, Color::new(0.85, 0.74, 0.40, 0.018));
                    draw_line(x, 0.0, x, self.h, 1.0, Color::new(0.85, 0.74, 0.40, 0.04));
                }
                glow(self.w * 0.5, 45.0 * u, self.w * 0.46, rgb(212, 175, 55), 0.45);
                draw_rectangle(0.0, 0.0, self.w, 5.0 * u, rgb(186, 152, 66));
                draw_line(0.0, 8.0 * u, self.w, 8.0 * u, 1.2 * u, alpha(rgb(212, 175, 55), 0.55));
            }
            Theme::Market => {
                // Luxury Boutique & Bazaar overhead spotlights + canopy awning stripe
                let stripe = 34.0 * u;
                let n = (self.w / stripe).ceil() as i32 + 1;
                for i in 0..n {
                    let col = if i % 2 == 0 { Color::new(0.95, 0.38, 0.68, 0.14) } else { Color::new(0.98, 0.75, 0.15, 0.10) };
                    draw_rectangle(i as f32 * stripe, 0.0, stripe, 10.0 * u, col);
                }
                for fx in [0.22f32, 0.50, 0.78] {
                    glow(self.w * fx, 56.0 * u, self.w * 0.28, rgb(244, 114, 182), 0.38);
                }
                glow(self.w * 0.5, self.h * 0.75, self.w * 0.42, rgb(168, 85, 247), 0.28);
            }
            Theme::Studio => {
                // Architect Blueprint drafting grid + Scratch block color bar
                let minor = 28.0 * u;
                let major = minor * 4.0;
                let c_min = Color::new(0.35, 0.72, 1.0, 0.045);
                let c_maj = Color::new(0.45, 0.80, 1.0, 0.10);
                let mut x = 0.0f32;
                let mut idx = 0;
                while x <= self.w {
                    draw_line(x, 0.0, x, self.h, 1.0, if idx % 4 == 0 { c_maj } else { c_min });
                    x += minor;
                    idx += 1;
                }
                let mut y = 0.0f32;
                idx = 0;
                while y <= self.h {
                    draw_line(0.0, y, self.w, y, 1.0, if idx % 4 == 0 { c_maj } else { c_min });
                    y += minor;
                    idx += 1;
                }
                let _ = major;
                // Colorful Scratch-block top accent bar
                let palette = [rgb(245, 158, 11), rgb(139, 92, 246), rgb(56, 189, 248), rgb(16, 185, 129), rgb(244, 63, 94)];
                let seg_w = self.w / palette.len() as f32;
                for (i, &c) in palette.iter().enumerate() {
                    draw_rectangle(i as f32 * seg_w, 0.0, seg_w + 1.0, 5.0 * u, c);
                }
            }
        }
    }

    pub fn shadow(&self, r: Rect, radius: f32, strength: f32) {
        for k in 1..=4 {
            let g = k as f32 * 2.5 * self.u;
            rounded(Rect::new(r.x - g * 0.5, r.y - g * 0.2 + 3.0 * self.u, r.w + g, r.h + g), radius + g,
                    Color::new(0.0, 0.0, 0.0, 0.07 * strength));
        }
    }

    pub fn card(&self, r: Rect) {
        let (fill, _, border) = self.theme_card();
        self.shadow(r, 16.0 * self.u, 1.0);
        rounded(r, 16.0 * self.u, fill);
        let lw = if matches!(self.theme, Theme::Casino | Theme::Bank) { 1.4 } else { 1.0 };
        rounded_outline(r, 16.0 * self.u, lw, alpha(border, 0.78));
    }

    pub fn card_colored(&self, r: Rect, c: Color) {
        self.shadow(r, 14.0 * self.u, 0.8);
        rounded(r, 14.0 * self.u, c);
    }

    // ---- widgets

    pub fn button(&mut self, label: &str, r: Rect, style: Style) -> bool {
        self.button_icon(label, "", r, style)
    }

    pub fn button_icon(&mut self, label: &str, icon: &str, r: Rect, style: Style) -> bool {
        let id = id_of(&(label, icon, (r.x as i32, r.y as i32)));
        let hover = self.hover(r);
        if hover {
            self.hand = true;
        }
        let h = self.anim(id, if hover { 1.0 } else { 0.0 }, 18.0);
        let press = if hover && self.down { 1.0 } else { 0.0 };
        let p = self.anim(id ^ 1, press, 30.0);
        let grow = (h * 2.0 - p * 3.0) * self.u;
        let rr = Rect::new(r.x - grow, r.y - grow - h * 1.5 * self.u, r.w + grow * 2.0, r.h + grow * 2.0);
        let (_, hi, _) = self.theme_card();
        let (bg, fg) = match style {
            Style::Primary => (mix(ACCENT_DARK, ACCENT, 0.35 + h * 0.3), rgb(8, 30, 16)),
            Style::Secondary => (mix(hi, lighten(hi, 0.14), h), INK),
            Style::Ghost => (alpha(hi, h * 0.9), if h > 0.5 { INK } else { MUTED }),
            Style::Danger => (mix(rgb(185, 50, 50), C_RED, h * 0.5), WHITE),
            Style::Gold => (mix(rgb(217, 145, 10), C_GOLD, 0.3 + h * 0.4), rgb(40, 25, 0)),
            Style::Tinted(c) => (mix(c, lighten(c, 0.2), h), text_on(c)),
        };
        let radius = (rr.h * 0.5).min(14.0 * self.u);
        if style != Style::Ghost {
            self.shadow(rr, radius, 0.6 + h * 0.6);
        }
        rounded(rr, radius, bg);
        if style == Style::Primary || style == Style::Gold {
            // a little shine on top
            rounded(Rect::new(rr.x + 2.0, rr.y + 2.0, rr.w - 4.0, rr.h * 0.45), radius * 0.8, alpha(WHITE, 0.12));
        }
        let size = (r.h / self.u * 0.38).clamp(11.0, 26.0);
        let cy = rr.y + rr.h / 2.0;
        if icon.is_empty() {
            let t = self.fit(label, size, true, rr.w - 16.0 * self.u);
            self.text(&t, rr.x + rr.w / 2.0, cy, size, fg, Align::Center, true);
        } else if label.is_empty() {
            draw_icon(icon, rr.x + rr.w / 2.0, cy, rr.h * 0.5, fg);
        } else {
            let tw = self.measure(label, size, true);
            let isz = size * self.u * 1.25;
            let total = tw + isz + 8.0 * self.u;
            let x0 = rr.x + (rr.w - total) / 2.0;
            draw_icon(icon, x0 + isz / 2.0, cy, isz, fg);
            self.text(label, x0 + isz + 8.0 * self.u, cy, size, fg, Align::Left, true);
        }
        self.pressed(r)
    }

    /// A round icon button (like the menu's corners).
    pub fn round_button(&mut self, icon: &str, c: Vec2, radius: f32, color: Color) -> bool {
        let r = Rect::new(c.x - radius, c.y - radius, radius * 2.0, radius * 2.0);
        let id = id_of(&("round", icon, c.x as i32, c.y as i32));
        let hover = self.hover(r) && (self.mouse - c).length() <= radius;
        if hover {
            self.hand = true;
        }
        let h = self.anim(id, if hover { 1.0 } else { 0.0 }, 16.0);
        let rad = radius * (1.0 + 0.06 * h);
        for k in 1..=3 {
            draw_circle(c.x, c.y + 3.0 * self.u, rad + k as f32 * 2.0 * self.u, Color::new(0.0, 0.0, 0.0, 0.08));
        }
        draw_circle(c.x, c.y, rad, mix(color, lighten(color, 0.25), h));
        draw_circle_lines(c.x, c.y, rad, 1.5, alpha(WHITE, 0.15 + 0.2 * h));
        draw_icon(icon, c.x, c.y, rad * 1.0, text_on(color));
        hover && self.pressed(r)
    }

    /// Tabs; returns the one clicked.
    pub fn tabs(&mut self, labels: &[&str], selected: usize, r: Rect) -> Option<usize> {
        let (_, hi, _) = self.theme_card();
        let acc = self.theme_accent();
        rounded(r, r.h / 2.0, alpha(BLACK, 0.32));
        let n = labels.len().max(1);
        let w = r.w / n as f32;
        let id = id_of(&("tabs", labels.join("|")));
        let x = self.anim(id, selected as f32, 16.0);
        let pill = Rect::new(r.x + x * w + 3.0, r.y + 3.0, w - 6.0, r.h - 6.0);
        rounded(pill, pill.h / 2.0, hi);
        rounded_outline(pill, pill.h / 2.0, 1.3, alpha(acc, 0.72));
        let mut out = None;
        let size = (r.h / self.u * 0.4).clamp(11.0, 20.0);
        for (i, l) in labels.iter().enumerate() {
            let cell = Rect::new(r.x + i as f32 * w, r.y, w, r.h);
            let hover = self.hover(cell);
            if hover {
                self.hand = true;
            }
            let col = if i == selected { INK } else if hover { lighten(MUTED, 0.3) } else { MUTED };
            let t = self.fit(l, size, true, w - 10.0 * self.u);
            self.text(&t, cell.x + w / 2.0, cell.y + r.h / 2.0, size, col, Align::Center, true);
            if self.pressed(cell) {
                out = Some(i);
            }
        }
        out
    }

    pub fn toggle(&mut self, label: &str, on: bool, r: Rect) -> bool {
        let id = id_of(&("toggle", label, r.x as i32, r.y as i32));
        let hover = self.hover(r);
        if hover {
            self.hand = true;
        }
        let t = self.anim(id, if on { 1.0 } else { 0.0 }, 18.0);
        let sw = Rect::new(r.x + r.w - r.h * 1.7, r.y + r.h * 0.18, r.h * 1.6, r.h * 0.64);
        rounded(sw, sw.h / 2.0, mix(rgb(60, 74, 92), ACCENT_DARK, t));
        let kx = sw.x + sw.h / 2.0 + (sw.w - sw.h) * t;
        draw_circle(kx, sw.y + sw.h / 2.0, sw.h * 0.4, WHITE);
        let size = (r.h / self.u * 0.42).clamp(11.0, 20.0);
        self.text(label, r.x, r.y + r.h / 2.0, size, if hover { WHITE } else { INK }, Align::Left, false);
        self.pressed(r)
    }

    /// A chip that can be on or off (for modes and filters).
    pub fn chip(&mut self, label: &str, on: bool, r: Rect, color: Color) -> bool {
        let id = id_of(&("chip", label, r.x as i32, r.y as i32));
        let hover = self.hover(r);
        if hover {
            self.hand = true;
        }
        let t = self.anim(id, if on { 1.0 } else { 0.0 }, 18.0);
        let h = self.anim(id ^ 7, if hover { 1.0 } else { 0.0 }, 18.0);
        let (_, hi, border) = self.theme_card();
        rounded(r, r.h / 2.0, mix(mix(hi, lighten(hi, 0.12), h), color, t * 0.85));
        if t < 0.5 {
            rounded_outline(r, r.h / 2.0, 1.0, alpha(border, 0.8));
        }
        let size = (r.h / self.u * 0.42).clamp(10.0, 18.0);
        let fg = mix(INK, text_on(color), t);
        let tt = self.fit(label, size, true, r.w - 12.0 * self.u);
        self.text(&tt, r.x + r.w / 2.0, r.y + r.h / 2.0, size, fg, Align::Center, true);
        self.pressed(r)
    }

    /// A slider from 0 to 1.
    pub fn slider(&mut self, id_label: &str, value: f32, r: Rect) -> f32 {
        let id = id_of(&("slider", id_label));
        let track = Rect::new(r.x, r.y + r.h / 2.0 - 3.0 * self.u, r.w, 6.0 * self.u);
        rounded(track, track.h / 2.0, rgb(52, 66, 84));
        rounded(Rect::new(track.x, track.y, track.w * value, track.h), track.h / 2.0, ACCENT);
        let kx = r.x + r.w * value;
        let hover = self.hover(Rect::new(r.x - 10.0, r.y, r.w + 20.0, r.h));
        if hover && self.clicked {
            self.drag = Some((id, 0.0, 0.0));
            self.clicked = false;
        }
        let dragging = matches!(self.drag, Some((d, _, _)) if d == id);
        if hover || dragging {
            self.hand = true;
        }
        let grow = self.anim(id, if hover || dragging { 1.0 } else { 0.0 }, 18.0);
        draw_circle(kx, r.y + r.h / 2.0, (9.0 + 3.0 * grow) * self.u, WHITE);
        draw_circle(kx, r.y + r.h / 2.0, (5.0 + 1.0 * grow) * self.u, ACCENT_DARK);
        if dragging {
            ((self.mouse.x - r.x) / r.w).clamp(0.0, 1.0)
        } else {
            value
        }
    }

    /// A one-line text box. Returns true when Enter is pressed in it.
    pub fn text_input(&mut self, id_label: &str, value: &mut String, r: Rect, placeholder: &str, secret: bool,
                      max_len: usize) -> bool {
        let id = id_of(&("input", id_label));
        let focused = self.focus == Some(id);
        let hover = self.hover(r);
        if hover {
            self.hand = true;
        }
        if self.input && self.clicked {
            if hover {
                self.focus = Some(id);
                self.caret_at = self.time;
                self.clicked = false;
            } else if focused {
                self.focus = None;
            }
        }
        let focused = self.focus == Some(id);
        let f = self.anim(id, if focused { 1.0 } else { 0.0 }, 18.0);
        let (fill, _, border) = self.theme_card();
        let acc = self.theme_accent();
        let well = darken(fill, 0.42);
        rounded(r, 10.0 * self.u, mix(well, darken(fill, 0.25), f));
        rounded_outline(r, 10.0 * self.u, 1.0 + f, mix(alpha(border, 0.8), acc, f));
        let mut entered = false;
        if focused && self.input {
            for c in self.chars.clone() {
                if value.chars().count() < max_len {
                    value.push(c);
                    self.caret_at = self.time;
                }
            }
            if self.key(KeyCode::Backspace) {
                value.pop();
                self.caret_at = self.time;
            }
            if is_key_down(KeyCode::Backspace) && self.time - self.caret_at > 0.45 {
                value.pop(); // (held down: keeps deleting)
            }
            if self.key(KeyCode::Enter) || self.key(KeyCode::KpEnter) {
                entered = true;
            }
            if self.key(KeyCode::Escape) || self.key(KeyCode::Tab) {
                self.focus = None;
            }
        }
        let size = (r.h / self.u * 0.42).clamp(11.0, 20.0);
        let shown: String = if secret { "•".repeat(value.chars().count()) } else { value.clone() };
        let pad = 12.0 * self.u;
        let cy = r.y + r.h / 2.0;
        if shown.is_empty() && !focused {
            self.text(placeholder, r.x + pad, cy, size, FAINT, Align::Left, false);
        } else {
            // show the end of long text
            let mut start = 0;
            let chars: Vec<char> = shown.chars().collect();
            while start < chars.len()
                && self.measure(&chars[start..].iter().collect::<String>(), size, false) > r.w - pad * 2.5
            {
                start += 1;
            }
            let vis: String = chars[start..].iter().collect();
            let w = self.text(&vis, r.x + pad, cy, size, INK, Align::Left, false);
            if focused && ((self.time - self.caret_at) * 2.0) as i64 % 2 == 0 {
                draw_rectangle(r.x + pad + w + 2.0, cy - size * self.u * 0.55, 2.0, size * self.u * 1.1, ACCENT);
            }
        }
        entered
    }

    /// A number box: - and + buttons (hold to keep going) around the number, which can
    /// also be clicked and typed. Returns the new value, kept between min and max.
    pub fn stepper(&mut self, key: &str, value: i32, min: i32, max: i32, r: Rect) -> i32 {
        let id = id_of(&("stepper", key));
        let u = self.u;
        let bw = r.h;
        let (fill, hi, border) = self.theme_card();
        rounded(r, 10.0 * u, darken(fill, 0.42));
        rounded_outline(r, 10.0 * u, 1.0, alpha(border, 0.8));
        let mut v = value;
        // the buttons
        for (k, (label, delta)) in [("-", -1), ("+", 1)].into_iter().enumerate() {
            let br = Rect::new(if k == 0 { r.x } else { r.x + r.w - bw }, r.y, bw, r.h);
            let bid = id ^ (k as u64 + 1) * 7919;
            let hover = self.hover(br);
            let at_end = (delta < 0 && v <= min) || (delta > 0 && v >= max);
            if hover && !at_end {
                self.hand = true;
            }
            let h = self.anim(bid, if hover && !at_end { 1.0 } else { 0.0 }, 18.0);
            let inner = Rect::new(br.x + 4.0 * u, br.y + 4.0 * u, br.w - 8.0 * u, br.h - 8.0 * u);
            rounded(inner, 8.0 * u, mix(hi, lighten(hi, 0.15), h));
            let col = if at_end { FAINT } else { INK };
            let cx = inner.x + inner.w / 2.0;
            let cy = inner.y + inner.h / 2.0;
            let arm = inner.h * 0.22;
            draw_line(cx - arm, cy, cx + arm, cy, 2.5 * u, col);
            if label == "+" {
                draw_line(cx, cy - arm, cx, cy + arm, 2.5 * u, col);
            }
            // a click steps once; holding it down keeps stepping, faster after a while
            if self.input && hover && self.clicked && !at_end {
                self.clicked = false;
                v += delta;
                self.held.insert(bid, self.time);
            } else if let Some(&since) = self.held.get(&bid) {
                if self.down && hover && !at_end {
                    let t = self.time - since;
                    if t > 0.4 {
                        let rate = if t > 2.0 { 0.02 } else { 0.06 };
                        let steps = ((t - 0.4) / rate) as i64 - ((t - 0.4 - self.dt as f64) / rate).max(0.0) as i64;
                        // (the longer it's held, the bigger the jumps, for big numbers)
                        let jump = if t > 7.0 { 500 } else if t > 5.0 { 50 } else if t > 3.5 { 5 } else { 1 };
                        v = v.saturating_add(delta * steps.max(0) as i32 * jump);
                    }
                } else {
                    self.held.remove(&bid);
                }
            }
        }
        // the number: click it to type one
        let mid = Rect::new(r.x + bw, r.y, r.w - 2.0 * bw, r.h);
        let size = (r.h / u * 0.44).clamp(12.0, 22.0);
        let typing = self.focus == Some(id);
        if self.input && self.clicked && self.hover(mid) && !typing {
            self.clicked = false;
            self.focus = Some(id);
            self.edits.insert(id, String::new());
            self.caret_at = self.time;
        }
        if self.focus == Some(id) {
            let clicked_away = self.input && self.clicked && !self.hover(mid);
            let buf = self.edits.entry(id).or_default();
            for c in self.chars.clone() {
                if c.is_ascii_digit() && buf.len() < 7 {
                    buf.push(c);
                }
            }
            if self.keys.contains(&KeyCode::Backspace) {
                buf.pop();
            }
            let done = self.keys.contains(&KeyCode::Enter) || self.keys.contains(&KeyCode::KpEnter)
                || self.keys.contains(&KeyCode::Tab) || self.keys.contains(&KeyCode::Escape)
                || clicked_away;
            let shown = buf.clone();
            rounded_outline(r, 10.0 * u, 2.0, ACCENT);
            let w = self.text(if shown.is_empty() { "" } else { &shown }, mid.x + mid.w / 2.0, mid.y + mid.h / 2.0, size, INK, Align::Center, true);
            if ((self.time - self.caret_at) * 2.0) as i64 % 2 == 0 {
                let cx = mid.x + mid.w / 2.0 + w / 2.0 + 2.0;
                draw_rectangle(cx, mid.y + mid.h * 0.25, 2.0, mid.h * 0.5, ACCENT);
            }
            if done {
                if let Ok(n) = shown.parse::<i32>() {
                    if !self.keys.contains(&KeyCode::Escape) {
                        v = n;
                    }
                }
                self.focus = None;
                self.edits.remove(&id);
            }
        } else {
            let hover = self.hover(mid);
            if hover {
                self.hand = true;
            }
            self.text(&value.to_string(), mid.x + mid.w / 2.0, mid.y + mid.h / 2.0, size, if hover { WHITE } else { INK }, Align::Center, true);
        }
        v.clamp(min, max)
    }

    // ---- scrolling

    /// Starts a clipped, scrollable area. Returns the scroll offset (pixels) to subtract
    /// from content positions. Finish with `end_scroll`.
    pub fn begin_scroll(&mut self, key: &str, r: Rect, content_h: f32) -> f32 {
        let id = id_of(&("scroll", key));
        let max = (content_h - r.h).max(0.0);
        let hover = self.hover(r);
        let mut target = *self.scrolls.get(&id).unwrap_or(&0.0);
        if hover && self.wheel != 0.0 {
            target -= self.wheel * 60.0 * self.u;
        }
        // drag to scroll (touch screens)
        if hover && self.clicked && self.drag.is_none() {
            self.drag = Some((id, self.mouse.y, target));
        }
        if let Some((d, y0, t0)) = self.drag {
            if d == id && self.down {
                let moved = self.mouse.y - y0;
                if moved.abs() > 6.0 * self.u {
                    target = t0 - moved;
                }
            }
        }
        target = target.clamp(0.0, max);
        self.scrolls.insert(id, target);
        let shown = self.anim(id ^ 99, target, 20.0);
        self.push_clip(r);
        if max > 0.0 {
            // scroll bar
            let bar_h = (r.h * r.h / content_h).max(30.0 * self.u);
            let y = r.y + (r.h - bar_h) * (shown / max);
            rounded(Rect::new(r.x + r.w - 5.0 * self.u, y, 4.0 * self.u, bar_h), 2.0 * self.u, alpha(WHITE, 0.18));
        }
        shown
    }

    pub fn end_scroll(&mut self) {
        self.pop_clip();
    }

    /// Scroll an area all the way down (it's kept in range next time it's drawn).
    pub fn scroll_to_end(&mut self, key: &str) {
        let id = id_of(&("scroll", key));
        self.scrolls.insert(id, f32::MAX / 4.0);
    }

    pub fn reset_scroll(&mut self, key: &str) {
        let id = id_of(&("scroll", key));
        self.scrolls.remove(&id);
        self.anims.remove(&(id ^ 99));
    }

    pub fn push_clip(&mut self, r: Rect) {
        let r = match self.clip_stack.last() {
            Some(c) => intersect(*c, r),
            None => r,
        };
        self.clip_stack.push(r);
        set_clip(Some(r));
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
        set_clip(self.clip_stack.last().copied());
    }

    /// Is a row on screen (inside the current clip)? Saves drawing rows nobody can see.
    pub fn visible(&self, r: Rect) -> bool {
        self.clip_stack.last().is_none_or(|c| c.overlaps(&r))
    }

    fn draw_toasts(&mut self) {
        let mut y = self.h - 24.0 * self.u;
        let now = self.time;
        for t in self.toasts.iter().rev() {
            let age = (now - t.born) as f32;
            let left = (t.until - now) as f32;
            let a = (age * 6.0).min(1.0).min(left * 3.0).clamp(0.0, 1.0);
            let size = 16.0;
            let w = self.measure(&t.text, size, true) + 48.0 * self.u;
            let h = 42.0 * self.u;
            let slide = (1.0 - (age * 6.0).min(1.0)) * 20.0 * self.u;
            let r = Rect::new(self.w / 2.0 - w / 2.0, y - h + slide, w, h);
            self.shadow(r, h / 2.0, a);
            rounded(r, h / 2.0, alpha(rgb(22, 31, 43), 0.97 * a));
            rounded_outline(r, h / 2.0, 1.5, alpha(t.color, a));
            draw_circle(r.x + 20.0 * self.u, r.y + h / 2.0, 5.0 * self.u, alpha(t.color, a));
            self.text(&t.text, r.x + 32.0 * self.u, r.y + h / 2.0, size, alpha(INK, a), Align::Left, true);
            y -= h + 8.0 * self.u;
        }
    }
}

/// The sizes (in logical pixels, about 9% apart) text is rasterised at; anything
/// in between is drawn from the nearest one, scaled a little. Each has its own font,
/// so its own texture atlas.
///
/// macroquad keeps every glyph a font has drawn in one atlas, packed in rows as tall
/// as their tallest glyph, and doubles it (repacking in no particular order) when it
/// fills. One atlas per font, drawn at whatever size the window called for, mixed
/// small glyphs into tall rows and grew with every resize: up to 8192x8192 textures
/// (256 MB) that weaker GPUs, like Chromebooks', can't make, and the game went black.
const TEXT_SIZES: [u16; 30] = [6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 26, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 72, 80, 88, 96];
/// The biggest glyphs rasterised, in screen pixels: bigger text is these, scaled up.
const MAX_RASTER_PX: f32 = 96.0;

/// The font size to draw text `want` logical pixels tall at, and the scale to draw it with.
pub fn raster_size(want: f32) -> (u16, f32) {
    let want = want.max(6.0);
    let dpi = screen_dpi_scale();
    let best = TEXT_SIZES
        .iter()
        .copied()
        .enumerate()
        .filter(|&(i, l)| i == 0 || (l as f32 * dpi).ceil() <= MAX_RASTER_PX)
        .map(|(_, l)| l)
        .min_by(|a, b| (want / *a as f32).ln().abs().total_cmp(&(want / *b as f32).ln().abs()))
        .unwrap();
    (best, want / best as f32)
}

/// Put every glyph the UI uses into a font's texture atlas up front, at the one
/// size it's drawn at.
///
/// macroquad moves glyphs around when an atlas fills up and has to grow, which
/// scrambles text drawn earlier in that frame (and, it turns out, later frames
/// too). Caching everything first means it grows before anything is drawn.
fn warm_font(font: &Font, px: u16) {
    let chars: Vec<char> = (32u8..127).map(|c| c as char).chain("•·–—…×✓".chars()).collect();
    // (in screen pixels, as draw_text_ex asks for them)
    font.populate_font_cache(&chars, (px as f32 * screen_dpi_scale()).ceil() as u16);
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let r = (a.x + a.w).min(b.x + b.w);
    let bt = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (r - x).max(0.0), (bt - y).max(0.0))
}

/// Only draw inside `r` (None: everywhere). Flushes what's been drawn so far.
pub fn set_clip(r: Option<Rect>) {
    let mut gl = unsafe { get_internal_gl() };
    gl.flush();
    match r {
        // (in physical pixels, from the top left)
        Some(r) => {
            let dpi = screen_dpi_scale();
            gl.quad_gl.scissor(Some((
                (r.x * dpi) as i32,
                (r.y * dpi) as i32,
                (r.w * dpi).max(0.0) as i32,
                (r.h * dpi).max(0.0) as i32,
            )));
        }
        None => gl.quad_gl.scissor(None),
    }
}

// ---- drawing helpers

pub fn rounded(r: Rect, radius: f32, c: Color) {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    if rad < 0.5 {
        draw_rectangle(r.x, r.y, r.w, r.h, c);
        return;
    }
    if c.a >= 0.999 {
        draw_rectangle(r.x + rad, r.y, r.w - 2.0 * rad, r.h, c);
        draw_rectangle(r.x, r.y + rad, rad, r.h - 2.0 * rad, c);
        draw_rectangle(r.x + r.w - rad, r.y + rad, rad, r.h - 2.0 * rad, c);
        for (cx, cy) in [(r.x + rad, r.y + rad), (r.x + r.w - rad, r.y + rad), (r.x + rad, r.y + r.h - rad),
                         (r.x + r.w - rad, r.y + r.h - rad)] {
            draw_circle(cx, cy, rad, c);
        }
        return;
    }
    // Translucent: one triangle fan, so nothing is drawn twice.
    let pts = rounded_points(r, rad);
    let center = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        draw_triangle(center, a, b, c);
    }
}

fn rounded_points(r: Rect, rad: f32) -> Vec<Vec2> {
    let seg = ((rad / 2.0) as usize).clamp(4, 12);
    let mut pts = Vec::with_capacity(seg * 4 + 4);
    let corners = [
        (r.x + r.w - rad, r.y + r.h - rad, 0.0f32),
        (r.x + rad, r.y + r.h - rad, 90.0),
        (r.x + rad, r.y + rad, 180.0),
        (r.x + r.w - rad, r.y + rad, 270.0),
    ];
    for (cx, cy, start) in corners {
        for k in 0..=seg {
            let a = (start + 90.0 * k as f32 / seg as f32).to_radians();
            pts.push(vec2(cx + rad * a.cos(), cy + rad * a.sin()));
        }
    }
    pts
}

pub fn rounded_outline(r: Rect, radius: f32, thickness: f32, c: Color) {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let pts = rounded_points(r, rad);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        draw_line(a.x, a.y, b.x, b.y, thickness, c);
    }
}

pub fn progress(r: Rect, frac: f32, c: Color) {
    rounded(r, r.h / 2.0, rgb(44, 58, 76));
    let w = (r.w * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { r.h } else { 0.0 });
    if w > 0.0 {
        rounded(Rect::new(r.x, r.y, w, r.h), r.h / 2.0, c);
        rounded(Rect::new(r.x + 2.0, r.y + 1.0, (w - 4.0).max(0.0), r.h * 0.4), r.h * 0.2, alpha(WHITE, 0.2));
    }
}

/// Simple vector icons, drawn with shapes so they're sharp at any size.
pub fn draw_icon(name: &str, x: f32, y: f32, size: f32, c: Color) {
    let s = size / 2.0;
    let t = (size * 0.1).max(1.5);
    match name {
        "play" => draw_triangle(vec2(x - s * 0.45, y - s * 0.6), vec2(x - s * 0.45, y + s * 0.6), vec2(x + s * 0.6, y), c),
        "trophy" => {
            rounded(Rect::new(x - s * 0.55, y - s * 0.75, s * 1.1, s * 0.8), s * 0.35, c);
            draw_rectangle(x - s * 0.12, y, s * 0.24, s * 0.45, c);
            rounded(Rect::new(x - s * 0.45, y + s * 0.42, s * 0.9, s * 0.28), s * 0.1, c);
            draw_circle_lines(x - s * 0.62, y - s * 0.38, s * 0.25, t * 0.8, c);
            draw_circle_lines(x + s * 0.62, y - s * 0.38, s * 0.25, t * 0.8, c);
        }
        "user" => {
            draw_circle(x, y - s * 0.32, s * 0.36, c);
            rounded(Rect::new(x - s * 0.7, y + s * 0.15, s * 1.4, s * 0.65), s * 0.32, c);
        }
        "users" => {
            draw_circle(x - s * 0.32, y - s * 0.3, s * 0.3, c);
            draw_circle(x + s * 0.38, y - s * 0.22, s * 0.26, alpha(c, 0.8));
            rounded(Rect::new(x - s * 0.85, y + s * 0.1, s * 1.1, s * 0.6), s * 0.28, c);
            rounded(Rect::new(x + s * 0.05, y + s * 0.15, s * 0.8, s * 0.5), s * 0.24, alpha(c, 0.8));
        }
        "cart" | "store" => {
            draw_line(x - s * 0.8, y - s * 0.6, x - s * 0.55, y - s * 0.6, t, c);
            draw_triangle(vec2(x - s * 0.55, y - s * 0.45), vec2(x + s * 0.75, y - s * 0.45), vec2(x + s * 0.5, y + s * 0.2), c);
            draw_triangle(vec2(x - s * 0.55, y - s * 0.45), vec2(x - s * 0.35, y + s * 0.2), vec2(x + s * 0.5, y + s * 0.2), c);
            draw_circle(x - s * 0.3, y + s * 0.55, s * 0.15, c);
            draw_circle(x + s * 0.4, y + s * 0.55, s * 0.15, c);
        }
        "gear" => {
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::PI / 4.0;
                draw_line(x, y, x + a.cos() * s * 0.85, y + a.sin() * s * 0.85, s * 0.28, c);
            }
            draw_circle(x, y, s * 0.6, c);
            draw_circle(x, y, s * 0.25, BLACK.with_alpha(0.0));
            draw_circle_lines(x, y, s * 0.22, t, darken(c, 0.6));
        }
        "bolt" => {
            draw_triangle(vec2(x + s * 0.2, y - s * 0.85), vec2(x - s * 0.5, y + s * 0.1), vec2(x + s * 0.05, y + s * 0.05), c);
            draw_triangle(vec2(x - s * 0.15, y - s * 0.05), vec2(x + s * 0.5, y - s * 0.1), vec2(x - s * 0.2, y + s * 0.85), c);
        }
        "globe" => {
            draw_circle_lines(x, y, s * 0.78, t, c);
            draw_line(x - s * 0.78, y, x + s * 0.78, y, t * 0.8, c);
            draw_ellipse_lines(x, y, s * 0.35, s * 0.78, 0.0, t * 0.8, c);
        }
        "star" => star(x, y, s * 0.9, s * 0.4, c),
        "gift" | "box" => {
            rounded(Rect::new(x - s * 0.75, y - s * 0.25, s * 1.5, s * 1.0), s * 0.12, c);
            rounded(Rect::new(x - s * 0.85, y - s * 0.55, s * 1.7, s * 0.38), s * 0.1, c);
            draw_rectangle(x - s * 0.1, y - s * 0.55, s * 0.2, s * 1.3, darken(c, 0.35));
            draw_circle(x - s * 0.25, y - s * 0.7, s * 0.2, c);
            draw_circle(x + s * 0.25, y - s * 0.7, s * 0.2, c);
        }
        "calendar" => {
            rounded(Rect::new(x - s * 0.75, y - s * 0.6, s * 1.5, s * 1.4), s * 0.18, c);
            draw_rectangle(x - s * 0.75, y - s * 0.3, s * 1.5, s * 0.12, darken(c, 0.5));
            for (dx, dy) in [(-0.35, 0.1), (0.0, 0.1), (0.35, 0.1), (-0.35, 0.45), (0.0, 0.45)] {
                draw_rectangle(x + s * dx - s * 0.1, y + s * dy - s * 0.08, s * 0.2, s * 0.16, darken(c, 0.5));
            }
        }
        "back" => {
            draw_line(x + s * 0.2, y - s * 0.6, x - s * 0.4, y, t * 1.3, c);
            draw_line(x - s * 0.4, y, x + s * 0.2, y + s * 0.6, t * 1.3, c);
        }
        "x" | "close" => {
            draw_line(x - s * 0.5, y - s * 0.5, x + s * 0.5, y + s * 0.5, t * 1.3, c);
            draw_line(x + s * 0.5, y - s * 0.5, x - s * 0.5, y + s * 0.5, t * 1.3, c);
        }
        "check" => {
            draw_line(x - s * 0.55, y, x - s * 0.15, y + s * 0.45, t * 1.4, c);
            draw_line(x - s * 0.15, y + s * 0.45, x + s * 0.6, y - s * 0.45, t * 1.4, c);
        }
        "chat" => {
            rounded(Rect::new(x - s * 0.8, y - s * 0.65, s * 1.6, s * 1.05), s * 0.3, c);
            draw_triangle(vec2(x - s * 0.4, y + s * 0.35), vec2(x - s * 0.05, y + s * 0.35), vec2(x - s * 0.5, y + s * 0.8), c);
        }
        "lock" => {
            draw_circle_lines(x, y - s * 0.2, s * 0.4, t * 1.2, c);
            rounded(Rect::new(x - s * 0.6, y - s * 0.15, s * 1.2, s * 0.9), s * 0.15, c);
        }
        "search" => {
            draw_circle_lines(x - s * 0.15, y - s * 0.15, s * 0.5, t * 1.2, c);
            draw_line(x + s * 0.2, y + s * 0.2, x + s * 0.7, y + s * 0.7, t * 1.6, c);
        }
        "coin" => {
            // always gold, with a dark rim so it shows on gold buttons too
            let _ = c;
            draw_circle(x, y, s * 0.82, rgb(150, 98, 8));
            draw_circle(x, y, s * 0.68, rgb(255, 205, 60));
            draw_circle_lines(x, y, s * 0.48, t * 0.8, rgb(214, 150, 20));
            draw_rectangle(x - s * 0.09, y - s * 0.3, s * 0.18, s * 0.6, rgb(214, 150, 20));
        }
        "crown" => {
            draw_triangle(vec2(x - s * 0.8, y + s * 0.4), vec2(x - s * 0.8, y - s * 0.5), vec2(x - s * 0.2, y + s * 0.1), c);
            draw_triangle(vec2(x - s * 0.5, y + s * 0.4), vec2(x, y - s * 0.7), vec2(x + s * 0.5, y + s * 0.4), c);
            draw_triangle(vec2(x + s * 0.8, y + s * 0.4), vec2(x + s * 0.8, y - s * 0.5), vec2(x + s * 0.2, y + s * 0.1), c);
            draw_rectangle(x - s * 0.8, y + s * 0.3, s * 1.6, s * 0.3, c);
        }
        "palette" => {
            draw_circle(x, y, s * 0.8, c);
            for (dx, dy, col) in [(-0.35, -0.3, C_RED), (0.1, -0.45, C_GOLD), (0.45, -0.1, C_BLUE), (-0.4, 0.15, ACCENT)] {
                draw_circle(x + s * dx, y + s * dy, s * 0.15, col);
            }
            draw_circle(x + s * 0.25, y + s * 0.35, s * 0.18, darken(c, 0.5));
        }
        "market" | "tag" => {
            draw_triangle(vec2(x - s * 0.75, y - s * 0.75), vec2(x + s * 0.1, y - s * 0.75), vec2(x + s * 0.75, y - s * 0.1), c);
            draw_triangle(vec2(x - s * 0.75, y - s * 0.75), vec2(x + s * 0.75, y - s * 0.1), vec2(x - s * 0.1, y + s * 0.75), c);
            draw_triangle(vec2(x - s * 0.75, y - s * 0.75), vec2(x - s * 0.1, y + s * 0.75), vec2(x - s * 0.75, y + s * 0.1), c);
            draw_circle(x - s * 0.35, y - s * 0.35, s * 0.14, darken(c, 0.6));
        }
        "speed" | "timer" => {
            draw_circle_lines(x, y + s * 0.1, s * 0.7, t * 1.2, c);
            draw_rectangle(x - s * 0.15, y - s * 0.9, s * 0.3, s * 0.18, c);
            draw_line(x, y + s * 0.1, x + s * 0.35, y - s * 0.25, t * 1.2, c);
        }
        "plus" => {
            draw_line(x - s * 0.6, y, x + s * 0.6, y, t * 1.4, c);
            draw_line(x, y - s * 0.6, x, y + s * 0.6, t * 1.4, c);
        }
        "cube" => {
            let p = |a: f32, b: f32| vec2(x + s * a, y + s * b);
            draw_triangle(p(0.0, -0.8), p(0.75, -0.4), p(0.0, 0.0), lighten(c, 0.2));
            draw_triangle(p(0.0, -0.8), p(-0.75, -0.4), p(0.0, 0.0), lighten(c, 0.2));
            draw_triangle(p(-0.75, -0.4), p(0.0, 0.0), p(-0.75, 0.4), c);
            draw_triangle(p(0.0, 0.0), p(-0.75, 0.4), p(0.0, 0.8), c);
            draw_triangle(p(0.75, -0.4), p(0.0, 0.0), p(0.75, 0.4), darken(c, 0.25));
            draw_triangle(p(0.0, 0.0), p(0.75, 0.4), p(0.0, 0.8), darken(c, 0.25));
        }
        "snake" => {
            for k in 0..5 {
                let a = k as f32 * 0.9;
                draw_circle(x - s * 0.6 + k as f32 * s * 0.3, y + a.sin() * s * 0.25, s * 0.22, c);
            }
        }
        "door" | "logout" => {
            rounded(Rect::new(x - s * 0.7, y - s * 0.8, s * 0.9, s * 1.6), s * 0.1, c);
            draw_line(x + s * 0.1, y, x + s * 0.8, y, t * 1.3, c);
            draw_line(x + s * 0.5, y - s * 0.3, x + s * 0.8, y, t * 1.3, c);
            draw_line(x + s * 0.5, y + s * 0.3, x + s * 0.8, y, t * 1.3, c);
        }
        "bank" => {
            // Classic temple-style bank roof, pillars, and base
            draw_triangle(vec2(x, y - s * 0.85), vec2(x - s * 0.85, y - s * 0.28), vec2(x + s * 0.85, y - s * 0.28), c);
            for dx in [-0.52f32, 0.0, 0.52] {
                draw_rectangle(x + s * dx - s * 0.11, y - s * 0.2, s * 0.22, s * 0.72, c);
            }
            rounded(Rect::new(x - s * 0.85, y + s * 0.52, s * 1.7, s * 0.26), s * 0.08, c);
        }
        "blocks" => {
            // Interlocking Scratch-style code blocks
            rounded(Rect::new(x - s * 0.8, y - s * 0.72, s * 1.35, s * 0.52), s * 0.14, c);
            rounded(Rect::new(x - s * 0.55, y - s * 0.12, s * 1.35, s * 0.48), s * 0.14, lighten(c, 0.18));
            rounded(Rect::new(x - s * 0.8, y + s * 0.42, s * 1.15, s * 0.38), s * 0.12, darken(c, 0.12));
        }
        "casino" => {
            // Playing card + poker chip emblem
            rounded(Rect::new(x - s * 0.76, y - s * 0.82, s * 1.04, s * 1.38), s * 0.16, c);
            draw_poly(x - s * 0.24, y - s * 0.14, 4, s * 0.28, 0.0, darken(c, 0.45));
            let cx = x + s * 0.44;
            let cy = y + s * 0.34;
            draw_circle(cx, cy, s * 0.46, lighten(c, 0.22));
            draw_circle_lines(cx, cy, s * 0.36, (t * 0.9).max(1.5), darken(c, 0.35));
            draw_circle(cx, cy, s * 0.18, darken(c, 0.25));
        }
        _ => draw_circle(x, y, s * 0.5, c),
    }
}

/// A soft round glow (many faint circles, brightest in the middle).
pub fn glow(x: f32, y: f32, r: f32, c: Color, strength: f32) {
    for k in 0..14 {
        let t = 1.0 - k as f32 / 14.0;
        draw_circle(x, y, r * t, alpha(c, 0.022 * strength));
    }
}

pub fn star(x: f32, y: f32, outer: f32, inner: f32, c: Color) {
    let center = vec2(x, y);
    let mut pts = Vec::new();
    for k in 0..10 {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        let r = if k % 2 == 0 { outer } else { inner };
        pts.push(vec2(x + a.cos() * r, y + a.sin() * r));
    }
    for k in 0..10 {
        draw_triangle(center, pts[k], pts[(k + 1) % 10], c);
    }
}

/// A rarity tag like "LEGENDARY".
pub fn rarity_tag(ui: &Ui, rarity_name: &str, color: Color, x: f32, y: f32, size: f32) -> f32 {
    let label = rarity_name.to_uppercase();
    let w = ui.measure(&label, size, true) + 14.0 * ui.u;
    let h = size * ui.u * 1.5;
    rounded(Rect::new(x, y - h / 2.0, w, h), h / 2.0, alpha(color, 0.22));
    ui.text(&label, x + w / 2.0, y, size, lighten(color, 0.15), Align::Center, true);
    w
}
