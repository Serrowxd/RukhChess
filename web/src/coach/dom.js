const SVG_NS = 'http://www.w3.org/2000/svg';

export function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;

  return node;
}

export function svg(tag, attrs = {}, text) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  if (text != null) node.textContent = text;

  return node;
}

export function card(cls, heading) {
  const box = el('div', 'card' + (cls ? ' ' + cls : ''));
  if (heading) box.append(el('h2', null, heading));

  return box;
}
