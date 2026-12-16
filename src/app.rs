//! The game: screens, navigation and playing.

use crate::audio::Sfx;
use crate::cosmetics::{catalog, default_skin, format_points, team_skin, Skin};
use crate::game::{Dir, Game};
use crate::online::{Notice, Online, Req, Tone, DEFAULT_SERVER};
use crate::pyrandom::PyRandom;
use crate::render::{draw_board, BoardColors, Effects, View};
use crate::render3d::draw_board3d;
use crate::settings::{speed_ms, Settings};
use crate::speedrun::{format_time, Category, Run};
use crate::ui::*;
use macroquad::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const TURN_CELL_MS: f64 = 85.0;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Unique identifier for the current update's "What's New" changelog popup.
pub const UPDATE_TAG: &str = concat!(env!("CARGO_PKG_VERSION"), "-grand-casino-hub");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Screen {
    Menu,
    Snake,
    Setup,
    Play,
    Speedrun,
    Online,
    Lobby,
    Versus,
    Profile,
    Store,
    Pass,
    Daily,
    Leaderboard,
    Packs,
    Settings,
    Story,
    Duel,
    Bank,
    Casino,
    Studio,
}

/// A game being played on this computer (a round or a speedrun).
pub struct PlayState {
    pub run: Option<Run>,
    pub game: Game,
    pub acc: f64,
    pub paused: bool,
    pub over_at: Option<f64>,
    pub reported: bool,
    pub new_best: bool,
    pub result: Option<Value>,
    pub origin: Screen,
    pub pb_before: Option<i64>,
    /// Watching a world record (its inputs play themselves), not playing.
    pub replay: Option<Replay>,
    /// A plain round's seed, settings and turns, so the server can replay it to check what it pays.
    pub round: Option<(i64, Value, Vec<(i64, Dir)>)>,
}

/// A world record run being watched.
pub struct Replay {
    pub data: Value,
    pub inputs: Vec<(i64, Dir)>,
    pub next: usize,
    pub player: String,
    pub time_ms: i64,
}

impl PlayState {
    /// Watching: hand the run the recorded turns due by now (as the server's replay does).
    fn feed(&mut self) {
        let (Some(rp), Some(run)) = (self.replay.as_mut(), self.run.as_mut()) else { return };
        while rp.next < rp.inputs.len() && rp.inputs[rp.next].0 <= run.game.tick {
            run.input(rp.inputs[rp.next].1);
            rp.next += 1;
        }
    }
}

impl PlayState {
    pub fn game(&self) -> &Game {
        match &self.run {
            Some(r) => &r.game,
            None => &self.game,
        }
    }
    pub fn game_mut(&mut self) -> &mut Game {
        match &mut self.run {
            Some(r) => &mut r.game,
            None => &mut self.game,
        }
    }
}

/// A boss duel played on this computer (the server checks it afterwards from its seed and turns).
pub struct LocalDuel {
    pub duel: crate::duel::Duel,
    pub token: String,
    pub inputs: Vec<(i64, Dir)>,
    pub acc: f64,
    /// When the 3-2-1 ends (ui time).
    pub start_at: f64,
    pub sent: bool,
}

/// The loot box opening (or a battle pass reward) being shown.
pub struct Reveal {
    pub data: Value,
    pub started: f64,
    pub reel: Vec<String>,
    pub crate_id: String,
}

pub struct App {
    pub ui: Ui,
    pub settings: Settings,
    pub online: Online,
    pub sfx: Sfx,
    pub fx: Effects,
    pub screen: Screen,
    pub entered: f64,
    pub play: Option<PlayState>,
    pub tabs: HashMap<Screen, usize>,
    pub fields: HashMap<&'static str, String>,
    pub reveal: Option<Reveal>,
    /// Loot boxes waiting to be shown after the one showing now (several from one reward).
    pub reveal_queue: Vec<Value>,
    pub selected: Option<String>,
    pub selling: Option<String>,
    pub viewing: Option<String>,
    pub swipe: Option<Vec2>,
    pub shot: Option<(String, String, i32)>,
    pub quit: bool,
    pub intro: f64,
    /// (screenshots: hold the game half way between two moves)
    pub frozen: bool,
    /// A community run being made (the Create popup on Speedrun > Community).
    pub draft: Option<Draft>,
    /// A trade being put together (Store > Trades > New trade).
    pub trade_draft: Option<TradeDraft>,
    /// The jackpot: what you've picked to put in, the last draw shown, and the draw animation.
    pub jackpot_pick: Vec<String>,
    /// Story mode: the level or boss whose card is open ("s1-03", "boss-1").
    pub story_pick: Option<String>,
    pub duel_fx: crate::screens_story::DuelFx,
    pub local_duel: Option<LocalDuel>,
    /// (screenshots and tests only: a bot plays your side of a local duel)
    pub autopilot: Option<crate::pyrandom::PyRandom>,
    /// When we last asked the server "is there an Are you still here?" for us.
    pub presence_poll: f64,
    /// Kicked for not answering it: the message to show.
    pub kicked: Option<String>,
    pub jackpot_seen: Option<i64>,
    pub jackpot_anim: Option<(Value, f64)>,
    /// Scratch-style Game Studio editor and player state.
    pub studio: crate::screens_studio::StudioState,
    /// OpenSnake Grand Casino wager & lobby UI state.
    pub casino_ui: crate::screens_casino::CasinoState,
    /// Show the "What's New" changelog modal when the game updates.
    pub show_whats_new: bool,
    /// Show the "New game released! — VOOM" crossover announcement modal.
    pub show_voom_promo: bool,
    /// Another OpenSnake game is running on this computer: wait for it to close.
    pub blocked: bool,
    blocked_checked: f64,
}

/// A trade offer being put together.
#[derive(Clone, Default)]
pub struct TradeDraft {
    pub to: String,
    pub give: Vec<String>,
    pub give_points: i32,
    pub want: Vec<String>,
    pub want_points: i32,
}

/// The rules of a community run being made.
#[derive(Clone)]
pub struct Draft {
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub modes: Vec<String>,
    pub fruit_count: i32,
    pub speed: f32,
    pub accelerate: bool,
    /// fruit to eat (0: fill the board)
    pub goal: i32,
}

impl App {
    pub async fn new() -> App {
        let mut settings = Settings::load();
        // On the web, the game talks to the site it was loaded from.
        if let Some(origin) = crate::net::page_origin() {
            settings.server = origin;
        }
        if settings.server.is_empty() {
            settings.server = DEFAULT_SERVER.into();
        }
        let mut online = Online::new(settings.server.clone(), settings.token.clone(), settings.user.clone());
        // One OpenSnake game per computer, whoever's logged in to it. (Screenshots don't count.)
        let checking = std::env::var("CRUSTACEAN_SHOT").is_err() || std::env::var("CRUSTACEAN_CHECK_INSTANCE").is_ok();
        let blocked = checking && crate::net::other_instance();
        if std::env::var("CRUSTACEAN_DEBUG").is_ok() {
            eprintln!("another OpenSnake game running: {blocked}");
        }
        if !blocked {
            online.check_server();
        }
        let mut sfx = Sfx::load().await;
        sfx.volume = settings.volume;
        let shot = std::env::var("CRUSTACEAN_SHOT").ok().and_then(|s| {
            let mut p = s.splitn(2, ':');
            Some((p.next()?.to_string(), p.next()?.to_string(), 0))
        });
        let show_whats_new = shot.is_none() && settings.last_seen_version != UPDATE_TAG;
        let show_voom_promo = shot.is_none() && !settings.seen_voom_promo;
        let mut app = App {
            ui: Ui::new(),
            settings,
            online,
            sfx,
            fx: Effects::default(),
            screen: Screen::Menu,
            entered: 0.0,
            play: None,
            tabs: HashMap::new(),
            fields: HashMap::new(),
            reveal: None,
            reveal_queue: Vec::new(),
            selected: None,
            selling: None,
            viewing: None,
            swipe: None,
            shot,
            quit: false,
            intro: get_time(),
            frozen: false,
            draft: None,
            trade_draft: None,
            jackpot_pick: Vec::new(),
            story_pick: None,
            duel_fx: Default::default(),
            local_duel: None,
            autopilot: None,
            presence_poll: -100.0,
            kicked: None,
            jackpot_seen: None,
            jackpot_anim: None,
            studio: crate::screens_studio::StudioState::default(),
            casino_ui: crate::screens_casino::CasinoState::default(),
            show_whats_new,
            show_voom_promo,
            blocked,
            blocked_checked: get_time(),
        };
        if let Some((name, _, _)) = app.shot.clone() {
            app.open_named(&name);
        }
        app
    }

    pub fn now_ms(&self) -> f64 {
        self.ui.time * 1000.0
    }

    pub fn field(&mut self, key: &'static str) -> &mut String {
        self.fields.entry(key).or_default()
    }

    pub fn tab(&self, s: Screen) -> usize {
        *self.tabs.get(&s).unwrap_or(&0)
    }

    pub fn save(&mut self) {
        self.settings.token = self.online.token.clone();
        self.settings.user = self.online.user.clone();
        self.settings.server = self.online.server.clone();
        self.settings.save();
    }

    pub fn go(&mut self, s: Screen) {
        if self.screen != s {
            self.screen = s;
            self.entered = self.ui.time;
            self.ui.focus = None;
            self.sfx.play("click");
            self.on_enter(s);
        }
    }

    pub fn set_tab(&mut self, s: Screen, t: usize) {
        if self.tab(s) != t {
            self.tabs.insert(s, t);
            self.entered = self.ui.time - 0.15;
            self.ui.focus = None;
            self.sfx.play("click");
            self.on_enter(s);
        }
    }

    /// Fetch what a screen shows.
    pub fn on_enter(&mut self, s: Screen) {
        let o = &mut self.online;
        match s {
            Screen::Speedrun => {
                o.get("/api/records", Req::Records);
                o.get("/api/weekly", Req::Weekly);
                o.community_path.clear(); // (fetched again, with the search, by the Community tab)
            }
            Screen::Leaderboard => o.get("/api/rankings", Req::Rankings),
            Screen::Pass if o.logged_in() => o.get("/api/battlepass", Req::Pass),
            Screen::Daily if o.logged_in() => {
                o.get("/api/daily", Req::Daily);
                o.get("/api/login-reward", Req::LoginReward);
            }
            Screen::Menu if o.logged_in() => o.get("/api/login-reward", Req::LoginReward),
            Screen::Store => {
                o.refresh_me();
                o.get("/api/market", Req::Market);
                if o.logged_in() {
                    o.get("/api/trades", Req::Trades);
                }
            }
            Screen::Profile if o.logged_in() => {
                o.refresh_me();
                o.get("/api/friends", Req::Friends);
                o.get("/api/messages", Req::Chats);
                o.get("/api/link/voom", Req::VoomLinkStatus);
            }
            Screen::Online => o.get("/api/matches", Req::Matches),
            Screen::Story => o.get("/api/story", Req::Story),
            Screen::Bank => {
                o.get("/api/bank/events", Req::BankEvents);
                o.get("/api/bank/market", Req::BankMarket);
                if o.logged_in() {
                    o.get("/api/bank", Req::Bank);
                }
            }
            Screen::Casino => {
                o.get("/api/casino", Req::Casino);
            }
            Screen::Studio => {
                o.studio_query.clear();
                o.get("/api/studio/templates", Req::StudioTemplates);
                if o.logged_in() {
                    o.get("/api/studio/games?mine=1", Req::StudioMine);
                }
            }
            _ => {}
        }
    }

