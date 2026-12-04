// Ghost mode on the board: ghost pieces and faded real ones (pieceLayer.js), trails and marks (board.js).

import { test } from 'node:test';
import assert from 'node:assert/strict';

const context = {
  clearRect() {}, fillRect() {}, save() {}, restore() {}, translate() {}, rotate() {}, fillText() {}, strokeText() {},
  createRadialGradient: () => ({ addColorStop() {} }),
};

const element = () => ({
  style: {}, width: 0, height: 0, children: [],
  getContext: () => context, setAttribute() {}, addEventListener() {}, appendChild() {}, removeChild() {},
});

const THREE = await import('three');
const { createPieceLayer } = await import('../src/three/pieceLayer.js');
const { createBoard } = await import('../src/three/board.js');
const { createMaterialSet } = await import('../src/three/materials.js');
const { onRedraw } = await import('../src/three/redraw.js');

const COLOR = '#B89CFF';

// the white knight has gone g1-f3-e5 and taken on c6
const PIECES = [
  { square: 'e1', piece: { role: 'king', color: 'white' } },
  { square: 'g1', piece: { role: 'knight', color: 'white' } },
  { square: 'd2', piece: { role: 'pawn', color: 'white' } },
  { square: 'e8', piece: { role: 'king', color: 'black' } },
  { square: 'd7', piece: { role: 'pawn', color: 'black' } },
  { square: 'c6', piece: { role: 'bishop', color: 'black' } },
];

const FRAME = {
  ghosts: [
    { square: 'c6', role: 'knight', color: 'white', last: true },
    { square: 'd5', role: 'pawn', color: 'black', last: false },
  ],
  departed: { square: 'e5', role: 'knight', color: 'white' },
  captured: { square: 'c6', role: 'bishop', color: 'black' },
  faded: ['g1', 'd7'],
  hidden: ['c6'],
  trails: [
    { from: 'g1', to: 'f3', knight: true },
    { from: 'd7', to: 'd5', knight: false },
    { from: 'f3', to: 'e5', knight: true },
    { from: 'e5', to: 'c6', knight: true },
  ],
  arrow: { from: 'e5', to: 'c6', knight: true },
  controls: [{ square: 'd4', hit: false }, { square: 'd8', hit: true }, { square: 'e7', hit: false }],
  check: 'e8',
};

const EMPTY = { ghosts: [], departed: null, captured: null, faded: [], hidden: [], trails: [], arrow: null, controls: [], check: null };

function makeLayer(settings = {}) {
  const mats = createMaterialSet('wood', null);
  const layer = createPieceLayer(new THREE.Scene(), mats, { pieceSet: 'staunton', pieceSet2d: 'glyph', animations: false, ...settings });
  layer.sync(PIECES, { instant: true });
  return { layer, mats };
}

/** Run `fn` with a hand-driven requestAnimationFrame. */
async function withFrames(fn) {
  const queue = [];
  const saved = globalThis.requestAnimationFrame;

  globalThis.requestAnimationFrame = (f) => queue.push(f);

  try {
    await fn((ms) => { for (const f of queue.splice(0)) f(performance.now() + ms); });
  } finally {
    if (saved) globalThis.requestAnimationFrame = saved;
    else delete globalThis.requestAnimationFrame;
  }
}

const meshesOf = (obj) => {
  const out = [];
  obj.traverse((o) => { if (o.isMesh) out.push(o); });
  return out;
};

const ghostGroup = (layer) => layer.group.getObjectByName('ghosts');
const ghostAt = (layer, square) => layer.group.getObjectByName('ghost-' + square);
const bodyOf = (obj) => meshesOf(obj).find((o) => o.name !== 'rim' && !o.userData.contactShadow && !o.userData.standIn);
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-6, `${a} is not ${b}`);

function assertSolid(layer) {
  for (const obj of layer.pieceObjects()) {
    assert.equal(obj.visible, true, obj.userData.square);
    for (const o of meshesOf(obj)) assert.ok(!o.userData.fadeMaterial, obj.userData.square + ' wears its shared material');
  }
}

