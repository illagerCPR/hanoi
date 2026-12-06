// SPDX-License-Identifier: GPL-3.0-or-later
//! 界面共用的对局状态机：三模式、移动校验、通关记录与解锁。
//!
//! TUI 与 GUI 都只负责绘制与交互，规则全部集中在这里，避免两端行为漂移。

use std::path::PathBuf;
use std::time::Instant;

use crate::core::{self, Pegs};
use crate::storage::{self, Record};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Challenge,
    Auto,
    Guess,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Challenge, Mode::Auto, Mode::Guess];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Challenge => "挑战模式",
            Mode::Auto => "自动模式",
            Mode::Guess => "推断模式",
        }
    }

    pub fn next(self) -> Mode {
        match self {
            Mode::Challenge => Mode::Auto,
            Mode::Auto => Mode::Guess,
            Mode::Guess => Mode::Challenge,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    SamePeg,
    EmptySource,
    Illegal,
}

impl MoveError {
    /// GUI/TUI 通用的错误提示文案。
    pub fn message(self) -> &'static str {
        match self {
            MoveError::SamePeg => "源柱与目标柱相同",
            MoveError::EmptySource => "该柱为空，请选择有盘子的柱子",
            MoveError::Illegal => "非法移动：大盘不能压在小盘上",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishReport {
    pub n: u32,
    pub moves: u64,
    pub best: u64,
    pub elapsed_secs: u64,
    pub first_10: bool,
    pub first_20: bool,
    pub passed_10: bool,
    pub passed_20: bool,
}

pub struct Session {
    pub data_dir: PathBuf,
    pub n: u32,
    pub mode: Mode,
    pub pegs: Pegs,
    pub moves_done: u64,
    pub plan: Vec<(usize, usize)>,
    pub plan_index: usize,
    pub interval: f64,
    pub auto_running: bool,
    pub auto_paused: bool,
    pub passed_10: bool,
    pub passed_20: bool,
    start_time: Option<Instant>,
}

impl Session {
    pub fn new(data_dir: PathBuf) -> Self {
        let mut session = Self {
            data_dir,
            n: core::MIN_LEVEL,
            mode: Mode::Challenge,
            pegs: core::initial_state(core::MIN_LEVEL),
            moves_done: 0,
            plan: Vec::new(),
            plan_index: 0,
            interval: 1.0,
            auto_running: false,
            auto_paused: false,
            passed_10: false,
            passed_20: false,
            start_time: None,
        };
        session.refresh_unlock();
        session
    }

    pub fn level_limit(&self) -> u32 {
        core::level_limit(self.passed_10)
    }

    pub fn best(&self) -> u64 {
        core::optimal_steps(self.n)
    }

    pub fn elapsed_secs(&self) -> Option<u64> {
        self.start_time.map(|t| t.elapsed().as_secs())
    }

    pub fn elapsed_text(&self) -> String {
        match self.elapsed_secs() {
            Some(s) => format!("{s}秒"),
            None => "--".to_string(),
        }
    }

    /// 从存储重新读取解锁状态（外部数据变化时调用）。
    pub fn refresh_unlock(&mut self) {
        self.passed_10 = storage::passed_in(&self.data_dir, 10);
        self.passed_20 = storage::passed_in(&self.data_dir, 20);
    }

    /// 重置盘面（挑战模式会重新开始计时）。
    pub fn reset(&mut self) {
        self.pegs = core::initial_state(self.n);
        self.moves_done = 0;
        self.plan.clear();
        self.plan_index = 0;
        self.auto_running = false;
        self.auto_paused = false;
        self.start_time = if self.mode == Mode::Challenge {
            Some(Instant::now())
        } else {
            None
        };
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.reset();
    }

    pub fn set_level(&mut self, n: u32) {
        self.n = n.clamp(core::MIN_LEVEL, self.level_limit());
        self.reset();
    }

    /// 开始/重新开始当前模式的演示或挑战。
    pub fn start(&mut self) {
        self.reset();
        match self.mode {
            Mode::Challenge => {}
            Mode::Auto | Mode::Guess => {
                self.plan = core::generate_optimal_moves(self.n);
                self.plan_index = 0;
                self.auto_running = self.mode == Mode::Auto;
            }
        }
    }

    /// 执行一次移动并校验规则，返回是否已通关。
    pub fn try_move(&mut self, src: usize, dst: usize) -> Result<bool, MoveError> {
        if src == dst {
            return Err(MoveError::SamePeg);
        }
        if self.pegs[src].is_empty() {
            return Err(MoveError::EmptySource);
        }
        if !core::is_legal(&self.pegs, src, dst) {
            return Err(MoveError::Illegal);
        }
        core::apply_move(&mut self.pegs, src, dst);
        self.moves_done += 1;
        Ok(core::is_solved(&self.pegs, self.n))
    }

    /// 挑战模式通关：写记录、登记进度、重置盘面，返回播报所需信息。
    pub fn complete_challenge(&mut self) -> FinishReport {
        let elapsed_secs = self.elapsed_secs().unwrap_or(0);
        let best = self.best();
        storage::add_record_in(
            &self.data_dir,
            self.n,
            self.moves_done as u32,
            best,
            elapsed_secs as f64,
        );
        let result = storage::register_clear_in(&self.data_dir, self.n);
        let first_10 = result.passed_10 && !self.passed_10;
        let first_20 = result.passed_20 && !self.passed_20;
        self.passed_10 |= result.passed_10;
        self.passed_20 |= result.passed_20;

        let report = FinishReport {
            n: self.n,
            moves: self.moves_done,
            best,
            elapsed_secs,
            first_10,
            first_20,
            passed_10: self.passed_10,
            passed_20: self.passed_20,
        };
        self.start_time = None;
        self.pegs = core::initial_state(self.n);
        self.moves_done = 0;
        self.plan.clear();
        self.plan_index = 0;
        self.auto_running = false;
        report
    }

    /// 演示模式（自动/推断）的下一条计划移动。
    pub fn next_planned(&self) -> Option<(usize, usize)> {
        self.plan.get(self.plan_index).copied()
    }

    pub fn advance_plan(&mut self) {
        self.plan_index += 1;
    }

    pub fn demo_finished(&self) -> bool {
        !self.plan.is_empty() && self.plan_index >= self.plan.len()
    }

    pub fn toggle_pause(&mut self) {
        if self.mode == Mode::Auto && self.auto_running {
            self.auto_paused = !self.auto_paused;
        }
    }

    pub fn set_interval(&mut self, seconds: f64) {
        self.interval = seconds.clamp(0.05, 5.0);
    }

    pub fn records(&self) -> Vec<Record> {
        storage::load_records_in(&self.data_dir)
    }

    /// 通关播报文案（挑战模式）。
    pub fn finish_message(report: &FinishReport) -> String {
        if report.first_20 {
            format!(
                "🏆 恭喜通关最高层挑战！你是当之无愧的汉诺塔大师！\n\n\
                 层数: {}，步数: {}，理论最优: {}，用时: {}秒",
                report.n, report.moves, report.best, report.elapsed_secs
            )
        } else if report.first_10 {
            format!(
                "🎉 恭喜通关10层！已解锁更高层数的挑战！\n\n\
                 层数: {}，步数: {}，理论最优: {}，用时: {}秒",
                report.n, report.moves, report.best, report.elapsed_secs
            )
        } else {
            format!(
                "挑战成功！层数: {}，步数: {}，理论最优: {}，用时: {}秒\n\n挑战记录已保存！",
                report.n, report.moves, report.best, report.elapsed_secs
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SEQ: AtomicU32 = AtomicU32::new(0);

    fn temp_dir() -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hanoi-session-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn challenge_move_rules() {
        let mut s = Session::new(temp_dir());
        assert_eq!(s.mode, Mode::Challenge);
        assert_eq!(s.try_move(0, 0), Err(MoveError::SamePeg));
        assert_eq!(s.try_move(1, 2), Err(MoveError::EmptySource));
        let solved = s.try_move(0, 2).unwrap();
        assert!(!solved);
        assert_eq!(s.moves_done, 1);
        assert_eq!(s.try_move(0, 2), Err(MoveError::Illegal));
    }

    #[test]
    fn challenge_win_records_once_and_unlocks() {
        let dir = temp_dir();
        let mut s = Session::new(dir.clone());
        s.set_level(10);
        for (src, dst) in core::generate_optimal_moves(10) {
            let solved = s.try_move(src, dst).unwrap();
            if solved {
                let report = s.complete_challenge();
                assert_eq!(report.n, 10);
                assert_eq!(report.moves, 1023);
                assert!(report.first_10);
                assert!(!report.first_20);
                assert!(report.passed_10);
            }
        }
        assert!(s.passed_10);
        assert_eq!(s.level_limit(), 20);
        assert_eq!(s.records().len(), 1);
        assert_eq!(s.moves_done, 0, "通关后盘面重置");
        // 再次通关不再触发 first_10
        s.set_level(10);
        for (src, dst) in core::generate_optimal_moves(10) {
            if s.try_move(src, dst).unwrap() {
                let report = s.complete_challenge();
                assert!(!report.first_10);
            }
        }
        assert_eq!(s.records().len(), 2);
        assert_eq!(s.level_limit(), 20);
    }

    #[test]
    fn auto_mode_generates_full_plan() {
        let dir = temp_dir();
        let mut s = Session::new(dir);
        s.set_mode(Mode::Auto);
        s.set_level(5);
        s.start();
        assert!(s.auto_running);
        assert_eq!(s.plan.len() as u64, core::optimal_steps(5));
        assert_eq!(s.next_planned(), Some((0, 2)));
        let mut steps = 0;
        while let Some((src, dst)) = s.next_planned() {
            s.try_move(src, dst).unwrap();
            s.advance_plan();
            steps += 1;
        }
        assert_eq!(steps, 31);
        assert!(s.demo_finished());
        assert!(s.records().is_empty(), "自动模式不写记录");
    }

    #[test]
    fn guess_mode_steps_one_by_one() {
        let dir = temp_dir();
        let mut s = Session::new(dir);
        s.set_mode(Mode::Guess);
        s.set_level(5);
        s.start();
        assert!(!s.auto_running, "推断模式不自动推进");
        assert_eq!(s.plan_index, 0);
        let (src, dst) = s.next_planned().unwrap();
        s.try_move(src, dst).unwrap();
        s.advance_plan();
        assert_eq!(s.plan_index, 1);
        assert!(s.records().is_empty());
    }

    #[test]
    fn mode_switch_resets_board() {
        let mut s = Session::new(temp_dir());
        s.try_move(0, 2).unwrap();
        assert_eq!(s.moves_done, 1);
        s.set_mode(Mode::Auto);
        assert_eq!(s.moves_done, 0);
        assert_eq!(s.interval, 1.0);
        assert_eq!(Mode::Challenge.next(), Mode::Auto);
        assert_eq!(Mode::Guess.next(), Mode::Challenge);
    }

    #[test]
    fn interval_is_clamped() {
        let mut s = Session::new(temp_dir());
        s.set_interval(0.0);
        assert_eq!(s.interval, 0.05);
        s.set_interval(9.0);
        assert_eq!(s.interval, 5.0);
    }

    #[test]
    fn level_is_clamped_to_unlock_state() {
        let mut s = Session::new(temp_dir());
        s.set_level(20);
        assert_eq!(s.n, 10, "未通关 10 层时最高只能选 10");
    }
}
