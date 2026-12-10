//! OpenSnake Grand Casino: Multi-asset wagering (SP, Savings, Skins/Packs, Stocks),
//! Multiplayer Card Lobbies (Texas Hold'em Poker, Multiplayer Blackjack, 3-Card Asset Showdown),
//! Solo Blackjack, Snake Slots, European Roulette, Venom Mines, Snake Crash, Serpent Plinko,
//! and Stats / Live Feed. All virtual snake points & items — no real money.

use crate::app::{App, Screen};
use crate::cosmetics::{catalog, format_points};
use crate::online::Req;
use crate::render::draw_fruit;
use crate::screens_shop::item_art;
use crate::ui::*;
use macroquad::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct CasinoState {
    pub wager_points: String,
    pub wager_savings: String,
    pub wager_items: Vec<String>,
    pub wager_stocks: HashMap<String, i64>,
    pub lobby_game: usize, // 0=poker, 1=blackjack, 2=showdown
    pub lobby_name: String,
    pub lobby_min: String,
    pub lobby_bots: i32,
    pub lobby_raise: String,
    pub roul_bet: usize,
    pub roul_num: i32,
    pub orig_tab: usize, // 0=mines, 1=crash, 2=plinko
    pub mines_count: i32,
    pub crash_auto: String,
    pub plinko_rows: usize, // 0=8, 1=12
    pub plinko_risk: usize, // 0=low, 1=med, 2=high
    pub last_lobby_poll: f64,
    pub last_crash_poll: f64,
}

impl Default for CasinoState {
    fn default() -> Self {
        Self {
            wager_points: "100".into(),
            wager_savings: "0".into(),
            wager_items: Vec::new(),
            wager_stocks: HashMap::new(),
            lobby_game: 0,
            lobby_name: String::new(),
            lobby_min: "100".into(),
            lobby_bots: 2,
            lobby_raise: "200".into(),
            roul_bet: 0,
            roul_num: 7,
            orig_tab: 0,
            mines_count: 3,
            crash_auto: String::new(),
            plinko_rows: 0,
            plinko_risk: 1,
            last_lobby_poll: 0.0,
            last_crash_poll: 0.0,
        }
    }
}

fn parse_pos(s: &str) -> i64 {
    let clean: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    clean.parse::<i64>().unwrap_or(0).max(0)
}

const FELT_DARK: Color = rgb(9, 50, 31);
const FELT_MID: Color = rgb(15, 78, 48);
const FELT_WOOD: Color = rgb(78, 36, 18);
const FELT_RAIL: Color = rgb(212, 168, 67);
const CASINO_PANEL: Color = rgb(58, 18, 29);
const CASINO_DEEP: Color = rgb(24, 7, 13);
const CASINO_GOLD: Color = rgb(228, 180, 68);

const ROUL_BETS: &[(&str, &str, &str, Color)] = &[
    ("red", "Red", "2x", rgb(210, 46, 56)),
    ("black", "Black", "2x", rgb(34, 42, 56)),
    ("even", "Even", "2x", rgb(56, 86, 130)),
    ("odd", "Odd", "2x", rgb(56, 86, 130)),
    ("low", "1-18", "2x", rgb(68, 78, 120)),
    ("high", "19-36", "2x", rgb(68, 78, 120)),
    ("dozen1", "1st 12", "3x", rgb(110, 74, 150)),
    ("dozen2", "2nd 12", "3x", rgb(110, 74, 150)),
    ("dozen3", "3rd 12", "3x", rgb(110, 74, 150)),
    ("green", "Zero (0)", "36x", rgb(22, 163, 74)),
    ("number", "Number #", "36x", rgb(217, 119, 6)),
];

const ROUL_WHEEL: [i32; 37] = [
    0, 32, 15, 19, 4, 21, 2, 25, 17, 34, 6, 27, 13, 36, 11, 30, 8, 23, 10,
    5, 24, 16, 33, 1, 20, 14, 31, 9, 22, 18, 29, 7, 28, 12, 35, 3, 26,
];

fn is_roul_red(n: i32) -> bool {
    matches!(n, 1 | 3 | 5 | 7 | 9 | 12 | 14 | 16 | 18 | 19 | 21 | 23 | 25 | 27 | 30 | 32 | 34 | 36)
}

fn draw_chip_stack(cx: f32, cy: f32, r: f32, col: Color, count: usize) {
    for i in 0..count {
        let y = cy - i as f32 * (r * 0.28);
        draw_ellipse(cx, y + r * 0.14, r, r * 0.56, 0.0, darken(col, 0.4));
        draw_ellipse(cx, y, r, r * 0.56, 0.0, col);
        draw_ellipse_lines(cx, y, r * 0.72, r * 0.38, 0.0, 1.4, alpha(WHITE, 0.55));
    }
}

fn draw_felt(r: Rect, u: f32) {
    // Mahogany rail + gold brass inlay + lush emerald baize felt + decorative curved betting line & chips
    rounded(r, 20.0 * u, FELT_WOOD);
    rounded_outline(r, 20.0 * u, 2.5 * u, FELT_RAIL);
    let inner = Rect::new(r.x + 8.0 * u, r.y + 8.0 * u, r.w - 16.0 * u, r.h - 16.0 * u);
    rounded(inner, 14.0 * u, FELT_DARK);
    let baize = Rect::new(inner.x + 5.0 * u, inner.y + 5.0 * u, inner.w - 10.0 * u, inner.h - 10.0 * u);
    rounded(baize, 11.0 * u, FELT_MID);
    rounded_outline(baize, 11.0 * u, 1.5 * u, alpha(CASINO_GOLD, 0.32));
    // Soft overhead table lamp glow
    glow(r.x + r.w * 0.5, r.y + r.h * 0.36, r.w * 0.42, rgb(74, 222, 128), 0.22);
    // Decorative gold betting arc
    let arc_cx = r.x + r.w * 0.5;
    let arc_cy = r.y + 22.0 * u;
    let arc_rx = (r.w * 0.38).min(240.0 * u);
    let arc_ry = (r.h * 0.28).min(130.0 * u);
    let segs = 28;
    for i in 0..segs {
        let a0 = 0.22 + (i as f32 / segs as f32) * (std::f32::consts::PI - 0.44);
        let a1 = 0.22 + ((i + 1) as f32 / segs as f32) * (std::f32::consts::PI - 0.44);
        draw_line(
            arc_cx + a0.cos() * arc_rx,
            arc_cy + a0.sin() * arc_ry,
            arc_cx + a1.cos() * arc_rx,
            arc_cy + a1.sin() * arc_ry,
            1.4 * u,
            alpha(CASINO_GOLD, 0.22),
        );
    }
    // Corner poker chip stacks
    draw_chip_stack(r.x + 28.0 * u, r.y + r.h - 24.0 * u, 11.0 * u, rgb(220, 38, 38), 4);
    draw_chip_stack(r.x + 48.0 * u, r.y + r.h - 20.0 * u, 11.0 * u, CASINO_GOLD, 3);
    draw_chip_stack(r.x + r.w - 28.0 * u, r.y + r.h - 24.0 * u, 11.0 * u, rgb(37, 99, 235), 4);
}

fn draw_suit(suit: char, cx: f32, cy: f32, sz: f32, col: Color) {
    match suit {
        'D' => {
            draw_poly(cx, cy, 4, sz, 0.0, col);
        }
        'H' => {
            let r = sz * 0.44;
            draw_circle(cx - r * 0.85, cy - r * 0.35, r, col);
            draw_circle(cx + r * 0.85, cy - r * 0.35, r, col);
            draw_triangle(
                vec2(cx - sz * 0.82, cy - r * 0.1),
                vec2(cx + sz * 0.82, cy - r * 0.1),
                vec2(cx, cy + sz * 0.92),
                col,
            );
        }
        'S' => {
            let r = sz * 0.40;
            draw_triangle(
                vec2(cx, cy - sz * 0.92),
                vec2(cx - sz * 0.78, cy + r * 0.15),
                vec2(cx + sz * 0.78, cy + r * 0.15),
                col,
            );
            draw_circle(cx - r * 0.82, cy + r * 0.22, r, col);
            draw_circle(cx + r * 0.82, cy + r * 0.22, r, col);
            draw_triangle(
                vec2(cx, cy + r * 0.1),
                vec2(cx - sz * 0.38, cy + sz * 0.88),
                vec2(cx + sz * 0.38, cy + sz * 0.88),
                col,
            );
        }
        _ => {
            // Club
            let r = sz * 0.38;
            draw_circle(cx, cy - r * 0.95, r, col);
            draw_circle(cx - r * 0.92, cy + r * 0.18, r, col);
            draw_circle(cx + r * 0.92, cy + r * 0.18, r, col);
            draw_triangle(
                vec2(cx, cy),
                vec2(cx - sz * 0.34, cy + sz * 0.88),
                vec2(cx + sz * 0.34, cy + sz * 0.88),
                col,
            );
        }
    }
}

fn draw_playing_card(ui: &mut Ui, card: &str, r: Rect) {
    let u = ui.u;
    let rad = 8.0 * u;
    rounded(Rect::new(r.x + 2.0 * u, r.y + 3.0 * u, r.w, r.h), rad, alpha(BLACK, 0.35));
    if card == "??" || card.len() < 2 {
        rounded(r, rad, rgb(45, 42, 118));
        rounded_outline(r, rad, 2.0 * u, rgb(129, 140, 248));
        let inner = Rect::new(r.x + 5.0 * u, r.y + 5.0 * u, r.w - 10.0 * u, r.h - 10.0 * u);
        rounded_outline(inner, 5.0 * u, 1.5 * u, alpha(C_GOLD, 0.65));
        draw_poly(r.x + r.w * 0.5, r.y + r.h * 0.5, 4, r.w * 0.22, 0.0, alpha(C_GOLD, 0.8));
        return;
    }
    let chs: Vec<char> = card.chars().collect();
    let rank_s = if chs[0] == 'T' { "10".to_string() } else { chs[0].to_string() };
    let suit = chs[1];
    let col = if suit == 'H' || suit == 'D' { rgb(215, 38, 56) } else { rgb(20, 28, 42) };
    rounded(r, rad, rgb(248, 250, 252));
    rounded_outline(r, rad, 1.6 * u, rgb(203, 213, 225));
    let fs = (r.w * 0.34 / u).clamp(11.0, 20.0);
    ui.text(&rank_s, r.x + 6.0 * u, r.y + 6.0 * u + fs * 0.45 * u, fs, col, Align::Left, true);
    draw_suit(suit, r.x + r.w * 0.5, r.y + r.h * 0.56, r.w * 0.24, col);
}

