use alloc::format;
use alloc::string::String;

use compositor::color::{theme, Color};
use compositor::framebuffer::{DoubleBufferedFb, Rect};
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::manager::PowerAction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockOutcome {
    StayLocked,
    UnlockUser(String),
    UnlockGuest,
    Power(PowerAction),
}

/// Glassmorphic Lock / Login screen with user avatar, password input,
/// and automatic temporary Guest session fallback.
pub struct LockScreen {
    pub active: bool,
    pub username: String,
    pub password: String,
    pub status_msg: String,
    pub cursor_x: i32,
    pub cursor_y: i32,
}

impl LockScreen {
    pub fn new() -> Self {
        Self {
            active: true,
            username: String::from("Xenithra User"),
            password: String::new(),
            status_msg: String::from("Enter password ('xenithra') or leave blank for Guest"),
            cursor_x: 640,
            cursor_y: 400,
        }
    }

    pub fn render(&self, fb: &mut DoubleBufferedFb, wallpaper: &[u32]) {
        let sw = fb.width as i32;
        let sh = fb.height as i32;

        fb.copy_from_slice_region(wallpaper, Rect::new(0, 0, sw, sh));

        // Subtle dark glass veil over wallpaper
        fb.fill_rect(Rect::new(0, 0, sw, sh), Color::argb(70, 6, 10, 20));

        // Centered Apple-Prism frosted login card
        let cw = 380;
        let ch = 310;
        let cx = (sw - cw) / 2;
        let cy = (sh - ch) / 2;
        let card = Rect::new(cx, cy, cw, ch);
        fb.draw_soft_shadow(card, 18);
        fb.draw_acrylic_rect(card, 18, Color::argb(190, 22, 26, 40));
        fb.draw_rounded_outline(card, 18, theme::PRISM_RIM);

        // User Avatar Circle
        let av = Rect::new(cx + cw / 2 - 34, cy + 24, 68, 68);
        fb.fill_rounded_rect(av, 34, theme::ACCENT);
        fb.fill_rounded_rect(Rect::new(av.x + 22, av.y + 14, 24, 24), 12, Color::rgb(235, 244, 255));
        fb.fill_rounded_rect(Rect::new(av.x + 14, av.y + 42, 40, 18), 9, Color::rgb(235, 244, 255));

        // Username label
        fb.draw_text(cx + cw / 2 - 52, cy + 106, &self.username, theme::TEXT_PRIMARY, 1);

        // Password input box
        let pass_r = Rect::new(cx + 36, cy + 134, cw - 72, 34);
        fb.fill_rounded_rect(pass_r, 8, Color::rgb(16, 18, 26));
        fb.draw_rect_outline(pass_r, theme::WEB3_CYAN);

        if self.password.is_empty() {
            fb.draw_text(pass_r.x + 12, pass_r.y + 13, "Password (or Enter for Guest)", theme::TEXT_MUTED, 1);
        } else {
            let masked = "*".repeat(self.password.len());
            fb.draw_text(pass_r.x + 12, pass_r.y + 13, &masked, theme::TEXT_PRIMARY, 1);
        }

        // Sign In & Guest buttons
        let sign_r = Rect::new(cx + 36, cy + 184, 146, 34);
        let guest_r = Rect::new(cx + 198, cy + 184, 146, 34);
        fb.fill_rounded_rect(sign_r, 8, theme::ACCENT);
        fb.fill_rounded_rect(guest_r, 8, Color::argb(95, 154, 108, 255));
        fb.draw_text(sign_r.x + 42, sign_r.y + 13, "Sign In", theme::TEXT_PRIMARY, 1);
        fb.draw_text(guest_r.x + 24, guest_r.y + 13, "Guest Mode", theme::TEXT_PRIMARY, 1);

        // Status hint
        fb.draw_text(cx + 22, cy + 244, &self.status_msg, theme::TEXT_SECONDARY, 1);

        // Bottom-right quick Power buttons (Sleep / Restart / Shutdown)
        let p_y = sh - 48;
        let btns = [
            (sw - 268, "Sleep", Color::rgb(52, 98, 168)),
            (sw - 182, "Restart", Color::rgb(176, 118, 42)),
            (sw - 96, "Shutdown", theme::CLOSE_HOVER),
        ];
        for (bx, lbl, col) in btns {
            let r = Rect::new(bx, p_y, 78, 30);
            fb.fill_rounded_rect(r, 8, col.with_alpha(195));
            fb.draw_text(bx + 10, p_y + 11, lbl, theme::TEXT_PRIMARY, 1);
        }

        // Cursor
        for dy in 0..12 {
            for dx in 0..=dy {
                fb.put_pixel(self.cursor_x + dx, self.cursor_y + dy, Color::rgb(250, 252, 255));
            }
        }
        fb.dirty.mark_full();
        fb.present(0, 0);
    }

    pub fn handle_input(&mut self, ev: &InputEvent, screen_w: i32, screen_h: i32) -> LockOutcome {
        match ev {
            InputEvent::Key(k) if k.pressed => {
                if k.scancode == 0x0E {
                    self.password.pop();
                    return LockOutcome::StayLocked;
                }
                if k.scancode == 0x1C {
                    return self.attempt_login();
                }
                if let Some(ch) = k.ascii {
                    if !ch.is_control() && self.password.len() < 20 {
                        self.password.push(ch);
                    }
                }
                LockOutcome::StayLocked
            }
            InputEvent::Mouse(m) => {
                self.cursor_x = m.x.clamp(0, screen_w - 1);
                self.cursor_y = m.y.clamp(0, screen_h - 1);
                if !matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
                    return LockOutcome::StayLocked;
                }
                let cw = 380;
                let ch = 310;
                let cx = (screen_w - cw) / 2;
                let cy = (screen_h - ch) / 2;
                let sign_r = Rect::new(cx + 36, cy + 184, 146, 34);
                let guest_r = Rect::new(cx + 198, cy + 184, 146, 34);

                if sign_r.contains(m.x, m.y) {
                    return self.attempt_login();
                }
                if guest_r.contains(m.x, m.y) {
                    self.active = false;
                    return LockOutcome::UnlockGuest;
                }

                let p_y = screen_h - 48;
                if Rect::new(screen_w - 268, p_y, 78, 30).contains(m.x, m.y) {
                    return LockOutcome::Power(PowerAction::Sleep);
                }
                if Rect::new(screen_w - 182, p_y, 78, 30).contains(m.x, m.y) {
                    return LockOutcome::Power(PowerAction::Restart);
                }
                if Rect::new(screen_w - 96, p_y, 78, 30).contains(m.x, m.y) {
                    return LockOutcome::Power(PowerAction::Shutdown);
                }
                LockOutcome::StayLocked
            }
            _ => LockOutcome::StayLocked,
        }
    }

    fn attempt_login(&mut self) -> LockOutcome {
        if self.password == "xenithra" {
            self.active = false;
            self.password.clear();
            LockOutcome::UnlockUser(format!("{} (Admin)", self.username))
        } else {
            // If user doesn't exist / empty or unrecognized password, create temporary Guest session.
            self.active = false;
            self.password.clear();
            LockOutcome::UnlockGuest
        }
    }
}
