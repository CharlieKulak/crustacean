//! OpenSnake Studio: Scratch-style declarative block AST and safe bounded runtime engine.
//!
//! Ported directly from `opensnake/studio.py` and `opensnake/web/studio/engine.js` so
//! Crustacean can edit, preview, and play community Scratch snake games natively.

use crate::cosmetics::hex;
use crate::pyrandom::PyRandom;
use crate::ui::{alpha, rgb, rgbt, rounded, rounded_outline};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};

pub const VALID_TAGS: &[&str] = &["arcade", "survival", "puzzle", "chaos", "speed", "bots", "maze", "classic"];
pub const VALID_THEMES: &[&str] = &["neon", "forest", "lava", "ice", "retro", "void"];
pub const VALID_FOODS: &[&str] = &["any", "apple", "golden", "poison", "boost"];
pub const VALID_HITS: &[&str] = &["wall", "bomb", "self", "edge", "bot"];
pub const VALID_KEYS: &[&str] = &["space", "w", "a", "s", "d", "up", "down", "left", "right", "shift"];
pub const VALID_DIRS: &[&str] = &["up", "down", "left", "right", "random"];
pub const VALID_OBJECTS: &[&str] = &["apple", "golden", "poison", "boost", "bomb", "wall", "portal"];
pub const VALID_CLEAR: &[&str] = &["all", "food", "walls", "bombs", "portals", "bots"];
pub const VALID_COUNT: &[&str] = &["food", "walls", "bombs", "portals", "bots"];
pub const VALID_SOUNDS: &[&str] = &["eat", "powerup", "boom", "win", "lose", "portal", "beep"];
pub const VALID_CMPS: &[&str] = &[">", "<", ">=", "<=", "=="];
pub const VALID_AI: &[&str] = &["easy", "aggressive"];
pub const VALID_CONDS: &[&str] = &["score_cmp", "length_cmp", "time_cmp", "var_cmp", "chance", "count_cmp", "has_shield"];
pub const COLOR_SWATCHES: &[&str] = &["#22c55e", "#38bdf8", "#f97316", "#a855f7", "#eab308", "#ef4444", "#ec4899", "#14b8a6"];

pub const MAX_SCRIPTS: usize = 30;
pub const MAX_BLOCKS: usize = 250;
pub const MAX_DEPTH: usize = 6;
const STEP_BUDGET: usize = 400;

// ---- Declarative Project AST (matches opensnake/studio.py JSON schema)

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
    #[serde(default = "def_start_length")]
    pub start_length: i32,
    #[serde(default = "def_start_apples")]
    pub start_apples: i32,
    #[serde(default)]
    pub goal_score: i32,
}

fn def_width() -> i32 { 18 }
fn def_height() -> i32 { 14 }
fn def_tick_ms() -> i32 { 130 }
fn def_theme() -> String { "neon".into() }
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
            theme: "neon".into(),
            snake_color: "#22c55e".into(),
            start_length: 3,
            start_apples: 2,
            goal_score: 0,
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

fn empty_obj() -> Value {
    json!({})
}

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
    pub scripts: Vec<StudioScript>,
}

impl Default for StudioProject {
    fn default() -> Self {
        Self::starter()
    }
}

impl StudioProject {
    /// A friendly starter Scratch project so opening the editor immediately works.
    pub fn starter() -> Self {
        Self {
            id: None,
            title: "My Snake Game".into(),
            description: "Built with Scratch blocks in Crustacean Studio!".into(),
            tags: vec!["arcade".into()],
            published: true,
            config: StudioConfig::default(),
            scripts: vec![
                StudioScript {
                    id: "s1".into(),
                    x: 24,
                    y: 24,
                    hat: StudioHat { op: "on_start".into(), args: json!({}) },
                    blocks: vec![
                        default_block("show_banner"),
                    ],
                },
                StudioScript {
                    id: "s2".into(),
                    x: 24,
                    y: 170,
                    hat: StudioHat { op: "on_eat".into(), args: json!({"food": "any"}) },
                    blocks: vec![
                        default_block("change_score"),
                        default_block("play_sound"),
                        default_block("spawn_random"),
                    ],
                },
            ],
        }
    }

    pub fn blank() -> Self {
        Self {
            id: None,
            title: "Untitled Snake".into(),
            description: String::new(),
            tags: vec!["arcade".into()],
            published: true,
            config: StudioConfig::default(),
            scripts: vec![StudioScript {
                id: "s1".into(),
                x: 24,
                y: 24,
                hat: StudioHat { op: "on_start".into(), args: json!({}) },
                blocks: Vec::new(),
            }],
        }
    }