fn draw_slot_symbol(ui: &mut Ui, sym: &str, r: Rect) {
    let u = ui.u;
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.44;
    let sz = r.w.min(r.h) * 0.32;
    let (label, col) = match sym {
        "apple" => {
            draw_fruit("apple", vec2(cx, cy), sz * 1.15);
            ("APPLE", C_GOLD)
        }
        "crown" => {
            draw_icon("crown", cx, cy, sz * 1.4, rgb(251, 146, 60));
            ("CROWN", rgb(251, 146, 60))
        }
        "diamond" => {
            draw_poly(cx, cy, 4, sz * 1.05, 0.0, rgb(56, 189, 248));
            draw_poly(cx, cy, 4, sz * 0.55, 0.0, WHITE);
            ("GEM", rgb(56, 189, 248))
        }
        "wild" => {
            draw_circle(cx, cy, sz * 0.95, alpha(C_PURPLE, 0.32));
            star(cx, cy, sz * 0.95, sz * 0.45, C_PURPLE);
            ("WILD", C_PURPLE)
        }
        "portal" => {
            draw_circle_lines(cx, cy, sz * 0.92, 3.5 * u, rgb(129, 140, 248));
            draw_circle_lines(cx, cy, sz * 0.55, 2.5 * u, C_BLUE);
            draw_circle(cx, cy, sz * 0.25, WHITE);
            ("PORTAL", rgb(129, 140, 248))
        }
        "cherry" => {
            draw_fruit("cherry", vec2(cx, cy), sz * 1.15);
            ("BERRY", C_RED)
        }
        "key" => {
            draw_circle_lines(cx - sz * 0.32, cy, sz * 0.4, 3.0 * u, ACCENT);
            draw_line(cx + sz * 0.06, cy, cx + sz * 0.85, cy, 3.0 * u, ACCENT);
            draw_line(cx + sz * 0.6, cy, cx + sz * 0.6, cy + sz * 0.35, 3.0 * u, ACCENT);
            ("KEY", ACCENT)
        }
        _ => {
            draw_poly(cx, cy, 5, sz * 0.85, -0.3, rgb(74, 222, 128));
            ("LEAF", rgb(74, 222, 128))
        }
    };
    ui.text(label, cx, r.y + r.h - 14.0 * u, 11.0, col, Align::Center, true);
}

impl App {
    fn build_casino_wager(&self) -> (Value, i64) {
        let pts = parse_pos(&self.casino_ui.wager_points);
        let sav = parse_pos(&self.casino_ui.wager_savings);
        let mut total = pts + sav;

        let mut stock_map = serde_json::Map::new();
        let assets = self.online.casino.as_ref().and_then(|c| c.get("assets"));
        for it in &self.casino_ui.wager_items {
            let v = assets
                .and_then(|a| a["items"].as_array())
                .and_then(|arr| arr.iter().find(|x| x["id"].as_str() == Some(it.as_str())))
                .and_then(|x| x["value"].as_i64())
                .unwrap_or_else(|| crate::screens_jackpot::item_value(it));
            total += v;
        }
        for (sym, &qty) in &self.casino_ui.wager_stocks {
            if qty > 0 {
                stock_map.insert(sym.clone(), json!(qty));
                let px = assets
                    .and_then(|a| a["stock_prices"][sym].as_i64())
                    .unwrap_or(100);
                total += qty * px;
            }
        }
        let w = json!({
            "points": pts,
            "savings": sav,
            "items": self.casino_ui.wager_items,
            "stocks": Value::Object(stock_map),
        });
        (w, total)
    }

    pub fn casino_screen(&mut self) {
        let area = self.page("Grand Casino", "casino");
        let u = self.ui.u;
        let now = get_time();
        let tab = self.tab(Screen::Casino);

        if self.online.casino.is_none() && !self.online.is_busy(&Req::Casino) {
            self.online.get("/api/casino", Req::Casino);
        }

        // Poll active multiplayer lobby every 2.0s as a fallback alongside live WebSocket push
        if let Some(lid) = self.online.casino_lobby.as_ref().and_then(|l| l["id"].as_str()).map(|s| s.to_string()) {
            if now - self.casino_ui.last_lobby_poll > 2.0 && !self.online.is_busy(&Req::CasinoLobby) {
                self.casino_ui.last_lobby_poll = now;
                self.online.get(&format!("/api/casino/lobbies/{lid}"), Req::CasinoLobby);
            }
        }
        // Poll active Snake Crash every 0.45s so crashes / auto-cashouts settle immediately
        if self.online.casino_crash.as_ref().is_some_and(|c| c["active"] == true) {
            if now - self.casino_ui.last_crash_poll > 0.45 && !self.online.is_busy(&Req::CasinoCrash) {
                self.casino_ui.last_crash_poll = now;
                self.online.get("/api/casino/crash/status", Req::CasinoCrash);
            }
        }

        // Top tab bar + refresh
        let ref_w = 96.0 * u;
        let tab_r = Rect::new(area.x, area.y, (area.w - ref_w - 10.0 * u).max(200.0 * u), 42.0 * u);
        if let Some(t) = self.ui.tabs(
            &["Card Lobbies", "Blackjack", "Slots", "Roulette", "Originals", "Stats & Feed"],
            tab,
            tab_r,
        ) {
            self.set_tab(Screen::Casino, t);
        }
        let ref_r = Rect::new(area.x + area.w - ref_w, area.y + 3.0 * u, ref_w, 36.0 * u);
        if self.ui.button("Refresh", ref_r, Style::Secondary) {
            self.online.get("/api/casino", Req::Casino);
            if let Some(lid) = self.online.casino_lobby.as_ref().and_then(|l| l["id"].as_str()).map(|s| s.to_string()) {
                self.online.get(&format!("/api/casino/lobbies/{lid}"), Req::CasinoLobby);
            }
        }

        let body = Rect::new(area.x, area.y + 54.0 * u, area.w, area.h - 54.0 * u);
        if tab == 5 {
            self.casino_stats_tab(body);
            return;
        }
        if !self.online.logged_in() {
            if self.empty_state(
                body,
                "casino",
                "OpenSnake Grand Casino",
                "Log in to play Texas Hold'em Poker, Blackjack, 3-Card Showdown lobbies, Slots, Roulette, Venom Mines, Snake Crash, and Plinko — wagering Snake Points, Savings, Skins, or Stocks!",
                Some("Log in"),
            ) {
                self.go(Screen::Profile);
            }
            return;
        }

        // Two-column layout: left Multi-Asset Wager Builder, right Game Floor
        let wide = body.w > 780.0 * u;
        let gap = 14.0 * u;
        let left_w = if wide { (body.w * 0.30).clamp(250.0 * u, 330.0 * u) } else { body.w };
        let left = Rect::new(body.x, body.y, left_w, if wide { body.h } else { 240.0 * u });
        let right = if wide {
            Rect::new(body.x + left_w + gap, body.y, body.w - left_w - gap, body.h)
        } else {
            Rect::new(body.x, left.y + left.h + gap, body.w, (body.h - left.h - gap).max(260.0 * u))
        };

        self.casino_wager_panel(left);
        match tab {
            0 => self.casino_lobbies_tab(right),
            1 => self.casino_blackjack_tab(right),
            2 => self.casino_slots_tab(right),
            3 => self.casino_roulette_tab(right),
            _ => self.casino_originals_tab(right),
        }
    }

    // ---- Reusable Multi-Asset Wager Builder ------------------------------------------

