//! Banking: Standard Savings, High-Yield Risk Vault, Buyable Vault Insurance,
//! Economy-Backed Snake Stock Exchange, 300-850 Credit Score, Loans, Risk Events, and Bank Guide.

use crate::app::{App, Screen};
use crate::cosmetics::{format_points, hex};
use crate::online::Req;
use crate::ui::*;
use macroquad::prelude::*;
use serde_json::{json, Value};

fn format_duration(secs: i64) -> String {
    let abs = secs.unsigned_abs();
    let days = abs / 86_400;
    let hours = (abs % 86_400) / 3_600;
    let mins = (abs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{}m", mins.max(1))
    }
}

fn short_date(iso: &str) -> String {
    if iso.len() >= 16 {
        format!("{} {}", &iso[..10], &iso[11..16])
    } else {
        iso.to_string()
    }
}

fn parse_amount(s: &str) -> Option<i64> {
    let clean: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.is_empty() {
        return None;
    }
    clean.parse::<i64>().ok().filter(|&n| n > 0)
}

fn draw_sparkline(r: Rect, points: &[f64], col: Color, thickness: f32) {
    if points.len() < 2 {
        let mid_y = r.y + r.h * 0.5;
        draw_line(r.x, mid_y, r.x + r.w, mid_y, thickness, alpha(col, 0.7));
        return;
    }
    let min_v = points.iter().cloned().fold(f64::INFINITY, f64::min);
    let max_v = points.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let span = (max_v - min_v).max(1.0);
    let step_x = r.w / (points.len() - 1) as f32;
    let mut prev = Vec2::ZERO;
    for (i, &v) in points.iter().enumerate() {
        let px = r.x + i as f32 * step_x;
        let norm = ((v - min_v) / span) as f32;
        let py = r.y + r.h - norm * r.h;
        let cur = vec2(px, py);
        if i > 0 {
            draw_line(prev.x, prev.y, cur.x, cur.y, thickness, col);
        }
        prev = cur;
    }
    draw_circle(prev.x, prev.y, thickness * 1.4, col);
}

impl App {
    pub fn bank_screen(&mut self) {
        let area = self.page("Bank", "bank");
        let u = self.ui.u;
        let tab = self.tab(Screen::Bank);

        // Tab bar + refresh button
        let ref_w = 104.0 * u;
        let tab_r = Rect::new(area.x, area.y, (area.w - ref_w - 12.0 * u).max(200.0 * u), 44.0 * u);
        if let Some(t) = self.ui.tabs(
            &["Vaults & Insurance", "Stock Market", "Loans & Credit", "Events & History", "How It Works"],
            tab,
            tab_r,
        ) {
            self.set_tab(Screen::Bank, t);
        }
        let ref_r = Rect::new(area.x + area.w - ref_w, area.y + 4.0 * u, ref_w, 36.0 * u);
        let busy = self.online.is_busy(&Req::Bank)
            || self.online.is_busy(&Req::BankEvents)
            || self.online.is_busy(&Req::BankMarket);
        if self.ui.button(if busy { "..." } else { "Refresh" }, ref_r, Style::Secondary) && !busy {
            if self.online.logged_in() {
                self.online.get("/api/bank", Req::Bank);
            }
            self.online.get("/api/bank/events", Req::BankEvents);
            self.online.get("/api/bank/market", Req::BankMarket);
        }

        let body = Rect::new(area.x, area.y + 58.0 * u, area.w, area.h - 58.0 * u);

        // Guide and Stock Market work publicly (and use full height for readability / charts)
        if tab == 4 {
            self.bank_guide_tab(body);
            return;
        }
        if tab == 1 {
            self.bank_market_tab(body);
            return;
        }

        if !self.online.logged_in() {
            if tab == 3 {
                self.bank_events_only(body);
                return;
            }
            if self.empty_state(
                body,
                "bank",
                "OpenSnake Bank",
                "Log in to earn daily interest in Savings or High-Yield Vaults, buy Vault Insurance, trade stocks, build your credit score, and apply for loans.",
                Some("Log in"),
            ) {
                self.go(Screen::Profile);
            }
            return;
        }

        let Some(bank) = self.online.bank.clone() else {
            self.empty_state(body, "bank", "Loading bank...", "Fetching your vaults, insurance policy, credit score, and loan status.", None);
            return;
        };

        // Top KPI strip
        let strip_h = 78.0 * u;
        self.bank_summary_strip(Rect::new(body.x, body.y, body.w, strip_h), &bank);
        let content = Rect::new(body.x, body.y + strip_h + 14.0 * u, body.w, body.h - strip_h - 14.0 * u);

        match tab {
            0 => self.bank_vaults_tab(content, &bank),
            2 => self.bank_loans_tab(content, &bank),
            _ => self.bank_events_tab(content, &bank),
        }
    }

    fn bank_summary_strip(&mut self, r: Rect, bank: &Value) {
        let u = self.ui.u;
        let gap = 12.0 * u;
        let cw = (r.w - gap * 3.0) / 4.0;
        let wallet = bank["wallet"].as_i64().unwrap_or(0);
        let savings = bank["savings"].as_i64().unwrap_or(0);
        let hy = bank["high_yield"].as_i64().unwrap_or(0);
        let score = bank["credit"]["score"].as_i64().unwrap_or(620);
        let tier = bank["credit"]["tier"].as_str().unwrap_or("Fair");
        let tier_col = rgbt(hex(bank["credit"]["color"].as_str().unwrap_or("#f59e0b")));
        let garnishing = bank["garnishing"] == true;
        let ins_cap = bank["insurance"]["savings_cap"].as_i64().unwrap_or(50_000);
        let hy_cov = bank["insurance"]["hy_coverage_pct"].as_f64().unwrap_or(0.0);

        let sav_sub = format!("3.0%/day · Insured to {}", format_points(ins_cap));
        let hy_sub = if hy_cov > 0.0 {
            format!("7.5%/day · 48h lock · {:.0}% insured", hy_cov)
        } else {
            "7.5%/day · 48h lock · Uninsured".to_string()
        };

        let items = [
            ("Wallet", format_points(wallet), "Available to spend, deposit or trade".to_string(), C_GOLD),
            ("Standard Savings", format_points(savings), sav_sub, ACCENT),
            ("High-Yield Vault", format_points(hy), hy_sub, C_PURPLE),
            (
                "Credit Score",
                format!("{score} · {tier}"),
                if garnishing { "OVERDUE: 30% earnings garnished!".to_string() } else { "300-850 FICO-style rating".to_string() },
                if garnishing { C_RED } else { tier_col },
            ),
        ];

        for (i, (label, val, sub, col)) in items.iter().enumerate() {
            let cr = Rect::new(r.x + i as f32 * (cw + gap), r.y, cw, r.h);
            self.ui.card(cr);
            rounded(Rect::new(cr.x, cr.y + 10.0 * u, 4.0 * u, cr.h - 20.0 * u), 2.0 * u, *col);
            self.ui.text(label, cr.x + 16.0 * u, cr.y + 20.0 * u, 13.0, MUTED, Align::Left, true);
            let vfit = self.ui.fit(val, 22.0, true, cr.w - 26.0 * u);
            self.ui.text(&vfit, cr.x + 16.0 * u, cr.y + 44.0 * u, 22.0, *col, Align::Left, true);
            let sfit = self.ui.fit(sub, 11.5, false, cr.w - 26.0 * u);
            self.ui.text(&sfit, cr.x + 16.0 * u, cr.y + 64.0 * u, 11.5, if garnishing && i == 3 { C_RED } else { FAINT }, Align::Left, false);
        }
    }

