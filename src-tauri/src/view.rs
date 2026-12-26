// tokenlens — view builder (port of token-ledger lib/ledger.mjs buildView)
// Runtime: Rust 2021; produces the exact JSON shape the TokenLens UI consumes.

use crate::ledger::{round_cost, Ledger, Message, Tokens};
use crate::options::{day_key, month_key, now_ms, Options};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

pub fn purpose_label(purpose: &str) -> String {
    match purpose {
        "reply" => "text reply (no tool)".to_string(),
        "compaction" => "compaction summary".to_string(),
        "failed" => "failed / aborted call".to_string(),
        "unattributed" => "unattributed overhead".to_string(),
        _ => match purpose.strip_prefix("tool:") {
            Some(rest) => format!("tool: {}", rest),
            None => purpose.to_string(),
        },
    }
}

fn tokens_json(t: &Tokens) -> Value {
    let c = t.clone_clamped();
    json!({
        "input": c.input,
        "output": c.output,
        "reasoning": c.reasoning,
        "cacheRead": c.cache_read,
        "cacheWrite": c.cache_write,
    })
}

fn split_patterns(value: Option<&str>) -> Option<Vec<String>> {
    let v = value?;
    let arr: Vec<String> = v
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if arr.is_empty() {
        None
    } else {
        Some(arr)
    }
}

fn matches_patterns(haystack: &str, patterns: &Option<Vec<String>>) -> bool {
    match patterns {
        None => true,
        Some(pats) => {
            let h = haystack.to_lowercase();
            pats.iter().any(|p| h.contains(p.as_str()))
        }
    }
}

fn split_int_by_weights(amount: i64, weights: &[i64]) -> Vec<i64> {
    let total_w: i64 = weights.iter().sum();
    if total_w <= 0 {
        return vec![0; weights.len()];
    }
    let amt = amount.max(0);
    let raw: Vec<f64> = weights
        .iter()
        .map(|w| (amt as f64 * *w as f64) / total_w as f64)
        .collect();
    let mut floors: Vec<i64> = raw.iter().map(|v| v.floor() as i64).collect();
    let sum_floors: i64 = floors.iter().sum();
    let rem = amt - sum_floors;
    let mut order: Vec<(usize, f64)> = raw
        .iter()
        .enumerate()
        .map(|(i, v)| (i, v - floors[i] as f64))
        .collect();
    order.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    if !order.is_empty() {
        for k in 0..rem.max(0) {
            let idx = order[(k as usize) % order.len()].0;
            floors[idx] += 1;
        }
    }
    floors
}

struct AtomCore {
    purpose: String,
    kind: String,
    tool: Option<String>,
    tokens: Tokens,
    cost: f64,
    calls: i64,
}

struct Atom {
    purpose: String,
    kind: String,
    tool: Option<String>,
    tokens: Tokens,
    cost: f64,
    calls: i64,
    row_key: String,
    session_id: String,
    agent: String,
    model_id: String,
    provider_id: String,
    variant: Option<String>,
    time: f64,
}

fn atoms_for_row(row: &Message, tools: &HashMap<String, Vec<(String, i64)>>) -> Vec<AtomCore> {
    if let Some(po) = &row.purpose_override {
        let kind = if po == "failed" { "failed" } else { "overhead" };
        return vec![AtomCore {
            purpose: po.clone(),
            kind: kind.to_string(),
            tool: None,
            tokens: row.tokens.clone_clamped(),
            cost: row.cost,
            calls: 0,
        }];
    }
    if row.kind == "compaction" {
        return vec![AtomCore {
            purpose: "compaction".to_string(),
            kind: "compaction".to_string(),
            tool: None,
            tokens: row.tokens.clone_clamped(),
            cost: row.cost,
            calls: 0,
        }];
    }
    if row.stored {
        if let Some(list) = tools.get(&row.id) {
            if !list.is_empty() {
                let mut entries: Vec<(String, i64)> = list.clone();
                entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let weights: Vec<i64> = entries.iter().map(|e| e.1).collect();
                let total_w: i64 = weights.iter().sum();
                let mut per_bucket: Vec<Vec<i64>> = Vec::with_capacity(5);
                for b in 0..5 {
                    per_bucket.push(split_int_by_weights(row.tokens.get(b), &weights));
                }
                return entries
                    .iter()
                    .enumerate()
                    .map(|(idx, (tool, count))| {
                        let mut tok = Tokens::empty();
                        for b in 0..5 {
                            tok.set(b, per_bucket[b].get(idx).copied().unwrap_or(0));
                        }
                        AtomCore {
                            purpose: format!("tool:{}", tool),
                            kind: "tool".to_string(),
                            tool: Some(tool.clone()),
                            tokens: tok,
                            cost: (row.cost * *count as f64) / total_w as f64,
                            calls: *count,
                        }
                    })
                    .collect();
            }
        }
    }
    if row.finish.as_deref() == Some("error") {
        return vec![AtomCore {
            purpose: "failed".to_string(),
            kind: "failed".to_string(),
            tool: None,
            tokens: row.tokens.clone_clamped(),
            cost: row.cost,
            calls: 0,
        }];
    }
    vec![AtomCore {
        purpose: "reply".to_string(),
        kind: "reply".to_string(),
        tool: None,
        tokens: row.tokens.clone_clamped(),
        cost: row.cost,
        calls: 0,
    }]
}

