//! OpenSnake Game Studio: Community Hub, Scratch-style visual block editor, templates, and live player.

use crate::app::{App, Screen};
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

pub struct StudioPlaying {
    pub game_id: Option<i64>,
    pub meta: Value,
    pub project: StudioProject,
    pub engine: StudioEngine,
    pub reported: bool,
}

pub struct StudioState {
    pub project: StudioProject,
    pub selected_script: usize,
    pub insert_target: InsertTarget,
    /// Optional block currently open in the Inspector bar: (script_idx, block_idx, nested: Option<(is_else, child_idx)>).
    pub inspecting: Option<(usize, usize, Option<(bool, usize)>)>,
    pub palette_cat: usize,
    pub show_settings: bool,
    pub preview: StudioEngine,
    pub hub_sort: usize,
    pub hub_tag: String,
    pub playing: Option<StudioPlaying>,
}

impl Default for StudioState {
    fn default() -> Self {
        let project = StudioProject::starter();
        let preview = StudioEngine::new(&project, 1337);
        Self {
            project,
            selected_script: 0,
            insert_target: InsertTarget::Main,
            inspecting: None,
            palette_cat: 0,
            show_settings: false,
            preview,
            hub_sort: 0,
            hub_tag: String::new(),
            playing: None,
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
        });
    }
}

fn cycle<'a>(cur: &str, list: &'a [&'a str]) -> &'a str {
    let idx = list.iter().position(|&s| s == cur).unwrap_or(0);
    list[(idx + 1) % list.len()]
}

fn map_studio_sfx(name: &str) -> &'static str {
    match name {
        "eat" => "eat",
        "powerup" => "unlock",
        "boom" | "lose" => "die",
        "win" => "win",
        "portal" => "portal",
        _ => "tick",
    }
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
        (KeyCode::LeftShift, "shift"),
        (KeyCode::RightShift, "shift"),
    ];
    for (kc, name) in pairs {
        if ui.key(kc) {
            eng.handle_key(name);
        }
    }
}

