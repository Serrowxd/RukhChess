import { el } from './dom.js';
import { words } from './words.js';

export function dropBox({ onText, onFile }) {
  const drop = el('textarea', 'drop');
  drop.placeholder = words.import.placeholder;
  drop.spellcheck = false;

  drop.addEventListener('paste', e => {
    e.preventDefault();
    const text = e.clipboardData ? e.clipboardData.getData('text') : '';
    if (text) onText(text);
  });

  drop.addEventListener('dragover', e => {
    e.preventDefault();
    drop.classList.add('over');
  });

  drop.addEventListener('dragleave', () => drop.classList.remove('over'));

  drop.addEventListener('drop', e => {
    e.preventDefault();
    drop.classList.remove('over');

    const files = e.dataTransfer ? e.dataTransfer.files : null;
    if (files && files.length) return onFile(files[0]);

    const text = e.dataTransfer ? e.dataTransfer.getData('text') : '';
    if (text) onText(text);
  });

  return drop;
}

export function resultLine(result, onUndo) {
  const box = el('div', 'result');
  const p = el('p');
  box.append(p);

  if (result.kind === 'added') {
    p.append(el('b', null, result.added));
    if (result.rest) p.append(' ' + result.rest);

    if (result.batch) {
      const undo = el('button', 'link', words.import.undo);
      undo.addEventListener('click', () => onUndo(result.batch));
      box.append(undo);
    }
  } else {
    p.textContent = result.text;
    if (result.kind === 'refused') box.classList.add('bad');
  }

  return box;
}

export function importBox({ busy, result, onText, onFile, onUndo }) {
  const box = el('div', 'import');
  box.append(dropBox({ onText, onFile }));

  if (busy) {
    const bar = el('div', 'busy');
    bar.append(el('i'));
    box.append(bar);
  }

  if (!busy && result) box.append(resultLine(result, onUndo));

  return box;
}

export function namesPickerView(picker, { onAdd, onRemove, onMore }) {
  const box = el('div', 'who');
  box.append(el('strong', null, words.import.whichPlayer));

  for (const c of picker.chosen) {
    const b = el('button', 'btn', c.name);
    b.setAttribute('aria-pressed', 'true');
    b.addEventListener('click', () => onRemove(c.key));
    box.append(b);
  }

  for (const o of picker.options) {
    const b = el('button', 'btn', o.name);
    b.setAttribute('aria-pressed', 'false');
    b.append(' ', el('small', null, String(o.games)));
    b.addEventListener('click', () => onAdd(o.name));
    box.append(b);
  }

  if (picker.more) {
    const more = el('button', 'link', words.import.more);
    more.addEventListener('click', onMore);
    box.append(more);
  }

  return box;
}
