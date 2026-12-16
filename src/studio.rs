//! OpenSnake Studio: Scratch-style declarative block AST, PNG sprite & custom synth
//! sound asset libraries, movement modes, painted worlds, NPCs, branching dialogue,
//! custom functions, RPG inventory/flags, and bounded runtime engine.

use crate::cosmetics::{hex, skin_outline, Skin};
use crate::pyrandom::PyRandom;
use crate::render::{body_color, draw_fruit, dunce_cap, mod_badge, poison_fruit, shield_icon, slayer_visor, BoardColors, PORTAL_COLORS};
use crate::screens_social::{decode_b64, encode_b64};
use crate::ui::{alpha, darken, mix, rgb, rgbt, rounded, rounded_outline, Align, Ui, ACCENT, CARD_HI, C_BLUE, C_GOLD, INK};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

pub const VALID_TAGS: &[&str] = &[
    "arcade", "survival", "puzzle", "chaos", "speed", "bots", "maze", "classic",
    "rpg", "adventure", "shooter",
];
pub const VALID_THEMES: &[&str] = &["pack", "neon", "forest", "lava", "ice", "retro", "void"];
pub const VALID_MOVE_MODES: &[&str] = &["snake", "step", "free", "bounce", "car"];
pub const VALID_TILES: &[&str] = &["floor", "grass", "water", "lava", "ice", "path", "sand"];
pub const VALID_SPRITE_ROLES: &[&str] = &["any", "snake_head", "snake_body", "food", "npc", "wall", "tile", "portrait"];
pub const VALID_WAVES: &[&str] = &["sine", "square", "triangle", "saw", "noise"];
pub const VALID_NPC_BEHAVIORS: &[&str] = &["idle", "wander", "patrol", "follow", "flee", "chase"];
pub const VALID_NPC_MOVES: &[&str] = &["up", "down", "left", "right", "random", "toward_player", "away_player"];
pub const VALID_PROJ_TARGETS: &[&str] = &["any", "npc", "bot", "wall"];
pub const VALID_FOODS: &[&str] = &["any", "apple", "golden", "poison", "boost"];
pub const VALID_HITS: &[&str] = &["wall", "bomb", "self", "edge", "bot", "npc"];
pub const VALID_KEYS: &[&str] = &["space", "e", "enter", "q", "shift", "w", "a", "s", "d", "up", "down", "left", "right", "1", "2", "3"];
pub const VALID_DIRS: &[&str] = &["up", "down", "left", "right", "random"];
pub const VALID_OBJECTS: &[&str] = &["apple", "golden", "poison", "boost", "bomb", "wall", "portal"];
pub const VALID_CLEAR: &[&str] = &["all", "food", "walls", "bombs", "portals", "bots", "npcs", "projectiles"];
pub const VALID_COUNT: &[&str] = &["food", "walls", "bombs", "portals", "bots", "npcs"];
pub const VALID_SOUNDS: &[&str] = &["eat", "powerup", "boom", "win", "lose", "portal", "beep"];
pub const VALID_CMPS: &[&str] = &[">", "<", ">=", "<=", "=="];
pub const VALID_AI: &[&str] = &["easy", "aggressive"];
pub const VALID_CONDS: &[&str] = &[
    "score_cmp", "length_cmp", "time_cmp", "var_cmp", "chance", "count_cmp", "has_shield",
    "has_flag", "has_item", "npc_exists", "near_npc",
];
pub const COLOR_SWATCHES: &[&str] = &[
    "#22c55e", "#38bdf8", "#f97316", "#a855f7", "#eab308", "#ef4444", "#ec4899", "#14b8a6",
    "#ffffff", "#cbd5e1", "#64748b", "#1e293b", "#7c2d12", "#f5d0a9", "#84cc16", "#6366f1",
];

pub const MAX_SCRIPTS: usize = 40;
pub const MAX_BLOCKS: usize = 400;
pub const MAX_SPRITES: usize = 24;
pub const MAX_SOUNDS: usize = 24;
pub const MAX_SPRITE_BYTES: usize = 48 * 1024;
const STEP_BUDGET: usize = 400;

// ---- Pure-Rust RGBA PNG Encoder & Validator (zero extra dependencies!)

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + byte as u32) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

fn png_chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_in = Vec::with_capacity(4 + data.len());
    crc_in.extend_from_slice(tag);
    crc_in.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
    out
}

/// Encode an RGBA8 pixel buffer (`w * h * 4` bytes) into a standard PNG byte vector.
pub fn encode_rgba_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0); // filter type 0 (None)
        let row_start = y * w as usize * 4;
        raw.extend_from_slice(&rgba[row_start..row_start + w as usize * 4]);
    }
    // Wrap raw scanlines in a valid zlib stream using uncompressed DEFLATE stored blocks
    let mut z = Vec::with_capacity(raw.len() + 32);
    z.push(0x78);
    z.push(0x01);
    let mut pos = 0;
    while pos < raw.len() {
        let len = (raw.len() - pos).min(65535);
        let final_blk = if pos + len >= raw.len() { 1u8 } else { 0u8 };
        z.push(final_blk);
        let l16 = len as u16;
        z.extend_from_slice(&l16.to_le_bytes());
        z.extend_from_slice(&(!l16).to_le_bytes());
        z.extend_from_slice(&raw[pos..pos + len]);
        pos += len;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA

    let mut out = Vec::with_capacity(64 + z.len());
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    out.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    out.extend_from_slice(&png_chunk(b"IDAT", &z));
    out.extend_from_slice(&png_chunk(b"IEND", &[]));
    out
}

/// Validate a PNG file's header, size (<= 48 KB), and dimensions (<= 128x128).
pub fn validate_png_bytes(bytes: &[u8]) -> Result<(u32, u32), &'static str> {
    if bytes.len() > MAX_SPRITE_BYTES {
        return Err("PNG exceeds 48 KB limit.");
    }
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || &bytes[12..16] != b"IHDR" {
        return Err("Not a valid PNG image.");
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 || w > 128 || h > 128 {
        return Err("PNG dimensions must be at most 128x128.");
    }
    Ok((w, h))
}

/// Resize any decoded PNG/image bytes to fit cleanly within 64x64 and return base64 PNG.
pub fn import_image_bytes_as_sprite_png(bytes: &[u8]) -> Result<String, &'static str> {
    if validate_png_bytes(bytes).is_ok() {
        return Ok(encode_b64(bytes));
    }
    let img = Image::from_file_with_format(bytes, Some(ImageFormat::Png))
        .or_else(|_| Image::from_file_with_format(bytes, None))
        .map_err(|_| "Could not decode image file (use a PNG image).")?;
    let (sw, sh) = (img.width() as u32, img.height() as u32);
    if sw == 0 || sh == 0 {
        return Err("Image is empty.");
    }
    let max_dim = 64u32;
    let (dw, dh) = if sw <= max_dim && sh <= max_dim {
        (sw, sh)
    } else if sw >= sh {
        (max_dim, ((sh * max_dim) / sw).max(1))
    } else {
        (((sw * max_dim) / sh).max(1), max_dim)
    };
    let mut rgba = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let sy = (y * sh) / dh;
        for x in 0..dw {
            let sx = (x * sw) / dw;
            let c = img.get_pixel(sx, sy);
            let idx = ((y * dw + x) * 4) as usize;
            rgba[idx] = (c.r * 255.0).round() as u8;
            rgba[idx + 1] = (c.g * 255.0).round() as u8;
            rgba[idx + 2] = (c.b * 255.0).round() as u8;
            rgba[idx + 3] = (c.a * 255.0).round() as u8;
        }
    }
    let png = encode_rgba_png(dw, dh, &rgba);
    validate_png_bytes(&png)?;
    Ok(encode_b64(&png))
}

/// Decode a 16x16 pixel grid from a base64 PNG for editing in the Pixel Sprite Editor.
pub fn decode_png_to_grid16(b64: &str) -> [[Option<[u8; 4]>; 16]; 16] {
    let mut grid = [[None; 16]; 16];
    let Some(bytes) = decode_b64(b64) else { return grid };
    let Ok(img) = Image::from_file_with_format(&bytes, Some(ImageFormat::Png)) else { return grid };
    let (sw, sh) = (img.width() as u32, img.height() as u32);
    if sw == 0 || sh == 0 {
        return grid;
    }
    for y in 0..16 {
        let sy = (y as u32 * sh) / 16;
        for x in 0..16 {
            let sx = (x as u32 * sw) / 16;
            let c = img.get_pixel(sx, sy);
            let a = (c.a * 255.0).round() as u8;
            if a > 12 {
                grid[y][x] = Some([
                    (c.r * 255.0).round() as u8,
                    (c.g * 255.0).round() as u8,
                    (c.b * 255.0).round() as u8,
                    a,
                ]);
            }
        }
    }
    grid
}

pub fn encode_grid16_to_png_b64(grid: &[[Option<[u8; 4]>; 16]; 16]) -> String {
    let mut rgba = vec![0u8; 16 * 16 * 4];
    for y in 0..16 {
        for x in 0..16 {
            if let Some(c) = grid[y][x] {
                let i = (y * 16 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&c);
            }
        }
    }
    encode_b64(&encode_rgba_png(16, 16, &rgba))
}

/// Built-in 16x16 starter pixel stamps for quick sprite creation.
pub fn stamp_grid16(kind: &str) -> [[Option<[u8; 4]>; 16]; 16] {
    let (rows, pal): ([&str; 16], &[(&str, [u8; 4])]) = match kind {
        "hero" => (
            [
                "....gggggggg....",
                "...gGGGGGGGGg...",
                "..gGggggggggGg..",
                "..gGppppppppGg..",
                "..gpWWppppWWpg..",
                "..gpWKppppWKpg..",
                "..gppppppppppg..",
                "...gppprrpppg...",
                "....bbbbbbbb....",
                "...bBBBBBBBBb...",
                "..bBbbYYYYbbBb..",
                "..bbBBBBBBBBbb..",
                "...bbbbbbbbbb...",
                "....bb....bb....",
                "...ddd....ddd...",
                "................",
            ],
            &[
                ("g", [20, 83, 45, 255]), ("G", [34, 197, 94, 255]), ("p", [253, 213, 177, 255]),
                ("W", [255, 255, 255, 255]), ("K", [15, 23, 42, 255]), ("r", [239, 68, 68, 255]),
                ("b", [29, 78, 216, 255]), ("B", [59, 130, 246, 255]), ("Y", [250, 204, 21, 255]),
                ("d", [92, 64, 51, 255]),
            ],
        ),
        "wizard" => (
            [
                ".......pp.......",
                "......pPPp......",
                ".....pPPPPp.....",
                "....pPPYYPPp....",
                "...pPPPPPPPPp...",
                "..pppppppppppp..",
                "...sWWssssWWs...",
                "...sWKssssWKs...",
                "...ssssssssss...",
                "..WWWWWWWWWWWW..",
                "..WwwwwwwwwwwW..",
                "...pPPPPPPPPp...",
                "..pPPYYYYYYPPp..",
                "..pPPPPPPPPPPp..",
                "...pppppppppp...",
                "................",
            ],
            &[
                ("p", [88, 28, 135, 255]), ("P", [168, 85, 247, 255]), ("Y", [250, 204, 21, 255]),
                ("s", [253, 213, 177, 255]), ("W", [241, 245, 249, 255]), ("w", [203, 213, 225, 255]),
                ("K", [15, 23, 42, 255]),
            ],
        ),
        "coin" => (
            [
                "................",
                ".....oooooo.....",
                "...ooYYYYYYoo...",
                "..oYYWWWWWWYYo..",
                "..oYWYYYYYYWYo..",
                ".oYYWYYooYYWYYo.",
                ".oYYWYYooYYWYYo.",
                ".oYYWYYooYYWYYo.",
                ".oYYWYYooYYWYYo.",
                ".oYYWYYooYYWYYo.",
                "..oYWYYYYYYWYo..",
                "..oYYWWWWWWYYo..",
                "...ooYYYYYYoo...",
                ".....oooooo.....",
                "................",
                "................",
            ],
            &[("o", [180, 83, 9, 255]), ("Y", [250, 204, 21, 255]), ("W", [254, 249, 195, 255])],
        ),
        "slime" => (
            [
                "................",
                "................",
                "................",
                ".....cccccc.....",
                "...ccCCCCCCcc...",
                "..cCCWWWWCCCCc..",
                ".cCCWWCCCCCCCCc.",
                ".cCCCCCCCCCCCCc.",
                "cCCCKKCCCCKKCCCc",
                "cCCCKKCCCCKKCCCc",
                "cCCCCCCCCCCCCCCc",
                "cCCCCcCCCCcCCCCc",
                ".cCCCCccccCCCCc.",
                "..cccccccccccc..",
                "................",
                "................",
            ],
            &[("c", [14, 116, 144, 255]), ("C", [56, 189, 248, 255]), ("W", [224, 242, 254, 255]), ("K", [15, 23, 42, 255])],
        ),
        "chest" => (
            [
                "................",
                "................",
                "..dddddddddddd..",
                ".dBBBBBBBBBBBBd.",
                ".dBYYYYYYYYYYBd.",
                ".dBBBBBBBBBBBBd.",
                ".ddddddddddddd..",
                ".dBBBBBYYBBBBBd.",
                ".dBBBBBYYBBBBBd.",
                ".dBBBBBBBBBBBBd.",
                ".dBYYYYYYYYYYBd.",
                ".dBBBBBBBBBBBBd.",
                "..dddddddddddd..",
                "................",
                "................",
                "................",
            ],
            &[("d", [69, 26, 3, 255]), ("B", [180, 83, 9, 255]), ("Y", [250, 204, 21, 255])],
        ),
        _ => (
            [
                ".......cc.......",
                "......cCCc......",
                ".....cCCCCc.....",
                "....cCCWWCCc....",
                "....cCWWWWCc....",
                "...cCCCCCCCCc...",
                "..cCCbbbbbbCCc..",
                ".cCCbBBBBBBbCCc.",
                "cCCcbBBBBBBbcCCc",
                "cC..cCCCCCCc..Cc",
                "....cCccccCc....",
                ".....oOOOOo.....",
                "......oYYo......",
                ".......oo.......",
                "................",
                "................",
            ],
            &[
                ("c", [14, 116, 144, 255]), ("C", [56, 189, 248, 255]), ("W", [224, 242, 254, 255]),
                ("b", [30, 41, 59, 255]), ("B", [99, 102, 241, 255]), ("o", [234, 88, 12, 255]),
                ("O", [249, 115, 22, 255]), ("Y", [250, 204, 21, 255]),
            ],
        ),
    };
    let mut grid = [[None; 16]; 16];
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate().take(16) {
            let s = ch.to_string();
            if let Some((_, c)) = pal.iter().find(|(k, _)| *k == s) {
                grid[y][x] = Some(*c);
            }
        }
    }
    grid
}

