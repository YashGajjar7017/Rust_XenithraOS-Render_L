use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::color::{theme, Color, ACTIVE_THEME};
use crate::framebuffer::{DoubleBufferedFb, Rect};
use crate::icons::{rasterize_icon, IconKind};
use crate::input::{InputEvent, MouseButton, MouseEvent, MouseEventKind};
use crate::window::{AppAction, Canvas, ManagedWindow, WindowApp, WindowId, WindowState};

pub const TASKBAR_HEIGHT: i32 = 28;
pub const TOPBAR_HEIGHT: i32 = 28;
const RESIZE_BORDER: i32 = 6;
const WINDOW_CORNER_RADIUS: i32 = 12;

/// Desktop shortcut icon on the wallpaper grid.
#[derive(Debug, Clone)]
pub struct DesktopIcon {
    pub label: &'static str,
    pub app_id: &'static str,
    pub rect: Rect,
    pub accent: Color,
    pub selected: bool,
}

/// Summary of an open window passed to the taskbar / Alt+Tab UI.
#[derive(Debug, Clone)]
pub struct WindowSummary {
    pub id: WindowId,
    pub title: String,
    pub app_id: &'static str,
    pub minimized: bool,
    pub focused: bool,
}

/// Dragging or resizing interaction state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Move {
        win_id: WindowId,
        offset_x: i32,
        offset_y: i32,
    },
    Resize {
        win_id: WindowId,
        edges: u8, // bitmask: 1=left, 2=right, 4=top, 8=bottom
        start_mouse_x: i32,
        start_mouse_y: i32,
        start_rect: Rect,
    },
}

