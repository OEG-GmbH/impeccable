#!/bin/sh
# Fork guard: every patch of this fork brings its check here, so a merge of
# upstream that drops one turns this script red. It proves that the patches are
# still in the code, not that the engine is free of network access (a URL built
# at run time is invisible to a grep); the behaviour tests under crates/*/tests
# and tests/*.test.mjs do the rest and run outside this script.
#
#   sh tools/fork-guard.sh           run all checks from the repository root
#   sh tools/fork-guard.sh --list    print the need/deny/before checks, run nothing
#                                    (tools/fork-guard-selftest.sh mutates each one)
set -eu

LIST=0
[ "${1:-}" = "--list" ] && LIST=1

fail() {
  # printf, not echo: dash's echo reads \c in a Windows path as "stop here"
  printf '%s\n' "$1"
  exit 1
}

# need <file> <fixed text> <patch>: the patch is still in the code.
need() {
  if [ "$LIST" = 1 ]; then
    printf 'need\t%s\t%s\t%s\n' "$1" "$2" "$3"
    return 0
  fi
  [ -f "$1" ] || fail "fork patch $3: $1 is missing"
  grep -qF -- "$2" "$1" || fail "fork patch $3 is missing: '$2' not in $1"
}

# deny <file> <ERE> <patch> <sample>...: the pattern is back in the code. Every
# sample must match the ERE; the self-test appends each one to the file and
# expects this check to fail.
deny() {
  if [ "$LIST" = 1 ]; then
    f=$1 re=$2 p=$3
    shift 3
    for s in "$@"; do printf 'deny\t%s\t%s\t%s\t%s\n' "$f" "$re" "$p" "$s"; done
    return 0
  fi
  [ -f "$1" ] || fail "fork patch $3: $1 is missing"
  if grep -qE -- "$2" "$1"; then
    fail "fork patch $3 lost: /$2/ found in $1"
  fi
}

# before <file> <text a> <text b> <patch>: a stands before b (both fixed, both present).
before() {
  if [ "$LIST" = 1 ]; then
    printf 'before\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4"
    return 0
  fi
  a=$(grep -nF -- "$2" "$1" | head -1 | cut -d: -f1)
  b=$(grep -nF -- "$3" "$1" | head -1 | cut -d: -f1)
  if [ -z "$a" ] || [ -z "$b" ] || [ "$a" -ge "$b" ]; then
    fail "fork patch $4 lost: '$2' is not before '$3' in $1"
  fi
}

if [ "$LIST" = 0 ]; then
  { [ -f Cargo.toml ] && [ -d crates ]; } || fail "engine source missing (Cargo.toml, crates)"
fi

# a) account, Pro, OAuth and uploads are off for good
need crates/account/src/lib.rs 'pub const OEG_ACCOUNT_DISABLED: bool = true;' a
need crates/account/src/pro/mod.rs 'if crate::OEG_ACCOUNT_DISABLED {' a
need crates/account/src/http.rs 'return Err(ApiError::Network(crate::OEG_DISABLED_MSG.into()));' a
need crates/cli/src/router.rs 'if impeccable_account::OEG_ACCOUNT_DISABLED =>' a
need crates/cli/src/setup_report.rs 'impeccable_account::OEG_ACCOUNT_DISABLED ||' a
need crates/cli/src/setup_report.rs 'if !impeccable_account::OEG_ACCOUNT_DISABLED && impeccable_account::taste::wanted_for(io, focus) {' a
need crates/cli/src/router.rs '| "switches-refresh" | "agent-lines-refresh" | "try"' a
before crates/cli/src/router.rs 'if impeccable_account::OEG_ACCOUNT_DISABLED =>' '"try" => crate::try_target::run(rest, io),' a
need crates/cli/src/router.rs 'if verb == "context" && !impeccable_account::OEG_ACCOUNT_DISABLED {' a
need crates/cli/src/router.rs 'if !impeccable_account::OEG_ACCOUNT_DISABLED && impeccable_account::switches::refresh_wanted(' a
need crates/cli/src/router.rs 'if !impeccable_account::OEG_ACCOUNT_DISABLED && impeccable_account::design_file::claim_refresh(' a
need crates/cli/src/router.rs 'if impeccable_account::OEG_ACCOUNT_DISABLED || !impeccable_account::design_sync::wanted(io, quiet) {' a
if [ "$LIST" = 0 ]; then
  [ "$(grep -cF 'saved.filter(|_| !impeccable_account::OEG_ACCOUNT_DISABLED)' crates/cli/src/router.rs)" -ge 2 ] ||
    fail "fork patch a is missing: a saved critique or audit is uploaded"
