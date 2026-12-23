# md2cfl

[![CI](https://github.com/Mothanburg/md2cfl/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/md2cfl/actions/workflows/ci.yml)
[![Security](https://github.com/Mothanburg/md2cfl/actions/workflows/security.yml/badge.svg)](https://github.com/Mothanburg/md2cfl/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/md2cfl)](https://github.com/Mothanburg/md2cfl/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

[English](README.md) | **简体中文** | [繁體中文](README.zh-TW.md)

一个 **离线优先、零外部依赖** 的 Rust 命令行编译器：将单篇 UTF-8 Markdown 文档编译为自包含的 **Confluence Cloud Storage XHTML** 文档包（`page.storage.xhtml` + `attachments/` + `originals/` + `.md2cfl.json`），内置 **13 类图表与 LaTeX 数学公式渲染引擎** 以及中文字体（`Noto Sans SC`）与数学字体（`STIX Two Math`）。

面向开发者、CI/CD 流水线、隔离内网环境以及 **AI Coding Agent** 设计。`md2cfl` 不会登录 Confluence、不保存任何凭证，也不需要宿主机安装 Chrome、Node.js、Java、Graphviz、D2 或 LaTeX。

> **说明**：命令行帮助与诊断信息统一为英文，确保跨环境脚本与 AI Agent 解析的一致性；文档正文、图表与数学公式内的中文与 Unicode 排版完全离线支持。

---

## 为什么选择 `md2cfl`？

| 工具 | 技术栈 | 内置离线图表与公式引擎 | 是否需要外部工具/浏览器 | 直连 API 上传 | AI Agent 友好度 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`md2cfl`** | **Rust 单二进制** | **内置 13 类**（Mermaid、LaTeX、Graphviz、D2、PlantUML、WaveDrom、SVG、Svgbob、Markmap、Vega、Vega-Lite、GeoJSON、TopoJSON）+ 内嵌中文/数学字体 | **无需任何外部依赖**（可在 `PATH=""`、无网、无系统字体下运行） | 否（提供 REST API / MCP / Source Editor 上传指引） | **高**（`--json`、正式 JSON Schema、`SKILL.md`、标准退出码 `0/1/2`） |
| `kovetskiy/mark` | Go 二进制 | 依赖外部工具或宏 | 需要（图表渲染） | 支持 | 一般 |
| `hunyadi/md2conf` | Python / Docker | 依赖外部 CLI 或容器渲染 Mermaid/PlantUML/draw.io | 需要 | 支持 | 一般 |
| `confmark` | Rust | 核心 Markdown/GFM 双向转换 | — | 拉取/推送 | 一般 |
| `mozilla/markfluence` | CLI | 以 Markdown 为中心的 Confluence 工作流 | — | 支持 | 高 |

### 核心特性

- **Linux / macOS / Windows 真正开箱即用**：提供 Linux x86_64（GNU 13 引擎 glibc >= 2.31 与 `musl` 9 引擎纯静态版）、macOS（Apple Silicon M 系列与 Intel，13 引擎，macOS 11+）及 Windows x86_64（MSVC 静态 CRT，13 引擎，免装 VC++ 运行库）预编译单文件。
- **官方规范全量回归**：全量通过 **652 条 CommonMark 0.31.2** 与 **677 条 GFM 0.29-gfm** 官方用例结构验证（`./scripts/test-specs.sh`）。
- **默认安全纵深防御**：
  - 每个唯一图表/公式在独立子进程中渲染（清空环境变量、私有临时目录、隔离 stdout/stderr、120 秒超时强杀）。
  - SVG 静态安全检查与内嵌 QuickJS 沙箱（256 MiB 内存上限，无文件/网络/模块 API）。
  - 默认限制本地附件路径在输入目录内（`--allow-outside-root` 显式放开），远程图片下载默认拦截回环与私网/云元数据 IP 防 SSRF（`--allow-private-net` 显式放开）。
  - 基于 `.md2cfl.json` SHA-256 清单的事务化更新、符号链接防护与失败自动回滚。
- **原生适配 AI Coding Agent**：提供版本化 JSON Schema（`schemas/`）、`md2cfl check - --json` 标准输入校验以及开箱即用的 [`skills/md2cfl/SKILL.md`](skills/md2cfl/SKILL.md)。

---

## 快速开始

### 1. 下载预编译发行包（Linux / macOS / Windows）

从 [GitHub Releases](https://github.com/Mothanburg/md2cfl/releases) 下载 `SHA256SUMS` 与对应平台发行包：

| 平台 | 发行包 | 引擎数 | 运行时要求 |
| :--- | :--- | :---: | :--- |
| **Linux x86_64 (GNU)** | `md2cfl-<version>-linux-x86_64-gnu.tar.gz` | 13 | glibc >= 2.31 |
| **Linux x86_64 (musl)** | `md2cfl-<version>-linux-x86_64-musl.tar.gz` | 9 | 零动态库依赖（适合精简/distroless 容器） |
| **macOS Apple Silicon** | `md2cfl-<version>-macos-aarch64.tar.gz` | 13 | macOS 11+（M 系列芯片，仅依赖系统库） |
| **macOS Intel** | `md2cfl-<version>-macos-x86_64.tar.gz` | 13 | macOS 11+（仅依赖系统库） |
| **Windows x86_64** | `md2cfl-<version>-windows-x86_64-msvc.zip` | 13 | Windows 10/11（静态链接 CRT，无需 VC++ 运行库） |

**Linux / macOS**：

```sh
# Linux: sha256sum --ignore-missing -c SHA256SUMS
# macOS: shasum -a 256 --ignore-missing -c SHA256SUMS
tar -xzf md2cfl-*.tar.gz
cd md2cfl-*
# 仅 macOS（若通过浏览器下载触发隔离属性）：
# xattr -d com.apple.quarantine ./md2cfl
./md2cfl --version
./md2cfl engines
```

**Windows (PowerShell)**：

```powershell
# 对照 SHA256SUMS 校验哈希
Get-FileHash .\md2cfl-*-windows-x86_64-msvc.zip -Algorithm SHA256
Expand-Archive .\md2cfl-*-windows-x86_64-msvc.zip -DestinationPath .
cd .\md2cfl-*-windows-x86_64-msvc
.\md2cfl.exe --version
.\md2cfl.exe engines
```

### 2. 校验并转换文档

```sh
# 仅在临时目录完整转换与校验（出现任何警告即返回退出码 1，不写输出目录）
md2cfl check design.md

# 严格模式转换，启用 4 个并发渲染工作进程
md2cfl convert design.md --strict --jobs 4
```

转换成功后，默认在 `design.md` 同目录生成 `design.confluence/`：

```text
design.confluence/
├── page.storage.xhtml   # Confluence Cloud Storage Format XHTML 正文
├── attachments/         # 需按原文件名全部上传至目标 Confluence 页面
├── originals/           # 本地归档用 SVG 源图（请勿上传）
└── .md2cfl.json         # SHA-256 资产清单（保留在本地）
```

---

## 命令行与配置

```sh
md2cfl --version
md2cfl engines [--json]
md2cfl convert <INPUT> [OPTIONS]
md2cfl check   <INPUT> [OPTIONS]
```

`<INPUT>` 支持 UTF-8 Markdown 文件（兼容 UTF-8 BOM），也可传 `-` 从 `stdin` 读取。

| 选项 | 环境变量 | `md2cfl.toml` 键 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- | :--- |
| `-o, --output DIR` | — | `output` | `<stem>.confluence` | 仅 `convert` 可用；不得含 `..` 或符号链接 |
| `--strict` | `MD2CFL_STRICT` | `strict` | `false` | 仅 `convert` 可用；出现任何警告时阻止发布 |
| `--remote-images MODE` | `MD2CFL_REMOTE_IMAGES` | `remote_images` | `keep` | `keep` 保留远程图片网址；`download` 下载到本地（单张 25 MiB 上限，20 秒超时，最多 5 次重定向） |
| `--theme THEME` | `MD2CFL_THEME` | `theme` | `default` | Mermaid 主题：`default`、`neutral`、`forest`、`dark` |
| `--scale N` | `MD2CFL_SCALE` | `scale` | `4` | 正整数 PNG 光栅化倍率（逻辑显示尺寸不变） |
| `--jobs N` | `MD2CFL_JOBS` | `jobs` | `1` | 图表/公式子进程最大并发数 |
| `--allow-outside-root` | `MD2CFL_ALLOW_OUTSIDE_ROOT` | `allow_outside_root` | `false` | 允许引用输入文件目录之外的本地资产 |
| `--allow-private-net` | `MD2CFL_ALLOW_PRIVATE_NET` | `allow_private_net` | `false` | 允许 `--remote-images download` 访问私网或回环地址 |
| `--config FILE` | `MD2CFL_CONFIG` | — | 自动探测 | 指定配置文件（默认依次查找输入目录和当前目录的 `md2cfl.toml` / `.md2cfl.toml`） |
| `-q, --quiet` | — | `quiet` | `false` | 抑制非 JSON 模式下的 stderr 摘要输出 |
| `--json` | — | — | `false` | 仅向 stdout 输出单个 JSON 报告 |

优先级：**命令行参数 > 环境变量 > 配置文件（`md2cfl.toml`）> 默认值**。

### `md2cfl.toml` 示例

```toml
theme = "neutral"
scale = 2
jobs = 4
strict = true
remote_images = "keep"
allow_outside_root = false
allow_private_net = false
```

### 退出码

| 退出码 | 含义 |
| :---: | :--- |
| `0` | 转换成功，或 `check` / `engines` 通过 |
| `1` | 运行/发布失败、`--strict` 存在警告，或 `check` 未通过 |
| `2` | 命令行参数错误或配置文件格式无效 |

---

## 上传到 Confluence 指引

`md2cfl` 专注于离线编译与校验，不直接登录 Confluence。可根据你的环境选择以下任一方式上传：

### 方式一：Confluence Cloud REST API v2（推荐用于 CI 及现代 Cloud 编辑器）

现代 Confluence Cloud 默认不自带免费的 Source Editor，通过 REST API 上传附件并更新 Storage 正文最可靠：

```sh
export CONFLUENCE_BASE_URL="https://your-site.atlassian.net"
export CONFLUENCE_EMAIL="you@example.com"
export CONFLUENCE_API_TOKEN="your-api-token"
export PAGE_ID="123456789"
PKG="design.confluence"

# 1. 上传 attachments/ 下全部附件
for f in "$PKG"/attachments/*; do
  [ -f "$f" ] || continue
  curl -fsS -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
    -H "X-Atlassian-Token: nocheck" \
    -F "file=@$f" \
    "$CONFLUENCE_BASE_URL/wiki/rest/api/content/$PAGE_ID/child/attachment" > /dev/null
done

# 2. 获取当前页面版本号与标题
META=$(curl -fsS -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
  "$CONFLUENCE_BASE_URL/wiki/api/v2/pages/$PAGE_ID")
TITLE=$(printf '%s' "$META" | jq -r '.title')
NEXT_VER=$(( $(printf '%s' "$META" | jq -r '.version.number') + 1 ))

# 3. 以 Storage Format 更新页面正文
jq -n \
  --arg id "$PAGE_ID" \
  --arg title "$TITLE" \
  --argjson ver "$NEXT_VER" \
  --rawfile body "$PKG/page.storage.xhtml" \
  '{
    id: $id,
    status: "current",
    title: $title,
    body: { representation: "storage", value: $body },
    version: { number: $ver, message: "Updated via md2cfl" }
  }' | curl -fsS -X PUT -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
    -H "Content-Type: application/json" \
    --data-binary @- \
    "$CONFLUENCE_BASE_URL/wiki/api/v2/pages/$PAGE_ID" > /dev/null
```

### 方式二：与 AI Coding Agent + Atlassian MCP 联动

在 Claude Code、Codex 或 Cursor 中搭配官方 **Atlassian MCP Server** 使用：

1. 安装仓库内置的 Agent Skill（[`skills/md2cfl/SKILL.md`](skills/md2cfl/SKILL.md)）：
   ```sh
   # 使用 Vercel Skills CLI（支持 Claude Code、Codex、Cursor 等）
   npx skills add Mothanburg/md2cfl

   # 或使用 GitHub CLI（gh >= 2.90）
   gh skill install Mothanburg/md2cfl md2cfl
   ```
   *（也可手动将 `skills/md2cfl/` 复制到 `.claude/skills/md2cfl/` 或 `.agents/skills/md2cfl/`。）*
2. 直接对 Agent 发出指令：
   > *“先用 `md2cfl check docs/rfc.md --json` 检查文档并自动修复报错的图表或断链，再用 `md2cfl convert docs/rfc.md --strict --jobs 4 --json` 编译，最后通过 Atlassian MCP 把附件和 `page.storage.xhtml` 更新到 Confluence 页面 `123456789`。”*
3. Agent 会自动完成“校验 → 按行号与英文诊断码自修复 → 严格模式编译 → 读取 JSON 报告中的附件清单并发布”的确定性闭环。

### 方式三：Source Editor 手工粘贴（Confluence Data Center 或安装了 Source Editor 插件的 Cloud）

1. 将 `attachments/` 下的全部文件按原名上传到目标页面。
2. 打开页面的 **Source Editor**，粘贴 `page.storage.xhtml` 内容，预览并保存。
3. `originals/` 与 `.md2cfl.json` 保留在本地即可，无需上传。

---

## Markdown 与渲染范围

支持 CommonMark、GFM 表格、删除线、任务列表、GitHub Alerts（`NOTE`、`TIP`、`IMPORTANT`、`WARNING`、`CAUTION`）、脚注、引用式链接、嵌套列表、YAML Frontmatter 自动剥离、`<details>/<summary>`（映射为 `expand` 宏）、标题/显式锚点及白名单清洗后的 HTML。

公式支持 `$...$`、`$$...$$`、`\(…\)`、`\[…\]` 与常用 AMS 环境（`align`、`equation`、`matrix`、`cases` 等）。

| 围栏标记 | 实现引擎与范围 | 发行版本 |
| :--- | :--- | :---: |
| `mermaid`, `mmd` | `merman`（流程图、时序图、类图、甘特图等） | 全平台版本 |
| `math`, `tex`, `latex` | `mathra` 严格解析，内嵌 STIX Two Math + Noto Sans SC | 全平台版本 |
| `graphviz`, `dot` | `graphviz-pure` DOT 布局 | 全平台版本 |
| `d2` | `d2-rs` Dagre 布局（禁用导入与外部图标） | 全平台版本 |
| `wavedrom` | 信号时序图（支持 JSON、JSON5、YAML） | 全平台版本 |
| `svg` | 独立 SVG（禁用脚本、动画与外部资源） | 全平台版本 |
| `aafigure`, `svgbob` | `svgbob` 绘制 ASCII 图 | 全平台版本 |
| `markmap` | 从标题与列表提取思维导图并使用 Graphviz 布局 | 全平台版本 |
| `plantuml`, `puml` | `puml` 类图、时序图、状态图等（禁用预处理导入） | 全平台版本 |
| `vega` | 沙箱 QuickJS 内嵌 Vega 6.2.0 | 完整版（Linux GNU / macOS / Windows） |
| `vega-lite`, `vegalite` | 沙箱 QuickJS 内嵌 Vega-Lite 6.4.1 | 完整版（Linux GNU / macOS / Windows） |
| `geojson`, `topojson` | 基于内嵌 Vega 的 Mercator 投影（含单点回退） | 完整版（Linux GNU / macOS / Windows） |

---

## JSON Schema 与诊断代码

正式 JSON Schema（Draft 2020-12）位于 [`schemas/`](schemas/)：
- [`schemas/report.v1.schema.json`](schemas/report.v1.schema.json) — `convert --json` / `check --json`
- [`schemas/manifest.v1.schema.json`](schemas/manifest.v1.schema.json) — `.md2cfl.json` 清单
- [`schemas/engines.v1.schema.json`](schemas/engines.v1.schema.json) — `engines --json`

自动化脚本请按稳定的英文 `code` 字段分支处理：
- **文档**：`INPUT_INVALID`、`INVALID_XML_CHARACTER`、`ANCHOR_DUPLICATE`、`ANCHOR_NOT_FOUND`、`UNSAFE_LINK_BLOCKED`
- **附件**：`ASSET_NOT_FOUND`、`ASSET_OUTSIDE_ROOT`、`ASSET_DOWNLOAD_FAILED`、`ASSET_TOO_LARGE`
- **渲染**：`RENDERER_UNAVAILABLE`、`RENDER_FAILED`、`RENDER_TIMEOUT`、`EXTERNAL_RESOURCE_BLOCKED`、`INVALID_SVG`
- **发布**：`OUTPUT_CONFLICT`、`MANIFEST_INVALID`、`PUBLISH_FAILED`

---

## 从源码构建

需要 Rust（由 `rust-toolchain.toml` 固定）及对应平台的 C 编译器（Linux：`gcc` 与可选 `musl-gcc`；macOS：Xcode Command Line Tools；Windows：Visual Studio 2022 C++ 生成工具）：

```sh
cargo build --release --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

在 Linux 上还可构建并测试纯静态 `musl` 版本（9 类引擎）：

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --no-default-features --target x86_64-unknown-linux-musl
cargo test --locked --no-default-features --target x86_64-unknown-linux-musl
```

更多构建、架构与官方语料验证细节请查阅 [docs/build-and-release.md](docs/build-and-release.md)、[docs/architecture.md](docs/architecture.md) 与 [docs/markdown-validation.md](docs/markdown-validation.md)；安全漏洞披露政策请参阅 [SECURITY.md](SECURITY.md)。

示例文档：
- [examples/example.md](examples/example.md) — 基础 Markdown、表格、列表、Mermaid、数学公式与图片
- [examples/diagrams.md](examples/diagrams.md) — 全部 13 类内置图表与公式渲染器展示
- [examples/complex.md](examples/complex.md) — 中文技术手册压力测试（45 个锚点、46 处跳转、全 13 类渲染器）

---

## 开源协议

本项目采用 **MIT OR Apache-2.0** 双重许可（详见 [LICENSE-MIT](LICENSE-MIT) 与 [LICENSE-APACHE](LICENSE-APACHE)）。内嵌字体（`SIL OFL 1.1`）、Vega/Vega-Lite（`BSD-3-Clause`）及第三方 Rust 依赖（含 `EPL-2.0` 与 `MPL-2.0` 组件）声明详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。再分发时请保留协议与第三方声明文件。
