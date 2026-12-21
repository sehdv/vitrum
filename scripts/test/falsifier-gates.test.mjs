// Falsifier regression tests: changed files and secrets the push gates must catch but currently miss.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
const SCRIPTS = join(dirname(fileURLToPath(import.meta.url)), '..');
const git = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8' }).trim();
function repo(files) {
  const d = mkdtempSync(join(tmpdir(), 'falsifier-gate-'));
  git(d, 'init', '-q', '-b', 'main');
  git(d, 'config', 'user.email', 't@example.com');
  git(d, 'config', 'user.name', 't');
  writeFileSync(join(d, 'seed.txt'), 'seed\n');
  git(d, 'add', '-A'); git(d, 'commit', '-q', '-m', 'seed');
  for (const [n, t] of Object.entries(files)) { mkdirSync(dirname(join(d, n)), { recursive: true }); writeFileSync(join(d, n), t); }
  git(d, 'add', '-A'); git(d, 'commit', '-q', '-m', 'change');
  return d;
}
const gate = (script, d) => spawnSync('node', [join(SCRIPTS, script), '--range', 'HEAD~1..HEAD'], { cwd: d, encoding: 'utf8' });
const TOKEN = 'ghp_' + 'A'.repeat(30);

test('gate-files: a broken JSON file with a non-ASCII name blocks the push', () => {
  const d = repo({ 'café.json': '{"a":' });
  try {
    const r = gate('gate-files.mjs', d);
    assert.equal(r.status, 1, r.stdout);
  } finally { rmSync(d, { recursive: true, force: true }); }
});

test('gate-files: every broken file is caught whatever its path (non-ASCII dir or name, spaces)', () => {
  for (const name of ['café.json', 'données/ok.json', 'ünï/brökèn.mjs', 'dir with space/naïve file.json']) {
    const d = repo({ [name]: name.endsWith('.json') ? '{"a":' : 'const x = ;\n' });
    try {
      const r = gate('gate-files.mjs', d);
      assert.equal(r.status, 1, name + ' slipped through: ' + r.stdout);
    } finally { rmSync(d, { recursive: true, force: true }); }
  }
});

test('gate-secrets: a token in a file git sees as binary (contains NUL) blocks the push', () => {
  const d = repo({ 'key.txt': 'x\0y\n' + TOKEN + '\n' });
  try {
    const r = gate('gate-secrets.mjs', d);
    assert.equal(r.status, 1, r.stdout);
  } finally { rmSync(d, { recursive: true, force: true }); }
});

test('gate-secrets: a token is caught in every file shape git renders as binary', () => {
  const cases = [
    { 'dump.bin': Buffer.concat([Buffer.from([0, 1, 2]), Buffer.from('\n' + TOKEN + '\n')]) },
    { '.gitattributes': '*.cfg binary\n', 'app.cfg': 'token=' + TOKEN + '\n' },
    { '.gitattributes': '*.env -diff\n', 'prod.env': 'GH=' + TOKEN + '\n' },
  ];
  for (const files of cases) {
    const d = repo(files);
    try {
      const r = gate('gate-secrets.mjs', d);
      assert.equal(r.status, 1, Object.keys(files).join(',') + ' slipped through: ' + r.stdout);
    } finally { rmSync(d, { recursive: true, force: true }); }
  }
});
