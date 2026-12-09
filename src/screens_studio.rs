//! OpenSnake Game Studio: Community Hub, full Scratch IDE (Scripts, Sprite/PNG Editor,
//! Synth Sound Editor, Visual World & NPC Painter), Templates, My Games, and Player.

use crate::app::{App, Screen};
use crate::audio::Sfx;
use crate::cosmetics::hex;
use crate::online::{urlencode, Req};
use crate::studio::*;
use crate::ui::*;
use macroquad::prelude::*;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InsertTarget {
    Main,
    Body(usize),
    Else(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InspectTarget {
    Hat(usize),
    Block(usize, usize, Option<(bool, usize)>),
}

pub struct StudioPlaying {
    pub game_id: Option<i64>,
    pub meta: Value,
    pub project: StudioProject,
    pub engine: StudioEngine,
    pub reported: bool,
    pub force_my_skin: bool,
}

pub struct SpriteEditorState {
    pub id: String,
    pub name: String,
    pub role: String,
    pub grid: [[Option<[u8; 4]>; 16]; 16],
    pub color: [u8; 4],
    pub tool: usize, // 0 = brush, 1 = eraser, 2 = fill
    pub mirror_x: bool,
    pub import_path: String,
}

impl Default for SpriteEditorState {
    fn default() -> Self {
        Self {
            id: "hero".into(),
            name: "Forest Hero".into(),
            role: "snake_head".into(),
            grid: stamp_grid16("hero"),
            color: [34, 197, 94, 255],
            tool: 0,
            mirror_x: false,
            import_path: String::new(),
        }
    }
}

pub struct SoundEditorState {
    pub sound: StudioSound,
}

impl Default for SoundEditorState {
    fn default() -> Self {
        Self {
            sound: StudioSound {
                id: "laser".into(),
                name: "Laser Bolt".into(),
                wave: "saw".into(),
                notes: vec![StudioSoundNote { freq: 880.0, dur: 0.1, slide: -580.0, gain: 0.25, delay: 0.0 }],
            },
        }
    }
}

pub struct WorldEditorState {
    pub tool: usize, // 0 = tile, 1 = object, 2 = npc, 3 = erase
    pub tile: String,
    pub obj_kind: String,
    pub npc_id: String,
    pub npc_name: String,
    pub npc_sprite: String,
    pub npc_behavior: String,
    pub npc_color: String,
    pub npc_hp: i32,
    pub npc_solid: bool,
    pub npc_dialogue: String,
}

impl Default for WorldEditorState {
    fn default() -> Self {
        Self {
            tool: 0,
            tile: "grass".into(),
            obj_kind: "wall".into(),
            npc_id: "villager".into(),
            npc_name: "Villager".into(),
            npc_sprite: "wizard".into(),
            npc_behavior: "idle".into(),
            npc_color: "#38bdf8".into(),
            npc_hp: 3,
            npc_solid: true,
            npc_dialogue: "Hello traveler!".into(),
        }
    }
}

pub struct StudioState {
    pub project: StudioProject,
    pub editor_sub: usize, // 0 = Scripts, 1 = Sprites, 2 = Sounds, 3 = World & NPCs
    pub selected_script: usize,
    pub insert_target: InsertTarget,
    pub inspecting: Option<InspectTarget>,
    pub palette_cat: usize, // 0..7
    pub preview: StudioEngine,
    pub hub_sort: usize,
    pub hub_tag: String,
    pub playing: Option<StudioPlaying>,
    pub sprite_ed: SpriteEditorState,
    pub sound_ed: SoundEditorState,
    pub world_ed: WorldEditorState,
}

impl Default for StudioState {
    fn default() -> Self {
        let project = StudioProject::starter();
        let preview = StudioEngine::new(&project, 1337);
        Self {
            project,
            editor_sub: 0,
            selected_script: 0,
            insert_target: InsertTarget::Main,
            inspecting: None,
            palette_cat: 0,
            preview,
            hub_sort: 0,
            hub_tag: String::new(),
            playing: None,
            sprite_ed: SpriteEditorState::default(),
            sound_ed: SoundEditorState::default(),
            world_ed: WorldEditorState::default(),
        }
    }
}

impl StudioState {
    pub fn load_for_edit(&mut self, v: &Value, keep_id: bool) {
        self.project = StudioProject::from_value(v, keep_id);
        self.selected_script = 0;
        self.insert_target = InsertTarget::Main;
        self.inspecting = None;
        self.preview.reset(&self.project, false);
        self.playing = None;
        if let Some(sp) = self.project.assets.sprites.first() {
            self.sprite_ed.id = sp.id.clone();
            self.sprite_ed.name = sp.name.clone();
            self.sprite_ed.role = sp.role.clone();
            self.sprite_ed.grid = decode_png_to_grid16(&sp.png);
        }
        if let Some(snd) = self.project.assets.sounds.first() {
            self.sound_ed.sound = snd.clone();
        }
    }

    pub fn start_playing(&mut self, v: &Value, game_id: Option<i64>, seed: u64) {
        let project = StudioProject::from_value(v, game_id.is_some());
        let mut engine = StudioEngine::new(&project, seed);
        engine.reset(&project, true);
        self.playing = Some(StudioPlaying {
            game_id,
            meta: v.clone(),
            project,
            engine,
            reported: false,
            force_my_skin: false,
        });
    }

    pub fn add_imported_sprite(&mut self, raw_name: &str, png_b64: String) -> Result<String, &'static str> {
        if self.project.assets.sprites.len() >= MAX_SPRITES {
            return Err("Sprite library is full (max 24 sprites).");
        }
        let slug: String = raw_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_ascii_lowercase() } else { '_' })
            .take(24)
            .collect();
        let base = slug.trim_matches('_');
        let mut id = if base.is_empty() { format!("sprite_{}", self.project.assets.sprites.len() + 1) } else { base.to_string() };
        let mut n = 2;
        while self.project.assets.sprites.iter().any(|s| s.id == id) {
            id = format!("{}_{}", &id[..id.len().min(20)], n);
            n += 1;
        }
        let name = if raw_name.trim().is_empty() { id.clone() } else { raw_name.trim().chars().take(32).collect() };
        self.project.assets.sprites.push(StudioSprite {
            id: id.clone(),
            name: name.clone(),
            role: "any".into(),
            png: png_b64.clone(),
        });
        self.sprite_ed.id = id.clone();
        self.sprite_ed.name = name;
        self.sprite_ed.role = "any".into();
        self.sprite_ed.grid = decode_png_to_grid16(&png_b64);
        Ok(id)
    }
}