fi
before crates/cli/src/router.rs '            if impeccable_account::OEG_ACCOUNT_DISABLED {' 'impeccable_account::prototypes::after_accept_quiet(' a
# the whole gate: the line right after the if returns, or the upload still runs (R1-26)
if [ "$LIST" = 0 ]; then
  awk 'f { exit ($0 == "                return None;") ? 0 : 1 }
       $0 == "            if impeccable_account::OEG_ACCOUNT_DISABLED {" { f = 1 }
       END { if (!f) exit 1 }' crates/cli/src/router.rs ||
    fail "fork patch a is missing: the prototype upload gate does not return"
fi

# b) telemetry, update check and taste are off for good
need crates/context/src/telemetry.rs 'pub const OEG_PHONE_HOME_DISABLED: bool = true;' b
need crates/context/src/telemetry.rs 'if OEG_PHONE_HOME_DISABLED {' b
need crates/context/src/telemetry.rs 'if OEG_PHONE_HOME_DISABLED || timeout.is_zero() {' b
need crates/context/src/taste.rs 'crate::telemetry::OEG_PHONE_HOME_DISABLED || env.get' b
# two guards in context_cli.rs (the update check and the notice from the cache), so a count, not a need
if [ "$LIST" = 0 ]; then
  [ "$(grep -cF 'if crate::telemetry::OEG_PHONE_HOME_DISABLED {' crates/context/src/context_cli.rs)" -ge 2 ] ||
    fail "fork patch b is missing: the update notice from the cache is not blocked"
fi

# c) the roll service is never asked (local catalog or degraded), no network hint in the text
need crates/context/src/concept_seed.rs 'pub(crate) const OEG_ROLL_SERVICE_DISABLED: bool = true;' c
need crates/context/src/concept_seed.rs 'if OEG_ROLL_SERVICE_DISABLED {' c
need crates/context/src/seed_text.rs 'this OEG build has no roll service' c

# d) no downloads: the launchers run a verified binary only, the engine fetches nothing, Loop is gone
for d in skill/scripts plugin/skills/impeccable/scripts; do
  need "$d/impeccable" 'exec_verified "$@"' d
  need "$d/impeccable" '  candidate=$bin' d
  need "$d/impeccable" 'for p in "$dir" "$dir/bin" "${candidate%/*}" "$candidate"; do' d
  need "$d/impeccable" 'is writable by group or others (mode $m_mode); refusing to run the engine' d
  need "$d/impeccable" '  m_go=00$m_mode' d
  need "$d/impeccable" 'is not installed: no binary at' d
  need "$d/impeccable.cmd" 'is not installed: no binary at' d
  before "$d/impeccable" 'is not installed: no binary at' 'no checksum for engine' d
  before "$d/impeccable.cmd" 'if not exist "%run%" goto no_binary' 'goto no_checksum' d
  deny "$d/impeccable" 'curl|wget|IMPECCABLE_DOWNLOAD_BASE|command -v impeccable|\.impeccable/bin|\.verified|\$\{IMPECCABLE_BIN|npx -y|install-codex' d \
    'curl -fsSL "$url"' 'wget -q "$url"' 'echo $IMPECCABLE_DOWNLOAD_BASE' 'command -v impeccable' 'p=$HOME/.impeccable/bin' 'touch x.verified' 'echo ${IMPECCABLE_BIN}' \
    'echo "run npx -y impeccable@1.0.0 hooks"' 'impeccable hooks install-codex'
  # the OpenAI plugin web sandbox hint answers only where the binary is missing, never instead of a refusal
  before "$d/impeccable" '    openai_plugin_sandbox_fallback "$@" || :' 'is not installed: no binary at' d
  # only the confirmed signal, never any container or a HOME like /root (R1-51)
  need "$d/impeccable" '  openai_plugin_confirmed_web || return 1' d
  deny "$d/impeccable" 'openai_plugin_is_web_sandbox|KUBERNETES_SERVICE_HOST|CODESPACES|/\.dockerenv' d \
    'openai_plugin_is_web_sandbox || return 1' '[ -n "${KUBERNETES_SERVICE_HOST:-}" ]' '[ -n "${CODESPACES:-}" ]' '[ -e "/.dockerenv" ]'
  need "$d/impeccable.cmd" '"%SystemRoot%\System32\certutil.exe" -hashfile' d
  deny "$d/impeccable.cmd" '^[[:space:]]*certutil[[:space:]]' d \
    'certutil -hashfile "%~1" SHA256'
  need "$d/impeccable.cmd" 'set "run=%~dp0bin\windows-%arch%\impeccable.exe"' d
  deny "$d/impeccable.cmd" 'curl|IMPECCABLE_DOWNLOAD_BASE|where impeccable|IMPECCABLE_HOME|\.verified|%IMPECCABLE_BIN%' d \
    'curl -o x y' 'set u=%IMPECCABLE_DOWNLOAD_BASE%' 'where impeccable' 'set h=%IMPECCABLE_HOME%' 'type x.verified' 'set b=%IMPECCABLE_BIN%'