// ── ordered map + groups ─────────────────────────────────────────────────────

struct OMap<K, V> {
    items: Vec<(K, V)>,
    idx: HashMap<K, usize>,
}

impl<K: Eq + std::hash::Hash + Clone, V> OMap<K, V> {
    fn new() -> Self {
        Self { items: Vec::new(), idx: HashMap::new() }
    }
    fn get_or_insert_with(&mut self, k: K, f: impl FnOnce() -> V) -> &mut V {
        if let Some(&i) = self.idx.get(&k) {
            return &mut self.items[i].1;
        }
        let v = f();
        self.idx.insert(k.clone(), self.items.len());
        self.items.push((k, v));
        &mut self.items.last_mut().unwrap().1
    }
}

struct Group {
    tokens: Tokens,
    cost: f64,
    calls: i64,
    rows: HashSet<String>,
}

impl Group {
    fn new() -> Self {
        Self { tokens: Tokens::empty(), cost: 0.0, calls: 0, rows: HashSet::new() }
    }
}

fn add_to_group(g: &mut Group, a: &Atom) {
    g.tokens.add(&a.tokens);
    g.cost += a.cost;
    g.calls += a.calls;
    g.rows.insert(a.row_key.clone());
}

fn finish_fields(obj: &mut Map<String, Value>, g: &Group, total: i64) {
    let t = g.tokens.total();
    let share = if total > 0 { (t as f64 / total as f64) * 100.0 } else { 0.0 };
    obj.insert("tokens".to_string(), tokens_json(&g.tokens));
    obj.insert("total".to_string(), json!(t));
    obj.insert("share".to_string(), json!(share));
    obj.insert("cost".to_string(), json!(round_cost(g.cost)));
    obj.insert("calls".to_string(), json!(g.calls));
    obj.insert("steps".to_string(), json!(g.rows.len() as i64));
}

fn sorted_values(mut items: Vec<(i64, i64, i64, Value)>) -> Vec<Value> {
    items.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
    });
    items.into_iter().map(|x| x.3).collect()
}

