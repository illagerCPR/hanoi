// SPDX-License-Identifier: GPL-3.0-or-later
//! 图形界面（GUI，基于 egui/eframe）。
//!
//! 三种模式与 1.x 对齐：挑战（手动、计入记录）/ 自动（按最优解演示、间隔可调、可暂停）/
//! 推断（逐步确认）。界面采用 egui 现代控件重新排布，功能与交互语义保持一致。
//! 无头自检：`HANOI_GUI_SELFTEST=1 hanoi --gui`（CI 在 xvfb 下运行）。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, vec2};
use eframe::{App, CreationContext, NativeOptions};

use crate::core;
use crate::session::{Mode, Session};
use crate::storage;

const DISK_HEIGHT: f32 = 22.0;
const ANIM_SECONDS: f32 = 0.45;
const WINDOW_SIZE: [f32; 2] = [880.0, 720.0];

const BG: Color32 = Color32::from_rgb(0xf7, 0xf4, 0xee);
const GROUND: Color32 = Color32::from_rgb(0x8d, 0x6e, 0x63);
const PEG: Color32 = Color32::from_rgb(0xa1, 0x88, 0x7f);
const INK: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
const BANNER_BG: Color32 = Color32::from_rgb(0xff, 0xf8, 0xe1);
const BANNER_FG: Color32 = Color32::from_rgb(0xb8, 0x86, 0x0b);
const SELECTED: Color32 = Color32::from_rgb(0xff, 0xd5, 0x4f);

#[derive(Debug, Clone)]
enum Dialog {
    Win(String),
    DemoDone,
}

struct MoveAnim {
    src: usize,
    dst: usize,
    disk: u32,
    started: Instant,
}

/// 棋盘几何：三根柱子的横坐标、地面高度、盘宽等。
#[derive(Debug, Clone, Copy)]
pub struct BoardGeometry {
    pub pegs_x: [f32; 3],
    pub top_y: f32,
    pub ground_y: f32,
    pub spacing: f32,
    pub max_disk_width: f32,
    pub min_disk_width: f32,
}

impl BoardGeometry {
    pub fn new(rect: Rect, _n: u32) -> Self {
        let spacing = (rect.width() * 0.30).clamp(120.0, 300.0);
        let center = rect.center().x;
        let ground_y = rect.bottom() - 42.0;
        let max_disk_width = (spacing * 0.82).clamp(80.0, 250.0);
        Self {
            pegs_x: [center - spacing, center, center + spacing],
            top_y: rect.top() + 18.0,
            ground_y,
            spacing,
            max_disk_width,
            min_disk_width: 54.0f32.min(max_disk_width),
        }
    }

    /// 盘子宽度：小盘窄、大盘宽，且不超过柱间距，避免重叠。
    pub fn disk_width(&self, disk: u32, n: u32) -> f32 {
        if n <= 1 {
            return self.max_disk_width;
        }
        let factor = (disk.saturating_sub(1)) as f32 / (n - 1) as f32;
        self.min_disk_width + (self.max_disk_width - self.min_disk_width) * factor
    }

    /// 屏幕上某点对应的柱子（仅在棋盘区域内）。
    pub fn peg_at(&self, x: f32, y: f32) -> Option<usize> {
        if y > self.ground_y + 8.0 {
            return None;
        }
        let mut best = 0;
        let mut best_dx = f32::MAX;
        for (i, px) in self.pegs_x.iter().enumerate() {
            let dx = (x - px).abs();
            if dx < best_dx {
                best_dx = dx;
                best = i;
            }
        }
        if best_dx <= self.spacing * 0.5 {
            Some(best)
        } else {
            None
        }
    }
}