done

# d) every provider copy of the launcher is the hardened one from skill/scripts
if [ "$LIST" = 0 ]; then
  copies=$(find . -path ./target -prune -o -type f -path '*skills/impeccable/scripts/impeccable' -print)
  [ "$(echo "$copies" | grep -c .)" -ge 20 ] || fail "fork patch d: fewer than 20 launcher copies found, the check measures nothing"
  for c in $copies; do
    cd_=$(dirname "$c")
    for f in impeccable impeccable.cmd engine-checksums.txt; do
      cmp -s "$cd_/$f" "skill/scripts/$f" || fail "fork patch d lost: $cd_/$f differs from skill/scripts/$f"
    done
  done
fi

# j) engine-release.txt: the one release tag that carries every asset engine-checksums.txt lists.
#    One line, engine-fork-<version>-<run>; the hosts download from exactly this tag and search
#    for none. Every copy next to an engine-checksums.txt is the same as the one in skill/scripts.
if [ "$LIST" = 0 ]; then
  rel=skill/scripts/engine-release.txt
  [ -f "$rel" ] || fail "fork patch j: $rel is missing"
  [ "$(awk 'END { print NR }' "$rel")" = 1 ] || fail "fork patch j lost: $rel is not exactly one line"
  tag=$(tr -d '\r\n' < "$rel")
  printf '%s\n' "$tag" | grep -qE '^engine-fork-[0-9.]+-[0-9]+$' ||
    fail "fork patch j lost: $rel is not a release tag (engine-fork-<version>-<run>): '$tag'"
  [ "$(wc -c < "$rel" | tr -d ' ')" = "$((${#tag} + 1))" ] ||
    fail "fork patch j lost: $rel has stray whitespace or a carriage return"
  sums=$(find . -path ./target -prune -o -type f -name engine-checksums.txt -print)
  [ "$(echo "$sums" | grep -c .)" -ge 20 ] || fail "fork patch j: fewer than 20 engine-checksums.txt copies found, the check measures nothing"
  for c in $sums; do
    d=$(dirname "$c")
    [ -f "$d/engine-release.txt" ] || fail "fork patch j lost: $d/engine-release.txt is missing"
    cmp -s "$d/engine-release.txt" "$rel" || fail "fork patch j lost: $d/engine-release.txt differs from $rel"
  done
fi

