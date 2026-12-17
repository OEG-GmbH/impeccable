//! JS: live-copy-edit-agent.mjs. Applies staged live copy-edit batches
//! through the chat agent that is running live mode, or the deterministic mock
//! provider used by tests. Apply never starts an agent CLI (REN-2728, #1703).

use crate::event_validation::truthy;
use crate::manual_edits::evidence::{arr, is_path_inside_or_equal};
use crate::util::{exists, jsp, Env};
use impeccable_common::proc;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::process::{Command, Stdio};

/// JS: parseCopyEditBatchResult(text)
pub fn parse_copy_edit_batch_result(text: &str) -> Option<Value> {
    let parsed = parse_copy_edit_agent_result(text)?;
    match parsed.get("status").and_then(|s| s.as_str()) {
        Some("done") | Some("partial") | Some("error") => Some(normalize_batch_result(&parsed)),
        _ => None,
    }
}

/// JS: runCopyEditBatchAgent(batch, opts)
#[allow(clippy::too_many_arguments)]
pub fn run_copy_edit_batch_agent(
    batch: &Value,
    cwd: &str,
    env: &Env,
    provider: Option<&str>,
    _timeout_ms: Option<f64>,
    apply_batch_to_source: Option<&mut dyn FnMut(&Value, Option<&Value>) -> Result<Value, String>>,
    chat_available: Option<&dyn Fn() -> bool>,
) -> Result<Value, String> {
    let provider: Option<String> = match provider {
        Some(p) if !p.is_empty() => Some(p.to_string()),
        _ => choose_copy_edit_agent(env, chat_available),
    };
    let provider = provider.unwrap_or_default();
    if let Some(message) = removed_agent_message(&provider) {
        return Err(message);
    }
    if provider == "mock" {
        let delay_ms = env_number(env, "IMPECCABLE_LIVE_COPY_AGENT_MOCK_DELAY_MS");
        if delay_ms > 0.0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms as u64));
        }
        return mock_batch_result(batch, env, cwd);
    }
    if provider == "chat" {
        let Some(cb) = apply_batch_to_source else {
            return Err(NO_CHAT_SESSION.to_string());
        };
        let repair = match batch.get("repair") {
            Some(v) if truthy(Some(v)) => Some(v.clone()),
            _ => None,
        };
        let raw = cb(batch, repair.as_ref())?;
        let raw = if truthy(Some(&raw)) { raw } else { json!({}) };
        return Ok(normalize_batch_result(&raw));
    }
    if provider.is_empty() {
        return Err(NO_CHAT_SESSION.to_string());
    }
    Err(format!(
        "Unsupported live copy-edit AI runner: {}",
        provider
    ))
}

fn env_number(env: &Env, key: &str) -> f64 {
    match env.get(key) {
        Some(v) if !v.is_empty() => {
            let n = impeccable_core::js::string_to_number(v);
            if n.is_nan() {
                f64::NAN
            } else {
                n
            }
        }
        _ => 0.0,
    }
}

// ---------------------------------------------------------------------------
// Post-apply checks
// ---------------------------------------------------------------------------

static MARKER_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?m)^\s*(?:<!--|\{/\*)\s*impeccable-carbonize-(?:start|end)\b|^\s*(?:<!--|\{/\*)\s*impeccable-variants-(?:start|end)\b",
    )
    .unwrap()
});
static ATTR_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\bdata-impeccable-(?:variants?|original-text|editable|text-wrap)\s*=").unwrap()
});