function assertLooks(layer) {
  assert.equal(layer.meshAt('c6').visible, false, 'hidden under its ghost');

  for (const sq of ['g1', 'd7']) {
    near(bodyOf(layer.meshAt(sq)).material.opacity, 0.5);
    assert.equal(bodyOf(layer.meshAt(sq)).material.transparent, true);
  }

  assert.ok(!bodyOf(layer.meshAt('e1')).userData.fadeMaterial, 'an unmoved piece is untouched');
}

/** Remember every cloned material in the layer and whether it has been disposed. */
function trackClones(layer, seen) {
  for (const o of meshesOf(layer.group)) {
    if (!(o.userData.fadeMaterial || o.parent && inGhosts(o)) || seen.has(o.material)) continue;

    const entry = { disposed: false };
    o.material.addEventListener('dispose', () => { entry.disposed = true; });
    seen.set(o.material, entry);
  }
}

function inGhosts(o) {
  for (let p = o; p; p = p.parent) if (p.name === 'ghosts') return true;
  return false;
}

test('ghosts: pieces stand where the frame says, in their own material, with a rim in the line colour', () => {
  const { layer, mats } = makeLayer();
  const before = { opacity: mats.whitePiece.opacity, transparent: mats.whitePiece.transparent, emissive: mats.blackPiece.emissive.getHex() };

  layer.setGhosts(FRAME, { color: COLOR });

  assert.equal(ghostGroup(layer).children.length, 4, 'two ghosts, the square it left and the piece it took');

  const pawn = ghostAt(layer, 'd5');
  near(pawn.position.x, -0.5);
  near(bodyOf(pawn).material.opacity, 0.48);
  near(bodyOf(ghostAt(layer, 'c6')).material.opacity, 0.5);
  assert.notEqual(bodyOf(pawn).material, mats.blackPiece);
  assert.equal(bodyOf(pawn).material.color.getHex(), mats.blackPiece.color.getHex());

  const rim = meshesOf(pawn).find((o) => o.name === 'rim');
  assert.equal(rim.material.color.getHexString(), COLOR.slice(1).toLowerCase());
  assert.equal(rim.material.side, THREE.BackSide);

  assertLooks(layer);

  assert.deepEqual(
    { opacity: mats.whitePiece.opacity, transparent: mats.whitePiece.transparent, emissive: mats.blackPiece.emissive.getHex() },
    before, 'shared materials are never changed',
  );

  layer.dispose();
});

test('ghosts: they are not pieces, cannot be hit and cast nothing', () => {
  const { layer } = makeLayer();
  layer.setGhosts(FRAME, { color: COLOR });

  assert.equal(layer.pieceObjects().length, PIECES.length);
  assert.ok(layer.pieceObjects().every((o) => !inGhosts(o)));

  for (const obj of ghostGroup(layer).children) {
    assert.equal(obj.userData.role, undefined);

    for (const o of meshesOf(obj)) {
      assert.equal(o.castShadow, false);
      assert.equal(o.receiveShadow, false);
      assert.ok(!o.userData.contactShadow && !o.userData.standIn);
      assert.equal(layer.squareOf(o), null);

      const hits = [];
      o.raycast(new THREE.Raycaster(new THREE.Vector3(obj.position.x, 5, obj.position.z), new THREE.Vector3(0, -1, 0)), hits);
      assert.equal(hits.length, 0);
    }
  }

  layer.dispose();
});

test('ghosts: null restores every piece and frees every clone', () => {
  const { layer } = makeLayer();
  const materials = () => meshesOf(layer.group).map((o) => o.material);
  const before = materials();
  const seen = new Map();

  for (const frame of [FRAME, EMPTY, FRAME]) {
    layer.setGhosts(frame, { color: COLOR });
    trackClones(layer, seen);
  }

  layer.setGhosts(null, { color: null });

  assert.equal(ghostGroup(layer), undefined);
  assert.equal(layer.group.children.length, PIECES.length);
  assert.deepEqual(materials(), before);
  assertSolid(layer);
  assert.ok(seen.size > 5);
  assert.ok(Array.from(seen.values()).every((e) => e.disposed), 'no clone is left');

  layer.dispose();
});

test('ghosts: stepping reuses the ghost materials', () => {
  const { layer } = makeLayer();

  layer.setGhosts(FRAME, { color: COLOR });
  const first = bodyOf(ghostAt(layer, 'd5')).material;

  layer.setGhosts(EMPTY, { color: COLOR });
  layer.setGhosts(FRAME, { color: COLOR });
  assert.equal(bodyOf(ghostAt(layer, 'd5')).material, first);

  layer.dispose();
});