    fn casino_wager_panel(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        let pad = 14.0 * u;
        let inner = Rect::new(r.x + pad, r.y + pad, r.w - pad * 2.0, r.h - pad * 2.0);
        let assets = self.online.casino.as_ref().and_then(|c| c.get("assets")).cloned();
        let wallet = assets.as_ref().and_then(|a| a["wallet"].as_i64()).unwrap_or_else(|| self.online.points());
        let savings = assets.as_ref().and_then(|a| a["savings"].as_i64()).unwrap_or(0);
        let owned_items = assets.as_ref().and_then(|a| a["items"].as_array()).cloned().unwrap_or_default();
        let owned_stocks = assets.as_ref().and_then(|a| a["stocks"].as_array()).cloned().unwrap_or_default();

        // Keep selected items/stocks valid against owned inventory
        let item_max: HashMap<String, usize> = owned_items
            .iter()
            .filter_map(|x| Some((x["id"].as_str()?.to_string(), x["qty"].as_u64()? as usize)))
            .collect();
        let mut seen: HashMap<String, usize> = HashMap::new();
        self.casino_ui.wager_items.retain(|it| {
            let lim = item_max.get(it).copied().unwrap_or(0);
            let e = seen.entry(it.clone()).or_insert(0);
            if *e < lim {
                *e += 1;
                true
            } else {
                false
            }
        });
        let stock_max: HashMap<String, i64> = owned_stocks
            .iter()
            .filter_map(|x| Some((x["symbol"].as_str()?.to_string(), x["shares"].as_i64()?)))
            .collect();
        self.casino_ui.wager_stocks.retain(|sym, qty| {
            let lim = stock_max.get(sym).copied().unwrap_or(0);
            if *qty > lim {
                *qty = lim;
            }
            *qty > 0
        });

        let (_, total_val) = self.build_casino_wager();

        // Header + Total Stake Pill (Cashier Cage)
        self.ui.text("Cashier · Multi-Asset Wager", inner.x, inner.y + 12.0 * u, 16.5, CASINO_GOLD, Align::Left, true);
        let badge = Rect::new(inner.x, inner.y + 28.0 * u, inner.w, 42.0 * u);
        rounded(badge, 10.0 * u, mix(CASINO_PANEL, CASINO_GOLD, 0.16));
        rounded_outline(badge, 10.0 * u, 1.5 * u, alpha(CASINO_GOLD, 0.72));
        self.ui.text("TOTAL STAKE", badge.x + 10.0 * u, badge.y + 15.0 * u, 10.0, MUTED, Align::Left, true);
        self.ui.text(&format!("{} SP", format_points(total_val)), badge.x + 10.0 * u, badge.y + 31.0 * u, 16.0, C_GOLD, Align::Left, true);
        if self.ui.button("Clear", Rect::new(badge.x + badge.w - 64.0 * u, badge.y + 7.0 * u, 56.0 * u, 28.0 * u), Style::Ghost) {
            self.casino_ui.wager_points = "0".into();
            self.casino_ui.wager_savings = "0".into();
            self.casino_ui.wager_items.clear();
            self.casino_ui.wager_stocks.clear();
        }

        let scroll_r = Rect::new(inner.x, badge.y + badge.h + 10.0 * u, inner.w, (inner.h - 86.0 * u).max(80.0 * u));
        let item_rows = owned_items.len().div_ceil(2) as f32;
        let content_h = 260.0 * u + item_rows * 56.0 * u + owned_stocks.len() as f32 * 40.0 * u + 40.0 * u;
        let off = self.ui.begin_scroll("casino_wager", scroll_r, content_h);
        let x = scroll_r.x;
        let w = scroll_r.w - 10.0 * u;
        let mut y = scroll_r.y - off;

        // 1. Wallet SP
        self.ui.text(&format!("Wallet SP ({})", format_points(wallet)), x, y + 10.0 * u, 12.0, MUTED, Align::Left, true);
        y += 20.0 * u;
        self.ui.text_input("cw_pts", &mut self.casino_ui.wager_points, Rect::new(x, y, w, 34.0 * u), "0", false, 10);
        y += 40.0 * u;
        let qvals = [("100", 100), ("500", 500), ("2.5k", 2500), ("Half", wallet / 2)];
        let bw = (w - 18.0 * u) / 4.0;
        for (i, (lbl, val)) in qvals.iter().enumerate() {
            let br = Rect::new(x + i as f32 * (bw + 6.0 * u), y, bw, 26.0 * u);
            if self.ui.button(lbl, br, Style::Secondary) {
                self.casino_ui.wager_points = (*val).max(0).to_string();
            }
        }
        y += 36.0 * u;

        // 2. Bank Savings SP
        self.ui.text(&format!("Bank Savings ({})", format_points(savings)), x, y + 10.0 * u, 12.0, MUTED, Align::Left, true);
        y += 20.0 * u;
        self.ui.text_input("cw_sav", &mut self.casino_ui.wager_savings, Rect::new(x, y, w, 34.0 * u), "0", false, 10);
        y += 44.0 * u;

        // 3. Bank Stocks
        self.ui.text("Bank Stocks (live price)", x, y + 10.0 * u, 12.0, MUTED, Align::Left, true);
        y += 22.0 * u;
        if owned_stocks.is_empty() {
            self.ui.text("No stocks owned (buy in Bank).", x, y + 10.0 * u, 11.5, FAINT, Align::Left, false);
            y += 26.0 * u;
        } else {
            for st in &owned_stocks {
                let sym = st["symbol"].as_str().unwrap_or("").to_string();
                let own = st["shares"].as_i64().unwrap_or(0);
                let px = st["price"].as_i64().unwrap_or(0);
                let cur = *self.casino_ui.wager_stocks.get(&sym).unwrap_or(&0);
                let row_r = Rect::new(x, y, w, 34.0 * u);
                rounded(row_r, 8.0 * u, if cur > 0 { mix(CASINO_PANEL, CASINO_GOLD, 0.25) } else { CASINO_PANEL });
                self.ui.text(&format!("{sym} ({own} @ {px})"), row_r.x + 8.0 * u, row_r.y + 17.0 * u, 12.0, INK, Align::Left, true);
                let minus_r = Rect::new(row_r.x + row_r.w - 80.0 * u, row_r.y + 4.0 * u, 24.0 * u, 26.0 * u);
                let plus_r = Rect::new(row_r.x + row_r.w - 28.0 * u, row_r.y + 4.0 * u, 24.0 * u, 26.0 * u);
                if self.ui.button("-", minus_r, Style::Secondary) && cur > 0 {
                    if cur <= 1 {
                        self.casino_ui.wager_stocks.remove(&sym);
                    } else {
                        self.casino_ui.wager_stocks.insert(sym.clone(), cur - 1);
                    }
                }
                self.ui.text(&format!("{cur}"), row_r.x + row_r.w - 42.0 * u, row_r.y + 17.0 * u, 13.0, C_GOLD, Align::Center, true);
                if self.ui.button("+", plus_r, Style::Secondary) && cur < own {
                    self.casino_ui.wager_stocks.insert(sym.clone(), cur + 1);
                }
                y += 40.0 * u;
            }
        }
        y += 6.0 * u;

        // 4. Tradeable Skins & Packs
        self.ui.text(&format!("Skins & Packs ({}/8 picked)", self.casino_ui.wager_items.len()), x, y + 10.0 * u, 12.0, MUTED, Align::Left, true);
        y += 22.0 * u;
        if owned_items.is_empty() {
            self.ui.text("No tradeable skins/packs owned.", x, y + 10.0 * u, 11.5, FAINT, Align::Left, false);
        } else {
            let cw = (w - 8.0 * u) / 2.0;
            for (i, it) in owned_items.iter().enumerate() {
                let id = it["id"].as_str().unwrap_or("").to_string();
                let qty = it["qty"].as_u64().unwrap_or(0) as usize;
                let val = it["value"].as_i64().unwrap_or(0);
                let picked = self.casino_ui.wager_items.iter().filter(|s| *s == &id).count();
                let cx = x + (i % 2) as f32 * (cw + 8.0 * u);
                let cy = y + (i / 2) as f32 * 56.0 * u;
                let ir = Rect::new(cx, cy, cw, 50.0 * u);
                if self.ui.visible(ir) {
                    rounded(ir, 9.0 * u, if picked > 0 { mix(CASINO_PANEL, CASINO_GOLD, 0.25) } else { CASINO_PANEL });
                    if picked > 0 {
                        rounded_outline(ir, 9.0 * u, 1.5 * u, CASINO_GOLD);
                    }
                    item_art(&id, Rect::new(ir.x + 6.0 * u, ir.y + 7.0 * u, 36.0 * u, 36.0 * u), self.ui.time);
                    let nm = catalog().item_name(&id);
                    let short = self.ui.fit(&nm, 11.5, true, ir.w - 48.0 * u);
                    self.ui.text(&short, ir.x + 46.0 * u, ir.y + 17.0 * u, 11.5, INK, Align::Left, true);
                    let sub = if picked > 0 { format!("{} · x{picked}", format_points(val)) } else { format_points(val) };
                    self.ui.text(&sub, ir.x + 46.0 * u, ir.y + 34.0 * u, 10.5, if picked > 0 { C_GOLD } else { MUTED }, Align::Left, false);
                    if self.ui.pressed(ir) {
                        if picked < qty && self.casino_ui.wager_items.len() < 8 {
                            self.casino_ui.wager_items.push(id);
                        } else {
                            self.casino_ui.wager_items.retain(|s| s != &id);
                        }
                    }
                }
            }
        }
        self.ui.end_scroll();
    }

    // ---- Tab 0: Multiplayer Card Game Lobbies ----------------------------------------

