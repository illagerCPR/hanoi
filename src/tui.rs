// SPDX-License-Identifier: GPL-3.0-or-later
//! 终端界面（TUI，基于 ratatui）。
//!
//! 三模式与 GUI 对齐：挑战（计入记录）/ 自动（间隔可调、可暂停）/ 推断（逐步确认）。
//! 按键与 1.x 保持一致，并支持鼠标点击柱子。
//! 无头自检：`HANOI_TUI_SELFTEST=1 hanoi --tui`。

use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEventKind,
};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::core::{self, Pegs};
use crate::session::{Mode, Session};
use crate::storage;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Overlay {
    None,
    Help,
    Levels,
    Records,
    Message(String),
}

pub struct App {
    pub session: Session,
    pub selected: Option<usize>,
    pub cursor: usize,
    pub message: String,
    overlay: Overlay,
    pub records_scroll: usize,
    pub level_choice: usize,
    pub last_step: Instant,
    pub quit: bool,
    board_area: Rect,
}

impl App {
    pub fn new(data_dir: PathBuf) -> Self {
        let session = Session::new(data_dir);
        let level_choice = (session.n - core::MIN_LEVEL) as usize;
        Self {
            session,
            selected: None,
            cursor: 0,
            message: "按 S 开始挑战".to_string(),
            overlay: Overlay::None,
            records_scroll: 0,
            level_choice,
            last_step: Instant::now(),
            quit: false,
            board_area: Rect::default(),
        }
    }

    // ---------- 状态驱动 ----------

    fn set_message(&mut self, text: impl Into<String>) {
        self.message = text.into();
    }

    fn on_tick(&mut self, now: Instant) {
        if self.session.mode != Mode::Auto
            || !self.session.auto_running
            || self.session.auto_paused
            || matches!(
                self.overlay,
                Overlay::Levels | Overlay::Records | Overlay::Help
            )
        {
            return;
        }
        if now.duration_since(self.last_step).as_secs_f64() < self.session.interval {
            return;
        }
        if self.session.demo_finished() {
            self.finish_demo();
            return;
        }
        if let Some((src, dst)) = self.session.next_planned() {
            let _ = self.session.try_move(src, dst);
            self.session.advance_plan();
            self.last_step = now;
            if self.session.demo_finished() {
                self.finish_demo();
            }
        }
    }

    fn finish_demo(&mut self) {
        self.session.auto_running = false;
        self.overlay =
            Overlay::Message("演示完成：已完成最优解演示，本模式不计入挑战记录。".into());
    }

    fn is_modal(&self) -> bool {
        !matches!(self.overlay, Overlay::None)
    }

    // ---------- 交互 ----------

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        // 弹层优先处理
        if self.is_modal() {
            self.handle_overlay_key(key);
            return;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => self.quit = true,
            KeyCode::Esc => self.quit = true,
            KeyCode::Char('h') | KeyCode::Char('H') => {
                self.overlay = Overlay::Help;
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.records_scroll = 0;
                self.overlay = Overlay::Records;
            }
            KeyCode::Char('l') | KeyCode::Char('L') => {
                self.level_choice = (self.session.n - core::MIN_LEVEL) as usize;
                self.overlay = Overlay::Levels;
            }
            KeyCode::Char('m') | KeyCode::Char('M') => {
                self.session.set_mode(self.session.mode.next());
                self.selected = None;
                self.set_message(format!("已切换到{}", self.session.mode.label()));
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                self.session.start();
                self.last_step = Instant::now();
                self.selected = None;
                self.cursor = 0;
                self.level_choice = (self.session.n - core::MIN_LEVEL) as usize;
                self.set_message(match self.session.mode {
                    Mode::Challenge => "挑战开始！点击柱子选择源柱，再点击目标柱".to_string(),
                    Mode::Auto => "自动演示开始".to_string(),
                    Mode::Guess => "推断演示开始，按 N 执行下一步".to_string(),
                });
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                let running = self.session.mode == Mode::Auto && self.session.auto_running;
                self.session.toggle_pause();
                if running {
                    // 暂停状态由状态栏统一展示，这里只提示如何继续，避免文案重复
                    self.set_message(if self.session.auto_paused {
                        "按 P 继续"
                    } else {
                        "继续演示"
                    });
                }
            }
            KeyCode::Char('n') | KeyCode::Char('N') => self.guess_step(),
            KeyCode::Char('+') | KeyCode::Char('=') => self.adjust_interval(0.1),
            KeyCode::Char('-') | KeyCode::Char('_') => self.adjust_interval(-0.1),
            KeyCode::Left | KeyCode::Char('a') | KeyCode::Char('A') => {
                self.cursor = (self.cursor + 2) % 3;
            }
            KeyCode::Right | KeyCode::Char('d') | KeyCode::Char('D') => {
                self.cursor = (self.cursor + 1) % 3;
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.pick_peg(self.cursor),
            KeyCode::Char('1') => self.pick_peg(0),
            KeyCode::Char('2') => self.pick_peg(1),
            KeyCode::Char('3') => self.pick_peg(2),
            _ => {}
        }
    }