    fn bank_vaults_tab(&mut self, area: Rect, bank: &Value) {
        let u = self.ui.u;
        let wide = area.w > 820.0 * u;
        let gap = 16.0 * u;
        let card_h = 330.0 * u;
        let ins_hdr_h = 38.0 * u;
        let ins_card_h = 216.0 * u;
        let ins_block_h = if wide { ins_hdr_h + ins_card_h } else { ins_hdr_h + ins_card_h * 3.0 + gap * 2.0 };
        let risk_h = 148.0 * u;
        let total_h = if wide {
            card_h + gap + ins_block_h + gap + risk_h + 24.0 * u
        } else {
            card_h * 2.0 + gap * 2.0 + ins_block_h + gap + risk_h + 24.0 * u
        };

        let off = self.ui.begin_scroll("bank_vaults", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let y0 = area.y - off;

        let wallet = bank["wallet"].as_i64().unwrap_or(0);
        let savings = bank["savings"].as_i64().unwrap_or(0);
        let hy = bank["high_yield"].as_i64().unwrap_or(0);
        let lock_sec = bank["hy_lock_seconds"].as_i64().unwrap_or(0);
        let insured = bank["risk"]["insured"].as_i64().unwrap_or(0);
        let insured_sav = bank["risk"]["insured_savings"].as_i64().unwrap_or(insured);
        let insured_cap = bank["risk"]["insured_cap"].as_i64().unwrap_or(50_000);
        let hy_cov_pct = bank["risk"]["hy_coverage_pct"].as_f64().unwrap_or(0.0);
        let unins_sav = bank["risk"]["uninsured_savings"].as_i64().unwrap_or(0);
        let at_risk = bank["risk"]["at_risk"].as_i64().unwrap_or(0);
        let at_risk_pct = bank["risk"]["at_risk_pct"].as_f64().unwrap_or(0.0);
        let earned = bank["total_interest_earned"].as_i64().unwrap_or(0);
        let lost = bank["total_risk_lost"].as_i64().unwrap_or(0);

        let ins = &bank["insurance"];
        let ins_active = ins["active"] == true;
        let ins_tier = ins["tier"].as_str().unwrap_or("");
        let ins_name = ins["name"].as_str().unwrap_or("Free SnakeDIC Base");
        let ins_col = rgbt(hex(ins["color"].as_str().unwrap_or("#22c55e")));
        let ins_secs = ins["seconds_left"].as_i64().unwrap_or(0);
        let plans = ins["plans"].as_array().cloned().unwrap_or_default();

        let (sav_r, hy_r, ins_y) = if wide {
            let cw = (w - gap) / 2.0;
            (Rect::new(x, y0, cw, card_h), Rect::new(x + cw + gap, y0, cw, card_h), y0 + card_h + gap)
        } else {
            (Rect::new(x, y0, w, card_h), Rect::new(x, y0 + card_h + gap, w, card_h), y0 + (card_h + gap) * 2.0)
        };

        // --- Standard Savings Card ---
        self.ui.card(sav_r);
        let sx = sav_r.x + 20.0 * u;
        let sw = sav_r.w - 40.0 * u;
        self.ui.text("Standard Savings", sx, sav_r.y + 26.0 * u, 21.0, INK, Align::Left, true);
        self.ui.text("3.0% / day", sav_r.x + sav_r.w - 20.0 * u, sav_r.y + 26.0 * u, 16.0, ACCENT, Align::Right, true);
        let sav_desc = format!("Free withdrawals anytime. Insured up to {} points.", format_points(insured_cap));
        let sav_desc_fit = self.ui.fit(&sav_desc, 13.0, false, sw);
        self.ui.text(&sav_desc_fit, sx, sav_r.y + 50.0 * u, 13.0, MUTED, Align::Left, false);

        self.ui.text(&format!("{} pts", format_points(savings)), sx, sav_r.y + 88.0 * u, 28.0, ACCENT, Align::Left, true);

        // Insurance bar
        let ins_frac = (insured_sav as f32 / insured_cap.max(1) as f32).clamp(0.0, 1.0);
        let bar_r = Rect::new(sx, sav_r.y + 114.0 * u, sw, 12.0 * u);
        progress(bar_r, ins_frac, if ins_active { ins_col } else { ACCENT });
        let ins_label = if unins_sav > 0 {
            format!("Insured: {} / {}  ·  Uninsured at risk: {}", format_points(insured_sav), format_points(insured_cap), format_points(unins_sav))
        } else {
            format!("Insured: {} / {} (100% protected · {ins_name})", format_points(insured_sav), format_points(insured_cap))
        };
        let ins_fit = self.ui.fit(&ins_label, 12.5, false, sw);
        self.ui.text(&ins_fit, sx, sav_r.y + 140.0 * u, 12.5, if unins_sav > 0 { C_GOLD } else { MUTED }, Align::Left, false);

        // Quick preset buttons
        let qy = sav_r.y + 164.0 * u;
        let qw = (sw - 18.0 * u) / 4.0;
        let presets = [
            ("25% Wallet", wallet / 4),
            ("50% Wallet", wallet / 2),
            ("Max Wallet", wallet),
            ("All Vault", savings),
        ];
        for (i, (lbl, amt)) in presets.iter().enumerate() {
            let br = Rect::new(sx + i as f32 * (qw + 6.0 * u), qy, qw, 30.0 * u);
            if self.ui.button(lbl, br, Style::Ghost) && *amt > 0 {
                self.fields.insert("bank_sav_amt", amt.to_string());
            }
        }

        // Amount input
        let mut sav_str = self.field("bank_sav_amt").clone();
        self.ui.text_input("bank_sav_amt", &mut sav_str, Rect::new(sx, qy + 40.0 * u, sw, 42.0 * u), "Amount (min 100 to deposit)...", false, 12);
        self.fields.insert("bank_sav_amt", sav_str.clone());

        // Deposit / Withdraw buttons
        let by = qy + 94.0 * u;
        let bw = (sw - 12.0 * u) / 2.0;
        if self.ui.button("Deposit", Rect::new(sx, by, bw, 44.0 * u), Style::Primary) {
            if let Some(amt) = parse_amount(&sav_str) {
                self.online.post("/api/bank/deposit", json!({"amount": amt, "account": "savings"}), Req::BankDeposit);
            } else {
                self.ui.toast("Enter a valid amount to deposit.", C_RED);
            }
        }
        if self.ui.button("Withdraw", Rect::new(sx + bw + 12.0 * u, by, bw, 44.0 * u), Style::Secondary) {
            if let Some(amt) = parse_amount(&sav_str) {
                self.online.post("/api/bank/withdraw", json!({"amount": amt, "account": "savings"}), Req::BankWithdraw);
            } else {
                self.ui.toast("Enter a valid amount to withdraw.", C_RED);
            }
        }

        // --- High-Yield Vault Card ---
        self.ui.card(hy_r);
        let hx = hy_r.x + 20.0 * u;
        let hw = hy_r.w - 40.0 * u;
        self.ui.text("High-Yield Risk Vault", hx, hy_r.y + 26.0 * u, 21.0, INK, Align::Left, true);
        self.ui.text("7.5% / day", hy_r.x + hy_r.w - 20.0 * u, hy_r.y + 26.0 * u, 16.0, C_PURPLE, Align::Right, true);
        let hy_desc = if hy_cov_pct > 0.0 {
            format!("48h lockup (10% early fee). {:.0}% heist/dip losses covered by {ins_name}!", hy_cov_pct)
        } else {
            "48h lockup (10% early fee). Buy Vault Insurance below to cover heist/dip losses.".to_string()
        };
        let hy_desc_fit = self.ui.fit(&hy_desc, 13.0, false, hw);
        self.ui.text(&hy_desc_fit, hx, hy_r.y + 50.0 * u, 13.0, if hy_cov_pct > 0.0 { ins_col } else { MUTED }, Align::Left, false);

        self.ui.text(&format!("{} pts", format_points(hy)), hx, hy_r.y + 88.0 * u, 28.0, C_PURPLE, Align::Left, true);

        // Lockup status pill
        let lock_r = Rect::new(hx, hy_r.y + 114.0 * u, hw, 32.0 * u);
        let locked = lock_sec > 0 && hy > 0;
        rounded(lock_r, 8.0 * u, alpha(if locked { C_GOLD } else { ACCENT }, 0.14));
        let lock_txt = if locked {
            format!("Locked for {} · Early withdrawal charges 10% fee", format_duration(lock_sec))
        } else if hy > 0 {
            if hy_cov_pct > 0.0 {
                format!("Unlocked · Free withdrawal · {:.0}% insured against heists", hy_cov_pct)
            } else {
                "Unlocked · Free withdrawal available (currently uninsured)".to_string()
            }
        } else {
            "No locked funds · Deposits lock for 48 hours".to_string()
        };
        let lock_fit = self.ui.fit(&lock_txt, 12.5, true, hw - 16.0 * u);
        self.ui.text(&lock_fit, hx + 10.0 * u, lock_r.y + lock_r.h / 2.0, 12.5, if locked { C_GOLD } else { ACCENT }, Align::Left, true);

        let hy_qy = hy_r.y + 164.0 * u;
        let hy_qw = (hw - 18.0 * u) / 4.0;
        let hy_presets = [
            ("25% Wallet", wallet / 4),
            ("50% Wallet", wallet / 2),
            ("Max Wallet", wallet),
            ("All Vault", hy),
        ];
        for (i, (lbl, amt)) in hy_presets.iter().enumerate() {
            let br = Rect::new(hx + i as f32 * (hy_qw + 6.0 * u), hy_qy, hy_qw, 30.0 * u);
            if self.ui.button(lbl, br, Style::Ghost) && *amt > 0 {
                self.fields.insert("bank_hy_amt", amt.to_string());
            }
        }

        let mut hy_str = self.field("bank_hy_amt").clone();
        self.ui.text_input("bank_hy_amt", &mut hy_str, Rect::new(hx, hy_qy + 40.0 * u, hw, 42.0 * u), "Amount (min 100 to deposit)...", false, 12);
        self.fields.insert("bank_hy_amt", hy_str.clone());

        let hy_by = hy_qy + 94.0 * u;
        let hy_bw = (hw - 12.0 * u) / 2.0;
        if self.ui.button("Deposit (48h Lock)", Rect::new(hx, hy_by, hy_bw, 44.0 * u), Style::Gold) {
            if let Some(amt) = parse_amount(&hy_str) {
                self.online.post("/api/bank/deposit", json!({"amount": amt, "account": "high_yield"}), Req::BankDeposit);
            } else {
                self.ui.toast("Enter a valid amount to deposit.", C_RED);
            }
        }
        let w_style = if locked { Style::Danger } else { Style::Secondary };
        let w_lbl = if locked { "Withdraw (-10%)" } else { "Withdraw" };
        if self.ui.button(w_lbl, Rect::new(hx + hy_bw + 12.0 * u, hy_by, hy_bw, 44.0 * u), w_style) {
            if let Some(amt) = parse_amount(&hy_str) {
                self.online.post("/api/bank/withdraw", json!({"amount": amt, "account": "high_yield"}), Req::BankWithdraw);
            } else {
                self.ui.toast("Enter a valid amount to withdraw.", C_RED);
            }
        }

        // --- Vault Insurance Store ---
        self.ui.text("Vault Insurance Policies", x, ins_y + 14.0 * u, 19.0, INK, Align::Left, true);
        let active_pill_txt = if ins_active {
            format!("Active: {ins_name}  ·  {} left", format_duration(ins_secs))
        } else {
            "Current: Free SnakeDIC Base (50,000 Savings cap · 0% High-Yield)".to_string()
        };
        let active_pill_fit = self.ui.fit(&active_pill_txt, 13.0, true, (w - 240.0 * u).max(160.0 * u));
        self.ui.text(&active_pill_fit, x + w, ins_y + 14.0 * u, 13.0, if ins_active { ins_col } else { MUTED }, Align::Right, true);

        let cards_y = ins_y + ins_hdr_h;
        let buying_ins = self.online.is_busy(&Req::BankInsuranceBuy);
        for (i, plan) in plans.iter().take(3).enumerate() {
            let pid = plan["id"].as_str().unwrap_or("");
            let pname = plan["name"].as_str().unwrap_or("Insurance");
            let pcol = rgbt(hex(plan["color"].as_str().unwrap_or("#60a5fa")));
            let price = plan["price"].as_i64().unwrap_or(0);
            let days = plan["duration_days"].as_i64().unwrap_or(7);
            let scap = plan["savings_cap"].as_i64().unwrap_or(50_000);
            let hyc = plan["hy_coverage_pct"].as_f64().unwrap_or(0.0);
            let desc = plan["description"].as_str().unwrap_or("");
            let is_mine = ins_active && ins_tier == pid;

            let pr = if wide {
                let pcw = (w - gap * 2.0) / 3.0;
                Rect::new(x + i as f32 * (pcw + gap), cards_y, pcw, ins_card_h)
            } else {
                Rect::new(x, cards_y + i as f32 * (ins_card_h + gap), w, ins_card_h)
            };
            self.ui.card(pr);
            rounded(Rect::new(pr.x, pr.y, pr.w, 5.0 * u), 2.5 * u, pcol);
            if is_mine {
                rounded_outline(pr, 16.0 * u, 2.0, pcol);
            }

            let px = pr.x + 18.0 * u;
            let pw = pr.w - 36.0 * u;
            let name_fit = self.ui.fit(pname, 17.0, true, pw - if is_mine { 72.0 * u } else { 0.0 });
            self.ui.text(&name_fit, px, pr.y + 28.0 * u, 17.0, INK, Align::Left, true);
            if is_mine {
                let br = Rect::new(pr.x + pr.w - 82.0 * u, pr.y + 15.0 * u, 66.0 * u, 24.0 * u);
                rounded(br, 12.0 * u, alpha(pcol, 0.22));
                self.ui.text("ACTIVE", br.x + br.w / 2.0, br.y + br.h / 2.0, 11.0, pcol, Align::Center, true);
            }

            self.ui.text(&format!("{} pts", format_points(price)), px, pr.y + 56.0 * u, 22.0, pcol, Align::Left, true);
            self.ui.text(&format!("/ {days} days"), pr.x + pr.w - 18.0 * u, pr.y + 58.0 * u, 13.0, FAINT, Align::Right, false);

            // Coverage specs
            let spec_r = Rect::new(px, pr.y + 74.0 * u, pw, 48.0 * u);
            rounded(spec_r, 8.0 * u, alpha(pcol, 0.09));
            self.ui.text("Savings Cap", spec_r.x + 10.0 * u, spec_r.y + 14.0 * u, 12.0, MUTED, Align::Left, false);
            self.ui.text(&format_points(scap), spec_r.x + spec_r.w - 10.0 * u, spec_r.y + 14.0 * u, 13.0, INK, Align::Right, true);
            self.ui.text("High-Yield Cover", spec_r.x + 10.0 * u, spec_r.y + 34.0 * u, 12.0, MUTED, Align::Left, false);
            self.ui.text(&format!("{hyc:.0}% loss shielded"), spec_r.x + spec_r.w - 10.0 * u, spec_r.y + 34.0 * u, 13.0, pcol, Align::Right, true);

            let dfit = self.ui.fit(desc, 11.5, false, pw);
            self.ui.text(&dfit, px, pr.y + 138.0 * u, 11.5, MUTED, Align::Left, false);

            let btn_r = Rect::new(px, pr.y + pr.h - 52.0 * u, pw, 38.0 * u);
            let lbl = if buying_ins {
                "Processing..."
            } else if is_mine {
                "Extend +7 Days"
            } else {
                "Buy Policy"
            };
            let style = if is_mine {
                Style::Gold
            } else if wallet >= price {
                Style::Tinted(pcol)
            } else {
                Style::Ghost
            };
            if self.ui.button(lbl, btn_r, style) && !buying_ins {
                if wallet < price {
                    self.ui.toast(format!("Need {} snake points in wallet.", format_points(price)), C_RED);
                } else {
                    self.online.post("/api/bank/insurance/buy", json!({"tier": pid}), Req::BankInsuranceBuy);
                }
            }
        }

        // --- Risk & Portfolio Overview Card ---
        let risk_y = ins_y + ins_block_h + gap;
        let rr = Rect::new(x, risk_y, w, risk_h);
        self.ui.card(rr);
        let rx = rr.x + 20.0 * u;
        let rw = rr.w - 40.0 * u;
        self.ui.text("Portfolio Risk & Interest Summary", rx, rr.y + 26.0 * u, 18.0, INK, Align::Left, true);
        self.ui.text("Interest compounds up to 2,000,000 principal per vault. Risk events run every 6h.",
                     rx, rr.y + 48.0 * u, 13.0, MUTED, Align::Left, false);

        let cols = 4;
        let sw_col = rw / cols as f32;
        let stats = [
            ("Total Insured", format_points(insured), ACCENT),
            ("Exposed to Risk", format!("{} ({:.1}%)", format_points(at_risk), at_risk_pct), if at_risk > 0 { C_GOLD } else { MUTED }),
            ("Lifetime Interest", format!("+{}", format_points(earned)), C_BLUE),
            ("Vault Event Losses", format!("-{}", format_points(lost)), if lost > 0 { C_RED } else { MUTED }),
        ];
        for (i, (k, v, c)) in stats.iter().enumerate() {
            let cx = rx + i as f32 * sw_col;
            self.ui.text(k, cx, rr.y + 84.0 * u, 12.5, MUTED, Align::Left, true);
            let vf = self.ui.fit(v, 20.0, true, sw_col - 12.0 * u);
            self.ui.text(&vf, cx, rr.y + 112.0 * u, 20.0, *c, Align::Left, true);
        }

        self.ui.end_scroll();
    }

    fn bank_market_tab(&mut self, area: Rect) {
        let u = self.ui.u;
        let Some(mkt) = self.online.bank_market.clone() else {
            if !self.online.is_busy(&Req::BankMarket) {
                self.online.get("/api/bank/market", Req::BankMarket);
            }
            self.empty_state(area, "bank", "Loading Snake Stock Exchange...", "Reading live bank reserves, skin market volume, and server income.", None);
            return;
        };

        let logged_in = self.online.logged_in();
        let wallet = mkt["wallet"].as_i64().unwrap_or(0);
        let fee_rate = mkt["fee_rate"].as_f64().unwrap_or(0.015);
        let port_val = mkt["portfolio_value"].as_i64().unwrap_or(0);
        let port_pnl = mkt["portfolio_pnl"].as_i64().unwrap_or(0);
        let metrics = &mkt["metrics"];
        let total_bank = metrics["total_bank_points"].as_i64().unwrap_or(0);
        let depositors = metrics["depositors"].as_i64().unwrap_or(0);
        let loan_vol = metrics["active_loan_volume"].as_i64().unwrap_or(0);
        let active_listings = metrics["active_listings"].as_i64().unwrap_or(0);
        let skin_sales = metrics["skin_sales_24h"].as_i64().unwrap_or(0);
        let skin_vol = metrics["skin_volume_24h"].as_i64().unwrap_or(0);
        let avg_skin = metrics["avg_skin_price_24h"].as_i64().unwrap_or(0);
        let income_24h = metrics["income_24h"].as_i64().unwrap_or(0);
        let earners_24h = metrics["active_earners_24h"].as_i64().unwrap_or(0);
        let sentiment = metrics["sentiment"].as_f64().unwrap_or(0.0);

        let stocks = mkt["stocks"].as_array().cloned().unwrap_or_default();
        if stocks.is_empty() {
            self.empty_state(area, "bank", "Market Closed", "No tickers available yet.", None);
            return;
        }

        let wide = area.w > 860.0 * u;
        let gap = 14.0 * u;
        let strip_h = 82.0 * u;
        let list_h = stocks.len() as f32 * 108.0 * u + 34.0 * u;
        let term_h = 580.0 * u;
        let total_h = strip_h + gap + if wide { list_h.max(term_h) } else { list_h + gap + term_h } + 24.0 * u;

        let off = self.ui.begin_scroll("bank_market", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let y0 = area.y - off;

        // --- Live Economy Fundamentals Strip ---
        let cw = (w - gap * 3.0) / 4.0;
        let pnl_sign = if port_pnl >= 0 { "+" } else { "" };
        let port_sub = if logged_in {
            format!("P&L {pnl_sign}{} · Wallet {}", format_points(port_pnl), format_points(wallet))
        } else {
            "Log in to buy & sell shares".to_string()
        };
        let sent_txt = if sentiment > 0.001 {
            format!("Bullish {:+.0}%", sentiment * 100.0)
        } else if sentiment < -0.001 {
            format!("Cautious {:+.0}%", sentiment * 100.0)
        } else {
            "Neutral".to_string()
        };
        let econ_cards = [
            (
                "Total Bank Vaults",
                format!("{} pts", format_points(total_bank)),
                format!("{depositors} depositors · {} in loans", format_points(loan_vol)),
                C_BLUE,
            ),
            (
                "Skin Market (24h)",
                format!("{skin_sales} sales · {} vol", format_points(skin_vol)),
                format!("Avg {} · {active_listings} active listings", format_points(avg_skin)),
                C_PURPLE,
            ),
            (
                "Server Income (24h)",
                format!("{} pts", format_points(income_24h)),
                format!("{earners_24h} earners · {sent_txt}"),
                ACCENT,
            ),
            (
                "Your Stock Portfolio",
                if logged_in { format!("{} pts", format_points(port_val)) } else { "Guest View".to_string() },
                port_sub,
                if logged_in && port_pnl < 0 { C_RED } else if logged_in && port_pnl > 0 { ACCENT } else { C_GOLD },
            ),
        ];

        for (i, (lbl, val, sub, col)) in econ_cards.iter().enumerate() {
            let cr = Rect::new(x + i as f32 * (cw + gap), y0, cw, strip_h);
            self.ui.card(cr);
            rounded(Rect::new(cr.x, cr.y + 10.0 * u, 4.0 * u, cr.h - 20.0 * u), 2.0 * u, *col);
            self.ui.text(lbl, cr.x + 14.0 * u, cr.y + 20.0 * u, 12.5, MUTED, Align::Left, true);
            let vfit = self.ui.fit(val, 20.0, true, cr.w - 24.0 * u);
            self.ui.text(&vfit, cr.x + 14.0 * u, cr.y + 44.0 * u, 20.0, *col, Align::Left, true);
            let sfit = self.ui.fit(sub, 11.5, false, cr.w - 24.0 * u);
            self.ui.text(&sfit, cr.x + 14.0 * u, cr.y + 66.0 * u, 11.5, FAINT, Align::Left, false);
        }

        let main_y = y0 + strip_h + gap;
        let (list_x, list_w, term_x, term_w, term_y) = if wide {
            let lw = (w * 0.36).clamp(290.0 * u, 400.0 * u);
            (x, lw, x + lw + gap, w - lw - gap, main_y)
        } else {
            (x, w, x, w, main_y + list_h + gap)
        };

        // Determine selected symbol
        let sel_sym = self.fields.get("bank_stock_sel").cloned().unwrap_or_else(|| "SNKB".to_string());
        let sel_idx = stocks
            .iter()
            .position(|s| s["symbol"].as_str() == Some(sel_sym.as_str()))
            .unwrap_or(0);

        // --- Left Column: Ticker List ---
        self.ui.text("Live Tickers (Economy-Backed)", list_x, main_y + 14.0 * u, 16.0, INK, Align::Left, true);
        let mut ty = main_y + 34.0 * u;
        for (idx, st) in stocks.iter().enumerate() {
            let sym = st["symbol"].as_str().unwrap_or("???");
            let name = st["name"].as_str().unwrap_or("");
            let sector = st["sector"].as_str().unwrap_or("");
            let scol = rgbt(hex(st["color"].as_str().unwrap_or("#60a5fa")));
            let price = st["price"].as_i64().unwrap_or(100);
            let chg_pct = st["change_pct"].as_f64().unwrap_or(0.0);
            let shares = st["shares"].as_i64().unwrap_or(0);
            let hist: Vec<f64> = st["history"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_f64()).collect())
                .unwrap_or_default();

            let tr = Rect::new(list_x, ty, list_w, 98.0 * u);
            let selected = idx == sel_idx;
            let hovered = self.ui.hover(tr);
            self.ui.card_colored(tr, if selected { CARD_HI } else if hovered { mix(CARD, CARD_HI, 0.5) } else { CARD });
            rounded(Rect::new(tr.x, tr.y + 10.0 * u, 5.0 * u, tr.h - 20.0 * u), 2.5 * u, scol);
            if selected {
                rounded_outline(tr, 16.0 * u, 2.0, scol);
            }
            if hovered {
                self.ui.hand = true;
            }
            if self.ui.pressed(tr) {
                self.fields.insert("bank_stock_sel", sym.to_string());
                self.sfx.play("click");
            }

            let lx = tr.x + 16.0 * u;
            self.ui.text(sym, lx, tr.y + 24.0 * u, 18.0, scol, Align::Left, true);
            let sec_fit = self.ui.fit(sector, 11.0, false, 110.0 * u);
            self.ui.text(&sec_fit, lx + 64.0 * u, tr.y + 24.0 * u, 11.0, FAINT, Align::Left, false);
            let nfit = self.ui.fit(name, 12.5, false, list_w - 140.0 * u);
            self.ui.text(&nfit, lx, tr.y + 46.0 * u, 12.5, MUTED, Align::Left, false);

            // Price & change on top-right
            self.ui.text(&format!("{} pts", format_points(price)), tr.x + tr.w - 14.0 * u, tr.y + 24.0 * u, 18.0, INK, Align::Right, true);
            let ccol = if chg_pct > 0.01 { ACCENT } else if chg_pct < -0.01 { C_RED } else { MUTED };
            self.ui.text(&format!("{chg_pct:+.1}%"), tr.x + tr.w - 14.0 * u, tr.y + 46.0 * u, 12.5, ccol, Align::Right, true);

            // Sparkline + owned badge on bottom row
            let spark_w = (tr.w - 120.0 * u).max(80.0 * u);
            draw_sparkline(Rect::new(lx, tr.y + 62.0 * u, spark_w, 24.0 * u), &hist, scol, 2.0 * u);
            if shares > 0 {
                self.ui.text(&format!("Own: {shares}"), tr.x + tr.w - 14.0 * u, tr.y + 76.0 * u, 12.5, C_GOLD, Align::Right, true);
            } else {
                self.ui.text("Click to trade", tr.x + tr.w - 14.0 * u, tr.y + 76.0 * u, 11.0, FAINT, Align::Right, false);
            }

            ty += 108.0 * u;
        }

        // --- Right Column: Trading Terminal for Selected Stock ---
        let st = &stocks[sel_idx];
        let sym = st["symbol"].as_str().unwrap_or("SNKB");
        let name = st["name"].as_str().unwrap_or("");
        let sector = st["sector"].as_str().unwrap_or("");
        let scol = rgbt(hex(st["color"].as_str().unwrap_or("#60a5fa")));
        let price = st["price"].as_i64().unwrap_or(100);
        let target_px = st["target_price"].as_i64().unwrap_or(price);
        let chg = st["change"].as_i64().unwrap_or(0);
        let chg_pct = st["change_pct"].as_f64().unwrap_or(0.0);
        let high = st["high"].as_i64().unwrap_or(price);
        let low = st["low"].as_i64().unwrap_or(price);
        let driver = st["driver_label"].as_str().unwrap_or("");
        let desc = st["description"].as_str().unwrap_or("");
        let shares = st["shares"].as_i64().unwrap_or(0);
        let avg_cost = st["avg_cost"].as_f64().unwrap_or(0.0);
        let pos_val = st["value"].as_i64().unwrap_or(0);
        let pos_pnl = st["pnl"].as_i64().unwrap_or(0);
        let pos_pnl_pct = st["pnl_pct"].as_f64().unwrap_or(0.0);
        let hist: Vec<f64> = st["history"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_f64()).collect())
            .unwrap_or_default();

        let tr = Rect::new(term_x, term_y, term_w, term_h);
        self.ui.card(tr);
        let tx = tr.x + 22.0 * u;
        let tw = tr.w - 44.0 * u;

        // Terminal Header
        let tag_r = Rect::new(tx, tr.y + 18.0 * u, 68.0 * u, 30.0 * u);
        rounded(tag_r, 8.0 * u, alpha(scol, 0.22));
        self.ui.text(sym, tag_r.x + tag_r.w / 2.0, tag_r.y + tag_r.h / 2.0, 16.0, scol, Align::Center, true);
        let hname = self.ui.fit(name, 20.0, true, tw - 240.0 * u);
        self.ui.text(&hname, tx + 78.0 * u, tr.y + 28.0 * u, 20.0, INK, Align::Left, true);
        self.ui.text(sector, tx + 78.0 * u, tr.y + 48.0 * u, 12.0, MUTED, Align::Left, false);

        self.ui.text(&format!("{} pts", format_points(price)), tr.x + tr.w - 22.0 * u, tr.y + 28.0 * u, 26.0, INK, Align::Right, true);
        let ccol = if chg_pct > 0.01 { ACCENT } else if chg_pct < -0.01 { C_RED } else { MUTED };
        self.ui.text(
            &format!("{chg:+} ({chg_pct:+.1}%) · Fair ~{}", format_points(target_px)),
            tr.x + tr.w - 22.0 * u,
            tr.y + 52.0 * u,
            12.5,
            ccol,
            Align::Right,
            true,
        );

        // Full Price History Chart
        let chart_box = Rect::new(tx, tr.y + 68.0 * u, tw, 178.0 * u);
        rounded(chart_box, 12.0 * u, darken(CARD, 0.28));
        rounded_outline(chart_box, 12.0 * u, 1.0, alpha(LINE, 0.7));

        let pad_l = 58.0 * u;
        let pad_r = 16.0 * u;
        let pad_t = 18.0 * u;
        let pad_b = 26.0 * u;
        let plot = Rect::new(
            chart_box.x + pad_l,
            chart_box.y + pad_t,
            (chart_box.w - pad_l - pad_r).max(40.0 * u),
            (chart_box.h - pad_t - pad_b).max(40.0 * u),
        );

        let min_v = hist.iter().cloned().chain(std::iter::once(target_px as f64)).fold(f64::INFINITY, f64::min);
        let max_v = hist.iter().cloned().chain(std::iter::once(target_px as f64)).fold(f64::NEG_INFINITY, f64::max);
        let lo_y = (min_v * 0.96).floor();
        let hi_y = (max_v * 1.04).ceil().max(lo_y + 4.0);
        let span_y = hi_y - lo_y;

        // Horizontal grid lines + y-axis labels
        for step in 0..=2 {
            let frac = step as f32 / 2.0;
            let gy = plot.y + plot.h - frac * plot.h;
            let gv = (lo_y + span_y * frac as f64).round() as i64;
            draw_line(plot.x, gy, plot.x + plot.w, gy, 1.0, alpha(LINE, 0.45));
            self.ui.text(&format_points(gv), chart_box.x + pad_l - 8.0 * u, gy, 11.0, FAINT, Align::Right, false);
        }

        // Economy fair-value reference line
        let target_norm = ((target_px as f64 - lo_y) / span_y).clamp(0.0, 1.0) as f32;
        let target_y = plot.y + plot.h - target_norm * plot.h;
        draw_line(plot.x, target_y, plot.x + plot.w, target_y, 1.2, alpha(C_GOLD, 0.45));
        self.ui.text("Fair Value", plot.x + plot.w - 4.0 * u, target_y - 8.0 * u, 10.5, alpha(C_GOLD, 0.8), Align::Right, true);

        // Plot price curve
        if hist.len() >= 2 {
            let step_x = plot.w / (hist.len() - 1) as f32;
            let mut prev = Vec2::ZERO;
            for (i, &v) in hist.iter().enumerate() {
                let px = plot.x + i as f32 * step_x;
                let norm = ((v - lo_y) / span_y).clamp(0.0, 1.0) as f32;
                let py = plot.y + plot.h - norm * plot.h;
                let cur = vec2(px, py);
                if i > 0 {
                    draw_line(prev.x, prev.y, cur.x, cur.y, 2.8 * u, scol);
                }
                // Subtle drop-to-axis fill tick
                draw_line(cur.x, cur.y, cur.x, plot.y + plot.h, 1.0, alpha(scol, 0.08));
                prev = cur;
            }
            glow(prev.x, prev.y, 12.0 * u, scol, 0.35);
            draw_circle(prev.x, prev.y, 4.2 * u, scol);
            draw_circle(prev.x, prev.y, 2.0 * u, WHITE);
        }
        let foot = format!("{} ticks (updates every 5m from live server metrics)  ·  High {}  ·  Low {}", hist.len(), format_points(high), format_points(low));
        let ffit = self.ui.fit(&foot, 11.0, false, chart_box.w - 20.0 * u);
        self.ui.text(&ffit, chart_box.x + 12.0 * u, chart_box.y + chart_box.h - 10.0 * u, 11.0, FAINT, Align::Left, false);

        // Economy Driver Box
        let drv_r = Rect::new(tx, chart_box.y + chart_box.h + 12.0 * u, tw, 72.0 * u);
        rounded(drv_r, 10.0 * u, alpha(scol, 0.10));
        self.ui.text(&format!("Economy Driver: {driver}"), drv_r.x + 12.0 * u, drv_r.y + 18.0 * u, 13.0, scol, Align::Left, true);
        self.ui.wrapped(desc, drv_r.x + 12.0 * u, drv_r.y + 38.0 * u, drv_r.w - 24.0 * u, 12.0, MUTED, false);

        // Position Stats Strip
        let pos_y = drv_r.y + drv_r.h + 14.0 * u;
        let pos_w = tw / 4.0;
        let pnl_col = if pos_pnl > 0 { ACCENT } else if pos_pnl < 0 { C_RED } else { MUTED };
        let pos_items = [
            ("Owned Shares", format_points(shares), INK),
            ("Avg Cost", if shares > 0 { format!("{avg_cost:.1}") } else { "-".to_string() }, MUTED),
            ("Position Value", format_points(pos_val), C_GOLD),
            ("Unrealized P&L", if shares > 0 { format!("{pos_pnl:+} ({pos_pnl_pct:+.1}%)") } else { "-".to_string() }, pnl_col),
        ];
        for (i, (k, v, c)) in pos_items.iter().enumerate() {
            let px = tx + i as f32 * pos_w;
            self.ui.text(k, px, pos_y + 10.0 * u, 11.5, FAINT, Align::Left, true);
            let vf = self.ui.fit(v, 16.0, true, pos_w - 8.0 * u);
            self.ui.text(&vf, px, pos_y + 32.0 * u, 16.0, *c, Align::Left, true);
        }

        // Trade Order Ticket
        let ord_y = pos_y + 52.0 * u;
        if !logged_in {
            let lr = Rect::new(tx, ord_y + 14.0 * u, tw, 46.0 * u);
            if self.ui.button("Log in to buy & sell shares", lr, Style::Primary) {
                self.go(Screen::Profile);
            }
        } else {
            // Quick share buttons
            let max_buy = if price > 0 {
                let unit_with_fee = (price as f64) * (1.0 + fee_rate);
                ((wallet as f64) / unit_with_fee).floor().max(0.0) as i64
            } else {
                0
            };
            let qw = (tw - 24.0 * u) / 5.0;
            let qbtns = [("1", 1i64), ("5", 5), ("25", 25), ("Max Buy", max_buy), ("All Owned", shares)];
            for (i, (lbl, qty)) in qbtns.iter().enumerate() {
                let br = Rect::new(tx + i as f32 * (qw + 6.0 * u), ord_y, qw, 30.0 * u);
                if self.ui.button(lbl, br, Style::Ghost) && *qty > 0 {
                    self.fields.insert("bank_stock_qty", qty.to_string());
                }
            }

            let mut qty_str = self.field("bank_stock_qty").clone();
            if qty_str.is_empty() {
                qty_str = "1".to_string();
                self.fields.insert("bank_stock_qty", qty_str.clone());
            }
            self.ui.text_input("bank_stock_qty", &mut qty_str, Rect::new(tx, ord_y + 38.0 * u, tw, 40.0 * u), "Number of shares...", false, 7);
            self.fields.insert("bank_stock_qty", qty_str.clone());

            let qty = parse_amount(&qty_str).unwrap_or(0);
            let gross = qty.saturating_mul(price);
            let fee = if gross > 0 { ((gross as f64) * fee_rate).round().max(1.0) as i64 } else { 0 };
            let buy_total = gross + fee;
            let sell_net = (gross - fee).max(0);
            let prev = if qty > 0 {
                format!(
                    "Buy {qty} {sym}: {} pts (1.5% fee {})  ·  Sell {qty}: +{} pts net",
                    format_points(buy_total), format_points(fee), format_points(sell_net)
                )
            } else {
                "Enter share count to preview trade cost and 1.5% brokerage fee.".to_string()
            };
            let pfit = self.ui.fit(&prev, 12.0, false, tw);
            self.ui.text(&pfit, tx, ord_y + 92.0 * u, 12.0, MUTED, Align::Left, false);

            let trading = self.online.is_busy(&Req::BankStockBuy) || self.online.is_busy(&Req::BankStockSell);
            let bw = (tw - 16.0 * u) / 3.0;
            let btn_y = ord_y + 108.0 * u;
            if self.ui.button(if trading { "..." } else { "Buy Shares" }, Rect::new(tx, btn_y, bw, 44.0 * u), Style::Primary) && !trading {
                if qty > 0 {
                    self.online.post("/api/bank/stocks/buy", json!({"symbol": sym, "shares": qty}), Req::BankStockBuy);
                } else {
                    self.ui.toast("Enter at least 1 share to buy.", C_RED);
                }
            }
            if self.ui.button("Sell Shares", Rect::new(tx + bw + 8.0 * u, btn_y, bw, 44.0 * u), Style::Danger) && !trading {
                if qty > 0 {
                    self.online.post("/api/bank/stocks/sell", json!({"symbol": sym, "shares": qty}), Req::BankStockSell);
                } else {
                    self.ui.toast("Enter at least 1 share to sell.", C_RED);
                }
            }
            if self.ui.button("Sell All", Rect::new(tx + (bw + 8.0 * u) * 2.0, btn_y, bw, 44.0 * u), Style::Secondary) && !trading {
                if shares > 0 {
                    self.online.post("/api/bank/stocks/sell", json!({"symbol": sym, "shares": "all"}), Req::BankStockSell);
                } else {
                    self.ui.toast(format!("You don't own any {sym} shares."), C_RED);
                }
            }
        }

        self.ui.end_scroll();
    }

