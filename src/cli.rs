// SPDX-License-Identifier: GPL-3.0-or-later
//! 汉诺塔命令行模式（仅挑战模式）。
//!
//! 命令设计与输出格式见 `CLI.md`。输出保持稳定可解析，错误信息以 `错误: ` 开头。

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;

use crate::core::{self, Pegs};
use crate::storage::{self, Record};

fn peg_alias(token: &str) -> Option<usize> {
    match token {
        "0" | "a" | "A" => Some(0),
        "1" | "b" | "B" => Some(1),
        "2" | "c" | "C" => Some(2),
        _ => None,
    }
}

pub struct CliGame {
    n: Option<u32>,
    state: Pegs,
    moves_done: u64,
    start_time: Option<Instant>,
    data_dir: PathBuf,
}

impl Default for CliGame {
    fn default() -> Self {
        Self::new(storage::data_dir())
    }
}

impl CliGame {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            n: None,
            state: [Vec::new(), Vec::new(), Vec::new()],
            moves_done: 0,
            start_time: None,
            data_dir,
        }
    }

    /// 交互式主循环：从 `reader` 逐行读命令，向 `writer` 输出。
    pub fn run<R: BufRead, W: Write>(&mut self, mut reader: R, mut writer: W) -> io::Result<()> {
        writeln!(writer, "汉诺塔 - 命令行挑战模式")?;
        writeln!(writer, "输入 help 查看命令说明")?;
        let mut line = String::new();
        loop {
            write!(writer, "> ")?;
            writer.flush()?;
            line.clear();
            let read = reader.read_line(&mut line)?;
            if read == 0 {
                writeln!(writer)?;
                writeln!(writer, "再见！")?;
                return Ok(());
            }
            let mut input = line.trim();
            if let Some(rest) = input.strip_prefix('\u{feff}') {
                input = rest.trim();
            }
            if input.is_empty() {
                continue;
            }
            let mut parts = input.split_whitespace();
            let cmd = parts.next().unwrap_or("").to_lowercase();
            let args: Vec<&str> = parts.collect();
            if !self.dispatch(&cmd, &args, &mut writer)? {
                return Ok(());
            }
        }
    }

    /// 返回 `false` 表示退出。
    fn dispatch<W: Write>(&mut self, cmd: &str, args: &[&str], out: &mut W) -> io::Result<bool> {
        match cmd {
            "quit" | "exit" | "q" => return Ok(false),
            "help" => self.help(out)?,
            "start" => self.start(args, out)?,
            "move" => self.handle_move(args, out)?,
            "hint" => self.hint(out)?,
            "best" => self.best(out)?,
            "status" => self.status(out)?,
            "record" => self.record(out)?,
            _ => writeln!(out, "错误: 未知命令 '{cmd}'，输入 help 查看命令说明")?,
        }
        Ok(true)
    }

    fn level_limit(&self) -> u32 {
        core::level_limit(storage::passed_in(&self.data_dir, 10))
    }

    fn show_board<W: Write>(&self, out: &mut W) -> io::Result<()> {
        let n = self.n.unwrap_or(0);
        writeln!(
            out,
            "{}",
            core::format_state(&self.state, self.moves_done, core::optimal_steps(n))
        )
    }

    fn elapsed_text(&self) -> String {
        match self.start_time {
            Some(start) => format!("{}秒", start.elapsed().as_secs()),
            None => "--".to_string(),
        }
    }

    fn require_game<W: Write>(&self, out: &mut W) -> io::Result<bool> {
        if self.n.is_none() {
            writeln!(out, "错误: 尚未开始挑战，请先使用 start <n> 开始")?;
            return Ok(false);
        }
        Ok(true)
    }

    fn help<W: Write>(&self, out: &mut W) -> io::Result<()> {
        let limit = self.level_limit();
        writeln!(out, "可用命令:")?;
        writeln!(
            out,
            "  start <n>         开始新的挑战，n 为层数（{}~{}）",
            core::MIN_LEVEL,
            limit
        )?;
        writeln!(
            out,
            "  move <a> <b>      移动盘子，a/b 为柱子编号 0/1/2（或 A/B/C）"
        )?;
        writeln!(out, "  hint              提示下一步建议移动")?;
        writeln!(out, "  best              显示当前层数的理论最优步数")?;
        writeln!(out, "  status            查看当前棋盘状态")?;
        writeln!(out, "  record            查看挑战记录")?;
        writeln!(out, "  help              显示本帮助")?;
        writeln!(out, "  quit              退出程序")?;
        Ok(())
    }

    fn start<W: Write>(&mut self, args: &[&str], out: &mut W) -> io::Result<()> {
        if args.len() != 1 {
            writeln!(out, "错误: 用法: start <n>")?;
            return Ok(());
        }
        let Ok(n) = args[0].parse::<i64>() else {
            writeln!(out, "错误: 层数必须是整数")?;
            return Ok(());
        };
        let limit = self.level_limit() as i64;
        if n < core::MIN_LEVEL as i64 || n > limit {
            writeln!(
                out,
                "错误: 层数必须在 {} 到 {} 之间",
                core::MIN_LEVEL,
                limit
            )?;
            return Ok(());
        }
        let n = n as u32;
        self.n = Some(n);
        self.state = core::initial_state(n);
        self.moves_done = 0;
        self.start_time = Some(Instant::now());
        writeln!(
            out,
            "开始挑战：{n} 层（理论最优步数: {}）",
            core::optimal_steps(n)
        )?;
        self.show_board(out)
    }

    fn handle_move<W: Write>(&mut self, args: &[&str], out: &mut W) -> io::Result<()> {
        if !self.require_game(out)? {
            return Ok(());
        }
        if args.len() != 2 {
            writeln!(out, "错误: 用法: move <a> <b>")?;
            return Ok(());
        }
        let (Some(src), Some(dst)) = (peg_alias(args[0]), peg_alias(args[1])) else {
            writeln!(out, "错误: 柱子编号必须是 0/1/2 或 A/B/C")?;
            return Ok(());
        };
        if src == dst {
            writeln!(out, "错误: 源柱与目标柱相同")?;
            return Ok(());
        }
        if self.state[src].is_empty() {
            writeln!(out, "错误: 源柱上没有盘子")?;
            return Ok(());
        }
        if !core::is_legal(&self.state, src, dst) {
            writeln!(out, "错误: 非法移动（大盘不能放在小盘上）")?;
            return Ok(());
        }
        core::apply_move(&mut self.state, src, dst);
        self.moves_done += 1;
        self.show_board(out)?;
        let n = self.n.unwrap_or(0);
        if core::is_solved(&self.state, n) {
            self.finish(out)?;
        }
        Ok(())
    }

    fn hint<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        if !self.require_game(out)? {
            return Ok(());
        }
        let n = self.n.unwrap_or(0);
        if core::is_solved(&self.state, n) {
            writeln!(out, "提示: 已经完成挑战！")?;
            return Ok(());
        }
        let plan = core::plan_from_state(&self.state, n, core::TARGET);
        match plan.first() {
            Some(&(src, dst)) => writeln!(out, "建议下一步: {src} → {dst}")?,
            None => writeln!(out, "提示: 没有可行的下一步")?,
        }
        Ok(())
    }

    fn best<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        if !self.require_game(out)? {
            return Ok(());
        }
        writeln!(
            out,
            "理论最优步数: {}",
            core::optimal_steps(self.n.unwrap_or(0))
        )?;
        Ok(())
    }

    fn status<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        if !self.require_game(out)? {
            return Ok(());
        }
        self.show_board(out)?;
        writeln!(out, "用时: {}", self.elapsed_text())?;
        Ok(())
    }

    fn record<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        let records = storage::load_records_in(&self.data_dir);
        write_records(&records, out)
    }

    fn finish<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        let n = self.n.unwrap_or(0);
        let elapsed = self
            .start_time
            .map(|s| s.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        self.start_time = None;
        let best = core::optimal_steps(n);
        storage::add_record_in(&self.data_dir, n, self.moves_done as u32, best, elapsed);
        let result = storage::register_clear_in(&self.data_dir, n);
        writeln!(out, "恭喜！你完成了汉诺塔挑战！")?;
        writeln!(
            out,
            "层数: {n}，步数: {}，理论最优: {best}，用时: {}秒",
            self.moves_done, elapsed as u64
        )?;
        writeln!(out, "挑战记录已保存。")?;
        if result.passed_20 {
            writeln!(out, "🏆 恭喜通关最高层挑战！你是当之无愧的汉诺塔大师！")?;
        } else if result.passed_10 {
            writeln!(out, "🎉 恭喜通关10层！已解锁更高层数的挑战！")?;
        }
        self.state = core::initial_state(n);
        self.n = None;
        self.moves_done = 0;
        Ok(())
    }
}

