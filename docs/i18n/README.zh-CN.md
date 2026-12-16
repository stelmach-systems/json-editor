![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · **简体中文** · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor 是一款在 Mac 本地处理 API 响应、配置文件和导出数据的编辑器。在树中直接修改值，就能在原文中查看结果。Rust 索引记录原文位置，因此修改单个值时，相邻数字的写法、键的顺序和重复的键都能保留。

**开发预览版 · 0.1.4**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[下载 Apple Silicon 版 · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.4/JSON-Editor-0.1.4-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

打开 DMG，将 JSON Editor 拖入“应用程序”。在 About 中检查更新。此版本未经 Apple 公证，macOS 可能会阻止启动。

[从源码运行](#start) · [操作示例](#orbit) · [工具](#tools) · [大文件](#size) · [快捷键](#keys) · [开发](#dev) · [FAQ](#faq)

> 本项目通过 GitHub 提供源码。请先备份重要文件。尚待在 M4 和 macOS 15 上测试。应用界面支持英语和波兰语，可选择浅色、深色或跟随系统。

![文本和树状视图中的同一字段](../../docs/assets/editor.svg)

<a id="start"></a>

## 从源码运行

请使用搭载 Apple Silicon 的 Mac 和 macOS 15 或更高版本，并安装以下工具。

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

按 ⌘O 打开文件，或将文件拖入窗口。如需快速查看，请安装 Xcode，按 Control‑C 停止开发服务器，然后在 `app/` 目录中执行以下命令。

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## 操作示例

1. 打开 [orbit.json](../../examples/orbit.json)，展开 `probes`。第二个对象是 Europa。
2. 按 ⌘P 搜索 `$.probes[1].online`。树会展开相应分支，原文将高亮显示 `false`。
3. 将值改为 `true`，检查 `9007199254740993` 和 `2.370` 是否保持原样。可以用 JSONPath、JSON Pointer、jq 或 JavaScript 格式复制路径。

![指向 online 的三种路径](../../docs/assets/paths.svg)

4. 按 ⌘Z 撤销，打开 [orbit-next.json](../../examples/orbit-next.json)，按 ⌘D 选择两个标签页。**Data** 显示一处差异，**Lines** 还会显示空格变化。用箭头逐项应用修改。

![两个示例仅有一处差异](../../docs/assets/compare.svg)

<a id="tools"></a>

## 工具

**编辑。** 移动或复制字段，更改类型，按字段对数组排序。先预览修复和替换结果，再决定是否应用。还可以格式化或压缩选中的内容。

**查找。** 筛选树、添加书签，试试 `$.probes[*].name`。支持部分 JSONPath 语法和本地 jq。还可以在表格中筛选数据，按显示顺序导出 CSV。

**验证。** 使用本地 JSON Schema、四个内置方案之一，或从 SchemaStore 下载所选的方案。本地引用可打开方案所在目录及子目录中的 JSON 文件。可根据示例生成 TypeScript 类型和 Swift Codable 模型。

**格式。** JSON、JSONC、JSON5 和 JSON Lines 使用各自的规则。YAML、TOML 和 XML 支持编辑原文和只读树预览。可查看字符串中的 JSON、Unix 时间和 Base64。

**历史。** 对比标签页、磁盘文件、Git HEAD 或最多 100 个本地版本。按 ⌘S 将恢复的版本写入磁盘。数据对比每页最多显示 200 处差异。

编辑器会在输入时保存草稿。如果草稿损坏，编辑器会尝试从上一次保存在本机的会话副本中恢复该标签页。保存前请查看恢复提示并核对恢复的内容。

<a id="size"></a>

## 大文件

不超过 20 MiB 时并排显示文本和树。超过 20 MiB，或超过 10 MiB 且有一行长于 1 MiB 时，优先使用树编辑。超过 1,000,000,000 字节时只能按 64 KiB 分页查看。下方计时仅包括解析和建立索引。

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

对于包含数百万行的树，请在筛选框旁选择展开深度。编辑器每隔 512 行记录一次位置，并在滚动时重建可见行。

<a id="local"></a>

## 隐私

无需账户，不收集遥测数据。草稿和历史记录可能包含完整原文。按需从 URL 导入或下载方案时会访问网络。手动检查更新时会与 GitHub 的 `main` 分支比较版本号和构建号，不会下载安装程序。

<a id="keys"></a>

## 快捷键

| 按键 | 操作 |
| --- | --- |
| <kbd>⌘K</kbd> | 命令面板 |
| <kbd>⌘P</kbd> | 搜索路径 |
| <kbd>⌘D</kbd> | 对比 |
| <kbd>⌘F / ⇧⌘H</kbd> | 查找和替换 |
| <kbd>⇧⌘F</kbd> | 格式化 |
| <kbd>⇧⌘I</kbd> | 查看值 |
| <kbd>⇧⌘O</kbd> | 整理 |
| <kbd>⇧⌘B</kbd> | 书签 |
| <kbd>⌘[ / ⌘]</kbd> | 后退和前进 |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | 文本和树 |

<a id="dev"></a>

## 开发

在 `app/` 中执行 `npm ci` 后，准备好 Xcode、Python 3 和 OpenSSL，在项目根目录运行测试。

[jsoncore](../../crates/jsoncore) · [Tauri 2](../../app/src-tauri) · [React / TypeScript / CodeMirror 6](../../app/src) · [Quick Look](../../app/quicklook)

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
(cd app && npm test && npm run build)
python3 scripts/check-docs.py
python3 -B scripts/test_release_macos.py
scripts/test-quicklook.sh
```

<a id="faq"></a>

## FAQ

**如何快速查看？** 将 `target/release/bundle/macos/JSON Editor.app` 复制到 `/Applications` 并启动一次。在访达中选中不超过 10 MiB 的 JSON 文件，按空格键。将文件拖到程序坞中的应用图标即可编辑。

## 项目与许可

[参与贡献](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
