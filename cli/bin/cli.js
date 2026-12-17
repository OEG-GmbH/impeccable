#!/usr/bin/env node
// `impeccable` npm shim, this fork: finds the platform binary and execs it with
// argv. The one candidate is the @impeccable/cli-<os>-<arch> optional
// dependency (no IMPECCABLE_BIN, no user cache, no download). It runs only
// when its sha256 is listed in skill/scripts/engine-checksums.txt (shipped in
// the package); it is hashed on every run. Upstream platform packages are not
// listed, so only a fork build passes. Hash and spawn open the path twice, so
// before hashing the shim requires a regular file (no symlink) owned like
// this shim, with neither it nor any directory above it, up to the one it
// shares with this shim (node_modules, the @impeccable scope included),
// writable by group or others: whoever could still swap it could also
// rewrite this shim.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const pkg = require('../../package.json');
const OS = { darwin: 'darwin', linux: 'linux', win32: 'windows' }[process.platform] || process.platform;
const ARCH = { arm64: 'arm64', x64: 'x64' }[process.arch] || process.arch;
const TARGET = `${OS}-${ARCH}`;
const EXE = OS === 'windows' ? 'impeccable.exe' : 'impeccable';
const PLATFORM_PKG = `@impeccable/cli-${TARGET}`;
// The engine version travels as the pinned optionalDependency range.
const VERSION = String(pkg.optionalDependencies?.[PLATFORM_PKG] || Object.values(pkg.optionalDependencies || {})[0] || '').replace(/^[^\d]*/, '');
const ASSET = `impeccable-${TARGET}${OS === 'windows' ? '.exe' : ''}`;
const MANIFEST = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', 'skill', 'scripts', 'engine-checksums.txt');
<<<<<<< HEAD

=======
const STAMP = `${CACHED}.verified`;
const SELF_PATH = (() => {
  const self = fileURLToPath(import.meta.url);
  try { return fs.realpathSync(self); } catch { return self; }
})();
const MAX_SHIM_DEPTH = 3;

function isSelf(p) {
  try { return fs.realpathSync(p) === SELF_PATH; } catch { return false; }
}

