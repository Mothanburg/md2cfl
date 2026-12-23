# md2cfl

[![CI](https://github.com/Mothanburg/md2cfl/actions/workflows/ci.yml/badge.svg)](https://github.com/Mothanburg/md2cfl/actions/workflows/ci.yml)
[![Security](https://github.com/Mothanburg/md2cfl/actions/workflows/security.yml/badge.svg)](https://github.com/Mothanburg/md2cfl/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/Mothanburg/md2cfl)](https://github.com/Mothanburg/md2cfl/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

[English](README.md) | [简体中文](README.zh-CN.md) | **繁體中文**

一款 **離線優先、零外部相依** 的 Rust 命令列編譯器：可將單篇 UTF-8 Markdown 文件編譯為自包含的 **Confluence Cloud Storage XHTML** 文件封裝包（`page.storage.xhtml` + `attachments/` + `originals/` + `.md2cfl.json`），內建 **13 類圖表與 LaTeX 數學公式繪製引擎** 以及內嵌字型（`Noto Sans SC` 與 `STIX Two Math`）。

專為開發者、CI/CD 管線、隔離內網環境及 **AI Coding Agent** 設計。`md2cfl` 不會登入 Confluence、不儲存任何憑證，亦無須在主機安裝 Chrome、Node.js、Java、Graphviz、D2 或 LaTeX。

> **說明**：命令列說明與診斷訊息統一採用英文，以確保跨環境腳本與 AI Agent 解析的一致性；文件內文、圖表與數學公式中的繁簡中文及 Unicode 排版皆完整支援離線繪製。

---

## 為什麼選擇 `md2cfl`？

| 工具 | 技術堆疊 | 內建離線圖表與公式引擎 | 是否需要外部工具／瀏覽器 | 直接 API 上傳 | AI Agent 友善度 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`md2cfl`** | **Rust 單一二進位檔** | **內建 13 類**（Mermaid、LaTeX、Graphviz、D2、PlantUML、WaveDrom、SVG、Svgbob、Markmap、Vega、Vega-Lite、GeoJSON、TopoJSON）+ 內嵌中文／數學字型 | **零外部相依**（可在 `PATH=""`、無網路、無系統字型下執行） | 否（提供 REST API / MCP / Source Editor 上傳指引） | **高**（`--json`、正式 JSON Schema、`SKILL.md`、標準結束代碼 `0/1/2`） |
| `kovetskiy/mark` | Go 二進位檔 | 依賴外部工具或巨集 | 需要（繪製圖表） | 支援 | 普通 |
| `hunyadi/md2conf` | Python / Docker | 依賴外部 CLI 或容器繪製 Mermaid/PlantUML/draw.io | 需要 | 支援 | 普通 |
| `confmark` | Rust | 核心 Markdown/GFM 雙向轉換 | — | 拉取／推送 | 普通 |
| `mozilla/markfluence` | CLI | 以 Markdown 為核心的 Confluence 工作流程 | — | 支援 | 高 |

### 核心特色

- **Linux / macOS / Windows 真正開箱即用**：提供 Linux x86_64（GNU 13 引擎 glibc >= 2.31 與 `musl` 9 引擎純靜態版）、macOS（Apple Silicon M 系列與 Intel，13 引擎，macOS 11+）及 Windows x86_64（MSVC 靜態 CRT，13 引擎，免裝 VC++ 執行階段）預編譯單一檔案。
- **官方規範全量驗證**：完整通過 **652 筆 CommonMark 0.31.2** 與 **677 筆 GFM 0.29-gfm** 官方語料結構驗證（`./scripts/test-specs.sh`）。
- **預設安全縱深防禦**：
  - 每組唯一圖表／公式皆在隔離子行程中繪製（清除環境變數、私有暫存目錄、分離 stdout/stderr、120 秒逾時強制終止）。
  - SVG 靜態安全檢核與內嵌 QuickJS 沙箱（256 MiB 記憶體上限，無檔案系統／網路／模組 API）。
  - 預設限制本機附件路徑於輸入目錄內（`--allow-outside-root` 明確開啟），遠端圖片下載預設攔截迴路與私有／雲端中繼資料 IP 防止 SSRF（`--allow-private-net` 明確開啟）。
  - 基於 `.md2cfl.json` SHA-256 清單的交易式更新、符號連結防護與失敗自動回復。
- **原生支援 AI Coding Agent**：隨附版本化 JSON Schema（`schemas/`）、`md2cfl check - --json` 標準輸入驗證以及可直接載入的 [`skills/md2cfl/SKILL.md`](skills/md2cfl/SKILL.md)。

---

## 快速開始

### 1. 下載預編譯發行包（Linux / macOS / Windows）

從 [GitHub Releases](https://github.com/Mothanburg/md2cfl/releases) 下載 `SHA256SUMS` 與對應平台發行包：

| 平台 | 發行包 | 引擎數 | 執行環境需求 |
| :--- | :--- | :---: | :--- |
| **Linux x86_64 (GNU)** | `md2cfl-<version>-linux-x86_64-gnu.tar.gz` | 13 | glibc >= 2.31 |
| **Linux x86_64 (musl)** | `md2cfl-<version>-linux-x86_64-musl.tar.gz` | 9 | 零動態函式庫相依（精簡／distroless 容器） |
| **macOS Apple Silicon** | `md2cfl-<version>-macos-aarch64.tar.gz` | 13 | macOS 11+（M 系列晶片，僅相依系統函式庫） |
| **macOS Intel** | `md2cfl-<version>-macos-x86_64.tar.gz` | 13 | macOS 11+（僅相依系統函式庫） |
| **Windows x86_64** | `md2cfl-<version>-windows-x86_64-msvc.zip` | 13 | Windows 10/11（靜態連結 CRT，無須 VC++ 執行階段） |

**Linux / macOS**：

```sh
# Linux: sha256sum --ignore-missing -c SHA256SUMS
# macOS: shasum -a 256 --ignore-missing -c SHA256SUMS
tar -xzf md2cfl-*.tar.gz
cd md2cfl-*
# 僅 macOS（若經由瀏覽器下載觸發隔離屬性）：
# xattr -d com.apple.quarantine ./md2cfl
./md2cfl --version
./md2cfl engines
```

**Windows (PowerShell)**：

```powershell
# 對照 SHA256SUMS 驗證雜湊
Get-FileHash .\md2cfl-*-windows-x86_64-msvc.zip -Algorithm SHA256
Expand-Archive .\md2cfl-*-windows-x86_64-msvc.zip -DestinationPath .
cd .\md2cfl-*-windows-x86_64-msvc
.\md2cfl.exe --version
.\md2cfl.exe engines
```

### 2. 驗證並轉換文件

```sh
# 僅於暫存目錄完整轉換與驗證（出現任何警告即回傳結束代碼 1，不建立輸出目錄）
md2cfl check design.md

# 嚴格模式轉換，啟用 4 個並行繪製工作行程
md2cfl convert design.md --strict --jobs 4
```

轉換完成後，預設於 `design.md` 同層目錄產生 `design.confluence/`：

```text
design.confluence/
├── page.storage.xhtml   # Confluence Cloud Storage Format XHTML 內容
├── attachments/         # 請依原檔名全數上傳至目標 Confluence 頁面
├── originals/           # 本機封存用 SVG 原始檔（請勿上傳）
└── .md2cfl.json         # SHA-256 資產清單（保留於本機）
```

---

## 命令列與設定檔

```sh
md2cfl --version
md2cfl engines [--json]
md2cfl convert <INPUT> [OPTIONS]
md2cfl check   <INPUT> [OPTIONS]
```

`<INPUT>` 支援 UTF-8 Markdown 檔案（相容 UTF-8 BOM），亦可傳入 `-` 從 `stdin` 讀取。

| 選項 | 環境變數 | `md2cfl.toml` 鍵值 | 預設值 | 說明 |
| :--- | :--- | :--- | :--- | :--- |
| `-o, --output DIR` | — | `output` | `<stem>.confluence` | 僅 `convert` 可用；不得包含 `..` 或符號連結 |
| `--strict` | `MD2CFL_STRICT` | `strict` | `false` | 僅 `convert` 可用；出現任何警告時中止且不發布 |
| `--remote-images MODE` | `MD2CFL_REMOTE_IMAGES` | `remote_images` | `keep` | `keep` 保留遠端圖片網址；`download` 下載至本機（單張上限 25 MiB、20 秒逾時、最多 5 次重新導向） |
| `--theme THEME` | `MD2CFL_THEME` | `theme` | `default` | Mermaid 佈景主題：`default`、`neutral`、`forest`、`dark` |
| `--scale N` | `MD2CFL_SCALE` | `scale` | `4` | 正整數 PNG 點陣化倍率（邏輯顯示尺寸維持不變） |
| `--jobs N` | `MD2CFL_JOBS` | `jobs` | `1` | 圖表／公式子行程最大並行數量 |
| `--allow-outside-root` | `MD2CFL_ALLOW_OUTSIDE_ROOT` | `allow_outside_root` | `false` | 允許參照輸入檔案目錄之外的本機資產 |
| `--allow-private-net` | `MD2CFL_ALLOW_PRIVATE_NET` | `allow_private_net` | `false` | 允許 `--remote-images download` 存取私有網路或迴路位址 |
| `--config FILE` | `MD2CFL_CONFIG` | — | 自動偵測 | 指定設定檔（預設依序搜尋輸入目錄與目前目錄之 `md2cfl.toml` / `.md2cfl.toml`） |
| `-q, --quiet` | — | `quiet` | `false` | 抑制非 JSON 模式下的 stderr 摘要輸出 |
| `--json` | — | — | `false` | 僅向 stdout 輸出單一 JSON 報告 |

優先順序：**命令列參數 > 環境變數 > 設定檔（`md2cfl.toml`）> 內建預設值**。

### `md2cfl.toml` 範例

```toml
theme = "neutral"
scale = 2
jobs = 4
strict = true
remote_images = "keep"
allow_outside_root = false
allow_private_net = false
```

### 結束代碼

| 結束代碼 | 意義 |
| :---: | :--- |
| `0` | 轉換成功，或 `check` / `engines` 驗證通過 |
| `1` | 執行／發布失敗、`--strict` 遭遇警告，或 `check` 未通過 |
| `2` | 命令列參數錯誤或設定檔格式無效 |

---

## 上傳至 Confluence 指引

`md2cfl` 專注於離線編譯與驗證，不直接登入 Confluence。可依使用情境選擇下列上傳流程：

### 方式一：Confluence Cloud REST API v2（推薦用於 CI 與新版 Cloud 編輯器）

新版 Confluence Cloud 預設未附帶免費的 Source Editor，透過 REST API 上傳附件並更新 Storage 內文最為穩定：

```sh
export CONFLUENCE_BASE_URL="https://your-site.atlassian.net"
export CONFLUENCE_EMAIL="you@example.com"
export CONFLUENCE_API_TOKEN="your-api-token"
export PAGE_ID="123456789"
PKG="design.confluence"

# 1. 上傳 attachments/ 下的全部附件
for f in "$PKG"/attachments/*; do
  [ -f "$f" ] || continue
  curl -fsS -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
    -H "X-Atlassian-Token: nocheck" \
    -F "file=@$f" \
    "$CONFLUENCE_BASE_URL/wiki/rest/api/content/$PAGE_ID/child/attachment" > /dev/null
done

# 2. 取得目前頁面版本號與標題
META=$(curl -fsS -u "$CONFLUENCE_EMAIL:$CONFLUENCE_API_TOKEN" \
  "$CONFLUENCE_BASE_URL/wiki/api/v2/pages/$PAGE_ID")
TITLE=$(printf '%s' "$META" | jq -r '.title')
NEXT_VER=$(( $(printf '%s' "$META" | jq -r '.version.number') + 1 ))

# 3. 以 Storage Format 更新頁面內文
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

### 方式二：搭配 AI Coding Agent + Atlassian MCP 協作

於 Claude Code、Codex 或 Cursor 中結合官方 **Atlassian MCP Server** 使用：

1. 安裝本倉庫內建的 Agent Skill（[`skills/md2cfl/SKILL.md`](skills/md2cfl/SKILL.md)）：
   ```sh
   # 使用 Vercel Skills CLI（支援 Claude Code、Codex、Cursor 等）
   npx skills add Mothanburg/md2cfl

   # 或使用 GitHub CLI（gh >= 2.90）
   gh skill install Mothanburg/md2cfl md2cfl
   ```
   *（亦可手動將 `skills/md2cfl/` 複製至 `.claude/skills/md2cfl/` 或 `.agents/skills/md2cfl/`。）*
2. 直接指示 Agent：
   > *「先以 `md2cfl check docs/rfc.md --json` 檢查文件並依診斷結果修復圖表或失效錨點，再以 `md2cfl convert docs/rfc.md --strict --jobs 4 --json` 編譯，最後透過 Atlassian MCP 將附件與 `page.storage.xhtml` 更新至 Confluence 頁面 `123456789`。」*
3. Agent 將自動執行「檢核 → 依行號與英文代碼修正 → 嚴格編譯 → 讀取 JSON 附件清單並發布」的確定性閉環流程。

### 方式三：Source Editor 手動貼上（Confluence Data Center 或已安裝 Source Editor 擴充套件之 Cloud）

1. 將 `attachments/` 內所有檔案依原檔名上傳至目標頁面。
2. 開啟頁面的 **Source Editor**，貼上 `page.storage.xhtml` 內容，預覽並儲存。
3. `originals/` 與 `.md2cfl.json` 請保留於本機，無須上傳。

---

## Markdown 與繪製範圍

支援 CommonMark、GFM 表格、刪除線、工作清單、GitHub Alerts（`NOTE`、`TIP`、`IMPORTANT`、`WARNING`、`CAUTION`）、註腳、參照式連結、巢狀清單、YAML Frontmatter 自動剝離、`<details>/<summary>`（對應為 `expand` 巨集）、標題／明確錨點及白名單清理後的 HTML。

公式支援 `$...$`、`$$...$$`、`\(…\)`、`\[…\]` 與常見 AMS 環境（`align`、`equation`、`matrix`、`cases` 等）。

| 圍欄標籤 | 實作引擎與範圍 | 發行版本 |
| :--- | :--- | :---: |
| `mermaid`, `mmd` | `merman`（流程圖、時序圖、類別圖、甘特圖等） | 全平台版本 |
| `math`, `tex`, `latex` | `mathra` 嚴格解析，內嵌 STIX Two Math + Noto Sans SC | 全平台版本 |
| `graphviz`, `dot` | `graphviz-pure` DOT 版面配置 | 全平台版本 |
| `d2` | `d2-rs` Dagre 版面配置（停用匯入與外部圖示） | 全平台版本 |
| `wavedrom` | 訊號時序圖（支援 JSON、JSON5、YAML） | 全平台版本 |
| `svg` | 獨立 SVG（停用腳本、動畫與外部資源） | 全平台版本 |
| `aafigure`, `svgbob` | `svgbob` 繪製 ASCII 圖 | 全平台版本 |
| `markmap` | 從標題與清單擷取心智圖並以 Graphviz 配置 | 全平台版本 |
| `plantuml`, `puml` | `puml` 類別圖、時序圖、狀態圖等（停用前處理匯入） | 全平台版本 |
| `vega` | 沙箱 QuickJS 內嵌 Vega 6.2.0 | 完整版（Linux GNU / macOS / Windows） |
| `vega-lite`, `vegalite` | 沙箱 QuickJS 內嵌 Vega-Lite 6.4.1 | 完整版（Linux GNU / macOS / Windows） |
| `geojson`, `topojson` | 透過內嵌 Vega 之 Mercator 投影（含單點回退） | 完整版（Linux GNU / macOS / Windows） |

---

## JSON Schema 與診斷代碼

正式 JSON Schema（Draft 2020-12）位於 [`schemas/`](schemas/)：
- [`schemas/report.v1.schema.json`](schemas/report.v1.schema.json) — `convert --json` / `check --json`
- [`schemas/manifest.v1.schema.json`](schemas/manifest.v1.schema.json) — `.md2cfl.json` 清單
- [`schemas/engines.v1.schema.json`](schemas/engines.v1.schema.json) — `engines --json`

自動化整合請依據穩定的英文 `code` 欄位處理：
- **文件**：`INPUT_INVALID`、`INVALID_XML_CHARACTER`、`ANCHOR_DUPLICATE`、`ANCHOR_NOT_FOUND`、`UNSAFE_LINK_BLOCKED`
- **資產**：`ASSET_NOT_FOUND`、`ASSET_OUTSIDE_ROOT`、`ASSET_DOWNLOAD_FAILED`、`ASSET_TOO_LARGE`
- **繪製**：`RENDERER_UNAVAILABLE`、`RENDER_FAILED`、`RENDER_TIMEOUT`、`EXTERNAL_RESOURCE_BLOCKED`、`INVALID_SVG`
- **發布**：`OUTPUT_CONFLICT`、`MANIFEST_INVALID`、`PUBLISH_FAILED`

---

## 從原始碼建置

需要 Rust（由 `rust-toolchain.toml` 鎖定）及對應平台的 C 編譯器（Linux：`gcc` 與選用 `musl-gcc`；macOS：Xcode Command Line Tools；Windows：Visual Studio 2022 C++ Build Tools）：

```sh
cargo build --release --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

在 Linux 上亦可建置並測試純靜態 `musl` 版本（9 類引擎）：

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --no-default-features --target x86_64-unknown-linux-musl
cargo test --locked --no-default-features --target x86_64-unknown-linux-musl
```

更多建置流程、架構與官方語料驗證紀錄請參閱 [docs/build-and-release.md](docs/build-and-release.md)、[docs/architecture.md](docs/architecture.md) 與 [docs/markdown-validation.md](docs/markdown-validation.md)；安全漏洞通報政策請參閱 [SECURITY.md](SECURITY.md)。

範例文件：
- [examples/example.md](examples/example.md) — 核心 Markdown、表格、清單、Mermaid、數學公式與圖片
- [examples/diagrams.md](examples/diagrams.md) — 全部 13 類內建圖表與公式繪製引擎展示
- [examples/complex.md](examples/complex.md) — 中文技術手冊壓力測試（45 個錨點、46 處跳轉、全 13 類繪製引擎）

---

## 授權條款

本專案採用 **MIT OR Apache-2.0** 雙重授權（詳見 [LICENSE-MIT](LICENSE-MIT) 與 [LICENSE-APACHE](LICENSE-APACHE)）。內嵌字型（`SIL OFL 1.1`）、Vega/Vega-Lite（`BSD-3-Clause`）及第三方 Rust 套件（含 `EPL-2.0` 與 `MPL-2.0` 元件）之聲明詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。再散佈時請保留授權與第三方聲明檔案。
