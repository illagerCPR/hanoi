// SPDX-License-Identifier: GPL-3.0-or-later
//! 汉诺塔入口。
//!
//! 用法：
//! - `hanoi` / `hanoi --gui`  启动图形界面（默认）
//! - `hanoi --cli`            启动命令行模式
//! - `hanoi --tui`            启动终端界面

use std::process::ExitCode;

mod cli;
mod core;
mod gui;
mod session;
mod storage;
mod tui;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!("汉诺塔 {VERSION}");
    println!();
    println!("用法: hanoi [选项]");
    println!();
    println!("选项：");
    println!("  --gui      启动图形界面（默认）");
    println!("  --cli      启动命令行模式");
    println!("  --tui      启动终端界面");
    println!("  -h, --help     显示本帮助");
    println!("  -V, --version  显示版本号");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode = None;
    for arg in &args {
        match arg.as_str() {
            "--gui" => mode = Some("gui"),
            "--cli" => mode = Some("cli"),
            "--tui" | "--tui-v2" => mode = Some("tui"),
            "-h" | "--help" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("hanoi {VERSION}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("错误: 未知参数 '{other}'");
                eprintln!("使用 --help 查看用法");
                return ExitCode::from(2);
            }
        }
    }

    let result = match mode.unwrap_or("gui") {
        "cli" => cli::run().map_err(|e| e.to_string()),
        "tui" => tui::run().map_err(|e| e.to_string()),
        _ => gui::run().map_err(|e| e.to_string()),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("错误: {message}");
            ExitCode::FAILURE
        }
    }
}