# d) npm shim: listed binaries only, no download, no cache
need cli/bin/cli.js 'if (!accepted.includes(digest)) {' d
deny cli/bin/cli.js 'fetch\(|releases/download|IMPECCABLE_DOWNLOAD_BASE|\.verified|process\.env\.IMPECCABLE_BIN' d \
  'await fetch(url)' 'const u = "x/releases/download/y"' 'process.env.IMPECCABLE_DOWNLOAD_BASE' 'const v = ".verified"' 'process.env.IMPECCABLE_BIN'
need cli/bin/cli.js 'if (process.platform !== '"'"'win32'"'"' && !privateChain(abs)) return null;' d
need cli/bin/cli.js '  for (const p of chainToShim(bin)) {' d
need crates/skills/src/bundle.rs 'pub const OEG_DOWNLOADS_DISABLED: bool = true;' d
if [ "$LIST" = 0 ]; then
  [ "$(grep -cF 'if OEG_DOWNLOADS_DISABLED {' crates/skills/src/bundle.rs)" -ge 2 ] ||
    fail "fork patch d is missing: download block in bundle.rs"
fi
deny crates/skills/src/engine_binary.rs 'bundle::|download\(|fetch_binary|DOWNLOAD_BASE|asset_url' d \
  'use crate::bundle::get;' 'let r = download(u);' 'fn fetch_binary() {}' 'const DOWNLOAD_BASE: &str = "";' 'let a = asset_url(t);'
if [ "$LIST" = 0 ]; then
  for m in loop_install loop_connect loop_listen loop_signin designer designer_hook; do
    [ ! -e "crates/cli/src/$m.rs" ] || fail "fork patch d lost: the Loop module $m.rs is back"
  done
fi
need crates/cli/src/router.rs 'impeccable loop: im OEG-Fork entfernt' d
need crates/cli/src/router.rs '"loop" | "designer" | "designer-hook" => {' d
need crates/cli/src/oeg_no_loop.rs 'pub(crate) fn loop_harnesses() -> Vec<LoopHarness> {' d
deny crates/cli/src/lib.rs '^[[:space:]]*(pub(\([a-z]+\))? )?mod (loop_[a-z_]+|designer(_hook)?);' d \
  'mod loop_connect;' 'pub(crate) mod loop_listen;' 'mod designer;' 'mod designer_hook;'

# d) help comes from the bundled command metadata, not from /api/commands
need crates/skills/src/commands.rs 'serde_json::from_str(impeccable_context::pin::COMMAND_METADATA_JSON).ok()?' d
deny crates/skills/src/commands.rs 'download\(&format!\("\{API_BASE\}/api/commands' d \
  'let r = download(&format!("{API_BASE}/api/commands"));'

# e) cache and audit log: every component below the base opened with openat(O_NOFOLLOW), no symlink
need crates/hook/src/oeg_fs.rs 'libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC' e
need crates/hook/src/oeg_fs.rs 'flags | libc::O_NOFOLLOW | libc::O_CLOEXEC' e
need crates/hook/src/hook_lib.rs '    crate::oeg_fs::replace_in(' e
need crates/hook/src/hook_lib.rs '    crate::oeg_fs::append_in(&base, &parts, &name, line.as_bytes())' e
need crates/hook/src/hook_lib.rs 'let from_env = rt.env("IMPECCABLE_HOOK_LOG").is_some_and(|v| !v.is_empty());' e
deny crates/hook/src/hook_lib.rs 'std::fs::write\($|OpenOptions::new\(\)$' e \
  'std::fs::write(' 'let f = OpenOptions::new()'

# g) more network paths: remote images (--ref URL, world cards) and font-match (Google Fonts)
need crates/context/src/generate_image.rs 'pub(crate) const OEG_REMOTE_IMAGES_DISABLED: bool = true;' g
need crates/context/src/generate_image.rs 'if OEG_REMOTE_IMAGES_DISABLED {' g
need crates/cli/src/router.rs 'const OEG_GOOGLE_FONTS_DISABLED: bool = true;' g
need crates/cli/src/router.rs 'impeccable font-match: im OEG-Fork deaktiviert' g
need crates/context/src/font_fetch.rs 'pub const OEG_GOOGLE_FONTS_DISABLED: bool = true;' g
need crates/context/src/font_fetch.rs 'impeccable font-fetch: im OEG-Fork deaktiviert' g
if [ "$LIST" = 0 ]; then
  [ "$(grep -cF 'if OEG_GOOGLE_FONTS_DISABLED' crates/context/src/font_fetch.rs)" -ge 2 ] ||
    fail "fork patch g is missing: font-fetch reaches Google Fonts"