    /// For screenshots: open a screen by name.
    pub fn open_named(&mut self, name: &str) {
        let (screen, tab) = match name {
            "menu" => (Screen::Menu, 0),
            "snake" => (Screen::Snake, 0),
            "whatsnew" => {
                self.show_whats_new = true;
                (Screen::Menu, 0)
            }
            "voompromo" => {
                self.show_voom_promo = true;
                (Screen::Menu, 0)
            }
            "setup" => (Screen::Setup, 0),
            "speedrun" => (Screen::Speedrun, 0),
            "weekly" => (Screen::Speedrun, 1),
            "community" => (Screen::Speedrun, 2),
            "newtrade" => {
                self.trade_draft = Some(TradeDraft { to: "gentastic".into(), give_points: 1000, ..Default::default() });
                self.online.get("/api/users/gentastic/items", Req::UserItems("gentastic".into()));
                (Screen::Store, 3)
            }
            "watch" => {
                // ask for Sprint 10's world record: it starts playing when it arrives
                self.online.get("/api/replay/sprint10", Req::Replay("sprint10".into()));
                (Screen::Speedrun, 0)
            }
            "create" => {
                self.draft = Some(Draft { name: "Speedy walls".into(), w: 14, h: 12, modes: vec!["wall".into(), "gate".into()],
                                          fruit_count: 2, speed: 0.5, accelerate: true, goal: 20 });
                (Screen::Speedrun, 2)
            }
            "community_search" => {
                self.fields.insert("comm_q", "gentastic".into());
                (Screen::Speedrun, 2)
            }
            "online" => (Screen::Online, 0),
            "profile" => (Screen::Profile, 0),
            "friends" => (Screen::Profile, 1),
            "messages" => (Screen::Profile, 2),
            "store" => (Screen::Store, 0),
            "crates" => (Screen::Store, 1),
            "market" => (Screen::Store, 2),
            "trades" => (Screen::Store, 3),
            "collection" => (Screen::Store, 5),
            "jackpot" => (Screen::Store, 4),
            "jackdraw" => {
                self.jackpot_seen = Some(0); // (show the last draw)
                (Screen::Store, 4)
            }
            "index" => (Screen::Store, 6),
            "pass" => (Screen::Pass, 0),
            "daily" => (Screen::Daily, 0),
            "leaderboard" => (Screen::Leaderboard, 0),
            "packs" => (Screen::Settings, 1),
            "settings" => (Screen::Settings, 0),
            "story" => (Screen::Story, 0),
            "bank" => (Screen::Bank, 0),
            "bankmarket" => (Screen::Bank, 1),
            "bankloans" => (Screen::Bank, 2),
            "bankevents" => (Screen::Bank, 3),
            "bankguide" => (Screen::Bank, 4),
            "casino" => (Screen::Casino, 0),
            "casinobj" => (Screen::Casino, 1),
            "casinoslots" => (Screen::Casino, 2),
            "casinoroulette" => (Screen::Casino, 3),
            "casinooriginals" => (Screen::Casino, 4),
            "casinostats" => (Screen::Casino, 5),
            "studio" => (Screen::Studio, 0),
            "studioeditor" => (Screen::Studio, 1),
            "studiotemplates" => (Screen::Studio, 2),
            "studiomine" => (Screen::Studio, 3),
            "storylevel" => {
                self.story_pick = Some("s1-01".into());
                (Screen::Story, 0)
            }
            _ if name.starts_with("boss") => {
                let n: usize = name[4..].parse().unwrap_or(1);
                self.story_pick = Some(format!("boss-{n}"));
                (Screen::Story, n - 1)
            }
            "storyplay" => {
                let ch = catalog().story["chapters"][0].clone();
                if let Some(cat) = crate::screens_story::level_category(&ch, &ch["levels"][2]) {
                    self.start_run(cat, Screen::Story);
                    if let Some(p) = self.play.as_mut() {
                        if let Some(r) = p.run.as_mut() {
                            r.input(Dir::Up);
                        }
                    }
                }
                return;
            }
            "battle" | "battlelobby" => {
                let bots: Vec<_> = ["easy", "normal", "hard"].iter().map(|l| serde_json::json!({"team": 1, "level": l})).collect();
                self.online.send(serde_json::json!({"t": "host", "ranked": false, "public": false, "bots": bots,
                    "settings": {"format": "battle", "size": "small", "speed": 0.5, "apples": 3, "modes": []}}));
                if name == "battle" {
                    self.online.send(serde_json::json!({"t": "start"}));
                }
                (Screen::Lobby, 0)
            }
            "presence" => {
                self.online.presence = Some((serde_json::json!({"code": 482, "choices": [317, 482, 905, 263], "seconds": 20}), get_time()));
                self.presence_poll = f64::MAX; // (no asking the server: it has no check for us)
                self.settings.modes = Vec::new();
                self.start_round();
                return;
            }
            "duelbot" => {
                self.autopilot = Some(crate::pyrandom::PyRandom::new(5));
                self.online.start_duel(1);
                (Screen::Story, 0)
            }
            "duel" => {
                self.online.start_duel(1);
                (Screen::Story, 0)
            }
            "roundtest" => {
                // (a small board full of fruit, Accelerate on: a round that eats some, to check with the server)
                self.settings.modes = Vec::new();
                self.settings.board_w = 10;
                self.settings.board_h = 9;
                self.settings.fruit_count = 40;
                self.settings.accelerate = true;
                self.start_round();
                for d in [Dir::Up, Dir::Right] {
                    self.steer(d);
                }
                return;
            }
            "play" | "play3d" | "mines" | "mines3d" => {
                self.settings.view3d = name.ends_with("3d");
                self.settings.modes = if name.starts_with("mines") { vec!["minesweeper".into()] }
                                      else { vec!["wall".into(), "key".into(), "shield".into()] };
                self.settings.fruit_count = 3;
                self.start_round();
                for d in [Dir::Up, Dir::Right] {
                    self.steer(d); // (as if pressed: logged for the server to check)
                }
                return;
            }
            "reel" | "reveal" => {
                // a loot box opening, part way through (or done)
                self.screen = Screen::Store;
                self.tabs.insert(Screen::Store, 1);
                let item = "skin:theworld".to_string();
                let reel = crate::screens_shop::make_reel(&item, "royal");
                let back = if name == "reveal" { 6.0 } else { 3.0 };
                self.reveal = Some(Reveal { data: json!({"item": item, "new": true}), started: get_time() - back + 1.5, reel,
                                            crate_id: "royal".into() });
                return;
            }
            "smooth" | "smooth3d" => {
                // a long snake winding round corners, frozen between two moves
                self.settings.view3d = name == "smooth3d";
                self.settings.modes = vec![];
                self.settings.board_w = 17;
                self.settings.board_h = 15;
                self.start_round();
                let path: Vec<(i32, i32)> = vec![(9, 4), (8, 4), (7, 4), (6, 4), (5, 4), (4, 4), (3, 4), (3, 5), (3, 6), (3, 7),
                    (4, 7), (5, 7), (6, 7), (7, 7), (8, 7), (9, 7), (10, 7), (10, 8), (10, 9), (10, 10), (9, 10), (8, 10),
                    (7, 10), (6, 10), (5, 10), (4, 10), (3, 10)];
                if let Some(p) = self.play.as_mut() {
                    let g = p.game_mut();
                    g.started = true;
                    g.snakes[0].body = path[1..].iter().map(|&(x, y)| crate::game::Seg::new(x, y)).collect();
                    g.snakes[0].body.insert(0, crate::game::Seg::new(path[0].0, path[0].1));
                    g.snakes[0].dir = Dir::Right;
                    // where it was before this move: one cell further back, tail included
                    let mut prev: Vec<(i32, i32)> = path[1..].to_vec();
                    prev.push((2, 10));
                    g.prev = vec![prev];
                    g.snakes[0].body.pop();
                    g.snakes[0].body.insert(0, crate::game::Seg::new(10, 4));
                    let mut pv = path.clone();
                    pv.pop();
                    g.prev = vec![pv];
                }
                self.frozen = true;
                return;
            }
            "gates" | "gates3d" | "lights" | "lights3d" => {
                // gates in every state, or Lights Out with fruit glowing in the dark
                self.settings.view3d = name.ends_with("3d");
                let gates = name.starts_with("gates");
                self.settings.modes = vec![if gates { "gate" } else { "light" }.into()];
                (self.settings.board_w, self.settings.board_h) = (17, 15);
                self.settings.fruit_count = if gates { 2 } else { 8 };
                self.start_round();
                if let Some(p) = self.play.as_mut() {
                    let g = p.game_mut();
                    if gates {
                        for _ in 0..8 {
                            g.spawn_gate();
                        }
                    }
                    g.input(Dir::Up);
                }
                self.frozen = true;
                return;
            }
            "full" | "full3d" => {
                // a big board packed with as much fruit as it holds
                self.settings.view3d = name == "full3d";
                self.settings.modes = vec![];
                (self.settings.board_w, self.settings.board_h) = (300, 300);
                self.settings.fruit_count = 300 * 300 - 4;
                self.start_round();
                for d in [Dir::Up, Dir::Right] {
                    self.steer(d); // (as if pressed: logged for the server to check)
                }
                return;
            }
            "big" | "big3d" | "huge" => {
                // a board too big to show whole: the view follows the snake
                self.settings.view3d = name == "big3d";
                self.settings.modes = vec!["wall".into()];
                (self.settings.board_w, self.settings.board_h) = if name == "huge" { (1000, 1000) } else { (200, 150) };
                self.settings.fruit_count = 40;
                self.start_round();
                for d in [Dir::Up, Dir::Right] {
                    self.steer(d); // (as if pressed: logged for the server to check)
                }
                return;
            }
            "run" => {
                let cat = catalog().categories[0].clone();
                self.start_run(cat, Screen::Speedrun);
                return;
            }
            _ => (Screen::Menu, 0),
        };
        self.screen = screen;
        self.tabs.insert(screen, tab);
        self.on_enter(screen);
    }

    // ---- the frame