/// 盘子的配色（与 1.x 相同的 HSV 渐变）。
fn disk_color(disk: u32, n: u32) -> Color32 {
    let h = ((disk.saturating_sub(1)) as f32 / n.max(1) as f32) * 0.82;
    let (r, g, b) = hsv_to_rgb(h, 0.72, 0.92);
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

fn format_duration(secs: u64) -> String {
    format!("{secs}秒")
}

pub struct GuiApp {
    session: Session,
    selected: Option<usize>,
    anim: Option<MoveAnim>,
    last_step: Instant,
    dialog: Option<Dialog>,
    show_records: bool,
    hint: String,
    frames: u64,
    selftest: bool,
}

impl GuiApp {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            session: Session::new(data_dir),
            selected: None,
            anim: None,
            last_step: Instant::now(),
            dialog: None,
            show_records: false,
            hint: "点击柱子选择源柱，再点击目标柱移动盘子".to_string(),
            frames: 0,
            selftest: std::env::var_os("HANOI_GUI_SELFTEST").is_some(),
        }
    }

    // ---------- 交互 ----------

    fn begin_move(&mut self, src: usize, dst: usize) -> bool {
        if self.anim.is_some() {
            return false;
        }
        if !core::is_legal(&self.session.pegs, src, dst) {
            if self.session.pegs[src].is_empty() {
                self.hint = "该柱为空，请选择有盘子的柱子".to_string();
            } else {
                self.hint = "非法移动：大盘不能压在小盘上".to_string();
            }
            return false;
        }
        let disk = *self.session.pegs[src].last().expect("合法移动必有盘子");
        self.anim = Some(MoveAnim {
            src,
            dst,
            disk,
            started: Instant::now(),
        });
        self.hint = format!("移动 {src} → {dst}");
        true
    }

    fn click_peg(&mut self, peg: usize) {
        if self.session.mode != Mode::Challenge || self.anim.is_some() || self.dialog.is_some() {
            return;
        }
        match self.selected {
            None => {
                if self.session.pegs[peg].is_empty() {
                    self.hint = "该柱为空，请选择有盘子的柱子".to_string();
                    return;
                }
                self.selected = Some(peg);
                self.hint = format!("已选柱子 {peg}，请选择目标柱");
            }
            Some(src) if src == peg => {
                self.selected = None;
                self.hint = "已取消选择".to_string();
            }
            Some(src) => {
                self.selected = None;
                self.begin_move(src, peg);
            }
        }
    }

    fn finish_animation(&mut self) {
        let Some(anim) = self.anim.take() else {
            return;
        };
        let solved = self.session.try_move(anim.src, anim.dst).unwrap_or(false);
        self.last_step = Instant::now();
        if self.session.mode != Mode::Challenge {
            self.session.advance_plan();
        } else if solved {
            let report = self.session.complete_challenge();
            self.dialog = Some(Dialog::Win(Session::finish_message(&report)));
            self.selected = None;
            self.hint = "挑战成功！记录已保存".to_string();
        }
        if solved && self.session.mode == Mode::Challenge {
            return;
        }
        if self.session.demo_finished() {
            self.session.auto_running = false;
            self.dialog = Some(Dialog::DemoDone);
        }
    }

    fn tick_animation(&mut self, ctx: &egui::Context) {
        if let Some(anim) = &self.anim {
            if anim.started.elapsed().as_secs_f32() >= ANIM_SECONDS {
                self.finish_animation();
            } else {
                ctx.request_repaint_after(Duration::from_millis(8));
            }
        }
    }

    fn tick_autoplay(&mut self, ctx: &egui::Context) {
        let s = &self.session;
        if s.mode != Mode::Auto || !s.auto_running || s.auto_paused || self.dialog.is_some() {
            return;
        }
        if s.demo_finished() {
            self.session.auto_running = false;
            self.dialog = Some(Dialog::DemoDone);
            return;
        }
        if self.anim.is_some() {
            return;
        }
        let elapsed = self.last_step.elapsed().as_secs_f64();
        if elapsed >= self.session.interval {
            if let Some((src, dst)) = self.session.next_planned() {
                self.begin_move(src, dst);
            }
        } else {
            let remain = self.session.interval - elapsed;
            ctx.request_repaint_after(Duration::from_secs_f64(remain.max(0.01)));
        }
    }

    fn start_current(&mut self) {
        self.session.start();
        self.selected = None;
        self.anim = None;
        self.last_step = Instant::now();
        self.hint = match self.session.mode {
            Mode::Challenge => "挑战开始！点击柱子选择源柱，再点击目标柱".to_string(),
            Mode::Auto => "自动演示开始".to_string(),
            Mode::Guess => "推断演示开始，点击“执行下一步”逐帧推进".to_string(),
        };
    }

    fn guess_step(&mut self) {
        if self.session.mode != Mode::Guess || self.anim.is_some() {
            return;
        }
        if let Some((src, dst)) = self.session.next_planned() {
            self.begin_move(src, dst);
        } else {
            self.session.auto_running = false;
            self.dialog = Some(Dialog::DemoDone);
        }
    }

    // ---------- 界面 ----------

    fn banner(&self, ui: &mut egui::Ui) {
        if !self.session.passed_10 {
            return;
        }
        let text = if self.session.passed_20 {
            "🏆 恭喜通关20层汉诺塔！你是当之无愧的汉诺塔大师！"
        } else {
            "🎉 恭喜通关10层！更精彩的挑战已经解锁！"
        };
        let frame = egui::Frame::NONE
            .fill(BANNER_BG)
            .inner_margin(egui::Margin::symmetric(10, 7));
        frame.show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(text)
                        .size(15.0)
                        .strong()
                        .color(BANNER_FG),
                );
            });
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("层数:");
            let limit = self.session.level_limit();
            egui::ComboBox::from_id_salt("level")
                .selected_text(format!("{}", self.session.n))
                .show_ui(ui, |ui| {
                    for n in core::MIN_LEVEL..=limit {
                        if ui
                            .selectable_label(self.session.n == n, n.to_string())
                            .clicked()
                        {
                            self.session.set_level(n);
                            self.selected = None;
                        }
                    }
                });

            ui.separator();
            ui.label("模式:");
            for mode in Mode::ALL {
                let selected = self.session.mode == mode;
                if ui.selectable_label(selected, mode.label()).clicked() && !selected {
                    self.session.set_mode(mode);
                    self.selected = None;
                    self.anim = None;
                    self.hint = format!("已切换到{}", mode.label());
                }
            }

            ui.separator();
            ui.add_enabled_ui(self.session.mode == Mode::Auto, |ui| {
                ui.label("间隔:");
                let mut interval = self.session.interval;
                if ui
                    .add(
                        egui::DragValue::new(&mut interval)
                            .range(0.1..=5.0)
                            .speed(0.1)
                            .fixed_decimals(1)
                            .suffix(" 秒"),
                    )
                    .changed()
                {
                    self.session.set_interval(interval);
                }
            });
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let start_text = match self.session.mode {
                Mode::Challenge => "开始挑战",
                Mode::Auto => "开始自动演示",
                Mode::Guess => "开始推断演示",
            };
            if ui.button(start_text).clicked() {
                self.start_current();
            }
            let can_pause = self.session.mode == Mode::Auto && self.session.auto_running;
            ui.add_enabled_ui(can_pause, |ui| {
                let label = if self.session.auto_paused {
                    "继续"
                } else {
                    "暂停"
                };
                if ui.button(label).clicked() {
                    self.session.toggle_pause();
                }
            });
            let can_step = self.session.mode == Mode::Guess
                && !self.session.demo_finished()
                && self.anim.is_none();
            ui.add_enabled_ui(can_step, |ui| {
                if ui.button("执行下一步").clicked() {
                    self.guess_step();
                }
            });
            if ui.button("重置").clicked() {
                self.session.reset();
                self.selected = None;
                self.anim = None;
                self.hint = "已重置".to_string();
            }
            if ui.button("挑战记录").clicked() {
                self.show_records = true;
            }
        });

        ui.add_space(4.0);
        let best = self.session.best();
        let elapsed = match self.session.elapsed_secs() {
            Some(s) => format_duration(s),
            None => "--".to_string(),
        };
        ui.label(
            egui::RichText::new(format!(
                "层数: {}   步数: {} / 最优: {}   用时: {}   {}",
                self.session.n, self.session.moves_done, best, elapsed, self.hint
            ))
            .color(INK),
        );
        ui.add_space(4.0);
    }

    fn board(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let geo = BoardGeometry::new(rect, self.session.n);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BG);

        // 地面
        let ground = Rect::from_min_max(
            egui::pos2(rect.left() + 16.0, geo.ground_y),
            egui::pos2(rect.right() - 16.0, geo.ground_y + 12.0),
        );
        painter.rect_filled(ground, 0.0, GROUND);

        let anim = self
            .anim
            .as_ref()
            .map(|a| (a.src, a.dst, a.disk, a.started));

        // 柱子、标签与盘子
        for (peg, x) in geo.pegs_x.iter().enumerate() {
            let x = *x;
            let pole = Rect::from_min_max(
                egui::pos2(x - 6.0, geo.top_y),
                egui::pos2(x + 6.0, geo.ground_y),
            );
            let pole_color = if self.selected == Some(peg) {
                BANNER_FG
            } else {
                PEG
            };
            painter.rect_filled(pole, 0.0, pole_color);
            painter.text(
                egui::pos2(x, geo.ground_y + 26.0),
                Align2::CENTER_CENTER,
                peg.to_string(),
                FontId::monospace(14.0),
                Color32::from_rgb(0x66, 0x66, 0x66),
            );

            let stack = &self.session.pegs[peg];
            for (row, &disk) in stack.iter().enumerate() {
                if let Some((_, _, anim_disk, _)) = anim {
                    if disk == anim_disk {
                        continue;
                    }
                }
                let width = geo.disk_width(disk, self.session.n);
                let y = geo.ground_y - (row as f32 + 1.0) * DISK_HEIGHT;
                let disk_rect = Rect::from_center_size(
                    egui::pos2(x, y + DISK_HEIGHT / 2.0),
                    vec2(width, DISK_HEIGHT - 2.0),
                );
                let color = disk_color(disk, self.session.n);
                painter.rect_filled(disk_rect, 4.0, color);
                painter.rect_stroke(
                    disk_rect,
                    4.0,
                    Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4a, 0x4a)),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    disk_rect.center(),
                    Align2::CENTER_CENTER,
                    disk.to_string(),
                    FontId::monospace(11.0),
                    Color32::WHITE,
                );
            }
        }

        // 已选提示
        if let Some(peg) = self.selected {
            let x = geo.pegs_x[peg];
            let badge = Rect::from_center_size(egui::pos2(x, geo.top_y - 12.0), vec2(58.0, 20.0));
            painter.rect_filled(badge, 6.0, SELECTED);
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "已选",
                FontId::proportional(12.0),
                Color32::from_rgb(0x5d, 0x40, 0x37),
            );
        }

        // 飞行动画
        if let Some((src, dst, disk, started)) = anim {
            let t = (started.elapsed().as_secs_f32() / ANIM_SECONDS).clamp(0.0, 1.0);
            let width = geo.disk_width(disk, self.session.n);
            let src_row = self.session.pegs[src]
                .iter()
                .position(|&d| d == disk)
                .unwrap_or(0);
            let dst_row = self.session.pegs[dst].len();
            let start_y = geo.ground_y - (src_row as f32 + 1.0) * DISK_HEIGHT + DISK_HEIGHT / 2.0;
            let end_y = geo.ground_y - (dst_row as f32 + 1.0) * DISK_HEIGHT + DISK_HEIGHT / 2.0;
            let top_y = geo.top_y + DISK_HEIGHT;
            let (x, y) = if t < 0.28 {
                let k = t / 0.28;
                (geo.pegs_x[src], start_y + (top_y - start_y) * ease(k))
            } else if t < 0.72 {
                let k = (t - 0.28) / 0.44;
                (
                    geo.pegs_x[src] + (geo.pegs_x[dst] - geo.pegs_x[src]) * ease(k),
                    top_y,
                )
            } else {
                let k = (t - 0.72) / 0.28;
                (geo.pegs_x[dst], top_y + (end_y - top_y) * ease(k))
            };
            let floating = Rect::from_center_size(egui::pos2(x, y), vec2(width, DISK_HEIGHT - 2.0));
            let color = disk_color(disk, self.session.n);
            painter.rect_filled(floating, 4.0, color);
            painter.rect_stroke(
                floating,
                4.0,
                Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4a, 0x4a)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                floating.center(),
                Align2::CENTER_CENTER,
                disk.to_string(),
                FontId::monospace(11.0),
                Color32::WHITE,
            );
        }

        // 点击
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if let Some(peg) = geo.peg_at(pos.x, pos.y) {
                    self.click_peg(peg);
                }
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(dialog) = &self.dialog {
            let (title, text) = match dialog {
                Dialog::Win(text) => ("挑战成功", text.clone()),
                Dialog::DemoDone => (
                    "演示完成",
                    "已完成最优解演示。本模式不计入挑战记录。".to_string(),
                ),
            };
            let mut open = true;
            let mut close = false;
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(text);
                    ui.add_space(8.0);
                    if ui.button("确定").clicked() {
                        close = true;
                    }
                });
            if close {
                open = false;
            }
            if !open {
                self.dialog = None;
            }
        }

        if self.show_records {
            let mut open = self.show_records;
            egui::Window::new("挑战记录")
                .open(&mut open)
                .resizable(true)
                .default_size([620.0, 300.0])
                .show(ctx, |ui| {
                    let records = self.session.records();
                    if records.is_empty() {
                        ui.label("暂无挑战记录");
                        return;
                    }
                    egui::Grid::new("records-grid")
                        .num_columns(5)
                        .striped(true)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            for header in ["时间", "层数", "步数", "理论最优", "用时(秒)"]
                            {
                                ui.label(egui::RichText::new(header).strong());
                            }
                            ui.end_row();
                            for r in &records {
                                ui.label(&r.timestamp);
                                ui.label(r.level.to_string());
                                ui.label(r.moves.to_string());
                                ui.label(r.best.to_string());
                                ui.label(format!("{:.1}", r.duration_sec));
                                ui.end_row();
                            }
                        });
                });
            self.show_records = open;
        }
    }

    /// 一帧界面（便于无头测试直接调用）。
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.frames += 1;
        let ctx = ui.ctx().clone();
        self.tick_animation(&ctx);
        self.tick_autoplay(&ctx);

        if self.session.passed_10 {
            egui::Panel::top("banner")
                .frame(egui::Frame::new().fill(BANNER_BG))
                .show(ui, |ui| self.banner(ui));
        }
        egui::Panel::bottom("controls")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(0xec, 0xec, 0xec))
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| self.controls(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.board(ui));
        self.dialogs(&ctx);

        if self.anim.is_some() || self.session.auto_running || self.selftest {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.session.elapsed_secs().is_some() {
            // 挑战计时进行中：保持秒表刷新
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.selftest && self.frames > 20 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

impl App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

/// 从 `assets/icon.ico` 里解码 256×256 图标，作为窗口图标。
fn window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.ico");
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Ico).ok()?;
    let image = image.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

fn native_options() -> NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size([760.0, 620.0])
        .with_title("汉诺塔");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    NativeOptions {
        viewport,
        ..Default::default()
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = storage::data_dir();
    eframe::run_native(
        "汉诺塔",
        native_options(),
        Box::new(move |cc: &CreationContext<'_>| {
            let app = GuiApp::new(data_dir.clone());
            app.apply_style(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|err| -> Box<dyn std::error::Error> {
        let message = err.to_string();
        if message.to_lowercase().contains("opengl") {
            format!(
                "图形界面启动失败：需要 OpenGL 2.0 及以上支持（{message}）。\
                 可改用 `--tui` 或 `--cli`。"
            )
            .into()
        } else {
            message.into()
        }
    })
}

impl GuiApp {
    fn apply_style(&self, ctx: &egui::Context) {
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = BG;
        visuals.window_fill = Color32::from_rgb(0xfa, 0xf8, 0xf3);
        ctx.set_visuals(visuals);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SEQ: AtomicU32 = AtomicU32::new(0);

    fn temp_dir() -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hanoi-gui-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn headless_dir() -> PathBuf {
        temp_dir()
    }

    #[test]
    fn geometry_disks_do_not_overlap() {
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(880.0, 470.0));
        for n in [5u32, 10, 20] {
            let geo = BoardGeometry::new(rect, n);
            assert!(geo.disk_width(n, n) <= geo.spacing, "大盘不得越过柱间距");
            assert!(geo.disk_width(1, n) < geo.disk_width(n, n));
            // 三根柱子等距且都在画布内
            assert!((geo.pegs_x[1] - geo.pegs_x[0] - geo.spacing).abs() < 0.01);
            assert!(geo.pegs_x[0] > rect.left());
            assert!(geo.pegs_x[2] < rect.right());
        }
    }

    #[test]
    fn peg_hit_testing() {
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(880.0, 470.0));
        let geo = BoardGeometry::new(rect, 5);
        for peg in 0..3 {
            assert_eq!(geo.peg_at(geo.pegs_x[peg], geo.ground_y - 20.0), Some(peg));
        }
        assert_eq!(geo.peg_at(rect.left() + 2.0, geo.ground_y - 20.0), None);
        assert_eq!(geo.peg_at(geo.pegs_x[0], geo.ground_y + 40.0), None);
    }

    #[test]
    fn headless_frames_render() {
        let mut app = GuiApp::new(headless_dir());
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(880.0, 720.0),
            )),
            ..Default::default()
        };
        for _ in 0..3 {
            let mut output = ctx.run_ui(input(), |ui| app.show(ui));
            output.textures_delta.clear();
        }
        assert!(app.frames >= 3);
    }

    #[test]
    fn click_selects_and_moves() {
        let mut app = GuiApp::new(headless_dir());
        app.click_peg(0);
        assert_eq!(app.selected, Some(0));
        app.click_peg(2);
        assert!(app.anim.is_some(), "开始动画");
        assert_eq!(app.selected, None);
        // 动画结束后落盘
        app.anim.as_mut().unwrap().started = Instant::now() - Duration::from_secs(1);
        let ctx = egui::Context::default();
        app.tick_animation(&ctx);
        assert_eq!(app.session.moves_done, 1);
    }

    #[test]
    fn empty_and_illegal_clicks_report_hint() {
        let mut app = GuiApp::new(headless_dir());
        app.click_peg(1);
        assert!(app.hint.contains("该柱为空"));
        app.click_peg(0);
        app.click_peg(2);
        app.anim.as_mut().unwrap().started = Instant::now() - Duration::from_secs(1);
        let ctx = egui::Context::default();
        app.tick_animation(&ctx);
        // 再试图把大盘压到小盘上
        app.click_peg(0);
        app.click_peg(2);
        assert!(app.hint.contains("非法移动"));
        assert_eq!(app.session.moves_done, 1);
    }

    #[test]
    fn mode_switch_and_controls() {
        let mut app = GuiApp::new(headless_dir());
        app.session.set_mode(Mode::Auto);
        assert_eq!(app.session.mode, Mode::Auto);
        app.start_current();
        assert!(app.session.auto_running);
        assert_eq!(app.session.plan.len() as u64, core::optimal_steps(5));
    }

    #[test]
    fn challenge_win_opens_dialog_and_records() {
        let mut app = GuiApp::new(headless_dir());
        for (src, dst) in core::generate_optimal_moves(5) {
            app.session.try_move(src, dst).unwrap();
        }
        let report = app.session.complete_challenge();
        app.dialog = Some(Dialog::Win(Session::finish_message(&report)));
        assert!(matches!(app.dialog, Some(Dialog::Win(_))));
        assert_eq!(app.session.records().len(), 1);
    }
}
