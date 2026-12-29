# starship-extend.yazi

在 yazi 顶栏或状态栏中，用 starship 风格的多段链式色块实时显示**当前光标文件的默认打开程序**（例如 `表格 ▸ WPS Office`、`编辑 ▸ nvim`、`解压 ▸ ouch`），同时附带一个可独立使用的命令行工具 `opener`。

## 特性

- **与 yazi 核心规则完全一致**：直接读取运行时 `rt.open.rules` 和 `rt.opener`，显示的默认程序与按 `o` / `Enter` 时一致。
- **穿透 `xdg-open` 显示真实应用**：当 yazi 使用 `xdg-open` 打开文件时，自动查询系统 MIME 关联（读取 `mimeapps.list` 与 `mime/globs2`、`mime/globs` 文件，不起 `xdg-mime` 外部子进程），显示真实的桌面应用名（如 WPS Office、Pix 相册、Celluloid）。
  - 自动兼容 yazi 非标准 MIME（如缺少 `vnd.` 前缀的 OOXML MIME）和 WPS 私有 MIME（`application/wps-office.xlsx` 等）。
- **starship 风格样式**：默认 `chain` 多段链式（圆角起头 + 类别段 + 平滑过渡箭头 + 程序段 + 圆角收尾），也可选 `powerline`、`right`、`rounded`。
- **零任务残留、不卡界面**：后台渲染通过 `ya.async` 在插件作用域内执行并缓存结果，不进入 yazi 任务调度器，退出时不会弹出“未完成任务”确认框；单次渲染约 1~2ms。

## 安装

### 使用 ya 包管理器（推荐）

```bash
ya pkg add lhongyan/starship-extend
```

> 仓库自带 Linux x86_64 预编译二进制 `assets/opener`。插件首次运行时如果本机没有 `~/.local/bin/opener`，会自动把 `assets/opener` 释放到 `~/.local/share/starship-extend.yazi/opener` 并加上可执行权限（绕过 `ya pkg` 安装文件无执行权限的限制）。
> 非 Linux x86_64 平台请从源码编译并通过 `bin` 参数指定二进制路径。

### 手动安装

```bash
git clone https://github.com/lhongyan/starship-extend.yazi ~/.config/yazi/plugins/starship-extend.yazi
cd ~/.config/yazi/plugins/starship-extend.yazi
cargo build --release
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
| `style` | `"chain"` | 样式：`chain`（多段链式）、`powerline`（左尖角）、`right`（右尖角）、`rounded`（圆角） |
| `max_length` | `16` | 非 `chain` 样式下标签的最大字符数 |
| `strip_prefix` | `"使用 "` | 非 `chain` 样式下标签去掉的前缀（设 `false` 或 `""` 关闭） |
| `prefix` / `suffix` | `""` | 加在标签文字前后的内容（在 `chain` 样式下拼接第一、二段标签文本） |
| `icon` | `""` | 覆盖自动推断的图标（留空自动按程序类型选择） |
| `fg` / `bg` | 主题自动配色 | 覆盖非 `chain` 样式的前景/背景色；`chain` 下 `bg` 可覆盖第一段背景色 |
| `order` | `2000` | 组件在 `Header` / `Status` 中的顺序 |
| `bin` | 自动探测 | `opener` 二进制路径；默认优先用 `~/.local/bin/opener`，否则释放 `assets/opener` |

### 可选键位：查看默认打开命令

绑定一个键执行 `plugin starship-extend`，可弹窗查看 yazi 默认打开的完整命令模板（例如 `xdg-open %s1`、`nvim %s`）：

```toml
# ~/.config/yazi/keymap.toml
[[mgr.prepend_keymap]]
on   = "<A-o>"
run  = "plugin starship-extend"
desc = "查看默认打开方式的完整命令"
```

## 独立 CLI 工具 `opener`

构建后二进制位于 `target/release/opener`（也可链接到 `~/.local/bin/opener` 供终端直接使用）：

```bash
# 查询某个文件的默认打开方式并输出彩色分段
opener ~/Downloads/test.xlsx

# 纯文字 / JSON 输出
opener ~/Downloads/test.xlsx --plain
opener ~/Downloads/test.xlsx --json

# 指定标签和命令渲染彩色分段
opener render --label "Neovim 编辑" --run "nvim %s" --strip "使用 "
opener render --label "默认浏览器" --run "xdg-open %s" --style rounded
```

`opener resolve` 模式下会读取你的 `yazi.toml`（`[open]`、`[opener]` 规则）叠加 yazi 内置默认规则来解析默认程序；若规则为 `xdg-open` 则继续查询系统默认应用。

## 从源码构建与发布

```bash
cargo test
cargo build --release
cp target/release/opener assets/opener   # 更新插件自带预编译二进制（供 ya pkg 安装）
```

## License

MIT