    pub fn from_value(v: &Value, keep_id: bool) -> Self {
        let config: StudioConfig = serde_json::from_value(v["config"].clone()).unwrap_or_default();
        let scripts: Vec<StudioScript> = serde_json::from_value(v["scripts"].clone()).unwrap_or_default();
        let tags: Vec<String> = v["tags"]
            .as_array()
            .map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect())
            .unwrap_or_default();
        Self {
            id: if keep_id { v["id"].as_i64() } else { None },
            title: v["title"].as_str().unwrap_or("Untitled Snake").to_string(),
            description: v["description"].as_str().unwrap_or("").to_string(),
            tags,
            published: v["published"].as_bool().unwrap_or(true),
            config,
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
            "scripts": self.scripts,
        })
    }

    pub fn block_count(&self) -> usize {
        self.scripts.iter().map(|s| s.blocks.iter().map(StudioBlock::count).sum::<usize>()).sum()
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
        "has_shield" => json!({"op": "has_shield"}),
        _ => json!({"op": "score_cmp", "cmp": ">=", "value": 10}),
    }
}

pub fn default_block(op: &str) -> StudioBlock {
    let args = match op {
        "set_speed" => json!({"ms": 110}),
        "change_speed" => json!({"delta": -5}),
        "grow" => json!({"amount": 1}),
        "shrink" => json!({"amount": 1}),
        "set_snake_color" => json!({"color": "#38bdf8"}),
        "teleport_xy" => json!({"x": 5, "y": 5}),
        "turn" => json!({"dir": "random"}),
        "give_shield" => json!({"hits": 1}),
        "set_wrap" => json!({"enabled": true}),
        "spawn_random" => json!({"kind": "apple"}),
        "spawn_xy" => json!({"kind": "wall", "x": 5, "y": 5}),
        "clear_objects" => json!({"kind": "walls"}),
        "spawn_bot" => json!({"ai": "easy", "color": "#f97316"}),
        "set_theme" => json!({"theme": "lava"}),
        "flash_screen" => json!({"color": "#facc15"}),
        "play_sound" => json!({"sound": "eat"}),
        "change_score" => json!({"delta": 1}),
        "set_score" => json!({"value": 0}),
        "set_var" => json!({"name": "energy", "value": 3}),
        "change_var" => json!({"name": "energy", "delta": 1}),
        "show_banner" => json!({"text": "Eat apples to score!"}),
        "repeat" => json!({"times": 3}),
        "if" | "if_else" => json!({"cond": default_cond("chance")}),
        "wait_ticks" => json!({"ticks": 3}),
        "win_game" => json!({"message": "You Win!"}),
        "lose_game" => json!({"message": "Game Over!"}),
        _ => json!({}),
    };
    StudioBlock {
        op: op.into(),
        args,
        body: Vec::new(),
        else_body: Vec::new(),
    }
}

pub fn block_category_color(op: &str) -> Color {
    match op {
        "on_start" | "on_tick" | "on_eat" | "on_hit" | "on_key" | "on_timer" | "on_score" => rgb(217, 145, 10),
        "set_speed" | "change_speed" | "grow" | "shrink" | "set_snake_color" | "teleport_random"
        | "teleport_xy" | "turn" | "give_shield" | "reverse_snake" | "set_wrap" => rgb(59, 130, 246),
        "spawn_random" | "spawn_xy" | "clear_objects" | "spawn_bot" | "set_theme" | "flash_screen"
        | "play_sound" => rgb(22, 163, 74),
        "repeat" | "if" | "if_else" | "wait_ticks" | "win_game" | "lose_game" => rgb(234, 88, 12),
        _ => rgb(147, 51, 234),
    }
}

pub fn hat_label(hat: &StudioHat) -> String {
    match hat.op.as_str() {
        "on_start" => "When game starts".into(),
        "on_tick" => "Every game tick".into(),
        "on_eat" => format!("When snake eats [{}]", hat.args["food"].as_str().unwrap_or("any")),
        "on_hit" => format!("When snake hits [{}]", hat.args["target"].as_str().unwrap_or("wall")),
        "on_key" => format!("When key [{}] pressed", hat.args["key"].as_str().unwrap_or("space")),
        "on_timer" => format!("Every {:.1} sec", hat.args["seconds"].as_f64().unwrap_or(3.0)),
        "on_score" => format!("When score reaches {}", hat.args["value"].as_i64().unwrap_or(10)),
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
        "has_shield" => "has shield".into(),
        _ => "true".into(),
    }
}

