import { svg } from './dom.js';
import { chartModel, sparkModel } from './model.js';

export function ratingChart(points, width) {
  const m = chartModel(points, width);
  const root = svg('svg', { class: 'chart', viewBox: `0 0 ${m.width} ${m.height}` });

  for (const g of m.grid) {
    root.append(svg('line', { class: 'grid', x1: m.left, x2: m.right, y1: g.y, y2: g.y }));
    root.append(svg('text', { x: m.left - 8, y: g.y + 4, 'text-anchor': 'end' }, g.label));
  }

  for (const mo of m.months) {
    root.append(svg('text', { x: mo.x, y: m.height - 8, 'text-anchor': 'middle' }, mo.label));
  }

  const pts = m.line.map(p => p.join(',')).join(' ');
  const firstX = m.line[0][0];
  const lastX = m.line.at(-1)[0];

  root.append(svg('polygon', { class: 'area', points: `${firstX},${m.bottom} ${pts} ${lastX},${m.bottom}` }));
  root.append(svg('polyline', { class: 'ln', points: pts }));

  if (m.peak && m.line.length > 1) {
    root.append(svg('circle', { class: 'peak', cx: m.peak.x, cy: m.peak.y, r: 4 }));
    root.append(svg('text', { x: m.peak.x, y: m.peak.y - 10, 'text-anchor': 'middle' }, m.peak.label));
  }

  root.append(svg('circle', { class: 'dot', cx: m.last.x, cy: m.last.y, r: 5 }));
  root.append(svg('text', { class: 'last', x: m.last.x + 10, y: m.last.y + 4 }, m.last.label));

  return root;
}

export function spark(values, width = 280, height = 34) {
  const pts = sparkModel(values, width, height);
  const root = svg('svg', { class: 'spark', viewBox: `0 0 ${width} ${height}`, preserveAspectRatio: 'none' });

  root.append(svg('polyline', { class: 'spark-ln', points: pts.map(p => p.join(',')).join(' ') }));

  const end = pts.at(-1);
  root.append(svg('circle', { class: 'spark-dot', cx: end[0] - 3, cy: end[1], r: 3 }));

  return root;
}
