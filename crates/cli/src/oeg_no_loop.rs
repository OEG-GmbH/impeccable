//! Fork: Loop is removed from this OEG build.
//!
//! Upstream's Loop downloads a desktop app, signs the user in to the
//! impeccable service, keeps a WebSocket to it open and registers a remote
//! MCP server in every agent harness. None of that may run here. The modules
//! that implemented it (loop_connect, loop_install, loop_listen, loop_signin,
//! designer, designer_hook) are deleted; this module answers the few questions
//! the remaining code still asks, always with "no Loop".

use impeccable_common::Io;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, String>;

pub(crate) const OEG_LOOP_REMOVED_MSG: &str =
    "impeccable loop: im OEG-Fork entfernt (lädt eine App herunter und verbindet einen entfernten MCP-Server)";

fn removed<T>() -> Result<T> {
    Err(OEG_LOOP_REMOVED_MSG.to_string())
}

/// Columns of upstream's Loop harness table; the fork offers no rows.
#[allow(dead_code)]
pub(crate) struct LoopHarness {
    pub harness: &'static str,
    pub label: &'static str,
    pub rule_file: &'static str,
    pub mcp: &'static str,
    pub wakes_via: Option<&'static str>,
    pub wakes_since: Option<String>,
    pub question_hook: bool,
    pub context: bool,
    pub presence: bool,
    pub approves_tools: bool,
    pub offered: bool,
}

pub(crate) fn loop_harnesses() -> Vec<LoopHarness> {
    Vec::new()
}

pub(crate) fn offered(_harness: &str) -> bool {
    false
}

pub(crate) fn drop_unoffered(_io: &Io) -> Vec<String> {
    Vec::new()
}

pub(crate) fn known_account(_io: &Io) -> bool {
    false
}

pub(crate) fn status(_io: &Io) -> Result<Value> {
    removed()
}

pub(crate) fn loop_enabled_for(_io: &Io, _harness: &str, _root: &Path) -> bool {
    false
}

pub(crate) fn taste_enabled_for(_io: &Io, _harness: &str, _root: &Path) -> bool {
    false
}

pub(crate) fn any_mcp_registered(_io: &Io) -> bool {
    false
}

pub(crate) fn connect_mcp(_io: &Io, _only: Option<&str>) -> (Result<String>, Value, bool) {
    (removed(), Value::Null, false)
}

pub(crate) fn connect_guard(_io: &Io) -> Result<Option<fs::File>> {
    Ok(None)
}

pub(crate) fn mcp_guard(_io: &Io) -> Result<fs::File> {
    removed()
}

/// Upstream uses this to find Codex for Loop's own hook trust; without Loop
/// Codex reviews the hooks itself (`/hooks`).
pub(crate) fn codex(_io: &Io) -> Option<(PathBuf, PathBuf)> {
    None
}

pub(crate) fn launcher_path(_io: &Io) -> Option<PathBuf> {
    None
}

pub(crate) fn write_launcher(_io: &Io) -> Result<()> {
    removed()
}

/// Upstream refreshes Loop's `bin/mcp-engine` and `bin/mcp` here when the engine is
/// consolidated. The fork writes neither and leaves a copy from an earlier upstream
/// install alone, so there is nothing to refresh and consolidation stays clean.
pub(crate) fn write_launcher_with_bytes(
    _io: &Io,
    _bytes: &[u8],
    _version: &str,
    _monotonic: bool,
) -> Result<()> {
    Ok(())
}

pub(crate) fn migrate_claude_taste_to_hook(_io: &Io, _root: &Path) -> Result<()> {
    removed()
}

pub(crate) fn last_loop() -> Option<String> {
    None
}