pub fn block_label(b: &StudioBlock) -> String {
    let a = &b.args;
    match b.op.as_str() {
        "set_speed" => format!("Set speed to {} ms", a["ms"].as_i64().unwrap_or(120)),
        "change_speed" => format!("Change speed by {:+} ms", a["delta"].as_i64().unwrap_or(-5)),
        "grow" => format!("Grow snake by {}", a["amount"].as_i64().unwrap_or(1)),
        "shrink" => format!("Shrink snake by {}", a["amount"].as_i64().unwrap_or(1)),
        "set_snake_color" => format!("Set snake color {}", a["color"].as_str().unwrap_or("#38bdf8")),
        "teleport_random" => "Teleport snake randomly".into(),
        "teleport_xy" => format!("Teleport to ({}, {})", a["x"].as_i64().unwrap_or(5), a["y"].as_i64().unwrap_or(5)),
        "turn" => format!("Turn [{}]", a["dir"].as_str().unwrap_or("random")),
        "give_shield" => format!("Give +{} shield", a["hits"].as_i64().unwrap_or(1)),
        "reverse_snake" => "Reverse snake".into(),
        "set_wrap" => format!("Edge wrap: {}", if a["enabled"].as_bool().unwrap_or(true) { "ON" } else { "OFF" }),
        "spawn_random" => format!("Spawn [{}] randomly", a["kind"].as_str().unwrap_or("apple")),
        "spawn_xy" => format!("Spawn [{}] at ({}, {})", a["kind"].as_str().unwrap_or("wall"), a["x"].as_i64().unwrap_or(5), a["y"].as_i64().unwrap_or(5)),
        "clear_objects" => format!("Clear [{}]", a["kind"].as_str().unwrap_or("walls")),
        "spawn_bot" => format!("Spawn [{}] bot {}", a["ai"].as_str().unwrap_or("easy"), a["color"].as_str().unwrap_or("#f97316")),
        "set_theme" => format!("Set theme [{}]", a["theme"].as_str().unwrap_or("neon")),
        "flash_screen" => format!("Flash screen {}", a["color"].as_str().unwrap_or("#facc15")),
        "play_sound" => format!("Play sound [{}]", a["sound"].as_str().unwrap_or("eat")),
        "change_score" => format!("Change score by {:+}", a["delta"].as_i64().unwrap_or(1)),
        "set_score" => format!("Set score to {}", a["value"].as_i64().unwrap_or(0)),
        "set_var" => format!("Set [{}] = {}", a["name"].as_str().unwrap_or("energy"), a["value"].as_f64().unwrap_or(0.0)),
        "change_var" => format!("Change [{}] by {:+}", a["name"].as_str().unwrap_or("energy"), a["delta"].as_f64().unwrap_or(1.0)),
        "show_banner" => format!("Banner \"{}\"", a["text"].as_str().unwrap_or("")),
        "repeat" => format!("Repeat {} times", a["times"].as_i64().unwrap_or(3)),
        "if" => format!("If ({})", cond_label(&a["cond"])),
        "if_else" => format!("If ({}) else", cond_label(&a["cond"])),
        "wait_ticks" => format!("Wait {} ticks", a["ticks"].as_i64().unwrap_or(3)),
        "win_game" => format!("Win: \"{}\"", a["message"].as_str().unwrap_or("You Win!")),
        "lose_game" => format!("Lose: \"{}\"", a["message"].as_str().unwrap_or("Game Over!")),
        other => other.into(),
    }
}

// ---- Runtime Engine (matches opensnake/web/studio/engine.js)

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
}

#[derive(Clone, Debug)]
pub struct StudioObj {
    pub x: i32,
    pub y: i32,
    pub kind: String,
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
struct WaitingThread {
    wait: i32,
    queue: VecDeque<StudioBlock>,
    script_id: String,
}

#[derive(Clone)]
pub struct StudioEngine {
    pub config: StudioConfig,
    pub scripts: Vec<StudioScript>,
    pub w: i32,
    pub h: i32,
    pub tick_ms: i32,
    pub wrap: bool,
    pub theme: String,
    pub snake_color: String,
    pub goal_score: i32,

