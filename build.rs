// SPDX-License-Identifier: GPL-3.0-or-later
//! 构建脚本：为 Windows 可执行文件嵌入图标与版本信息。

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set("ProductName", "Hanoi");
    res.set("FileDescription", "汉诺塔游戏");
    res.set("LegalCopyright", "GPL-3.0-or-later");
    if let Err(err) = res.compile() {
        eprintln!("警告: 无法嵌入 Windows 资源: {err}");
    }
}
