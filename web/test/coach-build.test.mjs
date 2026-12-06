import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const { buildCoach } = await import('../build.mjs');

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
