<div align="center">
  <img src="docs/assets/img/logo.png" width="120" alt="tdl-next logo">
  <h1>tdl-NEXT爱你</h1>
  <p><b>Telegram media transfer and backup toolkit: a CLI, a fullscreen TUI and a Tauri desktop app on one headless Rust engine.</b><br>
  A Rust rewrite inspired by <a href="https://github.com/iyear/tdl">iyear/tdl</a>: the <code>tdln</code> command line, a fullscreen terminal UI, and the installable Windows desktop client <b>TDL Next</b>.</p>
  <p><b>tdl-NEXT爱你</b> (repository <code>tdl-next-aini</code>) is a desktop-focused derivative of <a href="https://github.com/beautifulrem/tdl-next">beautifulrem/tdl-next</a>, distributed under the upstream <b>AGPL-3.0-only</b> license.</p>
  <p>
    <img src="https://img.shields.io/badge/desktop-v1.3.0-blue?style=flat-square" alt="Desktop version: v1.3.0">
    <img src="https://img.shields.io/badge/rust-1.96%2B-orange?style=flat-square" alt="Rust 1.96+">
    <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square" alt="Tauri 2">
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-green?style=flat-square" alt="License: AGPL-3.0-only"></a>
  </p>
  <p>
    <b>English</b> · <a href="README_zh.md">简体中文</a> · <a href="docs/gui/README.md">Desktop docs (Chinese)</a> · <a href="docs/README.md">Docs</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="https://linux.do">LINUX DO</a>
  </p>
  <a href="docs/assets/gui/desktop-chats-dark.png"><img src="docs/assets/gui/desktop-chats-dark.png" width="100%" alt="TDL Next desktop app, Chats and Media page, dark theme"></a>
  <p><sub>TDL Next desktop v1.3.0, Chats &amp; Media page (offline demo data): chat list on the left, independently scrolling media grid on the right.</sub></p>
</div>