    pub snake: Vec<(i32, i32)>,
    pub dir: StudioDir,
    pub dir_queue: VecDeque<StudioDir>,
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
    pub objects: Vec<StudioObj>,
    pub bots: Vec<StudioBot>,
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
            scripts: project.scripts.clone(),
            w: 18,
            h: 14,
            tick_ms: 130,
            wrap: false,
            theme: "neon".into(),
            snake_color: "#22c55e".into(),
            goal_score: 0,
            snake: Vec::new(),
            dir: StudioDir::Right,
            dir_queue: VecDeque::new(),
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
            objects: Vec::new(),
            bots: Vec::new(),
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
        self.scripts = project.scripts.clone();
        self.w = self.config.width.clamp(8, 32);
        self.h = self.config.height.clamp(8, 24);
        self.tick_ms = self.config.tick_ms.clamp(45, 400);
        self.wrap = self.config.wrap;
        self.theme = if VALID_THEMES.contains(&self.config.theme.as_str()) {
            self.config.theme.clone()
        } else {
            "neon".into()
        };
        self.snake_color = self.config.snake_color.clone();
        self.goal_score = self.config.goal_score.max(0);

        let cx = self.w / 2;
        let cy = self.h / 2;
        let start_len = self.config.start_length.clamp(2, 12);
        self.snake.clear();
        for i in 0..start_len {
            self.snake.push(((cx - i).max(0), cy));
        }
        self.dir = StudioDir::Right;
        self.dir_queue.clear();
        self.pending_grow = 0;
        self.shield = 0;
        self.score = 0;
        self.tick = 0;
        self.elapsed_ms = 0.0;
        self.over = false;
        self.won = false;
        self.end_message.clear();
        self.vars.clear();
        self.objects.clear();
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
            self.spawn_object_random("apple");
        }
        self.running = auto_start;
        if auto_start {
            self.fire_hat("on_start", None);
        }
    }

    pub fn update(&mut self, dt_sec: f64) {
        if !self.running || self.over {
            return;
        }
        self.acc_ms += dt_sec * 1000.0;
        let mut steps = 0;
        while self.acc_ms >= self.tick_ms as f64 && !self.over && self.running && steps < 4 {
            self.acc_ms -= self.tick_ms as f64;
            self.step();
            steps += 1;
        }
    }

    pub fn queue_dir(&mut self, d: StudioDir) {
        let last = self.dir_queue.back().copied().unwrap_or(self.dir);
        if d != last && d.opp() != last && self.dir_queue.len() < 3 {
            self.dir_queue.push_back(d);
        }
    }

    pub fn handle_key(&mut self, key: &str) {
        if !self.running || self.over {
            return;
        }
        match key {
            "up" | "w" => self.queue_dir(StudioDir::Up),
            "down" | "s" => self.queue_dir(StudioDir::Down),
            "left" | "a" => self.queue_dir(StudioDir::Left),
            "right" | "d" => self.queue_dir(StudioDir::Right),
            _ => {}
        }
        if VALID_KEYS.contains(&key) {
            self.fire_hat("on_key", Some(key));
        }
    }

    pub fn step(&mut self) {
        if self.over {
            return;
        }
        self.tick += 1;
        self.elapsed_ms += self.tick_ms as f64;
        if self.flash_ticks > 0 {
            self.flash_ticks -= 1;
        }

        // Advance waiting script threads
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

        if self.over || self.snake.is_empty() {
            return;
        }

        if let Some(d) = self.dir_queue.pop_front() {
            self.dir = d;
        }
        let (hx, hy) = self.snake[0];
        let (dx, dy) = self.dir.delta();
        let mut nx = hx + dx;
        let mut ny = hy + dy;

        if nx < 0 || nx >= self.w || ny < 0 || ny >= self.h {
            if self.wrap {
                nx = nx.rem_euclid(self.w);
                ny = ny.rem_euclid(self.h);
            } else {
                self.handle_collision("edge", "Hit the arena edge!");
                if !self.over {
                    self.after_move();
                }
                return;
            }
        }

        let obj_idx = self.objects.iter().position(|o| o.x == nx && o.y == ny);
        let obj_kind = obj_idx.map(|i| self.objects[i].kind.clone());

        if let (Some(idx), Some(kind)) = (obj_idx, &obj_kind) {
            if kind == "wall" {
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

        let hit_bot = self.bots.iter().any(|b| b.alive && b.body.iter().any(|&(bx, by)| bx == nx && by == ny));
        if hit_bot {
            self.handle_collision("bot", "Collided with a rival snake!");
            if self.over {
                return;
            }
        }

        let body_len = if self.pending_grow > 0 { self.snake.len() } else { self.snake.len().saturating_sub(1) };
        if self.snake[..body_len].iter().any(|&(sx, sy)| sx == nx && sy == ny) {
            self.handle_collision("self", "Ran into yourself!");
            if self.over {
                return;
            }
        }

        // Portal teleport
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

        // Commit move
        self.snake.insert(0, (nx, ny));
        if self.pending_grow > 0 {
            self.pending_grow -= 1;
        } else {
            self.snake.pop();
        }

        // Food consumption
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
            } else {
                self.pending_grow += 1;
            }
            let has_eat_hat = self.scripts.iter().any(|s| s.hat.op == "on_eat");
            if !has_eat_hat && food_kind != "poison" {
                self.score += if food_kind == "golden" { 5 } else { 1 };
                self.sounds.push("eat".into());
                self.spawn_object_random("apple");
            } else {
                self.fire_hat("on_eat", Some(&food_kind));
            }
        }

        self.after_move();
    }

    fn after_move(&mut self) {
        if self.over {
            return;
        }
        self.step_bots();
        self.fire_hat("on_tick", None);
        self.check_timers();
        self.check_scores();
        if !self.over && self.goal_score > 0 && self.score >= self.goal_score as i64 {
            let msg = format!("Goal of {} reached!", self.goal_score);
            self.end_game(true, &msg);
        }
    }

    fn handle_collision(&mut self, target: &str, default_msg: &str) {
        let _had_hat = self.fire_hat("on_hit", Some(target));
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
                let jitter = self.rng.random() * if ai == "easy" { 3.5 } else { 0.6 };
                let sc = -dist + jitter;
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
                self.spawn_object_random("apple");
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
                let v = *self.vars.get(name).unwrap_or(&0.0);
                cmp(v, c["value"].as_f64().unwrap_or(0.0))
            }
            "chance" => self.rng.random() * 100.0 < c["pct"].as_f64().unwrap_or(0.0),
            "has_shield" => self.shield > 0,
            "count_cmp" => {
                let kind = c["kind"].as_str().unwrap_or("food");
                let n = match kind {
                    "bots" => self.bots.iter().filter(|b| b.alive).count(),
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
            "set_speed" => self.tick_ms = a["ms"].as_i64().unwrap_or(120).clamp(45, 400) as i32,
            "change_speed" => {
                let d = a["delta"].as_i64().unwrap_or(0) as i32;
                self.tick_ms = (self.tick_ms + d).clamp(45, 400);
            }
            "grow" => self.pending_grow += a["amount"].as_i64().unwrap_or(1).clamp(1, 20) as i32,
            "shrink" => self.shrink_snake(a["amount"].as_i64().unwrap_or(1).clamp(1, 20) as usize),
            "set_snake_color" => {
                if let Some(c) = a["color"].as_str() {
                    self.snake_color = c.into();
                }
            }
            "teleport_random" => {
                if let Some((x, y)) = self.free_spot() {
                    if let Some(h) = self.snake.first_mut() {
                        *h = (x, y);
                    }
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
                    [StudioDir::Up, StudioDir::Down, StudioDir::Left, StudioDir::Right][self.rng.randrange(4) as usize]
                } else {
                    StudioDir::from_str(dir_str).unwrap_or(self.dir)
                };
                self.queue_dir(d);
            }
            "give_shield" => {
                let hits = a["hits"].as_i64().unwrap_or(1).clamp(1, 20) as i32;
                self.shield = (self.shield + hits).min(20);
            }
            "reverse_snake" => {
                if self.snake.len() >= 2 {
                    self.snake.reverse();
                    let dx = self.snake[0].0 - self.snake[1].0;
                    let dy = self.snake[0].1 - self.snake[1].1;
                    self.dir = if dx > 0 {
                        StudioDir::Right
                    } else if dx < 0 {
                        StudioDir::Left
                    } else if dy > 0 {
                        StudioDir::Down
                    } else {
                        StudioDir::Up
                    };
                    self.dir_queue.clear();
                }
            }
            "set_wrap" => self.wrap = a["enabled"].as_bool().unwrap_or(true),
            "spawn_random" => self.spawn_object_random(a["kind"].as_str().unwrap_or("apple")),
            "spawn_xy" => {
                if self.objects.len() < 160 {
                    let x = (a["x"].as_i64().unwrap_or(0) as i32).clamp(0, self.w - 1);
                    let y = (a["y"].as_i64().unwrap_or(0) as i32).clamp(0, self.h - 1);
                    self.objects.push(StudioObj { x, y, kind: a["kind"].as_str().unwrap_or("wall").into() });
                }
            }
            "clear_objects" => match a["kind"].as_str().unwrap_or("walls") {
                "all" => {
                    self.objects.clear();
                    self.bots.clear();
                }
                "food" => self.objects.retain(|o| !matches!(o.kind.as_str(), "apple" | "golden" | "poison" | "boost")),
                "walls" => self.objects.retain(|o| o.kind != "wall"),
                "bombs" => self.objects.retain(|o| o.kind != "bomb"),
                "portals" => self.objects.retain(|o| o.kind != "portal"),
                "bots" => self.bots.clear(),
                _ => {}
            },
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
                if VALID_THEMES.contains(&th) {
                    self.theme = th.into();
                }
            }
            "flash_screen" => {
                self.flash_color = Some(a["color"].as_str().unwrap_or("#facc15").into());
                self.flash_ticks = 2;
            }
            "play_sound" => self.sounds.push(a["sound"].as_str().unwrap_or("eat").into()),
            "change_score" => self.score += a["delta"].as_i64().unwrap_or(0),
            "set_score" => self.score = a["value"].as_i64().unwrap_or(0),
            "set_var" => {
                let name = a["name"].as_str().unwrap_or("v").to_string();
                self.vars.insert(name, a["value"].as_f64().unwrap_or(0.0));
            }
            "change_var" => {
                let name = a["name"].as_str().unwrap_or("v").to_string();
                let cur = *self.vars.get(&name).unwrap_or(&0.0);
                self.vars.insert(name, cur + a["delta"].as_f64().unwrap_or(0.0));
            }
            "show_banner" => self.show_banner(a["text"].as_str().unwrap_or("")),
            "win_game" => self.end_game(true, a["message"].as_str().unwrap_or("You Win!")),
            "lose_game" => self.end_game(false, a["message"].as_str().unwrap_or("Game Over!")),
            _ => {}
        }
    }

    fn shrink_snake(&mut self, amount: usize) {
        for _ in 0..amount {
            if self.snake.len() > 2 {
                self.snake.pop();
            }
        }
    }

    fn free_spot(&mut self) -> Option<(i32, i32)> {
        let mut used: HashSet<(i32, i32)> = HashSet::new();
        for &s in &self.snake {
            used.insert(s);
        }
        for o in &self.objects {
            used.insert((o.x, o.y));
        }
        for b in &self.bots {
            if b.alive {
                for &s in &b.body {
                    used.insert(s);
                }
            }
        }
        for _ in 0..80 {
            let x = self.rng.randrange(self.w as usize) as i32;
            let y = self.rng.randrange(self.h as usize) as i32;
            if !used.contains(&(x, y)) {
                return Some((x, y));
            }
        }
        None
    }

    fn spawn_object_random(&mut self, kind: &str) {
        if self.objects.len() >= 160 {
            return;
        }
        if let Some((x, y)) = self.free_spot() {
            self.objects.push(StudioObj { x, y, kind: kind.into() });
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

// ---- Theme colors & native renderer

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

/// Draw a `StudioEngine` arena into `rect`.
pub fn draw_studio_board(eng: &StudioEngine, rect: Rect) {
    let th = theme_colors(&eng.theme);
    rounded(rect, 12.0, th.bg);
    rounded_outline(rect, 12.0, 1.5, th.grid);

    let pad = 8.0;
    let avail_w = (rect.w - pad * 2.0).max(16.0);
    let avail_h = (rect.h - pad * 2.0).max(16.0);
    let cell = (avail_w / eng.w as f32).min(avail_h / eng.h as f32).floor().max(4.0);
    let ox = rect.x + ((rect.w - cell * eng.w as f32) / 2.0).floor();
    let oy = rect.y + ((rect.h - cell * eng.h as f32) / 2.0).floor();

    // Grid
    for x in 0..=eng.w {
        let gx = ox + x as f32 * cell;
        draw_line(gx, oy, gx, oy + eng.h as f32 * cell, 1.0, th.grid);
    }
    for y in 0..=eng.h {
        let gy = oy + y as f32 * cell;
        draw_line(ox, gy, ox + eng.w as f32 * cell, gy, 1.0, th.grid);
    }

    // Objects
    for o in &eng.objects {
        let px = ox + o.x as f32 * cell;
        let py = oy + o.y as f32 * cell;
        let cx = px + cell / 2.0;
        let cy = py + cell / 2.0;
        let opad = (cell * 0.14).max(2.0);
        match o.kind.as_str() {
            "wall" => {
                draw_rectangle(px + 1.0, py + 1.0, cell - 2.0, cell - 2.0, th.wall);
                draw_rectangle_lines(px + 2.0, py + 2.0, cell - 4.0, cell - 4.0, 1.5, th.wall_border);
            }
            "apple" => {
                draw_circle(cx, cy, cell * 0.36, rgb(239, 68, 68));
                draw_rectangle(px + cell * 0.45, py + opad, cell * 0.14, cell * 0.18, rgb(34, 197, 94));
            }
            "golden" => {
                draw_circle(cx, cy, cell * 0.38, rgb(250, 204, 21));
                draw_circle_lines(cx, cy, cell * 0.38, 2.0, rgb(254, 240, 138));
            }
            "poison" => {
                draw_circle(cx, cy, cell * 0.34, rgb(168, 85, 247));
                draw_rectangle(px + cell * 0.35, py + cell * 0.45, cell * 0.3, cell * 0.12, rgb(11, 16, 32));
            }
            "boost" => {
                let c = rgb(56, 189, 248);
                draw_triangle(vec2(cx, py + opad), vec2(px + cell - opad, cy), vec2(cx, py + cell - opad), c);
                draw_triangle(vec2(cx, py + opad), vec2(px + opad, cy), vec2(cx, py + cell - opad), c);
            }
            "bomb" => {
                draw_circle(cx, cy, cell * 0.36, rgb(30, 41, 59));
                draw_circle_lines(cx, cy, cell * 0.36, 2.0, rgb(239, 68, 68));
                draw_rectangle(px + cell * 0.45, py + opad, cell * 0.14, cell * 0.18, rgb(249, 115, 22));
            }
            "portal" => {
                draw_circle(cx, cy, cell * 0.34, alpha(rgb(168, 85, 247), 0.38));
                draw_circle_lines(cx, cy, cell * 0.34, 2.5, rgb(192, 132, 252));
            }
            _ => {}
        }
    }

    // Bots
    for b in &eng.bots {
        if b.alive {
            draw_studio_snake(&b.body, rgbt(hex(&b.color)), b.dir, cell, ox, oy, false);
        }
    }
    // Player
    draw_studio_snake(&eng.snake, rgbt(hex(&eng.snake_color)), eng.dir, cell, ox, oy, eng.shield > 0);

    // Screen flash
    if eng.flash_ticks > 0 {
        if let Some(fc) = &eng.flash_color {
            rounded(rect, 12.0, alpha(rgbt(hex(fc)), 0.22));
        }
    }
}

fn draw_studio_snake(body: &[(i32, i32)], color: Color, dir: StudioDir, cell: f32, ox: f32, oy: f32, shielded: bool) {
    for (i, &(x, y)) in body.iter().enumerate().rev() {
        let px = ox + x as f32 * cell;
        let py = oy + y as f32 * cell;
        let pad = if i == 0 { 1.0 } else { 2.0 };
        let a = if i == 0 { 1.0 } else { (1.0 - (i as f32 / (body.len() as f32 + 6.0)) * 0.4).max(0.55) };
        let r = Rect::new(px + pad, py + pad, (cell - pad * 2.0).max(2.0), (cell - pad * 2.0).max(2.0));
        rounded(r, (cell * 0.22).max(2.5), alpha(color, a));
        if i == 0 && shielded {
            rounded_outline(r, (cell * 0.22).max(2.5), 2.5, rgb(56, 189, 248));
        }
        if i == 0 {
            let (ex1, ey1, ex2, ey2) = match dir {
                StudioDir::Left => (0.28, 0.32, 0.28, 0.68),
                StudioDir::Right => (0.72, 0.32, 0.72, 0.68),
                StudioDir::Up => (0.32, 0.28, 0.68, 0.28),
                StudioDir::Down => (0.32, 0.72, 0.68, 0.72),
            };
            let er = (cell * 0.1).max(1.8);
            draw_circle(px + cell * ex1, py + cell * ey1, er, WHITE);
            draw_circle(px + cell * ex2, py + cell * ey2, er, WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_runs_on_start_eat_vars_and_win() {
        let mut proj = StudioProject::starter();
        proj.config.width = 12;
        proj.config.height = 10;
        proj.config.start_apples = 0;
        proj.scripts = vec![
            StudioScript {
                id: "s1".into(),
                x: 0,
                y: 0,
                hat: default_hat("on_start"),
                blocks: vec![
                    StudioBlock { op: "set_var".into(), args: json!({"name": "energy", "value": 2}), body: vec![], else_body: vec![] },
                    StudioBlock { op: "give_shield".into(), args: json!({"hits": 1}), body: vec![], else_body: vec![] },
                    StudioBlock { op: "spawn_xy".into(), args: json!({"kind": "apple", "x": 7, "y": 5}), body: vec![], else_body: vec![] },
                ],
            },
            StudioScript {
                id: "s2".into(),
                x: 0,
                y: 0,
                hat: StudioHat { op: "on_eat".into(), args: json!({"food": "apple"}) },
                blocks: vec![
                    StudioBlock { op: "change_score".into(), args: json!({"delta": 10}), body: vec![], else_body: vec![] },
                    StudioBlock { op: "change_var".into(), args: json!({"name": "energy", "delta": 3}), body: vec![], else_body: vec![] },
                ],
            },
            StudioScript {
                id: "s3".into(),
                x: 0,
                y: 0,
                hat: StudioHat { op: "on_score".into(), args: json!({"value": 10}) },
                blocks: vec![
                    StudioBlock { op: "win_game".into(), args: json!({"message": "Victory!"}), body: vec![], else_body: vec![] },
                ],
            },
        ];

        let mut eng = StudioEngine::new(&proj, 42);
        eng.reset(&proj, true);
        assert_eq!(eng.shield, 1);
        assert_eq!(eng.vars.get("energy"), Some(&2.0));
        // Snake starts at (6, 5) moving right, apple at (7, 5)
        eng.step();
        assert_eq!(eng.score, 10);
        assert_eq!(eng.vars.get("energy"), Some(&5.0));
        assert!(eng.over && eng.won);
        assert_eq!(eng.end_message, "Victory!");
    }

    #[test]
    fn engine_supports_repeat_if_else_and_wait_ticks() {
        let mut proj = StudioProject::blank();
        proj.config.start_apples = 0;
        proj.scripts = vec![StudioScript {
            id: "s1".into(),
            x: 0,
            y: 0,
            hat: default_hat("on_start"),
            blocks: vec![
                StudioBlock {
                    op: "repeat".into(),
                    args: json!({"times": 3}),
                    body: vec![StudioBlock { op: "change_score".into(), args: json!({"delta": 2}), body: vec![], else_body: vec![] }],
                    else_body: vec![],
                },
                StudioBlock {
                    op: "if_else".into(),
                    args: json!({"cond": {"op": "score_cmp", "cmp": "==", "value": 6}}),
                    body: vec![StudioBlock { op: "set_var".into(), args: json!({"name": "ok", "value": 1}), body: vec![], else_body: vec![] }],
                    else_body: vec![StudioBlock { op: "set_var".into(), args: json!({"name": "ok", "value": 0}), body: vec![], else_body: vec![] }],
                },
                StudioBlock { op: "wait_ticks".into(), args: json!({"ticks": 2}), body: vec![], else_body: vec![] },
                StudioBlock { op: "change_score".into(), args: json!({"delta": 4}), body: vec![], else_body: vec![] },
            ],
        }];

        let mut eng = StudioEngine::new(&proj, 7);
        eng.reset(&proj, true);
        assert_eq!(eng.score, 6);
        assert_eq!(eng.vars.get("ok"), Some(&1.0));
        eng.step();
        assert_eq!(eng.score, 6);
        eng.step();
        assert_eq!(eng.score, 10);
    }

    #[test]
    fn engine_shield_absorbs_wall_and_respects_budget() {
        let mut proj = StudioProject::blank();
        proj.config.width = 10;
        proj.config.height = 10;
        proj.config.start_apples = 0;
        proj.scripts = vec![StudioScript {
            id: "s1".into(),
            x: 0,
            y: 0,
            hat: default_hat("on_start"),
            blocks: vec![
                StudioBlock { op: "give_shield".into(), args: json!({"hits": 1}), body: vec![], else_body: vec![] },
                StudioBlock { op: "spawn_xy".into(), args: json!({"kind": "wall", "x": 6, "y": 5}), body: vec![], else_body: vec![] },
            ],
        }];
        let mut eng = StudioEngine::new(&proj, 1);
        eng.reset(&proj, true);
        // Head at (5,5), wall at (6,5)
        eng.step();
        assert!(!eng.over);
        assert_eq!(eng.shield, 0);
        assert!(eng.objects.is_empty());
    }

    #[test]
    fn catalog_includes_bank_and_studio_metadata() {
        let cat = crate::cosmetics::catalog();
        assert_eq!(cat.economy["bank"]["insured_cap"].as_i64(), Some(50_000));
        assert!(cat.economy["bank"]["tiers"].as_array().is_some_and(|t| t.len() == 5));
        let tags = cat.studio["tags"].as_array().expect("studio tags");
        assert!(tags.iter().any(|t| t.as_str() == Some("arcade")));
        let themes = cat.studio["themes"].as_array().expect("studio themes");
        assert!(themes.iter().any(|t| t.as_str() == Some("neon")));
    }
}