    fn casino_lobbies_tab(&mut self, r: Rect) {
        if let Some(lob) = self.online.casino_lobby.clone() {
            self.casino_active_lobby(r, &lob);
            return;
        }
        let u = self.ui.u;
        self.ui.card(r);
        let pad = 16.0 * u;
        let x = r.x + pad;
        let w = r.w - pad * 2.0;
        let mut y = r.y + pad;

        self.ui.text("Multiplayer Card Lobbies", x, y + 12.0 * u, 20.0, INK, Align::Left, true);
        self.ui.text("Create a table (with friends or AI bots) and buy in with SP, Skins, or Stocks!", x, y + 34.0 * u, 13.0, MUTED, Align::Left, false);
        y += 52.0 * u;

        // Create Lobby Box
        let create_r = Rect::new(x, y, w, 152.0 * u);
        rounded(create_r, 12.0 * u, CASINO_PANEL);
        rounded_outline(create_r, 12.0 * u, 1.2 * u, alpha(CASINO_GOLD, 0.4));
        let gx = create_r.x + 12.0 * u;
        let gw = create_r.w - 24.0 * u;
        let mut gy = create_r.y + 12.0 * u;

        let gnames = ["Texas Hold'em Poker", "Multiplayer Blackjack", "3-Card Asset Showdown"];
        let gids = ["poker", "blackjack", "showdown"];
        let bw = (gw - 16.0 * u) / 3.0;
        for (i, nm) in gnames.iter().enumerate() {
            if self.ui.chip(nm, self.casino_ui.lobby_game == i, Rect::new(gx + i as f32 * (bw + 8.0 * u), gy, bw, 34.0 * u), C_GOLD) {
                self.casino_ui.lobby_game = i;
            }
        }
        gy += 44.0 * u;

        let name_w = (gw * 0.42).max(120.0 * u);
        let min_w = (gw * 0.22).max(80.0 * u);
        let bot_w = (gw - name_w - min_w - 16.0 * u).max(100.0 * u);
        self.ui.text_input("cl_name", &mut self.casino_ui.lobby_name, Rect::new(gx, gy, name_w, 34.0 * u), "Table name (optional)", false, 32);
        self.ui.text_input("cl_min", &mut self.casino_ui.lobby_min, Rect::new(gx + name_w + 8.0 * u, gy, min_w, 34.0 * u), "Min bet", false, 8);
        self.casino_ui.lobby_bots = self.ui.stepper("cl_bots", self.casino_ui.lobby_bots, 0, 4, Rect::new(gx + name_w + min_w + 16.0 * u, gy, bot_w, 34.0 * u));
        self.ui.text(&format!("{} AI Bots", self.casino_ui.lobby_bots), gx + name_w + min_w + 16.0 * u + bot_w * 0.5, gy - 8.0 * u, 10.5, MUTED, Align::Center, false);
        gy += 46.0 * u;

        let (wager, stake_val) = self.build_casino_wager();
        let min_bet = parse_pos(&self.casino_ui.lobby_min).max(10);
        let btn_lbl = format!("Open {} Table (Buy-in / Bet: {} SP)", gnames[self.casino_ui.lobby_game], format_points(stake_val));
        if self.ui.button(&btn_lbl, Rect::new(gx, gy, gw, 38.0 * u), Style::Gold) {
            let body = json!({
                "game": gids[self.casino_ui.lobby_game],
                "name": self.casino_ui.lobby_name,
                "min_bet": min_bet,
                "bots": self.casino_ui.lobby_bots,
                "wager": if stake_val > 0 { wager } else { Value::Null },
            });
            self.online.post("/api/casino/lobbies", body, Req::CasinoLobby);
        }
        y += create_r.h + 16.0 * u;

        // Open Lobbies List
        self.ui.text("Open Tables", x, y + 10.0 * u, 15.0, INK, Align::Left, true);
        y += 24.0 * u;
        let list_r = Rect::new(x, y, w, (r.y + r.h - y - pad).max(80.0 * u));
        let lobbies = self.online.casino.as_ref().and_then(|c| c["lobbies"].as_array()).cloned().unwrap_or_default();
        if lobbies.is_empty() {
            self.ui.text("No public tables open right now — open one above!", list_r.x + list_r.w * 0.5, list_r.y + 42.0 * u, 14.0, MUTED, Align::Center, false);
            return;
        }
        let off = self.ui.begin_scroll("casino_lob_list", list_r, lobbies.len() as f32 * 64.0 * u);
        for (i, l) in lobbies.iter().enumerate() {
            let lr = Rect::new(list_r.x, list_r.y + i as f32 * 64.0 * u - off, list_r.w - 10.0 * u, 56.0 * u);
            if !self.ui.visible(lr) {
                continue;
            }
            rounded(lr, 10.0 * u, CASINO_PANEL);
            rounded_outline(lr, 10.0 * u, 1.0 * u, alpha(CASINO_GOLD, 0.35));
            let lid = l["id"].as_str().unwrap_or("").to_string();
            let nm = l["name"].as_str().unwrap_or("Table");
            let g = l["game"].as_str().unwrap_or("poker");
            let mb = l["min_bet"].as_i64().unwrap_or(100);
            let seated = l["seated"].as_i64().unwrap_or(0);
            let maxp = l["max_players"].as_i64().unwrap_or(6);
            let phase = l["phase"].as_str().unwrap_or("waiting");
            self.ui.text(&format!("{nm}  [{lid}]"), lr.x + 12.0 * u, lr.y + 20.0 * u, 15.0, INK, Align::Left, true);
            self.ui.text(&format!("{} · Min {} · {seated}/{maxp} seats · {phase}", g.to_uppercase(), format_points(mb)), lr.x + 12.0 * u, lr.y + 40.0 * u, 12.0, MUTED, Align::Left, false);
            let jr = Rect::new(lr.x + lr.w - 110.0 * u, lr.y + 10.0 * u, 98.0 * u, 36.0 * u);
            if self.ui.button("Join Table", jr, Style::Primary) {
                let (w2, sv) = self.build_casino_wager();
                let body = if sv > 0 { json!({"wager": w2}) } else { json!({}) };
                self.online.post(&format!("/api/casino/lobbies/{lid}/join"), body, Req::CasinoLobby);
            }
        }
        self.ui.end_scroll();
    }

    fn casino_active_lobby(&mut self, r: Rect, lob: &Value) {
        let u = self.ui.u;
        draw_felt(r, u);
        let pad = 16.0 * u;
        let x = r.x + pad;
        let w = r.w - pad * 2.0;
        let mut y = r.y + pad;

        let lid = lob["id"].as_str().unwrap_or("").to_string();
        let name = lob["name"].as_str().unwrap_or("Table");
        let game = lob["game"].as_str().unwrap_or("poker");
        let phase = lob["phase"].as_str().unwrap_or("waiting");
        let pot = lob["pot"].as_i64().unwrap_or(0);
        let min_bet = lob["min_bet"].as_i64().unwrap_or(100);
        let to_call = lob["to_call"].as_i64().unwrap_or(0);
        let min_raise = lob["min_raise"].as_i64().unwrap_or(min_bet);

        // Header bar
        self.ui.text(&format!("{name} ({})", game.to_uppercase()), x, y + 14.0 * u, 18.0, WHITE, Align::Left, true);
        self.ui.text(&format!("Code: {lid} · Phase: {phase} · Min: {}", format_points(min_bet)), x, y + 34.0 * u, 12.0, alpha(WHITE, 0.78), Align::Left, false);
        if self.ui.button("Cash Out & Leave", Rect::new(x + w - 150.0 * u, y + 2.0 * u, 150.0 * u, 34.0 * u), Style::Danger) {
            self.online.post(&format!("/api/casino/lobbies/{lid}/leave"), json!({}), Req::CasinoLobbyLeave);
        }
        y += 48.0 * u;

        // Center Table Info: Pot + Board or Dealer
        let center_h = 128.0 * u;
        let center_r = Rect::new(x, y, w, center_h);
        rounded(center_r, 12.0 * u, alpha(BLACK, 0.25));
        if game == "blackjack" {
            let dval = lob["dealer_value"].as_i64().unwrap_or(0);
            self.ui.text(&format!("DEALER ({dval})"), center_r.x + center_r.w * 0.5, center_r.y + 18.0 * u, 13.0, C_GOLD, Align::Center, true);
            let dcards = lob["dealer"].as_array().cloned().unwrap_or_default();
            let cw = 52.0 * u;
            let ch = 72.0 * u;
            let tw = dcards.len() as f32 * (cw + 8.0 * u) - 8.0 * u;
            let sx = center_r.x + (center_r.w - tw) * 0.5;
            for (i, c) in dcards.iter().enumerate() {
                draw_playing_card(&mut self.ui, c.as_str().unwrap_or("??"), Rect::new(sx + i as f32 * (cw + 8.0 * u), center_r.y + 30.0 * u, cw, ch));
            }
        } else {
            let pot_items = lob["pot_items"].as_array().map(|a| a.len()).unwrap_or(0);
            let pot_lbl = if pot_items > 0 {
                format!("POT: {} SP  +  {} SKIN(S)", format_points(pot), pot_items)
            } else {
                format!("POT: {} SP", format_points(pot))
            };
            self.ui.text(&pot_lbl, center_r.x + center_r.w * 0.5, center_r.y + 18.0 * u, 15.0, C_GOLD, Align::Center, true);
            let board = lob["board"].as_array().cloned().unwrap_or_default();
            if !board.is_empty() {
                let cw = 52.0 * u;
                let ch = 72.0 * u;
                let tw = board.len() as f32 * (cw + 8.0 * u) - 8.0 * u;
                let sx = center_r.x + (center_r.w - tw) * 0.5;
                for (i, c) in board.iter().enumerate() {
                    draw_playing_card(&mut self.ui, c.as_str().unwrap_or("??"), Rect::new(sx + i as f32 * (cw + 8.0 * u), center_r.y + 30.0 * u, cw, ch));
                }
            } else if let Some(sum) = lob["last_summary"].as_str().filter(|s| !s.is_empty()) {
                self.ui.text(sum, center_r.x + center_r.w * 0.5, center_r.y + 68.0 * u, 14.0, rgb(254, 240, 138), Align::Center, true);
            } else {
                self.ui.text("Ready to deal! Use the left Wager Panel to add SP, Skins, or Stocks.", center_r.x + center_r.w * 0.5, center_r.y + 68.0 * u, 13.0, alpha(WHITE, 0.75), Align::Center, false);
            }
        }
        if let Some(sum) = lob["last_summary"].as_str().filter(|s| !s.is_empty()) {
            if !lob["board"].as_array().is_none_or(|b| b.is_empty()) || game == "blackjack" {
                self.ui.text(sum, center_r.x + center_r.w * 0.5, center_r.y + center_h - 10.0 * u, 12.0, rgb(254, 240, 138), Align::Center, true);
            }
        }
        y += center_h + 12.0 * u;

        // Seats Grid
        let seats = lob["seats"].as_array().cloned().unwrap_or_default();
        let ctrl_h = 84.0 * u;
        let seats_h = (r.y + r.h - y - ctrl_h - pad).max(120.0 * u);
        let cols = if seats.len() <= 2 { 2 } else { 3 };
        let rows = seats.len().div_ceil(cols).max(1);
        let sw = (w - (cols as f32 - 1.0) * 10.0 * u) / cols as f32;
        let sh = ((seats_h - (rows as f32 - 1.0) * 10.0 * u) / rows as f32).clamp(112.0 * u, 165.0 * u);
        for (i, s) in seats.iter().enumerate() {
            let sx = x + (i % cols) as f32 * (sw + 10.0 * u);
            let sy = y + (i / cols) as f32 * (sh + 10.0 * u);
            let sr = Rect::new(sx, sy, sw, sh);
            let is_turn = s["is_turn"] == true;
            let is_me = s["is_me"] == true;
            let folded = s["folded"] == true;
            rounded(sr, 10.0 * u, alpha(if is_me { rgb(22, 46, 70) } else { rgb(14, 22, 34) }, if folded { 0.55 } else { 0.88 }));
            if is_turn {
                rounded_outline(sr, 10.0 * u, 2.5 * u, C_GOLD);
            } else if is_me {
                rounded_outline(sr, 10.0 * u, 1.5 * u, ACCENT);
            }
            let nm = s["name"].as_str().unwrap_or("?");
            let tag = if s["bot"] == true { " [BOT]" } else if is_me { " (YOU)" } else { "" };
            self.ui.text(&format!("{nm}{tag}"), sr.x + 10.0 * u, sr.y + 16.0 * u, 13.5, if is_turn { C_GOLD } else { INK }, Align::Left, true);
            let stat_str = if game == "poker" {
                format!("{} chips · {}", format_points(s["chips"].as_i64().unwrap_or(0)), s["last_action"].as_str().unwrap_or(""))
            } else {
                format!("Bet {} · {}", format_points(s["bet"].as_i64().unwrap_or(0)), s["last_action"].as_str().unwrap_or(""))
            };
            self.ui.text(&self.ui.fit(&stat_str, 11.0, false, sr.w - 18.0 * u), sr.x + 10.0 * u, sr.y + 32.0 * u, 11.0, MUTED, Align::Left, false);

            // Cards
            let cw = 36.0 * u;
            let ch = 50.0 * u;
            if game == "blackjack" {
                if let Some(hands) = s["hands"].as_array() {
                    let mut cx = sr.x + 10.0 * u;
                    for h in hands {
                        for c in h["cards"].as_array().into_iter().flatten() {
                            draw_playing_card(&mut self.ui, c.as_str().unwrap_or("??"), Rect::new(cx, sr.y + 42.0 * u, cw, ch));
                            cx += cw * 0.72;
                        }
                        cx += 16.0 * u;
                    }
                }
            } else if let Some(cards) = s["cards"].as_array() {
                for (ci, c) in cards.iter().enumerate() {
                    draw_playing_card(&mut self.ui, c.as_str().unwrap_or("??"), Rect::new(sr.x + 10.0 * u + ci as f32 * (cw + 5.0 * u), sr.y + 42.0 * u, cw, ch));
                }
            }
            let foot = s["outcome"].as_str().filter(|x| !x.is_empty()).or_else(|| s["hand_label"].as_str().filter(|x| !x.is_empty())).unwrap_or("");
            if !foot.is_empty() {
                self.ui.text(&self.ui.fit(foot, 11.5, true, sr.w - 16.0 * u), sr.x + 10.0 * u, sr.y + sr.h - 10.0 * u, 11.5, C_GOLD, Align::Left, true);
            }
        }

        // Bottom Action Controls
        let cy = r.y + r.h - ctrl_h;
        let ctrl_r = Rect::new(x, cy, w, ctrl_h - 10.0 * u);
        rounded(ctrl_r, 12.0 * u, alpha(BLACK, 0.35));
        let bx = ctrl_r.x + 12.0 * u;
        let by = ctrl_r.y + 18.0 * u;
        let bh = 38.0 * u;

        if phase == "waiting" {
            let (wager, sv) = self.build_casino_wager();
            if self.ui.button("Deal Hand", Rect::new(bx, by, 150.0 * u, bh), Style::Gold) {
                self.online.post(&format!("/api/casino/lobbies/{lid}/start"), json!({}), Req::CasinoLobby);
            }
            let b_lbl = if game == "poker" {
                format!("Add Chips ({} SP)", format_points(sv))
            } else {
                format!("Place Bet ({} SP)", format_points(sv))
            };
            if self.ui.button(&b_lbl, Rect::new(bx + 162.0 * u, by, 210.0 * u, bh), Style::Primary) {
                self.online.post(&format!("/api/casino/lobbies/{lid}/bet"), json!({"wager": wager}), Req::CasinoLobby);
            }
        } else if lob["my_turn"] == true {
            if game == "poker" {
                if self.ui.button("Fold", Rect::new(bx, by, 86.0 * u, bh), Style::Danger) {
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": "fold"}), Req::CasinoLobby);
                }
                let cc_lbl = if to_call > 0 { format!("Call {}", format_points(to_call)) } else { "Check".into() };
                if self.ui.button(&cc_lbl, Rect::new(bx + 94.0 * u, by, 120.0 * u, bh), Style::Secondary) {
                    let act = if to_call > 0 { "call" } else { "check" };
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": act}), Req::CasinoLobby);
                }
                self.ui.text_input("pk_raise", &mut self.casino_ui.lobby_raise, Rect::new(bx + 222.0 * u, by + 2.0 * u, 96.0 * u, 34.0 * u), "Raise", false, 8);
                let ramt = parse_pos(&self.casino_ui.lobby_raise).max(min_raise);
                if self.ui.button("Raise", Rect::new(bx + 324.0 * u, by, 96.0 * u, bh), Style::Gold) {
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": "raise", "amount": ramt}), Req::CasinoLobby);
                }
                if self.ui.button("All-In", Rect::new(bx + 428.0 * u, by, 92.0 * u, bh), Style::Primary) {
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": "allin"}), Req::CasinoLobby);
                }
            } else if game == "blackjack" {
                let acts = [("Hit", "hit", Style::Primary), ("Stand", "stand", Style::Gold), ("Double", "double", Style::Secondary), ("Split", "split", Style::Secondary)];
                for (i, (lbl, act, sty)) in acts.iter().enumerate() {
                    if self.ui.button(lbl, Rect::new(bx + i as f32 * 108.0 * u, by, 100.0 * u, bh), *sty) {
                        self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": act}), Req::CasinoLobby);
                    }
                }
            } else {
                // 3-Card Showdown
                if self.ui.button("Fold", Rect::new(bx, by, 96.0 * u, bh), Style::Danger) {
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": "fold"}), Req::CasinoLobby);
                }
                let cc_lbl = if to_call > 0 { format!("Call {}", format_points(to_call)) } else { "Check".into() };
                if self.ui.button(&cc_lbl, Rect::new(bx + 106.0 * u, by, 130.0 * u, bh), Style::Secondary) {
                    let act = if to_call > 0 { "call" } else { "check" };
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": act}), Req::CasinoLobby);
                }
                if to_call == 0 && self.ui.button(&format!("Bet {}", format_points(min_bet)), Rect::new(bx + 246.0 * u, by, 136.0 * u, bh), Style::Gold) {
                    self.online.post(&format!("/api/casino/lobbies/{lid}/action"), json!({"action": "bet"}), Req::CasinoLobby);
                }
            }
        } else {
            self.ui.text("Waiting for another player's turn...", ctrl_r.x + ctrl_r.w * 0.5, by + 18.0 * u, 14.0, alpha(WHITE, 0.8), Align::Center, false);
        }
    }

