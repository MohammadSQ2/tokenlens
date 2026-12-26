// tokenlens — option parsing + local-time helpers (port of token-ledger lib/ledger.mjs)
// Runtime: Rust 2021; timestamps are epoch milliseconds.

use chrono::{
    DateTime, Datelike, Local, LocalResult, NaiveDateTime, Offset, TimeZone, Timelike,
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct AppError {
    pub message: String,
    pub usage: bool,
}

impl AppError {
    pub fn usage(message: impl Into<String>) -> Self {
        Self { message: message.into(), usage: true }
    }
    pub fn other(message: impl Into<String>) -> Self {
        Self { message: message.into(), usage: false }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub from: Option<i64>,
    pub until: Option<i64>,
    pub until_explicit: bool,
    pub session: Option<String>,
    pub family: bool,
    pub project: Option<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub agent: Option<String>,
    pub tool: Option<String>,
    pub purpose: Option<String>,
    pub top: Option<i64>,
    pub daily: bool,
    pub detail: String,
    pub json: bool,
    pub db_path: Option<String>,
    pub help: bool,
    pub version: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            from: None,
            until: None,
            until_explicit: false,
            session: None,
            family: false,
            project: None,
            model: None,
            provider: None,
            agent: None,
            tool: None,
            purpose: None,
            top: None,
            daily: false,
            detail: "full".to_string(),
            json: false,
            db_path: None,
            help: false,
            version: false,
        }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn local_dt(ms: i64) -> Option<DateTime<Local>> {
    match Local.timestamp_millis_opt(ms) {
        LocalResult::Single(dt) => Some(dt),
        LocalResult::Ambiguous(dt, _) => Some(dt),
        LocalResult::None => None,
    }
}

/// Local offset east of UTC in minutes (JS: -new Date(ms).getTimezoneOffset()).
pub fn tz_offset_minutes(ms: i64) -> i32 {
    local_dt(ms)
        .map(|dt| dt.offset().fix().local_minus_utc() / 60)
        .unwrap_or(0)
}

pub fn tz_offset_label(ms: i64) -> String {
    let off = tz_offset_minutes(ms);
    let sign = if off >= 0 { "+" } else { "-" };
    let abs = off.abs();
    format!("UTC{}{:02}:{:02}", sign, abs / 60, abs % 60)
}

pub fn fmt_local(ms: f64) -> String {
    if !ms.is_finite() || ms <= 0.0 {
        return "—".to_string();
    }
    match local_dt(ms.round() as i64) {
        Some(dt) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            dt.year(),
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minute(),
            dt.second()
        ),
        None => "—".to_string(),
    }
}

pub fn day_key(ms: f64) -> String {
    match local_dt(ms.round() as i64) {
        Some(dt) => format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day()),
        None => "unknown".to_string(),
    }
}

pub fn month_key(ms: f64) -> String {
    match local_dt(ms.round() as i64) {
        Some(dt) => format!("{:04}-{:02}", dt.year(), dt.month()),
        None => "unknown".to_string(),
    }
}

/// Resolve local wall-clock components to epoch ms; None when the calendar date
/// is invalid or the local time does not exist (DST gap).
fn local_to_ms(y: i64, mo: i64, d: i64, hh: i64, mi: i64, ss: i64, ms: i64) -> Option<i64> {
    // JS `new Date(y, ...)` maps years 0..99 to 1900+y, then the round-trip
    // component check fails -> null. Treat those as invalid outright.
    if !(100..=9999).contains(&y) || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    if !(0..=23).contains(&hh) || !(0..=59).contains(&mi) || !(0..=59).contains(&ss) || !(0..=999).contains(&ms) {
        return None;
    }
    let date = chrono::NaiveDate::from_ymd_opt(y as i32, mo as u32, d as u32)?;
    let time = chrono::NaiveTime::from_hms_milli_opt(hh as u32, mi as u32, ss as u32, ms as u32)?;
    let ndt = NaiveDateTime::new(date, time);
    let dt = match Local.from_local_datetime(&ndt) {
        LocalResult::Single(dt) => dt,
        LocalResult::Ambiguous(a, _) => a,
        LocalResult::None => return None,
    };
    let back = dt.naive_local();
    if back.year() as i64 != y
        || back.month() as i64 != mo
        || back.day() as i64 != d
        || back.hour() as i64 != hh
        || back.minute() as i64 != mi
        || back.second() as i64 != ss
    {
        return None;
    }
    Some(dt.timestamp_millis())
}

