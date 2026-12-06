// SPDX-License-Identifier: GPL-3.0-or-later
//! 数据持久化：挑战记录与通关进度，均存储为 `data/` 下的 JSON 文件。
//!
//! 文件格式与 1.x（Python 版）完全兼容，老玩家的进度与记录可直接沿用：
//! - `progress.json`: `{"max_cleared": 10}`
//! - `records.json`: `[{"timestamp": "...", "level": 5, "moves": 31, "best": 31, "duration_sec": 8.0}]`

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    #[serde(default)]
    pub max_cleared: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub timestamp: String,
    pub level: u32,
    pub moves: u32,
    pub best: u64,
    pub duration_sec: f64,
}

/// 一次通关的判定结果（对应 Python 版 `register_clear` 的返回字典）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearResult {
    pub level_new_record: bool,
    pub passed_10: bool,
    pub passed_20: bool,
}

/// 数据目录：`HANOI_DATA_DIR` 覆盖，否则为可执行文件同目录下的 `data/`。
///
/// 与 1.x 一致：打包后数据放在 exe 旁边，避免临时解压目录丢失进度。
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HANOI_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("data")
}

fn ensure_dir(dir: &Path) {
    let _ = fs::create_dir_all(dir);
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) {
    if let Some(parent) = path.parent() {
        ensure_dir(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = fs::write(path, text);
    }
}

pub fn load_progress_in(dir: &Path) -> Progress {
    ensure_dir(dir);
    read_json::<Progress>(&dir.join("progress.json")).unwrap_or_default()
}

pub fn save_progress_in(dir: &Path, progress: &Progress) {
    write_json(&dir.join("progress.json"), progress);
}

pub fn max_cleared_in(dir: &Path) -> u32 {
    load_progress_in(dir).max_cleared
}

pub fn passed_in(dir: &Path, level: u32) -> bool {
    max_cleared_in(dir) >= level
}

pub fn register_clear_in(dir: &Path, level: u32) -> ClearResult {
    let mut progress = load_progress_in(dir);
    let old = progress.max_cleared;
    if level > old {
        progress.max_cleared = level;
        save_progress_in(dir, &progress);
    }
    let best = level.max(old);
    ClearResult {
        level_new_record: level > old,
        passed_10: best >= 10,
        passed_20: best >= 20,
    }
}

pub fn load_records_in(dir: &Path) -> Vec<Record> {
    ensure_dir(dir);
    read_json::<Vec<Record>>(&dir.join("records.json")).unwrap_or_default()
}

pub fn add_record_in(dir: &Path, level: u32, moves: u32, best: u64, duration_sec: f64) -> Record {
    let record = Record {
        timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        level,
        moves,
        best,
        duration_sec: (duration_sec * 10.0).round() / 10.0,
    };
    let mut records = load_records_in(dir);
    records.push(record.clone());
    write_json(&dir.join("records.json"), &records);
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SEQ: AtomicU32 = AtomicU32::new(0);

    fn temp_dir() -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hanoi-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn empty_defaults() {
        let dir = temp_dir();
        assert_eq!(load_progress_in(&dir).max_cleared, 0);
        assert!(load_records_in(&dir).is_empty());
        assert!(!passed_in(&dir, 5));
    }

    #[test]
    fn records_roundtrip() {
        let dir = temp_dir();
        let r1 = add_record_in(&dir, 5, 31, 31, 8.04);
        let r2 = add_record_in(&dir, 6, 63, 63, 12.36);
        assert_eq!(r1.duration_sec, 8.0);
        assert_eq!(r2.duration_sec, 12.4);
        let records = load_records_in(&dir);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].level, 5);
        assert_eq!(records[1].moves, 63);
        assert_eq!(
            records[0].timestamp.len(),
            19,
            "时间戳格式 YYYY-MM-DD HH:MM:SS"
        );
    }

    #[test]
    fn register_clear_keeps_highest() {
        let dir = temp_dir();
        let r = register_clear_in(&dir, 8);
        assert!(r.level_new_record);
        assert!(!r.passed_10);
        assert!(!r.passed_20);

        let r = register_clear_in(&dir, 10);
        assert!(r.passed_10);
        assert!(!r.passed_20);

        let r = register_clear_in(&dir, 6);
        assert!(!r.level_new_record);
        assert_eq!(max_cleared_in(&dir), 10);
        assert!(r.passed_10);

        let r = register_clear_in(&dir, 20);
        assert!(r.passed_20);
        assert_eq!(max_cleared_in(&dir), 20);
    }

    #[test]
    fn corrupt_json_falls_back_to_default() {
        let dir = temp_dir();
        fs::write(dir.join("progress.json"), "{ not json").unwrap();
        fs::write(dir.join("records.json"), "oops").unwrap();
        assert_eq!(max_cleared_in(&dir), 0);
        assert!(load_records_in(&dir).is_empty());
    }

    #[test]
    fn reads_v1_python_format() {
        let dir = temp_dir();
        fs::write(dir.join("progress.json"), "{\n  \"max_cleared\": 10\n}").unwrap();
        fs::write(
            dir.join("records.json"),
            "[\n  {\n    \"timestamp\": \"2026-09-05 13:51:00\",\n    \"level\": 5,\n    \"moves\": 31,\n    \"best\": 31,\n    \"duration_sec\": 8.0\n  }\n]",
        )
        .unwrap();
        assert_eq!(max_cleared_in(&dir), 10);
        let records = load_records_in(&dir);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].duration_sec, 8.0);
    }

    #[test]
    fn unknown_fields_are_tolerated() {
        let dir = temp_dir();
        fs::write(
            dir.join("progress.json"),
            "{\"max_cleared\": 5, \"extra\": true}",
        )
        .unwrap();
        assert_eq!(max_cleared_in(&dir), 5);
    }
}