    // ---- Tab 1: Solo Blackjack -------------------------------------------------------

    fn casino_blackjack_tab(&mut self, r: Rect) {
        let u = self.ui.u;
        draw_felt(r, u);
        let pad = 20.0 * u;
        let cx = r.x + r.w * 0.5;

        self.ui.text("BLACKJACK · PAYS 3 TO 2", cx, r.y + 26.0 * u, 15.0, alpha(C_GOLD, 0.85), Align::Center, true);
        let bj = self.online.casino_bj.clone();
        let active = bj.as_ref().is_some_and(|b| b["active"] == true);

        if let Some(b) = &bj {
            let dval = b["dealer_value"].as_i64().unwrap_or(0);
            self.ui.text(&format!("Dealer ({dval})"), cx, r.y + 56.0 * u, 14.0, WHITE, Align::Center, true);
            let dcards = b["dealer"].as_array().cloned().unwrap_or_default();
            let cw = 68.0 * u;
            let ch = 96.0 * u;
            let dtw = dcards.len() as f32 * (cw + 10.0 * u) - 10.0 * u;
            for (i, c) in dcards.iter().enumerate() {
                draw_playing_card(&mut self.ui, c.as_str().unwrap_or("??"), Rect::new(cx - dtw * 0.5 + i as f32 * (cw + 10.0 * u), r.y + 72.0 * u, cw, ch));
            }

            // Player hands
            let hands = b["hands"].as_array().cloned().unwrap_or_default();
            let aidx = b["active_hand"].as_u64().unwrap_or(0) as usize;
            let hy = r.y + 206.0 * u;
            let hw = (r.w - pad * 2.0) / hands.len().max(1) as f32;
            for (hi, h) in hands.iter().enumerate() {
                let hcx = r.x + pad + hw * (hi as f32 + 0.5);
                let val = h["value"].as_i64().unwrap_or(0);
                let soft = if h["soft"] == true { " soft" } else { "" };
                let out = h["outcome"].as_str().unwrap_or("");
                let title = if !out.is_empty() {
                    format!("Hand {} ({val}{soft}) — {}", hi + 1, out.to_uppercase())
                } else {
                    format!("Hand {} ({val}{soft})", hi + 1)
                };
                let col = if active && hi == aidx { C_GOLD } else { WHITE };
                self.ui.text(&title, hcx, hy, 15.0, col, Align::Center, true);
                let cards = h["cards"].as_array().cloned().unwrap_or_default();
                let ctw = cards.len() as f32 * (cw + 8.0 * u) - 8.0 * u;
                for (i, c) in cards.iter().enumerate() {
                    draw_playing_card(&mut self.ui, c.as_str().unwrap_or("??"), Rect::new(hcx - ctw * 0.5 + i as f32 * (cw + 8.0 * u), hy + 18.0 * u, cw, ch));
                }
            }

            if !active {
                if let Some(pay) = b["payout_value"].as_i64() {
                    let prof = b["profit"].as_i64().unwrap_or(0);
                    let msg = format!("Payout: {} SP  ({}{} SP)", format_points(pay), if prof >= 0 { "+" } else { "" }, format_points(prof));
                    self.ui.text(&msg, cx, r.y + r.h - 94.0 * u, 18.0, if prof >= 0 { C_GOLD } else { C_RED }, Align::Center, true);
                }
            }
        } else {
            self.ui.text("Build your multi-asset wager on the left (SP, Savings, Skins, or Stocks) and hit Deal!", cx, r.y + r.h * 0.44, 15.0, alpha(WHITE, 0.85), Align::Center, false);
        }

        // Action buttons
        let by = r.y + r.h - 62.0 * u;
        let bh = 42.0 * u;
        if active {
            let b = bj.as_ref().unwrap();
            let aidx = b["active_hand"].as_u64().unwrap_or(0) as usize;
            let h = &b["hands"][aidx];
            let mut btns: Vec<(&str, &str, Style)> = vec![("Hit", "hit", Style::Primary), ("Stand", "stand", Style::Gold)];
            if h["can_double"] == true {
                btns.push(("Double", "double", Style::Secondary));
            }
            if h["can_split"] == true {
                btns.push(("Split", "split", Style::Secondary));
            }
            if h["can_surrender"] == true {
                btns.push(("Surrender", "surrender", Style::Danger));
            }
            let bw = 110.0 * u;
            let tw = btns.len() as f32 * (bw + 10.0 * u) - 10.0 * u;
            for (i, (lbl, act, sty)) in btns.iter().enumerate() {
                if self.ui.button(lbl, Rect::new(cx - tw * 0.5 + i as f32 * (bw + 10.0 * u), by, bw, bh), *sty) {
                    self.online.post("/api/casino/blackjack/action", json!({"action": act}), Req::CasinoBlackjack);
                }
            }
        } else {
            let (wager, sv) = self.build_casino_wager();
            let lbl = format!("Deal Hand ({} SP)", format_points(sv));
            if self.ui.button(&lbl, Rect::new(cx - 140.0 * u, by, 280.0 * u, bh), Style::Gold) {
                self.online.post("/api/casino/blackjack/start", json!({"wager": wager}), Req::CasinoBlackjack);
            }
        }
    }

