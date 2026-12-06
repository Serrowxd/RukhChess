// The key src/core/store.js writes; importing the store would bundle the chess code.
const SETTINGS_KEY = 'chessboard.settings';

export function readTheme(storage) {
  try {
    const raw = storage && storage.getItem(SETTINGS_KEY);
    const theme = raw ? JSON.parse(raw).uiTheme : null;

    return theme === 'light' || theme === 'dark' ? theme : 'auto';
  } catch (_) {
    return 'auto';
  }
}

export function applyTheme(root, theme) {
  if (theme === 'light' || theme === 'dark') root.setAttribute('data-theme', theme);
  else root.removeAttribute('data-theme');
}

export function followBoardTheme(win = globalThis) {
  let storage = null;

  try {
    storage = win.localStorage;
  } catch (_) {}

  const apply = () => applyTheme(win.document.documentElement, readTheme(storage));
  apply();

  win.addEventListener('storage', e => {
    if (e.key === SETTINGS_KEY || e.key == null) apply();
  });
}
