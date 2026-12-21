// Tests for scripts/gate-secrets.mjs (secrets in the commits about to be pushed). CI runs: node --test "scripts/test/*.test.mjs"
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseAddedLines, findSecrets, secretsInRange, SECRET_PATTERNS } from '../gate-secrets.mjs';
import { changedFiles, diffBase, rangeBase, EMPTY_TREE } from '../lib/git-range.mjs';
const GATE = join(dirname(fileURLToPath(import.meta.url)), '..', 'gate-secrets.mjs');
// Built by concatenation so this file never holds a literal secret.
const TOKEN = 'sk-ant-' + 'api03-abcdef0123456789abcdef0123456789';

const patch = (path, startLine, lines) =>
  ['diff --git a/' + path + ' b/' + path, 'index 111..222 100644', '--- a/' + path, '+++ b/' + path, '@@ -0,0 +' + startLine + ',' + lines.length + ' @@', ...lines.map((l) => '+' + l)].join('\n') + '\n';

test('parseAddedLines reports path and new-file line numbers for several files and hunks', () => {
  const p = patch('a.txt', 10, ['one', 'two']) + patch('dir with space/b.txt', 3, ['x']) +
    ['diff --git a/a.txt b/a.txt', '--- a/a.txt', '+++ b/a.txt', '@@ -5 +20 @@', '-gone', '+later'].join('\n') + '\n';
  assert.deepEqual(parseAddedLines(p), [
    { path: 'a.txt', line: 10, text: 'one' },
    { path: 'a.txt', line: 11, text: 'two' },
    { path: 'dir with space/b.txt', line: 3, text: 'x' },
    { path: 'a.txt', line: 20, text: 'later' },
  ]);
});

test('parseAddedLines ignores deletions, removed lines, and strips CRLF', () => {
  const del = ['diff --git a/old b/old', '--- a/old', '+++ /dev/null', '@@ -1 +0,0 @@', '-secret'].join('\n') + '\n';
  assert.deepEqual(parseAddedLines(del), []);
  assert.deepEqual(parseAddedLines(patch('a', 1, ['x']).replace(/\n/g, '\r\n')), [{ path: 'a', line: 1, text: 'x' }]);
});

test('a content line that looks like a file header cannot hide a later secret', () => {
  const p = ['diff --git a/f.txt b/f.txt', '--- a/f.txt', '+++ b/f.txt', '@@ -0,0 +1,3 @@', '+++ b/innocent.txt', '+ok', '+' + TOKEN].join('\n') + '\n';
  assert.deepEqual(parseAddedLines(p).map((l) => l.path), ['f.txt', 'f.txt', 'f.txt']);
  assert.deepEqual(findSecrets(p), ['f.txt:3: possible leaked secret (Anthropic API key)']);
});

test('findSecrets catches every pattern, never prints the secret, skips tests and removed lines', () => {
  const samples = {
    'Anthropic API key': TOKEN,
    'Google API key': 'AI' + 'za' + 'A'.repeat(24),
    'GitHub token': 'gh' + 'p_' + 'a'.repeat(24),
    'Slack token': 'xo' + 'xb-' + '1234567890' + 'abc',
    'Private key header': '-----BEGIN ' + 'PRIVATE KEY-----',
  };
  assert.deepEqual(Object.keys(samples).sort(), SECRET_PATTERNS.map((p) => p.name).sort());
  for (const [name, text] of Object.entries(samples)) {
    const out = findSecrets(patch('src/a.rs', 7, ['let x = 1;', text]));
    assert.deepEqual(out, ['src/a.rs:8: possible leaked secret (' + name + ')']);
    assert.ok(!out.join('').includes(text));
  }
  assert.deepEqual(findSecrets(patch('scripts/test/x.mjs', 1, [TOKEN])), []);
  assert.deepEqual(findSecrets(patch('scripts/lint-quality.mjs', 1, [TOKEN])), []);
  const removed = ['diff --git a/f b/f', '--- a/f', '+++ b/f', '@@ -1 +1 @@', '-' + TOKEN, '+clean'].join('\n') + '\n';
  assert.deepEqual(findSecrets(removed), []);
  assert.equal(findSecrets(patch('a', 1, [TOKEN]) + patch('b', 1, [TOKEN])).length, 2);
});

const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
function repo(files) {
  const d = mkdtempSync(join(tmpdir(), 'gate-git-'));
  git(d, 'init', '-q', '-b', 'main');
  git(d, 'config', 'user.email', 't@example.com');
  git(d, 'config', 'user.name', 't');
  writeFileSync(join(d, 'seed.txt'), 'seed\n');
  git(d, 'add', '-A'); git(d, 'commit', '-q', '-m', 'seed');
  const base = git(d, 'rev-parse', 'HEAD');
  for (const [name, text] of Object.entries(files)) { mkdirSync(dirname(join(d, name)), { recursive: true }); writeFileSync(join(d, name), text); }
  git(d, 'add', '-A'); git(d, 'commit', '-q', '-m', 'change');
  return { d, base };
}
const gate = (cwd) => spawnSync('node', [GATE], { cwd, encoding: 'utf8' });

test('real git: a pushed secret is found, listed, and never printed', () => {
  const { d, base } = repo({ 'cfg.txt': 'k = ' + TOKEN + '\n' });
  try {
    assert.deepEqual(secretsInRange(base, d), ['cfg.txt:1: possible leaked secret (Anthropic API key)']);
    assert.deepEqual(changedFiles(base, d), ['cfg.txt']);
    assert.equal(diffBase(d), 'HEAD~1'); // no origin/main in a scratch repo, so it falls back to the parent commit
    const r = gate(d);
    assert.equal(r.status, 1);
    assert.match(r.stderr, /possible leaked secret/);
    assert.ok(!r.stderr.includes(TOKEN) && !r.stdout.includes(TOKEN));
  } finally { rmSync(d, { recursive: true, force: true }); }
});

test('a token is caught in every file shape git renders as binary, and non-ASCII paths are reported readably', () => {
  const { d, base } = repo({
    '.gitattributes': '*.cfg binary\n*.env -diff\n',
    'dump.bin': 'x\0k = ' + TOKEN + '\n',
    'a.cfg': 'k = ' + TOKEN + '\n',
    'b.env': 'k = ' + TOKEN + '\n',
    'café.txt': 'k = ' + TOKEN + '\n',
  });
  try {
    const found = secretsInRange(base, d);
    for (const p of ['dump.bin', 'a.cfg', 'b.env', 'café.txt']) assert.ok(found.some((l) => l.startsWith(p + ':')), p + ' slipped through: ' + found.join('|'));
    assert.ok(!found.join('').includes(TOKEN));
  } finally { rmSync(d, { recursive: true, force: true }); }
});

test('rangeBase: --range takes the part before .., a missing base means everything', () => {
  const { d, base } = repo({ 'a.txt': 'x\n' });
  try {
    assert.equal(rangeBase(['--range', base + '..HEAD'], d), base);
    assert.equal(rangeBase(['--range', 'nonexistent-ref..HEAD'], d), EMPTY_TREE);
    assert.equal(rangeBase([], d), 'HEAD~1');
  } finally { rmSync(d, { recursive: true, force: true }); }
});