    // ---- Tab 2: Snake Slots ----------------------------------------------------------

    fn casino_slots_tab(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        let cx = r.x + r.w * 0.5;
        self.ui.text("SNAKE SLOTS · 5 PAYLINES + GOLDEN APPLE SCATTER", cx, r.y + 26.0 * u, 16.0, C_GOLD, Align::Center, true);

        let res = self.online.casino_slots.clone();
        let spin_elapsed = get_time() - self.online.casino_anim_at;
        let spinning = spin_elapsed < 0.55 && res.is_some();

        let default_grid = [
            ["apple", "wild", "crown"],
            ["cherry", "diamond", "portal"],
            ["key", "leaf", "apple"],
        ];
        let syms_all = ["apple", "crown", "diamond", "wild", "portal", "cherry", "key", "leaf"];

        // Gilded Vegas Slot Machine Cabinet
        let cell = ((r.w - 92.0 * u) / 3.0).min((r.h - 224.0 * u) / 3.0).clamp(62.0 * u, 112.0 * u);
        let gap = 10.0 * u;
        let gw = cell * 3.0 + gap * 2.0;
        let gx = cx - gw * 0.5;
        let gy = r.y + 62.0 * u;
        let cab = Rect::new(gx - 20.0 * u, gy - 26.0 * u, gw + 40.0 * u, gw + 44.0 * u);
        rounded(cab, 18.0 * u, rgb(66, 16, 28));
        rounded_outline(cab, 18.0 * u, 3.0 * u, CASINO_GOLD);
        // Cabinet marquee topper + chase bulbs
        rounded(Rect::new(cx - 96.0 * u, cab.y - 12.0 * u, 192.0 * u, 24.0 * u), 12.0 * u, rgb(175, 124, 24));
        self.ui.text("JACKPOT · 40X WILD", cx, cab.y, 11.5, rgb(32, 16, 0), Align::Center, true);
        let phase = (self.ui.time * 6.0) as i32;
        for k in 0..8 {
            let t = k as f32 / 7.0;
            let lit = (k + phase) % 2 == 0;
            let bc = if lit { rgb(255, 236, 140) } else { rgb(132, 82, 22) };
            draw_circle(cab.x + 8.0 * u, cab.y + 22.0 * u + t * (cab.h - 44.0 * u), 3.2 * u, bc);
            draw_circle(cab.x + cab.w - 8.0 * u, cab.y + 22.0 * u + t * (cab.h - 44.0 * u), 3.2 * u, bc);
        }
        rounded(Rect::new(gx - 8.0 * u, gy - 8.0 * u, gw + 16.0 * u, gw + 16.0 * u), 12.0 * u, CASINO_DEEP);

        let mut win_cells = vec![[false; 3]; 3];
        if !spinning {
            if let Some(wins) = res.as_ref().and_then(|s| s["wins"].as_array()) {
                for w in wins {
                    if let Some(coords) = w["coords"].as_array() {
                        for pair in coords {
                            if let (Some(rr), Some(cc)) = (pair[0].as_u64(), pair[1].as_u64()) {
                                if rr < 3 && cc < 3 {
                                    win_cells[rr as usize][cc as usize] = true;
                                }
                            }
                        }
                    }
                }
            }
        }

        for row in 0..3 {
            for col in 0..3 {
                let cr = Rect::new(gx + col as f32 * (cell + gap), gy + row as f32 * (cell + gap), cell, cell);
                let is_win = win_cells[row][col];
                rounded(cr, 12.0 * u, if is_win { mix(CASINO_PANEL, CASINO_GOLD, 0.30) } else { rgb(34, 12, 20) });
                rounded_outline(cr, 12.0 * u, if is_win { 2.5 * u } else { 1.3 * u }, if is_win { CASINO_GOLD } else { alpha(CASINO_GOLD, 0.35) });
                let sym = if spinning && spin_elapsed < 0.25 + col as f64 * 0.14 {
                    let idx = ((self.ui.time * 24.0) as usize + row * 3 + col) % syms_all.len();
                    syms_all[idx]
                } else if let Some(s) = res.as_ref().and_then(|d| d["grid"][row][col].as_str()) {
                    s
                } else {
                    default_grid[row][col]
                };
                draw_slot_symbol(&mut self.ui, sym, cr);
            }
        }

        let info_y = gy + gw + 28.0 * u;
        if let Some(s) = &res {
            if !spinning {
                let mult = s["multiplier"].as_f64().unwrap_or(0.0);
                let pay = s["payout_value"].as_i64().unwrap_or(0);
                let txt = if mult > 0.0 {
                    format!("HIT {mult:.2}x!  Payout: {} SP", format_points(pay))
                } else {
                    "No matching lines — spin again!".into()
                };
                self.ui.text(&txt, cx, info_y, 17.0, if mult >= 1.0 { C_GOLD } else { MUTED }, Align::Center, true);
            }
        } else {
            self.ui.text("3x Wild = 40x · 3x Golden Apple = 25x · 3+ Apples anywhere = Bonus Scatter!", cx, info_y, 12.5, MUTED, Align::Center, false);
        }

        let (wager, sv) = self.build_casino_wager();
        let busy = self.online.is_busy(&Req::CasinoSlots);
        let btn_lbl = if busy { "Spinning...".into() } else { format!("SPIN REELS ({} SP)", format_points(sv)) };
        if self.ui.button(&btn_lbl, Rect::new(cx - 140.0 * u, info_y + 22.0 * u, 280.0 * u, 44.0 * u), Style::Gold) && !busy {
            self.online.post("/api/casino/slots/spin", json!({"wager": wager}), Req::CasinoSlots);
        }
    }

    // ---- Tab 3: European Roulette ----------------------------------------------------

    fn casino_roulette_tab(&mut self, r: Rect) {
        let u = self.ui.u;
        draw_felt(r, u);
        let pad = 18.0 * u;
        let cx = r.x + r.w * 0.5;
        let res = self.online.casino_roulette.clone();

        // Drawn Roulette Wheel (top) with gleaming brass turret & mahogany bowl
        let rad = ((r.h * 0.24).min(r.w * 0.22)).clamp(58.0 * u, 96.0 * u);
        let wy = r.y + pad + rad + 10.0 * u;
        draw_circle(cx, wy, rad + 12.0 * u, FELT_WOOD);
        draw_circle_lines(cx, wy, rad + 12.0 * u, 2.5 * u, CASINO_GOLD);
        let spin_t = (get_time() - self.online.casino_anim_at).clamp(0.0, 1.4) as f32;
        let spin_ease = 1.0 - (1.0 - spin_t / 1.4).powi(3);
        let landed = res.as_ref().and_then(|d| d["landed"].as_i64()).unwrap_or(0) as i32;
        let landed_idx = ROUL_WHEEL.iter().position(|&n| n == landed).unwrap_or(0);
        let seg = std::f32::consts::TAU / 37.0;
        let rot = if res.is_some() { (1.0 - spin_ease) * 10.0 } else { (self.ui.time as f32) * 0.25 };

        for (i, &num) in ROUL_WHEEL.iter().enumerate() {
            let a0 = i as f32 * seg + rot;
            let a1 = a0 + seg;
            let col = if num == 0 {
                rgb(22, 163, 74)
            } else if is_roul_red(num) {
                rgb(200, 38, 48)
            } else {
                rgb(24, 30, 42)
            };
            draw_triangle(
                vec2(cx, wy),
                vec2(cx + a0.cos() * rad, wy + a0.sin() * rad),
                vec2(cx + a1.cos() * rad, wy + a1.sin() * rad),
                col,
            );
        }
        draw_circle(cx, wy, rad * 0.54, rgb(44, 15, 22));
        draw_circle_lines(cx, wy, rad * 0.54, 2.2 * u, CASINO_GOLD);
        draw_circle_lines(cx, wy, rad, 2.5 * u, CASINO_GOLD);

        // Orbiting ball
        let ball_a = (landed_idx as f32 + 0.5) * seg + rot - (1.0 - spin_ease) * 16.0;
        let ball_r = rad * (0.76 + (1.0 - spin_ease) * 0.16);
        draw_circle(cx + ball_a.cos() * ball_r, wy + ball_a.sin() * ball_r, 5.5 * u, WHITE);

        if let Some(d) = &res {
            let col_s = d["color"].as_str().unwrap_or("");
            let lc = if col_s == "red" { C_RED } else if col_s == "green" { ACCENT } else { INK };
            self.ui.text(&format!("{landed}"), cx, wy - 4.0 * u, 28.0, lc, Align::Center, true);
            self.ui.text(&col_s.to_uppercase(), cx, wy + 18.0 * u, 11.0, MUTED, Align::Center, true);
        } else {
            self.ui.text("0 - 36", cx, wy + 4.0 * u, 16.0, C_GOLD, Align::Center, true);
        }

        // Betting board grid
        let mut y = wy + rad + 26.0 * u;
        let bx = r.x + pad;
        let bw_tot = r.w - pad * 2.0;
        let cols = 4;
        let cw = (bw_tot - (cols as f32 - 1.0) * 8.0 * u) / cols as f32;
        for (i, (_, lbl, mult, col)) in ROUL_BETS.iter().enumerate() {
            let rr = Rect::new(bx + (i % cols) as f32 * (cw + 8.0 * u), y + (i / cols) as f32 * 44.0 * u, cw, 38.0 * u);
            let sel = self.casino_ui.roul_bet == i;
            if self.ui.chip(&format!("{lbl} ({mult})"), sel, rr, *col) {
                self.casino_ui.roul_bet = i;
            }
        }
        y += ROUL_BETS.len().div_ceil(cols) as f32 * 44.0 * u + 10.0 * u;

        if ROUL_BETS[self.casino_ui.roul_bet].0 == "number" {
            self.ui.text("Pick Straight-Up Number (0..36):", bx, y + 16.0 * u, 13.0, INK, Align::Left, true);
            self.casino_ui.roul_num = self.ui.stepper("roul_n", self.casino_ui.roul_num, 0, 36, Rect::new(bx + 230.0 * u, y, 130.0 * u, 34.0 * u));
            y += 44.0 * u;
        }

        let (wager, sv) = self.build_casino_wager();
        let (bt_id, bt_lbl, _, _) = ROUL_BETS[self.casino_ui.roul_bet];
        let busy = self.online.is_busy(&Req::CasinoRoulette);
        let spin_lbl = if bt_id == "number" {
            format!("SPIN ON #{} ({} SP)", self.casino_ui.roul_num, format_points(sv))
        } else {
            format!("SPIN ON {} ({} SP)", bt_lbl.to_uppercase(), format_points(sv))
        };
        if self.ui.button(&spin_lbl, Rect::new(cx - 150.0 * u, y, 300.0 * u, 44.0 * u), Style::Gold) && !busy {
            self.online.post("/api/casino/roulette/spin", json!({
                "wager": wager,
                "bet_type": bt_id,
                "number": self.casino_ui.roul_num,
            }), Req::CasinoRoulette);
        }
    }