test('ghosts: they survive a sync, a set change, a 2D switch and a flip', () => {
  const { layer } = makeLayer();
  layer.setGhosts(FRAME, { color: COLOR });

  layer.sync(PIECES, { instant: true });
  assertLooks(layer);

  layer.setSet('minimal');
  assertLooks(layer);
  assert.equal(bodyOf(ghostAt(layer, 'd5')).geometry, bodyOf(layer.meshAt('d7')).geometry, 'ghosts follow the set');

  layer.setViewMode('2d');
  assertLooks(layer);
  assert.equal(bodyOf(ghostAt(layer, 'd5')).geometry, bodyOf(layer.meshAt('d7')).geometry);

  layer.setOrientation('black');
  near(ghostAt(layer, 'd5').rotation.y, Math.PI);

  layer.setViewMode('3d');
  assertLooks(layer);

  layer.setGhosts(null);
  assertSolid(layer);
  layer.dispose();
});

test('ghosts: a running 2D/3D cross-fade keeps the fades, and stepping or closing during it is safe', async () => {
  await withFrames(async (step) => {
    const { layer } = makeLayer({ animations: true });
    const seen = new Map();
    layer.setGhosts(FRAME, { color: COLOR });
    trackClones(layer, seen);

    layer.setViewMode('2d');
    assert.equal(layer.meshAt('c6').visible, false, 'hidden from the first frame of the fade');
    trackClones(layer, seen);

    step(120);
    assert.ok(bodyOf(layer.meshAt('d7')).material.opacity < 0.5);

    layer.setGhosts(EMPTY, { color: COLOR });
    layer.setGhosts(FRAME, { color: COLOR });
    step(5000);
    assertLooks(layer);
    trackClones(layer, seen);

    layer.setViewMode('3d');
    trackClones(layer, seen);
    step(60);
    layer.setGhosts(null);
    step(5000);

    assertSolid(layer);
    assert.equal(layer.group.children.length, PIECES.length);
    assert.ok(Array.from(seen.values()).every((e) => e.disposed), 'no clone is left');
    layer.dispose();
  });
});

test('ghosts: a capture played while they are up fades out and leaves nothing behind', async () => {
  await withFrames(async (step) => {
    const { layer, mats } = makeLayer({ animations: true });
    const seen = new Map();
    layer.setGhosts(FRAME, { color: COLOR });

    const after = PIECES.filter((p) => p.square !== 'd7' && p.square !== 'd2')
      .concat({ square: 'd7', piece: { role: 'pawn', color: 'white' } });

    layer.sync(after, { animateFrom: { from: 'd2', to: 'd7' } });
    trackClones(layer, seen);
    step(100);
    layer.setGhosts(null);
    step(5000);
    step(5000);

    assertSolid(layer);
    assert.equal(bodyOf(layer.meshAt('d7')).material, mats.whitePiece);
    assert.equal(layer.group.children.length, after.length);
    assert.ok(Array.from(seen.values()).every((e) => e.disposed), 'no clone is left');
    layer.dispose();
  });
});

test('ghosts: a theme change and an in-place palette or lighting change reach the clones', async () => {
  const { layer, mats } = makeLayer();
  layer.setGhosts(FRAME, { color: COLOR });

  mats.setPalette({ white: '#ff0000', black: '#00ff00' });
  await Promise.resolve();
  assert.equal(bodyOf(ghostAt(layer, 'd5')).material.color.getHex(), mats.blackPiece.color.getHex());
  assert.equal(bodyOf(layer.meshAt('g1')).material.color.getHex(), mats.whitePiece.color.getHex());
  assertLooks(layer);

  mats.setUnlit(true);
  await Promise.resolve();
  assert.equal(bodyOf(layer.meshAt('g1')).material.emissive.getHex(), mats.whitePiece.emissive.getHex());
  assert.equal(bodyOf(ghostAt(layer, 'c6')).material.toneMapped, false);

  const next = createMaterialSet('metal', null);
  layer.setMaterials(next);
  mats.dispose();
  assertLooks(layer);
  assert.equal(bodyOf(ghostAt(layer, 'd5')).material.metalness, next.blackPiece.metalness);

  layer.setGhosts(null);
  assert.equal(bodyOf(layer.meshAt('g1')).material, next.whitePiece);
  assertSolid(layer);
  layer.dispose();
});