pub fn start_of_local_day(ms: i64) -> i64 {
    if let Some(dt) = local_dt(ms) {
        let (y, mo, d) = (dt.year() as i64, dt.month() as i64, dt.day() as i64);
        if let Some(t) = local_to_ms(y, mo, d, 0, 0, 0, 0) {
            return t;
        }
        // DST gap at midnight: JS shifts forward to the first valid instant.
        if let Some(t) = local_to_ms(y, mo, d, 1, 0, 0, 0) {
            return t;
        }
    }
    ms
}

pub fn end_of_local_day(ms: i64) -> i64 {
    if let Some(dt) = local_dt(ms) {
        let (y, mo, d) = (dt.year() as i64, dt.month() as i64, dt.day() as i64);
        if let Some(t) = local_to_ms(y, mo, d, 23, 59, 59, 999) {
            return t;
        }
        if let Some(t) = local_to_ms(y, mo, d, 22, 59, 59, 999) {
            return t;
        }
    }
    ms
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_date_only(s: &str) -> Option<(i64, i64, i64)> {
    if !s.is_ascii() || s.len() != 10 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !all_digits(&s[0..4]) || !all_digits(&s[5..7]) || !all_digits(&s[8..10]) {
        return None;
    }
    Some((s[0..4].parse().ok()?, s[5..7].parse().ok()?, s[8..10].parse().ok()?))
}

/// YYYY-MM-DD[T ]HH:mm[:ss[.ms]] -> components (fractional digits 1..3).
fn parse_local_ts(s: &str) -> Option<(i64, i64, i64, i64, i64, i64, i64)> {
    if !s.is_ascii() {
        return None;
    }
    let b = s.as_bytes();
    if b.len() < 16 {
        return None;
    }
    if b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') || b[13] != b':' {
        return None;
    }
    if !all_digits(&s[0..4])
        || !all_digits(&s[5..7])
        || !all_digits(&s[8..10])
        || !all_digits(&s[11..13])
        || !all_digits(&s[14..16])
    {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let mo: i64 = s[5..7].parse().ok()?;
    let d: i64 = s[8..10].parse().ok()?;
    let hh: i64 = s[11..13].parse().ok()?;
    let mi: i64 = s[14..16].parse().ok()?;
    if b.len() == 16 {
        return Some((y, mo, d, hh, mi, 0, 0));
    }
    if b.len() < 19 || b[16] != b':' || !all_digits(&s[17..19]) {
        return None;
    }
    let ss: i64 = s[17..19].parse().ok()?;
    if b.len() == 19 {
        return Some((y, mo, d, hh, mi, ss, 0));
    }
    if b[19] != b'.' {
        return None;
    }
    let frac = &s[20..];
    if frac.is_empty() || frac.len() > 3 || !all_digits(frac) {
        return None;
    }
    let mut ms: i64 = frac.parse().ok()?;
    for _ in frac.len()..3 {
        ms *= 10;
    }
    Some((y, mo, d, hh, mi, ss, ms))
}

fn local_parts(y: i64, mo: i64, d: i64, hh: i64, mi: i64, ss: i64, ms: i64) -> Option<i64> {
    local_to_ms(y, mo, d, hh, mi, ss, ms)
}

fn parse_iso(s: &str) -> Option<i64> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis());
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f%:z",
        "%Y-%m-%dT%H:%M%:z",
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%dT%H:%M%z",
        "%Y-%m-%d %H:%M:%S%.f%:z",
        "%Y-%m-%d %H:%M%:z",
    ] {
        if let Ok(dt) = DateTime::parse_from_str(s, fmt) {
            return Some(dt.timestamp_millis());
        }
    }
    if let Some(stripped) = s.strip_suffix('Z').or_else(|| s.strip_suffix('z')) {
        for fmt in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M"] {
            if let Ok(ndt) = NaiveDateTime::parse_from_str(stripped, fmt) {
                return Some(ndt.and_utc().timestamp_millis());
            }
        }
    }
    None
}

/// role: "from" -> date-only means start of local day; "until" -> end of local day.
pub fn parse_date_value(value: &str, role: &str, now: i64) -> Result<i64, AppError> {
    let s = value.trim();
    if s.is_empty() {
        return Err(AppError::usage("empty date/time value"));
    }
    let low = s.to_lowercase();
    if low == "now" {
        return Ok(now);
    }
    if low == "today" {
        return Ok(if role == "until" { end_of_local_day(now) } else { start_of_local_day(now) });
    }
    if low == "yesterday" {
        let y = now - 86_400_000;
        return Ok(if role == "until" { end_of_local_day(y) } else { start_of_local_day(y) });
    }
    if let Some((y, mo, d)) = parse_date_only(s) {
        let (hh, mi, ss, ms) = if role == "until" { (23, 59, 59, 999) } else { (0, 0, 0, 0) };
        return match local_parts(y, mo, d, hh, mi, ss, ms) {
            Some(t) => Ok(t),
            None => Err(AppError::usage(format!("invalid date \"{}\"", s))),
        };
    }
    if let Some((y, mo, d, hh, mi, ss, ms)) = parse_local_ts(s) {
        return match local_parts(y, mo, d, hh, mi, ss, ms) {
            Some(t) => Ok(t),
            None => Err(AppError::usage(format!("invalid local timestamp \"{}\"", s))),
        };
    }
    if let Some(t) = parse_iso(s) {
        return Ok(t);
    }
    Err(AppError::usage(format!(
        "invalid date/time \"{}\" (use YYYY-MM-DD, YYYY-MM-DDTHH:mm[:ss], today, yesterday, or now)",
        value
    )))
}

