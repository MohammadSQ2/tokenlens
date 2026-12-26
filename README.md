# TokenLens

**TokenLens** is a small offline desktop app (Rust + Tauri v2) that reads the local **OpenCode** SQLite database and turns it into a complete token-usage ledger: totals, where the tokens went (tools, replies, compaction, failed calls, overhead), models, providers, agents, sessions, projects, days and months.

The interface is the original Token Ledger page, embedded unchanged in the Tauri window, with a thin bridge that routes `/api/report` and `/api/ping` to the Rust backend instead of a local Node server. The OpenCode database is opened **read-only** — TokenLens never writes to it and never touches the network.

## Features

- **Zero configuration** — finds `opencode.db` automatically on the machine and reads it.
- **Same UI, native shell** — the full page (Persian/English, dark/light theme, hand-built SVG charts) runs inside the desktop window; fonts are bundled locally.
- **Complete accounting** — totals come from OpenCode's authoritative session counters (`session_v2` + legacy `session`); stored assistant/compaction message rows attribute usage to tools, models, providers, agents, sessions, projects and dates; residual tokens are reconciled onto failed-call rows or reported as unattributed overhead.
- **Offline and read-only** — one SQLite read transaction per snapshot, no cache, no telemetry, no external server.
- **Dashboard controls** — ranges (all, today, yesterday, 7d, 30d, 90d, custom from/until), session drawer, filters, auto-refresh, compact/full detail.

## Database discovery

`resolve_db_path` checks, in order:

1. `--db PATH` (or the `db` query parameter)
2. `OPENCODE_TOKEN_LEDGER_DB`
3. `OPENCODE_DATA_DIR/opencode.db`
4. `XDG_DATA_HOME/opencode/opencode.db`
5. `~/.local/share/opencode/opencode.db`
6. `%LOCALAPPDATA%/opencode/opencode.db`, `%APPDATA%/opencode/opencode.db`
7. Extended locations: `OPENCODE_DB`, `OPENCODE_DATABASE_PATH`, `~/.opencode/opencode.db`, `~/.config/opencode/opencode.db`, `%LOCALAPPDATA%/opencode/data/opencode.db`, `%LOCALAPPDATA%/Programs/opencode/opencode.db`, `%LOCALAPPDATA%/Programs/OpenCode/opencode.db`, `%APPDATA%/opencode/data/opencode.db`, `%PROGRAMDATA%/opencode/opencode.db`

A candidate is accepted only when it opens as SQLite and contains an OpenCode session table. If nothing is found at the known locations, TokenLens scans the user profile and common install roots (bounded, time-limited) for a valid `opencode.db` and picks the largest/newest one.

## Project layout

```
tokenlens/
├─ ui/
│  ├─ index.html          # the complete UI + fetch → Tauri invoke bridge
│  └─ fonts/              # Vazirmatn + Geist (bundled locally)
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ build.rs
│  ├─ tauri.conf.json
│  ├─ capabilities/default.json
│  ├─ icons/
│  └─ src/
│     ├─ main.rs          # Tauri commands: report(query), ping(); --report-json CLI
│     ├─ options.rs       # query string → options, local date/time parsing
│     ├─ ledger.rs        # database discovery, read-only load, residual reconciliation
│     └─ view.rs          # filtering + aggregation into the view JSON
├─ LICENSE                # MIT
└─ README.md
```

## Build

Prerequisites: Rust (MSVC toolchain on Windows), Visual Studio Build Tools, WebView2 runtime.

```powershell
cd src-tauri
cargo build --release
```

The executable is written to `src-tauri/target/release/tokenlens.exe`. No Tauri CLI or Node.js is required — the UI assets are embedded at compile time (`frontendDist: "../ui"`).

## Headless snapshot

The same JSON the window consumes can be printed from a terminal:

```powershell
tokenlens.exe --report-json "range=7d"
tokenlens.exe --report-json "session=ses_...&range=all&family=true"
tokenlens.exe --report-json "from=2026-12-01&until=2026-12-31"
tokenlens.exe --version
```

Supported query parameters: `range` (`all`, `today`, `yesterday`, `24h`, `Nd`, `YYYY-MM-DD`, `DATE..DATE`, `between`), `from`, `until`, `session`, `family`, `project`, `model`, `provider`, `agent`, `tool`, `purpose`, `top`, `detail`, `daily`.

## License

[MIT](LICENSE) © 2026 Mohammad Sajadi