impl App {
    pub fn studio_screen(&mut self) {
        // Full-stage player overlay when playing a game from Hub / Templates / My Games
        if self.studio.playing.is_some() {
            self.studio_player_screen();
            return;
        }

        let area = self.page("Game Studio", "blocks");
        let u = self.ui.u;
        let tab = self.tab(Screen::Studio);

        let tab_r = Rect::new(area.x, area.y, area.w.min(680.0 * u), 44.0 * u);
        if let Some(t) = self.ui.tabs(&["Community Hub", "Scratch Editor", "Templates", "My Games"], tab, tab_r) {
            self.set_tab(Screen::Studio, t);
            if t == 2 && self.online.studio_templates.is_none() {
                self.online.get("/api/studio/templates", Req::StudioTemplates);
            }
            if t == 3 && self.online.logged_in() {
                self.online.get("/api/studio/games?mine=1", Req::StudioMine);
            }
        }

        // Right-side quick status note
        let blocks = self.studio.project.block_count();
        let note = format!("Blocks: {blocks}/{MAX_BLOCKS}  ·  Community games never pay snake points");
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

        // Tag filter row
        let ty = area.y + 46.0 * u;
        let mut tx = area.x;
        let all_r = Rect::new(tx, ty, 58.0 * u, 28.0 * u);
        if self.ui.chip("All", self.studio.hub_tag.is_empty(), all_r, ACCENT) {
            self.studio.hub_tag.clear();
            self.online.studio_query.clear();
        }
        tx += 64.0 * u;
        for &tag in VALID_TAGS {
            let tw = (self.ui.measure(tag, 12.0, true) + 24.0 * u).max(66.0 * u);
            if tx + tw > area.x + area.w {
                break;
            }
            let r = Rect::new(tx, ty, tw, 28.0 * u);
            if self.ui.chip(tag, self.studio.hub_tag == tag, r, C_PURPLE) {
                self.studio.hub_tag = if self.studio.hub_tag == tag { String::new() } else { tag.into() };
                self.online.studio_query.clear();
            }
            tx += tw + 6.0 * u;
        }

        // Fetch whenever query params change
        let sort_key = sorts[self.studio.hub_sort].1;
        let path = format!(
            "/api/studio/games?q={}&sort={sort_key}&tag={}",
            urlencode(q.trim()),
            urlencode(&self.studio.hub_tag)
        );
        if entered || self.online.studio_query != path {
            self.online.studio_query = path.clone();
            self.online.get(&path, Req::StudioGames);
        }

        let list_r = Rect::new(area.x, ty + 38.0 * u, area.w, area.h - (ty - area.y) - 38.0 * u);
        let games = self.online.studio_games.as_ref().and_then(|v| v["games"].as_array()).cloned();

        let Some(games) = games else {
            self.empty_state(list_r, "blocks", "Loading Community Hub...", "Fetching Scratch snake games from the server.", None);
            return;
        };
        if games.is_empty() {
            if self.empty_state(
                list_r,
                "blocks",
                "No community games yet",
                "Be the first to build and publish a Scratch snake game in the Editor!",
                Some("Open Scratch Editor"),
            ) {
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

            // Accent bar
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

            // Tags + stats line
            let tags: Vec<&str> = g["tags"].as_array().map(|a| a.iter().filter_map(|t| t.as_str()).collect()).unwrap_or_default();
            let stat = format!(
                "{} plays  ·  {} likes{}",
                plays,
                likes,
                if tags.is_empty() { String::new() } else { format!("  ·  #{}", tags.join(" #")) }
            );
            let sfit = self.ui.fit(&stat, 12.0, true, tw);
            self.ui.text(&sfit, tx, r.y + 102.0 * u, 12.0, C_BLUE, Align::Left, true);

            // Action buttons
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
                let l_lbl = if liked { format!("Liked ({likes})") } else { format!("Like ({likes})") };
                if self.ui.button(&l_lbl, Rect::new(tx + pw + 6.0 * u, by, lw, bh), l_style) {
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

    // ---- Tab 1: Scratch-style Visual Block Editor

    fn studio_editor_tab(&mut self, area: Rect) {
        let u = self.ui.u;

        // Tick live preview engine & map SFX
        feed_engine_keys(&mut self.studio.preview, &self.ui);
        self.studio.preview.update(self.ui.dt as f64);
        for s in self.studio.preview.take_sounds() {
            self.sfx.play(map_studio_sfx(&s));
        }

        // Top toolbar: Title, Settings toggle, Published toggle, New, Save/Publish
        let bar_h = 42.0 * u;
        let title_w = (260.0 * u).min(area.w * 0.28);
        let mut title = self.studio.project.title.clone();
        self.ui.text_input("studio_title", &mut title, Rect::new(area.x, area.y, title_w, bar_h), "Game title...", false, 60);
        self.studio.project.title = title;

        let mut bx = area.x + title_w + 10.0 * u;
        let set_r = Rect::new(bx, area.y + 3.0 * u, 118.0 * u, 36.0 * u);
        if self.ui.chip("Board & Meta", self.studio.show_settings, set_r, C_BLUE) {
            self.studio.show_settings = !self.studio.show_settings;
        }
        bx += 124.0 * u;

        let pub_r = Rect::new(bx, area.y + 3.0 * u, 108.0 * u, 36.0 * u);
        let pub_lbl = if self.studio.project.published { "Published" } else { "Draft" };
        if self.ui.chip(pub_lbl, self.studio.project.published, pub_r, ACCENT) {
            self.studio.project.published = !self.studio.project.published;
        }
        bx += 114.0 * u;

        if self.ui.button("New Blank", Rect::new(bx, area.y + 3.0 * u, 96.0 * u, 36.0 * u), Style::Ghost) {
            self.studio.project = StudioProject::blank();
            self.studio.selected_script = 0;
            self.studio.insert_target = InsertTarget::Main;
            self.studio.preview.reset(&self.studio.project, false);
        }

        // Right-aligned Save / Publish button
        let save_w = 152.0 * u;
        let save_r = Rect::new(area.x + area.w - save_w, area.y + 2.0 * u, save_w, 38.0 * u);
        let saving = self.online.is_busy(&Req::StudioSave);
        let save_lbl = if saving {
            "Saving..."
        } else if self.studio.project.id.is_some() {
            "Update Game"
        } else if self.studio.project.published {
            "Publish Game"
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

        let mut top_y = area.y + bar_h + 10.0 * u;

        // Optional collapsible Board & Metadata Settings Card
        if self.studio.show_settings {
            let sh = 176.0 * u;
            let sr = Rect::new(area.x, top_y, area.w, sh);
            self.ui.card(sr);
            self.draw_editor_settings(sr);
            top_y += sh + 10.0 * u;
        }

        let work_h = (area.y + area.h - top_y).max(200.0 * u);
        let gap = 12.0 * u;

        // 3-column Scratch IDE: Palette (left) | Script Workspace (center) | Live Stage (right)
        let pal_w = (232.0 * u).min(area.w * 0.24);
        let stage_w = (360.0 * u).min(area.w * 0.34);
        let ws_w = (area.w - pal_w - stage_w - gap * 2.0).max(220.0 * u);

        let pal_r = Rect::new(area.x, top_y, pal_w, work_h);
        let ws_r = Rect::new(pal_r.x + pal_r.w + gap, top_y, ws_w, work_h);
        let stage_r = Rect::new(ws_r.x + ws_r.w + gap, top_y, stage_w, work_h);

        self.draw_block_palette(pal_r);
        self.draw_script_workspace(ws_r);
        self.draw_editor_stage(stage_r);
    }

    fn draw_editor_settings(&mut self, r: Rect) {
        let u = self.ui.u;
        let pad = 16.0 * u;
        let mut desc = self.studio.project.description.clone();
        self.ui.text("Description", r.x + pad, r.y + 20.0 * u, 12.5, MUTED, Align::Left, true);
        self.ui.text_input("studio_desc", &mut desc, Rect::new(r.x + pad + 88.0 * u, r.y + 6.0 * u, r.w - pad * 2.0 - 88.0 * u, 30.0 * u),
                           "Describe how to play your Scratch snake game...", false, 300);
        self.studio.project.description = desc;

        // Row 2: Width, Height, Tick ms, Start len, Start apples, Goal score
        let y2 = r.y + 48.0 * u;
        let mut x = r.x + pad;
        let cfg = &mut self.studio.project.config;
        let step_w = 104.0 * u;
        let step_h = 30.0 * u;

        let fields: [(&str, &str, i32, i32, i32); 6] = [
            ("W", "st_w", cfg.width, 8, 32),
            ("H", "st_h", cfg.height, 8, 24),
            ("Tick ms", "st_ms", cfg.tick_ms, 50, 350),
            ("Len", "st_len", cfg.start_length, 2, 12),
            ("Apples", "st_app", cfg.start_apples, 0, 15),
            ("Goal", "st_goal", cfg.goal_score, 0, 10000),
        ];
        let mut vals = [cfg.width, cfg.height, cfg.tick_ms, cfg.start_length, cfg.start_apples, cfg.goal_score];
        for (i, (lbl, key, val, lo, hi)) in fields.iter().enumerate() {
            let lw = self.ui.measure(lbl, 12.0, true) + 8.0 * u;
            if x + lw + step_w > r.x + r.w - pad {
                break;
            }
            self.ui.text(lbl, x, y2 + step_h / 2.0, 12.0, MUTED, Align::Left, true);
            vals[i] = self.ui.stepper(key, *val, *lo, *hi, Rect::new(x + lw, y2, step_w, step_h));
            x += lw + step_w + 14.0 * u;
        }
        self.studio.project.config.width = vals[0];
        self.studio.project.config.height = vals[1];
        self.studio.project.config.tick_ms = vals[2];
        self.studio.project.config.start_length = vals[3];
        self.studio.project.config.start_apples = vals[4];
        self.studio.project.config.goal_score = vals[5];

        // Row 3: Wrap, Theme, Snake Color
        let y3 = r.y + 92.0 * u;
        let mut x3 = r.x + pad;
        if self.ui.chip(if self.studio.project.config.wrap { "Wrap: ON" } else { "Wrap: OFF" }, self.studio.project.config.wrap,
                        Rect::new(x3, y3, 98.0 * u, 30.0 * u), ACCENT) {
            self.studio.project.config.wrap = !self.studio.project.config.wrap;
        }
        x3 += 108.0 * u;

        let th_lbl = format!("Theme: {}", self.studio.project.config.theme);
        if self.ui.button(&th_lbl, Rect::new(x3, y3, 128.0 * u, 30.0 * u), Style::Secondary) {
            let next = cycle(&self.studio.project.config.theme, VALID_THEMES);
            self.studio.project.config.theme = next.into();
        }
        x3 += 138.0 * u;

        let col = rgbt(hex(&self.studio.project.config.snake_color));
        if self.ui.button("Snake Color", Rect::new(x3, y3, 124.0 * u, 30.0 * u), Style::Tinted(col)) {
            let next = cycle(&self.studio.project.config.snake_color, COLOR_SWATCHES);
            self.studio.project.config.snake_color = next.into();
        }

        // Row 4: Tags (max 4)
        let y4 = r.y + 134.0 * u;
        self.ui.text("Tags (max 4):", r.x + pad, y4 + 14.0 * u, 12.0, MUTED, Align::Left, true);
        let mut tx = r.x + pad + 92.0 * u;
        for &tag in VALID_TAGS {
            let tw = (self.ui.measure(tag, 11.5, true) + 22.0 * u).max(60.0 * u);
            if tx + tw > r.x + r.w - pad {
                break;
            }
            let active = self.studio.project.tags.iter().any(|t| t == tag);
            if self.ui.chip(tag, active, Rect::new(tx, y4, tw, 28.0 * u), C_PURPLE) {
                if active {
                    self.studio.project.tags.retain(|t| t != tag);
                } else if self.studio.project.tags.len() < 4 {
                    self.studio.project.tags.push(tag.into());
                }
            }
            tx += tw + 6.0 * u;
        }
    }

    fn draw_block_palette(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        self.ui.text("Block Palette", r.x + 14.0 * u, r.y + 20.0 * u, 15.5, INK, Align::Left, true);

        let cats = [
            ("Events", rgb(217, 145, 10)),
            ("Snake", rgb(59, 130, 246)),
            ("World", rgb(22, 163, 74)),
            ("Control", rgb(234, 88, 12)),
            ("Data", rgb(147, 51, 234)),
        ];
        // Category chips (2 rows)
        let cw = (r.w - 28.0 * u - 10.0 * u) / 3.0;
        for (i, (lbl, col)) in cats.iter().enumerate() {
            let row = i / 3;
            let col_i = i % 3;
            let cr = Rect::new(r.x + 14.0 * u + col_i as f32 * (cw + 5.0 * u), r.y + 36.0 * u + row as f32 * 30.0 * u, cw, 26.0 * u);
            if self.ui.chip(lbl, self.studio.palette_cat == i, cr, *col) {
                self.studio.palette_cat = i;
            }
        }

        let entries: &[(&str, &str)] = match self.studio.palette_cat {
            0 => &[
                ("on_start", "When game starts"),
                ("on_tick", "Every game tick"),
                ("on_eat", "When snake eats ..."),
                ("on_hit", "When snake hits ..."),
                ("on_key", "When key pressed ..."),
                ("on_timer", "Every N seconds"),
                ("on_score", "When score reaches N"),
            ],
            1 => &[
                ("set_speed", "Set speed (ms)"),
                ("change_speed", "Change speed (+/-)"),
                ("grow", "Grow snake"),
                ("shrink", "Shrink snake"),
                ("set_snake_color", "Set snake color"),
                ("teleport_random", "Teleport random"),
                ("teleport_xy", "Teleport (x, y)"),
                ("turn", "Turn direction"),
                ("give_shield", "Give shield"),
                ("reverse_snake", "Reverse snake"),
                ("set_wrap", "Set edge wrap"),
            ],
            2 => &[
                ("spawn_random", "Spawn object random"),
                ("spawn_xy", "Spawn object (x, y)"),
                ("clear_objects", "Clear objects"),
                ("spawn_bot", "Spawn bot snake"),
                ("set_theme", "Set arena theme"),
                ("flash_screen", "Flash screen"),
                ("play_sound", "Play sound FX"),
            ],
            3 => &[
                ("repeat", "Repeat N times { }"),
                ("if", "If (cond) { }"),
                ("if_else", "If (cond) { } else { }"),
                ("wait_ticks", "Wait N ticks"),
                ("win_game", "Win game"),
                ("lose_game", "Lose game"),
            ],
            _ => &[
                ("change_score", "Change score (+/-)"),
                ("set_score", "Set score"),
                ("set_var", "Set variable"),
                ("change_var", "Change variable"),
                ("show_banner", "Show banner text"),
            ],
        };

        let list_r = Rect::new(r.x + 10.0 * u, r.y + 102.0 * u, r.w - 20.0 * u, r.h - 112.0 * u);
        let item_h = 34.0 * u;
        let total_h = entries.len() as f32 * (item_h + 6.0 * u) + 8.0 * u;
        let off = self.ui.begin_scroll("studio_palette", list_r, total_h);

        let is_events = self.studio.palette_cat == 0;
        for (i, (op, label)) in entries.iter().enumerate() {
            let br = Rect::new(list_r.x + 2.0 * u, list_r.y - off + i as f32 * (item_h + 6.0 * u), list_r.w - 10.0 * u, item_h);
            let col = block_category_color(op);
            if self.ui.button(label, br, Style::Tinted(col)) {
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
                        self.studio.selected_script = self.studio.project.scripts.len() - 1;
                        self.studio.insert_target = InsertTarget::Main;
                    } else {
                        self.ui.toast("Max 30 scripts reached.", C_RED);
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
            self.ui.toast("Max 250 blocks reached.", C_RED);
            return;
        }
        if self.studio.project.scripts.is_empty() {
            self.studio.project.scripts.push(StudioScript {
                id: "s1".into(),
                x: 24,
                y: 24,
                hat: default_hat("on_start"),
                blocks: Vec::new(),
            });
            self.studio.selected_script = 0;
            self.studio.insert_target = InsertTarget::Main;
        }
        let si = self.studio.selected_script.min(self.studio.project.scripts.len() - 1);
        let sc = &mut self.studio.project.scripts[si];
        match self.studio.insert_target {
            InsertTarget::Main => sc.blocks.push(blk),
            InsertTarget::Body(bi) if bi < sc.blocks.len() && sc.blocks[bi].is_container() => {
                sc.blocks[bi].body.push(blk);
            }
            InsertTarget::Else(bi) if bi < sc.blocks.len() && sc.blocks[bi].op == "if_else" => {
                sc.blocks[bi].else_body.push(blk);
            }
            _ => {
                self.studio.insert_target = InsertTarget::Main;
                sc.blocks.push(blk);
            }
        }
    }

    fn draw_script_workspace(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        self.ui.text("Scripts (Click any block to inspect/edit; click palette to add)", r.x + 14.0 * u, r.y + 20.0 * u, 13.0, MUTED, Align::Left, true);

        // Validate inspecting target still exists
        let valid_insp = self.studio.inspecting.is_some_and(|(si, bi, nest)| {
            self.studio.project.scripts.get(si).and_then(|s| s.blocks.get(bi)).is_some_and(|b| match nest {
                None => true,
                Some((false, ci)) => ci < b.body.len(),
                Some((true, ci)) => ci < b.else_body.len(),
            })
        });
        if !valid_insp {
            self.studio.inspecting = None;
        }
        let insp_h = if self.studio.inspecting.is_some() { 94.0 * u } else { 0.0 };
        let inner = Rect::new(r.x + 10.0 * u, r.y + 36.0 * u, r.w - 20.0 * u, (r.h - 46.0 * u - insp_h).max(80.0 * u));

        // Compute total content height
        let mut total_h = 20.0 * u;
        for sc in &self.studio.project.scripts {
            total_h += 48.0 * u; // hat
            for b in &sc.blocks {
                total_h += 40.0 * u;
                if b.is_container() {
                    total_h += (b.body.len().max(1) as f32) * 34.0 * u + 8.0 * u;
                    if b.op == "if_else" {
                        total_h += 24.0 * u + (b.else_body.len().max(1) as f32) * 34.0 * u + 8.0 * u;
                    }
                }
            }
            total_h += 22.0 * u;
        }

        let off = self.ui.begin_scroll("studio_workspace", inner, total_h);
        let mut y = inner.y - off;
        let w = inner.w - 10.0 * u;

        let mut remove_script: Option<usize> = None;

        for si in 0..self.studio.project.scripts.len() {
            let selected = self.studio.selected_script == si;
            let hat_r = Rect::new(inner.x + 2.0 * u, y, w, 40.0 * u);

            // Scratch curved hat header
            let hat_col = block_category_color(&self.studio.project.scripts[si].hat.op);
            rounded(hat_r, 14.0 * u, hat_col);
            if selected && self.studio.insert_target == InsertTarget::Main {
                rounded_outline(hat_r, 14.0 * u, 2.5, WHITE);
            }

            let lbl = hat_label(&self.studio.project.scripts[si].hat);
            let lfit = self.ui.fit(&lbl, 13.5, true, w - 150.0 * u);
            self.ui.text(&lfit, hat_r.x + 12.0 * u, hat_r.y + hat_r.h / 2.0, 13.5, rgb(24, 16, 4), Align::Left, true);

            // Inline hat argument quick-edit buttons
            let mut rx = hat_r.x + hat_r.w - 30.0 * u;
            if self.ui.button("x", Rect::new(rx, hat_r.y + 6.0 * u, 24.0 * u, 28.0 * u), Style::Danger) {
                remove_script = Some(si);
            }
            rx -= 64.0 * u;
            if self.ui.button(if selected { "Active" } else { "Select" }, Rect::new(rx, hat_r.y + 6.0 * u, 58.0 * u, 28.0 * u),
                              if selected { Style::Primary } else { Style::Secondary }) {
                self.studio.selected_script = si;
                self.studio.insert_target = InsertTarget::Main;
            }

            // Edit hat arg button (cycle or +/-)
            self.draw_hat_arg_controls(si, Rect::new(rx - 74.0 * u, hat_r.y + 6.0 * u, 68.0 * u, 28.0 * u));

            y += 44.0 * u;

            // Blocks in this script
            let mut action: Option<(usize, &str)> = None;
            let blen = self.studio.project.scripts[si].blocks.len();
            for bi in 0..blen {
                let is_cont = self.studio.project.scripts[si].blocks[bi].is_container();
                let is_ifelse = self.studio.project.scripts[si].blocks[bi].op == "if_else";
                let br = Rect::new(inner.x + 14.0 * u, y, w - 14.0 * u, 36.0 * u);
                let bcol = block_category_color(&self.studio.project.scripts[si].blocks[bi].op);
                rounded(br, 8.0 * u, bcol);
                let is_insp = self.studio.inspecting == Some((si, bi, None));
                if is_insp {
                    rounded_outline(br, 8.0 * u, 2.0, WHITE);
                }

                let blbl = block_label(&self.studio.project.scripts[si].blocks[bi]);
                let controls_w = if is_cont { 228.0 * u } else { 154.0 * u };
                let lbl_hit = Rect::new(br.x, br.y, (br.w - controls_w).max(60.0 * u), br.h);
                if self.ui.hover(lbl_hit) {
                    self.ui.hand = true;
                }
                if self.ui.pressed(lbl_hit) {
                    self.studio.inspecting = if is_insp { None } else { Some((si, bi, None)) };
                }
                let bfit = self.ui.fit(&blbl, 12.5, true, (br.w - controls_w).max(60.0 * u));
                self.ui.text(&bfit, br.x + 10.0 * u, br.y + br.h / 2.0, 12.5, WHITE, Align::Left, true);

                let mut bx = br.x + br.w - 26.0 * u;
                if self.ui.button("x", Rect::new(bx, br.y + 5.0 * u, 22.0 * u, 26.0 * u), Style::Danger) {
                    action = Some((bi, "del"));
                }
                bx -= 26.0 * u;
                if bi + 1 < blen && self.ui.button("v", Rect::new(bx, br.y + 5.0 * u, 22.0 * u, 26.0 * u), Style::Secondary) {
                    action = Some((bi, "down"));
                }
                bx -= 26.0 * u;
                if bi > 0 && self.ui.button("^", Rect::new(bx, br.y + 5.0 * u, 22.0 * u, 26.0 * u), Style::Secondary) {
                    action = Some((bi, "up"));
                }

                // Inline argument edit button(s)
                let edit_w = 64.0 * u;
                bx -= edit_w + 4.0 * u;
                self.draw_block_arg_button(si, bi, None, Rect::new(bx, br.y + 5.0 * u, edit_w, 26.0 * u));

                // Target "+Body" button for containers
                if is_cont {
                    bx -= 66.0 * u;
                    let targeting = selected && self.studio.insert_target == InsertTarget::Body(bi);
                    if self.ui.button("+Body", Rect::new(bx, br.y + 5.0 * u, 62.0 * u, 26.0 * u),
                                      if targeting { Style::Primary } else { Style::Gold }) {
                        self.studio.selected_script = si;
                        self.studio.insert_target = if targeting { InsertTarget::Main } else { InsertTarget::Body(bi) };
                    }
                }
                y += 40.0 * u;

                // Nested Body blocks
                if is_cont {
                    let body_len = self.studio.project.scripts[si].blocks[bi].body.len();
                    if body_len == 0 {
                        let er = Rect::new(inner.x + 34.0 * u, y, w - 34.0 * u, 28.0 * u);
                        rounded(er, 6.0 * u, alpha(bcol, 0.2));
                        self.ui.text("(empty body - click +Body then a palette block)", er.x + 10.0 * u, er.y + er.h / 2.0, 11.5, MUTED, Align::Left, false);
                        y += 34.0 * u;
                    } else {
                        let mut del_sub: Option<usize> = None;
                        for ci in 0..body_len {
                            let cr = Rect::new(inner.x + 34.0 * u, y, w - 34.0 * u, 30.0 * u);
                            let ccol = block_category_color(&self.studio.project.scripts[si].blocks[bi].body[ci].op);
                            rounded(cr, 7.0 * u, ccol);
                            let is_sub_insp = self.studio.inspecting == Some((si, bi, Some((false, ci))));
                            if is_sub_insp {
                                rounded_outline(cr, 7.0 * u, 2.0, WHITE);
                            }
                            let clbl = block_label(&self.studio.project.scripts[si].blocks[bi].body[ci]);
                            let cw_hit = (cr.w - 102.0 * u).max(50.0 * u);
                            let sub_hit = Rect::new(cr.x, cr.y, cw_hit, cr.h);
                            if self.ui.hover(sub_hit) {
                                self.ui.hand = true;
                            }
                            if self.ui.pressed(sub_hit) {
                                self.studio.inspecting = if is_sub_insp { None } else { Some((si, bi, Some((false, ci)))) };
                            }
                            let cfit = self.ui.fit(&clbl, 12.0, true, cw_hit);
                            self.ui.text(&cfit, cr.x + 10.0 * u, cr.y + cr.h / 2.0, 12.0, WHITE, Align::Left, true);
                            self.draw_block_arg_button(si, bi, Some((false, ci)), Rect::new(cr.x + cr.w - 92.0 * u, cr.y + 3.0 * u, 60.0 * u, 24.0 * u));
                            if self.ui.button("x", Rect::new(cr.x + cr.w - 26.0 * u, cr.y + 3.0 * u, 22.0 * u, 24.0 * u), Style::Danger) {
                                del_sub = Some(ci);
                            }
                            y += 34.0 * u;
                        }
                        if let Some(ci) = del_sub {
                            self.studio.project.scripts[si].blocks[bi].body.remove(ci);
                        }
                    }
                    y += 8.0 * u;

                    // Else branch for if_else
                    if is_ifelse {
                        let el_hdr = Rect::new(inner.x + 22.0 * u, y, w - 22.0 * u, 22.0 * u);
                        rounded(el_hdr, 6.0 * u, alpha(bcol, 0.55));
                        self.ui.text("else", el_hdr.x + 10.0 * u, el_hdr.y + el_hdr.h / 2.0, 11.5, WHITE, Align::Left, true);
                        let targeting_else = selected && self.studio.insert_target == InsertTarget::Else(bi);
                        if self.ui.button("+Else", Rect::new(el_hdr.x + el_hdr.w - 64.0 * u, el_hdr.y + 1.0 * u, 60.0 * u, 20.0 * u),
                                          if targeting_else { Style::Primary } else { Style::Gold }) {
                            self.studio.selected_script = si;
                            self.studio.insert_target = if targeting_else { InsertTarget::Main } else { InsertTarget::Else(bi) };
                        }
                        y += 24.0 * u;

                        let el_len = self.studio.project.scripts[si].blocks[bi].else_body.len();
                        if el_len == 0 {
                            let er = Rect::new(inner.x + 34.0 * u, y, w - 34.0 * u, 28.0 * u);
                            rounded(er, 6.0 * u, alpha(bcol, 0.2));
                            self.ui.text("(empty else - click +Else then a palette block)", er.x + 10.0 * u, er.y + er.h / 2.0, 11.5, MUTED, Align::Left, false);
                            y += 34.0 * u;
                        } else {
                            let mut del_el: Option<usize> = None;
                            for ci in 0..el_len {
                                let cr = Rect::new(inner.x + 34.0 * u, y, w - 34.0 * u, 30.0 * u);
                                let ccol = block_category_color(&self.studio.project.scripts[si].blocks[bi].else_body[ci].op);
                                rounded(cr, 7.0 * u, ccol);
                                let is_sub_insp = self.studio.inspecting == Some((si, bi, Some((true, ci))));
                                if is_sub_insp {
                                    rounded_outline(cr, 7.0 * u, 2.0, WHITE);
                                }
                                let clbl = block_label(&self.studio.project.scripts[si].blocks[bi].else_body[ci]);
                                let cw_hit = (cr.w - 102.0 * u).max(50.0 * u);
                                let sub_hit = Rect::new(cr.x, cr.y, cw_hit, cr.h);
                                if self.ui.hover(sub_hit) {
                                    self.ui.hand = true;
                                }
                                if self.ui.pressed(sub_hit) {
                                    self.studio.inspecting = if is_sub_insp { None } else { Some((si, bi, Some((true, ci)))) };
                                }
                                let cfit = self.ui.fit(&clbl, 12.0, true, cw_hit);
                                self.ui.text(&cfit, cr.x + 10.0 * u, cr.y + cr.h / 2.0, 12.0, WHITE, Align::Left, true);
                                self.draw_block_arg_button(si, bi, Some((true, ci)), Rect::new(cr.x + cr.w - 92.0 * u, cr.y + 3.0 * u, 60.0 * u, 24.0 * u));
                                if self.ui.button("x", Rect::new(cr.x + cr.w - 26.0 * u, cr.y + 3.0 * u, 22.0 * u, 24.0 * u), Style::Danger) {
                                    del_el = Some(ci);
                                }
                                y += 34.0 * u;
                            }
                            if let Some(ci) = del_el {
                                self.studio.project.scripts[si].blocks[bi].else_body.remove(ci);
                            }
                        }
                        y += 8.0 * u;
                    }
                }
            }

            if let Some((bi, act)) = action {
                match act {
                    "del" => {
                        self.studio.project.scripts[si].blocks.remove(bi);
                        self.studio.insert_target = InsertTarget::Main;
                    }
                    "up" if bi > 0 => self.studio.project.scripts[si].blocks.swap(bi, bi - 1),
                    "down" if bi + 1 < self.studio.project.scripts[si].blocks.len() => self.studio.project.scripts[si].blocks.swap(bi, bi + 1),
                    _ => {}
                }
            }

            y += 18.0 * u;
        }

        if let Some(si) = remove_script {
            self.studio.project.scripts.remove(si);
            self.studio.selected_script = self.studio.selected_script.min(self.studio.project.scripts.len().saturating_sub(1));
            self.studio.insert_target = InsertTarget::Main;
            self.studio.inspecting = None;
        }

        self.ui.end_scroll();

        if let Some(target) = self.studio.inspecting {
            let ir = Rect::new(r.x + 10.0 * u, r.y + r.h - insp_h + 4.0 * u, r.w - 20.0 * u, insp_h - 12.0 * u);
            self.draw_block_inspector(target, ir);
        }
    }

    fn draw_block_inspector(&mut self, (si, bi, nest): (usize, usize, Option<(bool, usize)>), r: Rect) {
        let u = self.ui.u;
        let Some(blk_clone) = self.studio.project.scripts.get(si).and_then(|s| s.blocks.get(bi)).and_then(|b| match nest {
            None => Some(b.clone()),
            Some((false, ci)) => b.body.get(ci).cloned(),
            Some((true, ci)) => b.else_body.get(ci).cloned(),
        }) else {
            self.studio.inspecting = None;
            return;
        };

        rounded(r, 10.0 * u, CARD_HI);
        rounded_outline(r, 10.0 * u, 1.5, block_category_color(&blk_clone.op));
        self.ui.text(&format!("Edit Block: {}", blk_clone.op), r.x + 12.0 * u, r.y + 16.0 * u, 12.5, INK, Align::Left, true);
        if self.ui.button("Done", Rect::new(r.x + r.w - 64.0 * u, r.y + 4.0 * u, 56.0 * u, 24.0 * u), Style::Ghost) {
            self.studio.inspecting = None;
            return;
        }

        let y = r.y + 34.0 * u;
        let x = r.x + 12.0 * u;
        let w = r.w - 24.0 * u;
        let h = 34.0 * u;

        let mut updated = blk_clone.clone();
        match updated.op.as_str() {
            "show_banner" => {
                let mut s = updated.args["text"].as_str().unwrap_or("").to_string();
                self.ui.text_input("insp_text", &mut s, Rect::new(x, y, w, h), "Banner text...", false, 80);
                updated.args["text"] = json!(s);
            }
            "win_game" | "lose_game" => {
                let mut s = updated.args["message"].as_str().unwrap_or("").to_string();
                self.ui.text_input("insp_msg", &mut s, Rect::new(x, y, w, h), "End screen message...", false, 80);
                updated.args["message"] = json!(s);
            }
            "set_var" | "change_var" => {
                let key = if updated.op == "set_var" { "value" } else { "delta" };
                let mut name = updated.args["name"].as_str().unwrap_or("energy").to_string();
                let nw = (w * 0.52).min(200.0 * u);
                self.ui.text_input("insp_var", &mut name, Rect::new(x, y, nw, h), "Variable name...", false, 24);
                updated.args["name"] = json!(name);
                let cur = updated.args[key].as_f64().unwrap_or(0.0) as i32;
                let nv = self.ui.stepper("insp_var_v", cur, -10000, 10000, Rect::new(x + nw + 10.0 * u, y, 130.0 * u, h));
                updated.args[key] = json!(nv);
            }
            "teleport_xy" | "spawn_xy" => {
                let cx = updated.args["x"].as_i64().unwrap_or(5) as i32;
                let cy = updated.args["y"].as_i64().unwrap_or(5) as i32;
                let nx = self.ui.stepper("insp_x", cx, 0, 31, Rect::new(x, y, 112.0 * u, h));
                let ny = self.ui.stepper("insp_y", cy, 0, 23, Rect::new(x + 122.0 * u, y, 112.0 * u, h));
                updated.args["x"] = json!(nx);
                updated.args["y"] = json!(ny);
                if updated.op == "spawn_xy" {
                    let cur = updated.args["kind"].as_str().unwrap_or("wall").to_string();
                    if self.ui.button(&cur, Rect::new(x + 244.0 * u, y, (w - 244.0 * u).max(60.0 * u), h), Style::Secondary) {
                        updated.args["kind"] = json!(cycle(&cur, VALID_OBJECTS));
                    }
                }
            }
            "spawn_bot" => {
                let ai = updated.args["ai"].as_str().unwrap_or("easy").to_string();
                if self.ui.button(&format!("AI: {ai}"), Rect::new(x, y, 118.0 * u, h), Style::Secondary) {
                    updated.args["ai"] = json!(cycle(&ai, VALID_AI));
                }
                let col_s = updated.args["color"].as_str().unwrap_or("#f97316").to_string();
                if self.ui.button("Bot Color", Rect::new(x + 128.0 * u, y, 118.0 * u, h), Style::Tinted(rgbt(hex(&col_s)))) {
                    updated.args["color"] = json!(cycle(&col_s, COLOR_SWATCHES));
                }
            }
            "if" | "if_else" => {
                let mut cond = updated.args["cond"].clone();
                let cop = cond["op"].as_str().unwrap_or("chance").to_string();
                let mut cx = x;
                if self.ui.button(&cop, Rect::new(cx, y, 104.0 * u, h), Style::Secondary) {
                    cond = default_cond(cycle(&cop, VALID_CONDS));
                }
                cx += 110.0 * u;
                match cond["op"].as_str().unwrap_or("") {
                    "chance" => {
                        let pct = cond["pct"].as_i64().unwrap_or(30) as i32;
                        let np = self.ui.stepper("insp_pct", pct, 1, 100, Rect::new(cx, y, 120.0 * u, h));
                        cond["pct"] = json!(np);
                        self.ui.text("%", cx + 128.0 * u, y + h / 2.0, 14.0, MUTED, Align::Left, true);
                    }
                    "score_cmp" | "length_cmp" | "time_cmp" => {
                        let cmp = cond["cmp"].as_str().unwrap_or(">=").to_string();
                        if self.ui.button(&cmp, Rect::new(cx, y, 52.0 * u, h), Style::Secondary) {
                            cond["cmp"] = json!(cycle(&cmp, VALID_CMPS));
                        }
                        let v = cond["value"].as_f64().unwrap_or(10.0) as i32;
                        let nv = self.ui.stepper("insp_cv", v, -10000, 10000, Rect::new(cx + 58.0 * u, y, 122.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    "var_cmp" => {
                        let mut vn = cond["name"].as_str().unwrap_or("energy").to_string();
                        self.ui.text_input("insp_cvn", &mut vn, Rect::new(cx, y, 96.0 * u, h), "var", false, 24);
                        cond["name"] = json!(vn);
                        let cmp = cond["cmp"].as_str().unwrap_or(">=").to_string();
                        if self.ui.button(&cmp, Rect::new(cx + 102.0 * u, y, 44.0 * u, h), Style::Secondary) {
                            cond["cmp"] = json!(cycle(&cmp, VALID_CMPS));
                        }
                        let v = cond["value"].as_f64().unwrap_or(1.0) as i32;
                        let nv = self.ui.stepper("insp_cvv", v, -10000, 10000, Rect::new(cx + 150.0 * u, y, 104.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    "count_cmp" => {
                        let kind = cond["kind"].as_str().unwrap_or("food").to_string();
                        if self.ui.button(&kind, Rect::new(cx, y, 76.0 * u, h), Style::Secondary) {
                            cond["kind"] = json!(cycle(&kind, VALID_COUNT));
                        }
                        let cmp = cond["cmp"].as_str().unwrap_or("<").to_string();
                        if self.ui.button(&cmp, Rect::new(cx + 82.0 * u, y, 44.0 * u, h), Style::Secondary) {
                            cond["cmp"] = json!(cycle(&cmp, VALID_CMPS));
                        }
                        let v = cond["value"].as_i64().unwrap_or(3) as i32;
                        let nv = self.ui.stepper("insp_cntv", v, 0, 200, Rect::new(cx + 130.0 * u, y, 104.0 * u, h));
                        cond["value"] = json!(nv);
                    }
                    _ => {
                        self.ui.text("True while snake has >= 1 shield hit.", cx, y + h / 2.0, 12.5, MUTED, Align::Left, false);
                    }
                }
                updated.args["cond"] = cond;
            }
            _ => {
                self.ui.text("Use the quick buttons on the block row to adjust this block.", x, y + h / 2.0, 12.5, MUTED, Align::Left, false);
            }
        }

        if let Some(dst) = self.studio.project.scripts.get_mut(si).and_then(|s| s.blocks.get_mut(bi)).and_then(|b| match nest {
            None => Some(b),
            Some((false, ci)) => b.body.get_mut(ci),
            Some((true, ci)) => b.else_body.get_mut(ci),
        }) {
            *dst = updated;
        }
    }

    fn draw_hat_arg_controls(&mut self, si: usize, r: Rect) {
        let op = self.studio.project.scripts[si].hat.op.clone();
        match op.as_str() {
            "on_eat" => {
                if self.ui.button("Food", r, Style::Secondary) {
                    let cur = self.studio.project.scripts[si].hat.args["food"].as_str().unwrap_or("any").to_string();
                    self.studio.project.scripts[si].hat.args["food"] = json!(cycle(&cur, VALID_FOODS));
                }
            }
            "on_hit" => {
                if self.ui.button("Target", r, Style::Secondary) {
                    let cur = self.studio.project.scripts[si].hat.args["target"].as_str().unwrap_or("wall").to_string();
                    self.studio.project.scripts[si].hat.args["target"] = json!(cycle(&cur, VALID_HITS));
                }
            }
            "on_key" => {
                if self.ui.button("Key", r, Style::Secondary) {
                    let cur = self.studio.project.scripts[si].hat.args["key"].as_str().unwrap_or("space").to_string();
                    self.studio.project.scripts[si].hat.args["key"] = json!(cycle(&cur, VALID_KEYS));
                }
            }
            "on_timer" => {
                let half = r.w / 2.0 - 2.0;
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    let v = (self.studio.project.scripts[si].hat.args["seconds"].as_f64().unwrap_or(3.0) - 0.5).max(0.5);
                    self.studio.project.scripts[si].hat.args["seconds"] = json!(v);
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    let v = (self.studio.project.scripts[si].hat.args["seconds"].as_f64().unwrap_or(3.0) + 0.5).min(60.0);
                    self.studio.project.scripts[si].hat.args["seconds"] = json!(v);
                }
            }
            "on_score" => {
                let half = r.w / 2.0 - 2.0;
                if self.ui.button("-5", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    let v = (self.studio.project.scripts[si].hat.args["value"].as_i64().unwrap_or(10) - 5).max(1);
                    self.studio.project.scripts[si].hat.args["value"] = json!(v);
                }
                if self.ui.button("+5", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    let v = (self.studio.project.scripts[si].hat.args["value"].as_i64().unwrap_or(10) + 5).min(100000);
                    self.studio.project.scripts[si].hat.args["value"] = json!(v);
                }
            }
            _ => {}
        }
    }

    fn draw_block_arg_button(&mut self, si: usize, bi: usize, nested: Option<(bool, usize)>, r: Rect) {
        let blk = match nested {
            None => &self.studio.project.scripts[si].blocks[bi],
            Some((false, ci)) => &self.studio.project.scripts[si].blocks[bi].body[ci],
            Some((true, ci)) => &self.studio.project.scripts[si].blocks[bi].else_body[ci],
        };
        let op = blk.op.clone();
        let half = r.w / 2.0 - 2.0;

        let mut mutate = |f: &dyn Fn(&mut StudioBlock)| {
            let b = match nested {
                None => &mut self.studio.project.scripts[si].blocks[bi],
                Some((false, ci)) => &mut self.studio.project.scripts[si].blocks[bi].body[ci],
                Some((true, ci)) => &mut self.studio.project.scripts[si].blocks[bi].else_body[ci],
            };
            f(b);
        };

        match op.as_str() {
            "spawn_random" | "spawn_xy" => {
                if self.ui.button("Kind", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["kind"].as_str().unwrap_or("apple").to_string();
                        b.args["kind"] = json!(cycle(&cur, VALID_OBJECTS));
                    });
                }
            }
            "clear_objects" => {
                if self.ui.button("Kind", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["kind"].as_str().unwrap_or("walls").to_string();
                        b.args["kind"] = json!(cycle(&cur, VALID_CLEAR));
                    });
                }
            }
            "turn" => {
                if self.ui.button("Dir", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["dir"].as_str().unwrap_or("random").to_string();
                        b.args["dir"] = json!(cycle(&cur, VALID_DIRS));
                    });
                }
            }
            "set_theme" => {
                if self.ui.button("Theme", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["theme"].as_str().unwrap_or("neon").to_string();
                        b.args["theme"] = json!(cycle(&cur, VALID_THEMES));
                    });
                }
            }
            "play_sound" => {
                if self.ui.button("Sound", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["sound"].as_str().unwrap_or("eat").to_string();
                        b.args["sound"] = json!(cycle(&cur, VALID_SOUNDS));
                    });
                }
            }
            "set_snake_color" | "flash_screen" => {
                if self.ui.button("Color", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["color"].as_str().unwrap_or("#38bdf8").to_string();
                        b.args["color"] = json!(cycle(&cur, COLOR_SWATCHES));
                    });
                }
            }
            "spawn_bot" => {
                if self.ui.button("AI", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["ai"].as_str().unwrap_or("easy").to_string();
                        b.args["ai"] = json!(cycle(&cur, VALID_AI));
                    });
                }
            }
            "set_wrap" => {
                if self.ui.button("Toggle", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["enabled"].as_bool().unwrap_or(true);
                        b.args["enabled"] = json!(!cur);
                    });
                }
            }
            "set_speed" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["ms"] = json!((b.args["ms"].as_i64().unwrap_or(120) - 10).max(45)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["ms"] = json!((b.args["ms"].as_i64().unwrap_or(120) + 10).min(400)));
                }
            }
            "change_speed" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["delta"] = json!((b.args["delta"].as_i64().unwrap_or(-5) - 2).max(-100)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["delta"] = json!((b.args["delta"].as_i64().unwrap_or(-5) + 2).min(100)));
                }
            }
            "grow" | "shrink" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["amount"] = json!((b.args["amount"].as_i64().unwrap_or(1) - 1).max(1)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["amount"] = json!((b.args["amount"].as_i64().unwrap_or(1) + 1).min(20)));
                }
            }
            "give_shield" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["hits"] = json!((b.args["hits"].as_i64().unwrap_or(1) - 1).max(1)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["hits"] = json!((b.args["hits"].as_i64().unwrap_or(1) + 1).min(20)));
                }
            }
            "change_score" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["delta"] = json!((b.args["delta"].as_i64().unwrap_or(1) - 1).max(-1000)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["delta"] = json!((b.args["delta"].as_i64().unwrap_or(1) + 1).min(1000)));
                }
            }
            "set_score" => {
                if self.ui.button("-5", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["value"] = json!((b.args["value"].as_i64().unwrap_or(0) - 5).max(-10000)));
                }
                if self.ui.button("+5", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["value"] = json!((b.args["value"].as_i64().unwrap_or(0) + 5).min(100000)));
                }
            }
            "set_var" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["value"] = json!((b.args["value"].as_f64().unwrap_or(0.0) - 1.0).max(-100000.0)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["value"] = json!((b.args["value"].as_f64().unwrap_or(0.0) + 1.0).min(100000.0)));
                }
            }
            "change_var" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["delta"] = json!((b.args["delta"].as_f64().unwrap_or(1.0) - 1.0).max(-10000.0)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["delta"] = json!((b.args["delta"].as_f64().unwrap_or(1.0) + 1.0).min(10000.0)));
                }
            }
            "repeat" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["times"] = json!((b.args["times"].as_i64().unwrap_or(3) - 1).max(1)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["times"] = json!((b.args["times"].as_i64().unwrap_or(3) + 1).min(25)));
                }
            }
            "wait_ticks" => {
                if self.ui.button("-", Rect::new(r.x, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["ticks"] = json!((b.args["ticks"].as_i64().unwrap_or(3) - 1).max(1)));
                }
                if self.ui.button("+", Rect::new(r.x + half + 4.0, r.y, half, r.h), Style::Secondary) {
                    mutate(&|b| b.args["ticks"] = json!((b.args["ticks"].as_i64().unwrap_or(3) + 1).min(100)));
                }
            }
            "if" | "if_else" => {
                if self.ui.button("Cond", r, Style::Secondary) {
                    mutate(&|b| {
                        let cur = b.args["cond"]["op"].as_str().unwrap_or("chance").to_string();
                        b.args["cond"] = default_cond(cycle(&cur, VALID_CONDS));
                    });
                }
            }
            _ => {}
        }
    }

    fn draw_editor_stage(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        let pad = 12.0 * u;

        // Run / Stop / Restart controls
        let bw = (r.w - pad * 2.0 - 8.0 * u) / 2.0;
        let run_lbl = if self.studio.preview.running { "Restart" } else { "Test Run" };
        if self.ui.button_icon(run_lbl, "play", Rect::new(r.x + pad, r.y + pad, bw, 34.0 * u), Style::Primary) {
            self.ui.focus = None;
            self.studio.preview.reset(&self.studio.project, true);
        }
        if self.ui.button("Stop", Rect::new(r.x + pad + bw + 8.0 * u, r.y + pad, bw, 34.0 * u), Style::Secondary) {
            self.studio.preview.reset(&self.studio.project, false);
        }

        // HUD strip
        let hy = r.y + pad + 42.0 * u;
        let hud = format!(
            "Score: {}  ·  Len: {}  ·  Shield: {}  ·  {:.1}s",
            self.studio.preview.score,
            self.studio.preview.snake.len(),
            self.studio.preview.shield,
            self.studio.preview.elapsed_ms / 1000.0
        );
        let hfit = self.ui.fit(&hud, 12.5, true, r.w - pad * 2.0);
        self.ui.text(&hfit, r.x + r.w / 2.0, hy + 10.0 * u, 12.5, ACCENT, Align::Center, true);

        // Arena canvas
        let board_y = hy + 26.0 * u;
        let board_h = (r.h - (board_y - r.y) - 62.0 * u).max(120.0 * u);
        let board_r = Rect::new(r.x + pad, board_y, r.w - pad * 2.0, board_h);
        draw_studio_board(&self.studio.preview, board_r);

        // Banner or Game Over overlay inside stage
        if self.studio.preview.over {
            let ov = Rect::new(board_r.x + 14.0 * u, board_r.y + board_r.h / 2.0 - 34.0 * u, board_r.w - 28.0 * u, 68.0 * u);
            rounded(ov, 12.0 * u, alpha(rgb(10, 16, 26), 0.92));
            let col = if self.studio.preview.won { ACCENT } else { C_RED };
            rounded_outline(ov, 12.0 * u, 2.0, col);
            let mfit = self.ui.fit(&self.studio.preview.end_message, 15.0, true, ov.w - 16.0 * u);
            self.ui.text(&mfit, ov.x + ov.w / 2.0, ov.y + 24.0 * u, 15.0, col, Align::Center, true);
            self.ui.text("Click Test Run to play again", ov.x + ov.w / 2.0, ov.y + 48.0 * u, 12.0, MUTED, Align::Center, false);
        } else if !self.studio.preview.banner.is_empty() && self.studio.preview.elapsed_ms < self.studio.preview.banner_until {
            let bn = Rect::new(board_r.x + 10.0 * u, board_r.y + 10.0 * u, board_r.w - 20.0 * u, 28.0 * u);
            rounded(bn, 8.0 * u, alpha(rgb(12, 20, 32), 0.88));
            let bf = self.ui.fit(&self.studio.preview.banner, 12.0, true, bn.w - 12.0 * u);
            self.ui.text(&bf, bn.x + bn.w / 2.0, bn.y + bn.h / 2.0, 12.0, C_GOLD, Align::Center, true);
        }

        // Bottom vars + keyboard hint
        let fy = board_r.y + board_r.h + 14.0 * u;
        if !self.studio.preview.vars.is_empty() {
            let mut pairs: Vec<_> = self.studio.preview.vars.iter().collect();
            pairs.sort_by_key(|(k, _)| *k);
            let vs: String = pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("  ·  ");
            let vfit = self.ui.fit(&vs, 12.0, true, r.w - pad * 2.0);
            self.ui.text(&vfit, r.x + r.w / 2.0, fy + 6.0 * u, 12.0, C_PURPLE, Align::Center, true);
        }
        self.ui.text("Controls: Arrows / WASD · Space / Shift for custom blocks",
                     r.x + r.w / 2.0, r.y + r.h - 16.0 * u, 11.5, FAINT, Align::Center, false);
    }

    // ---- Tab 2: Starter Templates

    fn studio_templates_tab(&mut self, area: Rect) {
        let u = self.ui.u;
        let templates = self.online.studio_templates.as_ref().and_then(|v| v["templates"].as_array()).cloned();
        let Some(templates) = templates else {
            self.empty_state(area, "blocks", "Loading Starter Templates...", "Fetching built-in Scratch snake templates from the server.", None);
            return;
        };

        let cols = if area.w > 960.0 * u { 3 } else if area.w > 560.0 * u { 2 } else { 1 };
        let gap = 14.0 * u;
        let cw = (area.w - 10.0 * u - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 178.0 * u;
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
            if self.ui.button("Open in Editor", Rect::new(tx + bw + 10.0 * u, by, bw, 34.0 * u), Style::Secondary) {
                self.studio.load_for_edit(t, false);
                self.set_tab(Screen::Studio, 1);
            }
        }
        self.ui.end_scroll();
    }

    // ---- Tab 3: My Games

    fn studio_mine_tab(&mut self, area: Rect) {
        if !self.online.logged_in() {
            if self.empty_state(area, "blocks", "Your Studio Projects", "Log in to create, save, publish, and remix your own Scratch snake games.", Some("Log in")) {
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
            if self.empty_state(area, "blocks", "No saved games yet", "Open the Scratch Editor or pick a Template to create your first snake game!", Some("Open Editor")) {
                self.set_tab(Screen::Studio, 1);
            }
            return;
        }
        self.draw_game_grid("studio_mine", area, &games, true);
    }

    // ---- Full-Stage Studio Player

    fn studio_player_screen(&mut self) {
        let u = self.ui.u;
        let top = 16.0 * u;
        let hh = 52.0 * u;

        let title = self
            .studio
            .playing
            .as_ref()
            .map(|p| p.project.title.clone())
            .unwrap_or_else(|| "Studio Game".into());
        let game_id = self.studio.playing.as_ref().and_then(|p| p.game_id);

        if self.ui.button_icon("", "back", Rect::new(20.0 * u, top, hh, hh), Style::Secondary) || self.ui.hotkey(KeyCode::Escape) {
            self.studio.playing = None;
            return;
        }
        let tx = 20.0 * u + hh + 16.0 * u;
        draw_icon("blocks", tx + 14.0 * u, top + hh / 2.0, 28.0 * u, ACCENT);
        self.ui.text(&title, tx + 36.0 * u, top + hh / 2.0, 28.0, INK, Align::Left, true);

        // Tick player engine & report score when game ends
        let mut play_post: Option<(i64, Value)> = None;
        let mut sounds = Vec::new();
        if let Some(pl) = self.studio.playing.as_mut() {
            feed_engine_keys(&mut pl.engine, &self.ui);
            pl.engine.update(self.ui.dt as f64);
            sounds = pl.engine.take_sounds();
            if pl.engine.over && !pl.reported {
                pl.reported = true;
                if let Some(gid) = pl.game_id {
                    play_post = Some((
                        gid,
                        json!({
                            "score": pl.engine.score,
                            "won": pl.engine.won,
                            "duration_ms": pl.engine.elapsed_ms.round() as i64,
                        }),
                    ));
                }
            }
        }
        for s in sounds {
            self.sfx.play(map_studio_sfx(&s));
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

        // Top HUD bar over board
        let hud_r = Rect::new(board_area.x, board_area.y, board_area.w, 44.0 * u);
        self.ui.card(hud_r);
        let (score, len, shield, tick_ms, elapsed_s, over, won, end_msg, banner, banner_on) = {
            let pl = self.studio.playing.as_ref().unwrap();
            (
                pl.engine.score,
                pl.engine.snake.len(),
                pl.engine.shield,
                pl.engine.tick_ms,
                pl.engine.elapsed_ms / 1000.0,
                pl.engine.over,
                pl.engine.won,
                pl.engine.end_message.clone(),
                pl.engine.banner.clone(),
                !pl.engine.banner.is_empty() && pl.engine.elapsed_ms < pl.engine.banner_until,
            )
        };
        let hud_txt = format!("Score: {score}   ·   Length: {len}   ·   Shield: {shield}   ·   Speed: {tick_ms}ms   ·   Time: {elapsed_s:.1}s");
        let hfit = self.ui.fit(&hud_txt, 14.5, true, hud_r.w - 130.0 * u);
        self.ui.text(&hfit, hud_r.x + 16.0 * u, hud_r.y + hud_r.h / 2.0, 14.5, ACCENT, Align::Left, true);

        if self.ui.button("Restart", Rect::new(hud_r.x + hud_r.w - 104.0 * u, hud_r.y + 6.0 * u, 92.0 * u, 32.0 * u), Style::Secondary) {
            if let Some(pl) = self.studio.playing.as_mut() {
                pl.engine.reset(&pl.project, true);
                pl.reported = false;
            }
        }

        let canvas_r = Rect::new(board_area.x, board_area.y + 54.0 * u, board_area.w, board_area.h - 82.0 * u);
        if let Some(pl) = self.studio.playing.as_ref() {
            draw_studio_board(&pl.engine, canvas_r);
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

        self.ui.text("Arrows / WASD to steer  ·  Space / Shift for custom blocks  ·  Esc to exit",
                     board_area.x + board_area.w / 2.0, board_area.y + board_area.h - 10.0 * u, 12.5, FAINT, Align::Center, false);

        // Right Sidebar: Info, Like / Remix / Edit, and Community Leaderboard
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
            let dh = self.ui.wrapped(if desc.is_empty() { "Community Scratch snake game." } else { desc }, sx, sr.y + 38.0 * u, sw, 12.5, MUTED, false);
            let mut sy = sr.y + 48.0 * u + dh.min(84.0 * u);

            if let Some(gid) = game_id {
                self.ui.text(&format!("{plays} plays  ·  {likes} likes"), sx, sy + 10.0 * u, 13.0, INK, Align::Left, true);
                sy += 28.0 * u;
                let bw = (sw - 8.0 * u) / 2.0;
                if self.ui.button(if liked { "Liked" } else { "Like" }, Rect::new(sx, sy, bw, 34.0 * u),
                                  if liked { Style::Tinted(rgb(236, 72, 153)) } else { Style::Secondary }) {
                    if self.online.logged_in() {
                        self.online.post(&format!("/api/studio/games/{gid}/like"), json!({}), Req::StudioLike(gid));
                    } else {
                        self.ui.toast("Log in to like games.", C_GOLD);
                    }
                }
                if self.ui.button("Remix", Rect::new(sx + bw + 8.0 * u, sy, bw, 34.0 * u), Style::Gold) {
                    if self.online.logged_in() {
                        self.online.post(&format!("/api/studio/games/{gid}/remix"), json!({}), Req::StudioRemix(gid));
                    } else {
                        self.ui.toast("Log in to remix games.", C_GOLD);
                    }
                }
                sy += 44.0 * u;
            } else {
                if self.ui.button("Open in Scratch Editor", Rect::new(sx, sy, sw, 36.0 * u), Style::Gold) {
                    let meta = live_meta.clone();
                    self.studio.load_for_edit(&meta, false);
                    self.set_tab(Screen::Studio, 1);
                    return;
                }
                sy += 46.0 * u;
            }

            // Leaderboard
            self.ui.text("Top Scores", sx, sy + 14.0 * u, 15.5, INK, Align::Left, true);
            sy += 30.0 * u;
            let lb = live_meta["leaderboard"].as_array().cloned().unwrap_or_default();
            if lb.is_empty() {
                self.ui.text("No scores recorded yet. Finish a run to set the record!", sx, sy + 14.0 * u, 12.5, FAINT, Align::Left, false);
            } else {
                for (i, row) in lb.iter().take(10).enumerate() {
                    if sy + 30.0 * u > sr.y + sr.h - 10.0 * u {
                        break;
                    }
                    let rr = Rect::new(sx, sy, sw, 28.0 * u);
                    rounded(rr, 7.0 * u, alpha(CARD_HI, 0.7));
                    let p = row["player"].as_str().unwrap_or("?");
                    let sc = row["score"].as_i64().unwrap_or(0);
                    let wtag = if row["won"] == true { " ★" } else { "" };
                    let pfit = self.ui.fit(&format!("#{} {p}{wtag}", i + 1), 12.5, true, sw - 70.0 * u);
                    self.ui.text(&pfit, rr.x + 10.0 * u, rr.y + rr.h / 2.0, 12.5, INK, Align::Left, true);
                    self.ui.text(&format!("{sc}"), rr.x + rr.w - 10.0 * u, rr.y + rr.h / 2.0, 13.0, ACCENT, Align::Right, true);
                    sy += 32.0 * u;
                }
            }
        }
    }
}
