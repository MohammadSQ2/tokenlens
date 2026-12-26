<div align="center">

<img src="docs/icon.ico" width="88" alt="TokenLens" />

# TokenLens

**See where every OpenCode token went — totals, tools, models, agents, sessions, projects and timelines — in one small offline desktop app.**

[![Rust](https://img.shields.io/badge/Rust-1.100%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?logo=windows&logoColor=white)](#requirements)
[![UI](https://img.shields.io/badge/UI-HTML%20%C2%B7%20CSS%20%C2%B7%20SVG-0ea5e9)](#project-structure)
[![License](https://img.shields.io/badge/License-MIT-22c55e)](LICENSE)
[![Size](https://img.shields.io/badge/exe-6.4%20MB-8b5cf6)](#download)
[![Release](https://img.shields.io/github/v/release/MohammadSQ2/tokenlens?label=release&color=22c55e)](https://github.com/MohammadSQ2/tokenlens/releases/latest)

[**English**](#english) · [**فارسی**](#فارسی) · [**Website**](https://mohammadsq2.github.io/tokenlens/)

</div>

---

## Screenshots / تصاویر

| فارسی — Persian | English |
| :---: | :---: |
| **داشبورد — خلاصهٔ مصرف توکن** | **Dashboard — total token usage** |
| ![داشبورد فارسی](docs/screenshots/01-dashboard.webp) | ![English dashboard](docs/screenshots/09-english-dashboard.webp) |
| **کجا رفت؟ — تفکیک کامل مصرف** | **Where did it go? — full attribution** |
| ![کجا رفت؟ — فارسی](docs/screenshots/02-where.webp) | ![Where did it go — English](docs/screenshots/07-english.webp) |

---

<a id="english"></a>

## English

**TokenLens** is a small offline Windows desktop app that reads the local **OpenCode** database (`opencode.db`) and turns it into a complete token ledger: how many tokens were used, what they were spent on (tool calls, text replies, history compaction, failed calls, unattributed overhead), which models, agents, sessions and projects used them, and how usage changed day by day.

Built in **Rust** with **Tauri 2** — the interface is a single HTML file with hand-built SVG charts and locally bundled fonts, rendered inside a native window. The OpenCode database is opened **read-only**: TokenLens never writes to it, never starts a server and never touches the internet.

### ✨ Features

- **🔎 Zero configuration** — finds `opencode.db` automatically on the machine, opens it read-only and builds the report in one snapshot.
- **🧭 Where did it go?** — every token is attributed to **tool calls**, **text replies**, **history compaction**, **failed calls** or **unattributed overhead**, with donut / bar / lollipop views and a full destinations table.
- **📊 Usage hero** — total tokens, prompt / completion / uncached, cache-read share, and the exact mix of input, cache read, cache write, output and reasoning.
- **💬 Sessions** — top sessions chart, search, and a detail drawer for any session broken down by tool, model, agent and day.
- **🤖 Models & agents** — usage by `provider/model/variant` and by agent, with share, calls and per-call averages.
- **📁 Projects** — usage grouped by project, with session counts.
- **📅 Daily & monthly timeline** — active-day chart, monthly bars and the busiest day / peak / average.
- **⚖️ Data quality & balance** — reconciles OpenCode's own session counters against the message rows and shows exactly where any differ.
- **🎛 Filters & ranges** — all, today, yesterday, 24h, last 7/30/90 days, custom from/until dates, session (with family), project, model, provider, agent, tool and purpose filters; auto-refresh and compact/full detail.
- **🌐 Bilingual & themed** — Persian (RTL) and English, dark and light.
- **📼 Package** — a single portable `.exe` (about 6.4 MB), no installer, no admin rights, no background service.
- **💻 Headless snapshot** — `TokenLens.exe --report-json "range=7d"` prints the same JSON the window shows.

### ⬇️ Download

Grab the ready-to-run portable binary from the repository:

```
dist/TokenLens.exe
```

**Or download the packaged release** (executable + full source in one archive):

[![Download](https://img.shields.io/badge/Download-TokenLens-v1.0.0-22c55e?style=for-the-badge&logo=github)](https://github.com/MohammadSQ2/tokenlens/releases/latest)

- `TokenLens.exe` — the standalone portable executable
- `TokenLens-v1.0.0-windows-x64.zip` — full source tree + `dist/TokenLens.exe`

<a id="requirements"></a>

**Requirements**

- Windows 10 / 11 **x64** (no Administrator rights needed)
- **WebView2 Runtime** (pre-installed on Windows 11 and current Windows 10)
- An **OpenCode** installation with its local database (for example `~/.local/share/opencode/opencode.db`)

### 🚀 Quick start

1. Download `TokenLens.exe` (or build it below).
2. Double-click it. TokenLens finds `opencode.db`, reads it and opens the dashboard — that's it.
3. Use the range buttons (All / Today / Last 7 days / custom dates) or the session search to narrow down.
4. Click a session's **Details** to open its drawer with the full per-tool, per-model and per-day breakdown.
5. Press **English** to switch language, the sun/moon button to switch theme.

### 🛠 Build from source

**Prerequisites**

| Requirement | Notes |
| --- | --- |
| Rust (stable, `x86_64-pc-windows-msvc`) | https://rustup.rs |
| Visual Studio Build Tools with the **C++** workload (MSVC + Windows SDK) | VS 2022 / 2026 Community or Enterprise works |
| WebView2 Runtime | already present on Windows 10/11 |

No Node.js and no `tauri-cli` are needed — the front-end is a plain HTML/CSS/JS page embedded into the binary at compile time.

**Build**

```powershell
cd src-tauri
cargo build --release
```

or simply:

```powershell
cmd /c build.cmd
```

The output is `src-tauri\target\release\tokenlens.exe` (and `dist\TokenLens.exe` when using `build.cmd`). The first build downloads crates and takes a few minutes; incremental builds take seconds.

### 🔍 How it works

1. **Find the database** — TokenLens checks a list of known locations, in order: `--db PATH`, `OPENCODE_TOKEN_LEDGER_DB`, `OPENCODE_DATA_DIR`, `XDG_DATA_HOME`, `~/.local/share/opencode/opencode.db`, `%LOCALAPPDATA%\opencode`, `%APPDATA%\opencode`, plus extra install folders (`~/.opencode`, `%LOCALAPPDATA%\Programs\opencode`, `%PROGRAMDATA%\opencode`, …). A candidate is accepted only when it opens as SQLite and contains an OpenCode session table. If nothing is found, it scans the user profile and common install roots (bounded and time-limited) and picks the largest / newest valid `opencode.db`.
2. **Read it once, read-only** — the database is opened with `SQLITE_OPEN_READ_ONLY` inside a single read transaction: `project`, `session_v2`, legacy `session`, `session_message` (assistant and compaction rows), legacy `message`, and `session_part` (tool calls). Nothing is ever written back.
3. **Attribute every token** — session totals come from OpenCode's authoritative session counters. Stored message rows are attributed to each tool by its call count, to compactions, to failed calls (`finish = error`) or to plain replies. Whatever the session counter still has beyond the stored rows is reconciled as **residual** usage: attached to tokenless assistant rows as failed calls, or reported as **unattributed overhead**. A balance check confirms ledger totals match session totals.
4. **Draw it in place** — the page asks for `/api/report` and `/api/ping`; a thin bridge forwards them to the Rust commands `report` / `ping` and returns the JSON. Every chart is hand-built SVG — no chart library, no framework.

**What the report counts**

| Category | Meaning |
| --- | --- |
| Tool calls | Usage of turns that ran an OpenCode tool, split across tools by call count |
| Text replies | Replies with no tool calls |
| History compaction | Session summarisation turns (`compaction`) |
| Failed calls | Turns ending in error / aborted, plus tokenless rows carrying residual usage |
| Unattributed overhead | Residual tokens with no error row to attach to |

### 🗂 Project structure

```text
tokenlens/
├─ ui/
│  ├─ index.html          # the complete UI (HTML + CSS + JS) + fetch → Tauri invoke bridge
│  └─ fonts/              # Vazirmatn + Geist (bundled locally)
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs          # Tauri commands: report(query), ping(); --report-json CLI
│  │  ├─ options.rs       # query string → options, local date/time parsing
│  │  ├─ ledger.rs        # database discovery, read-only load, residual reconciliation
│  │  └─ view.rs          # filtering + aggregation into the view JSON
│  ├─ capabilities/       # Tauri v2 capability file
│  ├─ icons/              # app icon
│  ├─ build.rs
│  ├─ Cargo.toml / Cargo.lock
│  └─ tauri.conf.json     # window, product metadata, frontendDist
├─ dist/TokenLens.exe     # prebuilt portable binary
├─ docs/                  # website, screenshots, icon, robots, sitemap
├─ build.cmd              # one-shot release build script
├─ LICENSE                # MIT
└─ README.md
```

### 📦 Tech stack

- **Core:** Rust 2021, Tauri 2.13 (WebView2 window, global IPC)
- **Storage:** `rusqlite` 0.31 (bundled SQLite, read-only connections)
- **Time:** `chrono` (local dates, day/month buckets, timezone offset)
- **Front-end:** plain HTML/CSS/JS, hand-built SVG charts, no framework, no build step
- **Fonts:** Vazirmatn and Geist, loaded from the app's own folder

### 💻 Headless snapshot

The same JSON the window consumes can be printed from a terminal:

```powershell
TokenLens.exe --report-json "range=7d"
TokenLens.exe --report-json "session=ses_...&range=all&family=true"
TokenLens.exe --report-json "from=2026-12-01&until=2026-12-31"
TokenLens.exe --version
```

Supported query parameters: `range` (`all`, `today`, `yesterday`, `24h`, `Nd`, `YYYY-MM-DD`, `DATE..DATE`), `from`, `until`, `session`, `family`, `project`, `model`, `provider`, `agent`, `tool`, `purpose`, `top`, `detail`, `daily`.

### ⚠️ Notes & limitations

- **Read-only by design** — TokenLens opens the OpenCode database read-only and makes no network requests.
- **Totals are OpenCode's own counters**; the category breakdown is derived from message and tool rows, and residual usage is an estimate by construction (anything that cannot be tied to a stored row is shown as failed or unattributed overhead).
- **Cost** shows what OpenCode stored on its messages and sessions; if OpenCode did not record a cost, TokenLens shows `$0.00`.
- **Schema** — tested against OpenCode's SQLite schema as of December 2026 (`project`, `session_v2`, `session_message`, `session_part`, plus legacy `session` and `message`). A future schema change may need a rebuild.
- **Windows only** — built with VS 2026 (MSVC 14.50) and Rust 1.100.1; rebuilding with a newer toolchain is fine.

### 🔎 Keywords

<div dir="ltr" style="text-align:left">

TokenLens · OpenCode token usage · OpenCode token counter · OpenCode dashboard · LLM token usage tracker · AI token analytics · per-tool token usage · prompt vs completion vs cache read · cache hit rate · token cost breakdown · session token usage · model and agent usage · local-first desktop app · read-only SQLite viewer · portable exe · Rust · Tauri 2 · Windows · open source

#opencode #token_usage #token_counter #llm_usage #ai_tokens #llm_cost #usage_analytics #developer_tools #rust #tauri #sqlite #windows #desktop_app #portable_app #local_first #privacy #offline #open_source #dashboard #analytics

</div>

---

<a id="فارسی"></a>

<div dir="rtl">

## فارسی

### 📖 TokenLens چیست؟

**TokenLens** یک برنامه‌ی رایگان، پرتابل و کاملاً آفلاین برای ویندوز است که مصرف توکن‌های **OpenCode** را نشان می‌دهد. OpenCode آمار مصرف را در یک دیتابیس SQLite محلی (فایل `opencode.db`) ذخیره می‌کند؛ TokenLens همین فایل را خودکار پیدا می‌کند، **فقط‌خواندنی** می‌خواند و از آن یک دفتر کامل مصرف می‌سازد: چقدر توکن مصرف شده، این توکن‌ها کجا خرج شده‌اند (فراخوانی ابزارها، پاسخ‌های متنی، فشرده‌سازی تاریخچه، فراخوانی‌های خطاخورده و هزینه‌ی نامشخص)، کدام مدل‌ها، ایجنت‌ها، سشن‌ها و پروژه‌ها آن‌ها را مصرف کرده‌اند و مصرف در طول روزها و ماه‌ها چطور تغییر کرده است.

با TokenLens در یک نگاه می‌بینید:

- **چقدر توکن مصرف شده** — کل توکن‌ها، Prompt / Completion / Uncached، سهم کش‌خوانده‌شده (cache read) و ترکیب دقیق ورودی، کش خوانده‌شده، کش نوشته‌شده، خروجی و استدلال.
- **توکن‌ها کجا خرج شده‌اند** — سهم ابزارها (مثل `shell`، `read` و `edit`)، پاسخ‌های متنی، فشرده‌سازی تاریخچه، فراخوانی‌های خطاخورده و هزینه‌ی نامشخص.
- **چه چیزی مصرف کرده** — به تفکیک مدل و ارائه‌دهنده (`provider/model/variant`)، ایجنت، سشن (با پنجره‌ی جزئیات هر سشن) و پروژه.
- **چه زمانی مصرف شده** — نمودار روزهای فعال و ستون‌های ماهانه، پرترین روز، اوج و میانگین مصرف.
- **آیا آمار درست است؟** — شمارنده‌های خود OpenCode با ردیف‌های پیام مقایسه می‌شود و هر اختلاف شفاف گزارش می‌شود.

برنامه به اینترنت وصل نمی‌شود، سروری اجرا نمی‌کند، تلمتری ندارد و در دیتابیس OpenCode هیچ چیزی نمی‌نویسد. با **Rust** و **Tauri 2** ساخته شده؛ رابط کاربری یک فایل HTML با نمودارهای SVG دست‌ساز و فونت‌های محلی است که داخل یک پنجره‌ی نیتیو نمایش داده می‌شود. کافی است فایل `TokenLens.exe` را دانلود و اجرا کنید؛ نه نصبی در کار است، نه دسترسی Administrator و نه سرویس پس‌زمینه. رابط کاربری دو زبانه است — فارسی (راست‌به‌چپ) و انگلیسی — با پوسته‌ی تیره و روشن.

### ✨ امکانات

- **🔎 بدون تنظیمات** — فایل `opencode.db` را خودکار روی سیستم پیدا می‌کند، فقط‌خواندنی باز می‌کند و گزارش را در یک لحظه می‌سازد.
- **🧭 کجا رفت؟** — هر توکن به یکی از این دسته‌ها نسبت داده می‌شود: **فراخوانی ابزارها**، **پاسخ‌های متنی**، **فشرده‌سازی تاریخچه**، **فراخوانی‌های خطاخورده** یا **هزینه‌ی نامشخص**؛ با نمای دونات، میله‌ای و لالی‌پاپ و جدول کامل مقصدها.
- **📊 خلاصه‌ی مصرف** — کل توکن‌ها، Prompt / Completion / Uncached، سهم کش‌خوانده‌شده و ترکیب دقیق ورودی، کش خوانده‌شده، کش نوشته‌شده، خروجی و استدلال.
- **💬 سشن‌ها** — نمودار پرترین سشن‌ها، جست‌وجو و پنجره‌ی جزئیات هر سشن به تفکیک ابزار، مدل، ایجنت و روز.
- **🤖 مدل‌ها و ایجنت‌ها** — مصرف به تفکیک `provider/model/variant` و ایجنت، همراه با سهم، تعداد فراخوانی و میانگین هر فراخوانی.
- **📁 پروژه‌ها** — مصرف گروه‌بندی‌شده بر اساس پروژه، همراه با تعداد سشن‌ها.
- **📅 روزانه و ماهانه** — نمودار روزهای فعال، ستون‌های ماهانه و پرترین روز، اوج و میانگین.
- **⚖️ کیفیت داده و تراز** — شمارنده‌های خود OpenCode را با ردیف‌های پیام مقایسه می‌کند و نشان می‌دهد هر اختلاف از کجا آمده است.
- **🎛 فیلترها و بازه‌ها** — همه، امروز، دیروز، ۲۴ ساعت، ۷/۳۰/۹۰ روز اخیر، بازه‌ی دلخواه از/تا، سشن (با خانواده‌اش)، پروژه، مدل، ارائه‌دهنده، ایجنت، ابزار و هدف؛ به‌روزرسانی خودکار و جزئیات فشرده/کامل.
- **🌐 دو زبانه و دو پوسته** — فارسی (راست‌به‌چپ) و انگلیسی، تیره و روشن.
- **📼 بسته‌بندی** — یک فایل `.exe` پرتابل (حدود ۶.۴ مگابایت)، بدون نصب‌کننده، بدون دسترسی Administrator و بدون سرویس پس‌زمینه.
- **💻 خروجی خط فرمان** — دستور `TokenLens.exe --report-json "range=7d"` همان JSON پنجره را چاپ می‌کند.

### ⬇️ دانلود و نصب

ساده‌ترین راه: فایل اجرایی داخل خود مخزن:

```
dist/TokenLens.exe
```

**یا دانلود بسته‌ی ریلیز** (برنامه + سورس کامل در یک زیپ):

[![Download](https://img.shields.io/badge/Download-TokenLens-v1.0.0-22c55e?style=for-the-badge&logo=github)](https://github.com/MohammadSQ2/tokenlens/releases/latest)

| فایل | توضیح |
| --- | --- |
| `TokenLens.exe` | فقط خود برنامه (حدود ۶.۴ مگابایت)؛ پرتابل و بدون نصب |
| `TokenLens-v1.0.0-windows-x64.zip` | سورس کامل + `dist/TokenLens.exe` داخل یک زیپ |

**پیش‌نیازها**

- ویندوز ۱۰ یا ۱۱ **۶۴ بیتی** (به دسترسی Administrator نیازی نیست)
- **WebView2 Runtime** (روی ویندوز ۱۱ و ویندوز ۱۰ به‌روز از قبل نصب است)
- یک نصب **OpenCode** با دیتابیس محلی‌اش (مثلاً `~/.local/share/opencode/opencode.db`)

### 🚀 شروع سریع

۱. فایل `TokenLens.exe` را دانلود کن (یا خودت از روی سورس بیلدش کن؛ پایین توضیح داده شده).  
۲. دوبار کلیک کن. TokenLens خودش `opencode.db` را پیدا می‌کند، می‌خواند و داشبورد را باز می‌کند — همین.  
۳. با دکمه‌های بازه (همه / امروز / ۷ روز اخیر / تاریخ دلخواه) یا جست‌وجوی سشن، گزارش را باریک‌تر کن.  
۴. روی **جزئیات** هر سشن کلیک کن تا پنجره‌ی آن با تفکیک ابزار، مدل و روز باز شود.  
۵. با دکمه‌ی **English** زبان را عوض کن و با دکمه‌ی خورشید/ماه پوسته را.

### 🛠 بیلد از روی سورس

**چیزهایی که لازم داری**

| نیاز | توضیح |
| --- | --- |
| Rust (نسخه‌ی stable، `x86_64-pc-windows-msvc`) | از https://rustup.rs نصب کن |
| Visual Studio Build Tools با workload **C++** (MSVC و Windows SDK) | Community یا Enterprise 2022/2026 هر دو کار می‌کنند |
| WebView2 Runtime | روی ویندوز ۱۰/۱۱ از قبل هست |

به Node.js و `tauri-cli` نیازی نیست؛ رابط کاربری HTML/CSS/JS ساده است و زمان کامپایل داخل خود exe قرار می‌گیرد.

**دستور بیلد**

<div dir="ltr" style="text-align:left">

```powershell
cd src-tauri
cargo build --release
```

</div>

یا اگر نمی‌خواهی مسیرها را دستی بزنی:

<div dir="ltr" style="text-align:left">

```powershell
cmd /c build.cmd
```

</div>

خروجی `src-tauri\target\release\tokenlens.exe` است (و با `build.cmd` یک کپی هم در `dist\TokenLens.exe` گذاشته می‌شود). بیلد اول چند دقیقه طول می‌کشد چون crateها دانلود می‌شوند، ولی بیلدهای بعدی چند ثانیه‌ای هستند.

### 🔍 برنامه چطور کار می‌کند؟

۱. **پیدا کردن دیتابیس** — TokenLens مسیرهای شناخته‌شده را به ترتیب بررسی می‌کند: `--db PATH`، `OPENCODE_TOKEN_LEDGER_DB`، `OPENCODE_DATA_DIR`، `XDG_DATA_HOME`، `~/.local/share/opencode/opencode.db`، `%LOCALAPPDATA%\opencode`، `%APPDATA%\opencode` و پوشه‌های نصب دیگر (`~/.opencode`، `%LOCALAPPDATA%\Programs\opencode`، `%PROGRAMDATA%\opencode` و …). یک مسیر فقط وقتی قبول می‌شود که با SQLite باز شود و جدول سشن‌های OpenCode را داشته باشد. اگر چیزی پیدا نشد، پروفایل کاربر و ریشه‌های نصب رایج را (محدود و زمان‌دار) اسکن می‌کند و بزرگ‌ترین/تازه‌ترین `opencode.db` معتبر را برمی‌دارد.
۲. **یک بار خواندن، فقط‌خواندنی** — دیتابیس با `SQLITE_OPEN_READ_ONLY` و داخل یک تراکنش خواندنی باز می‌شود: `project`، `session_v2`، `session` قدیمی، `session_message` (ردیف‌های assistant و compaction)، `message` قدیمی و `session_part` (فراخوانی ابزارها). هیچ چیزی در دیتابیس نوشته نمی‌شود.
۳. **نسبت‌دادن هر توکن** — جمع کل از شمارنده‌های رسمی سشن‌های OpenCode می‌آید. ردیف‌های ذخیره‌شده به هر ابزار به نسبت تعداد فراخوانی، به فشرده‌سازی تاریخچه، به فراخوانی‌های خطاخورده (`finish = error`) یا به پاسخ‌های متنی نسبت داده می‌شوند. هر چیزی که از شمارنده‌ی سشن باقی بماند به‌عنوان مصرف **باقی‌مانده** محاسبه می‌شود: اگر ردیف assistant بدون توکنی باشد به آن (به‌عنوان فراخوانی خطاخورده) می‌چسبد، وگرنه به‌عنوان **هزینه‌ی نامشخص** گزارش می‌شود. یک بررسی تراز هم تأیید می‌کند جمع دفتر با جمع سشن‌ها برابر است.
۴. **رسم در همان‌جا** — صفحه برای `/api/report` و `/api/ping` درخواست می‌دهد؛ یک پل نازک این درخواست‌ها را به دستورهای Rust یعنی `report` و `ping` می‌رساند و JSON را برمی‌گرداند. همه‌ی نمودارها SVG دست‌سازن؛ بدون کتابخانه‌ی نمودار و بدون فریم‌ورک.

**گزارش چه چیزهایی را می‌شمارد**

| دسته | معنی |
| --- | --- |
| فراخوانی ابزارها | مصرف نوبت‌هایی که ابزاری از OpenCode اجرا کرده‌اند، تقسیم‌شده بین ابزارها به نسبت تعداد فراخوانی |
| پاسخ‌های متنی | پاسخ‌هایی که ابزاری اجرا نکرده‌اند |
| فشرده‌سازی تاریخچه | نوبت‌های خلاصه‌سازی سشن (`compaction`) |
| فراخوانی‌های خطاخورده | نوبت‌های پایان‌یافته با خطا یا لغو، به‌اضافه‌ی ردیف‌های بدون توکنی که مصرف باقی‌مانده را حمل می‌کنند |
| هزینه‌ی نامشخص | توکن‌های باقی‌مانده‌ای که ردیف خطاداری برای چسبیدن به آن وجود ندارد |

### 🗂 ساختار پروژه

```text
tokenlens/
├─ ui/
│  ├─ index.html          # کل رابط کاربری (HTML + CSS + JS) + پل fetch به Tauri invoke
│  └─ fonts/              # وزیرمتن و گایست (محلی)
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs          # دستورهای Tauri: report(query)، ping()؛ حالت --report-json
│  │  ├─ options.rs       # تبدیل query string به تنظیمات و پارس تاریخ/ساعت محلی
│  │  ├─ ledger.rs        # پیدا کردن دیتابیس، خواندن فقط‌خواندنی، تطبیق باقی‌مانده‌ها
│  │  └─ view.rs          # فیلتر و تجمیع و ساخت JSON نهایی
│  ├─ capabilities/       # فایل capability برای Tauri v2
│  ├─ icons/              # آیکن برنامه
│  ├─ build.rs
│  ├─ Cargo.toml / Cargo.lock
│  └─ tauri.conf.json     # پنجره، اطلاعات محصول، frontendDist
├─ dist/TokenLens.exe     # فایل اجرایی آماده‌ی پرتابل
├─ docs/                  # وب‌سایت، تصاویر، آیکن، robots، sitemap
├─ build.cmd              # اسکریپت بیلد ریلیز
├─ LICENSE                # MIT
└─ README.md
```

### 📦 فناوری‌های استفاده‌شده

- **هسته:** Rust 2021، Tauri 2.13 (پنجره‌ی WebView2، IPC سراسری)
- **ذخیره‌سازی:** `rusqlite` 0.31 (SQLite داخلی، اتصال فقط‌خواندنی)
- **زمان:** `chrono` (تاریخ محلی، باکت روز/ماه، اختلاف منطقه‌ی زمانی)
- **رابط کاربری:** HTML/CSS/JS ساده، نمودارهای SVG دست‌ساز، بدون فریم‌ورک و بدون مرحله‌ی بیلد
- **فونت‌ها:** وزیرمتن و گایست، از پوشه‌ی محلی خود برنامه

### 💻 خروجی خط فرمان

همان JSONی که پنجره مصرف می‌کند را می‌شود از ترمینال هم گرفت:

<div dir="ltr" style="text-align:left">

```powershell
TokenLens.exe --report-json "range=7d"
TokenLens.exe --report-json "session=ses_...&range=all&family=true"
TokenLens.exe --report-json "from=2026-12-01&until=2026-12-31"
TokenLens.exe --version
```

</div>

پارامترهای پشتیبانی‌شده: `range` (`all`، `today`، `yesterday`، `24h`، `Nd`، `YYYY-MM-DD`، `DATE..DATE`)، `from`، `until`، `session`، `family`، `project`، `model`، `provider`، `agent`، `tool`، `purpose`، `top`، `detail`، `daily`.

### ⚠️ نکته‌ها و محدودیت‌ها

- **فقط‌خواندنی** — TokenLens دیتابیس OpenCode را فقط‌خواندنی باز می‌کند و هیچ درخواست شبکه‌ای ندارد.
- **جمع کل از شمارنده‌های خود OpenCode** می‌آید؛ تفکیک دسته‌ها از روی ردیف‌های پیام و ابزار ساخته می‌شود و مصرف باقی‌مانده بنا به ماهیتش تخمینی است (هر چیزی که به ردیف ذخیره‌شده‌ای وصل نشود، به‌صورت خطاخورده یا هزینه‌ی نامشخص نشان داده می‌شود).
- **هزینه** همان چیزی است که OpenCode روی پیام‌ها و سشن‌ها ذخیره کرده؛ اگر OpenCode هزینه‌ای ثبت نکرده باشد، TokenLens `$0.00` نشان می‌دهد.
- **ساختار دیتابیس** — با ساختار SQLite مربوط به OpenCode تا دسامبر ۲۰۲۶ تست شده (`project`، `session_v2`، `session_message`، `session_part` و همچنین `session` و `message` قدیمی). اگر ساختار در نسخه‌های بعدی عوض شود، بیلد دوباره لازم است.
- **فقط ویندوز** — با VS 2026 (MSVC 14.50) و Rust 1.100.1 ساخته شده؛ با ابزار جدیدتر هم راحت بیلد می‌شود.

### 🔎 کلمات کلیدی

<div dir="ltr" style="text-align:left">

TokenLens · مصرف توکن OpenCode · شمارنده توکن · داشبورد OpenCode · دفتر توکن · ردیابی مصرف LLM · تفکیک مصرف ابزارها · کش خوانده‌شده · نرخ کش · مصرف هر مدل و ایجنت · گزارش سشن‌ها · برنامه‌ی دسکتاپ آفلاین · نمایشگر SQLite فقط‌خواندنی · فایل اجرایی پرتابل · Rust · Tauri 2 · ویندوز · متن‌باز

#opencode #token_usage #token_counter #llm_usage #ai_tokens #llm_cost #usage_analytics #developer_tools #rust #tauri #sqlite #windows #desktop_app #portable_app #local_first #privacy #offline #open_source #dashboard #analytics #اوپن_سورس #مصرف_توکن #برنامه_دسکتاپ

</div>

</div>

---

<div align="center">

Made with 🦀 Rust + 🧩 Tauri · UI in plain HTML/CSS/SVG · all data stays on your machine.

</div>