    // ---- Tab 4: OpenSnake Originals (Venom Mines, Snake Crash, Serpent Plinko) -------

    fn casino_originals_tab(&mut self, r: Rect) {
        let u = self.ui.u;
        self.ui.card(r);
        let pad = 14.0 * u;
        let sub_r = Rect::new(r.x + pad, r.y + pad, r.w - pad * 2.0, 38.0 * u);
        if let Some(t) = self.ui.tabs(&["Venom Mines", "Snake Crash", "Serpent Plinko"], self.casino_ui.orig_tab, sub_r) {
            self.casino_ui.orig_tab = t;
        }
        let inner = Rect::new(r.x + pad, sub_r.y + sub_r.h + 12.0 * u, r.w - pad * 2.0, r.h - 74.0 * u);
        match self.casino_ui.orig_tab {
            0 => self.casino_mines_view(inner),
            1 => self.casino_crash_view(inner),
            _ => self.casino_plinko_view(inner),
        }
    }

    fn casino_mines_view(&mut self, r: Rect) {
        let u = self.ui.u;
        let cx = r.x + r.w * 0.5;
        let m = self.online.casino_mines.clone();
        let active = m.as_ref().is_some_and(|d| d["active"] == true);

        // Top controls bar
        if active {
            let d = m.as_ref().unwrap();
            let cm = d["current_multiplier"].as_f64().unwrap_or(1.0);
            let nm = d["next_multiplier"].as_f64().unwrap_or(1.0);
            let cv = d["cashout_value"].as_i64().unwrap_or(0);
            let rev_n = d["revealed"].as_array().map(|a| a.len()).unwrap_or(0);
            self.ui.text(&format!("Current: {cm:.2}x  ·  Next Tile: {nm:.2}x"), r.x + 8.0 * u, r.y + 18.0 * u, 15.0, C_GOLD, Align::Left, true);
            if rev_n > 0 {
                if self.ui.button(&format!("CASH OUT ({} SP)", format_points(cv)), Rect::new(r.x + r.w - 220.0 * u, r.y, 220.0 * u, 38.0 * u), Style::Gold) {
                    self.online.post("/api/casino/mines/cashout", json!({}), Req::CasinoMines);
                }
            }
        } else {
            self.ui.text("Venom Mines (1-20):", r.x + 8.0 * u, r.y + 18.0 * u, 13.5, INK, Align::Left, true);
            self.casino_ui.mines_count = self.ui.stepper("mines_cnt", self.casino_ui.mines_count, 1, 20, Rect::new(r.x + 152.0 * u, r.y + 2.0 * u, 118.0 * u, 34.0 * u));
            let (wager, sv) = self.build_casino_wager();
            if self.ui.button(&format!("Start Board ({} SP)", format_points(sv)), Rect::new(r.x + r.w - 220.0 * u, r.y, 220.0 * u, 38.0 * u), Style::Gold) {
                self.online.post("/api/casino/mines/start", json!({"wager": wager, "mines": self.casino_ui.mines_count}), Req::CasinoMines);
            }
        }

        // 5x5 Tile Grid
        let cell = ((r.h - 70.0 * u) / 5.0).min((r.w - 40.0 * u) / 5.0).clamp(44.0 * u, 74.0 * u);
        let gap = 8.0 * u;
        let gw = cell * 5.0 + gap * 4.0;
        let gx = cx - gw * 0.5;
        let gy = r.y + 52.0 * u;

        let revealed: Vec<i64> = m.as_ref().and_then(|d| d["revealed"].as_array()).map(|a| a.iter().filter_map(|v| v.as_i64()).collect()).unwrap_or_default();
        let mines: Vec<i64> = m.as_ref().and_then(|d| d["mines"].as_array()).map(|a| a.iter().filter_map(|v| v.as_i64()).collect()).unwrap_or_default();
        let hit = m.as_ref().and_then(|d| d["hit_mine"].as_i64());

        for idx in 0..25i64 {
            let col = (idx % 5) as f32;
            let row = (idx / 5) as f32;
            let tr = Rect::new(gx + col * (cell + gap), gy + row * (cell + gap), cell, cell);
            let is_rev = revealed.contains(&idx);
            let is_mine = mines.contains(&idx);
            let is_hit = hit == Some(idx);

            let bg = if is_hit {
                rgb(185, 28, 28)
            } else if is_mine {
                rgb(95, 24, 34)
            } else if is_rev {
                rgb(16, 92, 62)
            } else {
                CASINO_PANEL
            };
            rounded(tr, 10.0 * u, bg);
            rounded_outline(tr, 10.0 * u, 1.5 * u, if is_rev { ACCENT } else if is_mine { C_RED } else { alpha(CASINO_GOLD, 0.35) });

            if is_rev {
                draw_fruit("apple", vec2(tr.x + tr.w * 0.5, tr.y + tr.h * 0.5), cell * 0.34);
            } else if is_mine {
                draw_icon("skull", tr.x + tr.w * 0.5, tr.y + tr.h * 0.5, cell * 0.44, C_RED);
            } else if active && self.ui.hover(tr) {
                self.ui.hand = true;
                rounded_outline(tr, 10.0 * u, 2.0 * u, C_GOLD);
            }

            if active && !is_rev && self.ui.pressed(tr) && !self.online.is_busy(&Req::CasinoMines) {
                self.online.post("/api/casino/mines/reveal", json!({"tile": idx}), Req::CasinoMines);
            }
        }
    }

    fn casino_crash_view(&mut self, r: Rect) {
        let u = self.ui.u;
        let cx = r.x + r.w * 0.5;
        let c = self.online.casino_crash.clone();
        let active = c.as_ref().is_some_and(|d| d["active"] == true);
        let crashed = c.as_ref().is_some_and(|d| d["status"] == "crashed");
        let rate = c.as_ref().and_then(|d| d["growth_rate"].as_f64()).unwrap_or(0.085);

        let cur_mult = if active {
            let el = (get_time() - self.online.casino_crash_ref).max(0.0);
            (rate * el).exp().min(100.0)
        } else {
            c.as_ref().and_then(|d| d["current_multiplier"].as_f64()).unwrap_or(1.0)
        };

        // Neon Graph Canvas
        let gr = Rect::new(r.x, r.y, r.w, (r.h - 90.0 * u).max(160.0 * u));
        rounded(gr, 14.0 * u, CASINO_DEEP);
        rounded_outline(gr, 14.0 * u, 1.8 * u, if crashed { C_RED } else if active { ACCENT } else { alpha(CASINO_GOLD, 0.55) });

        // Curve
        let pts_n = 48usize;
        let max_m = cur_mult.max(2.5) as f32;
        let mut prev = Vec2::ZERO;
        let col = if crashed { C_RED } else { ACCENT };
        for i in 0..=pts_n {
            let t = i as f32 / pts_n as f32;
            let px = gr.x + 24.0 * u + t * (gr.w - 48.0 * u);
            let m_here = 1.0 + (cur_mult as f32 - 1.0) * t * t;
            let py = gr.y + gr.h - 24.0 * u - ((m_here - 1.0) / (max_m - 1.0).max(0.5)) * (gr.h - 56.0 * u);
            let p = vec2(px, py);
            if i > 0 {
                draw_line(prev.x, prev.y, p.x, p.y, 4.0 * u, col);
            }
            prev = p;
        }
        draw_circle(prev.x, prev.y, 8.0 * u, if crashed { C_RED } else { C_GOLD });

        self.ui.text(&format!("{cur_mult:.2}x"), cx, gr.y + gr.h * 0.44, 54.0, if crashed { C_RED } else if active { ACCENT } else { C_GOLD }, Align::Center, true);
        if crashed {
            self.ui.text("SNAKE CRASHED!", cx, gr.y + gr.h * 0.66, 18.0, C_RED, Align::Center, true);
        } else if active {
            let sv = c.as_ref().and_then(|d| d["stake_value"].as_i64()).unwrap_or(0);
            let est = (sv as f64 * cur_mult).round() as i64;
            self.ui.text(&format!("Live Cashout Value: {} SP", format_points(est)), cx, gr.y + gr.h * 0.66, 15.0, C_GOLD, Align::Center, true);
        } else if let Some(cp) = c.as_ref().and_then(|d| d["crash_point"].as_f64()) {
            let pay = c.as_ref().and_then(|d| d["payout_value"].as_i64()).unwrap_or(0);
            self.ui.text(&format!("Cashed out! Payout: {} SP (Crashed at {cp:.2}x)", format_points(pay)), cx, gr.y + gr.h * 0.66, 15.0, C_GOLD, Align::Center, true);
        }

        // Controls
        let cy = gr.y + gr.h + 18.0 * u;
        if active {
            if self.ui.button("CASH OUT NOW!", Rect::new(cx - 150.0 * u, cy, 300.0 * u, 48.0 * u), Style::Gold) {
                self.online.post("/api/casino/crash/cashout", json!({}), Req::CasinoCrash);
            }
        } else {
            self.ui.text("Auto Cashout (opt):", r.x + 8.0 * u, cy + 20.0 * u, 13.0, MUTED, Align::Left, true);
            self.ui.text_input("crash_auto", &mut self.casino_ui.crash_auto, Rect::new(r.x + 150.0 * u, cy + 4.0 * u, 110.0 * u, 36.0 * u), "e.g. 2.0", false, 6);
            let (wager, sv) = self.build_casino_wager();
            if self.ui.button(&format!("LAUNCH SNAKE ({} SP)", format_points(sv)), Rect::new(r.x + r.w - 240.0 * u, cy, 240.0 * u, 44.0 * u), Style::Primary) {
                let mut body = json!({"wager": wager});
                if !self.casino_ui.crash_auto.trim().is_empty() {
                    body["auto_cashout"] = json!(self.casino_ui.crash_auto.trim());
                }
                self.online.post("/api/casino/crash/start", body, Req::CasinoCrash);
            }
        }
    }