/// JS: runCopyEditPostApplyChecks({ cwd, files })
pub fn run_copy_edit_post_apply_checks(cwd: &str, files: &[String]) -> Value {
    let mut failures: Vec<Value> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();
    let mut seen: HashSet<&String> = HashSet::new();
    let unique_files: Vec<&String> = files
        .iter()
        .filter(|f| !impeccable_context::util::js_trim(f).is_empty())
        .filter(|f| seen.insert(f))
        .collect();

    for relative_file in unique_files {
        let file = jsp::resolve(cwd, &[relative_file]);
        if !is_path_inside_or_equal(cwd, &file) || !exists(&file) {
            warnings
                .push(json!({ "file": relative_file, "reason": "file_missing_or_outside_cwd" }));
            continue;
        }
        let content = match std::fs::read(&file) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                failures.push(json!({
                    "file": relative_file,
                    "reason": "read_failed",
                    "message": impeccable_context::util::node_read_error(&file, &e),
                }));
                continue;
            }
        };
        if let Some(marker) = find_leftover_impeccable_marker(&content) {
            failures.push(json!({
                "file": relative_file,
                "reason": "leftover_impeccable_marker",
                "marker": marker,
            }));
        }
        if relative_file.ends_with(".json") {
            if serde_json::from_str::<Value>(&content).is_err() {
                let message = crate::json_error::json_parse_error(&content)
                    .unwrap_or_else(|| "Unexpected token".to_string());
                failures.push(json!({
                    "file": relative_file,
                    "reason": "invalid_json",
                    "message": message,
                }));
            }
        }
        if let Some(check) = check_framework_source_syntax(cwd, relative_file, &file) {
            if let Some(failure) = check.get("failure") {
                failures.push(failure.clone());
            }
            if let Some(warning) = check.get("warning") {
                warnings.push(warning.clone());
            }
        }
        if relative_file.ends_with(".mjs")
            || relative_file.ends_with(".cjs")
            || relative_file.ends_with(".js")
        {
            if let Ok(check) = Command::new(proc::node_exe())
                .arg("--check")
                .arg(&file)
                .current_dir(cwd)
                .output()
            {
                if !check.status.success() {
                    let stderr = String::from_utf8_lossy(&check.stderr).into_owned();
                    let stdout = String::from_utf8_lossy(&check.stdout).into_owned();
                    let message = if !stderr.is_empty() { stderr } else { stdout };
                    failures.push(json!({
                        "file": relative_file,
                        "reason": "invalid_js",
                        "message": impeccable_context::util::js_trim(&message),
                    }));
                }
            }
            // A missing `node` cannot report a syntax error; skip the check.
        }
    }
    if let Some(validation) = run_manual_edit_validation_script(cwd) {
        if let Some(failure) = validation.get("failure") {
            failures.push(failure.clone());
        }
        if let Some(warning) = validation.get("warning") {
            warnings.push(warning.clone());
        }
    }
    json!({
        "ok": failures.is_empty(),
        "failures": failures,
        "warnings": warnings,
    })
}

/// JS: checkFrameworkSourceSyntax(relativeFile, content). `@babel/parser` is a
/// Node dependency, so the parse runs in a short `node -e` script that resolves
/// the parser from the project. A missing node or parser reproduces the JS
/// `require` failure path (`syntax_parser_unavailable`).
fn check_framework_source_syntax(cwd: &str, relative_file: &str, absolute: &str) -> Option<Value> {
    if !(relative_file.ends_with(".jsx")
        || relative_file.ends_with(".tsx")
        || relative_file.ends_with(".ts"))
    {
        return None;
    }
    let mut plugins = vec!["jsx"];
    if relative_file.ends_with(".ts") || relative_file.ends_with(".tsx") {
        plugins.push("typescript");
    }
    let script = r#"
const { createRequire } = require('node:module');
const fs = require('node:fs');
let parser;
try {
  parser = createRequire(process.env.IMPECCABLE_SYNTAX_CWD + '/noop.js')('@babel/parser');
} catch {
  process.exit(3);
}
const content = fs.readFileSync(process.env.IMPECCABLE_SYNTAX_FILE, 'utf-8');
const plugins = JSON.parse(process.env.IMPECCABLE_SYNTAX_PLUGINS);
try {
  parser.parse(content, { sourceType: 'module', plugins, errorRecovery: false });
  process.exit(0);
} catch (err) {
  process.stderr.write(err.message || String(err));
  process.exit(4);
}
"#;
    let output = Command::new(proc::node_exe())
        .arg("-e")
        .arg(script)
        .current_dir(cwd)
        .env("IMPECCABLE_SYNTAX_CWD", cwd)
        .env("IMPECCABLE_SYNTAX_FILE", absolute)
        .env(
            "IMPECCABLE_SYNTAX_PLUGINS",
            serde_json::to_string(&plugins).unwrap_or_else(|_| "[]".into()),
        )
        .output();
    let Ok(output) = output else {
        return Some(json!({
            "warning": { "file": relative_file, "reason": "syntax_parser_unavailable" }
        }));
    };
    match output.status.code() {
        Some(0) => None,
        Some(4) => {
            let message = String::from_utf8_lossy(&output.stderr).into_owned();
            Some(json!({
                "failure": {
                    "file": relative_file,
                    "reason": "invalid_source_syntax",
                    "message": message,
                }
            }))
        }
        _ => Some(json!({
            "warning": { "file": relative_file, "reason": "syntax_parser_unavailable" }
        })),
    }
}

