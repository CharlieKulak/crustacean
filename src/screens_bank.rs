//! Banking: Standard Savings, High-Yield Risk Vault, 300-850 Credit Score, Loans, and Vault Risk Events.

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

impl App {
    pub fn bank_screen(&mut self) {
        let area = self.page("Bank", "bank");
        let u = self.ui.u;
        let tab = self.tab(Screen::Bank);

        // Tab bar + refresh button
        let ref_w = 104.0 * u;
        let tab_r = Rect::new(area.x, area.y, (area.w - ref_w - 12.0 * u).max(200.0 * u), 44.0 * u);
        if let Some(t) = self.ui.tabs(&["Vaults", "Loans & Credit", "Events & History"], tab, tab_r) {
            self.set_tab(Screen::Bank, t);
        }
        let ref_r = Rect::new(area.x + area.w - ref_w, area.y + 4.0 * u, ref_w, 36.0 * u);
        let busy = self.online.is_busy(&Req::Bank) || self.online.is_busy(&Req::BankEvents);
        if self.ui.button(if busy { "..." } else { "Refresh" }, ref_r, Style::Secondary) && !busy {
            if self.online.logged_in() {
                self.online.get("/api/bank", Req::Bank);
            }
            self.online.get("/api/bank/events", Req::BankEvents);
        }

        let body = Rect::new(area.x, area.y + 58.0 * u, area.w, area.h - 58.0 * u);

        if !self.online.logged_in() {
            if tab == 2 {
                self.bank_events_only(body);
                return;
            }
            if self.empty_state(
                body,
                "bank",
                "OpenSnake Bank",
                "Log in to earn daily interest in Savings or High-Yield Vaults, build your credit score, and apply for loans.",
                Some("Log in"),
            ) {
                self.go(Screen::Profile);
            }
            return;
        }

        let Some(bank) = self.online.bank.clone() else {
            self.empty_state(body, "bank", "Loading bank...", "Fetching your vaults, credit score and loan status.", None);
            return;
        };

        // Top KPI strip
        let strip_h = 78.0 * u;
        self.bank_summary_strip(Rect::new(body.x, body.y, body.w, strip_h), &bank);
        let content = Rect::new(body.x, body.y + strip_h + 14.0 * u, body.w, body.h - strip_h - 14.0 * u);

        match tab {
            0 => self.bank_vaults_tab(content, &bank),
            1 => self.bank_loans_tab(content, &bank),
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

        let items = [
            ("Wallet", format_points(wallet), "Available to spend or deposit", C_GOLD),
            ("Standard Savings", format_points(savings), "3.0%/day · First 50k insured", ACCENT),
            ("High-Yield Vault", format_points(hy), "7.5%/day · 48h lock · Uninsured", C_PURPLE),
            (
                "Credit Score",
                format!("{score} · {tier}"),
                if garnishing { "OVERDUE: 30% earnings garnished!" } else { "300-850 FICO-style rating" },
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
        let risk_h = 148.0 * u;
        let total_h = if wide { card_h + gap + risk_h + 20.0 * u } else { card_h * 2.0 + gap * 2.0 + risk_h + 20.0 * u };

        let off = self.ui.begin_scroll("bank_vaults", area, total_h);
        let x = area.x;
        let w = area.w - 10.0 * u;
        let y0 = area.y - off;

        let wallet = bank["wallet"].as_i64().unwrap_or(0);
        let savings = bank["savings"].as_i64().unwrap_or(0);
        let hy = bank["high_yield"].as_i64().unwrap_or(0);
        let lock_sec = bank["hy_lock_seconds"].as_i64().unwrap_or(0);
        let insured = bank["risk"]["insured"].as_i64().unwrap_or(0);
        let insured_cap = bank["risk"]["insured_cap"].as_i64().unwrap_or(50_000);
        let unins_sav = bank["risk"]["uninsured_savings"].as_i64().unwrap_or(0);
        let at_risk = bank["risk"]["at_risk"].as_i64().unwrap_or(0);
        let at_risk_pct = bank["risk"]["at_risk_pct"].as_f64().unwrap_or(0.0);
        let earned = bank["total_interest_earned"].as_i64().unwrap_or(0);
        let lost = bank["total_risk_lost"].as_i64().unwrap_or(0);

        let (sav_r, hy_r, risk_y) = if wide {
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
        self.ui.text("Free withdrawals anytime. SnakeDIC insures up to 50,000 points.", sx, sav_r.y + 50.0 * u, 13.0, MUTED, Align::Left, false);

        self.ui.text(&format!("{} pts", format_points(savings)), sx, sav_r.y + 88.0 * u, 28.0, ACCENT, Align::Left, true);

        // Insurance bar
        let ins_frac = (insured as f32 / insured_cap.max(1) as f32).clamp(0.0, 1.0);
        let bar_r = Rect::new(sx, sav_r.y + 114.0 * u, sw, 12.0 * u);
        progress(bar_r, ins_frac, ACCENT);
        let ins_label = if unins_sav > 0 {
            format!("Insured: {} / {}  ·  Uninsured at risk: {}", format_points(insured), format_points(insured_cap), format_points(unins_sav))
        } else {
            format!("SnakeDIC Insured: {} / {} (100% protected)", format_points(insured), format_points(insured_cap))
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
        self.ui.text("48h lockup (10% early fee). 100% uninsured against vault events.", hx, hy_r.y + 50.0 * u, 13.0, MUTED, Align::Left, false);

        self.ui.text(&format!("{} pts", format_points(hy)), hx, hy_r.y + 88.0 * u, 28.0, C_PURPLE, Align::Left, true);

        // Lockup status pill
        let lock_r = Rect::new(hx, hy_r.y + 114.0 * u, hw, 32.0 * u);
        let locked = lock_sec > 0 && hy > 0;
        rounded(lock_r, 8.0 * u, alpha(if locked { C_GOLD } else { ACCENT }, 0.14));
        let lock_txt = if locked {
            format!("Locked for {} · Early withdrawal charges 10% fee", format_duration(lock_sec))
        } else if hy > 0 {
            "Unlocked · Free withdrawal available (still 100% uninsured)".to_string()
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

        // --- Risk & Portfolio Overview Card ---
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
            ("SnakeDIC Insured", format_points(insured), ACCENT),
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
            self.ui.text("No transactions yet. Deposit snake points to get started!", tr.x + 18.0 * u, tr.y + tr.h / 2.0, 14.0, MUTED, Align::Left, false);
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
