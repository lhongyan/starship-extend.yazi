# starship-extend.yazi

一个**纯 Lua、零外部依赖**的 yazi 插件：在顶栏或状态栏用 starship 风格的多段链式色块，实时显示**当前光标文件的默认打开程序**（例如 `表格 ▸ WPS Office`、`编辑 ▸ nvim`、`解压 ▸ ouch`）。

无需 Rust、无需预编译二进制，跨平台可用，支持 `ya pkg` 一键安装。

## 特性

- **与 yazi 核心规则完全一致**：直接读取运行时 `rt.open.rules` 和 `rt.opener`，显示的默认程序与按 `o` / `Enter` 时一致。
- **穿透 `xdg-open` 显示真实应用**：当 yazi 使用 `xdg-open` 打开文件时，自动读取系统 MIME 关联文件（`mimeapps.list` 与 `mime/globs2`、`mime/globs`，纯 Lua 文本解析、零外部子进程），显示真实的桌面应用名（如 WPS Office、Pix 相册、Celluloid）。
  - 自动兼容 yazi 非标准 MIME（如缺少 `vnd.` 前缀的 OOXML MIME）和 WPS 私有 MIME（`application/wps-office.xlsx` 等）。
- **starship 风格多段链式配色**：默认 `chain` 样式为橙色类别段 + 蓝青色程序段 + 平滑过渡箭头 + 圆角首尾，也支持 `powerline`、`right`、`rounded`。
- **微秒级缓存渲染**：组件内按「文件路径 + MIME」做缓存，只缓存纯 Lua 数据并在每次绘制时新建原生 `ui.Span` / `ui.Line`，不 fork 任何进程、不进任务管理器，退出时不会弹“未完成任务”确认框。

## 安装

### 使用 ya 包管理器（推荐）

```bash
ya pkg add lhongyan/starship-extend
```

### 手动安装

```bash
git clone https://github.com/lhongyan/starship-extend.yazi ~/.config/yazi/plugins/starship-extend.yazi
```

## 配置

在 `~/.config/yazi/init.lua` 中加入：

```lua
require("starship-extend"):setup({
	position = "header_right",
})
```

### `setup` 参数

| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `position` | `"header_right"` | 位置：`header_right`、`header_left`、`status_right`、`status_left` |
| `style` | `"chain"` | 样式：`chain`（多段链式）、`powerline`（左尖角，适合右侧）、`right`（右尖角，适合左侧）、`rounded`（圆角） |
| `max_length` | `16` | 非 `chain` 样式下标签的最大字符数（超出截断加省略号） |
| `strip_prefix` | `"使用 "` | 非 `chain` 样式下标签去掉的前缀（设 `""` 关闭） |
| `prefix` / `suffix` | `""` | 加在整个色块前后的文本 |
| `icon` | `""` | 覆盖默认图标（留空自动按程序/文件类型选择） |
| `fg` / `bg` | 自动配色 | 非 `chain` 样式的文字色/背景色；`chain` 样式下 `bg` 可覆盖第一段背景色（默认 `#fe8019`） |
| `order` | `2000` | 组件在 `Header` / `Status` 中的排列顺序 |

### 可选键位：查看默认打开命令

绑定一个键执行 `plugin starship-extend`，可弹窗查看 yazi 默认打开的完整命令模板（例如 `xdg-open %s1`、`nvim %s`）：

```toml
# ~/.config/yazi/keymap.toml
[[mgr.prepend_keymap]]
on   = "<A-o>"
run  = "plugin starship-extend"
desc = "查看默认打开方式的完整命令"
```

## 可选：独立命令行工具（`cli/`）

插件本身**完全不依赖**这个命令行工具。如果你还想在终端里直接敲命令查看某个文件的默认打开方式（或输出彩色分段接入 shell 提示符），可以编译 `cli/` 下的可选 Rust 工具：

```bash
cd cli
cargo build --release
ln -sf "$(pwd)/target/release/opener" ~/.local/bin/opener
```

用法：

```bash
opener <文件路径>            # 彩色分段（加 --plain 纯文字，加 --json 输出 JSON）
opener render --label "Neovim 编辑" --run "nvim %s" --strip "使用 "
opener render --label "默认浏览器" --run "xdg-open %s" --style rounded
```

## License

MIT