/// JS: findLeftoverImpeccableMarker(content)
fn find_leftover_impeccable_marker(content: &str) -> Option<String> {
    if let Some(m) = MARKER_RE.find(content) {
        return Some(m.as_str().to_string());
    }
    for line in content.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        for m in ATTR_RE.find_iter(line) {
            if !is_inside_quoted_literal(line, m.start()) {
                return Some(m.as_str().to_string());
            }
        }
    }
    None
}

/// JS: isInsideQuotedLiteral(line, index)
fn is_inside_quoted_literal(line: &str, index: usize) -> bool {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if i >= index {
            break;
        }
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' || ch == '`' {
            quote = Some(ch);
        }
    }
    quote.is_some()
}

/// JS: runManualEditValidationScript(cwd)
fn run_manual_edit_validation_script(cwd: &str) -> Option<Value> {
    let script = read_manual_edit_validation_script(cwd)?;
    // JS: spawnSync(script, { shell: true }): /bin/sh -c on unix, cmd.exe on
    // Windows.
    let comspec = std::env::var("ComSpec").ok();
    let child = proc::shell(&script, comspec.as_deref())
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            return Some(json!({
                "failure": {
                    "file": "package.json",
                    "reason": "manual_edit_validation_failed",
                    "message": e.to_string(),
                }
            }));
        }
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(30_000);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    return Some(json!({
                        "failure": {
                            "file": "package.json",
                            "reason": "manual_edit_validation_failed",
                            "message": format!("spawnSync {} ETIMEDOUT", script),
                        }
                    }));
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => {
                return Some(json!({
                    "failure": {
                        "file": "package.json",
                        "reason": "manual_edit_validation_failed",
                        "message": e.to_string(),
                    }
                }));
            }
        }
    }
    let output = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            return Some(json!({
                "failure": {
                    "file": "package.json",
                    "reason": "manual_edit_validation_failed",
                    "message": e.to_string(),
                }
            }));
        }
    };
    if output.status.success() {
        return None;
    }
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let joined: Vec<String> = [stderr, stdout]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    Some(json!({
        "failure": {
            "file": "package.json",
            "reason": "manual_edit_validation_failed",
            "message": impeccable_context::util::js_trim(&joined.join("\n")),
        }
    }))
}

fn read_manual_edit_validation_script(cwd: &str) -> Option<String> {
    let pkg_path = jsp::join(&[cwd, "package.json"]);
    if !exists(&pkg_path) {
        return None;
    }
    let raw = std::fs::read(&pkg_path).ok()?;
    let pkg: Value = serde_json::from_str(&String::from_utf8_lossy(&raw)).ok()?;
    let script = pkg
        .get("scripts")
        .and_then(|s| s.get("impeccable:manual-edit-validate"))?;
    match script {
        Value::String(s) if !impeccable_context::util::js_trim(s).is_empty() => Some(s.clone()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Result normalization / mock
// ---------------------------------------------------------------------------

/// JS: normalizeBatchResult(result)
fn normalize_batch_result(result: &Value) -> Value {
    let status = match result.get("status").and_then(|s| s.as_str()) {
        Some("partial") => "partial",
        Some("error") => "error",
        _ => "done",
    };
    let applied_entry_ids: Vec<Value> = match result.get("appliedEntryIds") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|v| matches!(v, Value::String(_)))
            .cloned()
            .collect(),
        _ => vec![],
    };
    let failed: Vec<Value> = match result.get("failed") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|item| truthy(Some(item)))
            .map(|item| {
                let mut m = Map::new();
                let entry_id = item
                    .get("entryId")
                    .filter(|v| truthy(Some(v)))
                    .or_else(|| item.get("id").filter(|v| truthy(Some(v))))
                    .cloned()
                    .unwrap_or(Value::Null);
                m.insert("entryId".into(), entry_id);
                let reason = item
                    .get("reason")
                    .filter(|v| truthy(Some(v)))
                    .or_else(|| item.get("message").filter(|v| truthy(Some(v))))
                    .cloned()
                    .unwrap_or(json!("failed"));
                m.insert("reason".into(), reason);
                m.insert(
                    "candidates".into(),
                    Value::Array(match item.get("candidates") {
                        Some(Value::Array(c)) => c.clone(),
                        _ => vec![],
                    }),
                );
                Value::Object(m)
            })
            .collect(),
        _ => vec![],
    };
    let files: Vec<Value> = match result.get("files") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|v| matches!(v, Value::String(_)))
            .cloned()
            .collect(),
        _ => vec![],
    };
    let notes: Vec<Value> = match result.get("notes") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|v| matches!(v, Value::String(_)))
            .cloned()
            .collect(),
        _ => vec![],
    };
    let warnings: Vec<Value> = match result.get("warnings") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|v| truthy(Some(v)))
            .map(|w| match w {
                Value::String(s) => json!({ "message": s }),
                other => other.clone(),
            })
            .filter(|w| w.is_object() || w.is_array())
            .collect(),
        _ => vec![],
    };
    let mut m = Map::new();
    m.insert("status".into(), json!(status));
    m.insert(
        "message".into(),
        match result.get("message") {
            Some(v) if truthy(Some(v)) => v.clone(),
            _ => Value::Null,
        },
    );
    m.insert("appliedEntryIds".into(), Value::Array(applied_entry_ids));
    m.insert("failed".into(), Value::Array(failed));
    m.insert("files".into(), Value::Array(files));
    m.insert("notes".into(), Value::Array(notes));
    m.insert("warnings".into(), Value::Array(warnings));
    Value::Object(m)
}

/// JS: mockBatchResult(batch, env, cwd)
fn mock_batch_result(batch: &Value, env: &Env, cwd: &str) -> Result<Value, String> {
    apply_mock_writes(env, cwd)?;
    if let Some(raw) = env.get("IMPECCABLE_LIVE_COPY_AGENT_MOCK_RESULT") {
        if !raw.is_empty() {
            if let Some(parsed) = parse_copy_edit_batch_result(raw) {
                return Ok(parsed);
            }
            return Err("Invalid IMPECCABLE_LIVE_COPY_AGENT_MOCK_RESULT JSON".to_string());
        }
    }
    let applied: Vec<Value> = arr(batch.get("entries"))
        .iter()
        .filter_map(|e| e.get("id").cloned())
        .filter(|v| truthy(Some(v)))
        .collect();
    Ok(json!({
        "status": "done",
        "appliedEntryIds": applied,
        "failed": [],
        "files": [],
        "notes": ["mock copy-edit batch result"],
    }))
}

/// JS: applyMockWrites(env, cwd)
fn apply_mock_writes(env: &Env, cwd: &str) -> Result<(), String> {
    let Some(raw) = env.get("IMPECCABLE_LIVE_COPY_AGENT_MOCK_WRITES") else {
        return Ok(());
    };
    if raw.is_empty() {
        return Ok(());
    }
    let writes: Option<Value> = serde_json::from_str(raw).ok();
    let Some(Value::Object(writes)) = writes else {
        return Err("Invalid IMPECCABLE_LIVE_COPY_AGENT_MOCK_WRITES JSON".to_string());
    };
    for (relative_file, content) in writes {
        let Value::String(content) = content else {
            continue;
        };
        let absolute = jsp::resolve(cwd, &[&relative_file]);
        if !is_path_inside_or_equal(cwd, &absolute) {
            continue;
        }
        if let Some(parent) = std::path::Path::new(&absolute).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&absolute, content);
    }
    Ok(())
}

/// JS: parseCopyEditAgentResult(text)
pub fn parse_copy_edit_agent_result(text: &str) -> Option<Value> {
    let trimmed = impeccable_context::util::js_trim(text);
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(parsed_outer) = serde_json::from_str::<Value>(trimmed) {
        if truthy(Some(&parsed_outer)) {
            if let Some(Value::String(inner)) = parsed_outer.get("result") {
                if let Some(nested) = parse_copy_edit_agent_result(inner) {
                    return Some(nested);
                }
            }
            if matches!(
                parsed_outer.get("status").and_then(|s| s.as_str()),
                Some("done") | Some("partial") | Some("error")
            ) {
                return Some(parsed_outer);
            }
        }
    }
    // `/\{[\s\S]*\}/`: the first `{` through the last `}`.
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end < start {
        return None;
    }
    let parsed: Value = serde_json::from_str(&trimmed[start..=end]).ok()?;
    if matches!(
        parsed.get("status").and_then(|s| s.as_str()),
        Some("done") | Some("partial") | Some("error")
    ) {
        return Some(parsed);
    }
    None
}
// ---------------------------------------------------------------------------
// Provider selection
// ---------------------------------------------------------------------------

/// What Apply says when no chat session is polling to take the edits.
pub const NO_CHAT_SESSION: &str =
    "Apply needs your chat agent: start live mode in your chat, then press Apply again.";

/// `codex` and `claude` once named an agent CLI that Apply started on its own.
/// That route is gone; naming it gets one line saying so.
fn removed_agent_message(provider: &str) -> Option<String> {
    matches!(provider, "codex" | "claude").then(|| {
        format!(
            "IMPECCABLE_LIVE_COPY_AGENT={provider} was removed: Apply no longer starts an agent CLI. Unset it and start live mode in your chat."
        )
    })
}

/// Why Apply cannot start, checked before any staged edit is touched: a
/// removed agent, or `auto`/`chat` with no chat session polling.
pub fn apply_refusal(env: &Env, chat_available: &dyn Fn() -> bool) -> Option<String> {
    let mode = env
        .get("IMPECCABLE_LIVE_COPY_AGENT")
        .map(|raw| impeccable_context::util::js_trim(raw).to_lowercase())
        .filter(|mode| !mode.is_empty())
        .unwrap_or_else(|| "auto".to_string());
    if let Some(message) = removed_agent_message(&mode) {
        return Some(message);
    }
    (matches!(mode.as_str(), "auto" | "chat") && !chat_available())
        .then(|| NO_CHAT_SESSION.to_string())
}

/// JS: chooseCopyEditAgent({ env, chatAvailable }). `auto` (the default) and
/// `chat` mean the chat agent; `mock` and `off` are for tests.
pub fn choose_copy_edit_agent(
    env: &Env,
    chat_available: Option<&dyn Fn() -> bool>,
) -> Option<String> {
    let raw = env
        .get("IMPECCABLE_LIVE_COPY_AGENT")
        .cloned()
        .unwrap_or_default();
    // Fork: with no variable the engine never starts `codex` or `claude` itself
    // (upstream defaults to "auto", which probes and then runs them). They stay
    // available through an explicit IMPECCABLE_LIVE_COPY_AGENT=codex|claude|auto.
    let mode = if raw.is_empty() {
        "chat".to_string()
    } else {
        impeccable_context::util::js_trim(&raw).to_lowercase()
    };
    let chat = || chat_available.map(|f| f()).unwrap_or(false);
    match mode.as_str() {
        "mock" => Some("mock".to_string()),
        "codex" | "claude" => Some(mode),
        "auto" | "chat" if chat() => Some("chat".to_string()),
        _ => None,
    }
}
<<<<<<< HEAD

fn command_exists(command: &str) -> bool {
    Command::new(command)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

static COMMAND_AUTH_CACHE: Lazy<Mutex<std::collections::HashMap<String, bool>>> =
    Lazy::new(|| Mutex::new(std::collections::HashMap::new()));

fn command_authed(command: &str) -> bool {
    if let Ok(cache) = COMMAND_AUTH_CACHE.lock() {
        if let Some(v) = cache.get(command) {
            return *v;
        }
    }
    let ok = compute_command_authed(command);
    if let Ok(mut cache) = COMMAND_AUTH_CACHE.lock() {
        cache.insert(command.to_string(), ok);
    }
    ok
}

fn compute_command_authed(command: &str) -> bool {
    if !command_exists(command) {
        return false;
    }
    if command == "codex" {
        return true;
    }
    if command != "claude" {
        return false;
    }
    let child = Command::new("claude")
        .args(["--print", "--output-format", "json", "ping"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(10_000);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(_) => return false,
        }
    }
    let Ok(output) = child.wait_with_output() else {
        return false;
    };
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stdout = impeccable_context::util::js_trim(&stdout).to_string();
    if !output.status.success() {
        return false;
    }
    if stdout.is_empty() {
        return true;
    }
    let parsed = serde_json::from_str::<Value>(&stdout).ok().or_else(|| {
        let start = stdout.find('{')?;
        let end = stdout.rfind('}')?;
        serde_json::from_str::<Value>(&stdout[start..=end]).ok()
    });
    match parsed {
        Some(v) if v.get("is_error") == Some(&Value::Bool(true)) => false,
        _ => true,
    }
}

/// JS: describeNoProviderError({ exists, chatAvailable, env })
pub fn describe_no_provider_error(env: &Env, chat_available: bool) -> String {
    let mut lines = vec!["No live copy-edit AI runner is available.".to_string()];
    if command_exists("claude") {
        if env
            .get("CLAUDE_CODE_OAUTH_TOKEN")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
        {
            lines.push("  • Claude CLI: installed; CLAUDE_CODE_OAUTH_TOKEN is set but the CLI still rejected it. The token may be expired or invalid.".into());
        } else {
            lines.push("  • Claude CLI: installed but not selected. If Apply still fails, the subprocess may be unable to read your `claude /login` credentials (on macOS, the Keychain can be unreachable from a no-TTY child).".into());
            lines.push("      Headless fix: run `claude setup-token` once, then `export CLAUDE_CODE_OAUTH_TOKEN=<the printed sk-ant-oat01-… token>` before starting `impeccable live-server`.".into());
            lines.push("      Alternative: `export ANTHROPIC_API_KEY=<key>` if you have console.anthropic.com credits.".into());
        }
    } else {
        lines.push("  • Claude CLI: not installed.".into());
    }
    if command_exists("codex") {
        lines.push(
            "  • Codex CLI: installed. If Apply still fails, run `codex login` to authenticate."
                .into(),
        );
    } else {
        lines.push("  • Codex CLI: not installed.".into());
    }
    if chat_available {
        lines.push("  • Chat: an Impeccable live session is polling but selection chose another provider — unexpected; please report.".into());
    } else {
        lines.push("  • Chat: no Impeccable live session is currently polling on this server. Start Impeccable live in your chat to route Apply through the chat agent.".into());
    }
    lines.push("Fix one of the above, or set IMPECCABLE_LIVE_COPY_AGENT=mock for tests.".into());
    lines.join("\n")
}

/// JS: extractRunnerErrorMessage(output, command)
pub fn extract_runner_error_message(output: &str, command: &str) -> Option<String> {
    let text = impeccable_context::util::js_trim(output);
    if text.is_empty() {
        return None;
    }
    let mut candidates: Vec<Value> = Vec::new();
    let direct = serde_json::from_str::<Value>(text).ok();
    if let Some(d) = &direct {
        candidates.push(d.clone());
    }
    // `/\{[\s\S]*\}\s*$/`
    if let Some(start) = text.find('{') {
        let trimmed_end = text.trim_end();
        if trimmed_end.ends_with('}') {
            if let Ok(tail) = serde_json::from_str::<Value>(&trimmed_end[start..]) {
                if direct.as_ref() != Some(&tail) {
                    candidates.push(tail);
                }
            }
        }
    }
    for parsed in &candidates {
        if !parsed.is_object() && !parsed.is_array() {
            continue;
        }
        if parsed.get("is_error") == Some(&Value::Bool(true)) {
            if let Some(Value::String(result)) = parsed.get("result") {
                let t = impeccable_context::util::js_trim(result);
                if !t.is_empty() {
                    return Some(format!("{} CLI: {}", command, t));
                }
            }
        }
        if let Some(Value::String(message)) = parsed.get("message") {
            let t = impeccable_context::util::js_trim(message);
            if !t.is_empty() {
                return Some(format!("{} CLI: {}", command, t));
            }
        }
        if let Some(Value::String(error)) = parsed.get("error") {
            let t = impeccable_context::util::js_trim(error);
            if !t.is_empty() {
                return Some(format!("{} CLI: {}", command, t));
            }
        }
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| impeccable_context::util::js_trim(l.strip_suffix('\r').unwrap_or(l)))
        .filter(|l| !l.is_empty())
        .collect();
    if let Some(last) = lines.last() {
        if !last.is_empty() && utf16_len(last) < 400 {
            return Some(format!("{}: {}", command, last));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Subprocess runners
// ---------------------------------------------------------------------------

fn run_codex(
    prompt: &str,
    cwd: &str,
    env: &Env,
    result_path: &str,
    log_path: &str,
    timeout_ms: Option<f64>,
) -> Result<(), String> {
    let effort = match env.get("IMPECCABLE_LIVE_COPY_AGENT_EFFORT") {
        Some(v) if !v.is_empty() => v.clone(),
        _ => "low".to_string(),
    };
    let mut args: Vec<String> = vec![
        "exec".into(),
        "--cd".into(),
        cwd.to_string(),
        "--dangerously-bypass-approvals-and-sandbox".into(),
        "--ephemeral".into(),
        "--output-last-message".into(),
        result_path.to_string(),
        "-c".into(),
        format!("model_reasoning_effort=\"{}\"", effort),
    ];
    if let Some(model) = env.get("IMPECCABLE_LIVE_COPY_AGENT_MODEL") {
        if !model.is_empty() {
            args.push("--model".into());
            args.push(model.clone());
        }
    }
    args.push("-".into());
    run_agent_process("codex", &args, prompt, cwd, env, log_path, timeout_ms, None)
}

fn run_claude(
    prompt: &str,
    cwd: &str,
    env: &Env,
    result_path: &str,
    log_path: &str,
    timeout_ms: Option<f64>,
) -> Result<(), String> {
    let mut args: Vec<String> = vec![
        "--print".into(),
        "--permission-mode".into(),
        "bypassPermissions".into(),
        "--output-format".into(),
        "json".into(),
    ];
    if let Some(model) = env.get("IMPECCABLE_LIVE_COPY_AGENT_MODEL") {
        if !model.is_empty() {
            args.push("--model".into());
            args.push(model.clone());
        }
    }
    run_agent_process(
        "claude",
        &args,
        prompt,
        cwd,
        env,
        log_path,
        timeout_ms,
        Some(result_path),
    )
}

#[allow(clippy::too_many_arguments)]
fn run_agent_process(
    command: &str,
    args: &[String],
    stdin_text: &str,
    cwd: &str,
    env: &Env,
    log_path: &str,
    timeout_ms: Option<f64>,
    mirror_output_path: Option<&str>,
) -> Result<(), String> {
    let timeout_ms = timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    let mut cmd = Command::new(command);
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Err(e.to_string()),
    };

    let log = std::sync::Arc::new(Mutex::new(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .ok(),
    ));

    if let Some(mut sink) = child.stdin.take() {
        let text = stdin_text.to_string();
        std::thread::spawn(move || {
            let _ = sink.write_all(text.as_bytes());
        });
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_log = log.clone();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout {
            use std::io::Read;
            let mut chunk = [0u8; 8192];
            loop {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if let Ok(mut f) = out_log.lock() {
                            if let Some(f) = f.as_mut() {
                                let _ = f.write_all(&chunk[..n]);
                            }
                        }
                    }
                }
            }
        }
        buf
    });
    let err_log = log.clone();
    let err_handle = std::thread::spawn(move || {
        if let Some(mut s) = stderr {
            use std::io::Read;
            let mut chunk = [0u8; 8192];
            loop {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut f) = err_log.lock() {
                            if let Some(f) = f.as_mut() {
                                let _ = f.write_all(&chunk[..n]);
                            }
                        }
                    }
                }
            }
        }
    });

    let deadline =
        std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms.max(0.0) as u64);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    break Err(format!(
                        "AI copy-edit worker timed out after {}ms",
                        impeccable_context::util::js_number_to_string(timeout_ms)
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => break Err(e.to_string()),
        }
    };
    let output = out_handle.join().unwrap_or_default();
    let _ = err_handle.join();
    let output = String::from_utf8_lossy(&output).into_owned();
    let status = status?;
    if status.success() {
        if let Some(path) = mirror_output_path {
            let _ = std::fs::write(path, &output);
        }
        return Ok(());
    }
    if let Some(hint) = extract_runner_error_message(&output, command) {
        return Err(hint);
    }
    // Node's `signal` is null for Windows children; only unix has one.
    #[cfg(unix)]
    let signal = {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    };
    #[cfg(not(unix))]
    let signal: Option<i32> = None;
    let what = match signal {
        Some(sig) => proc::signal_name(sig),
        None => status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "null".to_string()),
    };
    Err(format!("{} exited with {}", command, what))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fork: without IMPECCABLE_LIVE_COPY_AGENT the engine never starts codex or claude.
    // Fake `codex` and `claude` on PATH leave a marker when they are run at all, even
    // for `--version`.
    #[test]
    fn copy_edit_agent_defaults_to_chat_and_never_runs_a_cli() {
        let dir = mkdtemp("impeccable-fake-cli-").unwrap();
        let marker = jsp::join(&[&dir, "ran"]);
        for name in ["codex", "claude"] {
            let path = jsp::join(&[&dir, name]);
            std::fs::write(&path, format!("#!/bin/sh\necho {name} >> '{marker}'\nexit 0\n")).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let old_path = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{dir}:{old_path}"));

        let env = Env::new();
        let chat_yes = || true;
        let chat_no = || false;
        let chosen = choose_copy_edit_agent(&env, Some(&chat_yes));
        let none = choose_copy_edit_agent(&env, Some(&chat_no));
        let none_without_chat = choose_copy_edit_agent(&env, None);
        // The explicit variable still reaches the CLI (it only checks `--version`).
        let mut explicit = Env::new();
        explicit.insert("IMPECCABLE_LIVE_COPY_AGENT".to_string(), "codex".to_string());
        let explicit_choice = choose_copy_edit_agent(&explicit, None);
        let ran_after_explicit = std::fs::read_to_string(&marker).unwrap_or_default();

        std::env::set_var("PATH", old_path);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(chosen.as_deref(), Some("chat"));
        assert_eq!(none, None);
        assert_eq!(none_without_chat, None);
        assert_eq!(explicit_choice.as_deref(), Some("codex"));
        // Only the explicit choice ran a CLI; the three default calls ran nothing.
        assert_eq!(ran_after_explicit.trim(), "codex", "{ran_after_explicit:?}");
    }
}
=======
>>>>>>> 476a2f7f355f3787f9239d553344305d546c070d