test('ghosts: a real piece is solid while it is held', () => {
  const { layer } = makeLayer();
  layer.setGhosts(FRAME, { color: COLOR });

  layer.lift('c6');
  assert.equal(layer.meshAt('c6').visible, true);
  layer.lift('g1');
  assert.ok(!bodyOf(layer.meshAt('g1')).userData.fadeMaterial);

  layer.drop(null);
  assertLooks(layer);
  layer.dispose();
});

test('ghosts: every change asks for a frame, and a settled scene asks for no more', async () => {
  const { layer } = makeLayer();
  let asked = 0;
  const off = onRedraw(() => asked++);

  layer.setGhosts(FRAME, { color: COLOR });
  assert.equal(asked, 1);

  for (let i = 0; i < 5; i++) await Promise.resolve();
  assert.equal(asked, 1);

  layer.setGhosts(null);
  assert.equal(asked, 2);

  off();
  layer.dispose();
});

function withBoard(fn) {
  const saved = globalThis.document;
  globalThis.document = { createElement: element, createElementNS: element };

  try {
    const mk = () => new THREE.MeshBasicMaterial();
    const board = createBoard(new THREE.Scene(), { lightSquare: mk(), darkSquare: mk(), frame: mk() }, {});
    fn(board);
  } finally {
    if (saved) globalThis.document = saved;
    else delete globalThis.document;
  }
}

test('ghost marks: trails, arrow, controls and check sit in their own group and survive a 2D switch', () => {
  withBoard((board) => {
    const marks = board.overlays.getObjectByName('ghostMarks');
    const named = (prefix) => meshesOf(marks).filter((o) => o.name.startsWith(prefix));
    const top = (o) => o.geometry.attributes.position.getY(0);

    board.setArrows([{ from: 'a2', to: 'a4', color: 'green' }]);
    board.setGhostMarks(FRAME, { color: COLOR });

    for (const mode of ['3d', '2d', '3d']) {
      board.setViewMode(mode);

      assert.equal(named('ghost-trail-').length, 4);
      assert.equal(named('ghost-arrow-').length, 1);
      assert.equal(named('ghost-control-').length, 3);
      assert.equal(named('ghost-check-e8').length, 1);

      for (const t of named('ghost-trail-')) {
        assert.ok(top(t) > 0 && top(t) < 0.05, 'on the board, under the pieces');
        assert.equal(t.material.depthTest, true);
        assert.equal(t.material.color.getHexString(), COLOR.slice(1).toLowerCase());
      }

      assert.equal(named('ghost-arrow-')[0].material.depthTest, false, 'nothing hides this step');
    }

    const knight = named('ghost-trail-g1f3')[0].geometry;
    knight.computeBoundingBox();
    const box = knight.boundingBox;
    near(box.min.x, 1.5 - 0.045);
    near(box.max.x, 2.5 + 0.045);
    near(box.min.z, 1.5 - 0.045);
    near(box.max.z, 3.5 + 0.045);
    assert.equal(knight.attributes.position.count, 6, 'one L, not two overlapping strips');

    board.setGhostMarks(null, { color: null });
    assert.equal(meshesOf(marks).length, 0);
    assert.equal(board.overlays.getObjectByName('arrows').children.length, 1, "the game's own arrows are not touched");

    board.setGhostMarks(FRAME, { color: COLOR });
    const freed = [];
    for (const o of named('ghost-trail-')) o.geometry.addEventListener('dispose', () => freed.push(o.name));
    board.dispose();
    assert.equal(freed.length, 4);
  });
});

test('ghost marks: a leg that goes nowhere (a 960 castling rook) draws nothing', () => {
  withBoard((board) => {
    board.setGhostMarks({ ...EMPTY, trails: [{ from: 'f1', to: 'f1', knight: false }] }, { color: COLOR });
    assert.equal(meshesOf(board.overlays.getObjectByName('ghostMarks')).length, 0);
    board.dispose();
  });
});