pub fn build_view(ledger: &Ledger, o: &Options) -> Value {
    let as_of = ledger.as_of;
    let from: Option<f64> = o.from.map(|v| v as f64);
    let until: f64 = o.until.map(|v| v as f64).unwrap_or(as_of);
    let until_explicit = o.until_explicit && o.until.is_some();

    let sessions_total = ledger.sessions.len() as i64;
    let mut scope: HashSet<String> = ledger.sessions.iter().map(|s| s.id.clone()).collect();
    let mut session_matched: Option<i64> = None;
    let mut project_matched: Option<i64> = None;
    let mut note: Option<String> = None;

    let session_filter = o.session.as_deref().filter(|s| !s.is_empty());
    if let Some(sess_q) = session_filter {
        let raw = sess_q.trim();
        let lower = raw.to_lowercase();
        let mut matches: Vec<String> = ledger
            .sessions
            .iter()
            .filter(|s| s.id == raw)
            .map(|s| s.id.clone())
            .collect();
        if matches.is_empty() {
            matches = ledger
                .sessions
                .iter()
                .filter(|s| s.id.to_lowercase().contains(&lower))
                .map(|s| s.id.clone())
                .collect();
        }
        if matches.is_empty() {
            matches = ledger
                .sessions
                .iter()
                .filter(|s| s.title.to_lowercase().contains(&lower))
                .map(|s| s.id.clone())
                .collect();
        }
        let mut matched_ids: HashSet<String> = matches.iter().cloned().collect();
        if o.family && !matched_ids.is_empty() {
            let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
            for s in &ledger.sessions {
                if let Some(pid) = &s.parent_id {
                    if !pid.is_empty() {
                        children.entry(pid.as_str()).or_default().push(s.id.as_str());
                    }
                }
            }
            let mut queue: Vec<String> = matches.clone();
            while let Some(id) = queue.pop() {
                if let Some(kids) = children.get(id.as_str()) {
                    for kid in kids {
                        if !matched_ids.contains(*kid) {
                            matched_ids.insert(kid.to_string());
                            queue.push(kid.to_string());
                        }
                    }
                }
            }
        }
        session_matched = Some(matched_ids.len() as i64);
        scope = ledger
            .sessions
            .iter()
            .filter(|s| matched_ids.contains(&s.id))
            .map(|s| s.id.clone())
            .collect();
    }

    let project_filter = o.project.as_deref().filter(|s| !s.is_empty());
    if let Some(pq) = project_filter {
        let pats = split_patterns(Some(pq)).unwrap_or_default();
        let keep: HashSet<String> = ledger
            .sessions
            .iter()
            .filter(|s| {
                let hay = format!(
                    "{} {} {}",
                    s.project_label,
                    s.project_id.clone().unwrap_or_default(),
                    s.directory.clone().unwrap_or_default()
                );
                let h = hay.to_lowercase();
                pats.iter().any(|p| h.contains(p.as_str()))
            })
            .map(|s| s.id.clone())
            .collect();
        scope = scope.into_iter().filter(|id| keep.contains(id)).collect();
        project_matched = Some(scope.len() as i64);
    }
    let sessions_in_scope = scope.len() as i64;
    if session_filter.is_some() && session_matched == Some(0) {
        note = Some(format!(
            "No session matches \"{}\"",
            o.session.clone().unwrap_or_default()
        ));
    } else if session_filter.is_some() && scope.is_empty() {
        note = Some("No sessions match all of the session/project filters".to_string());
    }

    let model_pats = split_patterns(o.model.as_deref());
    let provider_pats = split_patterns(o.provider.as_deref());
    let agent_pats = split_patterns(o.agent.as_deref());
    let tool_pats = split_patterns(o.tool.as_deref());
    let purpose_pats = split_patterns(o.purpose.as_deref());

    let mut atoms: Vec<Atom> = Vec::new();
    let mut active_first: f64 = 0.0;
    let mut active_last: f64 = 0.0;

    for row in &ledger.messages {
        if !scope.contains(&row.session_id) {
            continue;
        }
        if let Some(f) = from {
            if row.time < f {
                continue;
            }
        }
        if row.time > until {
            continue;
        }
        if model_pats.is_some() {
            let hay = format!(
                "{}/{} {} {}",
                row.provider_id,
                row.model_id,
                row.model_id,
                row.variant.clone().unwrap_or_default()
            );
            if !matches_patterns(&hay, &model_pats) {
                continue;
            }
        }
        if !matches_patterns(&row.provider_id, &provider_pats) {
            continue;
        }
        if !matches_patterns(&row.agent, &agent_pats) {
            continue;
        }
        let made = atoms_for_row(row, &ledger.tools_by_message);
        for a in made {
            if let Some(tpats) = &tool_pats {
                let Some(tool) = &a.tool else {
                    continue;
                };
                let tl = tool.to_lowercase();
                let tl2 = format!("tool:{}", tl);
                if !tpats
                    .iter()
                    .any(|p| tl.contains(p.as_str()) || tl2.contains(p.as_str()))
                {
                    continue;
                }
            }
            if let Some(ppats) = &purpose_pats {
                let hay = format!(
                    "{} {} {}",
                    a.purpose,
                    purpose_label(&a.purpose),
                    a.tool.clone().unwrap_or_default()
                )
                .to_lowercase();
                if !ppats.iter().any(|p| hay.contains(p.as_str())) {
                    continue;
                }
            }
            atoms.push(Atom {
                purpose: a.purpose,
                kind: a.kind,
                tool: a.tool,
                tokens: a.tokens,
                cost: a.cost,
                calls: a.calls,
                row_key: row.key.clone(),
                session_id: row.session_id.clone(),
                agent: row.agent.clone(),
                model_id: row.model_id.clone(),
                provider_id: row.provider_id.clone(),
                variant: row.variant.clone(),
                time: row.time,
            });
            if row.time > 0.0 {
                if active_first == 0.0 || row.time < active_first {
                    active_first = row.time;
                }
                if row.time > active_last {
                    active_last = row.time;
                }
            }
        }
    }

    let mut total_tok = Tokens::empty();
    let mut total_cost = 0.0f64;
    for a in &atoms {
        total_tok.add(&a.tokens);
        total_cost += a.cost;
    }
    total_cost = round_cost(total_cost);
    let total = total_tok.total();
    let prompt = total_tok.input + total_tok.cache_read + total_tok.cache_write;
    let completion = total_tok.output + total_tok.reasoning;
    let uncached = total_tok.input + total_tok.output + total_tok.reasoning;
    let cache_read_share = if prompt > 0 {
        (total_tok.cache_read as f64 / prompt as f64) * 100.0
    } else {
        0.0
    };

    // ── group accumulation ──
    let mut purpose_map: OMap<String, (Group, String, Option<String>)> = OMap::new();
    let mut model_map: OMap<String, (Group, String, String, Option<String>)> = OMap::new();
    let mut provider_map: OMap<String, Group> = OMap::new();
    let mut agent_map: OMap<String, Group> = OMap::new();
    let mut session_map: OMap<String, Group> = OMap::new();
    let mut project_map: OMap<String, (Group, Option<String>, String, HashSet<String>)> = OMap::new();
    let mut month_map: OMap<String, (Group, String)> = OMap::new();
    let mut day_map: OMap<String, (Group, String)> = OMap::new();

    for a in &atoms {
        let e = purpose_map.get_or_insert_with(a.purpose.clone(), || {
            (Group::new(), a.kind.clone(), a.tool.clone())
        });
        add_to_group(&mut e.0, a);

        let mkey = format!(
            "{}\u{0}{}\u{0}{}",
            a.provider_id,
            a.model_id,
            a.variant.clone().unwrap_or_default()
        );
        let e = model_map.get_or_insert_with(mkey, || {
            (Group::new(), a.provider_id.clone(), a.model_id.clone(), a.variant.clone())
        });
        add_to_group(&mut e.0, a);

        let e = provider_map.get_or_insert_with(a.provider_id.clone(), Group::new);
        add_to_group(e, a);

        let e = agent_map.get_or_insert_with(a.agent.clone(), Group::new);
        add_to_group(e, a);

        let e = session_map.get_or_insert_with(a.session_id.clone(), Group::new);
        add_to_group(e, a);

        let sess = ledger
            .session_index
            .get(&a.session_id)
            .map(|&i| &ledger.sessions[i]);
        let (project_key, project_id, label) = match sess {
            Some(s) => {
                let label = if s.project_label.is_empty() {
                    "unknown".to_string()
                } else {
                    s.project_label.clone()
                };
                match &s.project_id {
                    Some(pid) => (format!("id:{}", pid), Some(pid.clone()), label),
                    None => (format!("label:{}", label), None, label),
                }
            }
            None => ("label:unknown".to_string(), None, "unknown".to_string()),
        };
        let e = project_map.get_or_insert_with(project_key, || {
            (Group::new(), project_id.clone(), label.clone(), HashSet::new())
        });
        add_to_group(&mut e.0, a);
        if !a.session_id.is_empty() {
            e.3.insert(a.session_id.clone());
        }

        let mk = if a.time > 0.0 { month_key(a.time) } else { "unknown".to_string() };
        let e = month_map.get_or_insert_with(mk.clone(), || (Group::new(), mk.clone()));
        add_to_group(&mut e.0, a);

        let dk = if a.time > 0.0 { day_key(a.time) } else { "unknown".to_string() };
        let e = day_map.get_or_insert_with(dk.clone(), || (Group::new(), dk.clone()));
        add_to_group(&mut e.0, a);
    }

    // ── finish groups ──
    let mut by_purpose_items: Vec<(i64, i64, i64, Value)> = Vec::new();
    for (purpose, (g, kind, tool)) in &purpose_map.items {
        let mut obj = Map::new();
        obj.insert("purpose".to_string(), json!(purpose));
        obj.insert("label".to_string(), json!(purpose_label(purpose)));
        obj.insert("kind".to_string(), json!(kind));
        obj.insert("tool".to_string(), json!(tool));
        finish_fields(&mut obj, g, total);
        by_purpose_items.push((
            g.tokens.total(),
            g.calls,
            g.rows.len() as i64,
            Value::Object(obj),
        ));
    }
    let by_purpose = sorted_values(by_purpose_items);

    let mut by_model_items: Vec<(i64, i64, i64, Value)> = Vec::new();
    for (_key, (g, provider_id, model_id, variant)) in &model_map.items {
        let variant_tag = match variant {
            Some(v) if v != "default" => format!(" ({})", v),
            _ => String::new(),
        };
        let mut obj = Map::new();
        obj.insert("provider".to_string(), json!(provider_id));
        obj.insert("model".to_string(), json!(model_id));
        obj.insert("variant".to_string(), json!(variant));
        obj.insert(
            "label".to_string(),
            json!(format!("{}/{}{}", provider_id, model_id, variant_tag)),
        );
        finish_fields(&mut obj, g, total);
        by_model_items.push((
            g.tokens.total(),
            g.calls,
            g.rows.len() as i64,
            Value::Object(obj),
        ));
    }
    let by_model = sorted_values(by_model_items);

    let mut by_provider_items: Vec<(i64, i64, i64, Value)> = Vec::new();
    for (provider, g) in &provider_map.items {
        let mut obj = Map::new();
        obj.insert("provider".to_string(), json!(provider));
        finish_fields(&mut obj, g, total);
        by_provider_items.push((
            g.tokens.total(),
            g.calls,
            g.rows.len() as i64,
            Value::Object(obj),
        ));
    }
    let by_provider = sorted_values(by_provider_items);

    let mut by_agent_items: Vec<(i64, i64, i64, Value)> = Vec::new();
    for (agent, g) in &agent_map.items {
        let mut obj = Map::new();
        obj.insert("agent".to_string(), json!(agent));
        finish_fields(&mut obj, g, total);
        by_agent_items.push((
            g.tokens.total(),
            g.calls,
            g.rows.len() as i64,
            Value::Object(obj),
        ));
    }
    let by_agent = sorted_values(by_agent_items);

    let mut by_session_items: Vec<(i64, i64, i64, Value)> = Vec::new();
    for (session_id, g) in &session_map.items {
        let sess = ledger
            .session_index
            .get(session_id)
            .map(|&i| &ledger.sessions[i]);
        let (title, project, agent) = match sess {
            Some(s) => (
                if s.title.is_empty() { "(unknown)".to_string() } else { s.title.clone() },
                if s.project_label.is_empty() { "unknown".to_string() } else { s.project_label.clone() },
                if s.agent.is_empty() { "unknown".to_string() } else { s.agent.clone() },
            ),
            None => ("(unknown)".to_string(), "unknown".to_string(), "unknown".to_string()),
        };
        let mut obj = Map::new();
        obj.insert("sessionId".to_string(), json!(session_id));
        obj.insert("title".to_string(), json!(title));
        obj.insert("project".to_string(), json!(project));
        obj.insert("agent".to_string(), json!(agent));
        finish_fields(&mut obj, g, total);
        by_session_items.push((
            g.tokens.total(),
            g.calls,
            g.rows.len() as i64,
            Value::Object(obj),
        ));
    }
    let by_session = sorted_values(by_session_items);

    let mut by_project_items: Vec<(i64, i64, i64, Value)> = Vec::new();
    for (_key, (g, project_id, label, session_ids)) in &project_map.items {
        let mut obj = Map::new();
        obj.insert("projectId".to_string(), json!(project_id));
        obj.insert("project".to_string(), json!(label));
        obj.insert("sessions".to_string(), json!(session_ids.len() as i64));
        finish_fields(&mut obj, g, total);
        by_project_items.push((
            g.tokens.total(),
            g.calls,
            g.rows.len() as i64,
            Value::Object(obj),
        ));
    }
    let by_project = sorted_values(by_project_items);

    let mut by_month_items: Vec<(String, Value)> = Vec::new();
    for (month, (g, key)) in &month_map.items {
        let mut obj = Map::new();
        obj.insert("month".to_string(), json!(key));
        finish_fields(&mut obj, g, total);
        by_month_items.push((month.clone(), Value::Object(obj)));
    }
    by_month_items.sort_by(|a, b| b.0.cmp(&a.0));
    let by_month: Vec<Value> = by_month_items.into_iter().map(|x| x.1).collect();

    let mut by_day_items: Vec<(String, Value)> = Vec::new();
    for (day, (g, key)) in &day_map.items {
        let mut obj = Map::new();
        obj.insert("day".to_string(), json!(key));
        finish_fields(&mut obj, g, total);
        by_day_items.push((day.clone(), Value::Object(obj)));
    }
    by_day_items.sort_by(|a, b| b.0.cmp(&a.0));
    let by_day: Vec<Value> = by_day_items.into_iter().map(|x| x.1).collect();

    let row_keys: HashSet<&str> = atoms.iter().map(|a| a.row_key.as_str()).collect();
    let session_ids: HashSet<&str> = atoms.iter().map(|a| a.session_id.as_str()).collect();

    let st = &ledger.stats;
    let stats_json = json!({
        "sessionsTotal": st.sessions_total,
        "v2Sessions": st.v2_sessions,
        "legacySessions": st.legacy_sessions,
        "storedRows": st.stored_rows,
        "storedAssistantRows": st.stored_assistant_rows,
        "storedCompactionRows": st.stored_compaction_rows,
        "legacyStoredRows": st.legacy_stored_rows,
        "tokenlessRows": st.tokenless_rows,
        "tokenlessErrorRows": st.tokenless_error_rows,
        "residualRows": st.residual_rows,
        "failedResidualRows": st.failed_residual_rows,
        "unattributedResidualRows": st.unattributed_residual_rows,
        "residualTokens": tokens_json(&st.residual_tokens),
        "residualTokenTotal": st.residual_token_total,
        "residualCost": st.residual_cost,
        "toolPartsTotal": st.tool_parts_total,
        "toolPartsWithoutTokens": st.tool_parts_without_tokens,
        "orphanMessageRows": st.orphan_message_rows,
    });

    json!({
        "schema": ledger.schema,
        "version": ledger.version,
        "generatedAt": now_ms(),
        "meta": {
            "dbPath": ledger.db_path,
            "dbSize": ledger.db_size,
            "asOf": as_of,
            "timezone": ledger.timezone,
            "offsetMinutes": ledger.offset_minutes,
        },
        "range": {
            "from": o.from,
            "until": o.until,
            "untilExplicit": until_explicit,
            "asOf": as_of,
            "activeFirst": if active_first != 0.0 { json!(active_first) } else { Value::Null },
            "activeLast": if active_last != 0.0 { json!(active_last) } else { Value::Null },
            "historyFirst": ledger.first_record_time,
            "historyLast": ledger.last_record_time,
        },
        "filters": {
            "session": o.session,
            "family": o.family,
            "project": o.project,
            "model": o.model,
            "provider": o.provider,
            "agent": o.agent,
            "tool": o.tool,
            "purpose": o.purpose,
        },
        "scope": {
            "sessionsTotal": sessions_total,
            "sessionsInScope": sessions_in_scope,
            "sessionMatched": session_matched,
            "projectMatched": project_matched,
            "note": note,
        },
        "totals": {
            "tokens": tokens_json(&total_tok),
            "total": total,
            "input": total_tok.input,
            "output": total_tok.output,
            "reasoning": total_tok.reasoning,
            "cacheRead": total_tok.cache_read,
            "cacheWrite": total_tok.cache_write,
            "prompt": prompt,
            "completion": completion,
            "uncached": uncached,
            "cost": total_cost,
            "cacheReadShareOfPrompt": cache_read_share,
        },
        "byPurpose": by_purpose,
        "byModel": by_model,
        "byProvider": by_provider,
        "byAgent": by_agent,
        "bySession": by_session,
        "byProject": by_project,
        "byMonth": by_month,
        "byDay": by_day,
        "counts": {
            "atoms": atoms.len() as i64,
            "rowsIncluded": row_keys.len() as i64,
            "sessionsIncluded": session_ids.len() as i64,
        },
        "data": {
            "stats": stats_json,
            "balanced": ledger.balanced,
            "warnings": ledger.warnings,
            "aggregateTotals": tokens_json(&ledger.aggregate_totals),
            "ledgerTotals": tokens_json(&ledger.ledger_totals),
            "aggregateCost": ledger.aggregate_cost,
            "ledgerCost": ledger.ledger_cost,
        },
        "residual": {
            "tokens": tokens_json(&st.residual_tokens),
            "total": st.residual_token_total,
            "cost": st.residual_cost,
            "failedCalls": st.failed_residual_rows,
            "unattributedChunks": st.unattributed_residual_rows,
        },
        "options": {
            "detail": o.detail,
            "daily": o.daily,
            "top": o.top,
            "json": o.json,
        },
    })
}