/// 渲染挑战记录表格（CLI 与 GUI/TUI 共用同一数据源）。
pub fn write_records<W: Write>(records: &[Record], out: &mut W) -> io::Result<()> {
    if records.is_empty() {
        writeln!(out, "暂无挑战记录")?;
        return Ok(());
    }
    writeln!(out, "时间                  层数  步数   最优   用时(秒)")?;
    for r in records {
        writeln!(
            out,
            "{}  {:>3}  {:>4}  {:>4}  {:>6.1}",
            r.timestamp, r.level, r.moves, r.best, r.duration_sec
        )?;
    }
    Ok(())
}

/// CLI 入口：强制 UTF-8（Rust 的 stdin/stdout 本就是 UTF-8），执行交互循环。
pub fn run() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut game = CliGame::new(storage::data_dir());
    game.run(stdin.lock(), stdout.lock())
}

/// 测试用：给定输入文本与数据目录，返回完整输出。
#[cfg(test)]
pub fn run_capture(input: &str, data_dir: &std::path::Path) -> String {
    let mut game = CliGame::new(data_dir.to_path_buf());
    let mut out = Vec::new();
    game.run(io::Cursor::new(input.as_bytes()), &mut out)
        .unwrap();
    String::from_utf8(out).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SEQ: AtomicU32 = AtomicU32::new(0);

    fn temp_dir() -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hanoi-cli-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn start_best_and_exit() {
        let dir = temp_dir();
        let out = run_capture("start 5\nbest\nquit\n", &dir);
        assert!(out.starts_with("汉诺塔 - 命令行挑战模式\n输入 help 查看命令说明\n> "));
        assert!(out.contains("开始挑战：5 层（理论最优步数: 31）"));
        assert!(out.contains("理论最优步数: 31"));
    }

    #[test]
    fn eof_exits_cleanly() {
        let dir = temp_dir();
        let out = run_capture("help\n", &dir);
        assert!(out.contains("再见！"));
        assert!(out.contains("  start <n>         开始新的挑战，n 为层数（5~10）"));
    }

    #[test]
    fn move_and_status_output() {
        let dir = temp_dir();
        let out = run_capture("start 5\nmove 0 2\nstatus\nquit\n", &dir);
        assert!(out.contains("| 1 ||   ||   |"));
        assert!(out.contains("步数: 1 / 最优: 31"));
        assert!(out.contains("用时: "));
    }

    #[test]
    fn error_messages_exact() {
        let dir = temp_dir();
        let out = run_capture(
            "move 0 2\nstart\nstart abc\nstart 4\nstart 11\nstart 5\nmove 0\nmove 9 2\nmove 0 0\nmove 1 2\nmove 0 2\nmove 0 2\nfoo\nquit\n",
            &dir,
        );
        for expected in [
            "错误: 尚未开始挑战，请先使用 start <n> 开始",
            "错误: 用法: start <n>",
            "错误: 层数必须是整数",
            "错误: 层数必须在 5 到 10 之间",
            "错误: 用法: move <a> <b>",
            "错误: 柱子编号必须是 0/1/2 或 A/B/C",
            "错误: 源柱与目标柱相同",
            "错误: 源柱上没有盘子",
            "错误: 非法移动（大盘不能放在小盘上）",
            "错误: 未知命令 'foo'，输入 help 查看命令说明",
        ] {
            assert!(out.contains(expected), "缺少 {expected:?}\n{out}");
        }
    }

    #[test]
    fn hint_follows_optimal_and_wins() {
        let dir = temp_dir();
        let mut script = String::from("start 5\n");
        let mut state = core::initial_state(5);
        let plan = core::generate_optimal_moves(5);
        for (src, dst) in plan {
            script.push_str(&format!("hint\nmove {src} {dst}\n"));
            core::apply_move(&mut state, src, dst);
        }
        script.push_str("status\nrecord\nquit\n");
        let out = run_capture(&script, &dir);
        assert!(out.contains("建议下一步: 0 → 2"));
        assert!(out.contains("恭喜！你完成了汉诺塔挑战！"));
        assert!(out.contains("层数: 5，步数: 31，理论最优: 31，用时: 0秒"));
        assert!(out.contains("挑战记录已保存。"));
        assert!(out.contains("时间                  层数  步数   最优   用时(秒)"));
        assert!(out.contains("  5    31    31     0.0"));
        // 通关后回到未开始状态
        assert!(out.contains("错误: 尚未开始挑战，请先使用 start <n> 开始"));
    }

    #[test]
    fn unlock_after_ten_levels() {
        let dir = temp_dir();
        fs::write(dir.join("progress.json"), "{\"max_cleared\": 10}").unwrap();
        let out = run_capture("help\nstart 20\nquit\n", &dir);
        assert!(out.contains("层数（5~20）"));
        assert!(out.contains("开始挑战：20 层"));
        assert!(!out.contains("解锁"));
    }

    #[test]
    fn hidden_info_not_leaked_before_ten() {
        let dir = temp_dir();
        let out = run_capture("help\nstart 11\nrecord\nquit\n", &dir);
        assert!(!out.contains("20"));
        assert!(!out.contains("🏆"));
        assert!(out.contains("错误: 层数必须在 5 到 10 之间"));
    }

    #[test]
    fn alias_uppercase_and_bom() {
        let dir = temp_dir();
        let out = run_capture("\u{feff}start 5\nmove A C\nquit\n", &dir);
        assert!(out.contains("步数: 1 / 最优: 31"));
    }

    #[test]
    fn records_table_alignment() {
        let dir = temp_dir();
        storage::add_record_in(&dir, 10, 1023, 1023, 65.4);
        storage::add_record_in(&dir, 5, 31, 31, 8.04);
        let out = run_capture("record\nquit\n", &dir);
        assert!(out.contains("202"));
        assert!(out.contains(" 10  1023  1023    65.4"));
        assert!(out.contains("  5    31    31     8.0"));
    }
}