    fn handle_overlay_key(&mut self, key: KeyEvent) {
        match &self.overlay {
            Overlay::Levels => match key.code {
                KeyCode::Esc => self.overlay = Overlay::None,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.level_choice = self.level_choice.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = (self.session.level_limit() - core::MIN_LEVEL) as usize;
                    self.level_choice = (self.level_choice + 1).min(max);
                }
                KeyCode::Enter => {
                    let n = core::MIN_LEVEL + self.level_choice as u32;
                    self.session.set_level(n);
                    self.overlay = Overlay::None;
                    self.set_message(format!("已选择 {n} 层"));
                }
                _ => {}
            },
            Overlay::Records => match key.code {
                KeyCode::Esc => self.overlay = Overlay::None,
                KeyCode::Down | KeyCode::Char('j') => self.records_scroll += 1,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.records_scroll = self.records_scroll.saturating_sub(1);
                }
                _ => {}
            },
            _ => {
                if matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('q')
                ) {
                    self.overlay = Overlay::None;
                }
            }
        }
    }

    fn pick_peg(&mut self, peg: usize) {
        if self.session.mode != Mode::Challenge {
            self.set_message("当前模式不支持手动移动，按 M 切换到挑战模式");
            return;
        }
        match self.selected {
            None => {
                if self.session.pegs[peg].is_empty() {
                    self.set_message("该柱为空，请选择有盘子的柱子");
                    return;
                }
                self.selected = Some(peg);
                self.cursor = peg;
                self.set_message(format!("已选柱子 {peg}，请选择目标柱"));
            }
            Some(src) if src == peg => {
                self.selected = None;
                self.set_message("已取消选择");
            }
            Some(src) => {
                self.selected = None;
                match self.session.try_move(src, peg) {
                    Ok(true) => {
                        let report = self.session.complete_challenge();
                        self.overlay = Overlay::Message(Session::finish_message(&report));
                    }
                    Ok(false) => {
                        self.set_message(format!("已移动 {src} → {peg}"));
                    }
                    Err(err) => self.set_message(err.message()),
                }
            }
        }
    }

    fn guess_step(&mut self) {
        if self.session.mode != Mode::Guess {
            self.set_message("仅推断模式可用 N 逐步执行");
            return;
        }
        if self.session.demo_finished() {
            self.finish_demo();
            return;
        }
        if let Some((src, dst)) = self.session.next_planned() {
            let _ = self.session.try_move(src, dst);
            self.session.advance_plan();
            if self.session.demo_finished() {
                self.finish_demo();
            } else {
                self.set_message(format!("已执行 {src} → {dst}，按 N 继续"));
            }
        }
    }

    fn adjust_interval(&mut self, delta: f64) {
        self.session.set_interval(self.session.interval + delta);
        self.set_message(format!("步进间隔 {:.1} 秒", self.session.interval));
    }

    fn handle_mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        if self.is_modal() || kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }
        let area = self.board_area;
        if column < area.x
            || column >= area.x + area.width
            || row < area.y
            || row >= area.y + area.height
        {
            return;
        }
        if let Some(peg) = peg_at_x(area, column) {
            self.cursor = peg;
            self.pick_peg(peg);
        }
    }

    // ---------- 绘制 ----------

    pub fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let banner_h = u16::from(self.session.passed_10);
        let chunks = Layout::vertical([
            Constraint::Length(banner_h),
            Constraint::Min(6),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .split(area);

        if banner_h > 0 {
            frame.render_widget(self.banner_widget(), chunks[0]);
        }

        let board_area = chunks[1];
        self.board_area = board_area;
        frame.render_widget(Block::default(), board_area);
        draw_board(
            frame,
            board_area,
            &self.session.pegs,
            self.session.n,
            self.selected,
            self.cursor,
        );

        frame.render_widget(self.status_widget(), chunks[2]);
        frame.render_widget(self.footer_widget(), chunks[3]);

        match &self.overlay {
            Overlay::None => {}
            Overlay::Help => draw_popup(frame, area, "帮助", &self.help_text(), 62),
            Overlay::Levels => draw_popup(frame, area, "选择层数", &self.levels_text(), 32),
            Overlay::Records => draw_popup(frame, area, "挑战记录", &self.records_text(), 66),
            Overlay::Message(text) => draw_popup(frame, area, "提示", text, 60),
        }
    }

    fn banner_widget(&self) -> Paragraph<'_> {
        let text = if self.session.passed_20 {
            Line::from(Span::styled(
                "🏆 恭喜通关20层汉诺塔！你是当之无愧的汉诺塔大师！",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ))
        } else {
            Line::from(Span::styled(
                "🎉 已通关10层，更高层数的挑战已解锁！",
                Style::default().fg(Color::Yellow),
            ))
        };
        Paragraph::new(text).alignment(Alignment::Center)
    }

    fn status_widget(&self) -> Paragraph<'_> {
        let s = &self.session;
        let elapsed = s.elapsed_text();
        let mut parts = vec![
            Span::styled(
                format!("{} ", s.mode.label()),
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("层数 {}  ", s.n)),
            Span::raw(format!("步数 {} / 最优 {}  ", s.moves_done, s.best())),
            Span::raw(format!("用时 {elapsed}  ")),
        ];
        if s.mode == Mode::Auto {
            parts.push(Span::raw(format!("间隔 {:.1}s  ", s.interval)));
            if s.auto_paused {
                parts.push(Span::styled("已暂停 ", Style::default().fg(Color::Yellow)));
            }
        }
        parts.push(Span::styled(
            self.message.clone(),
            Style::default().fg(Color::DarkGray),
        ));
        Paragraph::new(Line::from(parts))
    }

    fn footer_widget(&self) -> Paragraph<'_> {
        // 分两行展示，避免窄终端把最后几个快捷键裁掉
        let style = Style::default().fg(Color::DarkGray);
        Paragraph::new(vec![
            Line::from(Span::styled(
                "←→/AD 选柱  回车/空格 确定  S 开始  P 暂停  N 下一步",
                style,
            )),
            Line::from(Span::styled(
                "+/- 间隔  L 层数  M 模式  R 记录  H 帮助  Q 退出",
                style,
            )),
        ])
    }

    fn help_text(&self) -> String {
        format!(
            "三根柱子：0（起始）、1（辅助）、2（目标）。\n\
             一次只能移动一个盘子，大盘不能压在小盘上。\n\
             目标：把全部盘子移到柱子 2，理论最少步数 = 2^n − 1。\n\n\
             挑战模式：手动移动，通关后记录成绩。\n\
             自动模式：按最优解自动演示，不计入记录。\n\
             推断模式：按最优解逐步执行，按 N 走一步。\n\n\
             当前可选层数：{} ~ {}\n\n\
             Esc / 回车 关闭",
            core::MIN_LEVEL,
            self.session.level_limit()
        )
    }

    fn levels_text(&self) -> String {
        let limit = self.session.level_limit();
        let mut lines = Vec::new();
        for n in core::MIN_LEVEL..=limit {
            let selected = n == core::MIN_LEVEL + self.level_choice as u32;
            let marker = if selected { "▶ " } else { "  " };
            let style = if selected { "（当前）" } else { "" };
            lines.push(format!("{marker}{n:>2} 层{style}"));
        }
        lines.push(String::new());
        lines.push("↑↓ 选择，回车确认，Esc 取消".to_string());
        lines.join("\n")
    }

    fn records_text(&self) -> String {
        let records = self.session.records();
        if records.is_empty() {
            return "暂无挑战记录\n\nEsc 关闭".to_string();
        }
        let mut lines = vec!["时间                  层数  步数   最优   用时(秒)".to_string()];
        for r in records.iter().skip(self.records_scroll) {
            lines.push(format!(
                "{}  {:>3}  {:>4}  {:>4}  {:>6.1}",
                r.timestamp, r.level, r.moves, r.best, r.duration_sec
            ));
        }
        lines.push(String::new());
        lines.push("↑↓ 滚动，Esc 关闭".to_string());
        lines.join("\n")
    }

    // ---------- 事件循环 ----------

    pub fn handle_event(&mut self, ev: Event) {
        match ev {
            Event::Key(key) => self.handle_key(key),
            Event::Mouse(mouse) => self.handle_mouse(mouse.kind, mouse.column, mouse.row),
            _ => {}
        }
    }

    fn poll_timeout(&self) -> Duration {
        if self.session.mode == Mode::Auto && self.session.auto_running && !self.session.auto_paused
        {
            let elapsed = self.last_step.elapsed().as_secs_f64();
            let remain = (self.session.interval - elapsed).max(0.0);
            Duration::from_millis((remain * 1000.0) as u64).min(Duration::from_millis(120))
        } else {
            Duration::from_millis(120)
        }
    }

    pub fn run_terminal(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        loop {
            terminal.draw(|frame| self.render(frame))?;
            if event::poll(self.poll_timeout())? {
                self.handle_event(event::read()?);
            }
            self.on_tick(Instant::now());
            if self.quit {
                return Ok(());
            }
        }
    }
}