fi
deny crates/context/src/serve_question.rs 'src [^;"]*https://fonts\.(googleapis|gstatic)\.com' g \
  'x = "font-src https://fonts.gstatic.com";' 'x = "style-src https://fonts.googleapis.com";'
need crates/context/src/serve_question.rs 'const PAGE_CSP: &str = "img-src '"'"'self'"'"' data: blob:";' g
need crates/context/src/serve_question.rs '.header("content-security-policy", PAGE_CSP).text(&html));' g

# h) the scaffold reference page (build-phase scaffold) loads no font from the network
deny crates/comp-verbs/src/build_phase.rs 'fonts\.(googleapis|gstatic)\.com' h \
  'let u = "https://fonts.googleapis.com/css2";' 'let u = "https://fonts.gstatic.com/s";'
need crates/comp-verbs/src/build_phase/integrity_tests.rs 'fn scaffold_reference_page_loads_nothing_from_the_network()' h

# i) the live copy-edit agent defaults to chat: without IMPECCABLE_LIVE_COPY_AGENT the engine
#    never starts codex or claude itself (they stay available by explicit variable)
deny crates/live/src/copy_edit_agent.rs '^[[:space:]]+"auto"\.to_string\(\)$' i \
  '        "auto".to_string()'
deny crates/live/src/live_server.rs 'unwrap_or_else\(\|\| "auto"\.to_string\(\)\)' i \
  '        .unwrap_or_else(|| "auto".to_string())'
need crates/live/src/copy_edit_agent.rs 'fn copy_edit_agent_defaults_to_chat_and_never_runs_a_cli()' i

# k) the browser relay stamps its start into the socket's modification time (to the nanosecond), and
#    the MCP server compares that stamp: a relay replacing a crashed one's leftover counts as new even
#    when the filesystem reuses the inode and change time (ext4, overlay). Fix of an upstream bug; drop
#    this block once upstream carries it.
need crates/mcp/src/browser.rs '        stamp_start(socket)?;' k
need crates/mcp/src/browser.rs 'libc::timespec { tv_sec: now.as_secs() as _, tv_nsec: now.subsec_nanos() as _ },' k
need crates/mcp/src/browser.rs 'libc::utimensat(libc::AT_FDCWD, path.as_ptr(), times.as_ptr(), libc::AT_SYMLINK_NOFOLLOW)' k
# atime first (left alone), mtime second (the stamp): swapped, the stamp lands in the atime (R1-47)
before crates/mcp/src/browser.rs 'tv_nsec: libc::UTIME_OMIT' 'tv_nsec: now.subsec_nanos()' k
need crates/mcp/src/browser.rs '(m.dev(), m.ino(), m.mtime(), m.mtime_nsec())' k
need crates/mcp/tests/browser.rs 'fn a_relay_replacing_a_crashed_ones_file_is_news()' k

# l) no npm code from the network in agent text: the engine never tells the agent to run `npx -y`
#    (upstream's Codex hooks install offer and its undo hint, R1-02)
deny crates/context/src/context_cli.rs 'npx -y' l \
  '"ask to run `npx -y impeccable@1.0.0 hooks install-codex`"'
deny crates/hook/src/admin.rs 'npx -y' l \
  '"Undo anytime with `npx -y impeccable hooks uninstall-codex`."'
need crates/context/src/context_cli.rs 'fn openai_plugin_context_offers_no_hooks_install_and_degrades_cleanly_on_web()' l

