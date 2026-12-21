import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { scanSourceText, scanDirectory } from '../lint-quality.mjs';

test('quality linter catches dbg!, todo!, unimplemented!, unwrap in prod, line limit, and leaked secrets', () => {
  const badRust = [
    'pub fn run() {',
    '  dbg!(42);',
    '  let x: Option<i32> = None;',
    '  let _ = x.unwrap();',
    '  todo!();',
    '  unimplemented!();',
    '}',
  ].join('\n');

  for (const rel of ['src/lib.rs', 'crates/core/src/lib.rs']) {
    const findings = scanSourceText(rel, badRust);
    assert.ok(findings.some((f) => /dbg!/.test(f)), rel);
    assert.ok(findings.some((f) => /todo!/.test(f)), rel);
    assert.ok(findings.some((f) => /unimplemented!/.test(f)), rel);
    assert.ok(findings.some((f) => /unwrap/.test(f)), rel);
  }

  const tooLong = Array.from({ length: 1501 }, () => 'pub fn x() {}').join('\n');
  assert.ok(scanSourceText('src/huge.rs', tooLong).some((f) => /exceeds 1500 lines/.test(f)));
  assert.deepEqual(scanSourceText('tests/huge_test.rs', tooLong), []);

  const secretFindings = scanSourceText(
    'src/auth.rs',
    'const KEY: &str = "sk-ant-api03-1234567890abcdef";',
  );
  assert.ok(secretFindings.some((f) => /secret/i.test(f)));
});

test('quality linter allows unwrap inside #[cfg(test)] and clean prod code passes', () => {
  const cleanRust = [
    'pub fn add(a: i32, b: i32) -> i32 { a + b }',
    '#[cfg(test)]',
    'mod tests {',
    '  #[test]',
    '  fn works() { assert_eq!(Some(1).unwrap(), 1); }',
    '}',
  ].join('\n');
  assert.deepEqual(scanSourceText('src/math.rs', cleanRust), []);

  const dir = mkdtempSync(join(tmpdir(), 'vitrum-lint-'));
  try {
    mkdirSync(join(dir, 'src'), { recursive: true });
    writeFileSync(join(dir, 'src', 'lib.rs'), cleanRust);
    assert.deepEqual(scanDirectory(dir), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('quality linter catches leaked tokens across prod, scripts, and tests', () => {
  const oauthAccess = 'sk-ant-' + 'oat01-9f8e7d6c5b4a3210fedcba9876543210';
  const oauthRefresh = 'sk-ant-' + 'ort01-0123456789abcdef0123456789abcdef';
  const apiKey = 'sk-ant-' + 'api03-abcdef0123456789abcdef0123456789';
  const slackToken = 'xoxb-' + '1234567890-abcdef123456';

  const cases = [
    ['src/credentials.rs', `const TOKEN: &str = "${oauthAccess}";`],
    ['src/refresh.rs', `const REFRESH: &str = "${oauthRefresh}";`],
    ['src/server.rs', `#[cfg(test)]\nmod t { const K: &str = "${oauthAccess}"; }`],
    ['tests/proxy.rs', `const LEAKED: &str = "${oauthAccess}";`],
    ['scripts/gate-secrets.mjs', `const token = '${oauthRefresh}';`],
    ['src/lib.rs', `const KEY: &str = "${apiKey}";`],
    ['src/notify.rs', `const SLACK: &str = "${slackToken}";`],
  ];

  for (const [relPath, source] of cases) {
    const findings = scanSourceText(relPath, source);
    assert.ok(
      findings.some((f) => /secret/i.test(f)),
      `expected secret finding for ${relPath}, got: ${JSON.stringify(findings)}`,
    );
  }

  assert.deepEqual(
    scanSourceText(
      'tests/credentials.rs',
      'const TOKEN: &str = "test-oauth-access-token-fixture";',
    ),
    [],
  );

  const dir = mkdtempSync(join(tmpdir(), 'vitrum-oauth-leak-'));
  try {
    mkdirSync(join(dir, 'src'), { recursive: true });
    writeFileSync(
      join(dir, 'src', 'leak.rs'),
      `pub const ACCESS: &str = "${oauthAccess}";\npub const REFRESH: &str = "${oauthRefresh}";\n`,
    );
    const dirFindings = scanDirectory(dir);
    assert.ok(
      dirFindings.length >= 2 && dirFindings.every((f) => /secret/i.test(f)),
      `expected scanDirectory to catch both OAuth tokens, got: ${JSON.stringify(dirFindings)}`,
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