> **Upstream credit**: Thanks to [beautifulrem/tdl-next](https://github.com/beautifulrem/tdl-next), author [beautifulrem](https://github.com/beautifulrem), original [iyear/tdl](https://github.com/iyear/tdl) author [iyear](https://github.com/iyear), and core contributors [XMLHexagram](https://github.com/XMLHexagram), [lenny-ts](https://github.com/lenny-ts), [ernado](https://github.com/ernado), [EzekialSA](https://github.com/EzekialSA), [cloverzrg](https://github.com/cloverzrg) and others. See [Acknowledgements & license](#acknowledgements--license) and [NOTICE](NOTICE).

## Three front ends, one engine

| Front end | How to launch | Best for |
|---|---|---|
| **TDL Next desktop** (Tauri 2) | Windows installer, or `cd apps/desktop && npm run tauri dev` | Point-and-click accounts, chat media browsing, downloads, uploads/forwards, live queue, backup export, proxy/tuning and appearance presets |
| **CLI `tdln`** | Install script / npm / Cargo / Docker | Scripts, scheduled jobs, `--json` / `--jsonl` output and stable exit codes |
| **Fullscreen TUI `tdln tui`** | `tdln tui` | Staying in the terminal: watch transfers, browse chat media, switch accounts, read throughput charts |

All three share the same headless core, `tdl-engine`: tasks, chunk progress, account namespaces, proxy and transfer tuning are the same everywhere. `tdln` installs alongside Go `tdl` and never shares `~/.tdl`, `TDL_*` variables or completions.

## Highlights

- **Parallel multi-DC transfers.** Dedicated media connection pools per data center, configurable chunk concurrency and connection pool size, and adaptive concurrency (AIMD) that backs off on flood waits or jitter and recovers on its own.
- **Crash-safe resume.** Chunk-level progress lives in SQLite WAL plus `.part` bitmaps; a killed process or paused task refetches only the chunks it never wrote.
- **One engine, three front ends.** `apps/desktop/` embeds `tdl-engine` in-process; no sidecar service or external daemon.
- **Stream while downloading.** `tdln dl --serve` or the desktop “local streaming” panel serves allowlisted media on `127.0.0.1` with token auth and byte-range seeking for `mpv` or VLC.
- **Full backup export.** Export one chat as offline HTML pages plus structured JSON, covering text, rich-text entities, replies, forwards, a sender directory, service messages and extended media metadata; original media files are optional, with time ranges and resumable progress.
- **Filters and safe filenames.** Select by extension, MIME prefix and byte size; filename templates cannot escape the destination directory.
- **Secrets stay out of the database.** Session keys live in the OS keychain or an `Argon2id` + `ChaCha20-Poly1305` vault, never in SQLite. The desktop app passes 64-bit peer IDs and access hashes across IPC as decimal strings so JavaScript cannot lose precision.

## Desktop app TDL Next (v1.3.0)

Located in `apps/desktop/`: **Tauri 2 + React 19 + TypeScript + Vite**, with the Rust backend embedding `tdl-engine`. Ships as a per-user NSIS installer for Windows 10/11 x64 (no administrator rights required). **The desktop UI is currently in Simplified Chinese.**

### Feature tour

| Page | What it does |
|---|---|
| **Accounts** | QR login, phone-code login with optional two-step password, Telegram Desktop `tdata` import; switch between multi-account namespaces, log out, inspect warnings |
| **Chats & Media** | Search and filter chats (all / private / groups / channels / forums); page through photos, videos, audio and files in recent messages; lazy-loaded thumbnails with icon fallback; cards show size, message ID, date, MIME type and caption; one-click download to the default directory; independent scrolling media pane |
| **Downloads** | Sources from links or exported files; preview plan (destinations, sizes, skip counters); extension, MIME and size filters; template, resume, skip-same, descending order, takeout, album grouping, rewrite-extension, restart and overwrite options; a local streaming panel showing the allowlisted URL, bearer token and a copyable `mpv --http-header-fields` command |
| **Transfers** | Active tasks and all history grouped into In progress / Failed / Completed / Canceled; a dedicated **Failed** tab with error reasons and one-click **Retry download** (resumes from checkpoints) or Cancel, plus **Retry all & queue** that moves every failed download into the in-progress queue (bounded by the download concurrency setting); page size 30 / 50 / 100 with first / previous / numbered / next / last navigation; live progress, workers and rate-limit cooldown; pause / resume / cancel; throughput chart (250 ms sampling, 60 s window, gradient area chart); four summary cards |
| **Send** | Upload local files or folders to a chat/topic with caption, photo mode, album grouping and remove-after-upload; forward or clone messages with edit, silent, single, descending, drop-author, drop-caption and dry-run options |
| **Backup** | Single-chat full export to HTML + structured JSON; optional time range, original-media download switch and output directory; job cards show phase progress, message/media counts, current file, failure details, with pause / resume / remove / open-folder actions |
| **Settings** | Official appearance presets (light/dark + accent), network proxy (follow environment / direct / manual), **download concurrency** (concurrent downloads, backup workers, per-file chunk threads, auto/manual connection pool, AIMD, obey Telegram queue hints, Balanced / Fast / Extreme presets), runtime information and replayable onboarding |

**Interface details**

- The right-hand media pane scrolls independently: the header and refresh button stay fixed while the media grid and “load older” button live in their own scroll container. The outer page no longer scrolls as a whole (stacks vertically at ≤ 980 px).
- The left sidebar is resizable by dragging (152–340 px), double-click resets to 216 px, arrow keys nudge it when focused, and the width is remembered locally. At ≤ 900 px it collapses to a 64 px icon rail.
- The chats page grows up to 1480 px wide and media cards shrink to a 200 px minimum, so narrowing the sidebar takes the grid from two columns to three.
- First launch shows a three-step onboarding tour (feature overview, login and proxy, getting-started checklist). It can be skipped and reopened from Settings.
- Pages stay mounted: switching tabs never interrupts transfer listeners, throughput sampling or a half-filled form.

### Appearance presets

The Settings page exposes **8 official presets** (4 dark, 4 light, each with an accent colour):

| Preset | Mode | Accent |
|---|---|---|
| Aurora Night (`极光夜航`) | Dark | Aurora Blue-Orange (`极光蓝橙`) |
| Mist Daybreak (`晨雾白昼`) | Light | Aurora Blue-Orange (`极光蓝橙`) |
| Abyss Dive (`深海夜潜`) | Dark | Ocean Cyan-Blue (`深海青蓝`) |
| Sea Salt Sky (`海盐晴空`) | Light | Ocean Cyan-Blue (`深海青蓝`) |
| Dusk Violet (`暮光紫霞`) | Dark | Violet Pink (`暮光紫粉`) |
| Sakura Cream (`樱花奶霜`) | Light | Sakura Berry (`樱粉莓红`) |
| Lava Night (`熔岩暗夜`) | Dark | Ember Orange-Red (`熔岩橙红`) |
| Grove Morning Dew (`林间晨露`) | Light | Forest Green-Cyan (`森野绿青`) |

You can also pick **dark / light / follow system** separately from any of **8 accents** (Aurora Blue-Orange, Ocean Cyan-Blue, Violet Pink, Ember Orange-Red, Forest Green-Cyan, Sakura Berry, Gold Amber, Graphite Slate). Changes apply instantly and persist in `localStorage["tdln.appearance.v1"]`; CSS variables `--brand-blue`, `--brand-orange`, `--brand-gradient` and `--info-surface` drive gradients, highlights and selected states across the app.

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-sidebar-narrow.png" alt="Narrow sidebar, media grid showing three columns"><br><sub><b>Resizable sidebar</b>: at 152 px the media pane fits three columns</sub></td>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-appearance-light.png" alt="Appearance preset panel in light theme"><br><sub><b>Official appearance presets</b>: 8 dark/light presets plus separate mode and accent controls</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-chats-light.png" alt="Chats and Media page in light theme"><br><sub><b>Light theme</b>: same layout, light tokens everywhere</sub></td>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-backups.png" alt="Backup and Export page"><br><sub><b>Backup &amp; Export</b>: time range, formats, media toggle and job progress</sub></td>
  </tr>
</table>

### Download speed & concurrency (v1.3.0)

Telegram serves files in 512 KiB chunks over request/response `upload.getFile` calls, so single-connection throughput is bound by round-trip time:

```text
throughput ≈ in-flight chunks × 512 KiB ÷ RTT
```

v1.3.0 removes the internal caps that used to hold concurrency down and turns them into settings:

| Limit | v1.2.1 behaviour | v1.3.0 behaviour |
|---|---|---|
| Concurrent download files | Default 2 | **Concurrent downloads** 1–64, default Fast preset 10, with quick picks 2 / 4 / 8 / 10 / 15 / 20 |
| Telegram queue hints | Enforced `appConfig` suggestion: 5 small / 2 large (>10 MiB), capping even a higher `limit` back to 2 | Default **user setting wins**; tick “obey Telegram queue hints” to restore the old behaviour |
| Backup media workers | Hard-coded 4, also capped by the 5 / 2 hints | **Backup media downloads** 1–64, defaults to following the main setting; does not consume ordinary download slots |
| Per-file chunk threads | Default 4; AIMD on by default (starts at 2, +1 per 8 successes, halves on RTT spikes) | 1–64; Fast/Extreme presets disable AIMD and keep fixed `threads` parallelism (flood waits still apply) |
| Connection pool | Default 8 | Auto = `min(64, max(16, (downloads + backup workers) × threads ÷ 8))`, or manual 1–64 |

| Preset | Downloads | Backup | threads | pool | AIMD | Obey queue hints |
|---|---|---|---|---|---|---|
| Balanced | 4 | follow | 8 | auto (16) | on | off |
| **Fast (default)** | **10** | follow | **16** | auto (40) | off | off |
| Extreme | 20 | follow | 16 | auto (64) | off | off |

- Fresh installs and upgrades from older versions automatically adopt the **Fast** preset on first v1.3.0 launch (the concurrency fields in `desktop.json` are migrated); afterwards switch presets or fine-tune fields under Settings → Download concurrency. Saving rebuilds the engine connection, so active tasks may pause and can be resumed from Transfers.
- Chunk size stays at 512 KiB: upstream `grammers-mtproto 0.12.0` rejects frames above 1,044,368 bytes, so 1 MiB responses would exceed its limit. Without forking the protocol crate, speed comes from concurrency rather than larger chunks.
- Ceiling and risks: more concurrency gets closer to the proxy/line limit but makes `FLOOD_WAIT` or non-Premium `FLOOD_PREMIUM_WAIT` more likely; cooldowns and retries still apply. Start with Fast and move to Extreme after it is stable. 3 GB/s needs 24 Gbps, unrealistic on home broadband/proxies; the practical goal is saturating your line or proxy node (commonly tens of MB/s).
- The **Retry all & queue** button under Transfers → Failed moves every failed download into the in-progress queue at once (scheduled by the concurrent-downloads setting); uploads/forwards that cannot be resumed are skipped with a notice.

<img src="docs/assets/gui/desktop-settings-concurrency.png" alt="Download concurrency panel: three presets, concurrent downloads, backup workers, threads and automatic pool">

### Backup & export

The desktop Backup page exports a whole chat as offline HTML plus structured JSON, not just a media file list:

```text
<output dir>/
├─ index.html                 cover, statistics, page index, JSON download
├─ page_0001.html …           offline reader pages, 300 messages each
├─ assets/style.css           offline stylesheet (follows system light/dark)
├─ data/export.json           structured export (schema: tdl-next.chat-backup; 64-bit IDs as strings)
├─ data/manifest.json         manifest and statistics
└─ media/
   ├─ photos/  videos/  audio/  stickers/  files/
```

Every export gets a unique directory `<root>/<chat title>_<UTC timestamp>/`. The default root is `Downloads\TDL Next Export`; override it with `TDLN_EXPORT_DIR` or the Output directory field.

| Capability | Details |
|---|---|
| Exported content | Text and rich-text entities (bold, italic, links, code, spoilers, …), reply anchors, forwarded-from info, a sender directory (users, bots, groups, supergroups, channels), service messages with Chinese action descriptions, album grouping, pinned/edited/views/forwards metadata, plus media metadata for photos, videos, audio, files, web previews, locations, contacts, venues, polls and dice |
| Time range | Selected with `datetime-local` inputs and converted to an inclusive Unix-seconds range in local time; leave either end empty for unbounded. Day separators in HTML are grouped by UTC date; message timestamps are displayed in the browser's local time zone |
| Original media | Optional switch. When on, files download into the matching `media/` folders using the engine's chunked `.part` + bitmap resume. When off, only metadata and HTML/JSON are written and the output stays small |
| Resume | Working directory `<output dir>/.tdln-export/` holds `state.json`, `messages.jsonl`, `media_index.jsonl` and `media_status.jsonl`. Pausing, quitting, rebooting or cancelling keeps the checkpoint; clicking Continue resumes from it. Re-running into the same directory is rejected unless namespace, chat, range, formats and media switch all match. A v1.1.0 single-cursor checkpoint is upgraded automatically to range scanning in v1.2.0 |
| Parallel scan | After fetching the newest page to learn the top message ID, the remaining ID space is split into up to **6 disjoint ranges** scanned concurrently (100 messages per page). A single coordinator deduplicates, counts and writes; histories under 500 messages stay in one range |
| Parallel media | Backup media workers follow the Settings “backup media downloads” value (default: follow concurrent downloads, 1–64; no longer hard-coded to 4). Each file uses a deterministic task ID derived from namespace + output directory + message ID, so paused downloads resume their `.part` files. Backup media do not consume ordinary download slots; by default Telegram's `appConfig` queue hints no longer cap them (enable “obey Telegram queue hints” in Settings to restore the old behaviour) |
| Timeout retry | Telegram file-fetch timeouts (`RPC -503: Timeout caused by upload.getFile`) are treated as transient and retried chunk by chunk with backoff. A failed backup media file is retried twice more automatically (2 s / 4 s delays); anything still failing lands in **Transfers → Failed** for manual **Retry download** |
| Folder naming | For `<chat title>_<UTC timestamp>` backup folders, Windows-forbidden and control characters become spaces, repeated spaces collapse, leading/trailing spaces and dots are trimmed, an empty title falls back to `未命名会话` (unnamed chat), and the title prefix is capped at 80 characters before the original timestamp suffix and collision counter |
| Batched writes | `messages.jsonl` and `media_index.jsonl` use 64 KB buffered appends; logs are flushed, `sync_data`'d and `state.json` saved only every 8 pages or ~0.8 s; `media_status.jsonl` flushes every 16 records; progress events are throttled to about one per 120 ms |

**Things to know**

- One job exports one chat. Batch/all-account export has no UI yet (backend options and job records leave room for it).
- After an export completes, media that failed to download are not retried automatically; the failure list stays on the job card and in the export statistics. Retry them individually or with **Retry all & queue** under Transfers → Failed, or download them manually from the Chats page.
- Deleted messages, edit history and end-to-end encrypted secret chats are outside what the Telegram API can export.
- Check free disk space before exporting a large channel (media total with the original-media switch on). Exports can be paused at any time.

## Install & build

### Install the desktop app (Windows)

Download the latest `TDL.Next_1.3.0_x64-setup.exe` (with `SHA256SUMS.txt`) from [Releases](https://github.com/yinkouzishada/tdl-next-aini/releases/latest), or use a build from this repository (`apps/desktop/src-tauri/target/release/bundle/nsis/`). It is a per-user NSIS installer:

- Requires Windows 10/11 x64 and the WebView2 Runtime (built into Windows 11; the installer embeds a bootstrapper and installs it online when missing).
- No administrator rights; installs to `%LOCALAPPDATA%\TDL Next` by default. If you choose another directory, uninstall using the `uninstall.exe` there.
- The installer closes a running old instance, creates shortcuts and optionally launches the app at the end; upgrading over an existing install keeps user data, and uninstalling keeps user data by default.
- **Unsigned build**: no code-signing certificate is configured, so Windows SmartScreen may warn about an unknown publisher — choose “More info → Run anyway”.
- Silent install / uninstall:

```powershell
& ".\TDL.Next_1.3.0_x64-setup.exe" /S
& "$env:LOCALAPPDATA\TDL Next\uninstall.exe" /S
```

### Build the desktop app from source

| Requirement | Version / notes |
|---|---|
| Rust | 1.96+ with the MSVC toolchain (`stable-x86_64-pc-windows-msvc`) |
| C++ build tools | Visual Studio Build Tools 2022 (C++ workload) |
| Node.js | 22+ and npm |
| System | Windows 10/11 x64, WebView2 Runtime |
| NSIS (bundling only) | The first `tauri build` prepares `%LOCALAPPDATA%\tauri\NSIS-3.13` automatically; for offline machines, place NSIS 3.13 and the `nsis_tauri_utils` plugin there manually (see the [desktop docs](docs/gui/README.md), Chinese) |

```bash
cd apps/desktop
npm install
npm run tauri dev      # dev mode: Vite + Tauri window with hot reload
npm run tauri build    # release build + installer
# artifact: apps/desktop/src-tauri/target/release/bundle/nsis/TDL Next_1.3.0_x64-setup.exe
```

Frontend type check and build: `npm run build` (`tsc --noEmit && vite build`).

### Install the CLI / TUI

> Note: [Releases](https://github.com/yinkouzishada/tdl-next-aini/releases) in this repository currently ship only the desktop installer, built from this source tree with `npm run tauri build`. CLI/TUI release scripts, the npm package and the GHCR image are still published by the upstream `beautifulrem/tdl-next` project.

```sh
# macOS and Linux (checks SHA-256 against the release checksums; no root needed)
curl -fsSL https://raw.githubusercontent.com/beautifulrem/tdl-next/main/scripts/install.sh | sh

# Windows (PowerShell)
irm https://raw.githubusercontent.com/beautifulrem/tdl-next/main/scripts/install.ps1 | iex

# npm, pnpm, or bun (or run once with: npx tdl-next)
npm install -g tdl-next
```

<details>
<summary><b>Cargo</b></summary>

Rust 1.96 or newer. Add `--no-default-features` for a minimal headless build without the TUI and `--serve`.

```sh
cargo install --git https://github.com/beautifulrem/tdl-next.git tdl-cli --locked
```

</details>

<details>
<summary><b>Docker</b></summary>

For standard Linux bind mounts, run the container as the host user with a separate data directory. To use a vault passphrase, export `TDLN_VAULT_PASSPHRASE` in your shell.

```sh
mkdir -p "$HOME/.tdl-next-docker" "$PWD/downloads"
docker run --rm -it --user "$(id -u):$(id -g)" \
  -e HOME=/data -e TDLN_VAULT_PASSPHRASE \
  -v "$HOME/.tdl-next-docker:/data" \
  -v "$PWD/downloads:/downloads" \
  ghcr.io/beautifulrem/tdl-next:latest doctor
```

</details>

Prebuilt archives, provenance checks, proxies and shell completions are covered in the [installation guide](docs/installation.md).

### Data and configuration (desktop)

| Path | Contents |
|---|---|
| `%USERPROFILE%\.tdl-next\` (override with `TDLN_DATA_DIR`) | Engine data: `tdln.sqlite` (tasks, chunk bitmaps, history), keychain/vault credentials, `desktop.json` (proxy and tuning) and `backups.json` (backup job records) |
| `%USERPROFILE%\Downloads\TDL Next\` (override with `TDLN_DOWNLOAD_DIR`) | Default download directory |
| `%USERPROFILE%\Downloads\TDL Next Export\` (override with `TDLN_EXPORT_DIR`) | Default backup export root; each export creates `<chat title>_<UTC timestamp>/` |
| `%LOCALAPPDATA%\local.tdlnext.desktop\EBWebView\` | WebView2 data and UI `localStorage` (onboarding flag, appearance preset, sidebar width) |

`desktop.json` stores changes made on the Settings page; saving rebuilds the engine connection with the new configuration:

```json
{
  "proxy": "socks5://127.0.0.1:7890",
  "tuning": {
    "threads": 16,
    "limit": 10,
    "pool_size": 40,
    "adaptive": false,
    "backup_workers": null,
    "pool_auto": true,
    "obey_app_config_queue": false,
    "schema_version": 2
  }
}
```

| Setting / variable | Meaning |
|---|---|
| `proxy` (Settings → Network proxy) | Accepts `socks5://`, `socks5h://` (remote DNS), `http://`, `https://`, optionally with `user:pass@`. A saved manual proxy or direct mode takes precedence over `TDLN_PROXY`; “follow environment” reads `TDLN_PROXY` |
| `tuning.limit` (initial value from `TDLN_LIMIT`) | Concurrent downloads, 1–64 (desktop default 10; old configs migrate to the Fast preset on first launch) |
| `tuning.threads` (initial value from `TDLN_THREADS`) | Chunk concurrency per file, 1–64 (desktop default 16): how many chunks of one file are fetched at once |
| `tuning.backup_workers` | Backup media downloads, 1–64; `null` follows `limit` (default) |
| `tuning.pool_auto` / `tuning.pool_size` (initial value from `TDLN_POOL`) | With `pool_auto=true` the pool is `min(64, max(16, (limit + backup_workers) × threads ÷ 8))`; otherwise `pool_size` (1–64) is used |
| `tuning.adaptive` | Adaptive concurrency (AIMD); off in Fast/Extreme presets, on in Balanced. When off, fixed `threads` parallelism is used while FloodWait waits still apply |
| `tuning.obey_app_config_queue` | `false` by default (user setting wins); `true` also enforces Telegram `appConfig` small/large queue hints (default 5 / 2) |
| `tuning.schema_version` | Config migration marker (currently 2; missing or `< 2` adopts the Fast preset at startup) |
| `TDLN_DATA_DIR` / `TDLN_DOWNLOAD_DIR` / `TDLN_EXPORT_DIR` | Data directory, default download directory and default backup export root (each export can still choose another output directory in the UI) |

> Saving a proxy or transfer tuning rebuilds engine connections: running backup jobs are paused and resumable, while active ordinary transfers may be interrupted and shown as resumable on the Transfers page — resume them from there.

## CLI and TUI quick start

```sh
# 1. Sign in: import Telegram Desktop, scan a QR code, or use a login code
tdln login -T desktop
tdln login -T qr

# 2. Download a message or a whole album
tdln dl -u https://t.me/telegram/458 -d ./downloads --group

# 3. Export a chat index, then fetch its videos up to 500 MiB, resuming unfinished ones
tdln chat export -c @telegram -T last -i 200 -o tdln-export.json
tdln dl -f tdln-export.json -d ./downloads --mime video/ --max-size 524288000 --continue --skip-same

# 4. Stream to a local player instead of downloading first
tdln dl -u https://t.me/telegram/459 --serve --port 8080

# 5. Upload photos as albums, forward a post, or open the fullscreen TUI
tdln up -p ./photos -c me --photo --group
tdln fwd --from https://t.me/telegram/458 --to me
tdln tui
```

Use `-n <namespace>` to keep several accounts apart and `tdln doctor` to check connectivity and storage. Every command and flag is listed in the [CLI reference](docs/cli.md); the [Quickstart](docs/quickstart.md) walks through each step.

`tdln tui` watches transfers, browses chat media and switches accounts without leaving the terminal: press `1`–`6` to switch views and `?` for every key. It follows your terminal's light or dark theme, uses the brand gradient on truecolor terminals, and falls back to plain text styles under `NO_COLOR`.

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/assets/demo/chats.png" alt="TUI Chats view: chats on the left, media of the selected chat on the right"><br><sub><b>Chats</b>: select a file and press <code>d</code> to download it</sub></td>
    <td width="50%" align="center"><img src="docs/assets/demo/network.png" alt="TUI Network view: throughput chart and connection pool"><br><sub><b>Network</b>: throughput, lanes, proxy and storage health</sub></td>
  </tr>
</table>

See the [TUI documentation](docs/tui.md) for more.

## Repository layout

```text
tdl-next/
├─ apps/desktop/                 TDL Next desktop app
│  ├─ src/                       React 19 + TypeScript front end (pages, components, API wrapper, appearance state)
│  └─ src-tauri/                 Tauri 2 Rust backend (embedded tdl-engine, commands, event bridge, NSIS config)
├─ crates/
│  ├─ tdl-core/                  Domain models, config, task state machine, filename templates, path safety, tdata reader
│  ├─ tdl-protocol/              MTProto abstraction: GrammersBackend, proxy, media lanes, CDN verification, backup extraction
│  ├─ tdl-storage/               SQLite WAL persistence, crash recovery, OS keychain/vault, backup and migration
│  ├─ tdl-engine/                Headless transfer kernel: scheduler, adaptive concurrency, disk writer, download/upload/forward/export/backup/thumbnail/serve services
│  ├─ tdl-serve/                 Token-protected HTTP Range media server bound to 127.0.0.1
│  ├─ tdl-tui/                   Fullscreen terminal UI (Ratatui + Crossterm)
│  ├─ tdl-cli/                   `tdln` command line, progress UI, JSON output and TUI launcher
│  └─ tdl-testkit/               Offline mock Telegram cluster, fault injection, proxy mocks and protocol test suite
├─ docs/                         Documentation (`docs/zh/` Chinese; `docs/gui/` detailed desktop notes)
├─ benches/  scripts/  tests/    Benchmarks, install/release scripts and cross-language tests
└─ apps/desktop/src-tauri        (standalone Cargo package, excluded from the root workspace)
```

| Layer | Responsibility |
|---|---|
| Front end | React pages stay mounted; `lib/api.ts` wraps every `invoke` command and DTO; 64-bit peer IDs and `access_hash` are passed through as decimal strings end to end |
| Desktop backend | `DesktopState` owns the embedded `EngineHandle`, namespace, pending login, job tables, proxy/tuning and backup registry; forwards engine events as `engine://event`, plus `session://changed`, `backup://progress`, `backup://finished`, … |
| Engine | `EngineHandle` facade plus the transfer kernel; `tdl-engine/src/services/` implements `dl`, `up`, `forward`, chat export/backup, thumbnails and serve sessions |
| Protocol & storage | `GrammersBackend` manages the main connection and per-DC media lanes; `StorageHandle` persists tasks, bitmaps, history and namespaces in SQLite WAL |

See [architecture](docs/architecture.md), [security design](docs/security.md) and [ADR 0001](docs/adr/0001-protocol-backend.md) for internals, and [docs/gui/README.md](docs/gui/README.md) (Chinese) for desktop milestones and per-command details.

## Testing

All tests run offline by default: `TDLN_DATA_DIR`, `TDLN_MTPROTO_ENDPOINT` and `TDLN_TEST_DC_PUBKEY` point at the bundled `MockTelegramCluster`, with no real Telegram network access.

```bash
# Engine backup/export integration tests (range filter, parallel scan completeness, media download, cancel → resume, JSON-only)
cargo test -p tdl-engine --test integration chat_backup

# Workspace tests
cargo test --workspace

# Desktop offline E2E (Rust side)
cd apps/desktop/src-tauri
cargo test --test m1_flow            # code login → accounts → dialogs → logout
cargo test --test m2_download_flow   # preview → download to disk → second run with skip_same
cargo test --test m2_queue_proxy     # queue/history, task IDs, proxy validation/rebuild/resume parsing
cargo test --test m3_flow            # dialogs/media paging → download → upload → forward → serve
cargo test --test m4_backup_flow     # backup job creation/completion/persistence/registry/removal

# Frontend type check and build
cd ../.. && npm run build
```

The interface was also checked offline with the built front end + mocked Tauri IPC + headless Edge over CDP (independent scroll pane, sidebar dragging, appearance preset switching). See the [testing guide](docs/testing.md) for more.

## Performance

Representative loopback results on an Apple M4 (engine 0.2.4; the 1 GiB download is verified with full SHA-256, the 4 GiB file samples the first and last 4 KiB). See [benchmark methods and results](docs/benchmarks.md).

| Workload | `tdln` (Rust) | Go `tdl` | Peak RSS (`tdln`) |
|---|---:|---:|---:|
| 50 × 64 KiB small-file batch | 309.5 ms | 5,057.7 ms | 13.9 MiB |
| 100 MiB + 512 KiB multi-connection download | 89.0 ms | 247.1 ms | 120.0 MiB |
| 200 state/progress writes | 26.2 ms | 1,636.1 ms | 10.4 MiB |
| 4 GiB streaming download (8,192 chunks) | 3,056.2 ms (1.31 GiB/s) | — | 23.5 MiB |
| Warm `--help` / `version` startup (`hyperfine`) | 4.6–12.0 ms | 19.7–34.6 ms | 8.9 MiB |

## Known limitations (desktop v1.3.0)

- **UI language**: the desktop interface is Simplified Chinese only; CLI/TUI messages and these docs are in English.
- **Backup scope**: one chat per job; batch/all-account export has no UI yet. Transient timeouts are retried automatically; media still failing stay listed under **Transfers → Failed** for individual retry, cancel or **Retry all & queue**, and are not retried again after the job finishes.
- **Download concurrency**: concurrent downloads, backup workers and threads are configurable; high concurrency may trigger Telegram `FLOOD_WAIT` or the `FLOOD_PREMIUM_WAIT` throttle for non-Premium accounts. The chunk size stays at 512 KiB (limited by the upstream `grammers-mtproto 0.12.0` frame ceiling); speed comes from concurrency, not larger chunks.
- **Date grouping**: HTML day separators group by UTC date; timestamps are rendered in the browser's local time zone.
- **Resume scope**: the Transfers page can pause/resume/retry/cancel downloads; interrupted or failed uploads and forwards/clones must be started again (the engine can rerun the original command, matching the upstream TUI).
- **Connection rebuild**: saving a proxy or transfer tuning rebuilds engine connections and may interrupt active transfers; running backup jobs are paused and resumable.
- **Installer signing**: the installer is unsigned, so SmartScreen may show an unknown-publisher warning.
- **Credentials**: vault passphrases and exported/imported account backups are your responsibility; `TDLN_VAULT_PASSPHRASE` only applies when provided via the environment.
- **Platform**: the shipped installer targets Windows 10/11 x64. The Tauri project can theoretically build for other platforms, but packaging and verification currently target Windows NSIS.

## Documentation

| | |
|---|---|
| **Desktop** | [Desktop docs](docs/gui/README.md) (Chinese: pages, commands, milestones, packaging and install details) · [UI previews](docs/assets/gui/) |
| **Getting started** | [Installation](docs/installation.md) · [Quickstart](docs/quickstart.md) · [Migrating from Go `tdl`](docs/migration.md) |
| **Reference** | [CLI](docs/cli.md) · [Fullscreen TUI](docs/tui.md) · [Filtering & templates](docs/filtering-and-templates.md) · [Security design](docs/security.md) · [Agent skill](skills/tdl-next/SKILL.md) |
| **Engineering** | [Architecture](docs/architecture.md) · [ADR 0001](docs/adr/0001-protocol-backend.md) · [Benchmarks](docs/benchmarks.md) · [Testing](docs/testing.md) · [Releasing](docs/releasing.md) |

Chinese documentation: [docs/zh/README.md](docs/zh/README.md).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request. Report security vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Acknowledgements & license

**tdl-NEXT爱你** (`tdl-next-aini`) is a desktop-focused derivative of [beautifulrem/tdl-next](https://github.com/beautifulrem/tdl-next). The upstream project is licensed under the **GNU Affero General Public License v3.0 (`AGPL-3.0-only`)**; this repository keeps the same license (see [LICENSE](LICENSE)), leaves upstream copyrights untouched, and does not relicense upstream code.

| Party | Credit / link |
|---|---|
| Upstream project | [beautifulrem/tdl-next](https://github.com/beautifulrem/tdl-next) ([upstream LICENSE](https://github.com/beautifulrem/tdl-next/blob/main/LICENSE) · [upstream NOTICE](https://github.com/beautifulrem/tdl-next/blob/main/NOTICE)) |
| Upstream author | [beautifulrem](https://github.com/beautifulrem) |
| Original idea & Go `tdl` author | [iyear](https://github.com/iyear) · [iyear/tdl](https://github.com/iyear/tdl) |
| Core contributors (from upstream history) | [XMLHexagram](https://github.com/XMLHexagram) · [lenny-ts](https://github.com/lenny-ts) · [ernado](https://github.com/ernado) · [EzekialSA](https://github.com/EzekialSA) · [cloverzrg](https://github.com/cloverzrg) and other upstream contributors |

We also thank the upstream ecosystem: [grammers](https://codeberg.org/Lonami/grammers) (Lonami Exo and contributors), [ratatui](https://github.com/ratatui/ratatui), [Tauri](https://tauri.app/), [React](https://react.dev/) and the other dependencies listed in [NOTICE](NOTICE).

Additions in this repository — the desktop app (`apps/desktop/`), documentation, tests and other changes — are likewise distributed under [AGPL-3.0-only](LICENSE). Redistributing derivative works requires keeping them open source with copyright and license notices intact.

Thanks to the [LINUX DO](https://linux.do) community for its support.

Lastly, due to my network environment and account limitations, I am unable to properly test whether the upload and download speeds are satisfactory. If you encounter any issues while using it, please remember to submit an issue. I will fix them if I am able to; if not, I would appreciate your help in improving it.
