// tokenlens — read-only OpenCode ledger loader (port of token-ledger lib/ledger.mjs loadLedger)
// Runtime: Rust 2021 + rusqlite (bundled SQLite). Never writes to the OpenCode database.

use crate::options::AppError;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const VERSION: &str = "1.0.0";
pub const SCHEMA: &str = "token-ledger.v1";

// ── numbers ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tokens {
    pub input: i64,
    pub output: i64,
    pub reasoning: i64,
    pub cache_read: i64,
    pub cache_write: i64,
}

impl Tokens {
    pub fn empty() -> Self {
        Self::default()
    }
    pub fn get(&self, b: usize) -> i64 {
        match b {
            0 => self.input,
            1 => self.output,
            2 => self.reasoning,
            3 => self.cache_read,
            _ => self.cache_write,
        }
    }
    pub fn set(&mut self, b: usize, v: i64) {
        match b {
            0 => self.input = v,
            1 => self.output = v,
            2 => self.reasoning = v,
            3 => self.cache_read = v,
            _ => self.cache_write = v,
        }
    }
    pub fn add(&mut self, o: &Tokens) {
        self.input += o.input;
        self.output += o.output;
        self.reasoning += o.reasoning;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
    }
    pub fn total(&self) -> i64 {
        self.input + self.output + self.reasoning + self.cache_read + self.cache_write
    }
    pub fn clone_clamped(&self) -> Tokens {
        Tokens {
            input: self.input.max(0),
            output: self.output.max(0),
            reasoning: self.reasoning.max(0),
            cache_read: self.cache_read.max(0),
            cache_write: self.cache_write.max(0),
        }
    }
}

/// JS Math.round: halves round toward +Infinity, not away from zero.
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

pub fn round_cost(v: f64) -> f64 {
    let n = if v.is_finite() { v } else { 0.0 };
    js_round(n * 1e9) / 1e9
}

pub fn nonneg_int(v: f64) -> i64 {
    let n = if v.is_finite() { v } else { 0.0 };
    let r = js_round(n);
    if r > 0.0 {
        r as i64
    } else {
        0
    }
}

fn fmt_js_num(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{}", f)
    }
}

// ── SQLite value helpers (JS Number()/String()/truthiness semantics) ─────────

