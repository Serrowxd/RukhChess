import { test } from 'node:test';
import assert from 'node:assert/strict';

class Element {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.childNodes = [];
    this.parentNode = null;
    this.className = '';
    this.dataset = {};
    this.hidden = false;
    this.disabled = false;
    this.attrs = new Map();
    this.listeners = new Map();
    this.style = {};

    const names = () => this.className.split(' ').filter(Boolean);

    this.classList = {
      contains: c => names().includes(c),
      add: c => { if (!names().includes(c)) this.className = [...names(), c].join(' '); },
      remove: (...cs) => { this.className = names().filter(c => !cs.includes(c)).join(' '); },
      toggle: (c, on) => { on ? this.classList.add(c) : this.classList.remove(c); },
    };
  }

  get nodeType() { return 1; }
  get children() { return this.childNodes.filter(c => c.nodeType === 1); }

  get textContent() { return this.childNodes.map(c => c.textContent).join(''); }
  set textContent(v) { this.replaceChildren(...(v === '' ? [] : [document.createTextNode(String(v))])); }

  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  removeAttribute(k) { this.attrs.delete(k); }

  addEventListener(type, fn) { this.listeners.set(type, fn); }

  appendChild(c) {
    c.remove && c.remove();
    this.childNodes.push(c);
    c.parentNode = this;
    return c;
  }

  append(...cs) { for (const c of cs) this.appendChild(c); }

  replaceChildren(...cs) {
    this.childNodes = [];
    this.append(...cs);
  }

  remove() {
    if (this.parentNode) this.parentNode.childNodes = this.parentNode.childNodes.filter(c => c !== this);
    this.parentNode = null;
  }
}

globalThis.Element = Element;
globalThis.window = { innerWidth: 1000, innerHeight: 800, addEventListener() {}, removeEventListener() {} };
globalThis.document = {
  activeElement: null,
  createElement: tag => new Element(tag),
  createTextNode: text => ({ nodeType: 3, textContent: String(text), parentNode: null }),
  addEventListener() {}, removeEventListener() {},
};
document.body = new Element('body');

const { createTopbar } = await import('../src/ui/topbar.js');
const { createStore } = await import('../src/core/store.js');

const visibleCoach = bar => bar.el.children.filter(n => n.textContent === 'Coach' && !n.hidden);

function mounted() {
  const store = createStore({ storage: null });
  const topbar = createTopbar({ store, actions: store.actions, stage: new Element('div') });
  topbar.update();
  return { store, topbar };
}

test('with no program the board has no Coach link', () => {
  const { store, topbar } = mounted();

  assert.deepEqual(visibleCoach(topbar), []);

  store.dispose();
});

test('showCoach(true) shows a Coach link right after the title, opening /coach/ in the same window', () => {
  const { store, topbar } = mounted();

  topbar.showCoach(true);

  const [link] = visibleCoach(topbar);
  assert.ok(link);
  assert.equal(link.tagName, 'A');
  assert.equal(link.getAttribute('href'), '/coach/');
  assert.equal(link.getAttribute('target'), null);

  const kids = topbar.el.children;
  assert.equal(kids[0].tagName, 'H1');
  assert.equal(kids[0].textContent, 'Rukh');
  assert.equal(kids[1], link);

  topbar.update();
  assert.deepEqual(visibleCoach(topbar), [link]);

  topbar.showCoach(false);
  assert.deepEqual(visibleCoach(topbar), []);

  store.dispose();
});
