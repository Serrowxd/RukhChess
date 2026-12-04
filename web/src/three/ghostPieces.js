import * as THREE from 'three';

const OPACITY = { white: { still: 0.34, last: 0.5 }, black: { still: 0.48, last: 0.66 } };
const RIM = { still: 0.55, last: 0.95 };
const DEPARTED = { opacity: 0.12, rim: 0.2 };
const CAPTURED = { opacity: 0.16, rim: 0.6, color: '#d9504a' };
const BLACK_GLOW = 0.06;
const RIM_WIDTH = 0.022;        // board units, the same on every set
const RIM_LIFT = 0.026;         // keeps the rim's underside above the squares
const RIM_ORDER = -0.5;         // under every piece, over the contact shadows (-1)
const CAPTURED_ORDER = -0.1;    // under the piece that took it

const noRaycast = () => {};

function growRim(shader) {
  shader.vertexShader = shader.vertexShader.replace('#include <project_vertex>', [
    '#include <project_vertex>',
    `mvPosition.xyz += normalize( normalMatrix * normal ) * ${RIM_WIDTH};`,
    `mvPosition.xyz += ( viewMatrix * vec4( 0.0, ${RIM_LIFT}, 0.0, 0.0 ) ).xyz;`,
    'gl_Position = projectionMatrix * mvPosition;',
  ].join('\n'));
}

/** What can change in place on a shared material; a clone made under another state is out of date. */
export function materialState(m) {
  return [
    m.version, m.opacity, m.visible, m.map ? m.map.uuid : '',
    m.color ? m.color.getHex() : '', m.emissive ? m.emissive.getHex() : '',
  ].join('|');
}

/** Translucent pieces for a line's frame. `make(piece)` builds a placed piece; `cloneMaterial(m)` copies a shared one. */
export function createGhostPieces(parent, { make, cloneMaterial }) {
  const group = new THREE.Group();
  group.name = 'ghosts';

  // kept from step to step, so stepping never recompiles a shader
  const bodies = new Map();   // source material -> Map(look -> clone)
  const rims = new Map();

  function bodyMaterial(source, look) {
    if (!bodies.has(source)) bodies.set(source, new Map());

    const clones = bodies.get(source);
    const key = [look.opacity, look.glow, look.solid].join('|');
    let m = clones.get(key);

    if (!m) {
      m = cloneMaterial(source);
      m.opacity = look.opacity * (source.transparent ? source.opacity : 1);
      m.transparent = true;
      m.depthWrite = look.solid && source.depthWrite;
      if (look.solid) m.side = THREE.FrontSide;

      if (look.glow && m.emissive && m.emissive.getHex() === 0) {
        m.emissive.set(look.glow);
        m.emissiveIntensity = BLACK_GLOW;
      }

      clones.set(key, m);
    }

    return m;
  }

  function rimMaterial(look) {
    const key = [look.color, look.rim].join('|');
    let m = rims.get(key);

    if (!m) {
      m = new THREE.MeshBasicMaterial({
        color: look.color, opacity: look.rim, transparent: true, depthWrite: false, side: THREE.BackSide,
      });
      m.onBeforeCompile = growRim;
      rims.set(key, m);
    }

    return m;
  }

  function add(piece, look) {
    const obj = make(piece);
    const meshes = [];

    obj.traverse((o) => { if (o.isMesh) meshes.push(o); });

    for (const o of meshes) {
      if (o.userData.contactShadow || o.userData.standIn || (look.noCard && o.userData.glyphCard)) {
        o.removeFromParent();
        continue;
      }

      o.material = bodyMaterial(o.material, look);
      o.renderOrder += look.order || 0;
      o.castShadow = false;
      o.receiveShadow = false;   // VSM also draws receivers into the shadow map
      o.raycast = noRaycast;

      if (o.userData.glyphCard) continue;

      const rim = new THREE.Mesh(o.geometry, rimMaterial(look));
      rim.name = 'rim';
      rim.renderOrder = RIM_ORDER;
      rim.raycast = noRaycast;
      o.add(rim);
    }

    // no role, colour or square of its own: nothing may take a ghost for a piece
    obj.userData = { ghost: piece };
    obj.name = 'ghost-' + piece.square;
    group.add(obj);
  }

  return {
    group,

    /** Replace every ghost with the frame's. */
    show(frame, color) {
      group.clear();

      for (const g of frame.ghosts) {
        const pose = g.last ? 'last' : 'still';
        add(g, { color, opacity: OPACITY[g.color][pose], rim: RIM[pose], glow: g.color === 'black' ? color : null, solid: true });
      }

      if (frame.departed) add(frame.departed, { color, ...DEPARTED, solid: false });

      if (frame.captured) {
        const noCard = frame.ghosts.some((g) => g.square === frame.captured.square);
        add(frame.captured, { ...CAPTURED, solid: false, order: CAPTURED_ORDER, noCard });
      }

      parent.add(group);
    },

    /** Turn each ghost to `yawFor(piece)`. */
    turn(yawFor) {
      for (const obj of group.children) obj.rotation.y = yawFor(obj.userData.ghost);
    },

    /** Remove every ghost and free the cloned materials. */
    clear() {
      group.clear();
      group.removeFromParent();

      for (const clones of bodies.values()) for (const m of clones.values()) m.dispose();
      for (const m of rims.values()) m.dispose();

      bodies.clear();
      rims.clear();
    },
  };
}
