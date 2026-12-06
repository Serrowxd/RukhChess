import { el } from './dom.js';


export function renderStrip(node, view, onAct) {
  node.replaceChildren();
  node.hidden = !view;

  if (!view) return;

  const b = el('button', 'btn', view.button);
  b.addEventListener('click', () => onAct(view.action));

  node.append(el('p', null, view.text), b);
}