# m) no engine runs without the digest check: the Chrome browser host is off (it would exec a cached
#    engine by its size stamp, R1-07) and doctor/update probe no impeccable on PATH (R1-08)
need crates/mcp/src/host_setup.rs 'pub const OEG_BROWSER_HOST_DISABLED: bool = true;' m
need crates/mcp/src/host_setup.rs '    if OEG_BROWSER_HOST_DISABLED {' m
before crates/mcp/src/host_setup.rs '    if OEG_BROWSER_HOST_DISABLED {' '    if !verified_engine(impeccable_home) {' m
deny crates/mcp/src/host_setup.rs 'exec "\$best"|npx' m \
  'exec "$best" "$@"' 'echo "Run npx impeccable install."'
need crates/mcp/tests/host_setup.rs 'fn the_fork_registers_no_browser_host()' m
need crates/cli/src/engine_cleanup.rs 'pub(crate) const OEG_PATH_PROBE_DISABLED: bool = true;' m
if [ "$LIST" = 0 ]; then
  [ "$(grep -cF 'if OEG_PATH_PROBE_DISABLED {' crates/cli/src/engine_cleanup.rs)" -ge 2 ] ||
    fail "fork patch m is missing: a PATH binary is probed"
fi
need crates/cli/src/engine_cleanup.rs 'fn the_fork_never_runs_a_path_binary_to_probe_it()' m
#    `hooks install-codex` is off: it would stage an engine copy that its hook wrapper execs without the
#    digest check; `hooks uninstall-codex` still removes an earlier install
need crates/hook/src/admin.rs 'pub(crate) const OEG_CODEX_HOOKS_INSTALL_DISABLED: bool = true;' m
need crates/hook/src/admin.rs '    if OEG_CODEX_HOOKS_INSTALL_DISABLED {' m
before crates/hook/src/admin.rs '    if OEG_CODEX_HOOKS_INSTALL_DISABLED {' '    let launcher = stage_codex_hook_launcher(env)?;' m
need crates/hook/src/admin.rs '"uninstall-codex" => uninstall_codex_hooks(&cwd, &rt.env),' m
#    the message sends the user to this skill's launcher for the undo, never to an impeccable from PATH
need crates/hook/src/admin.rs 'Ein früher eingerichteter Upstream-Hook läuft weiter, bis er entfernt ist' m
need crates/hook/src/admin.rs '`scripts/impeccable hooks uninstall-codex` im Skill-Verzeichnis' m
deny crates/hook/src/admin.rs 'OEG_CODEX_HOOKS_INSTALL_MSG: &str = ".*[^/]impeccable hooks uninstall-codex' m \
  'pub(crate) const OEG_CODEX_HOOKS_INSTALL_MSG: &str = "Entferne ihn mit `impeccable hooks uninstall-codex`.";'
need crates/hook/src/admin.rs 'fn install_codex_is_off_and_uninstall_still_removes_an_old_install()' m
#    with the host off, the browser tools are listed only while a relay is up, and the bridge's answers
#    name no npx step
need crates/mcp/src/lib.rs '        !host_setup::OEG_BROWSER_HOST_DISABLED' m
deny crates/mcp/src/browser.rs 'npx' m \
  'pub const X: &str = "Run `npx impeccable install`, then restart Chrome.";'
deny crates/mcp/src/lib.rs 'npx impeccable install' m \
  '"points at another Impeccable home. Remove it, run `npx impeccable install`, then restart Chrome.",'
need crates/mcp/tests/browser.rs 'fn the_fork_lists_no_browser_tools_without_a_relay()' m

# n) the build recipe: tests under an init process and the test block itself (R1-48)
need tools/build-engine.sh '  docker run --rm --init --network "$net"' n
need tools/build-engine.sh 'if [ "${ENGINE_TEST:-}" = 1 ]; then' n
need tools/build-engine.sh '    cargo test --workspace --frozen --no-fail-fast -- --exact "$@"' n

# t) behaviour tests of the switches exist (they run elsewhere, this only checks they are there)
need crates/cli/tests/fork_no_network.rs 'fn no_verb_reaches_a_service_even_with_overrides_and_a_sign_in()' t
# the upstream tests of the switched-off services stay off, no feature turns them back on
if [ "$LIST" = 0 ]; then
  if grep -rq 'upstream-account-tests' crates; then
    fail "fork: the feature upstream-account-tests is back"
  fi
