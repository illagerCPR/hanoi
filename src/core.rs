// SPDX-License-Identifier: GPL-3.0-or-later
//! 汉诺塔核心逻辑：塔状态、移动合法性、最优解生成、任意盘面求解。
//!
//! 状态表示：三根柱子（0/1/2），每柱为 `Vec<u32>`，向量末尾为栈顶。
//! 盘子编号 1..n（1 最小，n 最大）。

pub const SOURCE: usize = 0;
pub const TARGET: usize = 2;

pub const MIN_LEVEL: u32 = 5;
pub const MAX_VISIBLE_LEVEL: u32 = 10;
pub const HIDDEN_LEVELS: u32 = 20;

/// 三根柱子的盘面。
pub type Pegs = [Vec<u32>; 3];

/// 理论最优步数 `2^n - 1`。
pub fn optimal_steps(n: u32) -> u64 {
    if n < 1 { 0 } else { (1u64 << n) - 1 }
}

/// 初始状态：全部盘子位于柱子 0，从上到下为 1..n（栈顶为 1）。
pub fn initial_state(n: u32) -> Pegs {
    [(1..=n).rev().collect::<Vec<u32>>(), Vec::new(), Vec::new()]
}

/// 当前允许选择的最高层数（通关 10 层前只有 5~10）。
pub fn level_limit(passed_10: bool) -> u32 {
    if passed_10 {
        HIDDEN_LEVELS
    } else {
        MAX_VISIBLE_LEVEL
    }
}

/// 检查一次移动是否合法。
pub fn is_legal(state: &Pegs, src: usize, dst: usize) -> bool {
    if src > 2 || dst > 2 || src == dst {
        return false;
    }
    let Some(&top_src) = state[src].last() else {
        return false;
    };
    match state[dst].last() {
        Some(&top_dst) => top_dst >= top_src,
        None => true,
    }
}

/// 执行移动（原地修改）。调用前需保证合法。
pub fn apply_move(state: &mut Pegs, src: usize, dst: usize) {
    let disk = state[src].pop().expect("源柱不应为空");
    state[dst].push(disk);
}

/// 生成从柱子 0 到柱子 2 的最优移动序列，共 `2^n - 1` 步。
pub fn generate_optimal_moves(n: u32) -> Vec<(usize, usize)> {
    let mut moves = Vec::with_capacity(optimal_steps(n) as usize);
    fn hanoi(k: u32, src: usize, dst: usize, aux: usize, out: &mut Vec<(usize, usize)>) {
        if k == 0 {
            return;
        }
        hanoi(k - 1, src, aux, dst, out);
        out.push((src, dst));
        hanoi(k - 1, aux, dst, src, out);
    }
    hanoi(n, SOURCE, TARGET, 1, &mut moves);
    moves
}

/// 所有盘子是否已到达目标柱。
pub fn is_solved(state: &Pegs, n: u32) -> bool {
    state[TARGET].len() == n as usize
}

/// 返回盘子所在柱子，找不到返回 `None`。
pub fn find_disk(state: &Pegs, disk: u32) -> Option<usize> {
    (0..3).find(|&peg| state[peg].contains(&disk))
}

/// 从当前（任意合法）状态出发，生成移动到目标柱的可行序列。
///
/// 玩家走过弯路后仍可用：将更大的盘先归位。不保证全局步数最优，
/// 但保证每一步合法且最终完成。
pub fn plan_from_state(state: &Pegs, n: u32, target: usize) -> Vec<(usize, usize)> {
    struct Solver {
        work: Pegs,
        plan: Vec<(usize, usize)>,
    }

    impl Solver {
        fn move_disk(&mut self, src: usize, dst: usize) {
            self.plan.push((src, dst));
            apply_move(&mut self.work, src, dst);
        }

        fn solve(&mut self, k: u32, tgt: usize) {
            if k == 0 {
                return;
            }
            let src = find_disk(&self.work, k).expect("盘面应包含所有盘子");
            if src == tgt {
                self.solve(k - 1, tgt);
                return;
            }
            let aux = 3 - src - tgt;
            self.solve(k - 1, aux);
            self.move_disk(src, tgt);
            self.solve(k - 1, tgt);
        }
    }

    let mut solver = Solver {
        work: state.clone(),
        plan: Vec::new(),
    };
    solver.solve(n, target);
    solver.plan
}