fn flag_value_falsey(val: &str) -> bool {
    let low = val.to_lowercase();
    low == "false" || low == "0" || low == "no"
}

fn is_true_word(value: &str) -> bool {
    let low = value.to_lowercase();
    low == "1" || low == "true" || low == "yes" || low == "on"
}

fn js_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

pub fn parse_options(argv: &[String], now: i64) -> Result<Options, AppError> {
    let mut o = Options::default();
    let args: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    let mut i: usize = 0;
    while i < args.len() {
        let a = args[i].clone();
        if a == "--" {
            if i + 1 < args.len() {
                return Err(AppError::usage(format!(
                    "unexpected argument \"{}\" after --",
                    args[i + 1]
                )));
            }
            break;
        }
        if a == "-h" || a == "--help" {
            o.help = true;
            i += 1;
            continue;
        }
        if a == "-v" || a == "--version" {
            o.version = true;
            i += 1;
            continue;
        }
        if a.starts_with("--") {
            let mut key = a.clone();
            let mut val: Option<String> = None;
            if let Some(eq) = a.find('=') {
                key = a[..eq].to_string();
                val = Some(a[eq + 1..].to_string());
            }
            let next = |i: &mut usize| -> Result<String, AppError> {
                if let Some(v) = val.clone() {
                    return Ok(v);
                }
                if *i + 1 >= args.len() {
                    return Err(AppError::usage(format!("option {} needs a value", key)));
                }
                *i += 1;
                Ok(args[*i].clone())
            };
            match key.as_str() {
                "--from" | "--since" => {
                    let v = next(&mut i)?;
                    o.from = Some(parse_date_value(&v, "from", now)?);
                }
                "--until" | "--to" => {
                    let v = next(&mut i)?;
                    o.until = Some(parse_date_value(&v, "until", now)?);
                    o.until_explicit = true;
                }
                "--session" => o.session = Some(next(&mut i)?.trim().to_string()),
                "--family" => o.family = val.as_deref().map(|v| !flag_value_falsey(v)).unwrap_or(true),
                "--project" => o.project = Some(next(&mut i)?.trim().to_string()),
                "--model" => o.model = Some(next(&mut i)?.trim().to_string()),
                "--provider" => o.provider = Some(next(&mut i)?.trim().to_string()),
                "--agent" => o.agent = Some(next(&mut i)?.trim().to_string()),
                "--tool" => o.tool = Some(next(&mut i)?.trim().to_string()),
                "--purpose" => o.purpose = Some(next(&mut i)?.trim().to_string()),
                "--top" => {
                    let v = next(&mut i)?;
                    let n = js_number(&v);
                    if !n.is_finite() || n.fract() != 0.0 || n < 1.0 {
                        return Err(AppError::usage("--top needs a positive integer"));
                    }
                    o.top = Some(if n > 500.0 { 500 } else { n as i64 });
                }
                "--json" => o.json = val.as_deref().map(|v| !flag_value_falsey(v)).unwrap_or(true),
                "--compact" => o.detail = "compact".to_string(),
                "--full" => o.detail = "full".to_string(),
                "--daily" => o.daily = val.as_deref().map(|v| !flag_value_falsey(v)).unwrap_or(true),
                "--no-color" => {}
                "--db" => o.db_path = Some(next(&mut i)?),
                "--help" => o.help = true,
                "--version" => o.version = true,
                _ => return Err(AppError::usage(format!("unknown option {}", key))),
            }
            i += 1;
            continue;
        }

        let tok = a;
        let low = tok.to_lowercase();
        if low == "all" {
            o.from = None;
            o.until = None;
            o.until_explicit = false;
            i += 1;
            continue;
        }
        if low == "today" {
            o.from = Some(start_of_local_day(now));
            o.until = None;
            o.until_explicit = false;
            i += 1;
            continue;
        }
        if low == "yesterday" {
            let y = now - 86_400_000;
            o.from = Some(start_of_local_day(y));
            o.until = Some(end_of_local_day(y));
            o.until_explicit = true;
            i += 1;
            continue;
        }
        if low == "24h" {
            o.from = Some(now - 24 * 3_600_000);
            o.until = None;
            o.until_explicit = false;
            i += 1;
            continue;
        }
        // /^(\d{1,4})d$/
        if low.len() >= 2 && low.len() <= 5 && low.ends_with('d') && all_digits(&low[..low.len() - 1]) {
            let n: i64 = low[..low.len() - 1].parse().unwrap_or(0);
            o.from = Some(now - n * 86_400_000);
            o.until = None;
            o.until_explicit = false;
            i += 1;
            continue;
        }
        if low == "session" {
            if o.session.as_deref().map(|s| s.is_empty()).unwrap_or(true) {
                return Err(AppError::usage(
                    "the `session` range is available via /tokens session, or pass --session <id>",
                ));
            }
            o.family = true;
            i += 1;
            continue;
        }
        if low == "between" {
            if i + 2 >= args.len() {
                return Err(AppError::usage(
                    "between needs two dates: between YYYY-MM-DD YYYY-MM-DD",
                ));
            }
            i += 1;
            let from_v = args[i].clone();
            i += 1;
            let until_v = args[i].clone();
            o.from = Some(parse_date_value(&from_v, "from", now)?);
            o.until = Some(parse_date_value(&until_v, "until", now)?);
            o.until_explicit = true;
            i += 1;
            continue;
        }
        if low == "help" {
            o.help = true;
            i += 1;
            continue;
        }
        if low == "full" {
            o.detail = "full".to_string();
            i += 1;
            continue;
        }
        if low == "compact" {
            o.detail = "compact".to_string();
            i += 1;
            continue;
        }
        if low == "daily" {
            o.daily = true;
            i += 1;
            continue;
        }
        if low == "json" {
            o.json = true;
            i += 1;
            continue;
        }
        if let Some(idx) = tok.find("..") {
            let left = &tok[..idx];
            let right = &tok[idx + 2..];
            if left.is_empty() && right.is_empty() {
                return Err(AppError::usage("empty date range; use DATE..DATE"));
            }
            if !left.is_empty() {
                o.from = Some(parse_date_value(left, "from", now)?);
            } else {
                o.from = None;
            }
            if !right.is_empty() {
                o.until = Some(parse_date_value(right, "until", now)?);
                o.until_explicit = true;
            } else {
                o.until = None;
                o.until_explicit = false;
            }
            i += 1;
            continue;
        }
        if parse_date_only(&tok).is_some() {
            o.until = Some(parse_date_value(&tok, "until", now)?);
            o.until_explicit = true;
            i += 1;
            continue;
        }
        return Err(AppError::usage(format!("unknown argument \"{}\" (try --help)", tok)));
    }

    if let (Some(from), Some(until)) = (o.from, o.until) {
        if from > until {
            return Err(AppError::usage(format!(
                "--from ({}) is after --until ({})",
                fmt_local(from as f64),
                fmt_local(until as f64)
            )));
        }
    }
    Ok(o)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Mirrors app.mjs optionsFromQuery: URLSearchParams -> argv -> parseOptions.
pub fn options_from_query(query: &str, now: i64) -> Result<Options, AppError> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (k, v) = match part.find('=') {
            Some(eq) => (&part[..eq], &part[eq + 1..]),
            None => (part, ""),
        };
        pairs.push((percent_decode(k), percent_decode(v)));
    }
    let get = |name: &str| -> Option<String> {
        pairs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let mut args: Vec<String> = Vec::new();
    if let Some(range) = get("range") {
        if !range.is_empty() {
            args.push(range);
        }
    }
    let flag_pairs = [
        ("from", "--from"),
        ("until", "--until"),
        ("session", "--session"),
        ("project", "--project"),
        ("model", "--model"),
        ("provider", "--provider"),
        ("agent", "--agent"),
        ("tool", "--tool"),
        ("purpose", "--purpose"),
        ("top", "--top"),
    ];
    for (param, flag) in flag_pairs {
        let value = get(param).unwrap_or_default().trim().to_string();
        if !value.is_empty() {
            args.push(flag.to_string());
            args.push(value);
        }
    }
    if get("family").map(|v| is_true_word(&v)).unwrap_or(false) {
        args.push("--family".to_string());
    }
    if get("daily").map(|v| is_true_word(&v)).unwrap_or(false) {
        args.push("--daily".to_string());
    }
    let mut options = parse_options(&args, now)?;
    options.detail = if get("detail").as_deref() == Some("compact") {
        "compact".to_string()
    } else {
        "full".to_string()
    };
    Ok(options)
}