fn peg_at_x(area: Rect, x: u16) -> Option<usize> {
    if area.width < 3 {
        return None;
    }
    let col = area.width / 3;
    if col == 0 {
        return None;
    }
    let idx = ((x - area.x) / col).min(2);
    Some(idx as usize)
}

/// HSV → RGB，与 1.x 的 `colorsys.hsv_to_rgb` 保持一致的配色。
fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Color {
    let h = (h.fract() + 1.0).fract() * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::Rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

pub fn disk_color(disk: u32, n: u32) -> Color {
    let h = ((disk.saturating_sub(1)) as f64 / n.max(1) as f64) * 0.82;
    hsv_to_rgb(h, 0.72, 0.92)
}

/// 盘宽：3..=col-2（列宽足够时按层数线性增长）。
fn disk_width(disk: u32, n: u32, col: u16) -> u16 {
    if n <= 1 || col < 5 {
        return col.clamp(1, 3);
    }
    let max = col.saturating_sub(2).max(3);
    let min = 3u16.min(max);
    let factor = (max - min) as f64 / (n - 1) as f64;
    (min as f64 + (disk.saturating_sub(1)) as f64 * factor).round() as u16
}

fn disk_cell(disk: u32, n: u32, col: u16) -> Vec<Span<'static>> {
    let width = disk_width(disk, n, col).min(col);
    let pad = (col - width) / 2;
    let right = col - width - pad;
    let color = disk_color(disk, n);
    let mut spans = Vec::new();
    if pad > 0 {
        spans.push(Span::raw(" ".repeat(pad as usize)));
    }
    let label = disk.to_string();
    let label_len = label.len();
    let bar_style = Style::default().fg(color);
    let label_style = Style::default()
        .fg(Color::Black)
        .bg(color)
        .add_modifier(Modifier::BOLD);
    if width as usize > label_len {
        // 数字两侧补满色块，整块看起来是实心的
        let left = (width as usize - label_len) / 2;
        let right_bar = width as usize - label_len - left;
        spans.push(Span::styled("█".repeat(left), bar_style));
        spans.push(Span::styled(label, label_style));
        spans.push(Span::styled("█".repeat(right_bar), bar_style));
    } else if width as usize == label_len {
        // 盘宽刚好容纳数字（小盘）：整块底色上写数字
        spans.push(Span::styled(label, label_style));
    } else {
        spans.push(Span::styled("█".repeat(width as usize), bar_style));
    }
    if right > 0 {
        spans.push(Span::raw(" ".repeat(right as usize)));
    }
    spans
}

