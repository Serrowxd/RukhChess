import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const { buildCoach, buildCheck } = await import('../build.mjs');

function fixture() {
  const dir = mkdtempSync(join(tmpdir(), 'rukh-coach-build-'));
  const src = join(dir, 'src');
  mkdirSync(src);

  writeFileSync(join(src, 'style.css'), '.coach-fixture { color: red; }\n');
  writeFileSync(join(src, 'main.js'), "import './style.css';\ndocument.title = 'coach fixture ' + (1 + 1);\n");
  writeFileSync(join(dir, 'index.html'), '<!DOCTYPE html><title>Coach</title><script src="app.js"></script>\n');

  return { dir, entry: join(src, 'main.js'), html: join(dir, 'index.html'), out: join(dir, 'dist', 'coach') };
}

test('the coach build writes coach/index.html, coach/app.js and coach/app.css', async () => {
  const f = fixture();

  try {
    const built = await buildCoach({ entry: f.entry, html: f.html, out: f.out, dev: false, logLevel: 'silent' });
    assert.equal(built, true);

    assert.equal(readFileSync(join(f.out, 'index.html'), 'utf8'), readFileSync(f.html, 'utf8'));

    const js = readFileSync(join(f.out, 'app.js'), 'utf8');
    assert.match(js, /coach fixture/);
    assert.doesNotMatch(js, /\bimport\b/);

    assert.match(readFileSync(join(f.out, 'app.css'), 'utf8'), /coach-fixture/);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
});

test('with no coach entry the build is skipped and writes nothing', async () => {
  const f = fixture();

  try {
    const built = await buildCoach({ entry: join(f.dir, 'missing.js'), html: f.html, out: f.out, logLevel: 'silent' });
    assert.equal(built, false);
    assert.equal(existsSync(f.out), false);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
});

test('the check build writes coach/check/index.html, app.js and app.css', async () => {
  const f = fixture();
  const out = join(f.dir, 'dist', 'coach', 'check');

  try {
    const built = await buildCheck({ entry: f.entry, html: f.html, out, dev: false, logLevel: 'silent' });
    assert.equal(built, true);

    assert.equal(readFileSync(join(out, 'index.html'), 'utf8'), readFileSync(f.html, 'utf8'));
    assert.match(readFileSync(join(out, 'app.js'), 'utf8'), /coach fixture/);
    assert.match(readFileSync(join(out, 'app.css'), 'utf8'), /coach-fixture/);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
});

test('with no check entry the check build is skipped', async () => {
  const f = fixture();

  try {
    assert.equal(await buildCheck({ entry: join(f.dir, 'missing.js'), html: f.html, out: f.out, logLevel: 'silent' }), false);
    assert.equal(existsSync(f.out), false);
  } finally {
    rmSync(f.dir, { recursive: true, force: true });
  }
});

test('the real check page bundles on its own, with its words', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'rukh-check-build-'));
  const out = join(dir, 'check');

  try {
    assert.equal(await buildCheck({ out, dev: false, logLevel: 'silent' }), true);

    const js = readFileSync(join(out, 'app.js'), 'utf8');
    assert.match(js, /Check the coach/);
    assert.match(js, /All checked\. Thank you\./);
    assert.match(readFileSync(join(out, 'index.html'), 'utf8'), /<script src="app\.js"><\/script>/);
    assert.match(readFileSync(join(out, 'app.css'), 'utf8'), /\.diagram/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