    fn bank_loans_tab(&mut self, area: Rect, bank: &Value) {
        let u = self.ui.u;
        let wide = area.w > 840.0 * u;
        let gap = 16.0 * u;
        let credit = &bank["credit"];
        let active_loans = bank["active_loans"].as_array().cloned().unwrap_or_default();
        let past_loans = bank["past_loans"].as_array().cloned().unwrap_or_default();
        let garnishing = bank["garnishing"] == true;

        let top_h = 310.0 * u;
        let warn_h = if garnishing { 48.0 * u + gap } else { 0.0 };
        let active_h = 40.0 * u + (active_loans.len().max(1) as f32) * 124.0 * u;
        let past_h = if past_loans.is_empty() { 0.0 } else { 44.0 * u + (past_loans.len().min(8) as f32) * 44.0 * u + 16.0 * u };
        let total_h = warn_h + if wide { top_h } else { top_h * 2.0 + gap } + gap + active_h + gap + past_h + 24.0 * u;

        let off = self.ui.begin_scroll("bank_loans", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let mut y = area.y - off;

        if garnishing {
            let wr = Rect::new(x, y, w, 48.0 * u);
            rounded(wr, 12.0 * u, alpha(C_RED, 0.18));
            rounded_outline(wr, 12.0 * u, 1.5, C_RED);
            self.ui.text("OVERDUE LOAN ALERT: 30% of positive gameplay earnings are garnished automatically until repaid. New loans are blocked.",
                         wr.x + 18.0 * u, wr.y + wr.h / 2.0, 14.0, C_RED, Align::Left, true);
            y += wr.h + gap;
        }

        let (cred_r, apply_r) = if wide {
            let cw = (w - gap) / 2.0;
            let r1 = Rect::new(x, y, cw, top_h);
            let r2 = Rect::new(x + cw + gap, y, cw, top_h);
            y += top_h + gap;
            (r1, r2)
        } else {
            let r1 = Rect::new(x, y, w, top_h);
            let r2 = Rect::new(x, y + top_h + gap, w, top_h);
            y += top_h * 2.0 + gap * 2.0;
            (r1, r2)
        };

        // --- Credit Score Card ---
        self.ui.card(cred_r);
        let cx = cred_r.x + 20.0 * u;
        let cw = cred_r.w - 40.0 * u;
        let score = credit["score"].as_i64().unwrap_or(620);
        let tier = credit["tier"].as_str().unwrap_or("Fair");
        let tcol = rgbt(hex(credit["color"].as_str().unwrap_or("#f59e0b")));
        let min_s = credit["min"].as_i64().unwrap_or(300);
        let max_s = credit["max"].as_i64().unwrap_or(850);

        self.ui.text("Credit Score", cx, cred_r.y + 24.0 * u, 19.0, INK, Align::Left, true);
        let badge = Rect::new(cred_r.x + cred_r.w - 130.0 * u, cred_r.y + 12.0 * u, 110.0 * u, 28.0 * u);
        rounded(badge, 14.0 * u, alpha(tcol, 0.2));
        self.ui.text(tier, badge.x + badge.w / 2.0, badge.y + badge.h / 2.0, 13.0, tcol, Align::Center, true);

        self.ui.text(&format!("{score}"), cx, cred_r.y + 62.0 * u, 36.0, tcol, Align::Left, true);
        self.ui.text(&format!("/ {max_s}"), cx + 82.0 * u, cred_r.y + 68.0 * u, 16.0, MUTED, Align::Left, true);

        let frac = ((score - min_s) as f32 / (max_s - min_s).max(1) as f32).clamp(0.0, 1.0);
        progress(Rect::new(cx, cred_r.y + 90.0 * u, cw, 12.0 * u), frac, tcol);

        // 4 FICO-style factors
        let factors = [
            ("Payment History (35%)", credit["factors"]["payment_history"].as_f64().unwrap_or(70.0), ACCENT),
            ("Credit Utilization (30%)", credit["factors"]["utilization"].as_f64().unwrap_or(80.0), C_BLUE),
            ("Account Standing (20%)", credit["factors"]["account_standing"].as_f64().unwrap_or(0.0), C_PURPLE),
            ("Credit Experience (15%)", credit["factors"]["credit_experience"].as_f64().unwrap_or(0.0), C_GOLD),
        ];
        for (i, (fname, fval, fcol)) in factors.iter().enumerate() {
            let fy = cred_r.y + 116.0 * u + i as f32 * 36.0 * u;
            self.ui.text(fname, cx, fy + 8.0 * u, 12.5, MUTED, Align::Left, false);
            self.ui.text(&format!("{fval:.0}/100"), cx + cw, fy + 8.0 * u, 12.5, INK, Align::Right, true);
            progress(Rect::new(cx, fy + 20.0 * u, cw, 7.0 * u), (*fval as f32 / 100.0).clamp(0.0, 1.0), *fcol);
        }

        let on_time = credit["stats"]["on_time_loans"].as_i64().unwrap_or(0);
        let late = credit["stats"]["late_loans"].as_i64().unwrap_or(0);
        let defaults = credit["stats"]["defaults"].as_i64().unwrap_or(0);
        let stat_str = format!("On-time: {on_time}   ·   Late: {late}   ·   Defaults: {defaults}");
        self.ui.text(&stat_str, cx, cred_r.y + cred_r.h - 22.0 * u, 12.5, FAINT, Align::Left, true);

        // --- Loan Application Card ---
        self.ui.card(apply_r);
        let ax = apply_r.x + 20.0 * u;
        let aw = apply_r.w - 40.0 * u;
        let avail = credit["available_credit"].as_i64().unwrap_or(0);
        let daily_rate = credit["daily_rate"].as_f64().unwrap_or(0.05);
        let max_term = credit["max_term_days"].as_i64().unwrap_or(5).max(1) as i32;
        let max_active = credit["max_active_loans"].as_i64().unwrap_or(1);
        let starter_limited = credit["starter_limited"] == true;

        self.ui.text("Apply for a Loan", ax, apply_r.y + 24.0 * u, 19.0, INK, Align::Left, true);
        self.ui.text(&format!("{:.1}% / day", daily_rate * 100.0), apply_r.x + apply_r.w - 20.0 * u, apply_r.y + 24.0 * u, 15.0, C_GOLD, Align::Right, true);

        let avail_line = format!("Available credit: {} pts  ·  Up to {max_active} active  ·  2% origination fee", format_points(avail));
        let avail_fit = self.ui.fit(&avail_line, 12.5, false, aw);
        self.ui.text(&avail_fit, ax, apply_r.y + 48.0 * u, 12.5, MUTED, Align::Left, false);

        if starter_limited {
            self.ui.text("Starter cap (5,000) active until 500 earned or 1 repaid loan.", ax, apply_r.y + 68.0 * u, 12.0, C_GOLD, Align::Left, true);
        }

        // Presets
        let py = apply_r.y + 88.0 * u;
        let pw = (aw - 12.0 * u) / 3.0;
        for (i, (lbl, amt)) in [("1,000", 1000i64), ("5,000", 5000), ("Max Credit", avail)].iter().enumerate() {
            let br = Rect::new(ax + i as f32 * (pw + 6.0 * u), py, pw, 28.0 * u);
            if self.ui.button(lbl, br, Style::Ghost) && *amt >= 500 {
                self.fields.insert("bank_loan_amt", (*amt).min(avail).to_string());
            }
        }

        let mut loan_str = self.field("bank_loan_amt").clone();
        self.ui.text_input("bank_loan_amt", &mut loan_str, Rect::new(ax, py + 36.0 * u, aw, 40.0 * u), "Loan amount (min 500)...", false, 10);
        self.fields.insert("bank_loan_amt", loan_str.clone());

        // Term stepper
        let ty = py + 88.0 * u;
        self.ui.text("Term (days)", ax, ty + 20.0 * u, 14.0, INK, Align::Left, true);
        let cur_term = self.fields.get("bank_loan_term").and_then(|s| s.parse::<i32>().ok()).unwrap_or(3).clamp(1, max_term);
        let new_term = self.ui.stepper("bank_loan_term", cur_term, 1, max_term, Rect::new(ax + 110.0 * u, ty, 150.0 * u, 38.0 * u));
        self.fields.insert("bank_loan_term", new_term.to_string());
        self.ui.text(&format!("Max {max_term}d"), ax + 272.0 * u, ty + 20.0 * u, 12.5, FAINT, Align::Left, false);

        // Live preview
        let preview_amt = parse_amount(&loan_str).unwrap_or(0);
        let fee = if preview_amt > 0 { ((preview_amt as f64) * 0.02).round().max(10.0) as i64 } else { 0 };
        let net = (preview_amt - fee).max(0);
        let est_int = ((preview_amt as f64) * daily_rate * new_term as f64).ceil() as i64;
        let prev_txt = if preview_amt >= 500 {
            format!("You receive {} (fee {}) · Full-term est. repay: {}", format_points(net), format_points(fee), format_points(preview_amt + est_int))
        } else {
            "Enter 500 or more to preview disbursement and fees.".to_string()
        };
        let prev_fit = self.ui.fit(&prev_txt, 12.5, false, aw);
        self.ui.text(&prev_fit, ax, ty + 54.0 * u, 12.5, MUTED, Align::Left, false);

        if self.ui.button("Apply for Loan", Rect::new(ax, apply_r.y + apply_r.h - 58.0 * u, aw, 42.0 * u), Style::Primary) {
            if let Some(amt) = parse_amount(&loan_str) {
                self.online.post("/api/bank/loan/apply", json!({"amount": amt, "term_days": new_term}), Req::BankLoanApply);
            } else {
                self.ui.toast("Enter a valid loan amount (min 500).", C_RED);
            }
        }

        // --- Active Loans ---
        self.ui.text(&format!("Active Loans ({})", active_loans.len()), x, y + 16.0 * u, 18.0, INK, Align::Left, true);
        y += 34.0 * u;

        if active_loans.is_empty() {
            let er = Rect::new(x, y, w, 68.0 * u);
            self.ui.card(er);
            self.ui.text("No active loans. Your credit line is completely clear!", er.x + 20.0 * u, er.y + er.h / 2.0, 15.0, MUTED, Align::Left, false);
            y += er.h + gap;
        } else {
            for loan in &active_loans {
                let lid = loan["id"].as_i64().unwrap_or(0);
                let principal = loan["principal"].as_i64().unwrap_or(0);
                let rem_p = loan["remaining_principal"].as_i64().unwrap_or(0);
                let acc_i = loan["accrued_interest"].as_i64().unwrap_or(0);
                let late_f = loan["late_fees"].as_i64().unwrap_or(0);
                let owed = loan["total_owed"].as_i64().unwrap_or(0);
                let secs = loan["seconds_left"].as_i64().unwrap_or(0);
                let status = loan["status"].as_str().unwrap_or("active");
                let overdue = loan["overdue"] == true;
                let rate = loan["daily_rate"].as_f64().unwrap_or(0.0);

                let lr = Rect::new(x, y, w, 112.0 * u);
                self.ui.card(lr);
                let scol = if status == "defaulted" { C_RED } else if overdue { C_GOLD } else { ACCENT };
                rounded(Rect::new(lr.x, lr.y + 10.0 * u, 5.0 * u, lr.h - 20.0 * u), 2.5 * u, scol);

                let lx = lr.x + 20.0 * u;
                self.ui.text(&format!("Loan #{lid}  ·  {}", status.to_uppercase()), lx, lr.y + 24.0 * u, 16.0, scol, Align::Left, true);
                let due_txt = if secs >= 0 {
                    format!("Due in {}  ·  {:.1}%/day", format_duration(secs), rate * 100.0)
                } else {
                    format!("OVERDUE by {}  ·  {:.1}%/day", format_duration(secs), rate * 100.0)
                };
                self.ui.text(&due_txt, lx, lr.y + 46.0 * u, 13.0, if overdue { C_RED } else { MUTED }, Align::Left, false);

                let detail = format!(
                    "Owed: {}  (Principal {} / {}  ·  Interest {}  ·  Late fees {})",
                    format_points(owed), format_points(rem_p), format_points(principal), format_points(acc_i), format_points(late_f)
                );
                let dfit = self.ui.fit(&detail, 13.0, true, lr.w - 380.0 * u);
                self.ui.text(&dfit, lx, lr.y + 78.0 * u, 13.0, INK, Align::Left, true);

                // Repay controls on right
                let rx = lr.x + lr.w - 348.0 * u;
                let mut part_str = self.fields.get("bank_repay_amt").cloned().unwrap_or_default();
                let in_r = Rect::new(rx, lr.y + 34.0 * u, 118.0 * u, 40.0 * u);
                self.ui.text_input(&format!("bank_repay_{lid}"), &mut part_str, in_r, "Partial...", false, 10);
                self.fields.insert("bank_repay_amt", part_str.clone());

                if self.ui.button("Pay Part", Rect::new(rx + 124.0 * u, lr.y + 34.0 * u, 94.0 * u, 40.0 * u), Style::Secondary) {
                    if let Some(amt) = parse_amount(&part_str) {
                        self.online.post("/api/bank/loan/repay", json!({"loan_id": lid, "amount": amt}), Req::BankLoanRepay);
                    } else {
                        self.ui.toast("Enter a repayment amount or click Pay Full.", C_RED);
                    }
                }
                if self.ui.button("Pay Full", Rect::new(rx + 224.0 * u, lr.y + 34.0 * u, 108.0 * u, 40.0 * u), Style::Gold) {
                    self.online.post("/api/bank/loan/repay", json!({"loan_id": lid, "amount": "all"}), Req::BankLoanRepay);
                }

                y += lr.h + 12.0 * u;
            }
            y += 4.0 * u;
        }

        // --- Past Loans ---
        if !past_loans.is_empty() {
            self.ui.text("Past Loans", x, y + 16.0 * u, 17.0, MUTED, Align::Left, true);
            y += 32.0 * u;
            for loan in past_loans.iter().take(8) {
                let lid = loan["id"].as_i64().unwrap_or(0);
                let principal = loan["principal"].as_i64().unwrap_or(0);
                let total_paid = loan["total_paid"].as_i64().unwrap_or(0);
                let status = loan["status"].as_str().unwrap_or("repaid");
                let repaid_at = short_date(loan["repaid_at"].as_str().unwrap_or(""));
                let pr = Rect::new(x, y, w, 38.0 * u);
                rounded(pr, 10.0 * u, CARD);
                let scol = if status == "repaid" { ACCENT } else { C_GOLD };
                self.ui.text(&format!("Loan #{lid}  ·  {}", status.replace('_', " ")), pr.x + 14.0 * u, pr.y + pr.h / 2.0, 13.5, scol, Align::Left, true);
                self.ui.text(
                    &format!("Borrowed {}  ·  Total paid {}", format_points(principal), format_points(total_paid)),
                    pr.x + pr.w * 0.48,
                    pr.y + pr.h / 2.0,
                    13.0,
                    INK,
                    Align::Center,
                    false,
                );
                self.ui.text(&repaid_at, pr.x + pr.w - 14.0 * u, pr.y + pr.h / 2.0, 12.5, FAINT, Align::Right, false);
                y += 44.0 * u;
            }
        }

        self.ui.end_scroll();
    }

    fn bank_events_tab(&mut self, area: Rect, bank: &Value) {
        let u = self.ui.u;
        let wide = area.w > 860.0 * u;
        let gap = 16.0 * u;
        let events = bank["events"].as_array().cloned().unwrap_or_default();
        let txs = bank["transactions"].as_array().cloned().unwrap_or_default();

        let ev_h = 34.0 * u + (events.len().max(1) as f32) * 96.0 * u;
        let tx_h = 34.0 * u + (txs.len().max(1) as f32) * 52.0 * u;
        let total_h = if wide { ev_h.max(tx_h) + 20.0 * u } else { ev_h + gap + tx_h + 20.0 * u };

        let off = self.ui.begin_scroll("bank_events", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let y0 = area.y - off;

        let (ev_x, ev_w, tx_x, tx_w, tx_y0) = if wide {
            let cw = (w - gap) / 2.0;
            (x, cw, x + cw + gap, cw, y0)
        } else {
            (x, w, x, w, y0 + ev_h + gap)
        };

        // Left: Global Vault Events
        self.ui.text("Global Vault Risk Events", ev_x, y0 + 14.0 * u, 18.0, INK, Align::Left, true);
        let mut ey = y0 + 34.0 * u;
        if events.is_empty() {
            let er = Rect::new(ev_x, ey, ev_w, 72.0 * u);
            self.ui.card(er);
            self.ui.text("No global vault events recorded yet.", er.x + 18.0 * u, er.y + er.h / 2.0, 14.0, MUTED, Align::Left, false);
        } else {
            for ev in &events {
                self.draw_bank_event_card(Rect::new(ev_x, ey, ev_w, 86.0 * u), ev);
                ey += 96.0 * u;
            }
        }

        // Right: Personal Transactions
        self.ui.text("Your Bank Activity", tx_x, tx_y0 + 14.0 * u, 18.0, INK, Align::Left, true);
        let mut ty = tx_y0 + 34.0 * u;
        if txs.is_empty() {
            let tr = Rect::new(tx_x, ty, tx_w, 72.0 * u);
            self.ui.card(tr);
            self.ui.text("No transactions yet. Deposit snake points or buy a stock to get started!", tr.x + 18.0 * u, tr.y + tr.h / 2.0, 14.0, MUTED, Align::Left, false);
        } else {
            for tx in &txs {
                let tr = Rect::new(tx_x, ty, tx_w, 46.0 * u);
                rounded(tr, 10.0 * u, CARD);
                let amt = tx["amount"].as_i64().unwrap_or(0);
                let detail = tx["detail"].as_str().unwrap_or("");
                let when = short_date(tx["created"].as_str().unwrap_or(""));
                let col = if amt > 0 { ACCENT } else if amt < 0 { C_RED } else { MUTED };
                let sign = if amt > 0 { "+" } else { "" };
                let dfit = self.ui.fit(detail, 13.0, true, tr.w - 150.0 * u);
                self.ui.text(&dfit, tr.x + 14.0 * u, tr.y + 16.0 * u, 13.0, INK, Align::Left, true);
                self.ui.text(&when, tr.x + 14.0 * u, tr.y + 34.0 * u, 11.0, FAINT, Align::Left, false);
                self.ui.text(&format!("{sign}{}", format_points(amt)), tr.x + tr.w - 14.0 * u, tr.y + tr.h / 2.0, 15.0, col, Align::Right, true);
                ty += 52.0 * u;
            }
        }

        self.ui.end_scroll();
    }

    fn bank_guide_tab(&mut self, area: Rect) {
        let u = self.ui.u;
        let wide = area.w > 820.0 * u;
        let gap = 16.0 * u;

        let sections: [(&str, Color, &[&str]); 6] = [
            (
                "1. Savings & High-Yield Vaults",
                ACCENT,
                &[
                    "Standard Savings pays 3.0% daily compound interest with free withdrawals anytime.",
                    "High-Yield Risk Vault pays 7.5% daily compound interest, but locks each deposit for 48 hours (10% fee if withdrawn early).",
                    "Interest compounds continuously up to 2,000,000 principal per vault.",
                ],
            ),
            (
                "2. SnakeDIC & Buyable Vault Insurance",
                C_GOLD,
                &[
                    "Every 6 hours, a global vault event can hit: Bull Run Boom (bonus returns), Market Dip, or Vault Heist.",
                    "Everyone gets free SnakeDIC base protection for the first 50,000 in Standard Savings (High-Yield starts uninsured).",
                    "Buy 7-day policies in Vaults & Insurance: Silver (3,500 pts · 250k cap · 35% HY cover), Gold (12,000 pts · 1M cap · 65% HY), or Platinum (35,000 pts · 5M cap · 90% HY). Re-buying extends up to 30 days.",
                ],
            ),
            (
                "3. Snake Stock Exchange (Live Economy)",
                C_PURPLE,
                &[
                    "Four economy-backed stocks update every 5 minutes from real server activity (1.5% brokerage fee on buy/sell):",
                    "• SNKB (OpenSnake Bank Corp) — driven by total Snake Points deposited in bank vaults across all players.",
                    "• SKIN (Skin Exchange Index) — driven by active skin market listings, 24h skin sales volume, and average sale prices.",
                    "• EARN (Snake GDP Index) — driven by general gameplay income generated across the server in the last 24h.",
                    "• GOLD (Serpent Reserve Fund) — lower-volatility composite index blending all 3 economy pillars.",
                ],
            ),
            (
                "4. Credit Score (300–850)",
                C_BLUE,
                &[
                    "Your FICO-style credit score is weighted by Payment History (35%), Credit Utilization (30%), Account Standing (20%), and Credit Experience (15%).",
                    "Paying loans early (+28) or on time (+16) raises your score and unlocks higher borrowing limits (up to 500,000 pts), lower daily interest (down to 2.5%/day), and longer terms (up to 10 days).",
                ],
            ),
            (
                "5. Loans, Late Fees & Auto-Garnishment",
                C_RED,
                &[
                    "Loans carry a 2% origination fee and accrue daily interest. New accounts have a 5,000 starter cap until 500 gameplay points earned or 1 repaid loan.",
                    "Overdue loans incur 5%/day late fees, default after 3 days, block new loans, and automatically garnish 30% of positive gameplay earnings until paid off.",
                ],
            ),
            (
                "6. Virtual Economy & Fair Play",
                MUTED,
                &[
                    "Everything in OpenSnake Bank uses virtual Snake Points only — no real money is ever involved.",
                    "Bank interest, loans, insurance, and stock profits are tagged separately in the ledger so they never inflate speedrun or earned-points leaderboards.",
                ],
            ),
        ];

        let row_h_wide = [250.0 * u, 295.0 * u, 210.0 * u];
        let card_h_narrow = [230.0 * u, 260.0 * u, 300.0 * u, 220.0 * u, 220.0 * u, 195.0 * u];
        let total_h = 68.0 * u
            + if wide {
                row_h_wide.iter().sum::<f32>() + gap * row_h_wide.len() as f32
            } else {
                card_h_narrow.iter().sum::<f32>() + gap * card_h_narrow.len() as f32
            }
            + 24.0 * u;

        let off = self.ui.begin_scroll("bank_guide", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let y0 = area.y - off;

        self.ui.text("How OpenSnake Bank & Capitalism Work", x, y0 + 18.0 * u, 22.0, INK, Align::Left, true);
        self.ui.text("Grow your Snake Points with compound vaults, vault insurance, credit-backed loans, and the live economy stock market.",
                     x, y0 + 42.0 * u, 13.5, MUTED, Align::Left, false);

        let base_y = y0 + 62.0 * u;
        let cw = if wide { (w - gap) / 2.0 } else { w };

        for (i, (title, col, bullets)) in sections.iter().enumerate() {
            let (cx, cy, ch) = if wide {
                let row = i / 2;
                let y_off: f32 = row_h_wide[..row].iter().map(|h| h + gap).sum();
                (x + (i % 2) as f32 * (cw + gap), base_y + y_off, row_h_wide[row])
            } else {
                let y_off: f32 = card_h_narrow[..i].iter().map(|h| h + gap).sum();
                (x, base_y + y_off, card_h_narrow[i])
            };
            let cr = Rect::new(cx, cy, cw, ch);
            self.ui.card(cr);
            rounded(Rect::new(cr.x, cr.y + 12.0 * u, 5.0 * u, cr.h - 24.0 * u), 2.5 * u, *col);

            let tx = cr.x + 20.0 * u;
            let tw = cr.w - 36.0 * u;
            self.ui.text(title, tx, cr.y + 26.0 * u, 17.0, *col, Align::Left, true);

            let mut by = cr.y + 52.0 * u;
            for line in *bullets {
                let used = self.ui.wrapped(line, tx, by, tw, 12.5, INK, false);
                by += used + 6.0 * u;
            }
        }

        self.ui.end_scroll();
    }

    fn bank_events_only(&mut self, area: Rect) {
        let u = self.ui.u;
        let events = self.online.bank_events.as_ref().and_then(|v| v["events"].as_array()).cloned().unwrap_or_default();
        let total_h = 44.0 * u + (events.len().max(1) as f32) * 96.0 * u + 20.0 * u;
        let off = self.ui.begin_scroll("bank_events_pub", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let mut y = area.y - off;

        self.ui.text("Global Vault Risk Events (Log in to use vaults and loans)", x, y + 16.0 * u, 17.0, INK, Align::Left, true);
        y += 38.0 * u;

        if events.is_empty() {
            let er = Rect::new(x, y, w, 72.0 * u);
            self.ui.card(er);
            self.ui.text("No vault risk events yet.", er.x + 18.0 * u, er.y + er.h / 2.0, 14.0, MUTED, Align::Left, false);
        } else {
            for ev in &events {
                self.draw_bank_event_card(Rect::new(x, y, w, 86.0 * u), ev);
                y += 96.0 * u;
            }
        }
        self.ui.end_scroll();
    }

    fn draw_bank_event_card(&self, r: Rect, ev: &Value) {
        let u = self.ui.u;
        self.ui.card(r);
        let kind = ev["kind"].as_str().unwrap_or("calm");
        let title = ev["title"].as_str().unwrap_or("Vault Event");
        let desc = ev["description"].as_str().unwrap_or("");
        let sav_r = ev["savings_rate"].as_f64().unwrap_or(0.0) * 100.0;
        let hy_r = ev["high_yield_rate"].as_f64().unwrap_or(0.0) * 100.0;
        let when = short_date(ev["created"].as_str().unwrap_or(""));

        let col = match kind {
            "heist" => C_RED,
            "dip" => C_GOLD,
            "boom" => ACCENT,
            _ => C_BLUE,
        };
        rounded(Rect::new(r.x, r.y + 10.0 * u, 5.0 * u, r.h - 20.0 * u), 2.5 * u, col);
        let tx = r.x + 18.0 * u;
        self.ui.text(title, tx, r.y + 22.0 * u, 15.5, col, Align::Left, true);
        self.ui.text(&when, r.x + r.w - 14.0 * u, r.y + 22.0 * u, 11.5, FAINT, Align::Right, false);
        let dfit = self.ui.fit(desc, 12.5, false, r.w - 32.0 * u);
        self.ui.text(&dfit, tx, r.y + 46.0 * u, 12.5, MUTED, Align::Left, false);
        let rates = format!("Uninsured Savings: {sav_r:+.1}%   ·   High-Yield: {hy_r:+.1}%");
        self.ui.text(&rates, tx, r.y + 68.0 * u, 12.0, INK, Align::Left, true);
    }
}