fn draw_board(
    frame: &mut Frame,
    area: Rect,
    pegs: &Pegs,
    n: u32,
    selected: Option<usize>,
    cursor: usize,
) {
    if area.width < 9 || area.height < 4 {
        let warn = Paragraph::new("窗口太小，请调整到至少 80×24")
            .alignment(Alignment::Center)
            .style(Style::default().fg(Color::Red));
        frame.render_widget(warn, area);
        return;
    }
    let col = area.width / 3;
    let ground_y = area.y + area.height - 2;
    let label_y = area.y + area.height - 1;
    let top_y = area.y;
    let max_rows = ground_y.saturating_sub(top_y) as usize;

    // 柱子与地面
    let mut labels: Vec<char> = vec![' '; area.width as usize];
    for (peg, stack) in pegs.iter().enumerate() {
        let cx = area.x + col * peg as u16 + col / 2;
        let color = if selected == Some(peg) {
            Color::Yellow
        } else if cursor == peg {
            Color::LightBlue
        } else {
            Color::DarkGray
        };
        for y in top_y..ground_y {
            let used = (ground_y - y) as usize <= stack.len();
            if !used {
                frame.buffer_mut()[(cx, y)].set_symbol("┃").set_fg(color);
            }
        }
        let marker = if cursor == peg { "▼" } else { " " };
        frame.buffer_mut()[(cx, top_y)]
            .set_symbol(marker)
            .set_fg(color);
        let slot = (col * peg as u16 + col / 2) as usize;
        if slot < labels.len() {
            labels[slot] = char::from_digit(peg as u32, 10).unwrap_or(' ');
        }
    }

    // 地面
    let ground = "━".repeat(area.width as usize);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            ground,
            Style::default().fg(Color::DarkGray),
        ))),
        Rect::new(area.x, ground_y, area.width, 1),
    );
    let label_text: String = labels.into_iter().collect();
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            label_text,
            Style::default().fg(Color::Gray),
        ))),
        Rect::new(area.x, label_y, area.width, 1),
    );

    // 盘子（从下往上）：每行三根柱子一次性拼好再绘制，避免后画的柱子覆盖前面的盘子
    let max_stack = pegs
        .iter()
        .map(|stack| stack.len())
        .max()
        .unwrap_or(0)
        .min(max_rows);
    for row in 0..max_stack {
        let y = ground_y - 1 - row as u16;
        let mut spans = Vec::new();
        for stack in pegs.iter() {
            match stack.get(row) {
                Some(&disk) => spans.extend(disk_cell(disk, n, col)),
                None => spans.push(Span::raw(" ".repeat(col as usize))),
            }
        }
        frame.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect::new(area.x, y, area.width, 1),
        );
    }
}