function exists(p) { try { return !!p && fs.statSync(p).isFile(); } catch { return false; } }
function runnable(p) {
  if (!exists(p)) return false;
  if (OS === 'windows') return true;
  try { fs.accessSync(p, fs.constants.X_OK); return true; } catch { return false; }
}
// A stamp counts only while it holds an accepted digest and the binary's size,
// and the binary has not changed since it was written.
function stampValid(accepted) {
  try {
    const [digest, size] = fs.readFileSync(STAMP, 'utf8').trim().split(/\s+/);
    const bin = fs.statSync(CACHED);
    return accepted.includes(digest) && size === String(bin.size) && bin.mtimeMs <= fs.statSync(STAMP).mtimeMs;
  } catch { return false; }
}
>>>>>>> 476a2f7f355f3787f9239d553344305d546c070d
// The digest MANIFEST records for this version and asset, or '' when none.
function expectedDigest(wanted = ASSET) {
  try {
    for (const line of fs.readFileSync(MANIFEST, 'utf8').split(/\r?\n/)) {
      const [version, asset, sum] = line.trim().split(/\s+/);
      if (version === VERSION && asset === wanted) return (sum || '').toLowerCase();
    }
  } catch { /* no manifest: nothing verifies */ }
  return '';
}
function fromPackage() {
  try { return path.join(path.dirname(require.resolve(`${PLATFORM_PKG}/package.json`)), 'bin', EXE); } catch { return null; }
}
// `bin` and every directory above it up to and including the closest one that
// also holds this shim. Renaming any of them swaps the binary, so all must be
// checked, the @impeccable scope directory too (Codex review).
function chainToShim(bin) {
  const shimDir = path.dirname(fileURLToPath(import.meta.url));
  const chain = [bin];
  for (let d = path.dirname(bin); ; d = path.dirname(d)) {
    chain.push(d);
    const rel = path.relative(d, shimDir);
    if (rel !== '..' && !rel.startsWith(`..${path.sep}`) && !path.isAbsolute(rel)) break;
    if (path.dirname(d) === d) break;
  }
  return chain;
}
// True when every path of chainToShim(bin) is owned by the owner of this shim
// and none is a symlink or writable by group or others; else false with the
// reason on stderr. (Windows: mode bits do not describe ACLs, and the fork
// lists no Windows digest.)
function privateChain(bin) {
  const owner = fs.statSync(fileURLToPath(import.meta.url)).uid;
  for (const p of chainToShim(bin)) {
    const st = fs.lstatSync(p);
    if (st.isSymbolicLink()) {
      process.stderr.write(`impeccable: ${p} is a symlink; refusing to run the engine\n`);
      return false;
    }
    if (st.uid !== owner) {
      process.stderr.write(`impeccable: ${p} belongs to uid ${st.uid}, the shim to uid ${owner}; refusing to run the engine\n`);
      return false;
    }
    if (st.mode & 0o022) {
      process.stderr.write(`impeccable: ${p} is writable by group or others (mode ${(st.mode & 0o777).toString(8)}); refusing to run the engine\n`);
      return false;
    }
  }
  return true;
}
// The absolute path of `candidate` when it is a file whose sha256 is listed,
// else null with the reason on stderr. The returned absolute path is the one
// that was hashed and the one that runs.
function verified(candidate) {
  if (!candidate) return null;
  const abs = path.resolve(candidate);
  let bytes;
  try {
    if (!fs.lstatSync(abs).isFile()) {
      process.stderr.write(`impeccable: ${abs} is not a regular file (or is a symlink); refusing to run it\n`);
      return null;
    }
    if (process.platform !== 'win32' && !privateChain(abs)) return null;
    bytes = fs.readFileSync(abs);
  } catch { return null; }
  // Windows on ARM runs x64 binaries.
  const accepted = [expectedDigest(), TARGET === 'windows-arm64' && expectedDigest('impeccable-windows-x64.exe')].filter(Boolean);
  if (accepted.length === 0) {
    process.stderr.write(`impeccable: no checksum for engine ${VERSION} (${ASSET}) in ${MANIFEST}; refusing to run ${abs}\n`);
    return null;
  }
  const digest = createHash('sha256').update(bytes).digest('hex');
  if (!accepted.includes(digest)) {
    process.stderr.write(`impeccable: checksum mismatch for ${abs} (sha256 ${digest}); refusing to run it\n`);
    return null;
  }
  return abs;
}
<<<<<<< HEAD
function locate() {
  return verified(fromPackage());
=======
function isSymlink(p) {
  try { return fs.lstatSync(p).isSymbolicLink(); } catch { return false; }
}
function seedCacheFromPackage(fromPkg) {
  if (!VERSION || process.env.IMPECCABLE_NO_ENGINE_CONSOLIDATION) return;
  const expected = expectedDigest();
  if (!expected) return;
  if (exists(CACHED) && stampValid([expected])) return;
  try {
    const binDir = path.dirname(path.dirname(CACHED));
    const verDir = path.dirname(CACHED);
    if (isSymlink(CACHE_ROOT) || isSymlink(binDir) || isSymlink(verDir) || isSymlink(CACHED) || isSymlink(STAMP)) return;
    const buf = fs.readFileSync(fromPkg);
    if (createHash('sha256').update(buf).digest('hex') !== expected) return;
    fs.mkdirSync(verDir, { recursive: true });
    const tmp = `${CACHED}.part.${process.pid}`;
    try {
      fs.writeFileSync(tmp, buf, { mode: 0o755, flag: 'wx' });
      fs.renameSync(tmp, CACHED);
    } catch (err) {
      try { fs.rmSync(tmp, { force: true }); } catch { /* best effort */ }
      throw err;
    }
    const stampTmp = `${STAMP}.part.${process.pid}`;
    try {
      fs.writeFileSync(stampTmp, `${expected} ${buf.length}\n`, { mode: 0o644, flag: 'wx' });
      fs.renameSync(stampTmp, STAMP);
    } catch (err) {
      try { fs.rmSync(stampTmp, { force: true }); } catch { /* best effort */ }
    }
  } catch { /* best effort: read-only cache never breaks the CLI */ }
}
async function locate() {
  const envBin = process.env.IMPECCABLE_BIN;
  if (envBin) {
    if (!runnable(envBin)) {
      process.stderr.write(`impeccable: IMPECCABLE_BIN is set to ${envBin} but it is not executable; refusing to fall back\n`);
      process.exit(127);
    }
    if (isSelf(envBin)) {
      process.stderr.write(`impeccable: IMPECCABLE_BIN is set to ${envBin}, which resolves to this npm CLI shim rather than a native engine binary; unset IMPECCABLE_BIN or point it to a native engine binary (refusing to fall back)\n`);
      process.exit(127);
    }
    const depth = Number.parseInt(process.env.IMPECCABLE_SHIM_DEPTH || '0', 10);
    if (Number.isFinite(depth) && depth >= MAX_SHIM_DEPTH) {
      process.stderr.write(`impeccable: IMPECCABLE_BIN (${envBin}) recursed back into the npm CLI shim; unset IMPECCABLE_BIN or point it to a native engine binary (refusing to fall back)\n`);
      process.exit(127);
    }
    return envBin;
  }
  const fromPkg = fromPackage();
  if (exists(fromPkg)) {
    seedCacheFromPackage(fromPkg);
    return fromPkg;
  }
  if (exists(CACHED)) {
    // Windows on ARM runs x64 binaries, and the launchers fall back to that asset.
    const accepted = [expectedDigest(), TARGET === 'windows-arm64' && expectedDigest('impeccable-windows-x64.exe')].filter(Boolean);
    if (stampValid(accepted)) return CACHED;
    let digest = '';
    try { digest = createHash('sha256').update(fs.readFileSync(CACHED)).digest('hex'); } catch { /* unreadable: unverified */ }
    if (digest && accepted.includes(digest)) {
      try { fs.writeFileSync(STAMP, `${digest} ${fs.statSync(CACHED).size}\n`); } catch { /* read-only cache: verified this run */ }
      return CACHED;
    }
    process.stderr.write(`impeccable: cannot verify the cached engine ${CACHED} against ${MANIFEST}; downloading engine ${VERSION} again\n`);
  }
  return download().catch((err) => { process.stderr.write(`impeccable: ${err.message}\n`); return null; });
>>>>>>> 476a2f7f355f3787f9239d553344305d546c070d
}

// `--version` / `-v` is answered by the shim itself: the number users mean
// is this npm package's version, not the engine's (docs/CLI-CONTRACT.md).
const argv = process.argv.slice(2);
if (argv[0] === '--version' || argv[0] === '-v') {
  process.stdout.write(`${pkg.version}\n`);
  process.exit(0);
}

const bin = locate();
if (!bin) {
  process.stderr.write(
    `impeccable: no verified engine binary for ${TARGET}. This fork downloads nothing: `
    + `install ${PLATFORM_PKG} with the fork build listed in ${MANIFEST}.\n`,
  );
  process.exit(127);
}
// How the binary spells itself in the commands it prints. A package published
// to the beta dist-tag names its own version, because plain `npx impeccable`
// runs the stable package, which may not have the verb at all. Not `@beta`:
// promotion moves `latest` to this same tarball, publishConfig and all, and a
// stable install must never send its commands to whatever beta ships next.
const SELF = pkg.publishConfig?.tag === 'beta' ? `npx impeccable@${pkg.version}` : 'npx impeccable';
const childEnv = { IMPECCABLE_SELF: SELF, ...process.env, IMPECCABLE_CLI_VERSION: pkg.version };
if (process.env.IMPECCABLE_BIN) {
  const depth = Number.parseInt(process.env.IMPECCABLE_SHIM_DEPTH || '0', 10);
  childEnv.IMPECCABLE_SHIM_DEPTH = String((Number.isFinite(depth) && depth > 0 ? depth : 0) + 1);
}
if (exists(MANIFEST) && !childEnv.IMPECCABLE_ENGINE_MANIFEST) {
  childEnv.IMPECCABLE_ENGINE_MANIFEST = MANIFEST;
}
const result = spawnSync(bin, argv, {
  stdio: 'inherit',
  env: childEnv,
});
if (result.error) {
  process.stderr.write(`impeccable: failed to run ${bin}: ${result.error.message}\n`);
  process.exit(127);
}
process.exit(result.status === null ? 1 : result.status);