/// GPU texture cache for Studio PNG sprites (keyed by content hash so edits update instantly).
fn sprite_tex_cache() -> &'static Mutex<HashMap<u64, Option<Texture2D>>> {
    static C: OnceLock<Mutex<HashMap<u64, Option<Texture2D>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sprite_texture(png_b64: &str) -> Option<Texture2D> {
    if png_b64.is_empty() {
        return None;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    png_b64.hash(&mut h);
    let key = h.finish();
    let mut cache = sprite_tex_cache().lock().unwrap();
    if let Some(found) = cache.get(&key) {
        return found.clone();
    }
    let tex = decode_b64(png_b64).and_then(|bytes| {
        if validate_png_bytes(&bytes).is_err() {
            return None;
        }
        let t = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
        t.set_filter(FilterMode::Nearest);
        Some(t)
    });
    cache.insert(key, tex.clone());
    tex
}

// ---- Declarative Project AST & Asset Library

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioSprite {
    pub id: String,
    pub name: String,
    #[serde(default = "def_any")]
    pub role: String,
    pub png: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioSoundNote {
    #[serde(default = "def_freq")]
    pub freq: f64,
    #[serde(default = "def_dur")]
    pub dur: f64,
    #[serde(default)]
    pub slide: f64,
    #[serde(default = "def_gain")]
    pub gain: f64,
    #[serde(default)]
    pub delay: f64,
}

fn def_freq() -> f64 { 440.0 }
fn def_dur() -> f64 { 0.12 }
fn def_gain() -> f64 { 0.25 }
fn def_any() -> String { "any".into() }
fn def_true() -> bool { true }
fn def_move_mode() -> String { "snake".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioSound {
    pub id: String,
    pub name: String,
    #[serde(default = "def_wave")]
    pub wave: String,
    #[serde(default)]
    pub notes: Vec<StudioSoundNote>,
}

fn def_wave() -> String { "square".into() }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StudioAssets {
    #[serde(default)]
    pub sprites: Vec<StudioSprite>,
    #[serde(default)]
    pub sounds: Vec<StudioSound>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioTilePlacement {
    pub x: i32,
    pub y: i32,
    pub tile: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioObjPlacement {
    pub x: i32,
    pub y: i32,
    pub kind: String,
    #[serde(default)]
    pub sprite: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioNpcDef {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub sprite: String,
    #[serde(default = "def_npc_color")]
    pub color: String,
    #[serde(default = "def_idle")]
    pub behavior: String,
    #[serde(default = "def_true")]
    pub solid: bool,
    #[serde(default = "def_hp")]
    pub hp: i32,
    #[serde(default)]
    pub dialogue: String,
}

fn def_npc_color() -> String { "#38bdf8".into() }
fn def_idle() -> String { "idle".into() }
fn def_hp() -> i32 { 3 }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioConfig {
    #[serde(default = "def_width")]
    pub width: i32,
    #[serde(default = "def_height")]
    pub height: i32,
    #[serde(default = "def_tick_ms")]
    pub tick_ms: i32,
    #[serde(default)]
    pub wrap: bool,
    #[serde(default = "def_theme")]
    pub theme: String,
    #[serde(default = "def_snake_color")]
    pub snake_color: String,
    #[serde(default = "def_true")]
    pub use_equipped_skin: bool,
    #[serde(default = "def_start_length")]
    pub start_length: i32,
    #[serde(default = "def_start_apples")]
    pub start_apples: i32,
    #[serde(default)]
    pub goal_score: i32,
    #[serde(default = "def_move_mode")]
    pub move_mode: String,
    #[serde(default = "def_true")]
    pub grow_on_eat: bool,
    #[serde(default)]
    pub allow_reverse: bool,
    #[serde(default)]
    pub solid_edges: bool,
    #[serde(default)]
    pub solid_walls: bool,
    #[serde(default)]
    pub head_sprite: String,
    #[serde(default)]
    pub body_sprite: String,
    #[serde(default)]
    pub food_sprite: String,
    #[serde(default)]
    pub wall_sprite: String,
    #[serde(default)]
    pub initial_tiles: Vec<StudioTilePlacement>,
    #[serde(default)]
    pub initial_objects: Vec<StudioObjPlacement>,
    #[serde(default)]
    pub initial_npcs: Vec<StudioNpcDef>,
}

fn def_width() -> i32 { 18 }
fn def_height() -> i32 { 14 }
fn def_tick_ms() -> i32 { 130 }
fn def_theme() -> String { "pack".into() }
fn def_snake_color() -> String { "#22c55e".into() }
fn def_start_length() -> i32 { 3 }
fn def_start_apples() -> i32 { 2 }

impl Default for StudioConfig {
    fn default() -> Self {
        Self {
            width: 18,
            height: 14,
            tick_ms: 130,
            wrap: false,
            theme: "pack".into(),
            snake_color: "#22c55e".into(),
            use_equipped_skin: true,
            start_length: 3,
            start_apples: 2,
            goal_score: 0,
            move_mode: "snake".into(),
            grow_on_eat: true,
            allow_reverse: false,
            solid_edges: false,
            solid_walls: false,
            head_sprite: String::new(),
            body_sprite: String::new(),
            food_sprite: String::new(),
            wall_sprite: String::new(),
            initial_tiles: Vec::new(),
            initial_objects: Vec::new(),
            initial_npcs: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioHat {
    pub op: String,
    #[serde(default = "empty_obj")]
    pub args: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioBlock {
    pub op: String,
    #[serde(default = "empty_obj")]
    pub args: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<StudioBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub else_body: Vec<StudioBlock>,
}

fn empty_obj() -> Value { json!({}) }

impl StudioBlock {
    pub fn is_container(&self) -> bool {
        matches!(self.op.as_str(), "repeat" | "if" | "if_else")
    }

    pub fn count(&self) -> usize {
        1 + self.body.iter().map(StudioBlock::count).sum::<usize>()
            + self.else_body.iter().map(StudioBlock::count).sum::<usize>()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioScript {
    pub id: String,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    pub hat: StudioHat,
    #[serde(default)]
    pub blocks: Vec<StudioBlock>,
}

#[derive(Clone, Debug)]
pub struct StudioProject {
    pub id: Option<i64>,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub published: bool,
    pub config: StudioConfig,
    pub assets: StudioAssets,
    pub scripts: Vec<StudioScript>,
}

impl Default for StudioProject {
    fn default() -> Self {
        Self::starter()
    }
}

impl StudioProject {
    pub fn starter() -> Self {
        let hero_png = encode_grid16_to_png_b64(&stamp_grid16("hero"));
        let wizard_png = encode_grid16_to_png_b64(&stamp_grid16("wizard"));
        Self {
            id: None,
            title: "My Studio World".into(),
            description: "Customize movement, PNG sprites, custom sounds, NPCs, and branching dialogue!".into(),
            tags: vec!["rpg".into(), "arcade".into()],
            published: true,
            config: StudioConfig {
                width: 16,
                height: 12,
                start_length: 1,
                start_apples: 2,
                move_mode: "step".into(),
                grow_on_eat: false,
                allow_reverse: true,
                solid_edges: true,
                solid_walls: true,
                head_sprite: String::new(),
                theme: "pack".into(),
                use_equipped_skin: true,
                initial_npcs: vec![StudioNpcDef {
                    id: "guide".into(),
                    name: "Elder Moss".into(),
                    x: 11,
                    y: 6,
                    sprite: "wizard".into(),
                    color: "#a855f7".into(),
                    behavior: "idle".into(),
                    solid: true,
                    hp: 5,
                    dialogue: "Press E next to me or edit my script to build your own quest!".into(),
                }],
                ..StudioConfig::default()
            },
            assets: StudioAssets {
                sprites: vec![
                    StudioSprite { id: "hero".into(), name: "Forest Hero".into(), role: "snake_head".into(), png: hero_png },
                    StudioSprite { id: "wizard".into(), name: "Elder Moss".into(), role: "npc".into(), png: wizard_png },
                ],
                sounds: vec![StudioSound {
                    id: "talk_blip".into(),
                    name: "Talk Blip".into(),
                    wave: "triangle".into(),
                    notes: vec![StudioSoundNote { freq: 440.0, dur: 0.06, slide: 90.0, gain: 0.25, delay: 0.0 }],
                }],
            },
            scripts: vec![
                StudioScript {
                    id: "s1".into(),
                    x: 24,
                    y: 24,
                    hat: default_hat("on_start"),
                    blocks: vec![
                        StudioBlock {
                            op: "show_banner".into(),
                            args: json!({"text": "Move with Arrows/WASD · Press E near Elder Moss to talk!"}),
                            body: vec![],
                            else_body: vec![],
                        },
                    ],
                },
                StudioScript {
                    id: "s2".into(),
                    x: 24,
                    y: 160,
                    hat: StudioHat { op: "on_interact".into(), args: json!({"npc_id": "guide"}) },
                    blocks: vec![
                        StudioBlock { op: "play_sound".into(), args: json!({"sound": "sfx:talk_blip"}), body: vec![], else_body: vec![] },
                        StudioBlock {
                            op: "show_dialogue".into(),
                            args: json!({
                                "speaker": "Elder Moss",
                                "portrait": "wizard",
                                "text": "Welcome! Ready to begin your adventure?",
                                "choices": [
                                    {"label": "Yes! Give me a shield!", "id": "yes_quest"},
                                    {"label": "Just exploring", "id": "explore"}
                                ]
                            }),
                            body: vec![],
                            else_body: vec![],
                        },
                    ],
                },
                StudioScript {
                    id: "s3".into(),
                    x: 24,
                    y: 310,
                    hat: StudioHat { op: "on_dialogue_choice".into(), args: json!({"choice_id": "yes_quest"}) },
                    blocks: vec![
                        StudioBlock { op: "give_shield".into(), args: json!({"hits": 2}), body: vec![], else_body: vec![] },
                        StudioBlock { op: "give_item".into(), args: json!({"item": "key", "amount": 1}), body: vec![], else_body: vec![] },
                        StudioBlock { op: "npc_say".into(), args: json!({"id": "guide", "text": "Take this Shield & Key!"}), body: vec![], else_body: vec![] },
                    ],
                },
            ],
        }
    }

    pub fn blank() -> Self {
        Self {
            id: None,
            title: "Untitled Game".into(),
            description: String::new(),
            tags: vec!["arcade".into()],
            published: true,
            config: StudioConfig::default(),
            assets: StudioAssets::default(),
            scripts: vec![StudioScript {
                id: "s1".into(),
                x: 24,
                y: 24,
                hat: default_hat("on_start"),
                blocks: Vec::new(),
            }],
        }
    }

    pub fn from_value(v: &Value, keep_id: bool) -> Self {
        let config: StudioConfig = serde_json::from_value(v["config"].clone()).unwrap_or_default();
        let assets: StudioAssets = serde_json::from_value(v["assets"].clone()).unwrap_or_default();
        let scripts: Vec<StudioScript> = serde_json::from_value(v["scripts"].clone()).unwrap_or_default();
        let tags: Vec<String> = v["tags"]
            .as_array()
            .map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect())
            .unwrap_or_default();
        Self {
            id: if keep_id { v["id"].as_i64() } else { None },
            title: v["title"].as_str().unwrap_or("Untitled Game").to_string(),
            description: v["description"].as_str().unwrap_or("").to_string(),
            tags,
            published: v["published"].as_bool().unwrap_or(true),
            config,
            assets,
            scripts,
        }
    }

    pub fn to_payload(&self) -> Value {
        json!({
            "title": self.title,
            "description": self.description,
            "tags": self.tags,
            "published": self.published,
            "config": self.config,
            "assets": self.assets,
            "scripts": self.scripts,
        })
    }

    pub fn block_count(&self) -> usize {
        self.scripts.iter().map(|s| s.blocks.iter().map(StudioBlock::count).sum::<usize>()).sum()
    }

    pub fn sprite_ids(&self) -> Vec<String> {
        let mut out = vec![String::new()];
        out.extend(self.assets.sprites.iter().map(|s| s.id.clone()));
        out
    }

    pub fn sound_refs(&self) -> Vec<String> {
        let mut out: Vec<String> = VALID_SOUNDS.iter().map(|s| s.to_string()).collect();
        out.extend(self.assets.sounds.iter().map(|s| format!("sfx:{}", s.id)));
        out
    }
}

// ---- Default constructors & Scratch metadata

pub fn default_hat(op: &str) -> StudioHat {
    let args = match op {
        "on_eat" => json!({"food": "any"}),
        "on_hit" => json!({"target": "wall"}),
        "on_key" => json!({"key": "space"}),
        "on_timer" => json!({"seconds": 3.0}),
        "on_score" => json!({"value": 10}),
        "on_interact" | "on_npc_touch" | "on_npc_defeat" => json!({"npc_id": "any"}),
        "on_dialogue_choice" => json!({"choice_id": "yes_quest"}),
        "on_fn" => json!({"name": "my_func"}),
        "on_projectile_hit" => json!({"target": "any"}),
        _ => json!({}),
    };
    StudioHat { op: op.into(), args }
}

pub fn default_cond(op: &str) -> Value {
    match op {
        "score_cmp" | "length_cmp" | "time_cmp" => json!({"op": op, "cmp": ">=", "value": 10}),
        "var_cmp" => json!({"op": "var_cmp", "name": "energy", "cmp": ">=", "value": 1}),
        "chance" => json!({"op": "chance", "pct": 30}),
        "count_cmp" => json!({"op": "count_cmp", "kind": "food", "cmp": "<", "value": 3}),
        "has_flag" => json!({"op": "has_flag", "name": "quest_active"}),
        "has_item" => json!({"op": "has_item", "item": "key", "cmp": ">=", "value": 1}),
        "npc_exists" => json!({"op": "npc_exists", "npc_id": "any"}),
        "near_npc" => json!({"op": "near_npc", "npc_id": "any", "dist": 2}),
        "has_shield" => json!({"op": "has_shield"}),
        _ => json!({"op": "score_cmp", "cmp": ">=", "value": 10}),
    }
}

pub fn default_block(op: &str) -> StudioBlock {
    let args = match op {
        "set_move_mode" => json!({"mode": "step"}),
        "set_speed" => json!({"ms": 110}),
        "change_speed" => json!({"delta": -5}),
        "grow" | "shrink" => json!({"amount": 1}),
        "set_snake_color" => json!({"color": "#38bdf8"}),
        "set_player_sprite" => json!({"head": "", "body": ""}),
        "teleport_xy" => json!({"x": 5, "y": 5}),
        "turn" => json!({"dir": "random"}),
        "dash" => json!({"steps": 3}),
        "give_shield" => json!({"hits": 1}),
        "set_wrap" | "set_solid_walls" | "set_grow_on_eat" => json!({"enabled": true}),
        "shoot_projectile" => json!({"color": "#38bdf8", "sprite": "", "range": 12, "damage": 1}),
        "spawn_random" => json!({"kind": "apple", "sprite": ""}),
        "spawn_xy" => json!({"kind": "wall", "x": 5, "y": 5, "sprite": ""}),
        "clear_objects" => json!({"kind": "walls"}),
        "set_tile" => json!({"x": 5, "y": 5, "tile": "grass"}),
        "spawn_bot" => json!({"ai": "easy", "color": "#f97316"}),
        "set_theme" => json!({"theme": "lava"}),
        "flash_screen" => json!({"color": "#facc15"}),
        "play_sound" => json!({"sound": "eat"}),
        "spawn_npc" => json!({"id": "villager", "name": "Villager", "x": 4, "y": 4, "sprite": "", "color": "#38bdf8", "behavior": "wander", "solid": true, "hp": 3}),
        "move_npc" => json!({"id": "villager", "dir": "toward_player"}),
        "set_npc_behavior" => json!({"id": "villager", "behavior": "follow"}),
        "set_npc_sprite" => json!({"id": "villager", "sprite": ""}),
        "npc_say" => json!({"id": "villager", "text": "Hello traveler!"}),
        "damage_npc" => json!({"id": "any", "amount": 1}),
        "remove_npc" => json!({"id": "villager"}),
        "show_dialogue" => json!({
            "speaker": "Elder Moss",
            "portrait": "",
            "text": "Will you help us save the kingdom?",
            "choices": [
                {"label": "Accept", "id": "yes_quest"},
                {"label": "Decline", "id": "no_quest"}
            ]
        }),
        "change_score" => json!({"delta": 1}),
        "set_score" => json!({"value": 0}),
        "set_var" => json!({"name": "energy", "value": 3}),
        "change_var" => json!({"name": "energy", "delta": 1}),
        "set_flag" => json!({"name": "quest_active", "value": true}),
        "give_item" | "take_item" => json!({"item": "key", "amount": 1}),
        "show_banner" => json!({"text": "Adventure awaits!"}),
        "repeat" => json!({"times": 3}),
        "if" | "if_else" => json!({"cond": default_cond("has_item")}),
        "wait_ticks" => json!({"ticks": 3}),
        "call_fn" => json!({"name": "my_func"}),
        "win_game" => json!({"message": "You Win!"}),
        "lose_game" => json!({"message": "Game Over!"}),
        _ => json!({}),
    };
    StudioBlock { op: op.into(), args, body: Vec::new(), else_body: Vec::new() }
}

pub fn block_category_color(op: &str) -> Color {
    match op {
        "on_start" | "on_tick" | "on_eat" | "on_hit" | "on_key" | "on_timer" | "on_score"
        | "on_interact" | "on_npc_touch" | "on_dialogue_choice" | "on_fn" | "on_projectile_hit" | "on_npc_defeat" => rgb(217, 145, 10),
        "set_move_mode" | "set_speed" | "change_speed" | "grow" | "shrink" | "set_snake_color"
        | "set_player_sprite" | "teleport_random" | "teleport_xy" | "turn" | "dash"
        | "give_shield" | "reverse_snake" | "set_wrap" | "set_solid_walls" | "set_grow_on_eat" | "shoot_projectile" => rgb(59, 130, 246),
        "spawn_random" | "spawn_xy" | "clear_objects" | "set_tile" | "clear_tiles" | "spawn_bot"
        | "set_theme" | "flash_screen" | "play_sound" => rgb(22, 163, 74),
        "spawn_npc" | "move_npc" | "set_npc_behavior" | "set_npc_sprite" | "npc_say" | "damage_npc" | "remove_npc" => rgb(13, 148, 136),
        "show_dialogue" | "close_dialogue" | "show_banner" => rgb(219, 39, 119),
        "repeat" | "if" | "if_else" | "wait_ticks" | "call_fn" | "win_game" | "lose_game" => rgb(234, 88, 12),
        _ => rgb(147, 51, 234),
    }
}

pub fn hat_label(hat: &StudioHat) -> String {
    match hat.op.as_str() {
        "on_start" => "When game starts".into(),
        "on_tick" => "Every game tick".into(),
        "on_eat" => format!("When player eats [{}]", hat.args["food"].as_str().unwrap_or("any")),
        "on_hit" => format!("When player hits [{}]", hat.args["target"].as_str().unwrap_or("wall")),
        "on_key" => format!("When key [{}] pressed", hat.args["key"].as_str().unwrap_or("space")),
        "on_timer" => format!("Every {:.1} sec", hat.args["seconds"].as_f64().unwrap_or(3.0)),
        "on_score" => format!("When score reaches {}", hat.args["value"].as_i64().unwrap_or(10)),
        "on_interact" => format!("When interacting with NPC [{}]", hat.args["npc_id"].as_str().unwrap_or("any")),
        "on_npc_touch" => format!("When touching NPC [{}]", hat.args["npc_id"].as_str().unwrap_or("any")),
        "on_npc_defeat" => format!("When NPC [{}] defeated", hat.args["npc_id"].as_str().unwrap_or("any")),
        "on_dialogue_choice" => format!("When choice [{}] picked", hat.args["choice_id"].as_str().unwrap_or("yes")),
        "on_fn" => format!("Define function [{}]", hat.args["name"].as_str().unwrap_or("my_func")),
        "on_projectile_hit" => format!("When projectile hits [{}]", hat.args["target"].as_str().unwrap_or("any")),
        other => other.into(),
    }
}

pub fn cond_label(c: &Value) -> String {
    let op = c["op"].as_str().unwrap_or("score_cmp");
    let cmp = c["cmp"].as_str().unwrap_or(">=");
    match op {
        "score_cmp" => format!("score {cmp} {}", c["value"].as_f64().unwrap_or(10.0)),
        "length_cmp" => format!("length {cmp} {}", c["value"].as_f64().unwrap_or(10.0)),
        "time_cmp" => format!("time(s) {cmp} {}", c["value"].as_f64().unwrap_or(10.0)),
        "var_cmp" => format!("{} {cmp} {}", c["name"].as_str().unwrap_or("v"), c["value"].as_f64().unwrap_or(1.0)),
        "chance" => format!("{}% chance", c["pct"].as_i64().unwrap_or(25)),
        "count_cmp" => format!("{} count {cmp} {}", c["kind"].as_str().unwrap_or("food"), c["value"].as_i64().unwrap_or(3)),
        "has_flag" => format!("flag [{}] is on", c["name"].as_str().unwrap_or("quest")),
        "has_item" => format!("item [{}] {cmp} {}", c["item"].as_str().unwrap_or("key"), c["value"].as_i64().unwrap_or(1)),
        "npc_exists" => format!("NPC [{}] alive", c["npc_id"].as_str().unwrap_or("any")),
        "near_npc" => format!("near NPC [{}] <= {}", c["npc_id"].as_str().unwrap_or("any"), c["dist"].as_i64().unwrap_or(2)),
        "has_shield" => "has shield".into(),
        _ => "true".into(),
    }
}

pub fn block_label(b: &StudioBlock) -> String {
    let a = &b.args;
    match b.op.as_str() {
        "set_move_mode" => format!("Move mode [{}]", a["mode"].as_str().unwrap_or("snake")),
        "set_speed" => format!("Set speed {} ms", a["ms"].as_i64().unwrap_or(120)),
        "change_speed" => format!("Change speed {:+} ms", a["delta"].as_i64().unwrap_or(-5)),
        "grow" => format!("Grow by {}", a["amount"].as_i64().unwrap_or(1)),
        "shrink" => format!("Shrink by {}", a["amount"].as_i64().unwrap_or(1)),
        "set_snake_color" => format!("Player color {}", a["color"].as_str().unwrap_or("#38bdf8")),
        "set_player_sprite" => format!("Player sprite [{}]", a["head"].as_str().unwrap_or("none")),
        "teleport_random" => "Teleport randomly".into(),
        "teleport_xy" => format!("Teleport ({}, {})", a["x"].as_i64().unwrap_or(5), a["y"].as_i64().unwrap_or(5)),
        "turn" => format!("Turn [{}]", a["dir"].as_str().unwrap_or("random")),
        "dash" => format!("Dash {} cells", a["steps"].as_i64().unwrap_or(3)),
        "give_shield" => format!("Shield +{}", a["hits"].as_i64().unwrap_or(1)),
        "reverse_snake" => "Reverse snake".into(),
        "set_wrap" => format!("Wrap: {}", if a["enabled"].as_bool().unwrap_or(true) { "ON" } else { "OFF" }),
        "set_solid_walls" => format!("Solid walls: {}", if a["enabled"].as_bool().unwrap_or(true) { "ON" } else { "OFF" }),
        "set_grow_on_eat" => format!("Grow on eat: {}", if a["enabled"].as_bool().unwrap_or(true) { "ON" } else { "OFF" }),
        "shoot_projectile" => format!("Shoot (dmg {}, rng {})", a["damage"].as_i64().unwrap_or(1), a["range"].as_i64().unwrap_or(12)),
        "spawn_random" => format!("Spawn [{}] random", a["kind"].as_str().unwrap_or("apple")),
        "spawn_xy" => format!("Spawn [{}] at ({},{})", a["kind"].as_str().unwrap_or("wall"), a["x"].as_i64().unwrap_or(5), a["y"].as_i64().unwrap_or(5)),
        "clear_objects" => format!("Clear [{}]", a["kind"].as_str().unwrap_or("walls")),
        "set_tile" => format!("Tile [{}] at ({},{})", a["tile"].as_str().unwrap_or("grass"), a["x"].as_i64().unwrap_or(5), a["y"].as_i64().unwrap_or(5)),
        "clear_tiles" => "Clear painted tiles".into(),
        "spawn_bot" => format!("Spawn [{}] bot", a["ai"].as_str().unwrap_or("easy")),
        "set_theme" => format!("Theme [{}]", a["theme"].as_str().unwrap_or("neon")),
        "flash_screen" => format!("Flash {}", a["color"].as_str().unwrap_or("#facc15")),
        "play_sound" => format!("Play sound [{}]", a["sound"].as_str().unwrap_or("eat")),
        "spawn_npc" => format!("Spawn NPC [{}] ({})", a["id"].as_str().unwrap_or("npc"), a["behavior"].as_str().unwrap_or("idle")),
        "move_npc" => format!("Move NPC [{}] {}", a["id"].as_str().unwrap_or("npc"), a["dir"].as_str().unwrap_or("random")),
        "set_npc_behavior" => format!("NPC [{}] AI -> [{}]", a["id"].as_str().unwrap_or("npc"), a["behavior"].as_str().unwrap_or("wander")),
        "set_npc_sprite" => format!("NPC [{}] sprite [{}]", a["id"].as_str().unwrap_or("npc"), a["sprite"].as_str().unwrap_or("none")),
        "npc_say" => format!("NPC [{}] says \"{}\"", a["id"].as_str().unwrap_or("npc"), a["text"].as_str().unwrap_or("")),
        "damage_npc" => format!("Damage NPC [{}] -{}", a["id"].as_str().unwrap_or("any"), a["amount"].as_i64().unwrap_or(1)),
        "remove_npc" => format!("Remove NPC [{}]", a["id"].as_str().unwrap_or("npc")),
        "show_dialogue" => format!("Dialogue [{}]: \"{}\"", a["speaker"].as_str().unwrap_or("NPC"), a["text"].as_str().unwrap_or("")),
        "close_dialogue" => "Close dialogue".into(),
        "change_score" => format!("Score {:+}", a["delta"].as_i64().unwrap_or(1)),
        "set_score" => format!("Set score = {}", a["value"].as_i64().unwrap_or(0)),
        "set_var" => format!("Set [{}] = {}", a["name"].as_str().unwrap_or("energy"), a["value"].as_f64().unwrap_or(0.0)),
        "change_var" => format!("Change [{}] {:+}", a["name"].as_str().unwrap_or("energy"), a["delta"].as_f64().unwrap_or(1.0)),
        "set_flag" => format!("Flag [{}] = {}", a["name"].as_str().unwrap_or("quest"), if a["value"].as_bool().unwrap_or(true) { "ON" } else { "OFF" }),
        "give_item" => format!("Give {}x [{}]", a["amount"].as_i64().unwrap_or(1), a["item"].as_str().unwrap_or("key")),
        "take_item" => format!("Take {}x [{}]", a["amount"].as_i64().unwrap_or(1), a["item"].as_str().unwrap_or("key")),
        "show_banner" => format!("Banner \"{}\"", a["text"].as_str().unwrap_or("")),
        "repeat" => format!("Repeat {}x", a["times"].as_i64().unwrap_or(3)),
        "if" => format!("If ({})", cond_label(&a["cond"])),
        "if_else" => format!("If ({}) else", cond_label(&a["cond"])),
        "wait_ticks" => format!("Wait {} ticks", a["ticks"].as_i64().unwrap_or(3)),
        "call_fn" => format!("Call fn [{}]", a["name"].as_str().unwrap_or("my_func")),
        "win_game" => format!("Win: \"{}\"", a["message"].as_str().unwrap_or("You Win!")),
        "lose_game" => format!("Lose: \"{}\"", a["message"].as_str().unwrap_or("Game Over!")),
        other => other.into(),
    }
}

// ---- Runtime Engine

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StudioDir {
    Up,
    Down,
    Left,
    Right,
}

impl StudioDir {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn delta(self) -> (i32, i32) {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }

    pub fn opp(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub fn turn_left(self) -> Self {
        match self {
            Self::Up => Self::Left,
            Self::Left => Self::Down,
            Self::Down => Self::Right,
            Self::Right => Self::Up,
        }
    }

    pub fn turn_right(self) -> Self {
        match self {
            Self::Up => Self::Right,
            Self::Right => Self::Down,
            Self::Down => Self::Left,
            Self::Left => Self::Up,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StudioObj {
    pub x: i32,
    pub y: i32,
    pub kind: String,
    pub sprite: String,
}

#[derive(Clone, Debug)]
pub struct StudioBot {
    pub body: Vec<(i32, i32)>,
    pub dir: StudioDir,
    pub ai: String,
    pub color: String,
    pub alive: bool,
}

#[derive(Clone, Debug)]
pub struct StudioNpc {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub sprite: String,
    pub color: String,
    pub behavior: String,
    pub solid: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub dialogue: String,
    pub say: String,
    pub say_ticks: i32,
    pub patrol_dir: i32,
}

#[derive(Clone, Debug)]
pub struct StudioProjectile {
    pub x: i32,
    pub y: i32,
    pub dir: StudioDir,
    pub color: String,
    pub sprite: String,
    pub left: i32,
    pub damage: i32,
}

#[derive(Clone, Debug)]
pub struct DialogueChoice {
    pub label: String,
    pub id: String,
}

#[derive(Clone, Debug)]
pub struct StudioDialogue {
    pub speaker: String,
    pub portrait: String,
    pub text: String,
    pub choices: Vec<DialogueChoice>,
    pub opened_at: f64,
}

#[derive(Clone, Debug)]
struct WaitingThread {
    wait: i32,
    queue: VecDeque<StudioBlock>,
    script_id: String,
}

#[derive(Clone)]
pub struct StudioEngine {
    pub config: StudioConfig,
    pub assets: StudioAssets,
    pub scripts: Vec<StudioScript>,
    pub w: i32,
    pub h: i32,
    pub tick_ms: i32,
    pub wrap: bool,
    pub theme: String,
    pub snake_color: String,
    pub use_equipped_skin: bool,
    pub goal_score: i32,
    pub move_mode: String,
    pub grow_on_eat: bool,
    pub allow_reverse: bool,
    pub solid_edges: bool,
    pub solid_walls: bool,
    pub head_sprite: String,
    pub body_sprite: String,
    pub food_sprite: String,
    pub wall_sprite: String,

    pub snake: Vec<(i32, i32)>,
    pub prev_snake: Vec<(i32, i32)>,
    pub moved_this_tick: bool,
    pub dir: StudioDir,
    pub dir_queue: VecDeque<StudioDir>,
    pub step_pending: bool,
    pub pending_grow: i32,
    pub shield: i32,
    pub score: i64,
    pub tick: i64,
    pub elapsed_ms: f64,
    pub running: bool,
    pub over: bool,
    pub won: bool,
    pub end_message: String,
    pub vars: HashMap<String, f64>,
    pub flags: HashMap<String, bool>,
    pub items: HashMap<String, i64>,
    pub tiles: HashMap<(i32, i32), String>,
    pub objects: Vec<StudioObj>,
    pub bots: Vec<StudioBot>,
    pub npcs: Vec<StudioNpc>,
    pub projectiles: Vec<StudioProjectile>,
    pub dialogue: Option<StudioDialogue>,
    pub flash_color: Option<String>,
    pub flash_ticks: i32,
    pub banner: String,
    pub banner_until: f64,
    pub sounds: Vec<String>,
    pub acc_ms: f64,

    threads: Vec<WaitingThread>,
    timer_track: HashMap<String, f64>,
    score_triggered: HashSet<String>,
    rng: PyRandom,
}

impl StudioEngine {
    pub fn new(project: &StudioProject, seed: u64) -> Self {
        let mut eng = Self {
            config: project.config.clone(),
            assets: project.assets.clone(),
            scripts: project.scripts.clone(),
            w: 18,
            h: 14,
            tick_ms: 130,
            wrap: false,
            theme: "pack".into(),
            snake_color: "#22c55e".into(),
            use_equipped_skin: true,
            goal_score: 0,
            move_mode: "snake".into(),
            grow_on_eat: true,
            allow_reverse: false,
            solid_edges: false,
            solid_walls: false,
            head_sprite: String::new(),
            body_sprite: String::new(),
            food_sprite: String::new(),
            wall_sprite: String::new(),
            snake: Vec::new(),
            prev_snake: Vec::new(),
            moved_this_tick: false,
            dir: StudioDir::Right,
            dir_queue: VecDeque::new(),
            step_pending: false,
            pending_grow: 0,
            shield: 0,
            score: 0,
            tick: 0,
            elapsed_ms: 0.0,
            running: false,
            over: false,
            won: false,
            end_message: String::new(),
            vars: HashMap::new(),
            flags: HashMap::new(),
            items: HashMap::new(),
            tiles: HashMap::new(),
            objects: Vec::new(),
            bots: Vec::new(),
            npcs: Vec::new(),
            projectiles: Vec::new(),
            dialogue: None,
            flash_color: None,
            flash_ticks: 0,
            banner: String::new(),
            banner_until: 0.0,
            sounds: Vec::new(),
            acc_ms: 0.0,
            threads: Vec::new(),
            timer_track: HashMap::new(),
            score_triggered: HashSet::new(),
            rng: PyRandom::new((seed & 0x7fff_ffff) as i64),
        };
        eng.reset(project, false);
        eng
    }

    pub fn reset(&mut self, project: &StudioProject, auto_start: bool) {
        self.config = project.config.clone();
        self.assets = project.assets.clone();
        self.scripts = project.scripts.clone();
        self.w = self.config.width.clamp(8, 40);
        self.h = self.config.height.clamp(8, 28);
        self.tick_ms = self.config.tick_ms.clamp(45, 400);
        self.wrap = self.config.wrap;
        self.theme = if VALID_THEMES.contains(&self.config.theme.as_str()) {
            self.config.theme.clone()
        } else {
            "pack".into()
        };
        self.snake_color = self.config.snake_color.clone();
        self.use_equipped_skin = self.config.use_equipped_skin;
        self.goal_score = self.config.goal_score.max(0);
        self.move_mode = if VALID_MOVE_MODES.contains(&self.config.move_mode.as_str()) {
            self.config.move_mode.clone()
        } else {
            "snake".into()
        };
        self.grow_on_eat = self.config.grow_on_eat;
        self.allow_reverse = self.config.allow_reverse;
        self.solid_edges = self.config.solid_edges;
        self.solid_walls = self.config.solid_walls;
        self.head_sprite = self.config.head_sprite.clone();
        self.body_sprite = self.config.body_sprite.clone();
        self.food_sprite = self.config.food_sprite.clone();
        self.wall_sprite = self.config.wall_sprite.clone();

        let cx = self.w / 2;
        let cy = self.h / 2;
        let start_len = self.config.start_length.clamp(1, 12);
        self.snake.clear();
        for i in 0..start_len {
            self.snake.push(((cx - i).max(0), cy));
        }
        self.prev_snake = self.snake.clone();
        self.moved_this_tick = false;
        self.dir = StudioDir::Right;
        self.dir_queue.clear();
        self.step_pending = false;
        self.pending_grow = 0;
        self.shield = 0;
        self.score = 0;
        self.tick = 0;
        self.elapsed_ms = 0.0;
        self.over = false;
        self.won = false;
        self.end_message.clear();
        self.vars.clear();
        self.flags.clear();
        self.items.clear();
        self.tiles.clear();
        for t in &self.config.initial_tiles {
            if t.x >= 0 && t.x < self.w && t.y >= 0 && t.y < self.h && t.tile != "floor" {
                self.tiles.insert((t.x, t.y), t.tile.clone());
            }
        }
        self.objects = self
            .config
            .initial_objects
            .iter()
            .filter(|o| o.x >= 0 && o.x < self.w && o.y >= 0 && o.y < self.h)
            .map(|o| StudioObj { x: o.x, y: o.y, kind: o.kind.clone(), sprite: o.sprite.clone() })
            .collect();
        self.npcs = self
            .config
            .initial_npcs
            .iter()
            .filter(|n| n.x >= 0 && n.x < self.w && n.y >= 0 && n.y < self.h)
            .map(|n| StudioNpc {
                id: n.id.clone(),
                name: n.name.clone(),
                x: n.x,
                y: n.y,
                sprite: n.sprite.clone(),
                color: n.color.clone(),
                behavior: n.behavior.clone(),
                solid: n.solid,
                hp: n.hp.max(1),
                max_hp: n.hp.max(1),
                dialogue: n.dialogue.clone(),
                say: String::new(),
                say_ticks: 0,
                patrol_dir: 1,
            })
            .collect();
        self.projectiles.clear();
        self.dialogue = None;
        self.bots.clear();
        self.flash_color = None;
        self.flash_ticks = 0;
        self.banner.clear();
        self.banner_until = 0.0;
        self.sounds.clear();
        self.acc_ms = 0.0;
        self.threads.clear();
        self.timer_track.clear();
        self.score_triggered.clear();

        let start_apples = self.config.start_apples.clamp(0, 15);
        for _ in 0..start_apples {
            self.spawn_object_random("apple", "");
        }
        self.running = auto_start;
        if auto_start {
            self.fire_hat("on_start", None);
        }
    }

    pub fn sprite_png(&self, id: &str) -> Option<&str> {
        if id.is_empty() {
            return None;
        }
        self.assets.sprites.iter().find(|s| s.id == id).map(|s| s.png.as_str())
    }

    pub fn custom_sound(&self, id: &str) -> Option<&StudioSound> {
        self.assets.sounds.iter().find(|s| s.id == id)
    }

    pub fn update(&mut self, dt_sec: f64) {
        if !self.running || self.over || self.dialogue.is_some() {
            return;
        }
        self.acc_ms += dt_sec * 1000.0;
        let mut steps = 0;
        while self.acc_ms >= self.tick_ms as f64 && !self.over && self.running && self.dialogue.is_none() && steps < 4 {
            self.acc_ms -= self.tick_ms as f64;
            self.step();
            steps += 1;
        }
    }

    pub fn choose_dialogue(&mut self, choice_idx: usize) {
        let Some(dlg) = self.dialogue.clone() else { return };
        if dlg.choices.is_empty() {
            self.dialogue = None;
            return;
        }
        if let Some(ch) = dlg.choices.get(choice_idx) {
            let cid = ch.id.clone();
            self.dialogue = None;
            self.fire_hat("on_dialogue_choice", Some(&cid));
        }
    }

    pub fn advance_dialogue(&mut self) {
        if let Some(dlg) = &self.dialogue {
            if dlg.choices.is_empty() {
                self.dialogue = None;
            }
        }
    }

    pub fn queue_dir(&mut self, d: StudioDir) {
        let last = self.dir_queue.back().copied().unwrap_or(self.dir);
        let can_rev = self.allow_reverse || self.snake.len() <= 1;
        if d != last && (can_rev || d.opp() != last) && self.dir_queue.len() < 3 {
            self.dir_queue.push_back(d);
        } else if d == last && matches!(self.move_mode.as_str(), "step" | "free") {
            self.step_pending = true;
        }
    }

    pub fn handle_held_move(&mut self, dir: StudioDir) {
        if !self.running || self.over || self.dialogue.is_some() {
            return;
        }
        if self.move_mode == "free" {
            self.queue_dir(dir);
            self.step_pending = true;
        }
    }

    pub fn handle_key(&mut self, key: &str) {
        if !self.running || self.over {
            return;
        }
        if self.dialogue.is_some() {
            match key {
                "1" => self.choose_dialogue(0),
                "2" => self.choose_dialogue(1),
                "3" => self.choose_dialogue(2),
                "space" | "enter" | "e" => self.advance_dialogue(),
                _ => {}
            }
            return;
        }
        let dir_pressed = match key {
            "up" | "w" => Some(StudioDir::Up),
            "down" | "s" => Some(StudioDir::Down),
            "left" | "a" => Some(StudioDir::Left),
            "right" | "d" => Some(StudioDir::Right),
            _ => None,
        };
        if let Some(d) = dir_pressed {
            if self.move_mode == "car" {
                match d {
                    StudioDir::Left => self.queue_dir(self.dir.turn_left()),
                    StudioDir::Right => self.queue_dir(self.dir.turn_right()),
                    _ => {}
                }
            } else {
                self.queue_dir(d);
            }
            if matches!(self.move_mode.as_str(), "step" | "free") {
                self.step_pending = true;
            }
        }
        if matches!(key, "e" | "enter") {
            self.try_interact_npc();
        }
        if VALID_KEYS.contains(&key) {
            self.fire_hat("on_key", Some(key));
        }
    }

    pub fn try_interact_npc(&mut self) {
        let Some(&(hx, hy)) = self.snake.first() else { return };
        let found = self
            .npcs
            .iter()
            .find(|n| (n.x - hx).abs() + (n.y - hy).abs() <= 1)
            .cloned();
        if let Some(npc) = found {
            let had = self.fire_hat("on_interact", Some(&npc.id));
            if !had && !npc.dialogue.is_empty() && self.dialogue.is_none() {
                self.dialogue = Some(StudioDialogue {
                    speaker: npc.name,
                    portrait: npc.sprite,
                    text: npc.dialogue,
                    choices: Vec::new(),
                    opened_at: self.elapsed_ms,
                });
            }
        }
    }

    pub fn step(&mut self) {
        if self.over || self.dialogue.is_some() {
            return;
        }
        self.tick += 1;
        self.elapsed_ms += self.tick_ms as f64;
        if self.flash_ticks > 0 {
            self.flash_ticks -= 1;
        }
        for n in &mut self.npcs {
            if n.say_ticks > 0 {
                n.say_ticks -= 1;
            }
        }

        let cur_threads = std::mem::take(&mut self.threads);
        let mut next_threads = Vec::new();
        for mut th in cur_threads {
            th.wait -= 1;
            if th.wait <= 0 {
                self.run_queue(th.queue, &th.script_id);
            } else {
                next_threads.push(th);
            }
        }
        self.threads.extend(next_threads);

        if self.over || self.snake.is_empty() || self.dialogue.is_some() {
            return;
        }

        self.step_projectiles();
        if self.over {
            return;
        }

        let should_move = !matches!(self.move_mode.as_str(), "step" | "free")
            || self.step_pending
            || !self.dir_queue.is_empty();
        self.step_pending = false;
        self.prev_snake = self.snake.clone();
        self.moved_this_tick = false;
        if should_move {
            self.move_player_once();
            if self.over {
                return;
            }
        }

        self.after_move();
    }

    fn move_player_once(&mut self) {
        if let Some(d) = self.dir_queue.pop_front() {
            self.dir = d;
        }
        let Some(&(hx, hy)) = self.snake.first() else { return };
        let (dx, dy) = self.dir.delta();
        let mut nx = hx + dx;
        let mut ny = hy + dy;

        if nx < 0 || nx >= self.w || ny < 0 || ny >= self.h {
            if self.wrap {
                nx = nx.rem_euclid(self.w);
                ny = ny.rem_euclid(self.h);
            } else if self.move_mode == "bounce" {
                self.dir = self.dir.opp();
                return;
            } else if self.solid_edges {
                self.fire_hat("on_hit", Some("edge"));
                return;
            } else {
                self.handle_collision("edge", "Hit the arena edge!");
                return;
            }
        }

        // NPC collision / interaction
        if let Some(npc) = self.npcs.iter().find(|n| n.x == nx && n.y == ny).cloned() {
            self.fire_hat("on_npc_touch", Some(&npc.id));
            if self.over {
                return;
            }
            if npc.solid {
                let had = self.fire_hat("on_interact", Some(&npc.id));
                if !had && !npc.dialogue.is_empty() && self.dialogue.is_none() {
                    self.dialogue = Some(StudioDialogue {
                        speaker: npc.name,
                        portrait: npc.sprite,
                        text: npc.dialogue,
                        choices: Vec::new(),
                        opened_at: self.elapsed_ms,
                    });
                }
                return;
            }
        }

        let obj_idx = self.objects.iter().position(|o| o.x == nx && o.y == ny);
        let obj_kind = obj_idx.map(|i| self.objects[i].kind.clone());

        if let (Some(idx), Some(kind)) = (obj_idx, &obj_kind) {
            if kind == "wall" {
                if self.solid_walls {
                    self.fire_hat("on_hit", Some("wall"));
                    return;
                }
                if self.move_mode == "bounce" {
                    self.dir = self.dir.opp();
                    return;
                }
                self.handle_collision("wall", "Crashed into a wall!");
                if self.over {
                    return;
                }
                if idx < self.objects.len() && self.objects[idx].x == nx && self.objects[idx].y == ny && self.objects[idx].kind == "wall" {
                    self.objects.remove(idx);
                }
            } else if kind == "bomb" {
                self.objects.remove(idx);
                self.sounds.push("boom".into());
                self.flash_color = Some("#ef4444".into());
                self.flash_ticks = 2;
                self.handle_collision("bomb", "Hit a bomb!");
                if self.over {
                    return;
                }
            }
        }

        if self.bots.iter().any(|b| b.alive && b.body.iter().any(|&(bx, by)| bx == nx && by == ny)) {
            self.handle_collision("bot", "Collided with a rival snake!");
            if self.over {
                return;
            }
        }

        if self.snake.len() > 1 {
            let body_len = if self.pending_grow > 0 { self.snake.len() } else { self.snake.len().saturating_sub(1) };
            if self.snake[..body_len].iter().any(|&(sx, sy)| sx == nx && sy == ny) {
                self.handle_collision("self", "Ran into yourself!");
                if self.over {
                    return;
                }
            }
        }

        if obj_kind.as_deref() == Some("portal") {
            let others: Vec<(i32, i32)> = self
                .objects
                .iter()
                .filter(|o| o.kind == "portal" && (o.x != nx || o.y != ny))
                .map(|o| (o.x, o.y))
                .collect();
            if !others.is_empty() {
                let idx = self.rng.randrange(others.len());
                let (px, py) = others[idx];
                nx = px;
                ny = py;
                self.sounds.push("portal".into());
                self.flash_color = Some("#a855f7".into());
                self.flash_ticks = 1;
            }
        }

        self.snake.insert(0, (nx, ny));
        if self.pending_grow > 0 {
            self.pending_grow -= 1;
        } else {
            self.snake.pop();
        }
        self.moved_this_tick = true;

        if let Some(fidx) = self.objects.iter().position(|o| {
            o.x == nx && o.y == ny && matches!(o.kind.as_str(), "apple" | "golden" | "poison" | "boost")
        }) {
            let food_kind = self.objects.remove(fidx).kind;
            if food_kind == "poison" {
                self.shrink_snake(2);
                self.score = (self.score - 2).max(0);
                self.sounds.push("boom".into());
                self.flash_color = Some("#a855f7".into());
                self.flash_ticks = 2;
            } else if self.grow_on_eat {
                self.pending_grow += 1;
            }
            let has_eat_hat = self.scripts.iter().any(|s| s.hat.op == "on_eat");
            if !has_eat_hat && food_kind != "poison" {
                self.score += if food_kind == "golden" { 5 } else { 1 };
                self.sounds.push("eat".into());
                self.spawn_object_random("apple", "");
            } else {
                self.fire_hat("on_eat", Some(&food_kind));
            }
        }
    }

    fn step_projectiles(&mut self) {
        let mut keep = Vec::new();
        let cur = std::mem::take(&mut self.projectiles);
        for mut p in cur {
            let (dx, dy) = p.dir.delta();
            p.x += dx;
            p.y += dy;
            p.left -= 1;
            if p.x < 0 || p.x >= self.w || p.y < 0 || p.y >= self.h || p.left <= 0 {
                continue;
            }
            if self.objects.iter().any(|o| o.kind == "wall" && o.x == p.x && o.y == p.y) {
                self.fire_hat("on_projectile_hit", Some("wall"));
                continue;
            }
            if let Some(nid) = self.npcs.iter().find(|n| n.x == p.x && n.y == p.y).map(|n| n.id.clone()) {
                self.damage_npc(&nid, p.damage);
                self.fire_hat("on_projectile_hit", Some("npc"));
                continue;
            }
            if let Some(bi) = self.bots.iter().position(|b| b.alive && b.body.iter().any(|&(bx, by)| bx == p.x && by == p.y)) {
                self.bots[bi].alive = false;
                self.fire_hat("on_projectile_hit", Some("bot"));
                continue;
            }
            keep.push(p);
        }
        self.projectiles = keep;
    }

    fn step_npcs(&mut self) {
        if self.tick % 2 != 0 {
            return;
        }
        let Some(&(hx, hy)) = self.snake.first() else { return };
        for i in 0..self.npcs.len() {
            let beh = self.npcs[i].behavior.clone();
            if beh == "idle" {
                continue;
            }
            let (nx0, ny0) = (self.npcs[i].x, self.npcs[i].y);
            let dir = match beh.as_str() {
                "wander" => Some([StudioDir::Up, StudioDir::Down, StudioDir::Left, StudioDir::Right][self.rng.randrange(4)]),
                "patrol" => Some(if self.npcs[i].patrol_dir > 0 { StudioDir::Right } else { StudioDir::Left }),
                "follow" | "chase" => {
                    if (hx - nx0).abs() >= (hy - ny0).abs() {
                        Some(if hx > nx0 { StudioDir::Right } else { StudioDir::Left })
                    } else {
                        Some(if hy > ny0 { StudioDir::Down } else { StudioDir::Up })
                    }
                }
                "flee" => {
                    if (hx - nx0).abs() >= (hy - ny0).abs() {
                        Some(if hx > nx0 { StudioDir::Left } else { StudioDir::Right })
                    } else {
                        Some(if hy > ny0 { StudioDir::Up } else { StudioDir::Down })
                    }
                }
                _ => None,
            };
            let Some(d) = dir else { continue };
            let (dx, dy) = d.delta();
            let nx = nx0 + dx;
            let ny = ny0 + dy;
            if nx < 0 || nx >= self.w || ny < 0 || ny >= self.h {
                if beh == "patrol" {
                    self.npcs[i].patrol_dir *= -1;
                }
                continue;
            }
            if self.objects.iter().any(|o| o.kind == "wall" && o.x == nx && o.y == ny) {
                if beh == "patrol" {
                    self.npcs[i].patrol_dir *= -1;
                }
                continue;
            }
            if nx == hx && ny == hy {
                let nid = self.npcs[i].id.clone();
                let nname = self.npcs[i].name.clone();
                self.fire_hat("on_npc_touch", Some(&nid));
                if beh == "chase" && !self.over {
                    self.handle_collision("npc", &format!("Caught by {nname}!"));
                }
                continue;
            }
            self.npcs[i].x = nx;
            self.npcs[i].y = ny;
        }
    }

    pub fn damage_npc(&mut self, id: &str, amount: i32) {
        let Some(idx) = self.npcs.iter().position(|n| id == "any" || n.id == id) else { return };
        self.npcs[idx].hp -= amount.max(1);
        if self.npcs[idx].hp <= 0 {
            let dead_id = self.npcs.remove(idx).id;
            self.fire_hat("on_npc_defeat", Some(&dead_id));
        }
    }

    fn after_move(&mut self) {
        if self.over {
            return;
        }
        self.step_bots();
        self.step_npcs();
        self.fire_hat("on_tick", None);
        self.check_timers();
        self.check_scores();
        if !self.over && self.goal_score > 0 && self.score >= self.goal_score as i64 {
            let msg = format!("Goal of {} reached!", self.goal_score);
            self.end_game(true, &msg);
        }
    }

    fn handle_collision(&mut self, target: &str, default_msg: &str) {
        let _ = self.fire_hat("on_hit", Some(target));
        if self.over {
            return;
        }
        if self.shield > 0 {
            self.shield -= 1;
            self.flash_color = Some("#38bdf8".into());
            self.flash_ticks = 2;
            self.sounds.push("powerup".into());
            self.show_banner(&format!("Shield absorbed {target}! ({} left)", self.shield));
            return;
        }
        self.sounds.push("lose".into());
        self.end_game(false, default_msg);
    }

    fn end_game(&mut self, won: bool, message: &str) {
        if self.over {
            return;
        }
        self.over = true;
        self.won = won;
        self.running = false;
        self.dialogue = None;
        self.end_message = if message.is_empty() {
            if won { "You Win!".into() } else { "Game Over!".into() }
        } else {
            message.into()
        };
    }

    fn step_bots(&mut self) {
        let all_dirs = [StudioDir::Up, StudioDir::Down, StudioDir::Left, StudioDir::Right];
        let snake_head = self.snake.first().copied();
        for bi in 0..self.bots.len() {
            if !self.bots[bi].alive || self.bots[bi].body.is_empty() {
                continue;
            }
            let head = self.bots[bi].body[0];
            let cur_dir = self.bots[bi].dir;
            let ai = self.bots[bi].ai.clone();
            let first_food = self
                .objects
                .iter()
                .find(|o| matches!(o.kind.as_str(), "apple" | "golden" | "boost"))
                .map(|o| (o.x, o.y));
            let target = if ai == "aggressive" {
                snake_head.unwrap_or((self.w / 2, self.h / 2))
            } else {
                first_food.or(snake_head).unwrap_or((self.w / 2, self.h / 2))
            };
            let mut best_dir = cur_dir;
            let mut best_score = -1e9f64;
            for d in all_dirs {
                if d.opp() == cur_dir {
                    continue;
                }
                let (dx, dy) = d.delta();
                let mut nx = head.0 + dx;
                let mut ny = head.1 + dy;
                if self.wrap {
                    nx = nx.rem_euclid(self.w);
                    ny = ny.rem_euclid(self.h);
                }
                if nx < 0 || nx >= self.w || ny < 0 || ny >= self.h {
                    continue;
                }
                let blocked = self.objects.iter().any(|o| (o.kind == "wall" || o.kind == "bomb") && o.x == nx && o.y == ny)
                    || self.bots[bi].body.iter().any(|&(bx, by)| bx == nx && by == ny);
                if blocked {
                    continue;
                }
                let dist = ((nx - target.0).abs() + (ny - target.1).abs()) as f64;
                let sc = -dist + self.rng.random() * if ai == "easy" { 3.5 } else { 0.6 };
                if sc > best_score {
                    best_score = sc;
                    best_dir = d;
                }
            }
            self.bots[bi].dir = best_dir;
            let (dx, dy) = best_dir.delta();
            let mut nx = head.0 + dx;
            let mut ny = head.1 + dy;
            if self.wrap {
                nx = nx.rem_euclid(self.w);
                ny = ny.rem_euclid(self.h);
            }
            if nx < 0 || nx >= self.w || ny < 0 || ny >= self.h {
                self.bots[bi].alive = false;
                continue;
            }
            self.bots[bi].body.insert(0, (nx, ny));
            if let Some(fidx) = self.objects.iter().position(|o| o.x == nx && o.y == ny && matches!(o.kind.as_str(), "apple" | "golden")) {
                self.objects.remove(fidx);
                self.spawn_object_random("apple", "");
            } else {
                self.bots[bi].body.pop();
            }
        }
    }

    fn check_timers(&mut self) {
        let sec = self.elapsed_ms / 1000.0;
        let scripts = self.scripts.clone();
        for sc in scripts {
            if sc.hat.op == "on_timer" {
                let interval = sc.hat.args["seconds"].as_f64().unwrap_or(3.0).max(0.5);
                let last = *self.timer_track.get(&sc.id).unwrap_or(&0.0);
                if sec - last >= interval {
                    self.timer_track.insert(sc.id.clone(), sec);
                    self.run_queue(VecDeque::from(sc.blocks), &sc.id);
                    if self.over {
                        break;
                    }
                }
            }
        }
    }

    fn check_scores(&mut self) {
        let scripts = self.scripts.clone();
        for sc in scripts {
            if sc.hat.op == "on_score" {
                let val = sc.hat.args["value"].as_i64().unwrap_or(10);
                if self.score >= val && !self.score_triggered.contains(&sc.id) {
                    self.score_triggered.insert(sc.id.clone());
                    self.run_queue(VecDeque::from(sc.blocks), &sc.id);
                    if self.over {
                        break;
                    }
                }
            }
        }
    }

    fn fire_hat(&mut self, op: &str, filter: Option<&str>) -> bool {
        let scripts = self.scripts.clone();
        let mut matched = false;
        for sc in scripts {
            if sc.hat.op != op {
                continue;
            }
            match op {
                "on_eat" => {
                    let f = sc.hat.args["food"].as_str().unwrap_or("any");
                    if f != "any" && Some(f) != filter {
                        continue;
                    }
                }
                "on_hit" => {
                    if sc.hat.args["target"].as_str() != filter {
                        continue;
                    }
                }
                "on_key" => {
                    if sc.hat.args["key"].as_str() != filter {
                        continue;
                    }
                }
                "on_interact" | "on_npc_touch" | "on_npc_defeat" => {
                    let nid = sc.hat.args["npc_id"].as_str().unwrap_or("any");
                    if nid != "any" && Some(nid) != filter {
                        continue;
                    }
                }
                "on_dialogue_choice" => {
                    if sc.hat.args["choice_id"].as_str() != filter {
                        continue;
                    }
                }
                "on_fn" => {
                    if sc.hat.args["name"].as_str() != filter {
                        continue;
                    }
                }
                "on_projectile_hit" => {
                    let t = sc.hat.args["target"].as_str().unwrap_or("any");
                    if t != "any" && Some(t) != filter {
                        continue;
                    }
                }
                _ => {}
            }
            matched = true;
            self.run_queue(VecDeque::from(sc.blocks), &sc.id);
            if self.over {
                break;
            }
        }
        matched
    }

    fn run_queue(&mut self, mut queue: VecDeque<StudioBlock>, script_id: &str) {
        let mut ops = 0usize;
        while let Some(blk) = queue.pop_front() {
            if self.over {
                return;
            }
            ops += 1;
            if ops > STEP_BUDGET {
                return;
            }
            match blk.op.as_str() {
                "wait_ticks" => {
                    let w = blk.args["ticks"].as_i64().unwrap_or(1).clamp(1, 100) as i32;
                    self.threads.push(WaitingThread { wait: w, queue, script_id: script_id.into() });
                    return;
                }
                "repeat" => {
                    let times = blk.args["times"].as_i64().unwrap_or(1).clamp(1, 25) as usize;
                    for _ in 0..times {
                        for b in blk.body.iter().rev() {
                            queue.push_front(b.clone());
                        }
                    }
                }
                "if" => {
                    if self.eval_cond(&blk.args["cond"]) {
                        for b in blk.body.iter().rev() {
                            queue.push_front(b.clone());
                        }
                    }
                }
                "if_else" => {
                    let branch = if self.eval_cond(&blk.args["cond"]) { &blk.body } else { &blk.else_body };
                    for b in branch.iter().rev() {
                        queue.push_front(b.clone());
                    }
                }
                "call_fn" => {
                    let fname = blk.args["name"].as_str().unwrap_or("");
                    for sc in self.scripts.clone() {
                        if sc.hat.op == "on_fn" && sc.hat.args["name"].as_str() == Some(fname) {
                            for b in sc.blocks.iter().rev() {
                                queue.push_front(b.clone());
                            }
                            break;
                        }
                    }
                }
                _ => self.exec_block(&blk.op, &blk.args),
            }
        }
    }

    fn eval_cond(&mut self, c: &Value) -> bool {
        let op = c["op"].as_str().unwrap_or("");
        let cmp_op = c["cmp"].as_str().unwrap_or(">=");
        let cmp = |l: f64, r: f64| match cmp_op {
            ">" => l > r,
            "<" => l < r,
            ">=" => l >= r,
            "<=" => l <= r,
            "==" => (l - r).abs() < 1e-6,
            _ => false,
        };
        match op {
            "score_cmp" => cmp(self.score as f64, c["value"].as_f64().unwrap_or(0.0)),
            "length_cmp" => cmp(self.snake.len() as f64, c["value"].as_f64().unwrap_or(0.0)),
            "time_cmp" => cmp(self.elapsed_ms / 1000.0, c["value"].as_f64().unwrap_or(0.0)),
            "var_cmp" => {
                let name = c["name"].as_str().unwrap_or("v");
                cmp(*self.vars.get(name).unwrap_or(&0.0), c["value"].as_f64().unwrap_or(0.0))
            }
            "chance" => self.rng.random() * 100.0 < c["pct"].as_f64().unwrap_or(0.0),
            "has_shield" => self.shield > 0,
            "has_flag" => *self.flags.get(c["name"].as_str().unwrap_or("")).unwrap_or(&false),
            "has_item" => {
                let item = c["item"].as_str().unwrap_or("key");
                let have = *self.items.get(item).unwrap_or(&0) as f64;
                cmp(have, c["value"].as_f64().unwrap_or(1.0))
            }
            "npc_exists" => {
                let nid = c["npc_id"].as_str().unwrap_or("any");
                if nid == "any" { !self.npcs.is_empty() } else { self.npcs.iter().any(|n| n.id == nid) }
            }
            "near_npc" => {
                let Some(&(hx, hy)) = self.snake.first() else { return false };
                let nid = c["npc_id"].as_str().unwrap_or("any");
                let dist = c["dist"].as_i64().unwrap_or(2) as i32;
                self.npcs.iter().any(|n| (nid == "any" || n.id == nid) && (n.x - hx).abs() + (n.y - hy).abs() <= dist)
            }
            "count_cmp" => {
                let kind = c["kind"].as_str().unwrap_or("food");
                let n = match kind {
                    "bots" => self.bots.iter().filter(|b| b.alive).count(),
                    "npcs" => self.npcs.len(),
                    "food" => self.objects.iter().filter(|o| matches!(o.kind.as_str(), "apple" | "golden" | "poison" | "boost")).count(),
                    "walls" => self.objects.iter().filter(|o| o.kind == "wall").count(),
                    "bombs" => self.objects.iter().filter(|o| o.kind == "bomb").count(),
                    "portals" => self.objects.iter().filter(|o| o.kind == "portal").count(),
                    _ => 0,
                };
                cmp(n as f64, c["value"].as_f64().unwrap_or(0.0))
            }
            _ => false,
        }
    }

    fn exec_block(&mut self, op: &str, a: &Value) {
        match op {
            "set_move_mode" => {
                let m = a["mode"].as_str().unwrap_or("snake");
                if VALID_MOVE_MODES.contains(&m) {
                    self.move_mode = m.into();
                }
            }
            "set_speed" => self.tick_ms = a["ms"].as_i64().unwrap_or(120).clamp(45, 400) as i32,
            "change_speed" => self.tick_ms = (self.tick_ms + a["delta"].as_i64().unwrap_or(0) as i32).clamp(45, 400),
            "grow" => self.pending_grow += a["amount"].as_i64().unwrap_or(1).clamp(1, 20) as i32,
            "shrink" => self.shrink_snake(a["amount"].as_i64().unwrap_or(1).clamp(1, 20) as usize),
            "set_snake_color" => if let Some(c) = a["color"].as_str() { self.snake_color = c.into(); },
            "set_player_sprite" => {
                self.head_sprite = a["head"].as_str().unwrap_or("").into();
                self.body_sprite = a["body"].as_str().unwrap_or("").into();
            }
            "teleport_random" => {
                if let Some((x, y)) = self.free_spot() {
                    if let Some(h) = self.snake.first_mut() { *h = (x, y); }
                }
            }
            "teleport_xy" => {
                if let Some(h) = self.snake.first_mut() {
                    h.0 = (a["x"].as_i64().unwrap_or(0) as i32).clamp(0, self.w - 1);
                    h.1 = (a["y"].as_i64().unwrap_or(0) as i32).clamp(0, self.h - 1);
                }
            }
            "turn" => {
                let dir_str = a["dir"].as_str().unwrap_or("random");
                let d = if dir_str == "random" {
                    [StudioDir::Up, StudioDir::Down, StudioDir::Left, StudioDir::Right][self.rng.randrange(4)]
                } else {
                    StudioDir::from_str(dir_str).unwrap_or(self.dir)
                };
                self.queue_dir(d);
            }
            "dash" => {
                let steps = a["steps"].as_i64().unwrap_or(3).clamp(1, 8);
                for _ in 0..steps {
                    if self.over { break; }
                    self.move_player_once();
                }
            }
            "give_shield" => self.shield = (self.shield + a["hits"].as_i64().unwrap_or(1).clamp(1, 20) as i32).min(20),
            "reverse_snake" => {
                if self.snake.len() >= 2 {
                    self.snake.reverse();
                    let dx = self.snake[0].0 - self.snake[1].0;
                    let dy = self.snake[0].1 - self.snake[1].1;
                    self.dir = if dx > 0 { StudioDir::Right } else if dx < 0 { StudioDir::Left } else if dy > 0 { StudioDir::Down } else { StudioDir::Up };
                    self.dir_queue.clear();
                }
            }
            "set_wrap" => self.wrap = a["enabled"].as_bool().unwrap_or(true),
            "set_solid_walls" => self.solid_walls = a["enabled"].as_bool().unwrap_or(true),
            "set_grow_on_eat" => self.grow_on_eat = a["enabled"].as_bool().unwrap_or(true),
            "shoot_projectile" => {
                if let Some(&(hx, hy)) = self.snake.first() {
                    if self.projectiles.len() < 24 {
                        self.projectiles.push(StudioProjectile {
                            x: hx,
                            y: hy,
                            dir: self.dir,
                            color: a["color"].as_str().unwrap_or("#38bdf8").into(),
                            sprite: a["sprite"].as_str().unwrap_or("").into(),
                            left: a["range"].as_i64().unwrap_or(12).clamp(2, 30) as i32,
                            damage: a["damage"].as_i64().unwrap_or(1).clamp(1, 50) as i32,
                        });
                    }
                }
            }
            "spawn_random" => self.spawn_object_random(a["kind"].as_str().unwrap_or("apple"), a["sprite"].as_str().unwrap_or("")),
            "spawn_xy" => {
                if self.objects.len() < 160 {
                    let x = (a["x"].as_i64().unwrap_or(0) as i32).clamp(0, self.w - 1);
                    let y = (a["y"].as_i64().unwrap_or(0) as i32).clamp(0, self.h - 1);
                    self.objects.push(StudioObj {
                        x, y, kind: a["kind"].as_str().unwrap_or("wall").into(), sprite: a["sprite"].as_str().unwrap_or("").into(),
                    });
                }
            }
            "set_tile" => {
                let x = (a["x"].as_i64().unwrap_or(0) as i32).clamp(0, self.w - 1);
                let y = (a["y"].as_i64().unwrap_or(0) as i32).clamp(0, self.h - 1);
                let tile = a["tile"].as_str().unwrap_or("grass");
                if tile == "floor" {
                    self.tiles.remove(&(x, y));
                } else if VALID_TILES.contains(&tile) {
                    self.tiles.insert((x, y), tile.into());
                }
            }
            "clear_tiles" => self.tiles.clear(),
            "clear_objects" => match a["kind"].as_str().unwrap_or("walls") {
                "all" => { self.objects.clear(); self.bots.clear(); self.npcs.clear(); self.projectiles.clear(); }
                "food" => self.objects.retain(|o| !matches!(o.kind.as_str(), "apple" | "golden" | "poison" | "boost")),
                "walls" => self.objects.retain(|o| o.kind != "wall"),
                "bombs" => self.objects.retain(|o| o.kind != "bomb"),
                "portals" => self.objects.retain(|o| o.kind != "portal"),
                "bots" => self.bots.clear(),
                "npcs" => self.npcs.clear(),
                "projectiles" => self.projectiles.clear(),
                _ => {}
            },
            "spawn_npc" => {
                if self.npcs.len() < 24 {
                    let id = a["id"].as_str().unwrap_or("npc1").to_string();
                    let hp = a["hp"].as_i64().unwrap_or(3).clamp(1, 999) as i32;
                    let npc = StudioNpc {
                        id: id.clone(),
                        name: a["name"].as_str().unwrap_or("Villager").into(),
                        x: (a["x"].as_i64().unwrap_or(4) as i32).clamp(0, self.w - 1),
                        y: (a["y"].as_i64().unwrap_or(4) as i32).clamp(0, self.h - 1),
                        sprite: a["sprite"].as_str().unwrap_or("").into(),
                        color: a["color"].as_str().unwrap_or("#38bdf8").into(),
                        behavior: a["behavior"].as_str().unwrap_or("idle").into(),
                        solid: a["solid"].as_bool().unwrap_or(true),
                        hp,
                        max_hp: hp,
                        dialogue: String::new(),
                        say: String::new(),
                        say_ticks: 0,
                        patrol_dir: 1,
                    };
                    if let Some(pos) = self.npcs.iter().position(|n| n.id == id) {
                        self.npcs[pos] = npc;
                    } else {
                        self.npcs.push(npc);
                    }
                }
            }
            "move_npc" => {
                let nid = a["id"].as_str().unwrap_or("");
                let dstr = a["dir"].as_str().unwrap_or("random");
                let head = self.snake.first().copied().unwrap_or((0, 0));
                if let Some(n) = self.npcs.iter_mut().find(|n| n.id == nid) {
                    let dir = match dstr {
                        "random" => Some([StudioDir::Up, StudioDir::Down, StudioDir::Left, StudioDir::Right][self.rng.randrange(4)]),
                        "toward_player" => Some(if (head.0 - n.x).abs() >= (head.1 - n.y).abs() {
                            if head.0 > n.x { StudioDir::Right } else { StudioDir::Left }
                        } else if head.1 > n.y { StudioDir::Down } else { StudioDir::Up }),
                        "away_player" => Some(if (head.0 - n.x).abs() >= (head.1 - n.y).abs() {
                            if head.0 > n.x { StudioDir::Left } else { StudioDir::Right }
                        } else if head.1 > n.y { StudioDir::Up } else { StudioDir::Down }),
                        s => StudioDir::from_str(s),
                    };
                    if let Some(d) = dir {
                        let (dx, dy) = d.delta();
                        n.x = (n.x + dx).clamp(0, self.w - 1);
                        n.y = (n.y + dy).clamp(0, self.h - 1);
                    }
                }
            }
            "set_npc_behavior" => {
                let nid = a["id"].as_str().unwrap_or("");
                let beh = a["behavior"].as_str().unwrap_or("wander");
                if VALID_NPC_BEHAVIORS.contains(&beh) {
                    if let Some(n) = self.npcs.iter_mut().find(|n| n.id == nid) {
                        n.behavior = beh.into();
                    }
                }
            }
            "set_npc_sprite" => {
                let nid = a["id"].as_str().unwrap_or("");
                if let Some(n) = self.npcs.iter_mut().find(|n| n.id == nid) {
                    n.sprite = a["sprite"].as_str().unwrap_or("").into();
                }
            }
            "npc_say" => {
                let nid = a["id"].as_str().unwrap_or("");
                if let Some(n) = self.npcs.iter_mut().find(|n| n.id == nid) {
                    n.say = a["text"].as_str().unwrap_or("").into();
                    n.say_ticks = 26;
                }
            }
            "damage_npc" => self.damage_npc(a["id"].as_str().unwrap_or("any"), a["amount"].as_i64().unwrap_or(1) as i32),
            "remove_npc" => {
                let nid = a["id"].as_str().unwrap_or("");
                self.npcs.retain(|n| n.id != nid);
            }
            "show_dialogue" => {
                let choices: Vec<DialogueChoice> = a["choices"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .take(3)
                            .filter_map(|c| {
                                let label = c["label"].as_str()?.trim();
                                let id = c["id"].as_str()?.trim();
                                if label.is_empty() || id.is_empty() { None } else { Some(DialogueChoice { label: label.into(), id: id.into() }) }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.dialogue = Some(StudioDialogue {
                    speaker: a["speaker"].as_str().unwrap_or("Narrator").into(),
                    portrait: a["portrait"].as_str().unwrap_or("").into(),
                    text: a["text"].as_str().unwrap_or("").into(),
                    choices,
                    opened_at: self.elapsed_ms,
                });
            }
            "close_dialogue" => self.dialogue = None,
            "spawn_bot" => {
                if self.bots.iter().filter(|b| b.alive).count() < 6 {
                    if let Some((sx, sy)) = self.free_spot() {
                        self.bots.push(StudioBot {
                            body: vec![(sx, sy), ((sx - 1).max(0), sy), ((sx - 2).max(0), sy)],
                            dir: StudioDir::Right,
                            ai: a["ai"].as_str().unwrap_or("easy").into(),
                            color: a["color"].as_str().unwrap_or("#f97316").into(),
                            alive: true,
                        });
                    }
                }
            }
            "set_theme" => {
                let th = a["theme"].as_str().unwrap_or("neon");
                if VALID_THEMES.contains(&th) { self.theme = th.into(); }
            }
            "flash_screen" => { self.flash_color = Some(a["color"].as_str().unwrap_or("#facc15").into()); self.flash_ticks = 2; }
            "play_sound" => self.sounds.push(a["sound"].as_str().unwrap_or("eat").into()),
            "change_score" => self.score += a["delta"].as_i64().unwrap_or(0),
            "set_score" => self.score = a["value"].as_i64().unwrap_or(0),
            "set_var" => { self.vars.insert(a["name"].as_str().unwrap_or("v").into(), a["value"].as_f64().unwrap_or(0.0)); }
            "change_var" => {
                let name = a["name"].as_str().unwrap_or("v").to_string();
                let cur = *self.vars.get(&name).unwrap_or(&0.0);
                self.vars.insert(name, cur + a["delta"].as_f64().unwrap_or(0.0));
            }
            "set_flag" => { self.flags.insert(a["name"].as_str().unwrap_or("flag").into(), a["value"].as_bool().unwrap_or(true)); }
            "give_item" => {
                let item = a["item"].as_str().unwrap_or("key").to_string();
                let cur = *self.items.get(&item).unwrap_or(&0);
                self.items.insert(item, cur + a["amount"].as_i64().unwrap_or(1).max(1));
            }
            "take_item" => {
                let item = a["item"].as_str().unwrap_or("key").to_string();
                let cur = *self.items.get(&item).unwrap_or(&0);
                let next = (cur - a["amount"].as_i64().unwrap_or(1).max(1)).max(0);
                if next == 0 { self.items.remove(&item); } else { self.items.insert(item, next); }
            }
            "show_banner" => self.show_banner(a["text"].as_str().unwrap_or("")),
            "win_game" => self.end_game(true, a["message"].as_str().unwrap_or("You Win!")),
            "lose_game" => self.end_game(false, a["message"].as_str().unwrap_or("Game Over!")),
            _ => {}
        }
    }

    fn shrink_snake(&mut self, amount: usize) {
        let min_len = if self.move_mode == "snake" { 2 } else { 1 };
        for _ in 0..amount {
            if self.snake.len() > min_len {
                self.snake.pop();
            }
        }
    }

    fn free_spot(&mut self) -> Option<(i32, i32)> {
        let mut used: HashSet<(i32, i32)> = HashSet::new();
        for &s in &self.snake { used.insert(s); }
        for o in &self.objects { used.insert((o.x, o.y)); }
        for n in &self.npcs { used.insert((n.x, n.y)); }
        for b in &self.bots { if b.alive { for &s in &b.body { used.insert(s); } } }
        for _ in 0..80 {
            let x = self.rng.randrange(self.w as usize) as i32;
            let y = self.rng.randrange(self.h as usize) as i32;
            if !used.contains(&(x, y)) {
                return Some((x, y));
            }
        }
        None
    }

    fn spawn_object_random(&mut self, kind: &str, sprite: &str) {
        if self.objects.len() >= 160 {
            return;
        }
        if let Some((x, y)) = self.free_spot() {
            self.objects.push(StudioObj { x, y, kind: kind.into(), sprite: sprite.into() });
        }
    }

    fn show_banner(&mut self, text: &str) {
        self.banner = text.into();
        self.banner_until = self.elapsed_ms + 3200.0;
    }

    pub fn take_sounds(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sounds)
    }
}

// ---- Theme colors & native renderer (with PNG sprites, painted tiles, NPCs, bubbles & dialogue box)

pub struct StudioThemeColors {
    pub bg: Color,
    pub grid: Color,
    pub wall: Color,
    pub wall_border: Color,
}

pub fn theme_colors(name: &str) -> StudioThemeColors {
    match name {
        "forest" => StudioThemeColors { bg: rgb(7, 26, 16), grid: rgb(16, 50, 32), wall: rgb(63, 98, 18), wall_border: rgb(132, 204, 22) },
        "lava" => StudioThemeColors { bg: rgb(26, 8, 6), grid: rgb(51, 18, 13), wall: rgb(124, 45, 18), wall_border: rgb(249, 115, 22) },
        "ice" => StudioThemeColors { bg: rgb(8, 22, 38), grid: rgb(16, 45, 71), wall: rgb(2, 132, 199), wall_border: rgb(125, 211, 252) },
        "retro" => StudioThemeColors { bg: rgb(14, 26, 8), grid: rgb(27, 51, 16), wall: rgb(77, 124, 15), wall_border: rgb(163, 230, 53) },
        "void" => StudioThemeColors { bg: rgb(13, 6, 28), grid: rgb(31, 17, 61), wall: rgb(91, 33, 182), wall_border: rgb(192, 132, 252) },
        _ => StudioThemeColors { bg: rgb(9, 13, 26), grid: rgb(19, 32, 59), wall: rgb(51, 65, 85), wall_border: rgb(100, 116, 139) },
    }
}

pub fn tile_color(name: &str) -> Option<Color> {
    match name {
        "grass" => Some(alpha(rgb(34, 197, 94), 0.24)),
        "water" => Some(alpha(rgb(56, 189, 248), 0.36)),
        "lava" => Some(alpha(rgb(249, 115, 22), 0.38)),
        "ice" => Some(alpha(rgb(186, 230, 253), 0.34)),
        "path" => Some(alpha(rgb(180, 140, 90), 0.32)),
        "sand" => Some(alpha(rgb(250, 204, 21), 0.28)),
        _ => None,
    }
}

fn draw_sprite_in_cell(eng: &StudioEngine, id: &str, px: f32, py: f32, cell: f32) -> bool {
    let Some(b64) = eng.sprite_png(id) else { return false };
    let Some(tex) = sprite_texture(b64) else { return false };
    draw_texture_ex(
        &tex,
        px + 1.0,
        py + 1.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2((cell - 2.0).max(2.0), (cell - 2.0).max(2.0))),
            ..Default::default()
        },
    );
    true
}

/// Resolve ordinary Crustacean checkerboard `BoardColors` for a Studio theme.
/// `"pack"` and `"neon"` (the legacy default) use the player's equipped board pack directly;
/// biome themes use rich ordinary-style checkerboard palettes.
pub fn studio_board_colors(theme: &str, pack_colors: BoardColors) -> BoardColors {
    match theme {
        "forest" => BoardColors {
            light: rgb(134, 191, 92),
            dark: rgb(122, 179, 82),
            sand: rgb(206, 178, 134),
            sand_dark: rgb(192, 165, 122),
            border: rgb(56, 102, 46),
            header: rgb(44, 82, 36),
        },
        "lava" => BoardColors {
            light: rgb(82, 42, 38),
            dark: rgb(70, 34, 32),
            sand: rgb(130, 68, 42),
            sand_dark: rgb(116, 58, 36),
            border: rgb(138, 48, 28),
            header: rgb(110, 36, 22),
        },
        "ice" => BoardColors {
            light: rgb(186, 226, 245),
            dark: rgb(170, 214, 238),
            sand: rgb(218, 236, 248),
            sand_dark: rgb(204, 226, 242),
            border: rgb(44, 116, 166),
            header: rgb(32, 92, 138),
        },
        "retro" => BoardColors {
            light: rgb(155, 188, 15),
            dark: rgb(139, 172, 15),
            sand: rgb(176, 198, 56),
            sand_dark: rgb(162, 184, 48),
            border: rgb(48, 98, 48),
            header: rgb(15, 56, 15),
        },
        "void" => BoardColors {
            light: rgb(46, 34, 78),
            dark: rgb(38, 27, 66),
            sand: rgb(74, 52, 114),
            sand_dark: rgb(64, 44, 100),
            border: rgb(94, 52, 156),
            header: rgb(72, 38, 124),
        },
        _ => pack_colors,
    }
}

/// Build a temporary solid-color `Skin` from a hex color (for bots or custom-colored snakes).
fn solid_skin(hex_color: &str) -> Skin {
    let c = hex(hex_color);
    Skin {
        id: "studio_custom".into(),
        name: "Custom".into(),
        rarity: "common".into(),
        pattern: "solid".into(),
        colors: vec![c],
        outline: None,
        glow: false,
        price: None,
        series: String::new(),
    }
}

/// Draw the Studio arena with the exact ordinary Crustacean map look (checkerboard Pack tiles,
/// framed rounded border, ordinary fruit & 3D beveled walls, smooth interpolated snake using the
/// player's equipped skin) plus custom PNG sprites, painted terrain, NPCs, bubbles & dialogue box.
/// Returns `Some(choice_index)` if a dialogue choice was clicked, or `Some(usize::MAX)` for Continue.
#[allow(clippy::too_many_arguments)]
pub fn draw_studio_board(
    eng: &StudioEngine,
    rect: Rect,
    ui: &mut Ui,
    pack_colors: BoardColors,
    equipped_skin: &Skin,
    now_ms: f64,
    force_equipped_skin: bool,
) -> Option<usize> {
    let colors = studio_board_colors(&eng.theme, pack_colors);
    let time = now_ms / 1000.0;

    // Fit square cells cleanly inside `rect` leaving room for the ordinary rounded board frame
    let margin = 10.0;
    let avail_w = (rect.w - margin * 2.0).max(16.0);
    let avail_h = (rect.h - margin * 2.0).max(16.0);
    let cell = (avail_w / eng.w as f32).min(avail_h / eng.h as f32).floor().max(4.0);
    let bw = cell * eng.w as f32;
    let bh = cell * eng.h as f32;
    let ox = (rect.x + (rect.w - bw) / 2.0).round();
    let oy = (rect.y + (rect.h - bh) / 2.0).round();
    let board = Rect::new(ox, oy, bw, bh);

    // Ordinary Crustacean board frame (drop shadow + rounded pack border)
    let pad = (cell * 0.22).max(4.0);
    rounded(Rect::new(ox - pad, oy - pad + 4.0, bw + pad * 2.0, bh + pad * 2.0), pad * 1.5, alpha(BLACK, 0.3));
    rounded(Rect::new(ox - pad, oy - pad, bw + pad * 2.0, bh + pad * 2.0), pad * 1.5, colors.border);

    // Checkerboard tiles (identical to render.rs)
    for y in 0..eng.h {
        for x in 0..eng.w {
            let col = colors.tile(x, y, false);
            draw_rectangle(ox + x as f32 * cell, oy + y as f32 * cell, cell + 0.5, cell + 0.5, col);
        }
    }

    // Painted terrain overlays (grass, water, lava, ice, path, sand)
    for (&(tx, ty), tname) in &eng.tiles {
        let px = ox + tx as f32 * cell;
        let py = oy + ty as f32 * cell;
        if tname == "sand" {
            draw_rectangle(px, py, cell + 0.5, cell + 0.5, colors.tile(tx, ty, true));
        } else if let Some(col) = tile_color(tname) {
            draw_rectangle(px, py, cell + 0.5, cell + 0.5, col);
        }
    }

    // Objects (ordinary Crustacean fruit, beveled walls, spinning portals, shields & mines unless PNG sprite overrides)
    for o in &eng.objects {
        let px = ox + o.x as f32 * cell;
        let py = oy + o.y as f32 * cell;
        let sp_id = if !o.sprite.is_empty() {
            o.sprite.as_str()
        } else if o.kind == "wall" {
            eng.wall_sprite.as_str()
        } else if o.kind == "apple" {
            eng.food_sprite.as_str()
        } else {
            ""
        };
        if draw_sprite_in_cell(eng, sp_id, px, py, cell) {
            continue;
        }
        let p = vec2(px + cell * 0.5, py + cell * 0.5);
        let pulse = 1.0 + 0.04 * ((time * 4.0 + o.x as f64 * 0.7) as f32).sin();
        match o.kind.as_str() {
            "wall" => {
                // Exact 3D beveled wall from render.rs
                let base = rgb(98, 78, 64);
                rounded(Rect::new(px + cell * 0.04, py + cell * 0.1, cell * 0.92, cell * 0.9), cell * 0.16, darken(base, 0.35));
                rounded(Rect::new(px + cell * 0.04, py + cell * 0.02, cell * 0.92, cell * 0.86), cell * 0.16, base);
                rounded(Rect::new(px + cell * 0.14, py + cell * 0.1, cell * 0.72, cell * 0.2), cell * 0.1, alpha(WHITE, 0.18));
            }
            "apple" => {
                draw_fruit("apple", p, cell * 0.4 * pulse);
            }
            "golden" => {
                crate::ui::glow(p.x, p.y, cell * 0.62 * pulse, C_GOLD, 1.3);
                draw_circle(p.x + cell * 0.03, p.y + cell * 0.06, cell * 0.36 * pulse, alpha(BLACK, 0.22));
                draw_circle(p.x, p.y + cell * 0.03, cell * 0.36 * pulse, rgb(250, 204, 21));
                draw_circle(p.x - cell * 0.11, p.y - cell * 0.09, cell * 0.11 * pulse, alpha(WHITE, 0.45));
                draw_line(p.x, p.y - cell * 0.28 * pulse, p.x + cell * 0.08, p.y - cell * 0.45 * pulse, (cell * 0.08).max(1.5), rgb(120, 80, 30));
                draw_ellipse(p.x + cell * 0.16, p.y - cell * 0.34 * pulse, cell * 0.14 * pulse, cell * 0.07 * pulse, -20.0, rgb(90, 200, 80));
            }
            "poison" => {
                poison_fruit(p, cell * 0.36 * pulse, time);
            }
            "boost" => {
                let bob = ((time * 3.0 + o.x as f64) as f32).sin() * cell * 0.04;
                shield_icon(p + vec2(0.0, bob), cell * 0.38, rgb(47, 128, 237));
            }
            "bomb" => {
                // Exact spiky mine from render.rs
                draw_circle(p.x, p.y, cell * 0.28, rgb(40, 40, 46));
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_4;
                    draw_line(p.x, p.y, p.x + a.cos() * cell * 0.4, p.y + a.sin() * cell * 0.4, (cell * 0.07).max(1.5), rgb(40, 40, 46));
                }
                draw_circle(p.x - cell * 0.08, p.y - cell * 0.08, cell * 0.07, WHITE);
            }
            "portal" => {
                let pc = PORTAL_COLORS[2];
                let spin = time as f32 * 2.0;
                for k in 0..3 {
                    let rr = cell * (0.44 - k as f32 * 0.05);
                    draw_poly_lines(p.x, p.y, 12, rr, spin.to_degrees() * (1.0 + k as f32 * 0.3), (cell * 0.05).max(1.5), alpha(pc, 0.8));
                }
                draw_circle(p.x, p.y, cell * 0.24, alpha(pc, 0.25));
            }
            _ => {}
        }
    }

    // NPCs
    for n in &eng.npcs {
        let px = ox + n.x as f32 * cell;
        let py = oy + n.y as f32 * cell;
        if !draw_sprite_in_cell(eng, &n.sprite, px, py, cell) {
            let col = rgbt(hex(&n.color));
            draw_circle(px + cell / 2.0, py + cell / 2.0 + cell * 0.08, cell * 0.38, alpha(BLACK, 0.22));
            draw_circle(px + cell / 2.0, py + cell / 2.0, cell * 0.38, col);
            draw_circle(px + cell * 0.36, py + cell * 0.42, (cell * 0.09).max(1.5), WHITE);
            draw_circle(px + cell * 0.64, py + cell * 0.42, (cell * 0.09).max(1.5), WHITE);
            draw_circle(px + cell * 0.36, py + cell * 0.42, (cell * 0.045).max(1.0), rgb(20, 24, 32));
            draw_circle(px + cell * 0.64, py + cell * 0.42, (cell * 0.045).max(1.0), rgb(20, 24, 32));
        }
        if cell >= 16.0 {
            let nw = ui.measure(&n.name, 10.5, true) + 10.0 * ui.u;
            let nr = Rect::new(px + cell / 2.0 - nw / 2.0, py - 15.0 * ui.u, nw, 15.0 * ui.u);
            rounded(nr, 5.0 * ui.u, alpha(BLACK, 0.55));
            ui.text(&n.name, nr.x + nr.w / 2.0, nr.y + nr.h / 2.0, 10.5, WHITE, Align::Center, true);
        }
        if n.hp < n.max_hp && n.max_hp > 1 {
            let frac = (n.hp as f32 / n.max_hp as f32).clamp(0.0, 1.0);
            draw_rectangle(px + 2.0, py + cell - 4.0, cell - 4.0, 3.0, rgb(30, 41, 59));
            draw_rectangle(px + 2.0, py + cell - 4.0, (cell - 4.0) * frac, 3.0, rgb(239, 68, 68));
        }
        if !n.say.is_empty() && n.say_ticks > 0 {
            let bw = (ui.measure(&n.say, 11.0, true) + 16.0 * ui.u).min(210.0 * ui.u);
            let bh = 22.0 * ui.u;
            let bx = (px + cell / 2.0 - bw / 2.0).clamp(rect.x + 6.0, rect.x + rect.w - bw - 6.0);
            let by = (py - bh - 18.0 * ui.u).max(rect.y + 6.0);
            let br = Rect::new(bx, by, bw, bh);
            rounded(br, 6.0 * ui.u, alpha(rgb(15, 23, 42), 0.94));
            rounded_outline(br, 6.0 * ui.u, 1.0, C_GOLD);
            let sf = ui.fit(&n.say, 11.0, true, bw - 10.0 * ui.u);
            ui.text(&sf, br.x + br.w / 2.0, br.y + br.h / 2.0, 11.0, C_GOLD, Align::Center, true);
        }
    }

    // Projectiles
    for p in &eng.projectiles {
        let px = ox + p.x as f32 * cell;
        let py = oy + p.y as f32 * cell;
        if !draw_sprite_in_cell(eng, &p.sprite, px, py, cell) {
            let c = rgbt(hex(&p.color));
            draw_circle(px + cell / 2.0, py + cell / 2.0, (cell * 0.24).max(3.0), c);
            draw_circle(px + cell / 2.0, py + cell / 2.0, (cell * 0.12).max(1.8), WHITE);
        }
    }

    // Bots (smooth ordinary snake rendering)
    for b in &eng.bots {
        if b.alive {
            let bskin = solid_skin(&b.color);
            draw_studio_snake_skinned(eng, &b.body, &b.body, 1.0, &bskin, b.dir, &board, cell, now_ms, false, false, "", "");
        }
    }

    // Player (smooth interpolated ordinary snake using equipped skin unless custom PNG sprite overrides!)
    let interp_t = if eng.running && !eng.over && eng.moved_this_tick && eng.dialogue.is_none() {
        (eng.acc_ms / eng.tick_ms.max(1) as f64).clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    let custom_skin;
    let active_skin: &Skin = if force_equipped_skin || eng.use_equipped_skin {
        equipped_skin
    } else {
        custom_skin = solid_skin(&eng.snake_color);
        &custom_skin
    };
    let head_sp = if force_equipped_skin { "" } else { eng.head_sprite.as_str() };
    let body_sp = if force_equipped_skin { "" } else { eng.body_sprite.as_str() };
    draw_studio_snake_skinned(
        eng,
        &eng.snake,
        &eng.prev_snake,
        interp_t,
        active_skin,
        eng.dir,
        &board,
        cell,
        now_ms,
        eng.shield > 0,
        eng.over && !eng.won,
        head_sp,
        body_sp,
    );

    if eng.flash_ticks > 0 {
        if let Some(fc) = &eng.flash_color {
            rounded(board, pad, alpha(rgbt(hex(fc)), 0.24));
        }
    }

    // RPG Dialogue Box Overlay (with Portrait PNG + Choices!)
    let mut picked = None;
    if let Some(dlg) = &eng.dialogue {
        let u = ui.u;
        let bh = (128.0 * u).min(rect.h * 0.44).max(96.0 * u);
        let dr = Rect::new(rect.x + 12.0 * u, rect.y + rect.h - bh - 10.0 * u, rect.w - 24.0 * u, bh);
        rounded(dr, 12.0 * u, alpha(rgb(10, 16, 28), 0.96));
        rounded_outline(dr, 12.0 * u, 2.0, C_BLUE);

        let mut tx = dr.x + 14.0 * u;
        if !dlg.portrait.is_empty() {
            let ps = (bh - 22.0 * u).min(86.0 * u);
            let pr = Rect::new(dr.x + 12.0 * u, dr.y + (bh - ps) / 2.0, ps, ps);
            rounded(pr, 8.0 * u, CARD_HI);
            rounded_outline(pr, 8.0 * u, 1.5, alpha(C_GOLD, 0.6));
            if let Some(b64) = eng.sprite_png(&dlg.portrait) {
                if let Some(tex) = sprite_texture(b64) {
                    draw_texture_ex(
                        &tex,
                        pr.x + 3.0,
                        pr.y + 3.0,
                        WHITE,
                        DrawTextureParams { dest_size: Some(vec2(pr.w - 6.0, pr.h - 6.0)), ..Default::default() },
                    );
                }
            }
            tx = pr.x + pr.w + 14.0 * u;
        }
        let tw = (dr.x + dr.w - tx - 14.0 * u).max(80.0 * u);
        ui.text(&dlg.speaker, tx, dr.y + 18.0 * u, 15.0, C_GOLD, Align::Left, true);
        ui.wrapped(&dlg.text, tx, dr.y + 32.0 * u, tw, 13.0, INK, false);

        let cy = dr.y + dr.h - 36.0 * u;
        if dlg.choices.is_empty() {
            let cr = Rect::new(dr.x + dr.w - 148.0 * u, cy, 136.0 * u, 28.0 * u);
            if ui.button("Continue [Space]", cr, crate::ui::Style::Primary) {
                picked = Some(usize::MAX);
            }
        } else {
            let n = dlg.choices.len();
            let gap = 8.0 * u;
            let bw = ((tw - gap * (n as f32 - 1.0)) / n as f32).max(60.0 * u);
            for (i, ch) in dlg.choices.iter().enumerate() {
                let cr = Rect::new(tx + i as f32 * (bw + gap), cy, bw, 28.0 * u);
                if ui.button(&format!("[{}] {}", i + 1, ch.label), cr, if i == 0 { crate::ui::Style::Primary } else { crate::ui::Style::Secondary }) {
                    picked = Some(i);
                }
            }
        }
    }

    // Nearby NPC interact hint
    if eng.dialogue.is_none() && eng.running && !eng.over {
        if let Some(&(hx, hy)) = eng.snake.first() {
            if let Some(npc) = eng.npcs.iter().find(|n| (n.x - hx).abs() + (n.y - hy).abs() <= 1) {
                let u = ui.u;
                let msg = format!("[E] Talk to {}", npc.name);
                let bw = ui.measure(&msg, 12.0, true) + 22.0 * u;
                let hr = Rect::new(rect.x + rect.w / 2.0 - bw / 2.0, rect.y + rect.h - 32.0 * u, bw, 24.0 * u);
                rounded(hr, 12.0 * u, alpha(rgb(15, 23, 42), 0.9));
                rounded_outline(hr, 12.0 * u, 1.0, ACCENT);
                ui.text(&msg, hr.x + hr.w / 2.0, hr.y + hr.h / 2.0, 12.0, ACCENT, Align::Center, true);
            }
        }
    }

    picked
}

/// Ordinary smooth Crustacean snake renderer (matching `render::draw_snake`) with full Skin support
/// (patterns, animated glow, outline, glossy top stripe, eyes, shield ring, dunce cap, mod badge),
/// while seamlessly drawing custom PNG sprites when assigned.
#[allow(clippy::too_many_arguments)]
fn draw_studio_snake_skinned(
    eng: &StudioEngine,
    body: &[(i32, i32)],
    prev: &[(i32, i32)],
    t: f32,
    skin: &Skin,
    dir: StudioDir,
    board: &Rect,
    c: f32,
    now: f64,
    shielded: bool,
    dead: bool,
    head_sp: &str,
    body_sp: &str,
) {
    if body.is_empty() {
        return;
    }
    let n = body.len();
    let ease = t.clamp(0.0, 1.0);
    let pts: Vec<Vec2> = body
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let cur = vec2(x as f32, y as f32);
            if let Some(&(px, py)) = prev.get(i) {
                let from = vec2(px as f32, py as f32);
                if (from - cur).length() <= 1.01 {
                    return from.lerp(cur, ease);
                }
            }
            cur
        })
        .collect();
    let at = |p: Vec2| vec2(board.x + (p.x + 0.5) * c, board.y + (p.y + 0.5) * c);

    // If custom PNG sprites are assigned for head/body, draw them smoothly at interpolated positions
    let has_head_sp = !head_sp.is_empty() && eng.sprite_png(head_sp).is_some();
    let has_body_sp = !body_sp.is_empty() && eng.sprite_png(body_sp).is_some();
    if has_head_sp && (n == 1 || has_body_sp) {
        for (i, &pt) in pts.iter().enumerate().rev() {
            let sp = if i == 0 { head_sp } else { body_sp };
            let px = board.x + pt.x * c;
            let py = board.y + pt.y * c;
            draw_sprite_in_cell(eng, sp, px, py, c);
            if i == 0 && shielded {
                let center = at(pt);
                draw_circle_lines(center.x, center.y, c * 0.56, (c * 0.06).max(2.0), alpha(rgb(80, 160, 255), 0.85));
            }
        }
        return;
    }

    let width = c * 0.8;
    let len = (n.saturating_sub(1) as f32).max(0.01);
    let radius = |k: f32| {
        if n <= 1 {
            width * 0.52
        } else {
            width / 2.0 * (1.0 - 0.28 * ((k - (len - 1.6)) / 1.6).clamp(0.0, 1.0))
        }
    };

    // Soft shadow under the snake
    for (i, &p) in pts.iter().enumerate() {
        let sp = at(p) + vec2(0.0, c * 0.1);
        draw_circle(sp.x, sp.y, radius(i as f32), alpha(BLACK, 0.14));
    }

    // Optional skin outline
    let draw_tube = |grow: f32, col_fn: &dyn Fn(f32) -> Color| {
        for i in (1..pts.len()).rev() {
            let (a, b) = (pts[i - 1], pts[i]);
            let (pa, pb) = (at(a), at(b));
            let col = col_fn(i as f32);
            if (a - b).length() <= 1.25 {
                draw_line(pa.x, pa.y, pb.x, pb.y, (radius(i as f32) + grow) * 2.0, col);
            }
            draw_circle(pb.x, pb.y, radius(i as f32) + grow, col);
        }
        let p0 = at(pts[0]);
        draw_circle(p0.x, p0.y, radius(0.0) + grow, col_fn(0.0));
    };

    if let Some(o) = skin_outline(skin, now) {
        let oc = rgbt(o);
        draw_tube(c * 0.07, &|_| oc);
    }
    draw_tube(0.0, &|k| rgbt(body_color(skin, k, n, now)));

    // Glossy stripe along the top of the body
    let shine = vec2(-c * 0.07, -c * 0.11);
    for i in (1..pts.len()).rev() {
        let (a, b) = (pts[i - 1], pts[i]);
        let col = mix(rgbt(body_color(skin, i as f32, n, now)), WHITE, 0.14);
        let r = radius(i as f32) * 0.24;
        let (pa, pb) = (at(a) + shine, at(b) + shine);
        if (a - b).length() <= 1.25 {
            draw_line(pa.x, pa.y, pb.x, pb.y, r * 2.0, col);
        }
        draw_circle(pb.x, pb.y, r, col);
    }

    // Head + eyes (or custom PNG head sprite on top of equipped-skin body!)
    let head = at(pts[0]);
    if has_head_sp {
        draw_sprite_in_cell(eng, head_sp, board.x + pts[0].x * c, board.y + pts[0].y * c, c);
    } else {
        let (dx, dy) = dir.delta();
        let d = vec2(dx as f32, dy as f32);
        let side = vec2(-d.y, d.x);
        draw_circle(head.x, head.y, width * 0.55, rgbt(body_color(skin, 0.0, n, now)));
        for k in [-1.0, 1.0] {
            let e = head + d * c * 0.14 + side * c * 0.2 * k;
            draw_circle(e.x, e.y, c * 0.15, WHITE);
            if dead {
                draw_line(e.x - c * 0.08, e.y - c * 0.08, e.x + c * 0.08, e.y + c * 0.08, (c * 0.05).max(1.2), BLACK);
                draw_line(e.x + c * 0.08, e.y - c * 0.08, e.x - c * 0.08, e.y + c * 0.08, (c * 0.05).max(1.2), BLACK);
            } else {
                let pupil = e + d * c * 0.05;
                draw_circle(pupil.x, pupil.y, c * 0.08, rgb(20, 24, 32));
                draw_circle(pupil.x - c * 0.025, pupil.y - c * 0.03, c * 0.025, WHITE);
            }
        }
        if skin.pattern == "dunce" {
            dunce_cap(head, c, 1.0);
        }
        if skin.pattern == "moderator" {
            mod_badge(head, c, 1.0);
        }
        if skin.pattern == "slayer" {
            slayer_visor(head, c, 1.0);
        }
    }
    if shielded {
        draw_circle_lines(head.x, head.y, c * 0.62, (c * 0.06).max(2.0), alpha(rgb(80, 160, 255), 0.85));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_encoder_produces_valid_png_headers() {
        let grid = stamp_grid16("hero");
        let b64 = encode_grid16_to_png_b64(&grid);
        let bytes = decode_b64(&b64).expect("b64");
        assert_eq!(validate_png_bytes(&bytes), Ok((16, 16)));
    }

    #[test]
    fn engine_runs_on_start_eat_vars_and_win() {
        let mut proj = StudioProject::blank();
        proj.config.width = 12;
        proj.config.height = 10;
        proj.config.start_apples = 0;
        proj.scripts = vec![
            StudioScript {
                id: "s1".into(), x: 0, y: 0, hat: default_hat("on_start"),
                blocks: vec![
                    StudioBlock { op: "set_var".into(), args: json!({"name": "energy", "value": 2}), body: vec![], else_body: vec![] },
                    StudioBlock { op: "give_shield".into(), args: json!({"hits": 1}), body: vec![], else_body: vec![] },
                    StudioBlock { op: "spawn_xy".into(), args: json!({"kind": "apple", "x": 7, "y": 5}), body: vec![], else_body: vec![] },
                ],
            },
            StudioScript {
                id: "s2".into(), x: 0, y: 0, hat: StudioHat { op: "on_eat".into(), args: json!({"food": "apple"}) },
                blocks: vec![
                    StudioBlock { op: "change_score".into(), args: json!({"delta": 10}), body: vec![], else_body: vec![] },
                    StudioBlock { op: "change_var".into(), args: json!({"name": "energy", "delta": 3}), body: vec![], else_body: vec![] },
                ],
            },
            StudioScript {
                id: "s3".into(), x: 0, y: 0, hat: StudioHat { op: "on_score".into(), args: json!({"value": 10}) },
                blocks: vec![StudioBlock { op: "win_game".into(), args: json!({"message": "Victory!"}), body: vec![], else_body: vec![] }],
            },
        ];
        let mut eng = StudioEngine::new(&proj, 42);
        eng.reset(&proj, true);
        eng.step();
        assert_eq!(eng.score, 10);
        assert_eq!(eng.vars.get("energy"), Some(&5.0));
        assert!(eng.over && eng.won);
    }

    #[test]
    fn engine_supports_step_mode_npcs_dialogue_choices_items_and_functions() {
        let mut proj = StudioProject::starter();
        proj.scripts.push(StudioScript {
            id: "s_fn".into(), x: 0, y: 0,
            hat: StudioHat { op: "on_fn".into(), args: json!({"name": "reward_hero"}) },
            blocks: vec![
                StudioBlock { op: "change_score".into(), args: json!({"delta": 25}), body: vec![], else_body: vec![] },
                StudioBlock { op: "set_flag".into(), args: json!({"name": "blessed", "value": true}), body: vec![], else_body: vec![] },
            ],
        });
        // Add call_fn to choice s3
        proj.scripts[2].blocks.push(StudioBlock { op: "call_fn".into(), args: json!({"name": "reward_hero"}), body: vec![], else_body: vec![] });

        let mut eng = StudioEngine::new(&proj, 9);
        eng.reset(&proj, true);
        let start_pos = eng.snake[0];
        // Step mode: does NOT move automatically without a key press!
        eng.step();
        assert_eq!(eng.snake[0], start_pos);

        // Walk right toward NPC at (11, 6) from (8, 6)
        eng.handle_key("right"); eng.step(); // 9,6
        eng.handle_key("right"); eng.step(); // 10,6
        assert_eq!(eng.snake[0], (10, 6));

        // Interact with Elder Moss using E
        eng.handle_key("e");
        assert!(eng.dialogue.is_some());
        assert_eq!(eng.dialogue.as_ref().unwrap().speaker, "Elder Moss");

        // Pick choice 1 ("yes_quest") -> grants shield, key item, and calls reward_hero function!
        eng.handle_key("1");
        assert!(eng.dialogue.is_none());
        assert_eq!(eng.shield, 2);
        assert_eq!(eng.items.get("key"), Some(&1));
        assert_eq!(eng.score, 25);
        assert_eq!(eng.flags.get("blessed"), Some(&true));
    }

    #[test]
    fn engine_supports_projectiles_and_npc_defeat() {
        let mut proj = StudioProject::blank();
        proj.config.start_length = 1;
        proj.config.start_apples = 0;
        proj.config.move_mode = "step".into();
        proj.config.initial_npcs = vec![StudioNpcDef {
            id: "drone".into(), name: "Drone".into(), x: 11, y: 7,
            sprite: "".into(), color: "#ef4444".into(), behavior: "idle".into(), solid: true, hp: 1, dialogue: "".into(),
        }];
        proj.scripts = vec![
            StudioScript {
                id: "fire".into(), x: 0, y: 0, hat: StudioHat { op: "on_key".into(), args: json!({"key": "space"}) },
                blocks: vec![StudioBlock { op: "shoot_projectile".into(), args: json!({"color": "#38bdf8", "range": 10, "damage": 1}), body: vec![], else_body: vec![] }],
            },
            StudioScript {
                id: "kill".into(), x: 0, y: 0, hat: StudioHat { op: "on_npc_defeat".into(), args: json!({"npc_id": "drone"}) },
                blocks: vec![StudioBlock { op: "change_score".into(), args: json!({"delta": 100}), body: vec![], else_body: vec![] }],
            },
        ];
        let mut eng = StudioEngine::new(&proj, 3);
        eng.reset(&proj, true);
        // Player at (9,7), drone at (11,7)
        eng.handle_key("space");
        eng.step(); // proj -> (10,7)
        eng.step(); // proj -> (11,7) hits drone!
        assert!(eng.npcs.is_empty());
        assert_eq!(eng.score, 100);
    }

    #[test]
    fn catalog_includes_bank_and_studio_metadata() {
        let cat = crate::cosmetics::catalog();
        assert_eq!(cat.economy["bank"]["insured_cap"].as_i64(), Some(50_000));
        assert!(cat.studio["tags"].as_array().is_some_and(|t| t.iter().any(|x| x == "rpg")));
    }
}