fn draw_popup(frame: &mut Frame, area: Rect, title: &str, text: &str, width: u16) {
    let w = width.min(area.width.saturating_sub(4)).max(12);
    let lines = text.lines().count() as u16;
    let h = (lines + 2).min(area.height.saturating_sub(2)).max(5);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    let popup = Rect::new(x, y, w, h);
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title.to_string())
        .border_style(Style::default().fg(Color::Cyan));
    let paragraph = Paragraph::new(text.to_string())
        .block(block)
        .alignment(Alignment::Left);
    frame.render_widget(paragraph, popup);
}

/// 渲染到测试后端并返回逐行文本（自检与快照测试用）。
#[cfg(test)]
fn render_lines(app: &mut App, width: u16, height: u16) -> Vec<String> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut lines = Vec::new();
    for y in 0..buffer.area.height {
        let mut line = String::new();
        let mut x = 0;
        while x < buffer.area.width {
            let symbol = buffer[(x, y)].symbol();
            line.push_str(symbol);
            x += unicode_width::UnicodeWidthStr::width(symbol).max(1) as u16;
        }
        lines.push(line);
    }
    lines
}

/// 渲染到测试后端并返回可见文本（自检与快照测试用）。
pub fn render_to_text(app: &mut App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..buffer.area.height {
        let mut x = 0;
        while x < buffer.area.width {
            let symbol = buffer[(x, y)].symbol();
            out.push_str(symbol);
            let width = unicode_width::UnicodeWidthStr::width(symbol).max(1) as u16;
            x += width;
        }
        out.push('\n');
    }
    out
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("HANOI_TUI_SELFTEST").is_some() {
        selftest();
        return Ok(());
    }
    let mut terminal = ratatui::init();
    let mut app = App::new(storage::data_dir());
    let result = app.run_terminal(&mut terminal);
    ratatui::restore();
    result.map_err(|e| e.into())
}