/// 将状态渲染为 ASCII 棋盘文本（与 v1 逐字一致）。
pub fn format_state(state: &Pegs, moves_done: u64, best: u64) -> String {
    let height = state.iter().map(|p| p.len()).max().unwrap_or(0);
    let max_w = state
        .iter()
        .flat_map(|p| p.iter())
        .map(|d| d.to_string().len())
        .max()
        .unwrap_or(1);
    let cell = max_w + 4;

    let mut lines = Vec::new();
    let mut header = String::new();
    for i in 0..3 {
        header.push_str(&right_pad(i.to_string(), cell));
    }
    lines.push(header);
    lines.push("=".repeat(cell * 3));
    for row in (0..height).rev() {
        let mut line = String::new();
        for peg in state.iter() {
            if row < peg.len() {
                line.push('|');
                line.push_str(&center(&peg[row].to_string(), cell - 2));
                line.push('|');
            } else {
                line.push('|');
                line.push_str(&" ".repeat(cell - 2));
                line.push('|');
            }
        }
        lines.push(line);
    }
    lines.push("-".repeat(cell * 3));
    lines.push(format!("步数: {moves_done} / 最优: {best}"));
    lines.join("\n")
}

/// 右对齐到 `width`（Python `f"{s:>{width}}"` / `s.ljust` 的右侧留白）。
fn right_pad(s: String, width: usize) -> String {
    let mut out = " ".repeat(width.saturating_sub(s.chars().count()));
    out.push_str(&s);
    out
}

/// 与 Python `str.center` 完全一致的居中（含奇数余量偏向右侧的规则）。
fn center(s: &str, width: usize) -> String {
    let len = s.chars().count();
    if len >= width {
        return s.to_string();
    }
    let marg = width - len;
    let left = marg / 2 + (marg & width & 1);
    let right = marg - left;
    let mut out = String::with_capacity(width);
    out.push_str(&" ".repeat(left));
    out.push_str(s);
    out.push_str(&" ".repeat(right));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_formula() {
        assert_eq!(optimal_steps(0), 0);
        assert_eq!(optimal_steps(1), 1);
        assert_eq!(optimal_steps(5), 31);
        assert_eq!(optimal_steps(10), 1023);
        assert_eq!(optimal_steps(20), 1_048_575);
    }

    #[test]
    fn optimal_moves_valid_and_solve() {
        for n in 1..=10u32 {
            let moves = generate_optimal_moves(n);
            assert_eq!(moves.len() as u64, optimal_steps(n));
            let mut state = initial_state(n);
            for (src, dst) in moves {
                assert!(is_legal(&state, src, dst), "n={n} 非法移动 {src}->{dst}");
                apply_move(&mut state, src, dst);
            }
            assert!(is_solved(&state, n));
        }
    }

    #[test]
    fn legal_rules() {
        let mut state = initial_state(3);
        assert!(!is_legal(&state, 3, 4), "越界柱子");
        assert!(!is_legal(&state, 1, 1), "同柱");
        assert!(!is_legal(&state, 1, 2), "空源柱");
        apply_move(&mut state, 0, 2);
        assert!(!is_legal(&state, 0, 2), "大盘不能压小盘");
        assert!(is_legal(&state, 0, 1));
    }

    #[test]
    fn plan_from_initial() {
        let state = initial_state(5);
        let plan = plan_from_state(&state, 5, TARGET);
        assert_eq!(plan.len() as u64, optimal_steps(5));
        let mut work = state;
        for (src, dst) in plan {
            assert!(is_legal(&work, src, dst));
            apply_move(&mut work, src, dst);
        }
        assert!(is_solved(&work, 5));
    }

    #[test]
    fn plan_from_random_walk() {
        let mut state = initial_state(6);
        // 先乱走几步（合法即可）
        for (src, dst) in [(0usize, 1usize), (0, 2), (1, 2), (0, 1), (2, 1)] {
            if is_legal(&state, src, dst) {
                apply_move(&mut state, src, dst);
            }
        }
        let plan = plan_from_state(&state, 6, TARGET);
        let mut work = state.clone();
        for (src, dst) in plan {
            assert!(is_legal(&work, src, dst));
            apply_move(&mut work, src, dst);
        }
        assert!(is_solved(&work, 6));
    }

    #[test]
    fn board_matches_python_layout() {
        let state = initial_state(5);
        let text = format_state(&state, 0, 31);
        assert_eq!(
            text,
            "    0    1    2\n\
             ===============\n\
             | 1 ||   ||   |\n\
             | 2 ||   ||   |\n\
             | 3 ||   ||   |\n\
             | 4 ||   ||   |\n\
             | 5 ||   ||   |\n\
             ---------------\n\
             步数: 0 / 最优: 31"
        );
    }

    #[test]
    fn board_two_digit_levels() {
        let state = initial_state(10);
        let text = format_state(&state, 0, 1023);
        // 两位数时单元格宽度为 6，验证不会串位
        let first = text.lines().next().unwrap();
        assert_eq!(first.chars().count(), 18);
        assert!(text.contains("| 10 ||    ||    |"));
    }

    #[test]
    fn center_matches_python_semantics() {
        assert_eq!(center("1", 3), " 1 ");
        assert_eq!(center("1", 4), " 1  ");
        assert_eq!(center("abc", 4), "abc ");
        assert_eq!(center("10", 4), " 10 ");
    }
}