fn cycle<'a>(cur: &str, list: &'a [&'a str]) -> &'a str {
    let idx = list.iter().position(|&s| s == cur).unwrap_or(0);
    list[(idx + 1) % list.len()]
}

fn cycle_string(cur: &str, list: &[String]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let idx = list.iter().position(|s| s == cur).unwrap_or(0);
    list[(idx + 1) % list.len()].clone()
}

fn play_studio_sound(sfx: &Sfx, eng: &StudioEngine, name: &str) {
    if let Some(slug) = name.strip_prefix("sfx:") {
        if let Some(patch) = eng.custom_sound(slug) {
            let notes: Vec<(f64, f64, f64, f64, f64)> = patch
                .notes
                .iter()
                .map(|n| (n.freq, n.dur, n.slide, n.gain, n.delay))
                .collect();
            sfx.play_custom_synth(&patch.wave, &notes);
            return;
        }
    }
    let mapped = match name {
        "eat" => "eat",
        "powerup" => "unlock",
        "boom" | "lose" => "die",
        "win" => "win",
        "portal" => "portal",
        _ => "tick",
    };
    sfx.play(mapped);
}

fn feed_engine_keys(eng: &mut StudioEngine, ui: &Ui) {
    if !eng.running || eng.over || !ui.input || ui.focus.is_some() {
        return;
    }
    let pairs = [
        (KeyCode::Up, "up"),
        (KeyCode::Down, "down"),
        (KeyCode::Left, "left"),
        (KeyCode::Right, "right"),
        (KeyCode::W, "w"),
        (KeyCode::A, "a"),
        (KeyCode::S, "s"),
        (KeyCode::D, "d"),
        (KeyCode::Space, "space"),
        (KeyCode::E, "e"),
        (KeyCode::Enter, "enter"),
        (KeyCode::KpEnter, "enter"),
        (KeyCode::Q, "q"),
        (KeyCode::Key1, "1"),
        (KeyCode::Key2, "2"),
        (KeyCode::Key3, "3"),
        (KeyCode::LeftShift, "shift"),
        (KeyCode::RightShift, "shift"),
    ];
    for (kc, name) in pairs {
        if ui.key(kc) {
            eng.handle_key(name);
        }
    }
    // Held directional keys drive smooth `free` movement mode
    if eng.move_mode == "free" && eng.dialogue.is_none() {
        if is_key_down(KeyCode::Up) || is_key_down(KeyCode::W) {
            eng.handle_held_move(StudioDir::Up);
        } else if is_key_down(KeyCode::Down) || is_key_down(KeyCode::S) {
            eng.handle_held_move(StudioDir::Down);
        } else if is_key_down(KeyCode::Left) || is_key_down(KeyCode::A) {
            eng.handle_held_move(StudioDir::Left);
        } else if is_key_down(KeyCode::Right) || is_key_down(KeyCode::D) {
            eng.handle_held_move(StudioDir::Right);
        }
    }
}

fn flood_fill(grid: &mut [[Option<[u8; 4]>; 16]; 16], sx: usize, sy: usize, replacement: Option<[u8; 4]>) {
    let target = grid[sy][sx];
    if target == replacement {
        return;
    }
    let mut stack = vec![(sx, sy)];
    while let Some((x, y)) = stack.pop() {
        if grid[y][x] != target {
            continue;
        }
        grid[y][x] = replacement;
        if x > 0 { stack.push((x - 1, y)); }
        if x + 1 < 16 { stack.push((x + 1, y)); }
        if y > 0 { stack.push((x, y - 1)); }
        if y + 1 < 16 { stack.push((x, y + 1)); }
    }
}

impl App {
    pub fn studio_screen(&mut self) {
        if self.studio.playing.is_some() {
            self.studio_player_screen();
            return;
        }

        let area = self.page("Game Studio", "blocks");
        let u = self.ui.u;
        let tab = self.tab(Screen::Studio);

        let tab_r = Rect::new(area.x, area.y, area.w.min(680.0 * u), 44.0 * u);
        if let Some(t) = self.ui.tabs(&["Community Hub", "Scratch IDE", "Templates", "My Games"], tab, tab_r) {
            self.set_tab(Screen::Studio, t);
            if t == 2 && self.online.studio_templates.is_none() {
                self.online.get("/api/studio/templates", Req::StudioTemplates);
            }
            if t == 3 && self.online.logged_in() {
                self.online.get("/api/studio/games?mine=1", Req::StudioMine);
            }
        }

        let blocks = self.studio.project.block_count();
        let sp_n = self.studio.project.assets.sprites.len();
        let snd_n = self.studio.project.assets.sounds.len();
        let note = format!("Blocks {blocks}/{MAX_BLOCKS} · Sprites {sp_n}/{MAX_SPRITES} · Sounds {snd_n}/{MAX_SOUNDS}");
        if area.w > 980.0 * u {
            self.ui.text(&note, area.x + area.w, area.y + 22.0 * u, 12.5, MUTED, Align::Right, false);
        }

        let body = Rect::new(area.x, area.y + 58.0 * u, area.w, area.h - 58.0 * u);
        match tab {
            0 => self.studio_hub_tab(body),
            1 => self.studio_editor_tab(body),
            2 => self.studio_templates_tab(body),
            _ => self.studio_mine_tab(body),
        }
    }

    // ---- Tab 0: Community Hub

    fn studio_hub_tab(&mut self, area: Rect) {
        let u = self.ui.u;
        let mut q = self.field("studio_q").clone();
        let search_w = (320.0 * u).min(area.w * 0.4);
        let entered = self.ui.text_input("studio_q", &mut q, Rect::new(area.x, area.y, search_w, 38.0 * u), "Search community games...", false, 48);
        self.fields.insert("studio_q", q.clone());

        let sorts = [("Popular", "popular"), ("Top Liked", "top"), ("Newest", "new")];
        let mut sx = area.x + search_w + 12.0 * u;
        for (i, (lbl, _)) in sorts.iter().enumerate() {
            let r = Rect::new(sx, area.y + 2.0 * u, 96.0 * u, 34.0 * u);
            if self.ui.chip(lbl, self.studio.hub_sort == i, r, C_BLUE) {
                self.studio.hub_sort = i;
                self.online.studio_query.clear();
            }
            sx += 102.0 * u;
        }

        let new_r = Rect::new(area.x + area.w - 148.0 * u, area.y, 148.0 * u, 38.0 * u);
        if self.ui.button_icon("Create Game", "plus", new_r, Style::Primary) {
            self.set_tab(Screen::Studio, 1);
        }

        let ty = area.y + 46.0 * u;
        let mut tx = area.x;
        let all_r = Rect::new(tx, ty, 54.0 * u, 28.0 * u);
        if self.ui.chip("All", self.studio.hub_tag.is_empty(), all_r, ACCENT) {
            self.studio.hub_tag.clear();
            self.online.studio_query.clear();
        }
        tx += 60.0 * u;
        for &tag in VALID_TAGS {
            let tw = (self.ui.measure(tag, 11.5, true) + 20.0 * u).max(58.0 * u);
            if tx + tw > area.x + area.w {
                break;
            }
            let r = Rect::new(tx, ty, tw, 28.0 * u);
            if self.ui.chip(tag, self.studio.hub_tag == tag, r, C_PURPLE) {
                self.studio.hub_tag = if self.studio.hub_tag == tag { String::new() } else { tag.into() };
                self.online.studio_query.clear();
            }
            tx += tw + 5.0 * u;
        }

        let sort_key = sorts[self.studio.hub_sort].1;
        let path = format!("/api/studio/games?q={}&sort={sort_key}&tag={}", urlencode(q.trim()), urlencode(&self.studio.hub_tag));
        if entered || self.online.studio_query != path {
            self.online.studio_query = path.clone();
            self.online.get(&path, Req::StudioGames);
        }

        let list_r = Rect::new(area.x, ty + 38.0 * u, area.w, area.h - (ty - area.y) - 38.0 * u);
        let games = self.online.studio_games.as_ref().and_then(|v| v["games"].as_array()).cloned();

        let Some(games) = games else {
            self.empty_state(list_r, "blocks", "Loading Community Hub...", "Fetching Scratch games from the server.", None);
            return;
        };
        if games.is_empty() {
            if self.empty_state(list_r, "blocks", "No community games yet", "Build an RPG, shooter, puzzle, or custom snake game in the Scratch IDE!", Some("Open Scratch IDE")) {
                self.set_tab(Screen::Studio, 1);
            }
            return;
        }
        self.draw_game_grid("studio_hub", list_r, &games, false);
    }

    fn draw_game_grid(&mut self, scroll_key: &str, area: Rect, games: &[Value], mine_mode: bool) {
        let u = self.ui.u;
        let cols = if area.w > 960.0 * u { 3 } else if area.w > 560.0 * u { 2 } else { 1 };
        let gap = 14.0 * u;
        let cw = (area.w - 10.0 * u - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 186.0 * u;
        let rows = games.len().div_ceil(cols);
        let total_h = rows as f32 * (ch + gap) + 16.0 * u;

        let off = self.ui.begin_scroll(scroll_key, area, total_h);
        for (i, g) in games.iter().enumerate() {
            let (cx, cy) = (i % cols, i / cols);
            let r = Rect::new(area.x + cx as f32 * (cw + gap), area.y - off + cy as f32 * (ch + gap), cw, ch);
            if r.y + r.h < area.y - 20.0 || r.y > area.y + area.h + 20.0 {
                continue;
            }
            self.ui.card(r);
            let gid = g["id"].as_i64().unwrap_or(0);
            let title = g["title"].as_str().unwrap_or("Untitled");
            let desc = g["description"].as_str().unwrap_or("");
            let author = g["author"].as_str().unwrap_or("unknown");
            let plays = g["plays"].as_i64().unwrap_or(0);
            let likes = g["likes"].as_i64().unwrap_or(0);
            let liked = g["liked"] == true;
            let blocks = g["block_count"].as_i64().unwrap_or(0);
            let published = g["published"] != false;
            let snake_col = rgbt(hex(g["snake_color"].as_str().unwrap_or("#22c55e")));

            rounded(Rect::new(r.x, r.y + 12.0 * u, 5.0 * u, r.h - 24.0 * u), 2.5 * u, snake_col);
            let tx = r.x + 18.0 * u;
            let tw = r.w - 30.0 * u;
            let tfit = self.ui.fit(title, 18.0, true, tw - 66.0 * u);
            self.ui.text(&tfit, tx, r.y + 24.0 * u, 18.0, INK, Align::Left, true);

            if !published {
                let dr = Rect::new(r.x + r.w - 72.0 * u, r.y + 12.0 * u, 58.0 * u, 22.0 * u);
                rounded(dr, 11.0 * u, alpha(C_GOLD, 0.2));
                self.ui.text("DRAFT", dr.x + dr.w / 2.0, dr.y + dr.h / 2.0, 10.5, C_GOLD, Align::Center, true);
            }

            let meta = if g["remixed_from"].is_i64() {
                format!("by {author}  ·  Remix  ·  {blocks} blocks")
            } else {
                format!("by {author}  ·  {blocks} blocks")
            };
            let mfit = self.ui.fit(&meta, 12.0, false, tw);
            self.ui.text(&mfit, tx, r.y + 46.0 * u, 12.0, MUTED, Align::Left, false);

            let dfit = self.ui.fit(if desc.is_empty() { "No description." } else { desc }, 12.5, false, tw);
            self.ui.text(&dfit, tx, r.y + 72.0 * u, 12.5, INK, Align::Left, false);

            let tags: Vec<&str> = g["tags"].as_array().map(|a| a.iter().filter_map(|t| t.as_str()).collect()).unwrap_or_default();
            let stat = format!("{} plays  ·  {} likes{}", plays, likes, if tags.is_empty() { String::new() } else { format!("  ·  #{}", tags.join(" #")) });
            let sfit = self.ui.fit(&stat, 12.0, true, tw);
            self.ui.text(&sfit, tx, r.y + 102.0 * u, 12.0, C_BLUE, Align::Left, true);

            let by = r.y + r.h - 46.0 * u;
            let bh = 34.0 * u;
            if mine_mode {
                let bw = (tw - 16.0 * u) / 3.0;
                if self.ui.button("Play", Rect::new(tx, by, bw, bh), Style::Primary) {
                    self.online.get(&format!("/api/studio/games/{gid}"), Req::StudioGet { for_edit: false });
                }
                if self.ui.button("Edit", Rect::new(tx + bw + 8.0 * u, by, bw, bh), Style::Secondary) {
                    self.online.get(&format!("/api/studio/games/{gid}"), Req::StudioGet { for_edit: true });
                }
                if self.ui.button("Delete", Rect::new(tx + (bw + 8.0 * u) * 2.0, by, bw, bh), Style::Danger) {
                    self.online.delete(&format!("/api/studio/games/{gid}"), Req::StudioDelete(gid));
                }
            } else {
                let pw = tw * 0.44;
                let lw = tw * 0.25;
                let rw = tw - pw - lw - 12.0 * u;
                if self.ui.button_icon("Play", "play", Rect::new(tx, by, pw, bh), Style::Primary) {
                    self.online.get(&format!("/api/studio/games/{gid}"), Req::StudioGet { for_edit: false });
                }
                let l_style = if liked { Style::Tinted(rgb(236, 72, 153)) } else { Style::Secondary };
                if self.ui.button(&format!("{} ({likes})", if liked { "Liked" } else { "Like" }), Rect::new(tx + pw + 6.0 * u, by, lw, bh), l_style) {
                    if self.online.logged_in() {
                        self.online.post(&format!("/api/studio/games/{gid}/like"), json!({}), Req::StudioLike(gid));
                    } else {
                        self.ui.toast("Log in to like Studio games.", C_GOLD);
                    }
                }
                if self.ui.button("Remix", Rect::new(tx + pw + lw + 12.0 * u, by, rw, bh), Style::Secondary) {
                    if self.online.logged_in() {
                        self.online.post(&format!("/api/studio/games/{gid}/remix"), json!({}), Req::StudioRemix(gid));
                    } else {
                        self.ui.toast("Log in to remix Studio games.", C_GOLD);
                    }
                }
            }
        }
        self.ui.end_scroll();
    }

    // ---- Tab 1: Full Scratch IDE (Scripts | Sprites & PNGs | Sounds | World & NPCs)

    fn studio_editor_tab(&mut self, area: Rect) {
        let u = self.ui.u;

        // Top Project Toolbar: Title + Sub-editor Tabs + Published + New + Save
        let bar_h = 38.0 * u;
        let title_w = (220.0 * u).min(area.w * 0.22);
        let mut title = self.studio.project.title.clone();
        self.ui.text_input("studio_title", &mut title, Rect::new(area.x, area.y, title_w, bar_h), "Game title...", false, 60);
        self.studio.project.title = title;

        let sub_x = area.x + title_w + 10.0 * u;
        let sub_w = (440.0 * u).min((area.w - title_w - 340.0 * u).max(240.0 * u));
        if let Some(sub) = self.ui.tabs(&["Scripts", "Sprites & PNGs", "Sounds", "World & NPCs"], self.studio.editor_sub, Rect::new(sub_x, area.y, sub_w, bar_h)) {
            self.studio.editor_sub = sub;
            self.ui.focus = None;
        }

        // Right-aligned Published, Blank, Save/Publish
        let save_w = 128.0 * u;
        let save_r = Rect::new(area.x + area.w - save_w, area.y, save_w, bar_h);
        let saving = self.online.is_busy(&Req::StudioSave);
        let save_lbl = if saving {
            "Saving..."
        } else if self.studio.project.id.is_some() {
            "Update"
        } else if self.studio.project.published {
            "Publish"
        } else {
            "Save Draft"
        };
        if self.ui.button(save_lbl, save_r, Style::Primary) && !saving {
            if !self.online.logged_in() {
                self.ui.toast("Log in first to save or publish Studio games.", C_GOLD);
            } else {
                let payload = self.studio.project.to_payload();
                if let Some(gid) = self.studio.project.id {
                    self.online.put(&format!("/api/studio/games/{gid}"), payload, Req::StudioSave);
                } else {
                    self.online.post("/api/studio/games", payload, Req::StudioSave);
                }
            }
        }

        let pub_r = Rect::new(save_r.x - 98.0 * u, area.y + 2.0 * u, 92.0 * u, bar_h - 4.0 * u);
        if self.ui.chip(if self.studio.project.published { "Public" } else { "Draft" }, self.studio.project.published, pub_r, ACCENT) {
            self.studio.project.published = !self.studio.project.published;
        }
        let blank_r = Rect::new(pub_r.x - 84.0 * u, area.y + 2.0 * u, 78.0 * u, bar_h - 4.0 * u);
        if self.ui.button("Blank", blank_r, Style::Ghost) {
            self.studio.project = StudioProject::blank();
            self.studio.selected_script = 0;
            self.studio.insert_target = InsertTarget::Main;
            self.studio.inspecting = None;
            self.studio.preview.reset(&self.studio.project, false);
        }

        let sub_area = Rect::new(area.x, area.y + bar_h + 10.0 * u, area.w, area.h - bar_h - 10.0 * u);
        match self.studio.editor_sub {
            0 => self.draw_scripts_subtab(sub_area),
            1 => self.draw_sprites_subtab(sub_area),
            2 => self.draw_sounds_subtab(sub_area),
            _ => self.draw_world_subtab(sub_area),
        }
    }

    // ---- Editor Subtab 0: Scripts + Palette + Inspector + Live Preview

    fn draw_scripts_subtab(&mut self, area: Rect) {
        let u = self.ui.u;
        feed_engine_keys(&mut self.studio.preview, &self.ui);
        self.studio.preview.update(self.ui.dt as f64);
        let sounds = self.studio.preview.take_sounds();
        for s in sounds {
            play_studio_sound(&self.sfx, &self.studio.preview, &s);
        }

        let gap = 12.0 * u;
        let pal_w = (236.0 * u).min(area.w * 0.23);
        let stage_w = (368.0 * u).min(area.w * 0.34);
        let ws_w = (area.w - pal_w - stage_w - gap * 2.0).max(220.0 * u);

        self.draw_block_palette(Rect::new(area.x, area.y, pal_w, area.h));
        self.draw_script_workspace(Rect::new(area.x + pal_w + gap, area.y, ws_w, area.h));
        self.draw_editor_stage(Rect::new(area.x + pal_w + ws_w + gap * 2.0, area.y, stage_w, area.h));
    }

    fn draw_block_palette(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        self.ui.text("Block Palette", r.x + 12.0 * u, r.y + 18.0 * u, 15.0, INK, Align::Left, true);

        let cats = [
            ("Events", rgb(217, 145, 10)),
            ("Move", rgb(59, 130, 246)),
            ("World", rgb(22, 163, 74)),
            ("NPCs", rgb(13, 148, 136)),
            ("Talk", rgb(219, 39, 119)),
            ("Flow", rgb(234, 88, 12)),
            ("Data", rgb(147, 51, 234)),
        ];
        let cols = 4;
        let cw = (r.w - 24.0 * u - 12.0 * u) / cols as f32;
        for (i, (lbl, col)) in cats.iter().enumerate() {
            let row = i / cols;
            let col_i = i % cols;
            let cr = Rect::new(r.x + 12.0 * u + col_i as f32 * (cw + 4.0 * u), r.y + 32.0 * u + row as f32 * 28.0 * u, cw, 24.0 * u);
            if self.ui.chip(lbl, self.studio.palette_cat == i, cr, *col) {
                self.studio.palette_cat = i;
            }
        }

        let entries: &[(&str, &str)] = match self.studio.palette_cat {
            0 => &[
                ("on_start", "When game starts"),
                ("on_tick", "Every game tick"),
                ("on_eat", "When player eats ..."),
                ("on_hit", "When player hits ..."),
                ("on_key", "When key pressed ..."),
                ("on_timer", "Every N seconds"),
                ("on_score", "When score reaches N"),
                ("on_interact", "When talking to NPC"),
                ("on_npc_touch", "When touching NPC"),
                ("on_npc_defeat", "When NPC defeated"),
                ("on_dialogue_choice", "When dialogue choice"),
                ("on_fn", "Define function [name]"),
                ("on_projectile_hit", "When projectile hits"),
            ],
            1 => &[
                ("set_move_mode", "Set movement mode"),
                ("set_speed", "Set speed (ms)"),
                ("change_speed", "Change speed (+/-)"),
                ("set_player_sprite", "Set player sprite"),
                ("set_snake_color", "Set player color"),
                ("dash", "Dash N cells"),
                ("shoot_projectile", "Shoot projectile"),
                ("grow", "Grow snake"),
                ("shrink", "Shrink snake"),
                ("teleport_random", "Teleport random"),
                ("teleport_xy", "Teleport (x, y)"),
                ("turn", "Turn direction"),
                ("give_shield", "Give shield"),
                ("reverse_snake", "Reverse snake"),
                ("set_wrap", "Set edge wrap"),
                ("set_solid_walls", "Set solid walls"),
                ("set_grow_on_eat", "Set grow on eat"),
            ],
            2 => &[
                ("spawn_random", "Spawn object random"),
                ("spawn_xy", "Spawn object (x, y)"),
                ("clear_objects", "Clear objects/NPCs"),
                ("set_tile", "Paint tile (x, y)"),
                ("clear_tiles", "Clear painted tiles"),
                ("spawn_bot", "Spawn bot snake"),
                ("set_theme", "Set arena theme"),
                ("flash_screen", "Flash screen"),
                ("play_sound", "Play sound / custom SFX"),
            ],
            3 => &[
                ("spawn_npc", "Spawn NPC"),
                ("move_npc", "Move NPC"),
                ("set_npc_behavior", "Set NPC AI behavior"),
                ("set_npc_sprite", "Set NPC sprite"),
                ("npc_say", "NPC speech bubble"),
                ("damage_npc", "Damage NPC HP"),
                ("remove_npc", "Remove NPC"),
            ],
            4 => &[
                ("show_dialogue", "Show RPG dialogue + choices"),
                ("close_dialogue", "Close dialogue box"),
                ("show_banner", "Show top banner"),
            ],
            5 => &[
                ("repeat", "Repeat N times { }"),
                ("if", "If (cond) { }"),
                ("if_else", "If (cond) { } else { }"),
                ("wait_ticks", "Wait N ticks"),
                ("call_fn", "Call function [name]"),
                ("win_game", "Win game"),
                ("lose_game", "Lose game"),
            ],
            _ => &[
                ("change_score", "Change score (+/-)"),
                ("set_score", "Set score"),
                ("set_var", "Set variable"),
                ("change_var", "Change variable"),
                ("set_flag", "Set quest flag"),
                ("give_item", "Give inventory item"),
                ("take_item", "Take inventory item"),
            ],
        };

        let list_r = Rect::new(r.x + 8.0 * u, r.y + 92.0 * u, r.w - 16.0 * u, r.h - 100.0 * u);
        let item_h = 31.0 * u;
        let total_h = entries.len() as f32 * (item_h + 5.0 * u) + 8.0 * u;
        let off = self.ui.begin_scroll("studio_palette", list_r, total_h);

        let is_events = self.studio.palette_cat == 0;
        for (i, (op, label)) in entries.iter().enumerate() {
            let br = Rect::new(list_r.x + 2.0 * u, list_r.y - off + i as f32 * (item_h + 5.0 * u), list_r.w - 10.0 * u, item_h);
            if self.ui.button(label, br, Style::Tinted(block_category_color(op))) {
                if is_events {
                    if self.studio.project.scripts.len() < MAX_SCRIPTS {
                        let id = format!("s{}", self.studio.project.scripts.len() + 1);
                        self.studio.project.scripts.push(StudioScript {
                            id,
                            x: 24,
                            y: 24 + (self.studio.project.scripts.len() as i32) * 140,
                            hat: default_hat(op),
                            blocks: Vec::new(),
                        });
                        let idx = self.studio.project.scripts.len() - 1;
                        self.studio.selected_script = idx;
                        self.studio.insert_target = InsertTarget::Main;
                        self.studio.inspecting = Some(InspectTarget::Hat(idx));
                    } else {
                        self.ui.toast("Max 40 scripts reached.", C_RED);
                    }
                } else {
                    self.append_block_to_selected(default_block(op));
                }
            }
        }
        self.ui.end_scroll();
    }

    fn append_block_to_selected(&mut self, blk: StudioBlock) {
        if self.studio.project.block_count() >= MAX_BLOCKS {
            self.ui.toast("Max 400 blocks reached.", C_RED);
            return;
        }
        if self.studio.project.scripts.is_empty() {
            self.studio.project.scripts.push(StudioScript {
                id: "s1".into(), x: 24, y: 24, hat: default_hat("on_start"), blocks: Vec::new(),
            });
            self.studio.selected_script = 0;
            self.studio.insert_target = InsertTarget::Main;
        }
        let si = self.studio.selected_script.min(self.studio.project.scripts.len() - 1);
        let sc = &mut self.studio.project.scripts[si];
        match self.studio.insert_target {
            InsertTarget::Main => {
                sc.blocks.push(blk);
                self.studio.inspecting = Some(InspectTarget::Block(si, sc.blocks.len() - 1, None));
            }
            InsertTarget::Body(bi) if bi < sc.blocks.len() && sc.blocks[bi].is_container() => {
                sc.blocks[bi].body.push(blk);
                self.studio.inspecting = Some(InspectTarget::Block(si, bi, Some((false, sc.blocks[bi].body.len() - 1))));
            }
            InsertTarget::Else(bi) if bi < sc.blocks.len() && sc.blocks[bi].op == "if_else" => {
                sc.blocks[bi].else_body.push(blk);
                self.studio.inspecting = Some(InspectTarget::Block(si, bi, Some((true, sc.blocks[bi].else_body.len() - 1))));
            }
            _ => {
                self.studio.insert_target = InsertTarget::Main;
                sc.blocks.push(blk);
                self.studio.inspecting = Some(InspectTarget::Block(si, sc.blocks.len() - 1, None));
            }
        }
    }

    fn draw_script_workspace(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        self.ui.text("Scripts (Click any hat or block to edit its properties below)", r.x + 12.0 * u, r.y + 18.0 * u, 12.5, MUTED, Align::Left, true);

        let valid_insp = self.studio.inspecting.is_some_and(|t| match t {
            InspectTarget::Hat(si) => si < self.studio.project.scripts.len(),
            InspectTarget::Block(si, bi, nest) => self.studio.project.scripts.get(si).and_then(|s| s.blocks.get(bi)).is_some_and(|b| match nest {
                None => true,
                Some((false, ci)) => ci < b.body.len(),
                Some((true, ci)) => ci < b.else_body.len(),
            }),
        });
        if !valid_insp {
            self.studio.inspecting = None;
        }
        let insp_h = match self.studio.inspecting {
            None => 0.0,
            Some(InspectTarget::Block(si, bi, nest)) => {
                let op = self.studio.project.scripts.get(si).and_then(|s| s.blocks.get(bi)).and_then(|b| match nest {
                    None => Some(b.op.as_str()),
                    Some((false, ci)) => b.body.get(ci).map(|c| c.op.as_str()),
                    Some((true, ci)) => b.else_body.get(ci).map(|c| c.op.as_str()),
                }).unwrap_or("");
                if matches!(op, "show_dialogue" | "spawn_npc") { 164.0 * u } else { 96.0 * u }
            }
            Some(InspectTarget::Hat(_)) => 88.0 * u,
        };
        let inner = Rect::new(r.x + 8.0 * u, r.y + 32.0 * u, r.w - 16.0 * u, (r.h - 40.0 * u - insp_h).max(80.0 * u));

        let mut total_h = 20.0 * u;
        for sc in &self.studio.project.scripts {
            total_h += 44.0 * u;
            for b in &sc.blocks {
                total_h += 38.0 * u;
                if b.is_container() {
                    total_h += (b.body.len().max(1) as f32) * 32.0 * u + 8.0 * u;
                    if b.op == "if_else" {
                        total_h += 24.0 * u + (b.else_body.len().max(1) as f32) * 32.0 * u + 8.0 * u;
                    }
                }
            }
            total_h += 18.0 * u;
        }

        let off = self.ui.begin_scroll("studio_workspace", inner, total_h);
        let mut y = inner.y - off;
        let w = inner.w - 10.0 * u;
        let mut remove_script: Option<usize> = None;

        for si in 0..self.studio.project.scripts.len() {
            let selected = self.studio.selected_script == si;
            let hat_r = Rect::new(inner.x + 2.0 * u, y, w, 38.0 * u);
            let hat_col = block_category_color(&self.studio.project.scripts[si].hat.op);
            rounded(hat_r, 12.0 * u, hat_col);
            let is_hat_insp = self.studio.inspecting == Some(InspectTarget::Hat(si));
            if is_hat_insp || (selected && self.studio.insert_target == InsertTarget::Main) {
                rounded_outline(hat_r, 12.0 * u, 2.0, WHITE);
            }

            let lbl = hat_label(&self.studio.project.scripts[si].hat);
            let hit_r = Rect::new(hat_r.x, hat_r.y, (hat_r.w - 96.0 * u).max(60.0 * u), hat_r.h);
            if self.ui.hover(hit_r) { self.ui.hand = true; }
            if self.ui.pressed(hit_r) {
                self.studio.selected_script = si;
                self.studio.insert_target = InsertTarget::Main;
                self.studio.inspecting = Some(InspectTarget::Hat(si));
            }
            let lfit = self.ui.fit(&lbl, 13.0, true, hit_r.w - 14.0 * u);
            self.ui.text(&lfit, hat_r.x + 10.0 * u, hat_r.y + hat_r.h / 2.0, 13.0, rgb(24, 16, 4), Align::Left, true);

            if self.ui.button("x", Rect::new(hat_r.x + hat_r.w - 28.0 * u, hat_r.y + 6.0 * u, 22.0 * u, 26.0 * u), Style::Danger) {
                remove_script = Some(si);
            }
            if self.ui.button(if selected { "Active" } else { "Select" }, Rect::new(hat_r.x + hat_r.w - 90.0 * u, hat_r.y + 6.0 * u, 56.0 * u, 26.0 * u),
                              if selected { Style::Primary } else { Style::Secondary }) {
                self.studio.selected_script = si;
                self.studio.insert_target = InsertTarget::Main;
            }
            y += 42.0 * u;

            let mut action: Option<(usize, &str)> = None;
            let blen = self.studio.project.scripts[si].blocks.len();
            for bi in 0..blen {
                let is_cont = self.studio.project.scripts[si].blocks[bi].is_container();
                let is_ifelse = self.studio.project.scripts[si].blocks[bi].op == "if_else";
                let br = Rect::new(inner.x + 12.0 * u, y, w - 12.0 * u, 34.0 * u);
                let bcol = block_category_color(&self.studio.project.scripts[si].blocks[bi].op);
                rounded(br, 7.0 * u, bcol);
                let is_insp = self.studio.inspecting == Some(InspectTarget::Block(si, bi, None));
                if is_insp { rounded_outline(br, 7.0 * u, 2.0, WHITE); }

                let ctrl_w = if is_cont { 150.0 * u } else { 86.0 * u };
                let lbl_r = Rect::new(br.x, br.y, (br.w - ctrl_w).max(60.0 * u), br.h);
                if self.ui.hover(lbl_r) { self.ui.hand = true; }
                if self.ui.pressed(lbl_r) {
                    self.studio.selected_script = si;
                    self.studio.inspecting = if is_insp { None } else { Some(InspectTarget::Block(si, bi, None)) };
                }
                let blbl = block_label(&self.studio.project.scripts[si].blocks[bi]);
                let bfit = self.ui.fit(&blbl, 12.0, true, lbl_r.w - 12.0 * u);
                self.ui.text(&bfit, br.x + 9.0 * u, br.y + br.h / 2.0, 12.0, WHITE, Align::Left, true);

                let mut bx = br.x + br.w - 25.0 * u;
                if self.ui.button("x", Rect::new(bx, br.y + 4.0 * u, 21.0 * u, 26.0 * u), Style::Danger) { action = Some((bi, "del")); }
                bx -= 24.0 * u;
                if bi + 1 < blen && self.ui.button("v", Rect::new(bx, br.y + 4.0 * u, 21.0 * u, 26.0 * u), Style::Secondary) { action = Some((bi, "down")); }
                bx -= 24.0 * u;
                if bi > 0 && self.ui.button("^", Rect::new(bx, br.y + 4.0 * u, 21.0 * u, 26.0 * u), Style::Secondary) { action = Some((bi, "up")); }
                if is_cont {
                    bx -= 64.0 * u;
                    let targeting = selected && self.studio.insert_target == InsertTarget::Body(bi);
                    if self.ui.button("+Body", Rect::new(bx, br.y + 4.0 * u, 60.0 * u, 26.0 * u), if targeting { Style::Primary } else { Style::Gold }) {
                        self.studio.selected_script = si;
                        self.studio.insert_target = if targeting { InsertTarget::Main } else { InsertTarget::Body(bi) };
                    }
                }
                y += 38.0 * u;

                if is_cont {
                    let body_len = self.studio.project.scripts[si].blocks[bi].body.len();
                    if body_len == 0 {
                        let er = Rect::new(inner.x + 30.0 * u, y, w - 30.0 * u, 26.0 * u);
                        rounded(er, 6.0 * u, alpha(bcol, 0.2));
                        self.ui.text("(empty - click +Body then a palette block)", er.x + 8.0 * u, er.y + er.h / 2.0, 11.0, MUTED, Align::Left, false);
                        y += 32.0 * u;
                    } else {
                        let mut del_sub = None;
                        for ci in 0..body_len {
                            let cr = Rect::new(inner.x + 30.0 * u, y, w - 30.0 * u, 28.0 * u);
                            let ccol = block_category_color(&self.studio.project.scripts[si].blocks[bi].body[ci].op);
                            rounded(cr, 6.0 * u, ccol);
                            let sub_i = self.studio.inspecting == Some(InspectTarget::Block(si, bi, Some((false, ci))));
                            if sub_i { rounded_outline(cr, 6.0 * u, 2.0, WHITE); }
                            let hit = Rect::new(cr.x, cr.y, (cr.w - 30.0 * u).max(50.0 * u), cr.h);
                            if self.ui.hover(hit) { self.ui.hand = true; }
                            if self.ui.pressed(hit) {
                                self.studio.inspecting = if sub_i { None } else { Some(InspectTarget::Block(si, bi, Some((false, ci)))) };
                            }
                            let clbl = block_label(&self.studio.project.scripts[si].blocks[bi].body[ci]);
                            let cfit = self.ui.fit(&clbl, 11.5, true, hit.w - 10.0 * u);
                            self.ui.text(&cfit, cr.x + 8.0 * u, cr.y + cr.h / 2.0, 11.5, WHITE, Align::Left, true);
                            if self.ui.button("x", Rect::new(cr.x + cr.w - 24.0 * u, cr.y + 3.0 * u, 20.0 * u, 22.0 * u), Style::Danger) {
                                del_sub = Some(ci);
                            }
                            y += 32.0 * u;
                        }
                        if let Some(ci) = del_sub { self.studio.project.scripts[si].blocks[bi].body.remove(ci); }
                    }
                    y += 8.0 * u;

                    if is_ifelse {
                        let eh = Rect::new(inner.x + 20.0 * u, y, w - 20.0 * u, 22.0 * u);
                        rounded(eh, 6.0 * u, alpha(bcol, 0.5));
                        self.ui.text("else", eh.x + 8.0 * u, eh.y + eh.h / 2.0, 11.5, WHITE, Align::Left, true);
                        let t_el = selected && self.studio.insert_target == InsertTarget::Else(bi);
                        if self.ui.button("+Else", Rect::new(eh.x + eh.w - 62.0 * u, eh.y + 1.0 * u, 58.0 * u, 20.0 * u), if t_el { Style::Primary } else { Style::Gold }) {
                            self.studio.selected_script = si;
                            self.studio.insert_target = if t_el { InsertTarget::Main } else { InsertTarget::Else(bi) };
                        }
                        y += 24.0 * u;

                        let el_len = self.studio.project.scripts[si].blocks[bi].else_body.len();
                        if el_len == 0 {
                            let er = Rect::new(inner.x + 30.0 * u, y, w - 30.0 * u, 26.0 * u);
                            rounded(er, 6.0 * u, alpha(bcol, 0.2));
                            self.ui.text("(empty else - click +Else then a palette block)", er.x + 8.0 * u, er.y + er.h / 2.0, 11.0, MUTED, Align::Left, false);
                            y += 32.0 * u;
                        } else {
                            let mut del_el = None;
                            for ci in 0..el_len {
                                let cr = Rect::new(inner.x + 30.0 * u, y, w - 30.0 * u, 28.0 * u);
                                let ccol = block_category_color(&self.studio.project.scripts[si].blocks[bi].else_body[ci].op);
                                rounded(cr, 6.0 * u, ccol);
                                let sub_i = self.studio.inspecting == Some(InspectTarget::Block(si, bi, Some((true, ci))));
                                if sub_i { rounded_outline(cr, 6.0 * u, 2.0, WHITE); }
                                let hit = Rect::new(cr.x, cr.y, (cr.w - 30.0 * u).max(50.0 * u), cr.h);
                                if self.ui.hover(hit) { self.ui.hand = true; }
                                if self.ui.pressed(hit) {
                                    self.studio.inspecting = if sub_i { None } else { Some(InspectTarget::Block(si, bi, Some((true, ci)))) };
                                }
                                let clbl = block_label(&self.studio.project.scripts[si].blocks[bi].else_body[ci]);
                                let cfit = self.ui.fit(&clbl, 11.5, true, hit.w - 10.0 * u);
                                self.ui.text(&cfit, cr.x + 8.0 * u, cr.y + cr.h / 2.0, 11.5, WHITE, Align::Left, true);
                                if self.ui.button("x", Rect::new(cr.x + cr.w - 24.0 * u, cr.y + 3.0 * u, 20.0 * u, 22.0 * u), Style::Danger) {
                                    del_el = Some(ci);
                                }
                                y += 32.0 * u;
                            }
                            if let Some(ci) = del_el { self.studio.project.scripts[si].blocks[bi].else_body.remove(ci); }
                        }
                        y += 8.0 * u;
                    }
                }
            }

            if let Some((bi, act)) = action {
                match act {
                    "del" => { self.studio.project.scripts[si].blocks.remove(bi); self.studio.insert_target = InsertTarget::Main; self.studio.inspecting = None; }
                    "up" if bi > 0 => self.studio.project.scripts[si].blocks.swap(bi, bi - 1),
                    "down" if bi + 1 < self.studio.project.scripts[si].blocks.len() => self.studio.project.scripts[si].blocks.swap(bi, bi + 1),
                    _ => {}
                }
            }
            y += 14.0 * u;
        }

        if let Some(si) = remove_script {
            self.studio.project.scripts.remove(si);
            self.studio.selected_script = self.studio.selected_script.min(self.studio.project.scripts.len().saturating_sub(1));
            self.studio.insert_target = InsertTarget::Main;
            self.studio.inspecting = None;
        }
        self.ui.end_scroll();

        if let Some(target) = self.studio.inspecting {
            let ir = Rect::new(r.x + 8.0 * u, r.y + r.h - insp_h + 2.0 * u, r.w - 16.0 * u, insp_h - 10.0 * u);
            match target {
                InspectTarget::Hat(si) => self.draw_hat_inspector(si, ir),
                InspectTarget::Block(si, bi, nest) => self.draw_block_inspector((si, bi, nest), ir),
            }
        }
    }

    fn draw_hat_inspector(&mut self, si: usize, r: Rect) {
        let u = self.ui.u;
        let Some(mut hat) = self.studio.project.scripts.get(si).map(|s| s.hat.clone()) else { return };
        rounded(r, 10.0 * u, CARD_HI);
        rounded_outline(r, 10.0 * u, 1.5, block_category_color(&hat.op));
        self.ui.text(&format!("Edit Event: {}", hat.op), r.x + 12.0 * u, r.y + 16.0 * u, 12.5, INK, Align::Left, true);
        if self.ui.button("Done", Rect::new(r.x + r.w - 60.0 * u, r.y + 4.0 * u, 52.0 * u, 22.0 * u), Style::Ghost) {
            self.studio.inspecting = None;
            return;
        }
        let y = r.y + 34.0 * u;
        let x = r.x + 12.0 * u;
        let w = r.w - 24.0 * u;
        let h = 32.0 * u;

        match hat.op.as_str() {
            "on_eat" => {
                let cur = hat.args["food"].as_str().unwrap_or("any").to_string();
                if self.ui.button(&format!("Food: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Secondary) {
                    hat.args["food"] = json!(cycle(&cur, VALID_FOODS));
                }
            }
            "on_hit" => {
                let cur = hat.args["target"].as_str().unwrap_or("wall").to_string();
                if self.ui.button(&format!("Hit: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Secondary) {
                    hat.args["target"] = json!(cycle(&cur, VALID_HITS));
                }
            }
            "on_key" => {
                let cur = hat.args["key"].as_str().unwrap_or("space").to_string();
                if self.ui.button(&format!("Key: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Secondary) {
                    hat.args["key"] = json!(cycle(&cur, VALID_KEYS));
                }
            }
            "on_timer" => {
                let cur = (hat.args["seconds"].as_f64().unwrap_or(3.0) * 2.0).round() as i32;
                let nv = self.ui.stepper("hat_timer", cur, 1, 120, Rect::new(x, y, 140.0 * u, h));
                hat.args["seconds"] = json!(nv as f64 / 2.0);
                self.ui.text(&format!("{:.1} sec", nv as f64 / 2.0), x + 150.0 * u, y + h / 2.0, 12.5, MUTED, Align::Left, true);
            }
            "on_score" => {
                let cur = hat.args["value"].as_i64().unwrap_or(10) as i32;
                let nv = self.ui.stepper("hat_score", cur, 1, 100000, Rect::new(x, y, 150.0 * u, h));
                hat.args["value"] = json!(nv);
            }
            "on_interact" | "on_npc_touch" | "on_npc_defeat" => {
                let mut nid = hat.args["npc_id"].as_str().unwrap_or("any").to_string();
                self.ui.text_input("hat_npc_id", &mut nid, Rect::new(x, y, w.min(220.0 * u), h), "NPC id (or 'any')...", false, 32);
                hat.args["npc_id"] = json!(nid);
            }
            "on_dialogue_choice" => {
                let mut cid = hat.args["choice_id"].as_str().unwrap_or("yes_quest").to_string();
                self.ui.text_input("hat_choice_id", &mut cid, Rect::new(x, y, w.min(240.0 * u), h), "Choice ID to match...", false, 32);
                hat.args["choice_id"] = json!(cid);
            }
            "on_fn" => {
                let mut fname = hat.args["name"].as_str().unwrap_or("my_func").to_string();
                self.ui.text_input("hat_fn_name", &mut fname, Rect::new(x, y, w.min(240.0 * u), h), "Function name...", false, 32);
                hat.args["name"] = json!(fname);
            }
            "on_projectile_hit" => {
                let cur = hat.args["target"].as_str().unwrap_or("any").to_string();
                if self.ui.button(&format!("Target: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Secondary) {
                    hat.args["target"] = json!(cycle(&cur, VALID_PROJ_TARGETS));
                }
            }
            _ => {
                self.ui.text("This event hat has no extra parameters.", x, y + h / 2.0, 12.0, MUTED, Align::Left, false);
            }
        }
        if let Some(sc) = self.studio.project.scripts.get_mut(si) {
            sc.hat = hat;
        }
    }

    fn draw_block_inspector(&mut self, (si, bi, nest): (usize, usize, Option<(bool, usize)>), r: Rect) {
        let u = self.ui.u;
        let Some(mut blk) = self.studio.project.scripts.get(si).and_then(|s| s.blocks.get(bi)).and_then(|b| match nest {
            None => Some(b.clone()),
            Some((false, ci)) => b.body.get(ci).cloned(),
            Some((true, ci)) => b.else_body.get(ci).cloned(),
        }) else {
            self.studio.inspecting = None;
            return;
        };
        let sprite_ids = self.studio.project.sprite_ids();
        let sound_refs = self.studio.project.sound_refs();

        rounded(r, 10.0 * u, CARD_HI);
        rounded_outline(r, 10.0 * u, 1.5, block_category_color(&blk.op));
        self.ui.text(&format!("Edit Block: {}", blk.op), r.x + 12.0 * u, r.y + 15.0 * u, 12.5, INK, Align::Left, true);
        if self.ui.button("Done", Rect::new(r.x + r.w - 60.0 * u, r.y + 4.0 * u, 52.0 * u, 22.0 * u), Style::Ghost) {
            self.studio.inspecting = None;
            return;
        }

        let x = r.x + 12.0 * u;
        let y = r.y + 32.0 * u;
        let w = r.w - 24.0 * u;
        let h = 30.0 * u;

        match blk.op.as_str() {
            "set_move_mode" => {
                let cur = blk.args["mode"].as_str().unwrap_or("snake").to_string();
                if self.ui.button(&format!("Mode: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Secondary) {
                    blk.args["mode"] = json!(cycle(&cur, VALID_MOVE_MODES));
                }
            }
            "set_speed" => {
                let v = self.ui.stepper("bi_ms", blk.args["ms"].as_i64().unwrap_or(120) as i32, 45, 400, Rect::new(x, y, 140.0 * u, h));
                blk.args["ms"] = json!(v);
            }
            "change_speed" => {
                let v = self.ui.stepper("bi_dms", blk.args["delta"].as_i64().unwrap_or(-5) as i32, -100, 100, Rect::new(x, y, 140.0 * u, h));
                blk.args["delta"] = json!(v);
            }
            "grow" | "shrink" => {
                let v = self.ui.stepper("bi_amt", blk.args["amount"].as_i64().unwrap_or(1) as i32, 1, 20, Rect::new(x, y, 140.0 * u, h));
                blk.args["amount"] = json!(v);
            }
            "dash" => {
                let v = self.ui.stepper("bi_dash", blk.args["steps"].as_i64().unwrap_or(3) as i32, 1, 8, Rect::new(x, y, 140.0 * u, h));
                blk.args["steps"] = json!(v);
            }
            "give_shield" => {
                let v = self.ui.stepper("bi_sh", blk.args["hits"].as_i64().unwrap_or(1) as i32, 1, 20, Rect::new(x, y, 140.0 * u, h));
                blk.args["hits"] = json!(v);
            }
            "set_wrap" | "set_solid_walls" | "set_grow_on_eat" => {
                let on = blk.args["enabled"].as_bool().unwrap_or(true);
                if self.ui.chip(if on { "Enabled: ON" } else { "Enabled: OFF" }, on, Rect::new(x, y, 140.0 * u, h), ACCENT) {
                    blk.args["enabled"] = json!(!on);
                }
            }
            "set_snake_color" | "flash_screen" => {
                let cur = blk.args["color"].as_str().unwrap_or("#38bdf8").to_string();
                if self.ui.button(&format!("Color: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Tinted(rgbt(hex(&cur)))) {
                    blk.args["color"] = json!(cycle(&cur, COLOR_SWATCHES));
                }
            }
            "set_player_sprite" => {
                let head = blk.args["head"].as_str().unwrap_or("").to_string();
                let body = blk.args["body"].as_str().unwrap_or("").to_string();
                if self.ui.button(&format!("Head: {}", if head.is_empty() { "(none)" } else { &head }), Rect::new(x, y, 150.0 * u, h), Style::Secondary) {
                    blk.args["head"] = json!(cycle_string(&head, &sprite_ids));
                }
                if self.ui.button(&format!("Body: {}", if body.is_empty() { "(none)" } else { &body }), Rect::new(x + 158.0 * u, y, 150.0 * u, h), Style::Secondary) {
                    blk.args["body"] = json!(cycle_string(&body, &sprite_ids));
                }
            }
            "shoot_projectile" => {
                let dmg = self.ui.stepper("bi_pdmg", blk.args["damage"].as_i64().unwrap_or(1) as i32, 1, 50, Rect::new(x, y, 108.0 * u, h));
                let rng = self.ui.stepper("bi_prng", blk.args["range"].as_i64().unwrap_or(12) as i32, 2, 30, Rect::new(x + 116.0 * u, y, 108.0 * u, h));
                blk.args["damage"] = json!(dmg);
                blk.args["range"] = json!(rng);
                let sp = blk.args["sprite"].as_str().unwrap_or("").to_string();
                if self.ui.button(&format!("Sprite: {}", if sp.is_empty() { "dot" } else { &sp }), Rect::new(x + 232.0 * u, y, (w - 232.0 * u).max(70.0 * u), h), Style::Secondary) {
                    blk.args["sprite"] = json!(cycle_string(&sp, &sprite_ids));
                }
            }
            "spawn_random" => {
                let cur = blk.args["kind"].as_str().unwrap_or("apple").to_string();
                let sp = blk.args["sprite"].as_str().unwrap_or("").to_string();
                if self.ui.button(&format!("Kind: {cur}"), Rect::new(x, y, 130.0 * u, h), Style::Secondary) {
                    blk.args["kind"] = json!(cycle(&cur, VALID_OBJECTS));
                }
                if self.ui.button(&format!("Sprite: {}", if sp.is_empty() { "default" } else { &sp }), Rect::new(x + 138.0 * u, y, 150.0 * u, h), Style::Secondary) {
                    blk.args["sprite"] = json!(cycle_string(&sp, &sprite_ids));
                }
            }
            "teleport_xy" | "spawn_xy" | "set_tile" => {
                let nx = self.ui.stepper("bi_x", blk.args["x"].as_i64().unwrap_or(5) as i32, 0, 39, Rect::new(x, y, 104.0 * u, h));
                let ny = self.ui.stepper("bi_y", blk.args["y"].as_i64().unwrap_or(5) as i32, 0, 27, Rect::new(x + 112.0 * u, y, 104.0 * u, h));
                blk.args["x"] = json!(nx);
                blk.args["y"] = json!(ny);
                if blk.op == "spawn_xy" {
                    let cur = blk.args["kind"].as_str().unwrap_or("wall").to_string();
                    if self.ui.button(&cur, Rect::new(x + 224.0 * u, y, 96.0 * u, h), Style::Secondary) {
                        blk.args["kind"] = json!(cycle(&cur, VALID_OBJECTS));
                    }
                } else if blk.op == "set_tile" {
                    let cur = blk.args["tile"].as_str().unwrap_or("grass").to_string();
                    if self.ui.button(&cur, Rect::new(x + 224.0 * u, y, 96.0 * u, h), Style::Secondary) {
                        blk.args["tile"] = json!(cycle(&cur, VALID_TILES));
                    }
                }
            }
            "clear_objects" => {
                let cur = blk.args["kind"].as_str().unwrap_or("walls").to_string();
                if self.ui.button(&format!("Clear: {cur}"), Rect::new(x, y, 160.0 * u, h), Style::Secondary) {
                    blk.args["kind"] = json!(cycle(&cur, VALID_CLEAR));
                }
            }
            "turn" => {
                let cur = blk.args["dir"].as_str().unwrap_or("random").to_string();
                if self.ui.button(&format!("Dir: {cur}"), Rect::new(x, y, 150.0 * u, h), Style::Secondary) {
                    blk.args["dir"] = json!(cycle(&cur, VALID_DIRS));
                }
            }
            "set_theme" => {
                let cur = blk.args["theme"].as_str().unwrap_or("neon").to_string();
                if self.ui.button(&format!("Theme: {cur}"), Rect::new(x, y, 150.0 * u, h), Style::Secondary) {
                    blk.args["theme"] = json!(cycle(&cur, VALID_THEMES));
                }
            }
            "play_sound" => {
                let cur = blk.args["sound"].as_str().unwrap_or("eat").to_string();
                if self.ui.button(&format!("Sound: {cur}"), Rect::new(x, y, 210.0 * u, h), Style::Secondary) {
                    blk.args["sound"] = json!(cycle_string(&cur, &sound_refs));
                }
                if self.ui.button("Preview", Rect::new(x + 218.0 * u, y, 84.0 * u, h), Style::Primary) {
                    let sname = blk.args["sound"].as_str().unwrap_or("eat").to_string();
                    self.studio.preview.assets = self.studio.project.assets.clone();
                    play_studio_sound(&self.sfx, &self.studio.preview, &sname);
                }
            }
            "spawn_bot" => {
                let ai = blk.args["ai"].as_str().unwrap_or("easy").to_string();
                if self.ui.button(&format!("AI: {ai}"), Rect::new(x, y, 118.0 * u, h), Style::Secondary) {
                    blk.args["ai"] = json!(cycle(&ai, VALID_AI));
                }
                let col = blk.args["color"].as_str().unwrap_or("#f97316").to_string();
                if self.ui.button("Color", Rect::new(x + 126.0 * u, y, 100.0 * u, h), Style::Tinted(rgbt(hex(&col)))) {
                    blk.args["color"] = json!(cycle(&col, COLOR_SWATCHES));
                }
            }
            "spawn_npc" => {
                let mut nid = blk.args["id"].as_str().unwrap_or("npc1").to_string();
                let mut nname = blk.args["name"].as_str().unwrap_or("Villager").to_string();
                self.ui.text_input("bi_nid", &mut nid, Rect::new(x, y, (w * 0.45).min(150.0 * u), h), "NPC id", false, 32);
                self.ui.text_input("bi_nname", &mut nname, Rect::new(x + (w * 0.45).min(150.0 * u) + 8.0 * u, y, (w * 0.5).min(180.0 * u), h), "Display name", false, 32);
                blk.args["id"] = json!(nid);
                blk.args["name"] = json!(nname);

                let y2 = y + 36.0 * u;
                let nx = self.ui.stepper("bi_nx", blk.args["x"].as_i64().unwrap_or(4) as i32, 0, 39, Rect::new(x, y2, 92.0 * u, h));
                let ny = self.ui.stepper("bi_ny", blk.args["y"].as_i64().unwrap_or(4) as i32, 0, 27, Rect::new(x + 98.0 * u, y2, 92.0 * u, h));
                let hp = self.ui.stepper("bi_nhp", blk.args["hp"].as_i64().unwrap_or(3) as i32, 1, 999, Rect::new(x + 196.0 * u, y2, 92.0 * u, h));
                blk.args["x"] = json!(nx);
                blk.args["y"] = json!(ny);
                blk.args["hp"] = json!(hp);

                let y3 = y2 + 36.0 * u;
                let beh = blk.args["behavior"].as_str().unwrap_or("idle").to_string();
                if self.ui.button(&format!("AI: {beh}"), Rect::new(x, y3, 114.0 * u, h), Style::Secondary) {
                    blk.args["behavior"] = json!(cycle(&beh, VALID_NPC_BEHAVIORS));
                }
                let sp = blk.args["sprite"].as_str().unwrap_or("").to_string();
                if self.ui.button(&format!("Sprite: {}", if sp.is_empty() { "dot" } else { &sp }), Rect::new(x + 120.0 * u, y3, 134.0 * u, h), Style::Secondary) {
                    blk.args["sprite"] = json!(cycle_string(&sp, &sprite_ids));
                }
                let solid = blk.args["solid"].as_bool().unwrap_or(true);
                if self.ui.chip(if solid { "Solid" } else { "Walk" }, solid, Rect::new(x + 260.0 * u, y3, 72.0 * u, h), ACCENT) {
                    blk.args["solid"] = json!(!solid);
                }
            }
            "move_npc" | "set_npc_behavior" | "set_npc_sprite" | "npc_say" | "damage_npc" | "remove_npc" => {
                let mut nid = blk.args["id"].as_str().unwrap_or("villager").to_string();
                let nw = 110.0 * u;
                self.ui.text_input("bi_npc_ref", &mut nid, Rect::new(x, y, nw, h), "NPC id", false, 32);
                blk.args["id"] = json!(nid);
                let rx = x + nw + 8.0 * u;
                let rw = (w - nw - 8.0 * u).max(80.0 * u);
                match blk.op.as_str() {
                    "move_npc" => {
                        let d = blk.args["dir"].as_str().unwrap_or("random").to_string();
                        if self.ui.button(&format!("Dir: {d}"), Rect::new(rx, y, rw.min(160.0 * u), h), Style::Secondary) {
                            blk.args["dir"] = json!(cycle(&d, VALID_NPC_MOVES));
                        }
                    }
                    "set_npc_behavior" => {
                        let b = blk.args["behavior"].as_str().unwrap_or("wander").to_string();
                        if self.ui.button(&format!("AI: {b}"), Rect::new(rx, y, rw.min(150.0 * u), h), Style::Secondary) {
                            blk.args["behavior"] = json!(cycle(&b, VALID_NPC_BEHAVIORS));
                        }
                    }
                    "set_npc_sprite" => {
                        let sp = blk.args["sprite"].as_str().unwrap_or("").to_string();
                        if self.ui.button(&format!("Sprite: {}", if sp.is_empty() { "(none)" } else { &sp }), Rect::new(rx, y, rw.min(160.0 * u), h), Style::Secondary) {
                            blk.args["sprite"] = json!(cycle_string(&sp, &sprite_ids));
                        }
                    }
                    "npc_say" => {
                        let mut txt = blk.args["text"].as_str().unwrap_or("").to_string();
                        self.ui.text_input("bi_npcsay", &mut txt, Rect::new(rx, y, rw, h), "Speech bubble...", false, 80);
                        blk.args["text"] = json!(txt);
                    }
                    "damage_npc" => {
                        let amt = self.ui.stepper("bi_dmgn", blk.args["amount"].as_i64().unwrap_or(1) as i32, 1, 100, Rect::new(rx, y, 120.0 * u, h));
                        blk.args["amount"] = json!(amt);
                    }
                    _ => {}
                }
            }
            "show_dialogue" => {
                let mut spk = blk.args["speaker"].as_str().unwrap_or("Narrator").to_string();
                let spk_w = (w * 0.48).min(170.0 * u);
                self.ui.text_input("bi_dlg_spk", &mut spk, Rect::new(x, y, spk_w, h), "Speaker...", false, 32);
                blk.args["speaker"] = json!(spk);
                let port = blk.args["portrait"].as_str().unwrap_or("").to_string();
                if self.ui.button(&format!("Portrait: {}", if port.is_empty() { "none" } else { &port }),
                                  Rect::new(x + spk_w + 8.0 * u, y, (w - spk_w - 8.0 * u).max(80.0 * u), h), Style::Secondary) {
                    blk.args["portrait"] = json!(cycle_string(&port, &sprite_ids));
                }

                let y2 = y + 36.0 * u;
                let mut txt = blk.args["text"].as_str().unwrap_or("").to_string();
                self.ui.text_input("bi_dlg_txt", &mut txt, Rect::new(x, y2, w, h), "Dialogue message...", false, 220);
                blk.args["text"] = json!(txt);

                let y3 = y2 + 36.0 * u;
                let mut chs: Vec<(String, String)> = blk.args["choices"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .take(2)
                            .map(|c| (c["label"].as_str().unwrap_or("").to_string(), c["id"].as_str().unwrap_or("").to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let add_w = 88.0 * u;
                if chs.len() < 2 && self.ui.button("+Choice", Rect::new(x, y3, add_w, h), Style::Primary) {
                    let n = chs.len() + 1;
                    chs.push((format!("Option {n}"), format!("choice_{n}")));
                }
                if !chs.is_empty() {
                    let clr_x = if chs.len() < 2 { x + add_w + 6.0 * u } else { x };
                    if self.ui.button("Clear Ch.", Rect::new(clr_x, y3, 76.0 * u, h), Style::Danger) {
                        chs.clear();
                    } else {
                        let start_x = clr_x + 82.0 * u;
                        let cw = ((w - (start_x - x)) / (chs.len() as f32 * 2.0) - 4.0 * u).max(44.0 * u);
                        for (i, (lbl, cid)) in chs.iter_mut().enumerate() {
                            let cx = start_x + i as f32 * (cw * 2.0 + 8.0 * u);
                            self.ui.text_input(&format!("bi_cl_{i}"), lbl, Rect::new(cx, y3, cw, h), "Label", false, 30);
                            self.ui.text_input(&format!("bi_ci_{i}"), cid, Rect::new(cx + cw + 3.0 * u, y3, cw, h), "id", false, 24);
                        }
                    }
                }
                blk.args["choices"] = json!(chs.into_iter().map(|(l, id)| json!({"label": l, "id": id})).collect::<Vec<_>>());
            }
            "show_banner" => {
                let mut s = blk.args["text"].as_str().unwrap_or("").to_string();
                self.ui.text_input("bi_ban", &mut s, Rect::new(x, y, w, h), "Banner text...", false, 80);
                blk.args["text"] = json!(s);
            }
            "win_game" | "lose_game" => {
                let mut s = blk.args["message"].as_str().unwrap_or("").to_string();
                self.ui.text_input("bi_end", &mut s, Rect::new(x, y, w, h), "End screen message...", false, 80);
                blk.args["message"] = json!(s);
            }
            "call_fn" => {
                let mut s = blk.args["name"].as_str().unwrap_or("my_func").to_string();
                self.ui.text_input("bi_fn", &mut s, Rect::new(x, y, w.min(240.0 * u), h), "Function name...", false, 32);
                blk.args["name"] = json!(s);
            }
            "change_score" => {
                let v = self.ui.stepper("bi_sc", blk.args["delta"].as_i64().unwrap_or(1) as i32, -1000, 1000, Rect::new(x, y, 140.0 * u, h));
                blk.args["delta"] = json!(v);
            }
            "set_score" => {
                let v = self.ui.stepper("bi_ssc", blk.args["value"].as_i64().unwrap_or(0) as i32, -10000, 100000, Rect::new(x, y, 140.0 * u, h));
                blk.args["value"] = json!(v);
            }
            "set_var" | "change_var" => {
                let key = if blk.op == "set_var" { "value" } else { "delta" };
                let mut vn = blk.args["name"].as_str().unwrap_or("energy").to_string();
                let nw = (w * 0.5).min(180.0 * u);
                self.ui.text_input("bi_vn", &mut vn, Rect::new(x, y, nw, h), "Variable", false, 24);
                blk.args["name"] = json!(vn);
                let nv = self.ui.stepper("bi_vv", blk.args[key].as_f64().unwrap_or(0.0) as i32, -10000, 10000, Rect::new(x + nw + 8.0 * u, y, 130.0 * u, h));
                blk.args[key] = json!(nv);
            }
            "set_flag" => {
                let mut fnm = blk.args["name"].as_str().unwrap_or("quest_active").to_string();
                let nw = (w * 0.55).min(190.0 * u);
                self.ui.text_input("bi_flg", &mut fnm, Rect::new(x, y, nw, h), "Flag name", false, 32);
                blk.args["name"] = json!(fnm);
                let on = blk.args["value"].as_bool().unwrap_or(true);
                if self.ui.chip(if on { "ON" } else { "OFF" }, on, Rect::new(x + nw + 8.0 * u, y, 80.0 * u, h), ACCENT) {
                    blk.args["value"] = json!(!on);
                }
            }
            "give_item" | "take_item" => {
                let mut item = blk.args["item"].as_str().unwrap_or("key").to_string();
                let nw = (w * 0.5).min(180.0 * u);
                self.ui.text_input("bi_itm", &mut item, Rect::new(x, y, nw, h), "Item name", false, 32);
                blk.args["item"] = json!(item);
                let amt = self.ui.stepper("bi_iamt", blk.args["amount"].as_i64().unwrap_or(1) as i32, 1, 999, Rect::new(x + nw + 8.0 * u, y, 120.0 * u, h));
                blk.args["amount"] = json!(amt);
            }
            "repeat" => {
                let v = self.ui.stepper("bi_rep", blk.args["times"].as_i64().unwrap_or(3) as i32, 1, 25, Rect::new(x, y, 130.0 * u, h));
                blk.args["times"] = json!(v);
            }
            "wait_ticks" => {
                let v = self.ui.stepper("bi_wt", blk.args["ticks"].as_i64().unwrap_or(3) as i32, 1, 100, Rect::new(x, y, 130.0 * u, h));
                blk.args["ticks"] = json!(v);
            }
            "if" | "if_else" => {
                let mut cond = blk.args["cond"].clone();
                let cop = cond["op"].as_str().unwrap_or("chance").to_string();
                if self.ui.button(&cop, Rect::new(x, y, 96.0 * u, h), Style::Secondary) {
                    cond = default_cond(cycle(&cop, VALID_CONDS));
                }
                let cx = x + 102.0 * u;
                match cond["op"].as_str().unwrap_or("") {
                    "chance" => {
                        let np = self.ui.stepper("bi_pct", cond["pct"].as_i64().unwrap_or(30) as i32, 1, 100, Rect::new(cx, y, 114.0 * u, h));
                        cond["pct"] = json!(np);
                    }
                    "score_cmp" | "length_cmp" | "time_cmp" => {
                        let cmp = cond["cmp"].as_str().unwrap_or(">=").to_string();
                        if self.ui.button(&cmp, Rect::new(cx, y, 48.0 * u, h), Style::Secondary) { cond["cmp"] = json!(cycle(&cmp, VALID_CMPS)); }
                        let nv = self.ui.stepper("bi_cv", cond["value"].as_f64().unwrap_or(10.0) as i32, -10000, 10000, Rect::new(cx + 54.0 * u, y, 116.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    "var_cmp" => {
                        let mut vn = cond["name"].as_str().unwrap_or("energy").to_string();
                        self.ui.text_input("bi_cvn", &mut vn, Rect::new(cx, y, 86.0 * u, h), "var", false, 24);
                        cond["name"] = json!(vn);
                        let cmp = cond["cmp"].as_str().unwrap_or(">=").to_string();
                        if self.ui.button(&cmp, Rect::new(cx + 90.0 * u, y, 42.0 * u, h), Style::Secondary) { cond["cmp"] = json!(cycle(&cmp, VALID_CMPS)); }
                        let nv = self.ui.stepper("bi_cvv", cond["value"].as_f64().unwrap_or(1.0) as i32, -10000, 10000, Rect::new(cx + 136.0 * u, y, 96.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    "has_flag" => {
                        let mut fnm = cond["name"].as_str().unwrap_or("quest_active").to_string();
                        self.ui.text_input("bi_cflg", &mut fnm, Rect::new(cx, y, 160.0 * u, h), "flag name", false, 32);
                        cond["name"] = json!(fnm);
                    }
                    "has_item" => {
                        let mut itm = cond["item"].as_str().unwrap_or("key").to_string();
                        self.ui.text_input("bi_citm", &mut itm, Rect::new(cx, y, 88.0 * u, h), "item", false, 32);
                        cond["item"] = json!(itm);
                        let cmp = cond["cmp"].as_str().unwrap_or(">=").to_string();
                        if self.ui.button(&cmp, Rect::new(cx + 92.0 * u, y, 42.0 * u, h), Style::Secondary) { cond["cmp"] = json!(cycle(&cmp, VALID_CMPS)); }
                        let nv = self.ui.stepper("bi_citmv", cond["value"].as_i64().unwrap_or(1) as i32, 0, 999, Rect::new(cx + 138.0 * u, y, 92.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    "npc_exists" | "near_npc" => {
                        let mut nid = cond["npc_id"].as_str().unwrap_or("any").to_string();
                        self.ui.text_input("bi_cnid", &mut nid, Rect::new(cx, y, 110.0 * u, h), "npc id", false, 32);
                        cond["npc_id"] = json!(nid);
                        if cond["op"] == "near_npc" {
                            let d = self.ui.stepper("bi_cnd", cond["dist"].as_i64().unwrap_or(2) as i32, 1, 10, Rect::new(cx + 116.0 * u, y, 96.0 * u, h));
                            cond["dist"] = json!(d);
                        }
                    }
                    "count_cmp" => {
                        let kind = cond["kind"].as_str().unwrap_or("food").to_string();
                        if self.ui.button(&kind, Rect::new(cx, y, 72.0 * u, h), Style::Secondary) { cond["kind"] = json!(cycle(&kind, VALID_COUNT)); }
                        let cmp = cond["cmp"].as_str().unwrap_or("<").to_string();
                        if self.ui.button(&cmp, Rect::new(cx + 76.0 * u, y, 42.0 * u, h), Style::Secondary) { cond["cmp"] = json!(cycle(&cmp, VALID_CMPS)); }
                        let nv = self.ui.stepper("bi_cntv", cond["value"].as_i64().unwrap_or(3) as i32, 0, 200, Rect::new(cx + 122.0 * u, y, 94.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    _ => {}
                }
                blk.args["cond"] = cond;
            }
            _ => {
                self.ui.text("This block takes no extra parameters.", x, y + h / 2.0, 12.0, MUTED, Align::Left, false);
            }
        }

        if let Some(dst) = self.studio.project.scripts.get_mut(si).and_then(|s| s.blocks.get_mut(bi)).and_then(|b| match nest {
            None => Some(b),
            Some((false, ci)) => b.body.get_mut(ci),
            Some((true, ci)) => b.else_body.get_mut(ci),
        }) {
            *dst = blk;
        }
    }

    fn draw_editor_stage(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        let pad = 12.0 * u;

        let bw = (r.w - pad * 2.0 - 8.0 * u) / 2.0;
        if self.ui.button_icon(if self.studio.preview.running { "Restart" } else { "Test Run" }, "play",
                               Rect::new(r.x + pad, r.y + pad, bw, 32.0 * u), Style::Primary) {
            self.ui.focus = None;
            self.studio.preview.reset(&self.studio.project, true);
        }
        if self.ui.button("Stop", Rect::new(r.x + pad + bw + 8.0 * u, r.y + pad, bw, 32.0 * u), Style::Secondary) {
            self.studio.preview.reset(&self.studio.project, false);
        }

        let hy = r.y + pad + 40.0 * u;
        let hud = format!(
            "Score: {} · Mode: {} · Shield: {} · {:.1}s",
            self.studio.preview.score,
            self.studio.preview.move_mode,
            self.studio.preview.shield,
            self.studio.preview.elapsed_ms / 1000.0
        );
        let hfit = self.ui.fit(&hud, 12.0, true, r.w - pad * 2.0);
        self.ui.text(&hfit, r.x + r.w / 2.0, hy + 8.0 * u, 12.0, ACCENT, Align::Center, true);

        let board_y = hy + 22.0 * u;
        let board_h = (r.h - (board_y - r.y) - 62.0 * u).max(120.0 * u);
        let board_r = Rect::new(r.x + pad, board_y, r.w - pad * 2.0, board_h);
        let pack_colors = self.board_colors();
        let my_skin = self.my_skin();
        let now_ms = self.now_ms();
        if let Some(choice) = draw_studio_board(&self.studio.preview, board_r, &mut self.ui, pack_colors, &my_skin, now_ms, false) {
            if choice == usize::MAX {
                self.studio.preview.advance_dialogue();
            } else {
                self.studio.preview.choose_dialogue(choice);
            }
        }

        if self.studio.preview.over {
            let ov = Rect::new(board_r.x + 14.0 * u, board_r.y + board_r.h / 2.0 - 34.0 * u, board_r.w - 28.0 * u, 68.0 * u);
            rounded(ov, 12.0 * u, alpha(rgb(10, 16, 26), 0.92));
            let col = if self.studio.preview.won { ACCENT } else { C_RED };
            rounded_outline(ov, 12.0 * u, 2.0, col);
            let mfit = self.ui.fit(&self.studio.preview.end_message, 14.5, true, ov.w - 16.0 * u);
            self.ui.text(&mfit, ov.x + ov.w / 2.0, ov.y + 24.0 * u, 14.5, col, Align::Center, true);
            self.ui.text("Click Test Run to play again", ov.x + ov.w / 2.0, ov.y + 48.0 * u, 11.5, MUTED, Align::Center, false);
        } else if self.studio.preview.dialogue.is_none() && !self.studio.preview.banner.is_empty() && self.studio.preview.elapsed_ms < self.studio.preview.banner_until {
            let bn = Rect::new(board_r.x + 8.0 * u, board_r.y + 8.0 * u, board_r.w - 16.0 * u, 26.0 * u);
            rounded(bn, 7.0 * u, alpha(rgb(12, 20, 32), 0.9));
            let bf = self.ui.fit(&self.studio.preview.banner, 11.5, true, bn.w - 12.0 * u);
            self.ui.text(&bf, bn.x + bn.w / 2.0, bn.y + bn.h / 2.0, 11.5, C_GOLD, Align::Center, true);
        }

        // Inventory + Vars footer
        let mut status_parts = Vec::new();
        for (k, v) in &self.studio.preview.items {
            status_parts.push(format!("{k}x{v}"));
        }
        for (k, v) in &self.studio.preview.vars {
            status_parts.push(format!("{k}={v}"));
        }
        if !status_parts.is_empty() {
            status_parts.sort();
            let line = self.ui.fit(&status_parts.join(" · "), 11.5, true, r.w - pad * 2.0);
            self.ui.text(&line, r.x + r.w / 2.0, board_r.y + board_r.h + 16.0 * u, 11.5, C_PURPLE, Align::Center, true);
        }
        self.ui.text("Arrows/WASD move · E talk · Space/Shift/1-3 actions",
                     r.x + r.w / 2.0, r.y + r.h - 14.0 * u, 11.0, FAINT, Align::Center, false);
    }

    // ---- Editor Subtab 1: PNG Importer + 16x16 Pixel Sprite Editor + Project Sprite Library

    fn draw_sprites_subtab(&mut self, area: Rect) {
        let u = self.ui.u;
        let gap = 14.0 * u;
        let left_w = (280.0 * u).min(area.w * 0.27);
        let right_w = (270.0 * u).min(area.w * 0.25);
        let mid_w = (area.w - left_w - right_w - gap * 2.0).max(260.0 * u);

        // --- Left: Project Sprite Library + PNG Importer ---
        let lib_r = Rect::new(area.x, area.y, left_w, area.h);
        self.ui.card(lib_r);
        let lx = lib_r.x + 12.0 * u;
        let lw = lib_r.w - 24.0 * u;
        self.ui.text(&format!("Sprite Library ({}/{MAX_SPRITES})", self.studio.project.assets.sprites.len()), lx, lib_r.y + 20.0 * u, 15.0, INK, Align::Left, true);

        // Import PNG section
        let mut iy = lib_r.y + 38.0 * u;
        #[cfg(target_arch = "wasm32")]
        {
            if self.ui.button_icon("Import PNG File...", "plus", Rect::new(lx, iy, lw, 34.0 * u), Style::Primary) {
                crate::net::pick_sprite();
            }
            iy += 42.0 * u;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut path = self.studio.sprite_ed.import_path.clone();
            let entered = self.ui.text_input("sp_import_path", &mut path, Rect::new(lx, iy, lw - 74.0 * u, 32.0 * u), "Path to .png file...", false, 200);
            self.studio.sprite_ed.import_path = path.clone();
            if self.ui.button("Import", Rect::new(lx + lw - 68.0 * u, iy, 68.0 * u, 32.0 * u), Style::Primary) || entered {
                if let Some(bytes) = crate::net::read_image_file(&path) {
                    let stem = std::path::Path::new(path.trim().trim_matches('"'))
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("sprite");
                    match import_image_bytes_as_sprite_png(&bytes) {
                        Ok(b64) => match self.studio.add_imported_sprite(stem, b64) {
                            Ok(id) => {
                                self.studio.sprite_ed.import_path.clear();
                                self.ui.toast(format!("Imported PNG sprite '{id}' into library!"), ACCENT);
                            }
                            Err(e) => self.ui.toast(e, C_RED),
                        },
                        Err(e) => self.ui.toast(e, C_RED),
                    }
                } else {
                    self.ui.toast("Could not read PNG file at that path.", C_RED);
                }
            }
            iy += 40.0 * u;
        }

        if self.ui.button("+ New Blank 16x16 Sprite", Rect::new(lx, iy, lw, 30.0 * u), Style::Secondary) {
            let n = self.studio.project.assets.sprites.len() + 1;
            self.studio.sprite_ed.id = format!("sprite_{n}");
            self.studio.sprite_ed.name = format!("Sprite {n}");
            self.studio.sprite_ed.role = "any".into();
            self.studio.sprite_ed.grid = [[None; 16]; 16];
        }
        iy += 38.0 * u;

        let list_r = Rect::new(lx, iy, lw, lib_r.y + lib_r.h - iy - 12.0 * u);
        let sp_count = self.studio.project.assets.sprites.len();
        let off = self.ui.begin_scroll("studio_sp_lib", list_r, sp_count as f32 * 56.0 * u + 8.0 * u);
        let mut del_idx = None;
        for i in 0..sp_count {
            let sp = self.studio.project.assets.sprites[i].clone();
            let sr = Rect::new(list_r.x, list_r.y - off + i as f32 * 56.0 * u, list_r.w - 8.0 * u, 50.0 * u);
            let active = self.studio.sprite_ed.id == sp.id;
            rounded(sr, 9.0 * u, if active { CARD_HI } else { alpha(CARD_HI, 0.55) });
            if active { rounded_outline(sr, 9.0 * u, 1.5, ACCENT); }

            // Live PNG thumbnail
            let tr = Rect::new(sr.x + 6.0 * u, sr.y + 6.0 * u, 38.0 * u, 38.0 * u);
            rounded(tr, 6.0 * u, rgb(12, 18, 28));
            if let Some(tex) = sprite_texture(&sp.png) {
                draw_texture_ex(&tex, tr.x + 2.0, tr.y + 2.0, WHITE, DrawTextureParams { dest_size: Some(vec2(tr.w - 4.0, tr.h - 4.0)), ..Default::default() });
            }

            let hit = Rect::new(sr.x, sr.y, sr.w - 30.0 * u, sr.h);
            if self.ui.hover(hit) { self.ui.hand = true; }
            if self.ui.pressed(hit) {
                self.studio.sprite_ed.id = sp.id.clone();
                self.studio.sprite_ed.name = sp.name.clone();
                self.studio.sprite_ed.role = sp.role.clone();
                self.studio.sprite_ed.grid = decode_png_to_grid16(&sp.png);
            }
            let nf = self.ui.fit(&sp.name, 13.0, true, sr.w - 86.0 * u);
            self.ui.text(&nf, sr.x + 52.0 * u, sr.y + 17.0 * u, 13.0, INK, Align::Left, true);
            self.ui.text(&format!("{} · {}", sp.id, sp.role), sr.x + 52.0 * u, sr.y + 35.0 * u, 11.0, MUTED, Align::Left, false);

            if self.ui.button("x", Rect::new(sr.x + sr.w - 26.0 * u, sr.y + 13.0 * u, 22.0 * u, 24.0 * u), Style::Danger) {
                del_idx = Some(i);
            }
        }
        if let Some(i) = del_idx {
            self.studio.project.assets.sprites.remove(i);
        }
        self.ui.end_scroll();

        // --- Center: 16x16 Pixel Art Editor ---
        let mid_r = Rect::new(area.x + left_w + gap, area.y, mid_w, area.h);
        self.ui.card(mid_r);
        let mx = mid_r.x + 14.0 * u;
        let mw = mid_r.w - 28.0 * u;

        // ID, Name, Role row
        let mut sid = self.studio.sprite_ed.id.clone();
        let mut sname = self.studio.sprite_ed.name.clone();
        self.ui.text_input("sp_id", &mut sid, Rect::new(mx, mid_r.y + 12.0 * u, mw * 0.34, 32.0 * u), "sprite_id", false, 32);
        self.ui.text_input("sp_name", &mut sname, Rect::new(mx + mw * 0.36, mid_r.y + 12.0 * u, mw * 0.38, 32.0 * u), "Display Name", false, 32);
        self.studio.sprite_ed.id = sid;
        self.studio.sprite_ed.name = sname;
        let role = self.studio.sprite_ed.role.clone();
        if self.ui.button(&role, Rect::new(mx + mw * 0.76, mid_r.y + 12.0 * u, mw * 0.24, 32.0 * u), Style::Secondary) {
            self.studio.sprite_ed.role = cycle(&role, VALID_SPRITE_ROLES).into();
        }

        // Tools row
        let ty = mid_r.y + 52.0 * u;
        let tool_labels = ["Brush", "Erase", "Fill"];
        for (i, lbl) in tool_labels.iter().enumerate() {
            if self.ui.chip(lbl, self.studio.sprite_ed.tool == i, Rect::new(mx + i as f32 * 70.0 * u, ty, 64.0 * u, 28.0 * u), C_BLUE) {
                self.studio.sprite_ed.tool = i;
            }
        }
        if self.ui.chip("Mirror X", self.studio.sprite_ed.mirror_x, Rect::new(mx + 214.0 * u, ty, 78.0 * u, 28.0 * u), C_PURPLE) {
            self.studio.sprite_ed.mirror_x = !self.studio.sprite_ed.mirror_x;
        }
        if self.ui.button("Clear", Rect::new(mx + mw - 64.0 * u, ty, 64.0 * u, 28.0 * u), Style::Ghost) {
            self.studio.sprite_ed.grid = [[None; 16]; 16];
        }

        // 16x16 Interactive Canvas
        let canvas_max = (mw).min(mid_r.h - 210.0 * u).max(160.0 * u);
        let cell = (canvas_max / 16.0).floor().max(8.0);
        let side = cell * 16.0;
        let cx = mid_r.x + (mid_r.w - side) / 2.0;
        let cy = ty + 38.0 * u;

        for y in 0..16 {
            for x in 0..16 {
                let pr = Rect::new(cx + x as f32 * cell, cy + y as f32 * cell, cell, cell);
                let chk = if (x + y) % 2 == 0 { rgb(26, 35, 48) } else { rgb(20, 28, 39) };
                draw_rectangle(pr.x, pr.y, pr.w, pr.h, chk);
                if let Some(c) = self.studio.sprite_ed.grid[y][x] {
                    draw_rectangle(pr.x, pr.y, pr.w, pr.h, Color::from_rgba(c[0], c[1], c[2], c[3]));
                }
                draw_rectangle_lines(pr.x, pr.y, pr.w, pr.h, 0.5, alpha(LINE, 0.35));

                if self.ui.hover(pr) {
                    self.ui.hand = true;
                    if is_mouse_button_down(MouseButton::Right) {
                        self.studio.sprite_ed.grid[y][x] = None;
                        if self.studio.sprite_ed.mirror_x {
                            self.studio.sprite_ed.grid[y][15 - x] = None;
                        }
                    } else if self.ui.down {
                        match self.studio.sprite_ed.tool {
                            0 => {
                                let c = Some(self.studio.sprite_ed.color);
                                self.studio.sprite_ed.grid[y][x] = c;
                                if self.studio.sprite_ed.mirror_x { self.studio.sprite_ed.grid[y][15 - x] = c; }
                            }
                            1 => {
                                self.studio.sprite_ed.grid[y][x] = None;
                                if self.studio.sprite_ed.mirror_x { self.studio.sprite_ed.grid[y][15 - x] = None; }
                            }
                            _ if self.ui.clicked => {
                                let c = Some(self.studio.sprite_ed.color);
                                flood_fill(&mut self.studio.sprite_ed.grid, x, y, c);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        // Color swatches + Save to Library button
        let sw_y = cy + side + 12.0 * u;
        let sw_sz = ((mw - 15.0 * 4.0 * u) / 16.0).min(24.0 * u);
        for (i, hex_s) in COLOR_SWATCHES.iter().enumerate() {
            let (rr, gg, bb) = hex(hex_s);
            let sr = Rect::new(mx + i as f32 * (sw_sz + 4.0 * u), sw_y, sw_sz, sw_sz);
            rounded(sr, 4.0 * u, rgb(rr, gg, bb));
            if self.studio.sprite_ed.color == [rr, gg, bb, 255] {
                rounded_outline(sr, 4.0 * u, 2.0, WHITE);
            }
            if self.ui.pressed(sr) {
                self.studio.sprite_ed.color = [rr, gg, bb, 255];
                self.studio.sprite_ed.tool = 0;
            }
        }

        // Starter stamps row + Save button
        let st_y = sw_y + sw_sz + 10.0 * u;
        let stamps = ["hero", "wizard", "coin", "slime", "chest", "ship"];
        let stw = (mw - 140.0 * u - 25.0 * u) / stamps.len() as f32;
        for (i, s) in stamps.iter().enumerate() {
            if self.ui.button(s, Rect::new(mx + i as f32 * (stw + 4.0 * u), st_y, stw, 30.0 * u), Style::Ghost) {
                self.studio.sprite_ed.grid = stamp_grid16(s);
            }
        }
        if self.ui.button("Save to Library", Rect::new(mx + mw - 134.0 * u, st_y, 134.0 * u, 32.0 * u), Style::Primary) {
            let clean_id: String = self.studio.sprite_ed.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(32).collect();
            let id = if clean_id.is_empty() { format!("sprite_{}", self.studio.project.assets.sprites.len() + 1) } else { clean_id };
            let png = encode_grid16_to_png_b64(&self.studio.sprite_ed.grid);
            let sp = StudioSprite {
                id: id.clone(),
                name: if self.studio.sprite_ed.name.trim().is_empty() { id.clone() } else { self.studio.sprite_ed.name.trim().into() },
                role: self.studio.sprite_ed.role.clone(),
                png,
            };
            if let Some(existing) = self.studio.project.assets.sprites.iter_mut().find(|s| s.id == id) {
                *existing = sp;
                self.ui.toast(format!("Updated sprite '{id}' in library!"), ACCENT);
            } else if self.studio.project.assets.sprites.len() < MAX_SPRITES {
                self.studio.project.assets.sprites.push(sp);
                self.ui.toast(format!("Saved sprite '{id}' to library!"), ACCENT);
            } else {
                self.ui.toast("Sprite library full (max 24).", C_RED);
            }
            self.studio.preview.reset(&self.studio.project, false);
        }

        // --- Right: Quick Sprite Assignments ---
        let rr = Rect::new(area.x + left_w + mid_w + gap * 2.0, area.y, right_w, area.h);
        self.ui.card(rr);
        let rx = rr.x + 14.0 * u;
        let rw = rr.w - 28.0 * u;
        self.ui.text("Default Game Sprites", rx, rr.y + 20.0 * u, 15.0, INK, Align::Left, true);
        self.ui.wrapped("Assign any PNG sprite from your project library to replace the player, food, or walls!", rx, rr.y + 38.0 * u, rw, 12.0, MUTED, false);

        let sprite_ids = self.studio.project.sprite_ids();
        let slots = [
            ("Player Head", self.studio.project.config.head_sprite.clone()),
            ("Player Body", self.studio.project.config.body_sprite.clone()),
            ("Apple / Food", self.studio.project.config.food_sprite.clone()),
            ("Walls", self.studio.project.config.wall_sprite.clone()),
        ];
        let mut sy = rr.y + 102.0 * u;
        for (idx, (lbl, cur)) in slots.iter().enumerate() {
            self.ui.text(lbl, rx, sy + 12.0 * u, 13.0, INK, Align::Left, true);
            let shown = if cur.is_empty() { "(default shape)".to_string() } else { cur.clone() };
            if self.ui.button(&shown, Rect::new(rx, sy + 24.0 * u, rw, 34.0 * u), Style::Secondary) {
                let next = cycle_string(cur, &sprite_ids);
                match idx {
                    0 => self.studio.project.config.head_sprite = next,
                    1 => self.studio.project.config.body_sprite = next,
                    2 => self.studio.project.config.food_sprite = next,
                    _ => self.studio.project.config.wall_sprite = next,
                }
            }
            sy += 70.0 * u;
        }
    }

    // ---- Editor Subtab 2: Synth Sound Editor + Project Sound Library

    fn draw_sounds_subtab(&mut self, area: Rect) {
        let u = self.ui.u;
        let gap = 14.0 * u;
        let left_w = (290.0 * u).min(area.w * 0.28);
        let lib_r = Rect::new(area.x, area.y, left_w, area.h);
        let ed_r = Rect::new(area.x + left_w + gap, area.y, area.w - left_w - gap, area.h);

        // --- Left: Project Sound Library ---
        self.ui.card(lib_r);
        let lx = lib_r.x + 12.0 * u;
        let lw = lib_r.w - 24.0 * u;
        self.ui.text(&format!("Sound Library ({}/{MAX_SOUNDS})", self.studio.project.assets.sounds.len()), lx, lib_r.y + 20.0 * u, 15.0, INK, Align::Left, true);

        if self.ui.button("+ New Custom Sound", Rect::new(lx, lib_r.y + 38.0 * u, lw, 32.0 * u), Style::Primary) {
            let n = self.studio.project.assets.sounds.len() + 1;
            self.studio.sound_ed.sound = StudioSound {
                id: format!("sfx_{n}"),
                name: format!("Sound {n}"),
                wave: "square".into(),
                notes: vec![StudioSoundNote { freq: 520.0, dur: 0.12, slide: 140.0, gain: 0.25, delay: 0.0 }],
            };
        }

        let list_r = Rect::new(lx, lib_r.y + 80.0 * u, lw, lib_r.h - 92.0 * u);
        let count = self.studio.project.assets.sounds.len();
        let off = self.ui.begin_scroll("studio_snd_lib", list_r, count as f32 * 52.0 * u + 8.0 * u);
        let mut del_i = None;
        for i in 0..count {
            let snd = self.studio.project.assets.sounds[i].clone();
            let sr = Rect::new(list_r.x, list_r.y - off + i as f32 * 52.0 * u, list_r.w - 8.0 * u, 46.0 * u);
            let active = self.studio.sound_ed.sound.id == snd.id;
            rounded(sr, 9.0 * u, if active { CARD_HI } else { alpha(CARD_HI, 0.55) });
            if active { rounded_outline(sr, 9.0 * u, 1.5, ACCENT); }

            let hit = Rect::new(sr.x, sr.y, sr.w - 64.0 * u, sr.h);
            if self.ui.hover(hit) { self.ui.hand = true; }
            if self.ui.pressed(hit) {
                self.studio.sound_ed.sound = snd.clone();
            }
            self.ui.text(&self.ui.fit(&snd.name, 13.0, true, hit.w - 14.0 * u), sr.x + 10.0 * u, sr.y + 16.0 * u, 13.0, INK, Align::Left, true);
            self.ui.text(&format!("sfx:{} · {}", snd.id, snd.wave), sr.x + 10.0 * u, sr.y + 33.0 * u, 11.0, MUTED, Align::Left, false);

            if self.ui.button(">", Rect::new(sr.x + sr.w - 56.0 * u, sr.y + 10.0 * u, 26.0 * u, 26.0 * u), Style::Primary) {
                let notes: Vec<_> = snd.notes.iter().map(|n| (n.freq, n.dur, n.slide, n.gain, n.delay)).collect();
                self.sfx.play_custom_synth(&snd.wave, &notes);
            }
            if self.ui.button("x", Rect::new(sr.x + sr.w - 26.0 * u, sr.y + 10.0 * u, 22.0 * u, 26.0 * u), Style::Danger) {
                del_i = Some(i);
            }
        }
        if let Some(i) = del_i {
            self.studio.project.assets.sounds.remove(i);
        }
        self.ui.end_scroll();

        // --- Right: Chiptune / Synth Sound Designer ---
        self.ui.card(ed_r);
        let ex = ed_r.x + 16.0 * u;
        let ew = ed_r.w - 32.0 * u;
        self.ui.text("Synth Sound Designer (use as sfx:<id> in Play Sound blocks)", ex, ed_r.y + 20.0 * u, 15.0, INK, Align::Left, true);

        let mut sid = self.studio.sound_ed.sound.id.clone();
        let mut sname = self.studio.sound_ed.sound.name.clone();
        self.ui.text_input("snd_id", &mut sid, Rect::new(ex, ed_r.y + 38.0 * u, ew * 0.34, 34.0 * u), "sound_id", false, 32);
        self.ui.text_input("snd_name", &mut sname, Rect::new(ex + ew * 0.36, ed_r.y + 38.0 * u, ew * 0.36, 34.0 * u), "Display Name", false, 32);
        self.studio.sound_ed.sound.id = sid;
        self.studio.sound_ed.sound.name = sname;

        if self.ui.button_icon("Test Play", "play", Rect::new(ex + ew * 0.74, ed_r.y + 38.0 * u, ew * 0.26, 34.0 * u), Style::Gold) {
            let notes: Vec<_> = self.studio.sound_ed.sound.notes.iter().map(|n| (n.freq, n.dur, n.slide, n.gain, n.delay)).collect();
            self.sfx.play_custom_synth(&self.studio.sound_ed.sound.wave, &notes);
        }

        // Waveform chips
        let wy = ed_r.y + 84.0 * u;
        self.ui.text("Wave:", ex, wy + 14.0 * u, 13.0, MUTED, Align::Left, true);
        for (i, &wname) in VALID_WAVES.iter().enumerate() {
            if self.ui.chip(wname, self.studio.sound_ed.sound.wave == wname, Rect::new(ex + 56.0 * u + i as f32 * 84.0 * u, wy, 78.0 * u, 28.0 * u), C_BLUE) {
                self.studio.sound_ed.sound.wave = wname.into();
            }
        }

        // 1-Click Synth Presets
        let py = wy + 38.0 * u;
        self.ui.text("Presets:", ex, py + 13.0 * u, 12.5, MUTED, Align::Left, true);
        let presets = ["Laser", "Coin", "Jump", "Talk Blip", "Explosion", "Fanfare"];
        let pw = ((ew - 64.0 * u) / presets.len() as f32 - 5.0 * u).min(96.0 * u);
        for (i, &pname) in presets.iter().enumerate() {
            if self.ui.button(pname, Rect::new(ex + 64.0 * u + i as f32 * (pw + 5.0 * u), py, pw, 26.0 * u), Style::Ghost) {
                let (w, ns) = match pname {
                    "Laser" => ("saw", vec![StudioSoundNote { freq: 980.0, dur: 0.1, slide: -680.0, gain: 0.24, delay: 0.0 }]),
                    "Coin" => ("square", vec![
                        StudioSoundNote { freq: 988.0, dur: 0.07, slide: 0.0, gain: 0.22, delay: 0.0 },
                        StudioSoundNote { freq: 1319.0, dur: 0.18, slide: 0.0, gain: 0.22, delay: 0.07 },
                    ]),
                    "Jump" => ("triangle", vec![StudioSoundNote { freq: 280.0, dur: 0.16, slide: 420.0, gain: 0.3, delay: 0.0 }]),
                    "Talk Blip" => ("triangle", vec![StudioSoundNote { freq: 440.0, dur: 0.06, slide: 90.0, gain: 0.25, delay: 0.0 }]),
                    "Explosion" => ("noise", vec![StudioSoundNote { freq: 140.0, dur: 0.28, slide: -100.0, gain: 0.35, delay: 0.0 }]),
                    _ => ("square", vec![
                        StudioSoundNote { freq: 523.0, dur: 0.1, slide: 0.0, gain: 0.22, delay: 0.0 },
                        StudioSoundNote { freq: 659.0, dur: 0.1, slide: 0.0, gain: 0.22, delay: 0.1 },
                        StudioSoundNote { freq: 784.0, dur: 0.12, slide: 0.0, gain: 0.24, delay: 0.2 },
                        StudioSoundNote { freq: 1046.0, dur: 0.26, slide: 0.0, gain: 0.28, delay: 0.32 },
                    ]),
                };
                self.studio.sound_ed.sound.wave = w.into();
                self.studio.sound_ed.sound.notes = ns;
                let notes: Vec<_> = self.studio.sound_ed.sound.notes.iter().map(|n| (n.freq, n.dur, n.slide, n.gain, n.delay)).collect();
                self.sfx.play_custom_synth(&self.studio.sound_ed.sound.wave, &notes);
            }
        }

        // Note Sequencer rows
        let ny0 = py + 40.0 * u;
        self.ui.text("Notes (Freq Hz · Dur ms · Slide Hz · Delay ms)", ex, ny0 + 10.0 * u, 12.5, INK, Align::Left, true);
        if self.studio.sound_ed.sound.notes.len() < 6
            && self.ui.button("+ Add Note", Rect::new(ex + ew - 102.0 * u, ny0 - 2.0 * u, 102.0 * u, 26.0 * u), Style::Secondary)
        {
            let delay = self.studio.sound_ed.sound.notes.len() as f64 * 0.1;
            self.studio.sound_ed.sound.notes.push(StudioSoundNote { freq: 660.0, dur: 0.12, slide: 0.0, gain: 0.24, delay });
        }

        let mut rm_note = None;
        for i in 0..self.studio.sound_ed.sound.notes.len() {
            let ry = ny0 + 28.0 * u + i as f32 * 40.0 * u;
            if ry + 36.0 * u > ed_r.y + ed_r.h - 56.0 * u {
                break;
            }
            let n = &mut self.studio.sound_ed.sound.notes[i];
            let sw = ((ew - 42.0 * u) / 4.0 - 6.0 * u).min(130.0 * u);
            n.freq = self.ui.stepper(&format!("sn_f{i}"), n.freq.round() as i32, 60, 3000, Rect::new(ex, ry, sw, 32.0 * u)) as f64;
            n.dur = self.ui.stepper(&format!("sn_d{i}"), (n.dur * 1000.0).round() as i32, 20, 1200, Rect::new(ex + sw + 6.0 * u, ry, sw, 32.0 * u)) as f64 / 1000.0;
            n.slide = self.ui.stepper(&format!("sn_s{i}"), n.slide.round() as i32, -1500, 1500, Rect::new(ex + (sw + 6.0 * u) * 2.0, ry, sw, 32.0 * u)) as f64;
            n.delay = self.ui.stepper(&format!("sn_t{i}"), (n.delay * 1000.0).round() as i32, 0, 1500, Rect::new(ex + (sw + 6.0 * u) * 3.0, ry, sw, 32.0 * u)) as f64 / 1000.0;
            if self.studio.sound_ed.sound.notes.len() > 1
                && self.ui.button("x", Rect::new(ex + ew - 28.0 * u, ry + 3.0 * u, 26.0 * u, 26.0 * u), Style::Danger)
            {
                rm_note = Some(i);
            }
        }
        if let Some(i) = rm_note {
            self.studio.sound_ed.sound.notes.remove(i);
        }

        // Save Sound to Library
        if self.ui.button("Save Sound to Project Library", Rect::new(ex, ed_r.y + ed_r.h - 46.0 * u, 240.0 * u, 36.0 * u), Style::Primary) {
            let clean_id: String = self.studio.sound_ed.sound.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(32).collect();
            let id = if clean_id.is_empty() { format!("sfx_{}", self.studio.project.assets.sounds.len() + 1) } else { clean_id };
            let mut snd = self.studio.sound_ed.sound.clone();
            snd.id = id.clone();
            if snd.name.trim().is_empty() { snd.name = id.clone(); }
            if let Some(existing) = self.studio.project.assets.sounds.iter_mut().find(|s| s.id == id) {
                *existing = snd;
                self.ui.toast(format!("Updated custom sound 'sfx:{id}'!"), ACCENT);
            } else if self.studio.project.assets.sounds.len() < MAX_SOUNDS {
                self.studio.project.assets.sounds.push(snd);
                self.ui.toast(format!("Saved custom sound 'sfx:{id}' to library!"), ACCENT);
            } else {
                self.ui.toast("Sound library full (max 24).", C_RED);
            }
        }
    }

    // ---- Editor Subtab 3: World Rules, Movement Customization & Visual Map/NPC Painter

    fn draw_world_subtab(&mut self, area: Rect) {
        let u = self.ui.u;
        let gap = 14.0 * u;
        let left_w = (360.0 * u).min(area.w * 0.34);
        let cfg_r = Rect::new(area.x, area.y, left_w, area.h);
        let map_r = Rect::new(area.x + left_w + gap, area.y, area.w - left_w - gap, area.h);

        // --- Left: Movement & Physics Rules ---
        self.ui.card(cfg_r);
        let inner = Rect::new(cfg_r.x + 12.0 * u, cfg_r.y + 12.0 * u, cfg_r.w - 24.0 * u, cfg_r.h - 24.0 * u);
        let off = self.ui.begin_scroll("studio_world_cfg", inner, 580.0 * u);
        let x = inner.x;
        let w = inner.w - 10.0 * u;
        let mut y = inner.y - off;

        self.ui.text("Movement Style", x, y + 12.0 * u, 15.0, INK, Align::Left, true);
        y += 26.0 * u;
        let mw = (w - 16.0 * u) / 5.0;
        for (i, &m) in VALID_MOVE_MODES.iter().enumerate() {
            if self.ui.chip(m, self.studio.project.config.move_mode == m, Rect::new(x + i as f32 * (mw + 4.0 * u), y, mw, 28.0 * u), C_BLUE) {
                self.studio.project.config.move_mode = m.into();
            }
        }
        y += 38.0 * u;

        let toggles: [(&str, bool); 6] = [
            ("Use player's equipped skin", self.studio.project.config.use_equipped_skin),
            ("Grow tail on eat", self.studio.project.config.grow_on_eat),
            ("Allow 180 reverse turn", self.studio.project.config.allow_reverse),
            ("Solid arena edges (no edge death)", self.studio.project.config.solid_edges),
            ("Solid walls (block instead of crash)", self.studio.project.config.solid_walls),
            ("Wrap around edges", self.studio.project.config.wrap),
        ];
        for (i, (lbl, val)) in toggles.iter().enumerate() {
            if self.ui.toggle(lbl, *val, Rect::new(x, y, w, 30.0 * u)) {
                match i {
                    0 => self.studio.project.config.use_equipped_skin = !val,
                    1 => self.studio.project.config.grow_on_eat = !val,
                    2 => self.studio.project.config.allow_reverse = !val,
                    3 => self.studio.project.config.solid_edges = !val,
                    4 => self.studio.project.config.solid_walls = !val,
                    _ => self.studio.project.config.wrap = !val,
                }
            }
            y += 34.0 * u;
        }

        // Dimensions & numbers
        y += 6.0 * u;
        let sw = (w - 8.0 * u) / 2.0;
        self.ui.text("Width / Height", x, y + 10.0 * u, 12.5, MUTED, Align::Left, true);
        y += 20.0 * u;
        self.studio.project.config.width = self.ui.stepper("w_w", self.studio.project.config.width, 8, 40, Rect::new(x, y, sw, 30.0 * u));
        self.studio.project.config.height = self.ui.stepper("w_h", self.studio.project.config.height, 8, 28, Rect::new(x + sw + 8.0 * u, y, sw, 30.0 * u));
        y += 38.0 * u;

        self.ui.text("Speed (ms) / Start Len", x, y + 10.0 * u, 12.5, MUTED, Align::Left, true);
        y += 20.0 * u;
        self.studio.project.config.tick_ms = self.ui.stepper("w_ms", self.studio.project.config.tick_ms, 45, 400, Rect::new(x, y, sw, 30.0 * u));
        self.studio.project.config.start_length = self.ui.stepper("w_len", self.studio.project.config.start_length, 1, 12, Rect::new(x + sw + 8.0 * u, y, sw, 30.0 * u));
        y += 38.0 * u;

        self.ui.text("Start Apples / Goal Score", x, y + 10.0 * u, 12.5, MUTED, Align::Left, true);
        y += 20.0 * u;
        self.studio.project.config.start_apples = self.ui.stepper("w_app", self.studio.project.config.start_apples, 0, 15, Rect::new(x, y, sw, 30.0 * u));
        self.studio.project.config.goal_score = self.ui.stepper("w_goal", self.studio.project.config.goal_score, 0, 10000, Rect::new(x + sw + 8.0 * u, y, sw, 30.0 * u));
        y += 40.0 * u;

        let th = self.studio.project.config.theme.clone();
        if self.ui.button(&format!("Theme: {th}"), Rect::new(x, y, sw, 30.0 * u), Style::Secondary) {
            self.studio.project.config.theme = cycle(&th, VALID_THEMES).into();
        }
        let col = self.studio.project.config.snake_color.clone();
        if self.ui.button("Color", Rect::new(x + sw + 8.0 * u, y, sw, 30.0 * u), Style::Tinted(rgbt(hex(&col)))) {
            self.studio.project.config.snake_color = cycle(&col, COLOR_SWATCHES).into();
        }
        y += 40.0 * u;

        let mut desc = self.studio.project.description.clone();
        self.ui.text_input("w_desc", &mut desc, Rect::new(x, y, w, 32.0 * u), "Game description...", false, 300);
        self.studio.project.description = desc;
        y += 40.0 * u;

        self.ui.text("Tags (max 4):", x, y + 10.0 * u, 12.0, MUTED, Align::Left, true);
        y += 20.0 * u;
        let mut tx = x;
        for &tag in VALID_TAGS {
            let tw = (self.ui.measure(tag, 11.0, true) + 18.0 * u).max(52.0 * u);
            if tx + tw > x + w {
                tx = x;
                y += 28.0 * u;
            }
            let active = self.studio.project.tags.iter().any(|t| t == tag);
            if self.ui.chip(tag, active, Rect::new(tx, y, tw, 24.0 * u), C_PURPLE) {
                if active { self.studio.project.tags.retain(|t| t != tag); }
                else if self.studio.project.tags.len() < 4 { self.studio.project.tags.push(tag.into()); }
            }
            tx += tw + 4.0 * u;
        }
        self.ui.end_scroll();

        // --- Right: Visual Map, Tile, Object & NPC Painter ---
        self.ui.card(map_r);
        let mx = map_r.x + 14.0 * u;
        let mw = map_r.w - 28.0 * u;
        let my = map_r.y + 12.0 * u;

        // Paint tool selector
        let ptools = [("Paint Tile", ACCENT), ("Place Object", C_GOLD), ("Place NPC", rgb(13, 148, 136)), ("Eraser", C_RED)];
        for (i, (lbl, col)) in ptools.iter().enumerate() {
            if self.ui.chip(lbl, self.studio.world_ed.tool == i, Rect::new(mx + i as f32 * 104.0 * u, my, 98.0 * u, 28.0 * u), *col) {
                self.studio.world_ed.tool = i;
            }
        }
        if self.ui.button("Clear Map", Rect::new(mx + mw - 86.0 * u, my, 86.0 * u, 28.0 * u), Style::Ghost) {
            self.studio.project.config.initial_tiles.clear();
            self.studio.project.config.initial_objects.clear();
            self.studio.project.config.initial_npcs.clear();
        }

        // Sub-options bar for active paint tool
        let sy = my + 36.0 * u;
        let mut grid_top = sy + 38.0 * u;
        match self.studio.world_ed.tool {
            0 => {
                for (i, &t) in VALID_TILES.iter().enumerate() {
                    if self.ui.chip(t, self.studio.world_ed.tile == t, Rect::new(mx + i as f32 * 70.0 * u, sy, 64.0 * u, 26.0 * u), ACCENT) {
                        self.studio.world_ed.tile = t.into();
                    }
                }
            }
            1 => {
                for (i, &o) in VALID_OBJECTS.iter().enumerate() {
                    if self.ui.chip(o, self.studio.world_ed.obj_kind == o, Rect::new(mx + i as f32 * 74.0 * u, sy, 68.0 * u, 26.0 * u), C_GOLD) {
                        self.studio.world_ed.obj_kind = o.into();
                    }
                }
            }
            2 => {
                let sp_ids = self.studio.project.sprite_ids();
                let mut nid = self.studio.world_ed.npc_id.clone();
                let mut nname = self.studio.world_ed.npc_name.clone();
                self.ui.text_input("we_nid", &mut nid, Rect::new(mx, sy, 100.0 * u, 28.0 * u), "npc id", false, 32);
                self.ui.text_input("we_nname", &mut nname, Rect::new(mx + 106.0 * u, sy, 118.0 * u, 28.0 * u), "NPC Name", false, 32);
                self.studio.world_ed.npc_id = nid;
                self.studio.world_ed.npc_name = nname;
                let sp = self.studio.world_ed.npc_sprite.clone();
                if self.ui.button(&format!("Sp:{}", if sp.is_empty() { "dot" } else { &sp }), Rect::new(mx + 230.0 * u, sy, 94.0 * u, 28.0 * u), Style::Secondary) {
                    self.studio.world_ed.npc_sprite = cycle_string(&sp, &sp_ids);
                }
                let beh = self.studio.world_ed.npc_behavior.clone();
                if self.ui.button(&format!("AI:{beh}"), Rect::new(mx + 330.0 * u, sy, 92.0 * u, 28.0 * u), Style::Secondary) {
                    self.studio.world_ed.npc_behavior = cycle(&beh, VALID_NPC_BEHAVIORS).into();
                }
                let mut dlg = self.studio.world_ed.npc_dialogue.clone();
                self.ui.text_input("we_ndlg", &mut dlg, Rect::new(mx, sy + 34.0 * u, mw, 28.0 * u), "Default greeting dialogue (or use on_interact script)...", false, 200);
                self.studio.world_ed.npc_dialogue = dlg;
                grid_top = sy + 70.0 * u;
            }
            _ => {
                self.ui.text("Click any cell on the map to erase its tile, object, or NPC.", mx, sy + 12.0 * u, 12.5, MUTED, Align::Left, false);
            }
        }

        // Interactive Grid Canvas (ordinary Crustacean checkerboard + rounded frame)
        let gw = self.studio.project.config.width.clamp(8, 40);
        let gh = self.studio.project.config.height.clamp(8, 28);
        let grid_area = Rect::new(mx, grid_top, mw, (map_r.y + map_r.h - grid_top - 14.0 * u).max(120.0 * u));
        let bcolors = studio_board_colors(&self.studio.project.config.theme, self.board_colors());
        let cell = ((grid_area.w - 20.0) / gw as f32).min((grid_area.h - 20.0) / gh as f32).floor().max(6.0);
        let bw = cell * gw as f32;
        let bh = cell * gh as f32;
        let ox = (grid_area.x + (grid_area.w - bw) / 2.0).round();
        let oy = (grid_area.y + (grid_area.h - bh) / 2.0).round();
        let pad = (cell * 0.2).max(4.0);
        rounded(Rect::new(ox - pad, oy - pad, bw + pad * 2.0, bh + pad * 2.0), pad * 1.4, bcolors.border);

        for y in 0..gh {
            for x in 0..gw {
                let cr = Rect::new(ox + x as f32 * cell, oy + y as f32 * cell, cell, cell);
                draw_rectangle(cr.x, cr.y, cr.w + 0.5, cr.h + 0.5, bcolors.tile(x, y, false));
                if let Some(t) = self.studio.project.config.initial_tiles.iter().find(|t| t.x == x && t.y == y) {
                    if t.tile == "sand" {
                        draw_rectangle(cr.x, cr.y, cr.w + 0.5, cr.h + 0.5, bcolors.tile(x, y, true));
                    } else if let Some(col) = tile_color(&t.tile) {
                        draw_rectangle(cr.x, cr.y, cr.w + 0.5, cr.h + 0.5, col);
                    }
                }

                if self.ui.hover(cr) {
                    self.ui.hand = true;
                    draw_rectangle_lines(cr.x + 1.0, cr.y + 1.0, cr.w - 2.0, cr.h - 2.0, 1.5, WHITE);
                    let click_or_drag = if self.studio.world_ed.tool == 2 { self.ui.clicked } else { self.ui.down };
                    if click_or_drag {
                        match self.studio.world_ed.tool {
                            0 => {
                                self.studio.project.config.initial_tiles.retain(|t| t.x != x || t.y != y);
                                if self.studio.world_ed.tile != "floor" && self.studio.project.config.initial_tiles.len() < 600 {
                                    self.studio.project.config.initial_tiles.push(StudioTilePlacement { x, y, tile: self.studio.world_ed.tile.clone() });
                                }
                            }
                            1 => {
                                self.studio.project.config.initial_objects.retain(|o| o.x != x || o.y != y);
                                if self.studio.project.config.initial_objects.len() < 160 {
                                    self.studio.project.config.initial_objects.push(StudioObjPlacement { x, y, kind: self.studio.world_ed.obj_kind.clone(), sprite: String::new() });
                                }
                            }
                            2 => {
                                let nid = if self.studio.world_ed.npc_id.trim().is_empty() {
                                    format!("npc_{}", self.studio.project.config.initial_npcs.len() + 1)
                                } else {
                                    self.studio.world_ed.npc_id.trim().to_string()
                                };
                                self.studio.project.config.initial_npcs.retain(|n| n.id != nid && (n.x != x || n.y != y));
                                if self.studio.project.config.initial_npcs.len() < 24 {
                                    self.studio.project.config.initial_npcs.push(StudioNpcDef {
                                        id: nid,
                                        name: self.studio.world_ed.npc_name.clone(),
                                        x, y,
                                        sprite: self.studio.world_ed.npc_sprite.clone(),
                                        color: self.studio.world_ed.npc_color.clone(),
                                        behavior: self.studio.world_ed.npc_behavior.clone(),
                                        solid: self.studio.world_ed.npc_solid,
                                        hp: self.studio.world_ed.npc_hp,
                                        dialogue: self.studio.world_ed.npc_dialogue.clone(),
                                    });
                                }
                            }
                            _ => {
                                self.studio.project.config.initial_tiles.retain(|t| t.x != x || t.y != y);
                                self.studio.project.config.initial_objects.retain(|o| o.x != x || o.y != y);
                                self.studio.project.config.initial_npcs.retain(|n| n.x != x || n.y != y);
                            }
                        }
                    }
                }
            }
        }

        // Draw placed objects & NPCs on the map painter
        for o in &self.studio.project.config.initial_objects {
            let px = ox + o.x as f32 * cell;
            let py = oy + o.y as f32 * cell;
            let p = vec2(px + cell * 0.5, py + cell * 0.5);
            match o.kind.as_str() {
                "wall" => {
                    let base = rgb(98, 78, 64);
                    rounded(Rect::new(px + cell * 0.04, py + cell * 0.02, cell * 0.92, cell * 0.88), cell * 0.16, base);
                }
                "apple" => crate::render::draw_fruit("apple", p, cell * 0.38),
                "golden" => draw_circle(p.x, p.y, cell * 0.34, C_GOLD),
                "bomb" => draw_circle(p.x, p.y, cell * 0.3, rgb(40, 40, 46)),
                "portal" => draw_circle_lines(p.x, p.y, cell * 0.34, 2.0, C_PURPLE),
                "boost" => crate::render::shield_icon(p, cell * 0.36, rgb(47, 128, 237)),
                _ => draw_circle(p.x, p.y, cell * 0.32, rgb(168, 85, 247)),
            }
        }
        for n in &self.studio.project.config.initial_npcs {
            let px = ox + n.x as f32 * cell;
            let py = oy + n.y as f32 * cell;
            let drawn = self.studio.project.assets.sprites.iter().find(|s| s.id == n.sprite).and_then(|s| sprite_texture(&s.png)).map(|tex| {
                draw_texture_ex(&tex, px + 1.0, py + 1.0, WHITE, DrawTextureParams { dest_size: Some(vec2(cell - 2.0, cell - 2.0)), ..Default::default() });
            }).is_some();
            if !drawn {
                draw_circle(px + cell / 2.0, py + cell / 2.0, cell * 0.38, rgbt(hex(&n.color)));
            }
            if cell >= 16.0 {
                self.ui.text(&n.name, px + cell / 2.0, py - 5.0 * u, 10.0, C_GOLD, Align::Center, true);
            }
        }
        // Draw player spawn marker
        let spx = ox + (gw / 2) as f32 * cell;
        let spy = oy + (gh / 2) as f32 * cell;
        draw_rectangle_lines(spx + 2.0, spy + 2.0, cell - 4.0, cell - 4.0, 2.0, ACCENT);
    }

    // ---- Tab 2: Starter Templates

    fn studio_templates_tab(&mut self, area: Rect) {
        let u = self.ui.u;
        let templates = self.online.studio_templates.as_ref().and_then(|v| v["templates"].as_array()).cloned();
        let Some(templates) = templates else {
            self.empty_state(area, "blocks", "Loading Starter Templates...", "Fetching built-in Scratch templates from the server.", None);
            return;
        };

        let cols = if area.w > 960.0 * u { 3 } else if area.w > 560.0 * u { 2 } else { 1 };
        let gap = 14.0 * u;
        let cw = (area.w - 10.0 * u - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 184.0 * u;
        let rows = templates.len().div_ceil(cols);
        let total_h = rows as f32 * (ch + gap) + 16.0 * u;

        let off = self.ui.begin_scroll("studio_templates", area, total_h);
        for (i, t) in templates.iter().enumerate() {
            let (cx, cy) = (i % cols, i / cols);
            let r = Rect::new(area.x + cx as f32 * (cw + gap), area.y - off + cy as f32 * (ch + gap), cw, ch);
            self.ui.card(r);
            let title = t["title"].as_str().unwrap_or("Template");
            let desc = t["description"].as_str().unwrap_or("");
            let snake_col = rgbt(hex(t["config"]["snake_color"].as_str().unwrap_or("#22c55e")));
            rounded(Rect::new(r.x, r.y + 12.0 * u, 5.0 * u, r.h - 24.0 * u), 2.5 * u, snake_col);

            let tx = r.x + 18.0 * u;
            let tw = r.w - 30.0 * u;
            let tfit = self.ui.fit(title, 18.0, true, tw);
            self.ui.text(&tfit, tx, r.y + 26.0 * u, 18.0, INK, Align::Left, true);
            self.ui.wrapped(desc, tx, r.y + 48.0 * u, tw, 12.5, MUTED, false);

            let by = r.y + r.h - 46.0 * u;
            let bw = (tw - 10.0 * u) / 2.0;
            if self.ui.button_icon("Play", "play", Rect::new(tx, by, bw, 34.0 * u), Style::Primary) {
                let seed = (self.now_ms() as u64) ^ (i as u64 + 17);
                self.studio.start_playing(t, None, seed);
            }
            if self.ui.button("Open in IDE", Rect::new(tx + bw + 10.0 * u, by, bw, 34.0 * u), Style::Secondary) {
                self.studio.load_for_edit(t, false);
                self.set_tab(Screen::Studio, 1);
            }
        }
        self.ui.end_scroll();
    }

    // ---- Tab 3: My Games

    fn studio_mine_tab(&mut self, area: Rect) {
        if !self.online.logged_in() {
            if self.empty_state(area, "blocks", "Your Studio Projects", "Log in to create, save, publish, and remix your own Scratch games.", Some("Log in")) {
                self.go(Screen::Profile);
            }
            return;
        }
        let games = self.online.studio_mine.as_ref().and_then(|v| v["games"].as_array()).cloned();
        let Some(games) = games else {
            self.empty_state(area, "blocks", "Loading your games...", "Fetching your saved drafts and published games.", None);
            return;
        };
        if games.is_empty() {
            if self.empty_state(area, "blocks", "No saved games yet", "Open the Scratch IDE or pick a Template to build your first game!", Some("Open Scratch IDE")) {
                self.set_tab(Screen::Studio, 1);
            }
            return;
        }
        self.draw_game_grid("studio_mine", area, &games, true);
    }

    // ---- Full-Stage Player

    fn studio_player_screen(&mut self) {
        let u = self.ui.u;
        let top = 16.0 * u;
        let hh = 52.0 * u;

        let title = self.studio.playing.as_ref().map(|p| p.project.title.clone()).unwrap_or_else(|| "Studio Game".into());
        let game_id = self.studio.playing.as_ref().and_then(|p| p.game_id);

        if self.ui.button_icon("", "back", Rect::new(20.0 * u, top, hh, hh), Style::Secondary) || self.ui.hotkey(KeyCode::Escape) {
            self.studio.playing = None;
            return;
        }
        let tx = 20.0 * u + hh + 16.0 * u;
        draw_icon("blocks", tx + 14.0 * u, top + hh / 2.0, 28.0 * u, ACCENT);
        self.ui.text(&title, tx + 36.0 * u, top + hh / 2.0, 28.0, INK, Align::Left, true);

        let mut play_post: Option<(i64, Value)> = None;
        if let Some(pl) = self.studio.playing.as_mut() {
            feed_engine_keys(&mut pl.engine, &self.ui);
            pl.engine.update(self.ui.dt as f64);
            let sounds = pl.engine.take_sounds();
            for s in sounds {
                play_studio_sound(&self.sfx, &pl.engine, &s);
            }
            if pl.engine.over && !pl.reported {
                pl.reported = true;
                if let Some(gid) = pl.game_id {
                    play_post = Some((gid, json!({
                        "score": pl.engine.score,
                        "won": pl.engine.won,
                        "duration_ms": pl.engine.elapsed_ms.round() as i64,
                    })));
                }
            }
        }
        if let Some((gid, body)) = play_post {
            self.online.post(&format!("/api/studio/games/{gid}/play"), body, Req::StudioPlay(gid));
        }

        let max_w = 1180.0 * u;
        let cw = (self.ui.w - 40.0 * u).min(max_w);
        let area = Rect::new((self.ui.w - cw) / 2.0, top + hh + 16.0 * u, cw, self.ui.h - (top + hh + 16.0 * u) - 20.0 * u);
        let wide = area.w > 860.0 * u;
        let side_w = if wide { 310.0 * u } else { 0.0 };
        let gap = 16.0 * u;
        let board_area = Rect::new(area.x, area.y, if wide { area.w - side_w - gap } else { area.w }, area.h);

        let hud_r = Rect::new(board_area.x, board_area.y, board_area.w, 44.0 * u);
        self.ui.card(hud_r);
        let (score, mode, shield, elapsed_s, over, won, end_msg, banner, banner_on, items_line) = {
            let pl = self.studio.playing.as_ref().unwrap();
            let mut bag: Vec<String> = pl.engine.items.iter().map(|(k, v)| format!("{k}x{v}")).collect();
            bag.sort();
            (
                pl.engine.score,
                pl.engine.move_mode.clone(),
                pl.engine.shield,
                pl.engine.elapsed_ms / 1000.0,
                pl.engine.over,
                pl.engine.won,
                pl.engine.end_message.clone(),
                pl.engine.banner.clone(),
                pl.engine.dialogue.is_none() && !pl.engine.banner.is_empty() && pl.engine.elapsed_ms < pl.engine.banner_until,
                bag.join(", "),
            )
        };
        let hud_txt = if items_line.is_empty() {
            format!("Score: {score}  ·  Mode: {mode}  ·  Shield: {shield}  ·  Time: {elapsed_s:.1}s")
        } else {
            format!("Score: {score}  ·  Shield: {shield}  ·  Bag: {items_line}  ·  {elapsed_s:.1}s")
        };
        let hfit = self.ui.fit(&hud_txt, 14.0, true, hud_r.w - 224.0 * u);
        self.ui.text(&hfit, hud_r.x + 14.0 * u, hud_r.y + hud_r.h / 2.0, 14.0, ACCENT, Align::Left, true);

        let cur_force = self.studio.playing.as_ref().is_some_and(|p| p.force_my_skin);
        if self.ui.chip("My Skin", cur_force, Rect::new(hud_r.x + hud_r.w - 196.0 * u, hud_r.y + 7.0 * u, 86.0 * u, 30.0 * u), ACCENT) {
            if let Some(pl) = self.studio.playing.as_mut() {
                pl.force_my_skin = !pl.force_my_skin;
            }
        }
        if self.ui.button("Restart", Rect::new(hud_r.x + hud_r.w - 104.0 * u, hud_r.y + 6.0 * u, 92.0 * u, 32.0 * u), Style::Secondary) {
            if let Some(pl) = self.studio.playing.as_mut() {
                pl.engine.reset(&pl.project, true);
                pl.reported = false;
            }
        }

        let canvas_r = Rect::new(board_area.x, board_area.y + 54.0 * u, board_area.w, board_area.h - 82.0 * u);
        let pack_colors = self.board_colors();
        let my_skin = self.my_skin();
        let now_ms = self.now_ms();
        let picked = self
            .studio
            .playing
            .as_ref()
            .and_then(|pl| draw_studio_board(&pl.engine, canvas_r, &mut self.ui, pack_colors, &my_skin, now_ms, pl.force_my_skin));
        if let (Some(ch), Some(pl)) = (picked, self.studio.playing.as_mut()) {
            if ch == usize::MAX { pl.engine.advance_dialogue(); } else { pl.engine.choose_dialogue(ch); }
        }

        if over {
            let ov = Rect::new(canvas_r.x + canvas_r.w / 2.0 - 180.0 * u, canvas_r.y + canvas_r.h / 2.0 - 70.0 * u, 360.0 * u, 140.0 * u);
            rounded(ov, 16.0 * u, alpha(rgb(10, 16, 26), 0.94));
            let col = if won { ACCENT } else { C_RED };
            rounded_outline(ov, 16.0 * u, 2.0, col);
            let mfit = self.ui.fit(&end_msg, 22.0, true, ov.w - 24.0 * u);
            self.ui.text(&mfit, ov.x + ov.w / 2.0, ov.y + 34.0 * u, 22.0, col, Align::Center, true);
            self.ui.text(&format!("Final Score: {score}  ·  No snake points earned"), ov.x + ov.w / 2.0, ov.y + 66.0 * u, 13.5, MUTED, Align::Center, false);
            if self.ui.button("Play Again", Rect::new(ov.x + ov.w / 2.0 - 80.0 * u, ov.y + 88.0 * u, 160.0 * u, 38.0 * u), Style::Primary) {
                if let Some(pl) = self.studio.playing.as_mut() {
                    pl.engine.reset(&pl.project, true);
                    pl.reported = false;
                }
            }
        } else if banner_on {
            let bn = Rect::new(canvas_r.x + 24.0 * u, canvas_r.y + 14.0 * u, canvas_r.w - 48.0 * u, 34.0 * u);
            rounded(bn, 10.0 * u, alpha(rgb(12, 20, 32), 0.9));
            let bf = self.ui.fit(&banner, 14.0, true, bn.w - 20.0 * u);
            self.ui.text(&bf, bn.x + bn.w / 2.0, bn.y + bn.h / 2.0, 14.0, C_GOLD, Align::Center, true);
        }

        self.ui.text("Arrows/WASD move · E/Enter talk to NPCs · Space/Shift/1-3 actions · Esc exit",
                     board_area.x + board_area.w / 2.0, board_area.y + board_area.h - 10.0 * u, 12.0, FAINT, Align::Center, false);

        if wide {
            let sr = Rect::new(board_area.x + board_area.w + gap, area.y, side_w, area.h);
            self.ui.card(sr);
            let sx = sr.x + 16.0 * u;
            let sw = sr.w - 32.0 * u;
            let live_meta = if game_id.is_some() && self.online.studio_current.as_ref().and_then(|g| g["id"].as_i64()) == game_id {
                self.online.studio_current.clone().unwrap()
            } else {
                self.studio.playing.as_ref().unwrap().meta.clone()
            };
            let author = live_meta["author"].as_str().unwrap_or("Starter Template");
            let desc = live_meta["description"].as_str().unwrap_or("");
            let plays = live_meta["plays"].as_i64().unwrap_or(0);
            let likes = live_meta["likes"].as_i64().unwrap_or(0);
            let liked = live_meta["liked"] == true;

            self.ui.text(&format!("by {author}"), sx, sr.y + 22.0 * u, 14.0, C_BLUE, Align::Left, true);
            let dh = self.ui.wrapped(if desc.is_empty() { "Community Scratch game." } else { desc }, sx, sr.y + 38.0 * u, sw, 12.5, MUTED, false);
            let mut sy = sr.y + 48.0 * u + dh.min(84.0 * u);

            if let Some(gid) = game_id {
                self.ui.text(&format!("{plays} plays  ·  {likes} likes"), sx, sy + 10.0 * u, 13.0, INK, Align::Left, true);
                sy += 28.0 * u;
                let bw = (sw - 8.0 * u) / 2.0;
                if self.ui.button(if liked { "Liked" } else { "Like" }, Rect::new(sx, sy, bw, 34.0 * u),
                                  if liked { Style::Tinted(rgb(236, 72, 153)) } else { Style::Secondary }) {
                    if self.online.logged_in() { self.online.post(&format!("/api/studio/games/{gid}/like"), json!({}), Req::StudioLike(gid)); }
                    else { self.ui.toast("Log in to like games.", C_GOLD); }
                }
                if self.ui.button("Remix", Rect::new(sx + bw + 8.0 * u, sy, bw, 34.0 * u), Style::Gold) {
                    if self.online.logged_in() { self.online.post(&format!("/api/studio/games/{gid}/remix"), json!({}), Req::StudioRemix(gid)); }
                    else { self.ui.toast("Log in to remix games.", C_GOLD); }
                }
                sy += 44.0 * u;
            } else {
                if self.ui.button("Open in Scratch IDE", Rect::new(sx, sy, sw, 36.0 * u), Style::Gold) {
                    let meta = live_meta.clone();
                    self.studio.load_for_edit(&meta, false);
                    self.set_tab(Screen::Studio, 1);
                    return;
                }
                sy += 46.0 * u;
            }

            self.ui.text("Top Scores", sx, sy + 14.0 * u, 15.5, INK, Align::Left, true);
            sy += 30.0 * u;
            let lb = live_meta["leaderboard"].as_array().cloned().unwrap_or_default();
            if lb.is_empty() {
                self.ui.text("No scores recorded yet.", sx, sy + 14.0 * u, 12.5, FAINT, Align::Left, false);
            } else {
                for (i, row) in lb.iter().take(10).enumerate() {
                    if sy + 30.0 * u > sr.y + sr.h - 10.0 * u { break; }
                    let rr = Rect::new(sx, sy, sw, 28.0 * u);
                    rounded(rr, 7.0 * u, alpha(CARD_HI, 0.7));
                    let p = row["player"].as_str().unwrap_or("?");
                    let sc = row["score"].as_i64().unwrap_or(0);
                    let wtag = if row["won"] == true { " *" } else { "" };
                    let pfit = self.ui.fit(&format!("#{} {p}{wtag}", i + 1), 12.5, true, sw - 70.0 * u);
                    self.ui.text(&pfit, rr.x + 10.0 * u, rr.y + rr.h / 2.0, 12.5, INK, Align::Left, true);
                    self.ui.text(&format!("{sc}"), rr.x + rr.w - 10.0 * u, rr.y + rr.h / 2.0, 13.0, ACCENT, Align::Right, true);
                    sy += 32.0 * u;
                }
            }
        }
    }
}