fi
for f in crates/account/tests/login.rs; do need "$f" '#![cfg(any())]' t; done
# the launcher tests check the fork contract, not the upstream download
if [ "$LIST" = 0 ]; then
  [ ! -e tests/launcher-download.test.mjs ] || fail "fork: tests/launcher-download.test.mjs (upstream download) is back"
fi
need scripts/test-suites.mjs "'tests/launcher.test.mjs'," t

# f) no upstream service and no release download in the source. Checked: crates/**/*.rs
#    and *.js without tests/, examples/, benches/, without #[cfg(test)] modules and
#    without comment lines, plus the four launchers.
if [ "$LIST" = 0 ]; then
  files=$(find crates -path '*/tests' -prune -o -path '*/examples' -prune -o -path '*/benches' -prune -o -type f \( -name '*.rs' -o -name '*.js' \) -print | sort)
  [ "$(echo "$files" | grep -c 'crates/cli/src/router.rs')" = 1 ] || fail "fork patch f: file list without crates/cli/src/router.rs, the check measures nothing"
  hits=$(for f in $files; do awk -v F="$f" '
    skip == 0 && prev ~ /^#\[cfg\(test\)\]$/ && $0 ~ /^(pub )?mod [A-Za-z0-9_]+ \{$/ { skip = 1 }
    skip == 1 { if ($0 ~ /^\}$/) skip = 0; prev = $0; next }
    { prev = $0 }
    /^[ \t]*(\/\/|\/\*|\*)/ { next }
    /impeccable\.style|releases\/download/ { print F ":" FNR ": " $0 }
  ' "$f"; done)
  for d in skill/scripts plugin/skills/impeccable/scripts; do
    # one hit per line: the named exceptions below filter line by line
    hits="$hits
$(grep -nE 'impeccable\.style|releases/download' "$d/impeccable" "$d/impeccable.cmd" || true)"
  done
  # Named exceptions: lines that name the domain without reaching it. Each one must still
  # be in its file (a stale exception fails), and only the exact text is let through.
  #   world.rs     refuses the public website as an account issuer (a deny, kept as it is)
  #   journeys.rs  support address in a refusal text of a switched-off verb
  #   usage_question.rs  privacy pointer in the usage question, never asked (telemetry off)
  #   detect lib.rs      "More:" line of the Pro help, printed only by the switched-off `pro`
  #   sarif.rs     informationUri in the SARIF output, a documentation link, no request
  allow='crates/account/src/world.rs	if matches!(host.as_deref(), Some("impeccable.style" | "www.impeccable.style")) {
crates/account/src/journeys.rs	Email support@impeccable.style to sort it out.
crates/context/src/usage_question.rs	Thanks for helping! Details: impeccable.style/privacy\n";
crates/context/src/usage_question.rs	More details: impeccable.style/privacy\n";
crates/detect/src/lib.rs	More: https://impeccable.style/pro
crates/detect/src/sarif.rs	const INFORMATION_URI: &str = "https://impeccable.style";'
  printf '%s\n' "$allow" | while IFS='	' read -r af at; do
    grep -qF -- "$at" "$af" || { printf '%s\n' "fork guard: stale exception in check f: '$at' not in $af"; exit 1; }
  done || exit 1
  # ENVIRON, not -v: -v would turn the \n inside the texts into a line break.
  hits=$(printf '%s\n' "$hits" | ALLOW="$allow" awk '
    BEGIN { n = split(ENVIRON["ALLOW"], rows, "\n"); for (i = 1; i <= n; i++) { split(rows[i], kv, "\t"); f[i] = kv[1]; t[i] = kv[2] } }
    $0 == "" { next }
    { for (i = 1; i <= n; i++) if (index($0, f[i] ":") == 1 && index($0, t[i]) > 0) next; print }
  ')
  [ -z "$hits" ] || { echo "$hits"; fail "fork patch f lost: impeccable.style or releases/download in the source"; }
  echo "fork patches present"
fi
