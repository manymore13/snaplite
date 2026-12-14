# SnapLite

一款极简内存、跨平台、开源的独立桌面截图与标注工具，复刻微信截图的核心交互与视觉体验。

## 特性

- **极小内存占用**：纯 Rust 原生实现（`winit` + `softbuffer` + `tiny-skia` + `cosmic-text`），无 WebView、无重型 GPU 上下文。托盘空闲态零窗口常驻，退出截图即释放大内存缓冲区。
- **微信风格交互**：
  - 全局快捷键（默认 `Alt+A`）瞬时唤起
  - 智能窗口边界识别（悬停自动绿框贴合，单击选中，拖拽自由框选）
  - 实时像素放大镜 + RGB/HEX 取色（按 `C` 复制 HEX 色值）
  - 8 控制点选区缩放与实时尺寸角标
  - 6 大核心标注工具：矩形、椭圆、微信风格锥形箭头、自由画笔、可撤回马赛克、支持中文输入法（IME）的文字标注
  - 多步撤销 / 重做（`Ctrl+Z` / `Ctrl+Y`）
  - 独立置顶**贴图（Pin）**窗口（支持左键拖动、滚轮缩放、`Ctrl+C` 复制、`Ctrl+S` 保存、双击/Esc 关闭）
  - 一键复制到剪贴板（`Enter` / 双击选区 / `✓`）与保存 PNG/JPEG（`Ctrl+S` / `↓`）
- **跨平台支持**：Windows、macOS、Linux（X11）。

## 快捷键

| 快捷键 | 功能 |
| :--- | :--- |
| `Alt + A` | 全局唤起截图（可在 `config.toml` 修改） |
| `Esc` | 退出文字编辑 / 取消当前工具 / 退出截图 / 关闭贴图 |
| `Enter` / 双击选区 | 完成并复制到剪贴板 |
| `Ctrl + S` | 保存截图为 PNG / JPEG |
| `Ctrl + Z` | 撤销上一步标注 |
| `Ctrl + Y` / `Ctrl + Shift + Z` | 重做标注 |
| `C` | 在选区/放大镜阶段复制当前光标像素 HEX 色值 |
| `Shift`（拖拽时） | 锁定 1:1 正方形选区 |

## 命令行参数

- `snaplite`：后台托盘常驻模式
- `snaplite --capture`：启动后立即触发一次截图
- `snaplite --version`：打印版本信息

## 构建运行

需要 Rust 1.85+：

```bash
cargo build --release
```

Linux 下构建需要 X11/GTK 托盘相关开发包：

```bash
sudo apt-get install -y libx11-dev libxcb1-dev libxcb-randr0-dev libxcb-shm0-dev libgtk-3-dev libayatana-appindicator3-dev
```

## 开源协议

本项目采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双协议开源。