    fn casino_plinko_view(&mut self, r: Rect) {
        let u = self.ui.u;
        let cx = r.x + r.w * 0.5;
        let rows = if self.casino_ui.plinko_rows == 0 { 8 } else { 12 };
        let risk = ["low", "med", "high"][self.casino_ui.plinko_risk];

        // Controls row
        if self.ui.chip("8 Rows", self.casino_ui.plinko_rows == 0, Rect::new(r.x, r.y, 82.0 * u, 34.0 * u), C_BLUE) {
            self.casino_ui.plinko_rows = 0;
        }
        if self.ui.chip("12 Rows", self.casino_ui.plinko_rows == 1, Rect::new(r.x + 88.0 * u, r.y, 88.0 * u, 34.0 * u), C_BLUE) {
            self.casino_ui.plinko_rows = 1;
        }
        for (i, lbl) in ["Low", "Med", "High"].iter().enumerate() {
            if self.ui.chip(lbl, self.casino_ui.plinko_risk == i, Rect::new(r.x + 190.0 * u + i as f32 * 70.0 * u, r.y, 64.0 * u, 34.0 * u), C_PURPLE) {
                self.casino_ui.plinko_risk = i;
            }
        }
        let (wager, sv) = self.build_casino_wager();
        if self.ui.button(&format!("DROP APPLE ({} SP)", format_points(sv)), Rect::new(r.x + r.w - 220.0 * u, r.y - 2.0 * u, 220.0 * u, 38.0 * u), Style::Gold) {
            self.online.post("/api/casino/plinko/drop", json!({"wager": wager, "rows": rows, "risk": risk}), Req::CasinoPlinko);
        }

        // Peg Pyramid
        let board = Rect::new(r.x, r.y + 46.0 * u, r.w, (r.h - 54.0 * u).max(180.0 * u));
        rounded(board, 14.0 * u, CASINO_DEEP);
        rounded_outline(board, 14.0 * u, 1.5 * u, alpha(CASINO_GOLD, 0.45));
        let p = self.online.casino_plinko.clone();
        let draw_rows = p.as_ref().and_then(|d| d["rows"].as_u64()).unwrap_or(rows as u64) as usize;
        let step_y = (board.h - 72.0 * u) / (draw_rows as f32 + 1.0);
        let step_x = ((board.w - 40.0 * u) / (draw_rows as f32 + 2.0)).min(42.0 * u);
        let top_y = board.y + 24.0 * u;

        for row in 0..draw_rows {
            let pegs = row + 3;
            let row_w = (pegs - 1) as f32 * step_x;
            for j in 0..pegs {
                let px = cx - row_w * 0.5 + j as f32 * step_x;
                let py = top_y + row as f32 * step_y;
                draw_circle(px, py, 3.8 * u, alpha(INK, 0.72));
            }
        }

        // Animated Apple Path
        if let Some(d) = &p {
            if let Some(steps) = d["steps"].as_array() {
                let el = (get_time() - self.online.casino_anim_at).max(0.0) as f32;
                let prog = (el / 0.95).clamp(0.0, 1.0) * steps.len() as f32;
                let mut cur_slot = 0.0f32;
                for (i, st) in steps.iter().enumerate() {
                    let dir = if st.as_i64().unwrap_or(0) == 1 { 1.0 } else { 0.0 };
                    let frac = (prog - i as f32).clamp(0.0, 1.0);
                    cur_slot += dir * frac;
                }
                let row_f = prog.min(steps.len() as f32);
                let bx = cx + (cur_slot - row_f * 0.5) * step_x;
                let by = top_y + row_f * step_y - 4.0 * u;
                draw_fruit("apple", vec2(bx, by), 9.5 * u);
            }
            if let Some(tbl) = d["table"].as_array() {
                let landed = d["slot"].as_u64().unwrap_or(99) as usize;
                let bw = (step_x - 4.0 * u).max(24.0 * u);
                let tot_w = tbl.len() as f32 * (bw + 4.0 * u) - 4.0 * u;
                let by = board.y + board.h - 38.0 * u;
                for (i, mv) in tbl.iter().enumerate() {
                    let m = mv.as_f64().unwrap_or(1.0);
                    let br = Rect::new(cx - tot_w * 0.5 + i as f32 * (bw + 4.0 * u), by, bw, 28.0 * u);
                    let col = if m >= 5.0 { C_RED } else if m >= 1.5 { C_GOLD } else if m >= 1.0 { ACCENT } else { CARD_HI };
                    rounded(br, 6.0 * u, if i == landed { lighten(col, 0.25) } else { alpha(col, 0.78) });
                    if i == landed {
                        rounded_outline(br, 6.0 * u, 2.0 * u, WHITE);
                    }
                    self.ui.text(&format!("{m}x"), br.x + br.w * 0.5, br.y + 14.0 * u, 10.5, text_on(col), Align::Center, true);
                }
            }
        }
    }

    // ---- Tab 5: Stats, Live Server Feed & Multi-Asset Rules --------------------------

    fn casino_stats_tab(&mut self, r: Rect) {
        let u = self.ui.u;
        let gap = 14.0 * u;
        let lw = (r.w - gap) * 0.45;
        let left = Rect::new(r.x, r.y, lw, r.h);
        let right = Rect::new(r.x + lw + gap, r.y, r.w - lw - gap, r.h);

        self.ui.card(left);
        let pad = 16.0 * u;
        let mut y = left.y + pad;
        self.ui.text("Your Casino Stats", left.x + pad, y + 12.0 * u, 18.0, INK, Align::Left, true);
        y += 34.0 * u;
        if let Some(st) = self.online.casino.as_ref().and_then(|c| c.get("stats")).filter(|v| v.is_object()) {
            let rows = [
                ("Games Played", format!("{}", st["games"].as_i64().unwrap_or(0)), INK),
                ("Total Wagered", format!("{} SP", format_points(st["wagered"].as_i64().unwrap_or(0))), C_GOLD),
                ("Total Returned", format!("{} SP", format_points(st["won"].as_i64().unwrap_or(0))), ACCENT),
                ("Net Profit / Loss", format!("{}{} SP", if st["net"].as_i64().unwrap_or(0) >= 0 { "+" } else { "" }, format_points(st["net"].as_i64().unwrap_or(0))), if st["net"].as_i64().unwrap_or(0) >= 0 { ACCENT } else { C_RED }),
                ("Biggest Single Win", format!("+{} SP", format_points(st["biggest_win"].as_i64().unwrap_or(0))), C_GOLD),
            ];
            for (k, v, col) in rows {
                self.ui.text(k, left.x + pad, y + 10.0 * u, 13.0, MUTED, Align::Left, false);
                self.ui.text(&v, left.x + left.w - pad, y + 10.0 * u, 14.0, col, Align::Right, true);
                y += 28.0 * u;
            }
        } else {
            self.ui.text("Log in to track your casino stats.", left.x + pad, y + 10.0 * u, 13.0, MUTED, Align::Left, false);
            y += 32.0 * u;
        }
        y += 14.0 * u;
        self.ui.text("How Multi-Asset Wagering Works", left.x + pad, y + 10.0 * u, 15.0, C_GOLD, Align::Left, true);
        y += 26.0 * u;
        let guide = "Bet any mix of Wallet SP, Bank Standard Savings, Tradeable Skins/Packs (ranked & gift skins excluded), and live-priced Bank Stocks. On house wins (1x+), your staked skins & stocks return intact plus SP profit! In Texas Hold'em Poker and 3-Card Asset Showdown lobbies, winners claim busted opponents' staked skins & stocks right out of the pot. Everything is virtual — no real money.";
        self.ui.wrapped(guide, left.x + pad, y, left.w - pad * 2.0, 12.5, MUTED, false);

        // Live Server Feed
        self.ui.card(right);
        self.ui.text("Live Casino Floor Feed", right.x + pad, right.y + pad + 12.0 * u, 18.0, INK, Align::Left, true);
        let feed = self.online.casino.as_ref().and_then(|c| c["feed"].as_array()).cloned().unwrap_or_default();
        let lr = Rect::new(right.x + pad, right.y + pad + 36.0 * u, right.w - pad * 2.0, right.h - pad * 2.0 - 36.0 * u);
        let off = self.ui.begin_scroll("casino_feed", lr, feed.len() as f32 * 52.0 * u);
        for (i, ev) in feed.iter().enumerate() {
            let er = Rect::new(lr.x, lr.y + i as f32 * 52.0 * u - off, lr.w - 10.0 * u, 46.0 * u);
            if !self.ui.visible(er) {
                continue;
            }
            rounded(er, 8.0 * u, CASINO_PANEL);
            rounded_outline(er, 8.0 * u, 1.0 * u, alpha(CASINO_GOLD, 0.3));
            let pl = ev["player"].as_str().unwrap_or("?");
            let gm = ev["game"].as_str().unwrap_or("?");
            let prof = ev["profit"].as_i64().unwrap_or(0);
            let det = ev["detail"].as_str().unwrap_or("");
            self.ui.text(&format!("{pl} · {}", gm.to_uppercase()), er.x + 10.0 * u, er.y + 16.0 * u, 13.0, INK, Align::Left, true);
            self.ui.text(&self.ui.fit(det, 11.0, false, er.w - 120.0 * u), er.x + 10.0 * u, er.y + 33.0 * u, 11.0, MUTED, Align::Left, false);
            let ptxt = format!("{}{} SP", if prof >= 0 { "+" } else { "" }, format_points(prof));
            self.ui.text(&ptxt, er.x + er.w - 10.0 * u, er.y + 23.0 * u, 13.5, if prof > 0 { ACCENT } else if prof < 0 { C_RED } else { MUTED }, Align::Right, true);
        }
        self.ui.end_scroll();
    }
}