/// Trait for the bottom taskbar & Start Menu overlay provided by `desktop_shell`.
pub trait ShellOverlay: Send {
    fn render(&mut self, fb: &mut DoubleBufferedFb, windows: &[WindowSummary]);
    fn handle_event(
        &mut self,
        event: &InputEvent,
        screen_w: i32,
        screen_h: i32,
        windows: &[WindowSummary],
    ) -> ShellAction;
    fn tick(&mut self, uptime_secs: u64) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Sleep,
    Hibernate,
    Restart,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellAction {
    None,
    Consumed,
    LaunchApp(&'static str),
    FocusOrToggleWindow(WindowId),
    Power(PowerAction),
}

/// Central Window Manager & Fluent/Apple-Prism Compositor.
pub struct WindowManager {
    wallpaper: Vec<u32>,
    screen_w: i32,
    screen_h: i32,
    windows: Vec<ManagedWindow>,
    next_id: u32,
    desktop_icons: Vec<DesktopIcon>,
    cursor_x: i32,
    cursor_y: i32,
    drag_mode: DragMode,
    alt_tab_active: bool,
    alt_tab_index: usize,
    needs_redraw: bool,
    pub pending_actions: Vec<AppAction>,
    pub pending_power: Option<PowerAction>,
}

impl WindowManager {
    pub fn new(screen_w: i32, screen_h: i32) -> Self {
        let wallpaper = Self::generate_wallpaper(screen_w as usize, screen_h as usize);
        let desktop_icons = vec![
            DesktopIcon {
                label: "Home",
                app_id: "explorer",
                rect: Rect::new(86, 42, 76, 76),
                accent: Color::rgb(250, 198, 72),
                selected: false,
            },
            DesktopIcon {
                label: "Browser",
                app_id: "browser",
                rect: Rect::new(86, 132, 76, 76),
                accent: Color::rgb(66, 165, 245),
                selected: false,
            },
            DesktopIcon {
                label: "AI Monitor",
                app_id: "monitor",
                rect: Rect::new(86, 222, 76, 76),
                accent: theme::WEB3_CYAN,
                selected: false,
            },
            DesktopIcon {
                label: "VulenRT",
                app_id: "packages",
                rect: Rect::new(86, 312, 76, 76),
                accent: theme::WEB3_VIOLET,
                selected: false,
            },
            DesktopIcon {
                label: "Settings",
                app_id: "settings",
                rect: Rect::new(86, 402, 76, 76),
                accent: Color::rgb(110, 212, 178),
                selected: false,
            },
        ];

        Self {
            wallpaper,
            screen_w,
            screen_h,
            windows: Vec::new(),
            next_id: 1,
            desktop_icons,
            cursor_x: screen_w / 2,
            cursor_y: screen_h / 2,
            drag_mode: DragMode::None,
            alt_tab_active: false,
            alt_tab_index: 0,
            needs_redraw: true,
            pending_actions: Vec::new(),
            pending_power: None,
        }
    }

    /// Generates an Emerald Aurora Borealis + Dark Pine/Snow Horizon wallpaper
    /// matching the user's reference screenshot using pure integer arithmetic.
    fn generate_wallpaper(w: usize, h: usize) -> Vec<u32> {
        let mut buf = vec![0u32; w * h];
        let sky_top = Color::rgb(3, 14, 18);
        let sky_mid = Color::rgb(5, 38, 28);
        let aurora_bright = Color::argb(200, 24, 236, 128);
        let aurora_teal = Color::argb(140, 18, 172, 146);
        let snow_col = Color::rgb(22, 34, 38);
        let tree_col = Color::rgb(4, 9, 8);

        for y in 0..h {
            let t_y = ((y * 255) / h.max(1)) as u8;
            let base = Color::lerp(sky_top, sky_mid, t_y);
            for x in 0..w {
                let xi = x as i32;
                let yi = y as i32;
                let horizon = (h as i32 * 82) / 100;

                // Subtle pine-tree silhouette along bottom 18%
                let tree_wave = ((xi * 7) % 23) + ((xi * 3) % 11);
                if yi > horizon - tree_wave && yi < (h as i32 * 91) / 100 {
                    buf[y * w + x] = tree_col.0;
                    continue;
                }
                if yi >= (h as i32 * 91) / 100 {
                    buf[y * w + x] = snow_col.0;
                    continue;
                }

                // Vertical aurora curtains & central bright emerald crown
                let wave = ((xi * 5) / 19) % 40;
                let band_y = (h as i32 * 52) / 100 + wave - 20;
                let dist_band = (yi - band_y).abs();
                let mut px = base.0;

                if dist_band < 160 {
                    let a = ((160 - dist_band) * 185) / 160;
                    px = aurora_bright.with_alpha(a as u8).blend_over(px);
                }
                let cx = (w as i32 * 52) / 100;
                let cy = (h as i32 * 22) / 100;
                let dist_crown = ((xi - cx).abs() + (yi - cy).abs()) / 2;
                if dist_crown < 190 {
                    let a = ((190 - dist_crown) * 150) / 190;
                    px = aurora_teal.with_alpha(a as u8).blend_over(px);
                }
                buf[y * w + x] = px;
            }
        }
        buf
    }

    pub fn wallpaper_slice(&self) -> &[u32] {
        &self.wallpaper
    }

    pub fn set_wallpaper_raw(&mut self, raw_bytes: &[u8]) {
        let max_px = self.wallpaper.len().min(raw_bytes.len() / 4);
        for i in 0..max_px {
            let off = i * 4;
            self.wallpaper[i] = u32::from_le_bytes([
                raw_bytes[off],
                raw_bytes[off + 1],
                raw_bytes[off + 2],
                raw_bytes[off + 3],
            ]);
        }
        self.needs_redraw = true;
    }

    /// Dynamically adds a desktop icon (e.g. when a package is installed via VulenRT).
    pub fn ensure_desktop_icon(&mut self, label: &'static str, app_id: &'static str, accent: Color) {
        if self.desktop_icons.iter().any(|i| i.label == label) {
            return;
        }
        let idx = self.desktop_icons.len() as i32;
        let col = idx / 6;
        let row = idx % 6;
        self.desktop_icons.push(DesktopIcon {
            label,
            app_id,
            rect: Rect::new(86 + col * 92, 42 + row * 90, 76, 76),
            accent,
            selected: false,
        });
        self.needs_redraw = true;
    }

    pub fn spawn_window(&mut self, rect: Rect, app: Box<dyn WindowApp>) -> WindowId {
        let id = WindowId(self.next_id);
        self.next_id += 1;
        self.windows.push(ManagedWindow {
            id,
            rect,
            restore_rect: rect,
            state: WindowState::Normal,
            min_w: 320,
            min_h: 220,
            anim_progress: 180, // Cubic open animation 180..=256
            app,
        });
        self.needs_redraw = true;
        id
    }

    pub fn window_summaries(&self) -> Vec<WindowSummary> {
        let top_id = self.windows.last().map(|w| w.id);
        self.windows
            .iter()
            .map(|w| WindowSummary {
                id: w.id,
                title: String::from(w.app.title()),
                app_id: w.app.app_id(),
                minimized: w.state == WindowState::Minimized,
                focused: Some(w.id) == top_id && w.state != WindowState::Minimized,
            })
            .collect()
    }

    pub fn focus_or_toggle(&mut self, id: WindowId) {
        if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
            let is_top = pos == self.windows.len() - 1;
            if self.windows[pos].state == WindowState::Minimized {
                self.windows[pos].state = WindowState::Normal;
                let win = self.windows.remove(pos);
                self.windows.push(win);
            } else if is_top {
                self.windows[pos].state = WindowState::Minimized;
            } else {
                let win = self.windows.remove(pos);
                self.windows.push(win);
            }
            self.needs_redraw = true;
        }
    }

    pub fn handle_input(&mut self, ev: &InputEvent, shell: &mut dyn ShellOverlay) {
        let summaries = self.window_summaries();

        if let InputEvent::Mouse(m) = ev {
            self.cursor_x = m.x.clamp(0, self.screen_w - 1);
            self.cursor_y = m.y.clamp(0, self.screen_h - 1);
            self.needs_redraw = true;
        }

        // Handle Alt+Tab keyboard window switcher.
        if let InputEvent::Key(k) = ev {
            if k.pressed && k.modifiers.alt && k.scancode == 0x0F {
                if !self.windows.is_empty() {
                    if !self.alt_tab_active {
                        self.alt_tab_active = true;
                        self.alt_tab_index = self.windows.len().saturating_sub(2);
                    } else {
                        self.alt_tab_index = (self.alt_tab_index + 1) % self.windows.len();
                    }
                    self.needs_redraw = true;
                }
                return;
            }
            if !k.pressed && !k.modifiers.alt && self.alt_tab_active {
                self.alt_tab_active = false;
                if self.alt_tab_index < self.windows.len() {
                    let mut win = self.windows.remove(self.alt_tab_index);
                    if win.state == WindowState::Minimized {
                        win.state = WindowState::Normal;
                    }
                    self.windows.push(win);
                }
                self.needs_redraw = true;
                return;
            }
        }

        // Let shell overlay (Taskbar / Start Menu) intercept first.
        match shell.handle_event(ev, self.screen_w, self.screen_h, &summaries) {
            ShellAction::Consumed => {
                self.needs_redraw = true;
                return;
            }
            ShellAction::LaunchApp(app_id) => {
                self.pending_actions.push(AppAction::LaunchApp(app_id));
                self.needs_redraw = true;
                return;
            }
            ShellAction::FocusOrToggleWindow(id) => {
                self.focus_or_toggle(id);
                return;
            }
            ShellAction::Power(p) => {
                self.pending_power = Some(p);
                self.needs_redraw = true;
                return;
            }
            ShellAction::None => {}
        }

        match ev {
            InputEvent::Mouse(m) => self.handle_mouse(*m),
            InputEvent::Key(_) => {
                if let Some(top) = self.windows.last_mut() {
                    if top.state != WindowState::Minimized {
                        let top_id = top.id;
                        let act = top.app.handle_event(ev);
                        self.process_app_action(top_id, act);
                    }
                }
            }
        }
    }

    fn handle_mouse(&mut self, m: MouseEvent) {
        // Active drag/resize takes priority.
        match self.drag_mode {
            DragMode::Move {
                win_id,
                offset_x,
                offset_y,
            } => {
                if let MouseEventKind::ButtonUp(MouseButton::Left) = m.kind {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == win_id) {
                        // Snap-to-edge on release.
                        let usable_h = self.screen_h - TASKBAR_HEIGHT;
                        if m.x <= 8 {
                            w.state = WindowState::SnappedLeft;
                            w.rect = Rect::new(0, 0, self.screen_w / 2, usable_h);
                        } else if m.x >= self.screen_w - 8 {
                            w.state = WindowState::SnappedRight;
                            w.rect =
                                Rect::new(self.screen_w / 2, 0, self.screen_w / 2, usable_h);
                        } else if m.y <= 4 {
                            w.state = WindowState::Maximized;
                            w.rect = Rect::new(0, 0, self.screen_w, usable_h);
                        }
                    }
                    self.drag_mode = DragMode::None;
                    self.needs_redraw = true;
                    return;
                }
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == win_id) {
                    if w.state != WindowState::Normal {
                        w.state = WindowState::Normal;
                        w.rect.w = w.restore_rect.w;
                        w.rect.h = w.restore_rect.h;
                    }
                    w.rect.x = (m.x - offset_x).clamp(-w.rect.w + 80, self.screen_w - 80);
                    w.rect.y = (m.y - offset_y).clamp(0, self.screen_h - TASKBAR_HEIGHT - 32);
                    w.restore_rect = w.rect;
                    self.needs_redraw = true;
                }
                return;
            }
            DragMode::Resize {
                win_id,
                edges,
                start_mouse_x,
                start_mouse_y,
                start_rect,
            } => {
                if let MouseEventKind::ButtonUp(MouseButton::Left) = m.kind {
                    self.drag_mode = DragMode::None;
                    self.needs_redraw = true;
                    return;
                }
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == win_id) {
                    let dx = m.x - start_mouse_x;
                    let dy = m.y - start_mouse_y;
                    let mut r = start_rect;
                    if (edges & 1) != 0 {
                        let new_w = (start_rect.w - dx).max(w.min_w);
                        r.x = start_rect.right() - new_w;
                        r.w = new_w;
                    }
                    if (edges & 2) != 0 {
                        r.w = (start_rect.w + dx).max(w.min_w);
                    }
                    if (edges & 4) != 0 {
                        let new_h = (start_rect.h - dy).max(w.min_h);
                        r.y = start_rect.bottom() - new_h;
                        r.h = new_h;
                    }
                    if (edges & 8) != 0 {
                        r.h = (start_rect.h + dy).max(w.min_h);
                    }
                    w.rect = r;
                    w.restore_rect = r;
                    self.needs_redraw = true;
                }
                return;
            }
            DragMode::None => {}
        }

        // Hit-test windows from top to bottom.
        let hit_idx = self.windows.iter().rposition(|w| {
            w.state != WindowState::Minimized && w.rect.contains(m.x, m.y)
        });

        if let Some(idx) = hit_idx {
            let win_id = self.windows[idx].id;

            // Bring clicked window to front on ButtonDown.
            let active_idx = if matches!(m.kind, MouseEventKind::ButtonDown(_))
                && idx != self.windows.len() - 1
            {
                let win = self.windows.remove(idx);
                self.windows.push(win);
                self.needs_redraw = true;
                self.windows.len() - 1
            } else {
                idx
            };

            let w = &mut self.windows[active_idx];
            if matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
                if w.close_btn_rect().contains(m.x, m.y) {
                    self.windows.remove(active_idx);
                    self.needs_redraw = true;
                    return;
                }
                if w.max_btn_rect().contains(m.x, m.y) {
                    let usable_h = self.screen_h - TASKBAR_HEIGHT;
                    if w.state == WindowState::Maximized {
                        w.state = WindowState::Normal;
                        w.rect = w.restore_rect;
                    } else {
                        w.restore_rect = w.rect;
                        w.state = WindowState::Maximized;
                        w.rect = Rect::new(0, 0, self.screen_w, usable_h);
                    }
                    self.needs_redraw = true;
                    return;
                }
                if w.min_btn_rect().contains(m.x, m.y) {
                    w.state = WindowState::Minimized;
                    self.needs_redraw = true;
                    return;
                }

                // Check resize edges.
                let mut edges = 0u8;
                if m.x < w.rect.x + RESIZE_BORDER {
                    edges |= 1;
                } else if m.x >= w.rect.right() - RESIZE_BORDER {
                    edges |= 2;
                }
                if m.y < w.rect.y + RESIZE_BORDER {
                    edges |= 4;
                } else if m.y >= w.rect.bottom() - RESIZE_BORDER {
                    edges |= 8;
                }
                if edges != 0 && w.state == WindowState::Normal {
                    self.drag_mode = DragMode::Resize {
                        win_id,
                        edges,
                        start_mouse_x: m.x,
                        start_mouse_y: m.y,
                        start_rect: w.rect,
                    };
                    return;
                }

                // Titlebar drag.
                if w.titlebar_rect().contains(m.x, m.y) {
                    self.drag_mode = DragMode::Move {
                        win_id,
                        offset_x: m.x - w.rect.x,
                        offset_y: m.y - w.rect.y,
                    };
                    return;
                }
            }

            // Route to client area in window-local coordinates.
            let client = w.client_rect();
            if client.contains(m.x, m.y) || !matches!(m.kind, MouseEventKind::ButtonDown(_)) {
                let local_ev = InputEvent::Mouse(MouseEvent {
                    x: m.x - client.x,
                    y: m.y - client.y,
                    kind: m.kind,
                });
                let act = w.app.handle_event(&local_ev);
                self.process_app_action(win_id, act);
            }
            return;
        }

        // Desktop icon hit-testing.
        if matches!(
            m.kind,
            MouseEventKind::ButtonDown(MouseButton::Left)
                | MouseEventKind::DoubleClick(MouseButton::Left)
        ) {
            for icon in &mut self.desktop_icons {
                let hit = icon.rect.contains(m.x, m.y);
                icon.selected = hit;
                if hit && matches!(m.kind, MouseEventKind::DoubleClick(MouseButton::Left)) {
                    self.pending_actions.push(AppAction::LaunchApp(icon.app_id));
                }
            }
            self.needs_redraw = true;
        }
    }

    fn process_app_action(&mut self, win_id: WindowId, act: AppAction) {
        match act {
            AppAction::None => {}
            AppAction::Redraw => self.needs_redraw = true,
            AppAction::Close => {
                self.windows.retain(|w| w.id != win_id);
                self.needs_redraw = true;
            }
            other => {
                self.pending_actions.push(other);
                self.needs_redraw = true;
            }
        }
    }

    pub fn tick_apps(&mut self, shell: &mut dyn ShellOverlay, uptime_secs: u64) {
        for w in &mut self.windows {
            if w.anim_progress < 256 {
                w.anim_progress = (w.anim_progress + 24).min(256);
                self.needs_redraw = true;
            }
            if w.app.tick() {
                self.needs_redraw = true;
            }
        }
        if shell.tick(uptime_secs) {
            self.needs_redraw = true;
        }
    }

    pub fn render_if_needed(
        &mut self,
        fb: &mut DoubleBufferedFb,
        shell: &mut dyn ShellOverlay,
        frame_time_us: u64,
        tsc: u64,
    ) {
        if !self.needs_redraw {
            return;
        }
        self.needs_redraw = false;

        // 1. Blit cached wallpaper.
        fb.copy_from_slice_region(
            &self.wallpaper,
            Rect::new(0, 0, self.screen_w, self.screen_h),
        );

        // 2. Render desktop icons with hover, selection highlights, and 32x32 RGBA icons.
        let pal = *ACTIVE_THEME.read();
        for icon in &self.desktop_icons {
            let hovered = icon.rect.contains(self.cursor_x, self.cursor_y);
            if icon.selected {
                fb.fill_rounded_rect(icon.rect, 12, Color::argb(95, 255, 255, 255));
                fb.draw_rounded_outline(icon.rect, 12, pal.border_focused);
            } else if hovered {
                fb.fill_rounded_rect(icon.rect, 12, Color::argb(45, 255, 255, 255));
            }
            let kind = match icon.app_id {
                "browser" => IconKind::Browser,
                "explorer" => IconKind::Explorer,
                "monitor" => IconKind::Monitor,
                "notepad" => IconKind::Notepad,
                "packages" => IconKind::Packages,
                _ => IconKind::Settings,
            };
            let rgba = rasterize_icon(kind);
            fb.draw_rgba_icon(icon.rect.x + 22, icon.rect.y + 10, &rgba);
            fb.draw_text(icon.rect.x + 2, icon.rect.y + 54, icon.label, theme::TEXT_PRIMARY, 1);
        }

        // 3. Render windows bottom-to-top using ACTIVE_THEME (Dark Fluent Glass / Light Mica).
        let count = self.windows.len();
        for (i, w) in self.windows.iter_mut().enumerate() {
            if w.state == WindowState::Minimized {
                continue;
            }
            let focused = i + 1 == count;
            // Smooth spring/cubic open animation scaling
            let scale_q8 = w.anim_progress.clamp(180, 256);
            let anim_w = (w.rect.w * scale_q8) / 256;
            let anim_h = (w.rect.h * scale_q8) / 256;
            let anim_rect = Rect::new(
                w.rect.x + (w.rect.w - anim_w) / 2,
                w.rect.y + (w.rect.h - anim_h) / 2,
                anim_w,
                anim_h,
            );
            fb.draw_soft_shadow(anim_rect, WINDOW_CORNER_RADIUS);
            fb.draw_acrylic_rect(anim_rect, WINDOW_CORNER_RADIUS, pal.window_bg);

            let title_tint = if focused {
                pal.titlebar_focused
            } else {
                pal.titlebar_unfocused
            };
            let title_r = Rect::new(anim_rect.x, anim_rect.y, anim_rect.w, ManagedWindow::TITLEBAR_H);
            fb.fill_rounded_rect(title_r, WINDOW_CORNER_RADIUS, title_tint);
            fb.fill_rect(
                Rect::new(anim_rect.x + 12, anim_rect.y + ManagedWindow::TITLEBAR_H, anim_rect.w - 24, 1),
                Color::argb(55, 255, 255, 255),
            );
            // Centered MacBook-style window title
            let title_w = (w.app.title().len() as i32) * 8;
            fb.draw_text(
                anim_rect.x + (anim_rect.w - title_w) / 2,
                anim_rect.y + 13,
                w.app.title(),
                pal.text_primary,
                1,
            );

            // Sleek macOS / Prism circular window controls
            let min_r = w.min_btn_rect();
            let max_r = w.max_btn_rect();
            let cls_r = w.close_btn_rect();
            let min_col = if min_r.contains(self.cursor_x, self.cursor_y) {
                Color::rgb(255, 205, 68)
            } else {
                Color::rgb(235, 178, 46)
            };
            let max_col = if max_r.contains(self.cursor_x, self.cursor_y) {
                Color::rgb(72, 224, 112)
            } else {
                Color::rgb(48, 196, 86)
            };
            let cls_col = if cls_r.contains(self.cursor_x, self.cursor_y) {
                Color::rgb(255, 98, 92)
            } else {
                Color::rgb(235, 76, 70)
            };
            fb.fill_rounded_rect(min_r, 8, min_col);
            fb.fill_rounded_rect(max_r, 8, max_col);
            fb.fill_rounded_rect(cls_r, 8, cls_col);

            let border = if focused {
                theme::WINDOW_BORDER_FOCUSED
            } else {
                theme::WINDOW_BORDER_UNFOCUSED
            };
            fb.draw_rounded_outline(w.rect, WINDOW_CORNER_RADIUS, border);
            fb.draw_rounded_outline(
                Rect::new(w.rect.x + 1, w.rect.y + 1, w.rect.w - 2, w.rect.h - 2),
                WINDOW_CORNER_RADIUS - 1,
                theme::SPECULAR_RIM,
            );

            let client = w.client_rect();
            let mut canvas = Canvas::new(fb, client);
            w.app.render(&mut canvas, focused);
        }

        // 4. Render Taskbar & Start Menu overlay.
        let summaries = self.window_summaries();
        shell.render(fb, &summaries);

        // 5. Render Alt+Tab switcher if active.
        if self.alt_tab_active && !summaries.is_empty() {
            let card_w = 420;
            let card_h = 44 + (summaries.len() as i32) * 30;
            let card_x = (self.screen_w - card_w) / 2;
            let card_y = (self.screen_h - card_h) / 2;
            let card = Rect::new(card_x, card_y, card_w, card_h);
            fb.draw_soft_shadow(card, 12);
            fb.draw_acrylic_rect(card, 12, theme::START_MENU_GLASS);
            fb.draw_text(card_x + 16, card_y + 14, "Switch Window", theme::TEXT_SECONDARY, 1);
            for (idx, s) in summaries.iter().enumerate() {
                let row = Rect::new(card_x + 12, card_y + 36 + (idx as i32) * 30, card_w - 24, 24);
                if idx == self.alt_tab_index {
                    fb.fill_rounded_rect(row, 6, theme::ACCENT.with_alpha(150));
                }
                fb.draw_text(row.x + 10, row.y + 8, &s.title, theme::TEXT_PRIMARY, 1);
            }
        }

        // 6. Render software cursor on top.
        Self::draw_cursor(fb, self.cursor_x, self.cursor_y);

        // 7. Mark full/dirty and present to front buffer.
        fb.dirty.mark_full();
        fb.present(frame_time_us, tsc);
    }

    fn draw_cursor(fb: &mut DoubleBufferedFb, cx: i32, cy: i32) {
        const CURSOR: [&str; 14] = [
            "X.............",
            "XX............",
            "XOX...........",
            "XOOX..........",
            "XOOOX.........",
            "XOOOOX........",
            "XOOOOOX.......",
            "XOOOOOOX......",
            "XOOOOOOOX.....",
            "XOOOOOXXXX....",
            "XOOXOOX.......",
            "XOX.XOOX......",
            "XX...XOOX.....",
            "X.....XX......",
        ];
        for (dy, row) in CURSOR.iter().enumerate() {
            for (dx, ch) in row.chars().enumerate() {
                match ch {
                    'X' => fb.put_pixel(cx + dx as i32, cy + dy as i32, Color::rgb(12, 14, 18)),
                    'O' => fb.put_pixel(cx + dx as i32, cy + dy as i32, Color::rgb(248, 250, 255)),
                    _ => {}
                }
            }
        }
    }
}