    pub fn frame(&mut self) {
        self.ui.begin();
        if self.blocked {
            self.blocked_screen();
            self.ui.end();
            self.screenshot();
            return;
        }
        let now = self.now_ms();
        self.online.poll(now);
        self.handle_notices();
        self.update();
        self.ui.theme = match self.screen {
            Screen::Casino => Theme::Casino,
            Screen::Bank => Theme::Bank,
            Screen::Store => Theme::Market,
            Screen::Studio => Theme::Studio,
            Screen::Snake | Screen::Setup | Screen::Story | Screen::Speedrun | Screen::Online | Screen::Daily | Screen::Pass => Theme::Snake,
            _ => Theme::Default,
        };
        clear_background(BG_BOTTOM);
        self.ui.background();
        if self.show_whats_new || self.show_voom_promo {
            self.ui.input = false;
        }
        let enter = ((self.ui.time - self.entered) as f32 * 5.0).min(1.0);
        match self.screen {
            Screen::Menu => self.menu(),
            Screen::Snake => self.snake_hub_screen(),
            Screen::Setup => self.setup_screen(),
            Screen::Play => self.play_screen(),
            Screen::Speedrun => self.speedrun_screen(),
            Screen::Online => self.online_screen(),
            Screen::Lobby => self.lobby_screen(),
            Screen::Versus => self.versus_screen(),
            Screen::Profile => self.profile_screen(),
            Screen::Store => self.store_screen(),
            Screen::Pass => self.pass_screen(),
            Screen::Daily => self.daily_screen(),
            Screen::Leaderboard => self.leaderboard_screen(),
            Screen::Packs => self.packs_screen(),
            Screen::Settings => self.settings_screen(),
            Screen::Story => self.story_screen(),
            Screen::Duel => self.duel_screen(),
            Screen::Bank => self.bank_screen(),
            Screen::Casino => self.casino_screen(),
            Screen::Studio => self.studio_screen(),
        }
        // a quick fade as a new screen comes in
        if enter < 1.0 {
            draw_rectangle(0.0, 0.0, self.ui.w, self.ui.h, alpha(BG_BOTTOM, (1.0 - enter) * 0.6));
        }
        self.overlays();
        self.ui.end();
        use macroquad::miniquad::{window::set_mouse_cursor, CursorIcon};
        set_mouse_cursor(if self.ui.hand { CursorIcon::Pointer } else { CursorIcon::Default });
        self.screenshot();
    }

    /// Shown instead of the game while another OpenSnake game runs on this computer.
    fn blocked_screen(&mut self) {
        if self.ui.time - self.blocked_checked > 1.0 {
            self.blocked_checked = self.ui.time;
            if !crate::net::other_instance() {
                self.blocked = false; // (the other one closed: carry on)
                self.online.check_server();
                return;
            }
        }
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        clear_background(BG_BOTTOM);
        self.ui.background();
        let cw = (560.0 * u).min(w - 32.0 * u);
        let r = Rect::new((w - cw) / 2.0, h / 2.0 - 150.0 * u, cw, 300.0 * u);
        self.ui.card(r);
        draw_circle(r.x + cw / 2.0, r.y + 62.0 * u, 34.0 * u, alpha(C_GOLD, 0.16));
        draw_icon("lock", r.x + cw / 2.0, r.y + 62.0 * u, 32.0 * u, C_GOLD);
        self.ui.text("OpenSnake is already running", r.x + cw / 2.0, r.y + 124.0 * u, 24.0, INK, Align::Center, true);
        #[cfg(target_arch = "wasm32")]
        let why = "It's open in another tab or window. Close that one to play here.";
        #[cfg(not(target_arch = "wasm32"))]
        let why = "Another OpenSnake game is open on this computer. Close it to play here.";
        let why = self.ui.fit(why, 15.0, false, cw - 40.0 * u);
        self.ui.text(&why, r.x + cw / 2.0, r.y + 162.0 * u, 15.0, MUTED, Align::Center, false);
        let note = self.ui.fit("One game per computer, whichever account. This one starts by itself once the other closes.",
                               11.0, false, cw - 32.0 * u);
        self.ui.text(&note, r.x + cw / 2.0, r.y + 190.0 * u, 11.0, FAINT, Align::Center, false);
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.button("Quit", Rect::new(r.x + cw / 2.0 - 90.0 * u, r.y + 226.0 * u, 180.0 * u, 48.0 * u), Style::Secondary)
            || self.ui.hotkey(KeyCode::Escape)
        {
            self.quit = true;
        }
    }

    fn screenshot(&mut self) {
        let Some((name, path, n)) = self.shot.as_mut() else { return };
        *n += 1;
        if *n == std::env::var("CRUSTACEAN_SHOT_FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(90) {
            let _ = name;
            let mut img = get_screen_data();
            for px in img.bytes.chunks_mut(4) {
                px[3] = 255; // (what's on screen is opaque, whatever the alpha channel says)
            }
            img.export_png(path);
            self.quit = true;
        }
    }