#[derive(Clone, Debug)]
pub enum Val {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Val {
    fn from_ref(v: ValueRef) -> Val {
        match v {
            ValueRef::Null => Val::Null,
            ValueRef::Integer(i) => Val::Int(i),
            ValueRef::Real(f) => Val::Real(f),
            ValueRef::Text(t) => Val::Text(String::from_utf8_lossy(t).into_owned()),
            ValueRef::Blob(b) => Val::Blob(b.to_vec()),
        }
    }
    /// JS num(v): Number(v), NaN -> 0.
    pub fn num(&self) -> f64 {
        match self {
            Val::Null => 0.0,
            Val::Int(i) => *i as f64,
            Val::Real(f) => {
                if f.is_finite() {
                    *f
                } else {
                    0.0
                }
            }
            Val::Text(t) => {
                let t = t.trim();
                if t.is_empty() {
                    0.0
                } else {
                    match t.parse::<f64>() {
                        Ok(n) if n.is_finite() => n,
                        _ => 0.0,
                    }
                }
            }
            Val::Blob(_) => 0.0,
        }
    }
    /// JS String(v) for non-null; None for SQL NULL.
    pub fn str_opt(&self) -> Option<String> {
        match self {
            Val::Null => None,
            Val::Int(i) => Some(i.to_string()),
            Val::Real(f) => Some(fmt_js_num(*f)),
            Val::Text(t) => Some(t.clone()),
            Val::Blob(_) => None,
        }
    }
    /// JS truthiness.
    pub fn truthy(&self) -> bool {
        match self {
            Val::Null => false,
            Val::Int(i) => *i != 0,
            Val::Real(f) => *f != 0.0 && !f.is_nan(),
            Val::Text(t) => !t.is_empty(),
            Val::Blob(b) => !b.is_empty(),
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Val::Null)
    }
}

pub fn query_vals(conn: &Connection, sql: &str) -> Vec<Vec<Val>> {
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare(sql) else {
        return out;
    };
    let Ok(mut rows) = stmt.query([]) else {
        return out;
    };
    loop {
        match rows.next() {
            Ok(Some(row)) => {
                let n = row.as_ref().column_count();
                let mut vals = Vec::with_capacity(n);
                let mut ok = true;
                for i in 0..n {
                    match row.get_ref(i) {
                        Ok(v) => vals.push(Val::from_ref(v)),
                        Err(_) => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    out.push(vals);
                }
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }
    out
}

fn table_set(conn: &Connection) -> HashSet<String> {
    let mut set = HashSet::new();
    for vals in query_vals(conn, "SELECT name FROM sqlite_master WHERE type='table'") {
        if let Some(Some(name)) = vals.first().map(|v| v.str_opt()) {
            set.insert(name);
        }
    }
    set
}

// ── database discovery ───────────────────────────────────────────────────────

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn home_dir() -> PathBuf {
    env_path("USERPROFILE")
        .or_else(|| env_path("HOME"))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn abs_path(p: &Path) -> String {
    std::path::absolute(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn is_valid_opencode_db(path: &Path) -> bool {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(path, flags) else {
        return false;
    };
    let tables = table_set(&conn);
    tables.contains("session") || tables.contains("session_v2") || tables.contains("session_message")
}

/// Direct candidates in the original order, then extra known install locations.
fn direct_candidates(explicit: Option<&str>) -> Vec<String> {
    let home = home_dir();
    let mut out: Vec<String> = Vec::new();
    let push = |p: PathBuf, out: &mut Vec<String>| {
        let s = p.to_string_lossy().into_owned();
        if !s.is_empty() && !out.iter().any(|c| c == &s) {
            out.push(s);
        }
    };
    if let Some(e) = explicit {
        if !e.is_empty() {
            push(PathBuf::from(e), &mut out);
        }
    }
    if let Some(p) = env_path("OPENCODE_TOKEN_LEDGER_DB") {
        push(p, &mut out);
    }
    if let Some(dir) = env_path("OPENCODE_DATA_DIR") {
        push(dir.join("opencode.db"), &mut out);
    }
    if let Some(dir) = env_path("XDG_DATA_HOME") {
        push(dir.join("opencode").join("opencode.db"), &mut out);
    }
    push(home.join(".local").join("share").join("opencode").join("opencode.db"), &mut out);
    if let Some(dir) = env_path("LOCALAPPDATA") {
        push(dir.join("opencode").join("opencode.db"), &mut out);
    }
    if let Some(dir) = env_path("APPDATA") {
        push(dir.join("opencode").join("opencode.db"), &mut out);
    }
    // extended discovery candidates
    if let Some(p) = env_path("OPENCODE_DB") {
        push(p, &mut out);
    }
    if let Some(p) = env_path("OPENCODE_DATABASE_PATH") {
        push(p, &mut out);
    }
    push(home.join(".opencode").join("opencode.db"), &mut out);
    push(home.join(".config").join("opencode").join("opencode.db"), &mut out);
    push(home.join(".opencode").join("data").join("opencode.db"), &mut out);
    if let Some(dir) = env_path("LOCALAPPDATA") {
        push(dir.join("opencode").join("data").join("opencode.db"), &mut out);
        push(dir.join("Programs").join("opencode").join("opencode.db"), &mut out);
        push(dir.join("Programs").join("OpenCode").join("opencode.db"), &mut out);
        push(dir.join("Programs").join("opencode").join("data").join("opencode.db"), &mut out);
    }
    if let Some(dir) = env_path("APPDATA") {
        push(dir.join("opencode").join("data").join("opencode.db"), &mut out);
        push(dir.join("OpenCode").join("opencode.db"), &mut out);
    }
    if let Some(dir) = env_path("PROGRAMDATA") {
        push(dir.join("opencode").join("opencode.db"), &mut out);
    }
    out
}

fn scan_for_db(root: &Path, max_depth: u32, deadline: Instant, found: &mut Vec<(PathBuf, u64, SystemTime)>) {
    if Instant::now() > deadline {
        return;
    }
    let skip: &[&str] = &[
        "node_modules",
        "target",
        ".git",
        "Temp",
        "tmp",
        "Windows",
        "AppData",
        "Microsoft",
        "Packages",
        "Google",
        "Mozilla",
        "$Recycle.Bin",
        "System Volume Information",
        "Application Data",
        "Local Settings",
        "My Documents",
        "NetHood",
        "PrintHood",
        "Recent",
        "SendTo",
        "Start Menu",
        "Templates",
        "Cookies",
        "cache",
        "Cache",
        "Caches",
    ];
    fn walk(dir: &Path, depth: u32, deadline: Instant, skip: &[&str], found: &mut Vec<(PathBuf, u64, SystemTime)>) {
        if Instant::now() > deadline {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut subdirs: Vec<PathBuf> = Vec::new();
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let p = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                if name.eq_ignore_ascii_case("opencode.db") && is_valid_opencode_db(&p) {
                    let meta = entry.metadata().ok();
                    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    let mtime = meta
                        .and_then(|m| m.modified().ok())
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    found.push((p, size, mtime));
                }
            } else if ft.is_dir() && depth > 0 {
                if skip.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                    continue;
                }
                // skip junctions/symlinks to avoid cycles
                if entry.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
                    continue;
                }
                subdirs.push(p);
            }
        }
        for d in subdirs {
            if Instant::now() > deadline {
                return;
            }
            walk(&d, depth - 1, deadline, skip, found);
        }
    }
    walk(root, max_depth, deadline, skip, found);
}

pub fn resolve_db_path(explicit: Option<&str>) -> String {
    let candidates = direct_candidates(explicit);
    let mut first_existing: Option<String> = None;
    for c in &candidates {
        let p = Path::new(c);
        if p.is_file() {
            if is_valid_opencode_db(p) {
                return abs_path(p);
            }
            if first_existing.is_none() {
                first_existing = Some(abs_path(p));
            }
        }
    }
    if let Some(hit) = first_existing {
        return hit;
    }

    // Nothing at the known locations: scan the disk for a valid opencode.db.
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut found: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let home = home_dir();
    scan_for_db(&home, 4, deadline, &mut found);
    if let Some(dir) = env_path("LOCALAPPDATA") {
        scan_for_db(&dir.join("Programs"), 3, deadline, &mut found);
        scan_for_db(&dir.join("opencode"), 2, deadline, &mut found);
    }
    if let Some(dir) = env_path("APPDATA") {
        scan_for_db(&dir.join("opencode"), 2, deadline, &mut found);
        scan_for_db(&dir.join("OpenCode"), 2, deadline, &mut found);
    }
    if let Some(dir) = env_path("PROGRAMDATA") {
        scan_for_db(&dir.join("opencode"), 2, deadline, &mut found);
    }
    if let Some(dir) = env::current_dir().ok() {
        scan_for_db(&dir, 3, deadline, &mut found);
    }
    if !found.is_empty() {
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
        return abs_path(&found[0].0);
    }

    let fallback = candidates
        .first()
        .cloned()
        .unwrap_or_else(|| home.join(".local").join("share").join("opencode").join("opencode.db").to_string_lossy().into_owned());
    abs_path(Path::new(&fallback))
}

// ── data model ───────────────────────────────────────────────────────────────

const BUCKETS: [&str; 5] = ["input", "output", "reasoning", "cacheRead", "cacheWrite"];

#[derive(Clone, Debug)]
pub struct Model {
    pub id: Option<String>,
    pub provider_id: Option<String>,
    pub variant: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: Option<String>,
    pub worktree: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub source: String,
    pub title: String,
    pub project_id: Option<String>,
    pub project_label: String,
    pub parent_id: Option<String>,
    pub agent: String,
    pub model: Model,
    pub tokens: Tokens,
    pub cost: f64,
    pub time_created: f64,
    pub time_updated: f64,
    pub directory: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub key: String,
    pub session_id: String,
    pub source: String,
    pub kind: String,
    pub time: f64,
    pub agent: String,
    pub model_id: String,
    pub provider_id: String,
    pub variant: Option<String>,
    pub finish: Option<String>,
    pub stored: bool,
    pub synthetic: bool,
    pub purpose_override: Option<String>,
    pub tokens: Tokens,
    pub cost: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub sessions_total: i64,
    pub v2_sessions: i64,
    pub legacy_sessions: i64,
    pub stored_rows: i64,
    pub stored_assistant_rows: i64,
    pub stored_compaction_rows: i64,
    pub legacy_stored_rows: i64,
    pub tokenless_rows: i64,
    pub tokenless_error_rows: i64,
    pub residual_rows: i64,
    pub failed_residual_rows: i64,
    pub unattributed_residual_rows: i64,
    pub residual_tokens: Tokens,
    pub residual_token_total: i64,
    pub residual_cost: f64,
    pub tool_parts_total: i64,
    pub tool_parts_without_tokens: i64,
    pub orphan_message_rows: i64,
}

pub struct Ledger {
    pub schema: String,
    pub version: String,
    pub db_path: String,
    pub db_size: u64,
    pub as_of: f64,
    pub timezone: String,
    pub offset_minutes: i32,
    pub sessions: Vec<Session>,
    pub session_index: HashMap<String, usize>,
    pub messages: Vec<Message>,
    pub tools_by_message: HashMap<String, Vec<(String, i64)>>,
    pub stats: Stats,
    pub aggregate_totals: Tokens,
    pub ledger_totals: Tokens,
    pub aggregate_cost: f64,
    pub ledger_cost: f64,
    pub balanced: bool,
    pub warnings: Vec<String>,
    pub first_record_time: f64,
    pub last_record_time: f64,
}

fn project_label(project_id: Option<&str>, projects: &HashMap<String, Project>) -> String {
    let Some(pid) = project_id else {
        return "unknown".to_string();
    };
    if pid.is_empty() {
        return "unknown".to_string();
    }
    if let Some(p) = projects.get(pid) {
        if let Some(name) = &p.name {
            if !name.is_empty() {
                return name.clone();
            }
        }
        if let Some(wt) = &p.worktree {
            if !wt.is_empty() {
                let w = wt.trim_end_matches(|c| c == '\\' || c == '/');
                let base = w
                    .split(|c| c == '\\' || c == '/')
                    .filter(|s| !s.is_empty())
                    .last()
                    .unwrap_or("");
                return if base.is_empty() { "global".to_string() } else { base.to_string() };
            }
        }
        return if p.id.is_empty() { "unknown".to_string() } else { p.id.clone() };
    }
    pid.to_string()
}

fn clean_opt(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            if s.trim().is_empty() {
                None
            } else {
                Some(s.clone())
            }
        }
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn base_model() -> Model {
    Model { id: Some("unknown".to_string()), provider_id: Some("unknown".to_string()), variant: None }
}

fn normalize_model(raw: &Val, base: &Model) -> Model {
    let parsed: Option<Value> = match raw {
        Val::Text(s) => serde_json::from_str::<Value>(s).ok(),
        _ => None,
    };
    let Some(Value::Object(m)) = parsed else {
        return base.clone();
    };
    let pick = |keys: &[&str]| -> Value {
        for k in keys {
            if let Some(v) = m.get(*k) {
                if !v.is_null() {
                    return v.clone();
                }
            }
        }
        Value::Null
    };
    let base_id = Value::String(base.id.clone().unwrap_or_else(|| "unknown".to_string()));
    let base_prov = Value::String(base.provider_id.clone().unwrap_or_else(|| "unknown".to_string()));
    let base_var = match &base.variant {
        Some(v) => Value::String(v.clone()),
        None => Value::Null,
    };
    let mut id_v = pick(&["id", "modelID", "modelId"]);
    if id_v.is_null() {
        id_v = base_id;
    }
    let mut prov_v = pick(&["providerID", "providerId", "provider_id"]);
    if prov_v.is_null() {
        prov_v = base_prov;
    }
    let mut var_v = pick(&["variant"]);
    if var_v.is_null() {
        var_v = base_var;
    }
    let got = Model { id: clean_opt(&id_v), provider_id: clean_opt(&prov_v), variant: clean_opt(&var_v) };
    if got.id.is_some() || got.provider_id.is_some() {
        got
    } else {
        Model {
            id: Some(base.id.clone().unwrap_or_else(|| "unknown".to_string())),
            provider_id: Some(base.provider_id.clone().unwrap_or_else(|| "unknown".to_string())),
            variant: base.variant.clone(),
        }
    }
}

// ── load ─────────────────────────────────────────────────────────────────────

const SESSION_SQL_V2: &str = "SELECT id, project_id, parent_id, title, directory, cost, \
    tokens_input, tokens_output, tokens_reasoning, tokens_cache_read, tokens_cache_write, \
    agent, model, time_created, time_updated FROM session_v2";
const SESSION_SQL_LEGACY: &str = "SELECT id, project_id, parent_id, title, directory, cost, \
    tokens_input, tokens_output, tokens_reasoning, tokens_cache_read, tokens_cache_write, \
    agent, model, time_created, time_updated FROM session";
const MSG_SQL_V2: &str = "SELECT id, session_id, type, time_created, \
    json_extract(data,'$.time.created') AS data_time, \
    json_extract(data,'$.tokens.input') AS input, \
    json_extract(data,'$.tokens.output') AS output, \
    json_extract(data,'$.tokens.reasoning') AS reasoning, \
    json_extract(data,'$.tokens.cache.read') AS cache_read, \
    json_extract(data,'$.tokens.cache.write') AS cache_write, \
    json_extract(data,'$.tokens') IS NOT NULL AS has_tokens, \
    json_extract(data,'$.cost') AS cost, \
    json_extract(data,'$.agent') AS agent, \
    json_extract(data,'$.model.id') AS model_id, \
    json_extract(data,'$.model.providerID') AS provider_id, \
    json_extract(data,'$.model.variant') AS variant, \
    json_extract(data,'$.finish') AS finish \
    FROM session_message WHERE type IN ('assistant','compaction')";
const MSG_SQL_LEGACY: &str = "SELECT id, session_id, time_created, \
    json_extract(data,'$.time.created') AS data_time, \
    json_extract(data,'$.role') AS role, \
    json_extract(data,'$.tokens.input') AS input, \
    json_extract(data,'$.tokens.output') AS output, \
    json_extract(data,'$.tokens.reasoning') AS reasoning, \
    json_extract(data,'$.tokens.cache.read') AS cache_read, \
    json_extract(data,'$.tokens.cache.write') AS cache_write, \
    json_extract(data,'$.tokens') IS NOT NULL AS has_tokens, \
    json_extract(data,'$.cost') AS cost, \
    json_extract(data,'$.agent') AS agent, \
    json_extract(data,'$.modelID') AS model_id, \
    json_extract(data,'$.providerID') AS provider_id, \
    json_extract(data,'$.variant') AS variant, \
    json_extract(data,'$.finish') AS finish \
    FROM message";

#[allow(clippy::too_many_arguments)]
fn add_session(
    vals: &[Val],
    source: &str,
    projects: &HashMap<String, Project>,
    sessions: &mut Vec<Session>,
    session_index: &mut HashMap<String, usize>,
    first_record_time: &mut f64,
    last_record_time: &mut f64,
) {
    if !vals[0].truthy() {
        return;
    }
    let id = vals[0].str_opt().unwrap_or_default();
    if session_index.contains_key(&id) {
        return;
    }
    let title = match vals[3].str_opt() {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "(untitled)".to_string(),
    };
    let project_id = if vals[1].is_null() { None } else { Some(vals[1].str_opt().unwrap_or_default()) };
    let model = normalize_model(&vals[12], &base_model());
    let time_created = vals[13].num();
    let mut time_updated = vals[14].num();
    if time_updated == 0.0 {
        time_updated = time_created;
    }
    let label = project_label(project_id.as_deref(), projects);
    let parent_id = if vals[2].is_null() { None } else { Some(vals[2].str_opt().unwrap_or_default()) };
    let agent = if vals[11].truthy() { vals[11].str_opt().unwrap_or_else(|| "unknown".to_string()) } else { "unknown".to_string() };
    let tokens = Tokens {
        input: nonneg_int(vals[6].num()),
        output: nonneg_int(vals[7].num()),
        reasoning: nonneg_int(vals[8].num()),
        cache_read: nonneg_int(vals[9].num()),
        cache_write: nonneg_int(vals[10].num()),
    };
    let cost = vals[5].num();
    let directory = if vals[4].truthy() { vals[4].str_opt() } else { None };
    let idx = sessions.len();
    sessions.push(Session {
        id: id.clone(),
        source: source.to_string(),
        title,
        project_id,
        project_label: label,
        parent_id,
        agent,
        model,
        tokens,
        cost,
        time_created,
        time_updated,
        directory,
    });
    session_index.insert(id, idx);
    if time_created > 0.0 && time_created < *first_record_time {
        *first_record_time = time_created;
    }
    if time_updated > *last_record_time {
        *last_record_time = time_updated;
    }
}

#[allow(clippy::too_many_arguments)]
fn ingest_message(
    vals: &[Val],
    is_v2: bool,
    sessions: &[Session],
    session_index: &HashMap<String, usize>,
    stored: &mut Vec<Message>,
    tokenless: &mut Vec<Message>,
    orphan_message_rows: &mut i64,
) {
    let (time_created, data_time);
    let kind: &str;
    if is_v2 {
        if vals[2].str_opt().as_deref() == Some("compaction") {
            kind = "compaction";
        } else {
            kind = "assistant";
        }
        time_created = vals[3].num();
        data_time = vals[4].num();
    } else {
        let role = vals[4].str_opt().unwrap_or_default();
        if role != "assistant" {
            return;
        }
        kind = "assistant";
        time_created = vals[2].num();
        data_time = vals[3].num();
    }
    let sid = vals[1].str_opt().unwrap_or_default();
    let Some(&si) = session_index.get(&sid) else {
        *orphan_message_rows += 1;
        return;
    };
    let sess = &sessions[si];
    let source = if is_v2 { "v2" } else { "legacy" };
    let id = vals[0].str_opt().unwrap_or_default();
    let mut time = time_created;
    if time == 0.0 {
        time = data_time;
    }
    if time == 0.0 {
        time = sess.time_created;
    }
    let agent = if vals[12].truthy() { vals[12].str_opt().unwrap_or_default() } else { sess.agent.clone() };
    let pick_model_field = |v: &Val, fallback: Option<&String>| -> String {
        let mut s = String::new();
        if !v.is_null() {
            let raw = v.str_opt().unwrap_or_default();
            if !raw.trim().is_empty() {
                let _ = s;
                s = raw;
            }
        }
        if s.is_empty() {
            s = fallback.cloned().unwrap_or_default();
        }
        if s.is_empty() {
            "unknown".to_string()
        } else {
            s
        }
    };
    let model_id = pick_model_field(&vals[13], sess.model.id.as_ref());
    let provider_id = pick_model_field(&vals[14], sess.model.provider_id.as_ref());
    let raw_variant = if !vals[15].is_null() {
        let s = vals[15].str_opt().unwrap_or_default();
        if !s.trim().is_empty() {
            Some(s)
        } else {
            None
        }
    } else {
        None
    };
    let variant = raw_variant.or_else(|| sess.model.variant.clone()).filter(|s| !s.is_empty());
    let finish = if vals[16].truthy() { vals[16].str_opt() } else { None };
    let base = Message {
        id: id.clone(),
        key: format!("{}:{}", source, id),
        session_id: sid,
        source: source.to_string(),
        kind: kind.to_string(),
        time,
        agent,
        model_id,
        provider_id,
        variant,
        finish,
        stored: true,
        synthetic: false,
        purpose_override: None,
        tokens: Tokens::empty(),
        cost: vals[11].num(),
    };
    if vals[10].num() == 1.0 {
        let mut m = base;
        m.tokens = Tokens {
            input: nonneg_int(vals[5].num()),
            output: nonneg_int(vals[6].num()),
            reasoning: nonneg_int(vals[7].num()),
            cache_read: nonneg_int(vals[8].num()),
            cache_write: nonneg_int(vals[9].num()),
        };
        stored.push(m);
    } else {
        let mut m = base;
        m.stored = false;
        tokenless.push(m);
    }
}

pub fn load_ledger(db_path: Option<&str>) -> Result<Ledger, AppError> {
    let resolved = resolve_db_path(db_path);
    let path = Path::new(&resolved);
    if !path.exists() {
        return Err(AppError::other(format!("OpenCode database not found: {}", resolved)));
    }
    let db_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)
        .map_err(|e| AppError::other(format!("{}", e)))?;
    let _ = conn.busy_timeout(Duration::from_millis(5000));
    let _ = conn.execute_batch("BEGIN");

    let tables = table_set(&conn);

    // projects
    let mut projects: HashMap<String, Project> = HashMap::new();
    if tables.contains("project") {
        for vals in query_vals(&conn, "SELECT id, name, worktree FROM project") {
            if vals.len() < 3 {
                continue;
            }
            let id = vals[0].str_opt().unwrap_or_default();
            let name = if vals[1].truthy() { vals[1].str_opt().map(|s| s.trim().to_string()) } else { None };
            let worktree = if vals[2].truthy() { vals[2].str_opt() } else { None };
            projects.insert(id.clone(), Project { id, name, worktree });
        }
    }

    let mut sessions: Vec<Session> = Vec::new();
    let mut session_index: HashMap<String, usize> = HashMap::new();
    let mut first_record_time = f64::INFINITY;
    let mut last_record_time = 0.0f64;
    let mut v2_sessions: i64 = 0;
    let mut legacy_sessions: i64 = 0;

    if tables.contains("session_v2") {
        for vals in query_vals(&conn, SESSION_SQL_V2) {
            if vals.len() >= 15 {
                add_session(
                    &vals,
                    "v2",
                    &projects,
                    &mut sessions,
                    &mut session_index,
                    &mut first_record_time,
                    &mut last_record_time,
                );
            }
        }
    }
    for s in &sessions {
        if s.source == "v2" {
            v2_sessions += 1;
        } else {
            legacy_sessions += 1;
        }
    }
    if tables.contains("session") {
        for vals in query_vals(&conn, SESSION_SQL_LEGACY) {
            if vals.len() >= 15 {
                add_session(
                    &vals,
                    "legacy",
                    &projects,
                    &mut sessions,
                    &mut session_index,
                    &mut first_record_time,
                    &mut last_record_time,
                );
            }
        }
        legacy_sessions = sessions.len() as i64 - v2_sessions;
    }

    // stored token-bearing message rows + tokenless assistant rows
    let mut stored: Vec<Message> = Vec::new();
    let mut tokenless: Vec<Message> = Vec::new();
    let mut orphan_message_rows: i64 = 0;

    if tables.contains("session_message") {
        for vals in query_vals(&conn, MSG_SQL_V2) {
            if vals.len() >= 17 {
                ingest_message(
                    &vals,
                    true,
                    &sessions,
                    &session_index,
                    &mut stored,
                    &mut tokenless,
                    &mut orphan_message_rows,
                );
            }
        }
    }
    if tables.contains("message") {
        for vals in query_vals(&conn, MSG_SQL_LEGACY) {
            if vals.len() >= 17 {
                ingest_message(
                    &vals,
                    false,
                    &sessions,
                    &session_index,
                    &mut stored,
                    &mut tokenless,
                    &mut orphan_message_rows,
                );
            }
        }
    }

    // tool parts: message_id -> {toolName: callCount}
    let mut tool_parts_total: i64 = 0;
    let mut tool_parts_without_tokens: i64 = 0;
    let mut tools_tmp: HashMap<String, HashMap<String, i64>> = HashMap::new();
    if tables.contains("session_part") {
        let stored_ids: HashSet<&str> = stored.iter().map(|m| m.id.as_str()).collect();
        for vals in query_vals(
            &conn,
            "SELECT message_id, json_extract(data,'$.name') AS name FROM session_part WHERE type='tool'",
        ) {
            if vals.len() < 2 {
                continue;
            }
            tool_parts_total += 1;
            let mid = if vals[0].is_null() { String::new() } else { vals[0].str_opt().unwrap_or_default() };
            if mid.is_empty() || !stored_ids.contains(mid.as_str()) {
                tool_parts_without_tokens += 1;
                continue;
            }
            let name = if !vals[1].is_null() && vals[1].str_opt().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                vals[1].str_opt().unwrap_or_else(|| "unknown_tool".to_string())
            } else {
                "unknown_tool".to_string()
            };
            *tools_tmp.entry(mid).or_default().entry(name).or_insert(0) += 1;
        }
    }
    let tools_by_message: HashMap<String, Vec<(String, i64)>> = tools_tmp
        .into_iter()
        .map(|(k, m)| (k, m.into_iter().collect::<Vec<(String, i64)>>()))
        .collect();

    let as_of = crate::options::now_ms() as f64;

    let _ = conn.execute_batch("COMMIT");
    drop(conn);

    // ── residual reconciliation: session counters minus stored message rows ──
    let mut session_agg: HashMap<String, (Tokens, f64)> = HashMap::new();
    for m in &stored {
        let e = session_agg.entry(m.session_id.clone()).or_insert((Tokens::empty(), 0.0));
        e.0.add(&m.tokens);
        e.1 = round_cost(e.1 + m.cost);
    }
    let mut tokenless_by_session: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, t) in tokenless.iter().enumerate() {
        if t.kind == "compaction" {
            continue;
        }
        tokenless_by_session.entry(t.session_id.clone()).or_default().push(i);
    }

    let mut residual_total = Tokens::empty();
    let mut residual_cost = 0.0f64;
    let mut failed_residual_rows: i64 = 0;
    let mut unattributed_residual_rows: i64 = 0;
    let mut residual_rows: Vec<Message> = Vec::new();
    let mut aggregate_totals = Tokens::empty();
    let mut aggregate_cost = 0.0f64;
    let mut warnings: Vec<String> = Vec::new();

    for s in &sessions {
        aggregate_totals.add(&s.tokens);
        aggregate_cost += s.cost;
        let agg = session_agg.get(&s.id).cloned().unwrap_or((Tokens::empty(), 0.0));
        let mut residual = Tokens::empty();
        let mut has_residual = false;
        for b in 0..5 {
            let diff = js_round(s.tokens.get(b) as f64 - agg.0.get(b) as f64) as i64;
            if diff < 0 {
                warnings.push(format!("negative residual {} in {}: {} (clamped)", BUCKETS[b], s.id, diff));
            }
            let v = diff.max(0);
            residual.set(b, v);
            if v > 0 {
                has_residual = true;
            }
        }
        let cost_diff = round_cost(s.cost - agg.1);
        if cost_diff < 0.0 {
            warnings.push(format!("negative residual cost in {}: {} (clamped)", s.id, cost_diff));
        }
        let r_cost = if cost_diff > 0.0 { cost_diff } else { 0.0 };
        if r_cost > 0.0 {
            has_residual = true;
        }
        if !has_residual {
            continue;
        }
        residual_total.add(&residual);
        residual_cost = round_cost(residual_cost + r_cost);

        let receivers = tokenless_by_session.get(&s.id).cloned().unwrap_or_default();
        if !receivers.is_empty() {
            let n = receivers.len() as i64;
            let mut per_base = [0i64; 5];
            let mut per_rem = [0i64; 5];
            for b in 0..5 {
                let amount = residual.get(b);
                per_base[b] = amount / n;
                per_rem[b] = amount % n;
            }
            for (i, ti) in receivers.iter().enumerate() {
                let t = &tokenless[*ti];
                let mut tok = Tokens::empty();
                for b in 0..5 {
                    tok.set(b, per_base[b] + if (i as i64) < per_rem[b] { 1 } else { 0 });
                }
                let time = if t.time != 0.0 {
                    t.time
                } else if s.time_updated != 0.0 {
                    s.time_updated
                } else {
                    s.time_created
                };
                let agent = if !t.agent.is_empty() { t.agent.clone() } else { s.agent.clone() };
                let model_id = if !t.model_id.is_empty() {
                    t.model_id.clone()
                } else {
                    s.model.id.clone().unwrap_or_default()
                };
                let provider_id = if !t.provider_id.is_empty() {
                    t.provider_id.clone()
                } else {
                    s.model.provider_id.clone().unwrap_or_default()
                };
                let finish = match &t.finish {
                    Some(f) if !f.is_empty() => f.clone(),
                    _ => "error".to_string(),
                };
                residual_rows.push(Message {
                    id: format!("{}~residual", t.id),
                    key: format!("residual:{}", t.id),
                    session_id: s.id.clone(),
                    source: t.source.clone(),
                    kind: "assistant".to_string(),
                    time,
                    agent,
                    model_id,
                    provider_id,
                    variant: t.variant.clone().or_else(|| s.model.variant.clone()),
                    finish: Some(finish),
                    stored: false,
                    synthetic: true,
                    purpose_override: Some("failed".to_string()),
                    tokens: tok,
                    cost: r_cost / n as f64,
                });
                failed_residual_rows += 1;
            }
        } else {
            residual_rows.push(Message {
                id: format!("residual:{}", s.id),
                key: format!("residual:{}", s.id),
                session_id: s.id.clone(),
                source: s.source.clone(),
                kind: "assistant".to_string(),
                time: if s.time_updated != 0.0 { s.time_updated } else { s.time_created },
                agent: s.agent.clone(),
                model_id: s.model.id.clone().unwrap_or_default(),
                provider_id: s.model.provider_id.clone().unwrap_or_default(),
                variant: s.model.variant.clone(),
                finish: None,
                stored: false,
                synthetic: true,
                purpose_override: Some("unattributed".to_string()),
                tokens: residual.clone_clamped(),
                cost: r_cost,
            });
            unattributed_residual_rows += 1;
        }
    }

    let stored_rows = stored.len() as i64;
    let stored_assistant_rows = stored.iter().filter(|m| m.kind == "assistant").count() as i64;
    let stored_compaction_rows = stored.iter().filter(|m| m.kind == "compaction").count() as i64;
    let legacy_stored_rows = stored.iter().filter(|m| m.source == "legacy").count() as i64;
    let tokenless_rows = tokenless.len() as i64;
    let tokenless_error_rows = tokenless.iter().filter(|t| t.finish.as_deref() == Some("error")).count() as i64;

    let mut messages = stored;
    messages.extend(residual_rows);

    let mut ledger_totals = Tokens::empty();
    let mut ledger_cost = 0.0f64;
    for m in &messages {
        ledger_totals.add(&m.tokens);
        ledger_cost += m.cost;
        if m.time > 0.0 && m.time < first_record_time {
            first_record_time = m.time;
        }
        if m.time > last_record_time {
            last_record_time = m.time;
        }
    }
    ledger_cost = round_cost(ledger_cost);
    aggregate_cost = round_cost(aggregate_cost);
    let balanced = (0..5).all(|b| {
        ((aggregate_totals.get(b) as f64) - (ledger_totals.get(b) as f64)).abs() < 0.5
    }) && (aggregate_cost - ledger_cost).abs() < 1e-6;
    if !balanced {
        warnings.push("ledger totals differ from session aggregate totals".to_string());
    }

    let stats = Stats {
        sessions_total: sessions.len() as i64,
        v2_sessions,
        legacy_sessions,
        stored_rows,
        stored_assistant_rows,
        stored_compaction_rows,
        legacy_stored_rows,
        tokenless_rows,
        tokenless_error_rows,
        residual_rows: failed_residual_rows + unattributed_residual_rows,
        failed_residual_rows,
        unattributed_residual_rows,
        residual_tokens: residual_total.clone_clamped(),
        residual_token_total: residual_total.total(),
        residual_cost: round_cost(residual_cost),
        tool_parts_total,
        tool_parts_without_tokens,
        orphan_message_rows,
    };

    let first_record_time = if first_record_time.is_finite() { first_record_time } else { 0.0 };
    let as_of_i = as_of as i64;
    Ok(Ledger {
        schema: SCHEMA.to_string(),
        version: VERSION.to_string(),
        db_path: resolved,
        db_size,
        as_of,
        timezone: crate::options::tz_offset_label(as_of_i),
        offset_minutes: crate::options::tz_offset_minutes(as_of_i),
        sessions,
        session_index,
        messages,
        tools_by_message,
        stats,
        aggregate_totals,
        ledger_totals,
        aggregate_cost,
        ledger_cost,
        balanced,
        warnings,
        first_record_time,
        last_record_time,
    })
}