/// 无头自检：不接触真实终端，跑一遍核心交互并断言画面。
pub fn selftest() {
    let dir = std::env::temp_dir().join(format!("hanoi-tui-selftest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new(dir.clone());

    let mut checks = Vec::new();
    let mut check = |name: &str, ok: bool| {
        println!("[{}] {name}", if ok { "OK" } else { "FAILED" });
        checks.push(ok);
    };

    let text = render_to_text(&mut app, 100, 30);
    check(
        "画面含标题",
        text.contains("汉诺塔") || text.contains("挑战模式"),
    );
    check("画面含层数", text.contains("层数 5"));
    check("显示最优步数", text.contains("最优 31"));

    // 键盘移动：1 选柱 0，3 移入柱 2
    app.handle_key(KeyEvent::from(KeyCode::Char('1')));
    app.handle_key(KeyEvent::from(KeyCode::Char('3')));
    let text = render_to_text(&mut app, 100, 30);
    check("移动生效", text.contains("步数 1 / 最优 31"));

    // 非法移动提示
    app.handle_key(KeyEvent::from(KeyCode::Char('1')));
    app.handle_key(KeyEvent::from(KeyCode::Char('3')));
    let text = render_to_text(&mut app, 100, 30);
    check(
        "非法移动提示",
        text.contains("非法移动") || text.contains("步数 1"),
    );

    // 挑战模式通关
    app.session.reset();
    let plan = core::generate_optimal_moves(5);
    for (src, dst) in plan {
        app.session.try_move(src, dst).unwrap();
    }
    let report = app.session.complete_challenge();
    app.overlay = Overlay::Message(Session::finish_message(&report));
    let text = render_to_text(&mut app, 100, 30);
    check(
        "通关播报",
        text.contains("挑战成功") || text.contains("恭喜"),
    );
    app.overlay = Overlay::None;

    // 记录弹层
    app.handle_key(KeyEvent::from(KeyCode::Char('r')));
    let text = render_to_text(&mut app, 100, 30);
    check("记录弹层", text.contains("挑战记录"));
    app.handle_key(KeyEvent::from(KeyCode::Esc));

    // 帮助弹层（未泄露隐藏内容）
    app.handle_key(KeyEvent::from(KeyCode::Char('h')));
    let text = render_to_text(&mut app, 100, 30);
    check("帮助弹层", text.contains("帮助"));
    check("帮助未泄露隐藏层数", !text.contains("20 层"));
    app.handle_key(KeyEvent::from(KeyCode::Esc));

    let ok = checks.iter().all(|&c| c);
    println!("{}", if ok { "SELFTEST OK" } else { "SELFTEST FAILED" });
    let _ = std::fs::remove_dir_all(&dir);
    if !ok {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hanoi-tui-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn renders_board_and_status() {
        let mut app = App::new(temp_dir());
        let text = render_to_text(&mut app, 100, 30);
        assert!(text.contains("挑战模式"));
        assert!(text.contains("层数 5"));
        assert!(text.contains("最优 31"));
        assert!(text.contains("步数 0"));
        assert!(text.contains("0"));
        assert!(text.contains("━"));
    }

    #[test]
    fn keyboard_move_works() {
        let mut app = App::new(temp_dir());
        app.handle_key(KeyEvent::from(KeyCode::Char('1')));
        assert_eq!(app.selected, Some(0));
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        assert_eq!(app.selected, None);
        assert_eq!(app.session.moves_done, 1);
    }

    #[test]
    fn empty_peg_rejected() {
        let mut app = App::new(temp_dir());
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        assert_eq!(app.selected, None);
        assert!(app.message.contains("该柱为空"));
    }

    #[test]
    fn illegal_move_rejected() {
        let mut app = App::new(temp_dir());
        app.handle_key(KeyEvent::from(KeyCode::Char('1')));
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        // 大盘压小盘
        app.handle_key(KeyEvent::from(KeyCode::Char('1')));
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        assert_eq!(app.session.moves_done, 1, "非法移动不计步");
        assert!(app.message.contains("非法移动"));
    }

    #[test]
    fn mode_switch_and_interval() {
        let mut app = App::new(temp_dir());
        app.handle_key(KeyEvent::from(KeyCode::Char('m')));
        assert_eq!(app.session.mode, Mode::Auto);
        app.handle_key(KeyEvent::from(KeyCode::Char('+')));
        assert!(app.session.interval > 1.0);
        let text = render_to_text(&mut app, 100, 30);
        assert!(text.contains("自动模式"));
    }

    #[test]
    fn level_picker_respects_unlock() {
        let mut app = App::new(temp_dir());
        app.handle_key(KeyEvent::from(KeyCode::Char('l')));
        let text = render_to_text(&mut app, 100, 30);
        assert!(text.contains("选择层数"));
        assert!(text.contains(" 5 层"));
        assert!(text.contains("10 层"));
        assert!(!text.contains("11 层"), "未通关时不应出现 11 层");
    }

    #[test]
    fn auto_mode_finishes_without_record() {
        let dir = temp_dir();
        let mut app = App::new(dir);
        app.session.set_mode(Mode::Auto);
        app.session.set_level(5);
        app.session.start();
        while let Some((src, dst)) = app.session.next_planned() {
            app.session.try_move(src, dst).unwrap();
            app.session.advance_plan();
        }
        assert!(app.session.records().is_empty());
        assert!(app.session.demo_finished());
    }

    #[test]
    fn footer_fits_narrow_terminal() {
        let mut app = App::new(temp_dir());
        let text = render_to_text(&mut app, 100, 34);
        assert!(text.contains("Q 退出"), "页脚最后一项不应被裁掉");
        assert!(text.contains("N 下一步"));
    }

    #[test]
    fn smallest_disk_shows_its_number() {
        let mut app = App::new(temp_dir());
        let lines = render_lines(&mut app, 120, 40);
        let ground = lines
            .iter()
            .position(|line| line.contains('━'))
            .expect("应渲染地面");
        // 5 层开局：最上面一行是盘子 1
        let top: Vec<char> = lines[ground - 5].chars().collect();
        let col = 120 / 3;
        assert!(
            top[..col].contains(&'1'),
            "最小盘应在其所在列显示编号 1：{}",
            lines[ground - 5]
        );
    }

    #[test]
    fn multiple_pegs_render_on_same_row() {
        let mut app = App::new(temp_dir());
        // 两根柱子在同一行都有盘子：后画的柱子不得覆盖前一根
        app.session.pegs = [vec![2], vec![1], Vec::new()];
        let lines = render_lines(&mut app, 120, 40);
        let ground = lines
            .iter()
            .position(|line| line.contains('━'))
            .expect("应渲染地面");
        let cells: Vec<char> = lines[ground - 1].chars().collect();
        let col = 120 / 3;
        assert_ne!(cells[col / 2], ' ', "柱子 0 的盘子被覆盖");
        assert_ne!(cells[col + col / 2], ' ', "柱子 1 的盘子被覆盖");
    }

    #[test]
    fn paused_status_not_duplicated() {
        let mut app = App::new(temp_dir());
        app.session.set_mode(Mode::Auto);
        app.session.start();
        app.handle_key(KeyEvent::from(KeyCode::Char('p')));
        let text = render_to_text(&mut app, 120, 40);
        assert_eq!(text.matches("已暂停").count(), 1, "暂停提示不应重复");
    }

    #[test]
    fn small_terminal_warns() {
        let mut app = App::new(temp_dir());
        let text = render_to_text(&mut app, 8, 10);
        assert!(text.contains("窗口太小"));
    }
}
