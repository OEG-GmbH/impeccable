import { afterEach, beforeEach, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { stageOpenAIPlugin } from '../scripts/lib/openai-plugin.js';

function write(root, rel, contents) {
  const abs = path.join(root, rel);
  fs.mkdirSync(path.dirname(abs), { recursive: true });
  fs.writeFileSync(abs, contents);
}

describe('OpenAI plugin staging', () => {
  let root;
  let dist;

  beforeEach(() => {
    root = fs.mkdtempSync(path.join(os.tmpdir(), 'impeccable-openai-plugin-'));
    dist = path.join(root, 'dist');

    write(root, '.claude-plugin/plugin.json', JSON.stringify({
      name: 'impeccable',
      version: '3.9.1',
      author: {
        name: 'Paul Bakaus',
        email: 'paul@example.com',
      },
      homepage: 'https://impeccable.style',
      repository: 'https://github.com/pbakaus/impeccable',
    }));
    write(root, 'scripts/lib/assets/plugin-icon.png', 'icon');

    write(
      root,
      'dist/codex/.codex/skills/impeccable/SKILL.md',
      '---\nname: impeccable\n---\n\nUse $impeccable. Run .codex/skills/impeccable/scripts/context.mjs.\n',
    );
    write(
      root,
      'dist/codex/.codex/skills/impeccable/agents/openai.yaml',
      'interface:\n  display_name: Impeccable\n',
    );
    write(
      root,
      'dist/codex/.codex/skills/impeccable/agents/impeccable_asset_producer.toml',
      'name = "impeccable_asset_producer"\n',
    );

    // A Claude payload exists too. The OpenAI stage must never read it.
    write(
      root,
      'dist/claude-code/.claude/skills/impeccable/SKILL.md',
      '---\nname: impeccable\n---\n\nUse /impeccable. Run .claude/skills/impeccable/scripts/context.mjs.\n',
    );
  });

  afterEach(() => {
    fs.rmSync(root, { recursive: true, force: true });
  });

  it('packages the Codex skill, agents, manifest, and icon, with no bundled hook', () => {
    const pluginRoot = stageOpenAIPlugin(root, dist, { commandCount: 24 });
    const skill = fs.readFileSync(path.join(pluginRoot, 'skills/impeccable/SKILL.md'), 'utf8');
    const manifest = JSON.parse(fs.readFileSync(path.join(pluginRoot, '.codex-plugin/plugin.json'), 'utf8'));

    assert.match(skill, /\$impeccable/);
    assert.match(skill, /\.codex\/skills\/impeccable/);
    assert.doesNotMatch(skill, /(?:^|[\s`(])\/impeccable\b/m);
    assert.doesNotMatch(skill, /\.claude\/skills\/impeccable/);

    assert.ok(fs.existsSync(path.join(pluginRoot, 'skills/impeccable/agents/openai.yaml')));
    assert.ok(fs.existsSync(path.join(
      pluginRoot,
      'skills/impeccable/agents/impeccable_asset_producer.toml',
    )));
    assert.ok(fs.existsSync(path.join(pluginRoot, 'assets/icon.png')));

    assert.equal(manifest.skills, './skills/');
    assert.deepEqual(manifest.author, {
      name: 'Renaissance Geek Inc',
      url: 'https://impeccable.style',
    });
    assert.equal('email' in manifest.author, false);
    assert.equal(manifest.interface.shortDescription, 'Design and refine interfaces');
    assert.equal(manifest.interface.category, 'Creativity');
    assert.equal(manifest.interface.supportURL, 'https://github.com/pbakaus/impeccable/issues');
    assert.equal(manifest.interface.brandColorDark, '#E2AE38');
    assert.match(manifest.interface.longDescription, /24 focused design commands/);
    // OpenAI's review no longer accepts plugins that bundle hooks or declare interface.screenshots.
    assert.equal(fs.existsSync(path.join(pluginRoot, 'hooks')), false);
    assert.equal('hooks' in manifest, false);
    assert.equal('screenshots' in manifest.interface, false);
    assert.doesNotMatch(manifest.interface.longDescription, /as you work/);
  });

  it('launcher degrades gracefully on web sandbox when offline inside an OpenAI plugin', async () => {
    const { spawnSync } = await import('node:child_process');
    if (process.platform === 'win32') return;
    const pluginRoot = stageOpenAIPlugin(root, dist, { commandCount: 24 });
    const scriptsDir = path.join(pluginRoot, 'skills/impeccable/scripts');
    fs.mkdirSync(scriptsDir, { recursive: true });
    const launcherSrc = new URL('../skill/scripts/impeccable', import.meta.url);
    const launcherDst = path.join(scriptsDir, 'impeccable');
    fs.copyFileSync(launcherSrc, launcherDst);
    fs.chmodSync(launcherDst, 0o755);
    fs.writeFileSync(path.join(scriptsDir, 'VERSION'), '9.9.9\n');
    fs.writeFileSync(path.join(scriptsDir, 'engine-checksums.txt'), '');

    // Fork (R1-51): only the confirmed signal makes a web sandbox (here CHATGPT_SANDBOX).
    const sandboxEnv = {
      PATH: '/usr/bin:/bin',
      HOME: '/tmp',
      IMPECCABLE_HOME: path.join(root, 'empty-cache'),
      IMPECCABLE_DOWNLOAD_BASE: 'http://127.0.0.1:1',
      CHATGPT_SANDBOX: '1',
    };
    const ctxRes = spawnSync('sh', [launcherDst, 'context'], { env: sandboxEnv, encoding: 'utf8' });
    assert.equal(ctxRes.status, 0, ctxRes.stderr);
    assert.match(ctxRes.stdout, /OPENAI_PLUGIN_WEB/);
    assert.match(ctxRes.stdout, /CONTEXT_NOT_LOADED/);
    assert.match(ctxRes.stdout, /PRODUCT\.md/);
    assert.doesNotMatch(ctxRes.stdout, /OPENAI_PLUGIN_LOCAL_HOOKS_OFFER/);
    assert.equal(ctxRes.stderr, '');

    for (const verb of ['live', 'generate', 'shot', 'loop', 'hooks']) {
      const res = spawnSync('sh', [launcherDst, verb], { env: sandboxEnv, encoding: 'utf8' });
      assert.equal(res.status, 0, `${verb}: ${res.stderr}`);
      assert.match(res.stdout, /requires a local computer/, verb);
    }

    // Fork (R1-51): a container, Kubernetes, Codespaces or a HOME like /root or /tmp is no web sandbox.
    // There a missing engine stays the launcher's "not installed" stop (exit 3), never a quiet exit 0.
    if (['/mnt/data', '/home/oai'].some((m) => fs.existsSync(m))) return;
    const { CHATGPT_SANDBOX: _confirmed, ...unconfirmed } = sandboxEnv;
    for (const extra of [{}, { container: 'docker' }, { KUBERNETES_SERVICE_HOST: '10.0.0.1' }, { CODESPACES: 'true' }, { HOME: '/root' }]) {
      for (const verb of ['context', 'live']) {
        const res = spawnSync('sh', [launcherDst, verb], { env: { ...unconfirmed, ...extra }, encoding: 'utf8' });
        assert.equal(res.status, 3, `${verb} ${JSON.stringify(extra)}: ${res.stdout}`);
        assert.match(res.stderr, /is not installed: no binary at/);
        assert.doesNotMatch(res.stdout, /OPENAI_PLUGIN_WEB|requires a local computer/);
      }
    }
  });

  // Fork: upstream offers to install Codex hooks with `npx -y impeccable@<version> hooks install-codex`
  // on a local Codex computer. npx fetches and runs a package from the npm registry, and this fork
  // downloads nothing (fork patch d), so the offer is not ported. Only the web sandbox hint above
  // is; everywhere else a missing engine stays the launcher's own "not installed" stop.
  it('launcher offers no npx hook install and keeps a refused or missing engine a hard stop', async (t) => {
    const { spawnSync } = await import('node:child_process');
    if (process.platform === 'win32') return;
    const pluginRoot = stageOpenAIPlugin(root, dist, { commandCount: 24 });
    const scriptsDir = path.join(pluginRoot, 'skills/impeccable/scripts');
    fs.mkdirSync(scriptsDir, { recursive: true });
    const launcherSrc = new URL('../skill/scripts/impeccable', import.meta.url);
    const launcherDst = path.join(scriptsDir, 'impeccable');
    fs.copyFileSync(launcherSrc, launcherDst);
    fs.chmodSync(launcherDst, 0o755);
    fs.writeFileSync(path.join(scriptsDir, 'VERSION'), '9.9.9\n');
    fs.writeFileSync(path.join(scriptsDir, 'engine-checksums.txt'), '');
    assert.doesNotMatch(fs.readFileSync(launcherDst, 'utf8'), /npx -y|OPENAI_PLUGIN_LOCAL_HOOKS_OFFER|install-codex/);

    // A binary that is there but has no checksum is refused, in a web sandbox too: no hint, no exit 0.
    const sandboxEnv = { PATH: '/usr/bin:/bin', HOME: '/tmp', IMPECCABLE_HOME: path.join(root, 'empty-cache'), CHATGPT_SANDBOX: '1' };
    const os_ = process.platform === 'darwin' ? 'darwin' : 'linux';
    const arch = process.arch === 'arm64' ? 'arm64' : 'x64';
    const binDir = path.join(scriptsDir, 'bin', `${os_}-${arch}`);
    fs.mkdirSync(binDir, { recursive: true });
    fs.writeFileSync(path.join(binDir, 'impeccable'), '#!/bin/sh\necho "RESOLVED_CONTEXT: {}"\n', { mode: 0o755 });
    const refused = spawnSync('sh', [launcherDst, 'context'], { env: sandboxEnv, encoding: 'utf8' });
    assert.equal(refused.status, 127, refused.stderr);
    assert.doesNotMatch(refused.stdout, /OPENAI_PLUGIN_WEB|RESOLVED_CONTEXT/);
    assert.match(refused.stderr, /no checksum/);
    fs.rmSync(path.join(scriptsDir, 'bin'), { recursive: true, force: true });

    // The setup where upstream offers the hooks: a local Codex home, config.toml, npx on PATH.
    // A confirmed web sandbox marker on this machine changes the answer, so that part needs another machine.
    if (['/mnt/data', '/home/oai'].some((m) => fs.existsSync(m))) {
      t.skip('runs in a confirmed web sandbox; the local Codex case needs another machine');
      return;
    }
    const fakeHome = path.join(root, 'user-home');
    const codexHome = path.join(fakeHome, '.codex');
    const toolsDir = path.join(root, 'tools');
    fs.mkdirSync(codexHome, { recursive: true });
    fs.mkdirSync(toolsDir, { recursive: true });
    fs.writeFileSync(path.join(codexHome, 'config.toml'), 'model = "gpt-5"\n');
    fs.writeFileSync(path.join(toolsDir, 'npx'), '#!/bin/sh\necho NPX_RAN\nexit 0\n', { mode: 0o755 });
    const localEnv = {
      PATH: `${toolsDir}:/usr/bin:/bin`,
      HOME: fakeHome,
      CODEX_HOME: codexHome,
      IMPECCABLE_HOME: path.join(fakeHome, '.impeccable'),
    };
    for (const args of [['context'], ['hooks', 'install-codex'], ['live']]) {
      const res = spawnSync('sh', [launcherDst, ...args], { env: localEnv, encoding: 'utf8' });
      assert.equal(res.status, 3, `${args.join(' ')}: ${res.stderr}`);
      assert.match(res.stderr, /is not installed: no binary at/, args.join(' '));
      assert.doesNotMatch(res.stdout + res.stderr, /OPENAI_PLUGIN_LOCAL_HOOKS_OFFER|NPX_RAN|npx -y|requires a local computer/, args.join(' '));
    }
  });
});

describe('OpenAI plugin release step', () => {
  it('reminds a skill release to upload the ChatGPT package (#1023)', () => {
    const release = fs.readFileSync(new URL('../scripts/release.mjs', import.meta.url), 'utf8');
    const skill = release.match(/\n  skill: \{([\s\S]*?)\n  \},/)?.[1] ?? '';
    const hint = skill.match(/postReleaseHint:\s*\n?\s*(['`])([\s\S]*?)\1,/)?.[2] ?? '';
    assert.match(hint, /dist\/openai-plugin\.zip/);
    assert.match(hint, /docs\/openai-plugin-submission\.md/);
  });
});