    fn handle_notices(&mut self) {
        let notices = std::mem::take(&mut self.online.notices);
        for n in notices {
            match n {
                Notice::Say(text, tone) => {
                    let c = match tone {
                        Tone::Good => ACCENT,
                        Tone::Bad => C_RED,
                        Tone::Info => C_BLUE,
                    };
                    self.ui.toast(text, c);
                }
                Notice::Sound(s) => self.sfx.play(s),
                Notice::CrateOpened(d) if self.reveal.is_some() => self.reveal_queue.push(d),
                Notice::CrateOpened(d) => {
                    let item = d["item"].as_str().unwrap_or("").to_string();
                    let crate_id = d["tier"]["crate"].as_str().or(d["crate"].as_str()).unwrap_or("").to_string();
                    let reel = crate::screens_shop::make_reel(&item, &crate_id);
                    self.reveal = Some(Reveal { data: d, started: self.ui.time, reel, crate_id });
                }
                Notice::RunResult(d) => {
                    if let Some(p) = self.play.as_mut() {
                        p.result = Some(d.clone());
                    }
                    if d["wr"].as_bool() == Some(true) {
                        self.sfx.play("reveal");
                    }
                    if let Some(e) = d["error"].as_str() {
                        self.ui.toast(e.to_string(), C_RED);
                    } else if d["valid"] == false {
                        self.ui.toast(d["message"].as_str().unwrap_or("The server didn't accept the run.").to_string(), C_RED);
                    }
                }
                Notice::Reward(m) => {
                    let pts = m["points"].as_i64().unwrap_or(0);
                    let mut text = format!("+{} snake points", format_points(pts));
                    if m["ranked"].as_bool() == Some(true) {
                        let ch = m["rp_change"].as_i64().unwrap_or(0);
                        text += &format!("   {} ({}{} RP)", m["rank"].as_str().unwrap_or(""), if ch >= 0 { "+" } else { "" }, ch);
                    }
                    self.ui.toast(text, C_GOLD);
                    for up in m["rank_ups"].as_array().cloned().unwrap_or_default() {
                        let rewards: Vec<String> = up["rewards"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                        self.ui.toast(format!("New rank: {}! {}", up["rank"].as_str().unwrap_or(""), rewards.join(", ")), C_PURPLE);
                        self.sfx.play("reveal");
                    }
                }
                Notice::MatchStarted => {
                    self.fx = Effects::default();
                    self.go(Screen::Versus);
                }
                Notice::LocalDuel(d) => {
                    let num = d["boss"].as_u64().unwrap_or(1) as usize;
                    if let Some(boss) = crate::duel::BossDef::from_catalog(num) {
                        let duel = crate::duel::Duel::new(boss, d["seed"].as_i64().unwrap_or(0));
                        let mine = duel.sides[0].game.clone();
                        let theirs = duel.sides[1].game.clone();
                        self.online.game = Some(crate::online::Match { game: mine, you: 0, tick_ms: duel.tick_ms(), countdown: Some(3),
                                                                       result: None, reward: None, pending: Vec::new(), acc: 0.0,
                                                                       skins: Vec::new() });
                        self.online.duel = Some(crate::online::DuelInfo { boss: num, you: 0, boards: vec![duel.sides[0].game.clone(), theirs],
                                                                          players: Vec::new(), sides: Value::Array(vec![duel.side_extras(0), duel.side_extras(1)]),
                                                                          next_signature: duel.next_signature, sudden: false, events: Vec::new(),
                                                                          result: None });
                        self.local_duel = Some(LocalDuel { duel, token: d["token"].as_str().unwrap_or("").to_string(), inputs: Vec::new(),
                                                           acc: 0.0, start_at: self.ui.time + 3.0, sent: false });
                        self.fx = Effects::default();
                        self.duel_fx = crate::screens_story::DuelFx::default();
                        self.go(Screen::Duel);
                    }
                }
                Notice::Kicked(msg) => {
                    self.play = None;
                    self.local_duel = None;
                    self.go(Screen::Menu);
                    self.kicked = Some(msg);
                    self.sfx.play("die");
                }
                Notice::DuelStarted => {
                    self.fx = Effects::default();
                    self.duel_fx = crate::screens_story::DuelFx::default();
                    self.go(Screen::Duel);
                }
                Notice::DuelOver(m) => {
                    self.sfx.play(if m["won"] == true { "reveal" } else { "die" });
                    for o in m["opened"].as_array().cloned().unwrap_or_default() {
                        self.reveal_queue.push(o);
                    }
                }
                Notice::MatchOver(m) => {
                    let mine = self.online.game.as_ref().and_then(|mt| mt.game.snakes.get(mt.you).map(|s| s.team));
                    let won = mine.is_some() && m["winner"].as_i64().map(|w| w as i32) == mine;
                    self.sfx.play(if won { "win" } else { "die" });
                }
                Notice::Lobby => {
                    if matches!(self.screen, Screen::Versus | Screen::Online | Screen::Duel) {
                        self.go(Screen::Lobby);
                    }
                }
                Notice::LeftMatch => {
                    if matches!(self.screen, Screen::Lobby | Screen::Versus) {
                        self.go(Screen::Online);
                    }
                }
                Notice::Invite(m) => {
                    self.sfx.play("start");
                    let _ = m;
                }
                Notice::Replay(d) => self.watch(d),
                Notice::TradeSent => self.trade_draft = None,
                Notice::JackpotEntered => self.jackpot_pick.clear(),
                Notice::StudioLoaded { game, edit } => {
                    if edit {
                        self.studio.load_for_edit(&game, true);
                        self.set_tab(Screen::Studio, 1);
                    } else {
                        let gid = game["id"].as_i64();
                        let seed = self.now_ms() as u64;
                        self.studio.start_playing(&game, gid, seed);
                    }
                }
                Notice::StudioSaved(game) => {
                    self.studio.project.id = game["id"].as_i64();
                }
                Notice::StudioRemixed(game) => {
                    self.studio.load_for_edit(&game, true);
                    self.set_tab(Screen::Studio, 1);
                }
                Notice::SpritePicked { name, data } => {
                    match self.studio.add_imported_sprite(&name, data) {
                        Ok(id) => {
                            self.studio.preview.reset(&self.studio.project, false);
                            self.ui.toast(format!("Imported PNG sprite '{id}' to library!"), ACCENT);
                            self.sfx.play("unlock");
                        }
                        Err(e) => self.ui.toast(e, C_RED),
                    }
                }
                Notice::Dm(m) => {
                    let from = m["from"].as_str().unwrap_or("").to_string();
                    let me = self.online.user.clone().unwrap_or_default();
                    let reading = self.screen == Screen::Profile && self.tab(Screen::Profile) == 2
                        && self.online.conversation.as_ref().is_some_and(|(w, _)| *w == from);
                    if from != me && !reading {
                        self.ui.toast(format!("{from}: {}", m["body"].as_str().unwrap_or("")), C_BLUE);
                        self.sfx.play("unlock");
                    }
                }
            }
        }
        // remember a new login
        if self.settings.token != self.online.token {
            self.save();
        }
    }

    // ---- playing

    pub fn start_round(&mut self) {
        let s = &self.settings;
        let modes: Vec<&str> = s.modes.iter().map(|m| m.as_str()).collect();
        let seed = (rand::rand() as i64) & 0x7fff_ffff;
        let game = Game::new(s.board_w, s.board_h, &modes, s.fruit_count, &s.fruit, PyRandom::new(seed));
        let rules = json!({"w": s.board_w, "h": s.board_h, "modes": s.modes, "fruit_count": s.fruit_count, "fruit": s.fruit,
                           "tick_ms": speed_ms(s.speed),
                           "accel": if s.accelerate { crate::settings::ACCEL_MS } else { 0.0 }});
        self.play = Some(PlayState { run: None, game, acc: 0.0, paused: false, over_at: None, reported: false,
                                     new_best: false, result: None, origin: Screen::Setup, pb_before: None, replay: None,
                                     round: Some((seed, rules, Vec::new())) });
        self.fx = Effects::default();
        self.go(Screen::Play);
    }

    pub fn start_run(&mut self, cat: Category, origin: Screen) {
        let seed = (rand::rand() as i64) & 0x7fff_ffff;
        let pb = self.settings.pbs.get(&cat.id).copied();
        let run = Run::new(cat, seed);
        let game = run.game.clone();
        self.play = Some(PlayState { run: Some(run), game, acc: 0.0, paused: false, over_at: None, reported: false,
                                     new_best: false, result: None, origin, pb_before: pb, replay: None, round: None });
        self.fx = Effects::default();
        self.go(Screen::Play);
    }

    pub fn restart(&mut self) {
        let Some(p) = &self.play else { return };
        if let Some(rp) = &p.replay {
            let data = rp.data.clone();
            self.watch(data);
            return;
        }
        let origin = p.origin;
        match &p.run {
            Some(r) => {
                let cat = r.category.clone();
                self.start_run(cat, origin);
            }
            None => self.start_round(),
        }
        self.screen = Screen::Play;
    }

    /// Watch a world record run: {player, time_ms, date, run}.
    pub fn watch(&mut self, d: Value) {
        let run = &d["run"];
        let id = run["category"].as_str().unwrap_or("").to_string();
        // the category: built-in, or this week's (from the server's list)
        let cat = catalog().categories.iter().find(|c| c.id == id).cloned().or_else(|| {
            self.online.weekly.as_ref()?["categories"].as_array()?.iter().find(|c| c["id"].as_str() == Some(&id))
                .and_then(|c| Category::from_server(&id, c["name"].as_str()?, c["desc"].as_str().unwrap_or(""), &c["def"]))
        });
        let Some(cat) = cat else {
            self.ui.toast("That run's category isn't one this game knows.", C_RED);
            return;
        };
        let inputs: Vec<(i64, Dir)> = run["inputs"].as_array().cloned().unwrap_or_default().iter()
            .filter_map(|i| Some((i[0].as_i64()?, Dir::parse(i[1].as_str()?)?))).collect();
        let r = Run::new(cat, run["seed"].as_i64().unwrap_or(0));
        let game = r.game.clone();
        let replay = Replay { player: d["player"].as_str().unwrap_or("?").to_string(), time_ms: d["time_ms"].as_i64().unwrap_or(0),
                              inputs, next: 0, data: d.clone() };
        self.play = Some(PlayState { run: Some(r), game, acc: 0.0, paused: false, over_at: None, reported: false,
                                     new_best: false, result: None, origin: Screen::Speedrun, pb_before: None,
                                     replay: Some(replay), round: None });
        self.fx = Effects::default();
        self.go(Screen::Play);
        self.screen = Screen::Play;
    }

    fn tick_ms(&self) -> f64 {
        match &self.play {
            Some(p) => match &p.run {
                Some(r) => r.tick_ms(),
                None => {
                    let base = speed_ms(self.settings.speed);
                    if self.settings.accelerate {
                        let score = p.game.score as f64;
                        (base - crate::settings::ACCEL_MS * score).max(crate::settings::MIN_TICK_MS.min(base))
                    } else {
                        base
                    }
                }
            },
            None => 130.0,
        }
    }

    pub fn steer(&mut self, d: Dir) {
        match self.screen {
            Screen::Play => {
                let Some(p) = self.play.as_mut() else { return };
                if p.paused || p.game().over {
                    return;
                }
                let before: usize = p.game().snakes.iter().map(|s| s.queue.len()).sum();
                match &mut p.run {
                    Some(r) => r.input(d),
                    None => {
                        if let Some((_seed, _st, inputs)) = p.round.as_mut() {
                            inputs.push((p.game.tick, d));
                        }
                        p.game.input(d)
                    }
                }
                let after: usize = p.game().snakes.iter().map(|s| s.queue.len()).sum();
                if after > before {
                    self.sfx.play("turn");
                }
            }
            Screen::Duel if self.local_duel.is_some() => {
                if self.online.presence.is_some() {
                    return;
                }
                let ld = self.local_duel.as_mut().unwrap();
                if ld.duel.over || !ld.duel.sides[0].game.started {
                    return;
                }
                let before = ld.duel.sides[0].game.snakes[0].queue.len();
                ld.inputs.push((ld.duel.tick, d));
                ld.duel.you().input_for(0, d);
                if ld.duel.sides[0].game.snakes[0].queue.len() > before {
                    self.sfx.play("turn");
                }
            }
            Screen::Versus | Screen::Duel => {
                let now = self.now_ms();
                if self.online.turn(d, now) {
                    self.sfx.play("turn");
                }
            }
            _ => {}
        }
    }

    fn read_controls(&mut self) {
        if self.ui.focus.is_some() {
            return;
        }
        for k in self.ui.keys.clone() {
            let d = match k {
                KeyCode::Up | KeyCode::W => Some(Dir::Up),
                KeyCode::Down | KeyCode::S => Some(Dir::Down),
                KeyCode::Left | KeyCode::A => Some(Dir::Left),
                KeyCode::Right | KeyCode::D => Some(Dir::Right),
                _ => None,
            };
            if let Some(d) = d {
                self.steer(d);
            }
        }
        // swipes (touch screens)
        if self.ui.clicked && self.swipe.is_none() {
            self.swipe = Some(self.ui.mouse);
        }
        if let Some(start) = self.swipe {
            let moved = self.ui.mouse - start;
            if moved.length() > 28.0 * self.ui.u {
                let d = if moved.x.abs() > moved.y.abs() {
                    if moved.x > 0.0 { Dir::Right } else { Dir::Left }
                } else if moved.y > 0.0 {
                    Dir::Down
                } else {
                    Dir::Up
                };
                self.steer(d);
                self.swipe = if self.ui.down { Some(self.ui.mouse) } else { None };
            } else if !self.ui.down {
                self.swipe = None;
            }
        }
    }

    fn update(&mut self) {
        let dt = self.ui.dt as f64 * 1000.0;
        self.fx.update(self.ui.dt);
        // "Are you still here?": ask the server now and then while playing
        let playing = matches!(self.screen, Screen::Play | Screen::Versus | Screen::Duel | Screen::Lobby);
        if playing && self.online.logged_in() && self.ui.time - self.presence_poll > 30.0 {
            self.presence_poll = self.ui.time;
            self.online.get("/api/presence", Req::Presence);
        }
        if self.online.presence.is_some() {
            if let Some(p) = self.play.as_mut() {
                p.paused = true; // (the game waits for an answer)
            }
        }
        match self.screen {
            Screen::Play => {
                if self.play.as_ref().is_none_or(|p| p.replay.is_none()) {
                    self.read_controls();
                }
                let ms = self.tick_ms();
                let Some(p) = self.play.as_mut() else { return };
                if self.frozen {
                    p.acc = ms * 0.5;
                    return;
                }
                p.feed(); // (watching: the recorded turns, including the first one that starts it)
                let g = p.game();
                if p.paused || !g.started || g.over {
                    self.drain();
                    return;
                }
                // While a turn waits, glide through the cell at the Fast speed (see the Python game).
                let waiting = g.snakes.iter().any(|s| !s.queue.is_empty() || s.planned.is_some());
                let boost = if ms > TURN_CELL_MS && waiting { ms / TURN_CELL_MS } else { 1.0 };
                p.acc += dt * boost;
                while p.acc >= ms {
                    p.acc -= ms;
                    p.feed();
                    match &mut p.run {
                        Some(r) => r.step(),
                        None => p.game.step(),
                    }
                    if p.game().over {
                        break;
                    }
                }
                if p.acc >= ms / 2.0 {
                    p.game_mut().plan(); // the head is entering its cell: lock the turn so it can curve
                }
                self.drain();
            }
            Screen::Duel if self.local_duel.is_some() => {
                self.read_controls();
                self.local_duel_update(dt);
                self.drain();
            }
            Screen::Versus | Screen::Duel => {
                self.read_controls();
                if let Some(mt) = self.online.game.as_mut() {
                    mt.acc = (mt.acc + dt).min(mt.tick_ms * 1.5);
                }
                self.drain();
            }
            _ => {}
        }
    }

    /// Sounds and effects for what just happened in the game.
    fn drain(&mut self) {
        let versus = matches!(self.screen, Screen::Versus | Screen::Duel);
        let events = if versus {
            match self.online.game.as_mut() {
                Some(mt) => std::mem::take(&mut mt.game.events),
                None => return,
            }
        } else {
            match self.play.as_mut() {
                Some(p) => std::mem::take(&mut p.game_mut().events),
                None => return,
            }
        };
        let you = self.online.game.as_ref().map(|m| m.you as i32);
        let mut finished = false;
        for ev in events {
            self.sfx.play(&ev.kind);
            match ev.kind.as_str() {
                "eat" => self.fx.burst(ev.x, ev.y, crate::render::fruit_color(&ev.fruit), 14),
                "portal" => self.fx.burst(ev.x, ev.y, rgb(0, 162, 255), 18),
                "poison" => self.fx.burst(ev.x, ev.y, rgb(125, 47, 191), 18),
                "shield" => self.fx.burst(ev.x, ev.y, rgb(47, 128, 237), 20),
                "die" if versus => {
                    self.fx.burst(ev.x, ev.y, rgb(90, 90, 90), 22);
                    if Some(ev.snake) == you {
                        self.fx.shake = 0.4;
                    }
                }
                "die" | "win" if !versus => {
                    if ev.kind == "die" {
                        self.fx.shake = 0.4;
                    }
                    finished = true;
                }
                _ => {}
            }
        }
        if finished {
            self.finish_play();
        }
    }

    fn finish_play(&mut self) {
        let now = self.ui.time;
        let name = self.online.user.clone().unwrap_or_default();
        let logged_in = self.online.logged_in();
        let Some(p) = self.play.as_mut() else { return };
        if p.reported {
            return;
        }
        p.reported = true;
        p.over_at = Some(now);
        if p.replay.is_some() {
            return; // (only watching)
        }
        match &p.run {
            Some(r) => {
                if r.finished {
                    let t = r.time_ms();
                    let id = r.category.id.clone();
                    if self.settings.pbs.get(&id).is_none_or(|&pb| t < pb) {
                        self.settings.pbs.insert(id.clone(), t);
                        p.new_best = true;
                    }
                    if logged_in {
                        let date = iso_now();
                        let file = r.to_json(&name, VERSION, &date);
                        if id.starts_with("story-") {
                            self.online.post("/api/story/run", file, Req::StoryRun);
                        } else {
                            self.online.post("/api/runs", file, Req::SubmitRun);
                        }
                    }
                    self.settings.save();
                }
            }
            None => {
                let score = p.game.score;
                let key = self.settings.best_key();
                if score > *self.settings.best.get(&key).unwrap_or(&0) {
                    self.settings.best.insert(key, score);
                    p.new_best = score > 0;
                    self.settings.save();
                }
                if logged_in {
                    // (the server replays the round to count the fruit itself)
                    let round = p.round.as_ref().map(|(seed, rules, inputs)| json!({
                        "seed": seed, "settings": rules,
                        "inputs": inputs.iter().map(|(t, d)| json!([t, d.name()])).collect::<Vec<_>>(),
                    }));
                    self.online.post("/api/rounds", json!({"fruit": score, "round": round}), Req::Round);
                }
            }
        }
    }

    /// The skins to draw the snakes with.
    pub fn my_skin(&self) -> Skin {
        let id = self.online.equipped_skin();
        catalog().skin(&id).cloned().unwrap_or_else(default_skin)
    }

    pub fn board_colors(&self) -> BoardColors {
        if self.settings.pack.is_empty() {
            return BoardColors::default();
        }
        catalog().pack_colors.get(&self.settings.pack).map(BoardColors::from_pack).unwrap_or_default()
    }

    // ---- shared layout

    /// The frame of every page: a header with a back button, the title and your points.
    /// Returns the content area.
    pub fn page(&mut self, title: &str, icon: &str) -> Rect {
        let u = self.ui.u;
        let w = self.ui.w;
        let top = 16.0 * u;
        let hh = 52.0 * u;
        let back_to = match self.screen {
            Screen::Setup | Screen::Story | Screen::Speedrun | Screen::Online | Screen::Daily | Screen::Pass => Screen::Snake,
            Screen::Packs => Screen::Settings,
            _ => Screen::Menu,
        };
        if self.ui.button_icon("", "back", Rect::new(20.0 * u, top, hh, hh), Style::Secondary) || self.ui.hotkey(KeyCode::Escape) {
            self.go(back_to);
        }
        let tx = 20.0 * u + hh + 16.0 * u;
        let acc = self.ui.theme_accent();
        draw_circle(tx + 14.0 * u, top + hh / 2.0, 21.0 * u, alpha(acc, 0.2));
        draw_circle_lines(tx + 14.0 * u, top + hh / 2.0, 21.0 * u, 1.4 * u, alpha(acc, 0.55));
        draw_icon(icon, tx + 14.0 * u, top + hh / 2.0, 25.0 * u, acc);
        let tw = self.ui.text(title, tx + 44.0 * u, top + hh / 2.0, 30.0, INK, Align::Left, true);
        let venue_tag = match self.ui.theme {
            Theme::Casino => Some("VEGAS LOUNGE · MULTI-ASSET"),
            Theme::Bank => Some("SNAKE RESERVE · VAULTS & EXCHANGE"),
            Theme::Market => Some("GRAND BAZAAR · SKINS & TRADES"),
            Theme::Studio => Some("BLUEPRINT WORKBENCH"),
            Theme::Snake if self.screen == Screen::Snake => Some("ARCADE ARENA"),
            _ => None,
        };
        if let Some(tag) = venue_tag {
            if w > 760.0 * u {
                let bx = tx + 58.0 * u + tw;
                let bw = self.ui.measure(tag, 10.5, true) + 20.0 * u;
                let br = Rect::new(bx, top + hh / 2.0 - 12.0 * u, bw, 24.0 * u);
                rounded(br, 12.0 * u, alpha(acc, 0.16));
                rounded_outline(br, 12.0 * u, 1.0 * u, alpha(acc, 0.55));
                self.ui.text(tag, br.x + br.w / 2.0, br.y + br.h / 2.0, 10.5, lighten(acc, 0.15), Align::Center, true);
            }
        }
        self.points_chip(w - 20.0 * u, top + hh / 2.0);
        let max_w = 1180.0 * u;
        let cw = (w - 40.0 * u).min(max_w);
        Rect::new((w - cw) / 2.0, top + hh + 18.0 * u, cw, self.ui.h - (top + hh + 18.0 * u) - 20.0 * u)
    }

    /// Your snake points, top right (or a login hint).
    pub fn points_chip(&mut self, right: f32, cy: f32) {
        let u = self.ui.u;
        if self.online.logged_in() {
            let text = format_points(self.online.points());
            let w = self.ui.measure(&text, 18.0, true) + 52.0 * u;
            let r = Rect::new(right - w, cy - 20.0 * u, w, 40.0 * u);
            rounded(r, r.h / 2.0, alpha(BLACK, 0.3));
            rounded_outline(r, r.h / 2.0, 1.0, alpha(C_GOLD, 0.35));
            draw_icon("coin", r.x + 22.0 * u, cy, 22.0 * u, C_GOLD);
            self.ui.text(&text, r.x + 38.0 * u, cy, 18.0, C_GOLD, Align::Left, true);
        }
    }

    /// A message in the middle of an empty area, with an optional button.
    pub fn empty_state(&mut self, area: Rect, icon: &str, title: &str, body: &str, button: Option<&str>) -> bool {
        let u = self.ui.u;
        let cy = area.y + area.h * 0.42;
        let acc = self.ui.theme_accent();
        draw_circle(area.x + area.w / 2.0, cy - 60.0 * u, 42.0 * u, alpha(acc, 0.14));
        draw_icon(icon, area.x + area.w / 2.0, cy - 60.0 * u, 40.0 * u, acc);
        self.ui.text(title, area.x + area.w / 2.0, cy + 6.0 * u, 24.0, INK, Align::Center, true);
        self.ui.text(body, area.x + area.w / 2.0, cy + 38.0 * u, 16.0, MUTED, Align::Center, false);
        if let Some(b) = button {
            let r = Rect::new(area.x + area.w / 2.0 - 110.0 * u, cy + 66.0 * u, 220.0 * u, 48.0 * u);
            return self.ui.button(b, r, Style::Primary);
        }
        false
    }

    /// Pages that need an account show this when you're logged out.
    pub fn need_login(&mut self, area: Rect, what: &str) -> bool {
        if self.online.logged_in() {
            return false;
        }
        if self.empty_state(area, "user", "Log in to continue", what, Some("Log in or sign up")) {
            self.tabs.insert(Screen::Online, 0);
            self.go(Screen::Online);
        }
        true
    }

    // ---- the game screen

    fn play_screen(&mut self) {
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        let Some(p) = &self.play else {
            self.go(Screen::Menu);
            return;
        };
        let ms = self.tick_ms();
        let g = p.game();
        let t = if g.started && !g.over && !p.paused { (p.acc / ms) as f32 } else { 1.0 };
        let hud_h = 64.0 * u;
        let area = Rect::new(16.0 * u, hud_h + 12.0 * u, w - 32.0 * u, h - hud_h - 28.0 * u);
        let skins = vec![self.my_skin(); g.snakes.len().max(1)];
        let view = View { game: g, t, skins: &skins, colors: self.board_colors(), now_ms: self.now_ms(),
                          reveal: g.over, names: false, you: None };
        if self.settings.view3d {
            draw_board3d(&view, area, &self.fx);
        } else {
            draw_board(&view, area, &self.fx);
        }
        // HUD
        let score = g.score;
        let started = g.started;
        let over = g.over;
        rounded(Rect::new(0.0, 0.0, w, hud_h), 0.0, alpha(BG_TOP, 0.92));
        draw_line(0.0, hud_h, w, hud_h, 1.0, alpha(LINE, 0.8));
        let cy = hud_h / 2.0;
        if self.ui.button_icon("", "back", Rect::new(14.0 * u, cy - 20.0 * u, 40.0 * u, 40.0 * u), Style::Ghost) {
            self.leave_play();
            return;
        }
        let p = self.play.as_ref().unwrap();
        draw_fruit_icon(70.0 * u, cy, 26.0 * u);
        self.ui.text(&score.to_string(), 92.0 * u, cy, 28.0, INK, Align::Left, true);
        match &p.run {
            Some(r) => {
                let live = r.elapsed + if started && !over && !p.paused { p.acc.min(r.tick_ms()) } else { 0.0 };
                self.ui.text(&format_time(live), w / 2.0, cy, 30.0, INK, Align::Center, true);
                let goal = r.category.goal.map_or("Fill the board".to_string(), |g| format!("{} / {g}", r.game.score));
                self.ui.text(&format!("{}   ·   {goal}", r.category.name), 160.0 * u, cy, 16.0, MUTED, Align::Left, false);
                if let Some(rp) = &p.replay {
                    let label = format!("Watching {}'s world record", rp.player);
                    let tw = self.ui.text(&label, w - 20.0 * u, cy, 16.0, C_GOLD, Align::Right, true);
                    draw_icon("trophy", w - 34.0 * u - tw, cy, 20.0 * u, C_GOLD);
                } else {
                    let pb = p.pb_before.map_or("--".into(), |t| format_time(t as f64));
                    let wr = self.online.records.get(&r.category.id).and_then(|w| w["time_ms"].as_f64()).map_or("--".into(), format_time);
                    self.ui.text(&format!("PB {pb}   WR {wr}"), w - 20.0 * u, cy, 16.0, MUTED, Align::Right, true);
                }
            }
            None => {
                let key = self.settings.best_key();
                let best = *self.settings.best.get(&key).unwrap_or(&0);
                draw_icon("trophy", 160.0 * u, cy, 24.0 * u, C_GOLD);
                self.ui.text(&best.max(score).to_string(), 180.0 * u, cy, 24.0, C_GOLD, Align::Left, true);
                self.ui.text(&self.settings.play_label(), w / 2.0, cy, 18.0, MUTED, Align::Center, true);
                let view = if self.settings.view3d { "2D view" } else { "3D view" };
                if self.ui.button_icon(view, "cube", Rect::new(w - 150.0 * u, cy - 18.0 * u, 136.0 * u, 36.0 * u), Style::Ghost) {
                    self.settings.view3d = !self.settings.view3d;
                    self.settings.save();
                }
            }
        }
        self.story_hud();
        // keys
        if self.ui.hotkey(KeyCode::R) {
            self.restart();
            return;
        }
        // Esc pauses; Esc again (on the pause menu) quits to the main menu. Before the start and
        // after the end, Esc goes back to where the game was started from. (P or Space pause too.)
        if self.ui.hotkey(KeyCode::Escape) {
            let paused = self.play.as_ref().is_some_and(|p| p.paused);
            if started && !over && !paused {
                self.play.as_mut().unwrap().paused = true;
                self.sfx.play("click");
            } else if paused {
                self.quit_to_menu();
            } else {
                self.leave_play();
            }
            return;
        }
        if (self.ui.hotkey(KeyCode::P) || self.ui.hotkey(KeyCode::Space)) && started && !over {
            if let Some(p) = self.play.as_mut() {
                p.paused = !p.paused;
            }
        }
        // cards over the board
        let p = self.play.as_ref().unwrap();
        if !started {
            let lines = match &p.run {
                Some(r) => vec![r.category.name.clone(), r.category.desc.clone()],
                None => vec!["Ready?".into(), self.settings.play_label()],
            };
            self.overlay_card(&lines[0], &lines[1], "Press an arrow key (or swipe) to start  ·  Esc to go back", &[]);
        } else if p.paused {
            if let Some(a) = self.overlay_card("Paused", "The speedrun timer only counts moves, so pausing costs nothing.",
                                               "Esc again to quit to the main menu", &["Resume", "Restart", "Quit"]) {
                match a {
                    0 => self.play.as_mut().unwrap().paused = false,
                    1 => self.restart(),
                    _ => self.quit_to_menu(),
                }
            }
        } else if over && p.over_at.is_some_and(|t| self.ui.time - t > 0.6) {
            self.game_over_card();
        }
    }

    fn game_over_card(&mut self) {
        let p = self.play.as_ref().unwrap();
        if let (Some(rp), Some(r)) = (&p.replay, &p.run) {
            // the end of a world record being watched
            let (title, sub) = if r.finished {
                (format_time(r.elapsed), format!("World record by {}, {}", rp.player, rp.data["date"].as_str().unwrap_or("")))
            } else {
                ("Replay ended".to_string(), "This record was set with an older version of the rules.".to_string())
            };
            let extra = format!("{}: {}", r.category.name, r.category.goal_text());
            if let Some(a) = self.overlay_card(&title, &sub, &extra, &["Watch again", "Back"]) {
                if a == 0 {
                    self.restart();
                } else {
                    self.leave_play();
                }
            }
            return;
        }
        if p.run.as_ref().is_some_and(|r| r.category.id.starts_with("story-")) {
            self.story_over_card();
            return;
        }
        let (title, sub, extra) = match &p.run {
            Some(r) if r.finished => {
                let t = r.time_ms();
                let mut extra = String::new();
                if let Some(res) = &p.result {
                    if res["valid"] == true {
                        let rank = res["rank"].as_i64().map(|r| format!("#{r} on the leaderboard")).unwrap_or_default();
                        let earned = res["earned"].as_i64().unwrap_or(0);
                        extra = if res["wr"] == true { "NEW WORLD RECORD!".into() } else { rank };
                        if earned > 0 {
                            extra += &format!("   +{} snake points", format_points(earned));
                        }
                    }
                } else if self.online.logged_in() {
                    extra = "Checking your run with the server...".into();
                } else {
                    extra = "Log in to post your times to the leaderboards.".into();
                }
                let pb = if p.new_best { "New personal best!".to_string() } else {
                    p.pb_before.map_or(String::new(), |b| format!("PB {}  ({})", format_time(b as f64), crate::speedrun::format_delta((t - b) as f64)))
                };
                (format_time(t as f64), pb, extra)
            }
            Some(r) => ("Run over".to_string(), format!("{} / {} fruit", r.game.score, r.category.goal.unwrap_or(0)), "Press R to try again".into()),
            None => {
                let g = &p.game;
                let title = if g.won { "You win!".to_string() } else { format!("{} fruit", g.score) };
                (title, if p.new_best { "New best!".into() } else { String::new() }, String::new())
            }
        };
        if let Some(a) = self.overlay_card(&title, &sub, &extra, &["Play again", "Back"]) {
            if a == 0 {
                self.restart();
            } else {
                self.leave_play();
            }
        }
        if self.ui.hotkey(KeyCode::Enter) {
            self.restart();
        }
    }

    fn quit_to_menu(&mut self) {
        self.play = None;
        self.go(Screen::Menu);
    }

    fn leave_play(&mut self) {
        let origin = self.play.as_ref().map_or(Screen::Menu, |p| p.origin);
        self.play = None;
        self.go(origin);
    }

    /// A card over the board; returns which button was pressed.
    pub fn overlay_card(&mut self, title: &str, sub: &str, extra: &str, buttons: &[&str]) -> Option<usize> {
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        let cw = (520.0 * u).min(w - 32.0 * u);
        let ch = if buttons.is_empty() { 170.0 } else { 250.0 } * u;
        let r = Rect::new((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        let appear = self.ui.anim(id_of(&("card", title)), 1.0, 10.0);
        let r = Rect::new(r.x, r.y + (1.0 - appear) * 20.0 * u, r.w, r.h);
        self.ui.card(r);
        self.ui.text(title, r.x + cw / 2.0, r.y + 46.0 * u, 34.0, INK, Align::Center, true);
        if !sub.is_empty() {
            let s = self.ui.fit(sub, 17.0, false, cw - 40.0 * u);
            self.ui.text(&s, r.x + cw / 2.0, r.y + 86.0 * u, 17.0, MUTED, Align::Center, false);
        }
        if !extra.is_empty() {
            let s = self.ui.fit(extra, 17.0, true, cw - 40.0 * u);
            let col = if extra.contains("WORLD") { C_GOLD } else { ACCENT };
            self.ui.text(&s, r.x + cw / 2.0, r.y + 118.0 * u, 17.0, col, Align::Center, true);
        }
        let n = buttons.len();
        let mut out = None;
        if n > 0 {
            let bw = (cw - 40.0 * u - (n as f32 - 1.0) * 12.0 * u) / n as f32;
            for (i, b) in buttons.iter().enumerate() {
                let br = Rect::new(r.x + 20.0 * u + i as f32 * (bw + 12.0 * u), r.y + ch - 70.0 * u, bw, 50.0 * u);
                if self.ui.button(b, br, if i == 0 { Style::Primary } else { Style::Secondary }) {
                    out = Some(i);
                }
            }
        }
        out
    }

    // ---- versus

    fn versus_screen(&mut self) {
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        let Some(mt) = &self.online.game else {
            self.go(if self.online.room.is_some() { Screen::Lobby } else { Screen::Online });
            return;
        };
        let g = &mt.game;
        let t = if g.over { 1.0 } else { (mt.acc / mt.tick_ms) as f32 };
        let hud_h = 64.0 * u;
        let area = Rect::new(16.0 * u, hud_h + 12.0 * u, w - 32.0 * u, h - hud_h - 28.0 * u);
        let my_team = g.snakes.get(mt.you).map_or(0, |s| s.team);
        let mut count = [0usize; 2];
        let skins: Vec<Skin> = g
            .snakes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if i == mt.you {
                    return self.my_skin();
                }
                let k = count[(s.team.clamp(0, 1)) as usize];
                count[(s.team.clamp(0, 1)) as usize] += 1;
                // (the skin they have on, so everyone sees everyone's; else their team's colours)
                if let Some(sk) = mt.skins.get(i).filter(|id| !id.is_empty()).and_then(|id| catalog().skin(id)) {
                    return sk.clone();
                }
                team_skin(if s.team == my_team { 0 } else { 1 }, k + if s.team == my_team { 1 } else { 0 })
            })
            .collect();
        let view = View { game: g, t, skins: &skins, colors: self.board_colors(), now_ms: self.now_ms(),
                          reveal: g.over, names: true, you: Some(mt.you) };
        if self.settings.view3d {
            draw_board3d(&view, area, &self.fx);
        } else {
            draw_board(&view, area, &self.fx);
        }
        rounded(Rect::new(0.0, 0.0, w, hud_h), 0.0, alpha(BG_TOP, 0.92));
        let cy = hud_h / 2.0;
        let (a, b) = (g.team_score(my_team), g.team_score(1 - my_team));
        self.ui.text(&format!("You {a}"), w / 2.0 - 20.0 * u, cy, 26.0, C_BLUE, Align::Right, true);
        self.ui.text("vs", w / 2.0, cy, 16.0, MUTED, Align::Center, false);
        self.ui.text(&format!("{b} Them"), w / 2.0 + 20.0 * u, cy, 26.0, rgb(255, 160, 90), Align::Left, true);
        if g.goal > 0 {
            self.ui.text(&format!("first to {}", g.goal), w / 2.0, cy + 20.0 * u, 12.0, FAINT, Align::Center, false);
        }
        if let Some(p) = self.online.ping_ms {
            self.ui.text(&format!("ping {p:.0} ms"), w - 20.0 * u, cy, 15.0, MUTED, Align::Right, false);
        }
        let ranked = self.online.room.as_ref().is_some_and(|r| r["ranked"] != false);
        self.ui.text(if ranked { "Ranked" } else { "Unranked" }, 70.0 * u, cy, 16.0, if ranked { C_GOLD } else { MUTED }, Align::Left, true);
        if self.ui.button_icon("", "back", Rect::new(14.0 * u, cy - 20.0 * u, 40.0 * u, 40.0 * u), Style::Ghost)
            || self.ui.hotkey(KeyCode::Escape)
        {
            self.online.leave_match();
            self.go(Screen::Online);
            return;
        }
        let mt = self.online.game.as_ref().unwrap();
        if let Some(n) = mt.countdown {
            let k = (self.ui.time.fract() as f32).min(1.0);
            let size = 120.0 * (1.2 - 0.2 * k);
            self.ui.text(&n.to_string(), w / 2.0 + 3.0 * u, h / 2.0 + 4.0 * u, size, alpha(BLACK, 0.4), Align::Center, true);
            self.ui.text(&n.to_string(), w / 2.0, h / 2.0, size, WHITE, Align::Center, true);
        }
        if let Some(res) = mt.result.clone() {
            let won = res["winner"].as_i64().map(|x| x as i32) == Some(my_team);
            let draw = res["winner"].is_null();
            let title = if draw { "Draw" } else if won { "Victory!" } else { "Defeat" };
            let reward = mt.reward.as_ref().map(|r| {
                let mut s = format!("+{} snake points", format_points(r["points"].as_i64().unwrap_or(0)));
                if r["ranked"] == true {
                    let ch = r["rp_change"].as_i64().unwrap_or(0);
                    s += &format!("   ·   {} RP", if ch >= 0 { format!("+{ch}") } else { ch.to_string() });
                }
                s
            }).unwrap_or_default();
            let host = self.online.is_host();
            let buttons: Vec<&str> = if host { vec!["Rematch", "Leave"] } else { vec!["Leave"] };
            if let Some(i) = self.overlay_card(title, &format!("{a} - {b}"), &reward, &buttons) {
                if host && i == 0 {
                    self.online.send(json!({"t": "rematch"}));
                } else {
                    self.online.leave_match();
                    self.go(Screen::Online);
                }
            }
        }
    }

    // ---- popups over everything

    /// Run a boss duel played here: the 3-2-1, the moves, and what the duel screen draws.
    fn local_duel_update(&mut self, dt: f64) {
        let now = self.ui.time;
        let paused = self.online.presence.is_some();
        let Some(ld) = self.local_duel.as_mut() else { return };
        let mut events = Vec::new();
        let mut your_events = Vec::new();
        let countdown = if now < ld.start_at { Some((ld.start_at - now).ceil() as i64) } else { None };
        if countdown.is_none() && !ld.duel.sides[0].game.started {
            ld.duel.start();
            self.sfx.play("start");
        }
        if countdown.is_none() && !ld.duel.over && !paused {
            ld.acc += dt;
            loop {
                let ms = ld.duel.tick_ms();
                if ld.acc < ms || ld.duel.over {
                    break;
                }
                ld.acc -= ms;
                if let Some(rng) = self.autopilot.as_mut() {
                    if let Some(d) = crate::bots::choose(&ld.duel.sides[0].game, 0, rng, "hard") {
                        ld.inputs.push((ld.duel.tick, d));
                        ld.duel.you().input_for(0, d);
                    }
                }
                ld.duel.step();
                events.extend(ld.duel.events.drain(..));
                your_events.extend(ld.duel.sides[0].game.events.drain(..));
                ld.duel.sides[1].game.events.clear();
            }
            if ld.acc >= ld.duel.tick_ms() / 2.0 {
                ld.duel.you().plan(); // (lock the turn in half way, so it curves)
            }
        }
        let d = &ld.duel;
        if let (Some(mt), Some(du)) = (self.online.game.as_mut(), self.online.duel.as_mut()) {
            let prev_count = mt.countdown;
            mt.game = d.sides[0].game.clone();
            mt.game.events = your_events;
            mt.acc = ld.acc;
            mt.tick_ms = d.tick_ms();
            mt.countdown = countdown;
            if countdown != prev_count && countdown.is_some() {
                self.sfx.play("tick");
            }
            du.boards[1] = d.sides[1].game.clone();
            du.sides = Value::Array(vec![d.side_extras(0), d.side_extras(1)]);
            du.next_signature = (d.next_signature - d.tick).max(0);
            du.sudden = d.tick >= d.secs(150.0);
            du.events.extend(events);
        }
        if d.over && !ld.sent {
            ld.sent = true;
            let inputs: Vec<Value> = ld.inputs.iter().map(|(t, dir)| json!([t, dir.name()])).collect();
            let body = json!({"token": ld.token, "inputs": inputs});
            self.online.post("/api/story/duel/finish", body, Req::DuelFinish);
        }
    }

    /// "Are you still here?" (and being kicked for not answering).
    fn presence_popup(&mut self) {
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        if let Some(msg) = self.kicked.clone() {
            self.ui.input = true;
            draw_rectangle(0.0, 0.0, w, h, alpha(BLACK, 0.7));
            if self.overlay_card("Kicked", "You didn't answer \"Are you still here?\"", &msg, &["OK"]).is_some()
                || self.ui.hotkey(KeyCode::Enter)
            {
                self.kicked = None;
            }
            self.ui.input = false;
            return;
        }
        let Some((check, got)) = self.online.presence.clone() else { return };
        self.ui.input = true;
        draw_rectangle(0.0, 0.0, w, h, alpha(BLACK, 0.75));
        let left = (check["seconds"].as_f64().unwrap_or(20.0) - (get_time() - got)).max(0.0);
        let cw = (520.0 * u).min(w - 32.0 * u);
        let r = Rect::new((w - cw) / 2.0, (h - 262.0 * u) / 2.0, cw, 262.0 * u);
        self.ui.card(r);
        self.ui.text("Are you still here?", r.x + cw / 2.0, r.y + 44.0 * u, 30.0, INK, Align::Center, true);
        let code = check["code"].as_i64().unwrap_or(0);
        self.ui.text(&format!("Tap {code} to keep playing."), r.x + cw / 2.0, r.y + 84.0 * u, 17.0, MUTED, Align::Center, false);
        let bar = Rect::new(r.x + 30.0 * u, r.y + 108.0 * u, cw - 60.0 * u, 10.0 * u);
        progress(bar, (left / 20.0) as f32, if left < 6.0 { C_RED } else { C_GOLD });
        let note = if left > 0.0 { format!("{:.0} s left: no answer and your last 6 hours of snake points are taken back", left.ceil()) }
                   else { "Time's up...".to_string() };
        let note = self.ui.fit(&note, 12.0, false, cw - 40.0 * u);
        self.ui.text(&note, r.x + cw / 2.0, r.y + 136.0 * u, 12.0, if left < 6.0 { C_RED } else { MUTED }, Align::Center, false);
        let choices: Vec<i64> = check["choices"].as_array().map(|a| a.iter().filter_map(|c| c.as_i64()).collect()).unwrap_or_default();
        let n = choices.len().max(1) as f32;
        let bw = (cw - 60.0 * u - (n - 1.0) * 12.0 * u) / n;
        for (i, c) in choices.iter().enumerate() {
            let br = Rect::new(r.x + 30.0 * u + i as f32 * (bw + 12.0 * u), r.y + 170.0 * u, bw, 64.0 * u);
            if self.ui.button(&c.to_string(), br, Style::Secondary) && left > 0.0 && !self.online.is_busy(&Req::PresenceAnswer) {
                self.online.post("/api/presence", json!({"answer": c}), Req::PresenceAnswer);
            }
        }
        self.ui.input = false;
    }

    fn whats_new_popup(&mut self) {
        if !self.show_whats_new {
            return;
        }
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        self.ui.input = true;
        draw_rectangle(0.0, 0.0, w, h, alpha(BLACK, 0.78));

        let cw = (650.0 * u).min(w - 32.0 * u);
        let ch = (540.0 * u).min(h - 32.0 * u);
        let r = Rect::new((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        self.ui.shadow(r, 18.0 * u, 1.5);
        rounded(r, 18.0 * u, rgb(20, 28, 42));
        rounded_outline(r, 18.0 * u, 2.0 * u, alpha(C_GOLD, 0.72));

        // Top celebration banner
        let banner = Rect::new(r.x, r.y, r.w, 86.0 * u);
        rounded(banner, 18.0 * u, rgb(34, 22, 46));
        draw_rectangle(r.x, r.y + 62.0 * u, r.w, 24.0 * u, rgb(34, 22, 46));
        draw_line(r.x + 16.0 * u, r.y + 86.0 * u, r.x + r.w - 16.0 * u, r.y + 86.0 * u, 1.5 * u, alpha(C_GOLD, 0.45));
        glow(r.x + 48.0 * u, r.y + 44.0 * u, 44.0 * u, C_GOLD, 0.55);
        draw_icon("star", r.x + 46.0 * u, r.y + 44.0 * u, 30.0 * u, C_GOLD);
        self.ui.text(&format!("What's New in Crustacean v{VERSION}!"), r.x + 78.0 * u, r.y + 34.0 * u, 24.0, INK, Align::Left, true);
        self.ui.text("Grand Casino, Multi-Asset Betting, Umbrella Hubs & Bespoke Venue Themes", r.x + 78.0 * u, r.y + 60.0 * u, 13.0, C_GOLD, Align::Left, false);

        // Changelog items
        let notes: &[(&str, &str, Color, &str)] = &[
            ("GRAND CASINO", "casino", rgb(225, 29, 72),
             "Texas Hold'em Poker, Multiplayer Blackjack & 3-Card Asset Showdown lobbies (with AI bots), plus Solo Blackjack, Snake Slots, European Roulette, Venom Mines, Snake Crash, and Serpent Plinko!"),
            ("BET ALMOST ANYTHING", "coin", C_GOLD,
             "Wager any mix of Wallet SP, Bank Standard Savings, tradeable Skins/Packs, and live Bank Stocks. Win house games to keep your skins & stocks + SP profit, or win opponents' assets right out of Poker & Showdown pots!"),
            ("CLEANER UMBRELLA HUBS", "crown", ACCENT,
             "Streamlined home menu with 5 umbrella hubs: Snake (Play, Story, Speedrun, Online, Daily, Battle Pass), Banking, Market, Casino, and Studio — with Settings & Packs tucked cleanly into the top-left gear!"),
            ("BESPOKE VENUE THEMES", "palette", C_PURPLE,
             "Every venue now has its own look & atmosphere: Vegas Velvet & Gold Casino, Marble & Brass Bank, Boutique Spotlight Market, Blueprint Scratch Studio, and Arcade Checkerboard Snake!"),
            ("BANKING & GAME STUDIO", "bank", rgb(16, 185, 129),
             "Savings & High-Yield vaults, buyable Silver/Gold/Platinum vault insurance, live 4-ticker Stock Market, FICO-style Loans, and a full Scratch-style Game Studio with sprite/sound editors & NPCs."),
        ];

        let list_r = Rect::new(r.x + 20.0 * u, r.y + 98.0 * u, r.w - 40.0 * u, r.h - 170.0 * u);
        let row_h = 84.0 * u;
        let off = self.ui.begin_scroll("whats_new_list", list_r, notes.len() as f32 * (row_h + 10.0 * u));
        for (i, (tag, ic, col, desc)) in notes.iter().enumerate() {
            let rr = Rect::new(list_r.x, list_r.y + i as f32 * (row_h + 10.0 * u) - off, list_r.w - 10.0 * u, row_h);
            if !self.ui.visible(rr) {
                continue;
            }
            rounded(rr, 12.0 * u, CARD_HI);
            rounded(Rect::new(rr.x, rr.y, 5.0 * u, rr.h), 3.0 * u, *col);
            draw_circle(rr.x + 30.0 * u, rr.y + rr.h * 0.5, 18.0 * u, alpha(*col, 0.18));
            draw_icon(ic, rr.x + 30.0 * u, rr.y + rr.h * 0.5, 20.0 * u, lighten(*col, 0.15));
            self.ui.text(tag, rr.x + 58.0 * u, rr.y + 18.0 * u, 13.0, lighten(*col, 0.2), Align::Left, true);
            self.ui.wrapped(desc, rr.x + 58.0 * u, rr.y + 34.0 * u, rr.w - 70.0 * u, 12.0, MUTED, false);
        }
        self.ui.end_scroll();

        let btn_r = Rect::new(r.x + r.w / 2.0 - 130.0 * u, r.y + r.h - 56.0 * u, 260.0 * u, 42.0 * u);
        if self.ui.button("Awesome — Let's Play!", btn_r, Style::Gold)
            || self.ui.hotkey(KeyCode::Enter)
            || self.ui.hotkey(KeyCode::Escape)
        {
            self.show_whats_new = false;
            self.settings.last_seen_version = UPDATE_TAG.into();
            self.settings.save();
        }
    }

    fn voom_promo_popup(&mut self) {
        if !self.show_voom_promo {
            return;
        }
        let u = self.ui.u;
        let (w, h) = (self.ui.w, self.ui.h);
        self.ui.input = true;
        draw_rectangle(0.0, 0.0, w, h, alpha(BLACK, 0.80));

        let cw = (680.0 * u).min(w - 28.0 * u);
        let ch = (540.0 * u).min(h - 28.0 * u);
        let r = Rect::new((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        let pulse = 0.5 + 0.5 * (self.ui.time as f32 * 1.6).sin();
        let hell = rgb(255, 84, 38);
        let viper = rgb(40, 238, 114);
        let border_col = mix(hell, viper, pulse * 0.65);

        self.ui.shadow(r, 20.0 * u, 1.6);
        rounded(r, 20.0 * u, rgb(17, 19, 27));
        rounded_outline(r, 20.0 * u, 2.2 * u, alpha(border_col, 0.85));

        // Dramatic VOOM release hero header
        let bh = 136.0 * u;
        let banner = Rect::new(r.x, r.y, r.w, bh);
        rounded(banner, 20.0 * u, rgb(42, 16, 20));
        draw_rectangle(r.x, r.y + bh - 24.0 * u, r.w, 24.0 * u, rgb(42, 16, 20));
        glow(r.x + r.w * 0.5, r.y + bh * 0.58, 120.0 * u, hell, 0.28 + 0.12 * pulse);
        draw_line(r.x + 18.0 * u, r.y + bh, r.x + r.w - 18.0 * u, r.y + bh, 1.5 * u, alpha(hell, 0.55));

        // Top pill badge: "NEW GAME RELEASED!"
        let pill_w = 216.0 * u;
        let pill_h = 26.0 * u;
        let pill = Rect::new(r.x + (r.w - pill_w) * 0.5, r.y + 16.0 * u, pill_w, pill_h);
        rounded(pill, 13.0 * u, hell);
        self.ui.text("NEW GAME RELEASED!", pill.x + pill.w * 0.5, pill.y + pill.h * 0.5, 12.0, WHITE, Align::Center, true);

        // Bold "— VOOM —" centerpiece title
        let cy = r.y + 74.0 * u;
        draw_line(r.x + r.w * 0.5 - 155.0 * u, cy, r.x + r.w * 0.5 - 88.0 * u, cy, 2.0 * u, alpha(C_GOLD, 0.65));
        draw_line(r.x + r.w * 0.5 + 88.0 * u, cy, r.x + r.w * 0.5 + 155.0 * u, cy, 2.0 * u, alpha(C_GOLD, 0.65));
        self.ui.text("VOOM", r.x + r.w * 0.5 + 2.0 * u, cy + 3.0 * u, 44.0, alpha(BLACK, 0.65), Align::Center, true);
        self.ui.text("VOOM", r.x + r.w * 0.5, cy, 44.0, rgb(255, 212, 98), Align::Center, true);
        self.ui.text("1993 Doom-Style 3D Arena FPS  ·  voom.charliekulak.com",
                     r.x + r.w * 0.5, r.y + 112.0 * u, 13.0, rgb(236, 178, 146), Align::Center, false);

        // Callout headline
        self.ui.text("Make an account in VOOM and link it to your OpenSnake account for rewards!",
                     r.x + r.w * 0.5, r.y + bh + 28.0 * u, 15.0, INK, Align::Center, true);
        self.ui.text("Verify once with a 10-minute code — both games link together and unlock exclusive gear:",
                     r.x + r.w * 0.5, r.y + bh + 50.0 * u, 12.5, MUTED, Align::Center, false);

        // Two side-by-side reward showcase cards
        let pad = 22.0 * u;
        let gap = 16.0 * u;
        let card_w = (r.w - pad * 2.0 - gap) * 0.5;
        let card_y = r.y + bh + 72.0 * u;
        let card_h = (r.h - bh - 152.0 * u).max(195.0 * u);

        // Left card: OpenSnake reward (animated VOOM Slayer snake skin + 1,500 SP)
        let c1 = Rect::new(r.x + pad, card_y, card_w, card_h);
        rounded(c1, 14.0 * u, rgb(25, 26, 36));
        rounded_outline(c1, 14.0 * u, 1.5 * u, alpha(hell, 0.65));
        self.ui.text("IN OPENSNAKE", c1.x + c1.w * 0.5, c1.y + 20.0 * u, 11.0, rgb(255, 142, 98), Align::Center, true);
        let stage1 = Rect::new(c1.x + 14.0 * u, c1.y + 34.0 * u, c1.w - 28.0 * u, (card_h - 104.0 * u).max(76.0 * u));
        rounded(stage1, 10.0 * u, rgb(14, 18, 26));
        if let Some(sk) = catalog().skin("voom_slayer") {
            crate::render::skin_preview(sk, stage1, self.now_ms());
        }
        self.ui.text("VOOM Slayer Skin", c1.x + c1.w * 0.5, stage1.y + stage1.h + 22.0 * u, 17.0, INK, Align::Center, true);
        self.ui.text("Mythic Exclusive  +  1,500 SP", c1.x + c1.w * 0.5, stage1.y + stage1.h + 44.0 * u, 12.5, C_GOLD, Align::Center, true);

        // Right card: VOOM reward (OPENSNAKE VIPER armor emblem + 1 Supply Crate)
        let c2 = Rect::new(c1.x + card_w + gap, card_y, card_w, card_h);
        rounded(c2, 14.0 * u, rgb(20, 30, 28));
        rounded_outline(c2, 14.0 * u, 1.5 * u, alpha(viper, 0.65));
        self.ui.text("IN VOOM", c2.x + c2.w * 0.5, c2.y + 20.0 * u, 11.0, rgb(104, 255, 158), Align::Center, true);
        let stage2 = Rect::new(c2.x + 14.0 * u, c2.y + 34.0 * u, c2.w - 28.0 * u, (card_h - 104.0 * u).max(76.0 * u));
        rounded(stage2, 10.0 * u, rgb(11, 20, 17));
        // Stylized Viper Space Marine helmet emblem
        let hx = stage2.x + stage2.w * 0.5;
        let hy = stage2.y + stage2.h * 0.52;
        let hs = (stage2.h * 0.36).min(38.0 * u);
        glow(hx, hy, hs * 1.9, viper, 0.32 + 0.12 * pulse);
        // Shoulders
        rounded(Rect::new(hx - hs * 1.45, hy + hs * 0.48, hs * 2.9, hs * 0.62), hs * 0.25, rgb(18, 124, 54));
        // Helmet shell & viper crest
        draw_circle(hx, hy - hs * 0.05, hs * 0.92, rgb(28, 214, 92));
        draw_circle_lines(hx, hy - hs * 0.05, hs * 0.92, 2.0 * u, rgb(184, 255, 96));
        draw_triangle(vec2(hx - hs * 0.34, hy - hs * 0.72), vec2(hx + hs * 0.34, hy - hs * 0.72),
                      vec2(hx, hy - hs * 1.16), rgb(184, 255, 96));
        // Dark steel brow + glowing neon-lime tactical visor
        rounded(Rect::new(hx - hs * 0.72, hy - hs * 0.28, hs * 1.44, hs * 0.48), hs * 0.14, rgb(14, 26, 20));
        rounded(Rect::new(hx - hs * 0.58, hy - hs * 0.18, hs * 1.16, hs * 0.26), hs * 0.09, rgb(172, 255, 86));
        rounded(Rect::new(hx - hs * 0.46, hy - hs * 0.14, hs * 0.48, hs * 0.09), hs * 0.04, alpha(WHITE, 0.75));
        // Chin vent guard
        rounded(Rect::new(hx - hs * 0.42, hy + hs * 0.26, hs * 0.84, hs * 0.30), hs * 0.10, rgb(24, 38, 32));
        self.ui.text("OPENSNAKE VIPER Armor", c2.x + c2.w * 0.5, stage2.y + stage2.h + 22.0 * u, 17.0, INK, Align::Center, true);
        self.ui.text("Legendary Exclusive  +  1 Crate", c2.x + c2.w * 0.5, stage2.y + stage2.h + 44.0 * u, 12.5, rgb(92, 255, 148), Align::Center, true);

        // Action buttons
        let by = r.y + r.h - 60.0 * u;
        let bh_btn = 42.0 * u;
        let b1_w = 216.0 * u;
        let b2_w = 196.0 * u;
        let b3_w = 126.0 * u;
        let bgap = 12.0 * u;
        let total_w = b1_w + b2_w + b3_w + bgap * 2.0;
        let bx = r.x + (r.w - total_w) * 0.5;

        if self.ui.button("Link VOOM Account", Rect::new(bx, by, b1_w, bh_btn), Style::Primary) {
            self.show_voom_promo = false;
            self.settings.seen_voom_promo = true;
            self.settings.save();
            self.tabs.insert(Screen::Profile, 3);
            self.go(Screen::Profile);
        }
        if self.ui.button("Play VOOM", Rect::new(bx + b1_w + bgap, by, b2_w, bh_btn), Style::Gold) {
            crate::net::open_url("https://voom.charliekulak.com");
            self.ui.toast("Opening voom.charliekulak.com — create an account & link it in Profile!", ACCENT);
        }
        if self.ui.button("Maybe Later", Rect::new(bx + b1_w + b2_w + bgap * 2.0, by, b3_w, bh_btn), Style::Ghost)
            || self.ui.hotkey(KeyCode::Escape)
        {
            self.show_voom_promo = false;
            self.settings.seen_voom_promo = true;
            self.settings.save();
        }
    }

    fn overlays(&mut self) {
        if self.draft.is_some() {
            if self.screen == Screen::Speedrun {
                self.create_popup();
            } else {
                self.draft = None;
            }
        }
        if self.reveal.is_none() && !self.reveal_queue.is_empty() {
            let d = self.reveal_queue.remove(0);
            let item = d["item"].as_str().unwrap_or("").to_string();
            let crate_id = d["crate"].as_str().unwrap_or("").to_string();
            let reel = crate::screens_shop::make_reel(&item, &crate_id);
            self.reveal = Some(Reveal { data: d, started: self.ui.time, reel, crate_id });
        }
        if self.reveal.is_some() {
            crate::screens_shop::draw_reveal(self);
        }
        if self.show_voom_promo {
            self.voom_promo_popup();
        } else {
            self.whats_new_popup();
        }
        self.presence_popup();
        let invite = self.online.invite.clone();
        if let Some((m, _)) = invite {
            if !matches!(self.screen, Screen::Versus | Screen::Play | Screen::Duel) {
                let u = self.ui.u;
                let r = Rect::new(self.ui.w - 380.0 * u, 84.0 * u, 360.0 * u, 120.0 * u);
                self.ui.card(r);
                draw_icon("users", r.x + 34.0 * u, r.y + 38.0 * u, 28.0 * u, C_BLUE);
                self.ui.text(&format!("{} invited you", m["from"].as_str().unwrap_or("A friend")), r.x + 60.0 * u, r.y + 32.0 * u, 18.0, INK, Align::Left, true);
                self.ui.text(m["match"].as_str().unwrap_or(""), r.x + 60.0 * u, r.y + 56.0 * u, 14.0, MUTED, Align::Left, false);
                if self.ui.button("Join", Rect::new(r.x + 16.0 * u, r.y + 74.0 * u, 160.0 * u, 36.0 * u), Style::Primary) {
                    let code = m["code"].as_str().unwrap_or("").to_string();
                    self.online.send(json!({"t": "join", "code": code}));
                    self.online.invite = None;
                    self.go(Screen::Lobby);
                }
                if self.ui.button("Not now", Rect::new(r.x + 184.0 * u, r.y + 74.0 * u, 160.0 * u, 36.0 * u), Style::Secondary) {
                    self.online.invite = None;
                }
            }
        }
    }
}

pub fn draw_fruit_icon(x: f32, y: f32, size: f32) {
    crate::render::draw_fruit("apple", vec2(x, y), size * 0.45);
}

pub fn iso_now() -> String {
    let secs = (crate::net::now_ms() / 1000.0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil date from days since 1970 (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}
