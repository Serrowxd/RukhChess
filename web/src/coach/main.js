import './coach.css';
import { el } from './dom.js';
import { words } from './words.js';
import { createApi } from './api.js';
import { followBoardTheme } from './theme.js';
import { importLine, refusalLine, fileRefusal, stripView, ROWS_PER_PAGE } from './model.js';
import { renderToday } from './today.js';
import { renderProgress } from './progress.js';
import { renderGames } from './games.js';
import { renderStrip } from './strip.js';
import { createEngineHost } from '../engine/engineHost.js';

const TABS = ['today', 'progress', 'games'];

const api = createApi();

const state = {
  data: { games: [], choose: [], names: [] },
  tab: 'today',
  pick: {},
  ui: { boxOpen: false, shown: ROWS_PER_PAGE, allNames: false },
  importState: { busy: false, result: null },
};

const sections = {};
const strip = el('div', 'strip');
strip.hidden = true;
const tabButtons = {};


function topbar() {
  const bar = el('header', 'topbar');
  bar.append(el('span', 'brand', words.page.brand));

  const nav = el('nav', 'nav');
  const board = el('a', null, words.page.board);
  board.href = '/';
  const coach = el('span', 'on', words.page.coach);
  coach.setAttribute('aria-current', 'page');
  nav.append(board, coach);
  bar.append(nav);

  const sub = el('div', 'sub');
  sub.setAttribute('role', 'tablist');

  for (const tab of TABS) {
    const b = el('button', null, words.page.tabs[tab]);
    b.setAttribute('role', 'tab');
    b.addEventListener('click', () => {
      location.hash = tab;
    });

    tabButtons[tab] = b;
    sub.append(b);
  }

  bar.append(sub);
  return bar;
}


function setResult(result) {
  state.importState = { busy: false, result };
}

function refused(error) {
  const text = refusalLine(error);
  return text ? { kind: 'refused', text } : null;
}

async function loadStrip() {
  renderStrip(strip, stripView(await api.analysis()), onStrip);
}

async function onStrip(action) {
  if (action === 'pause') await api.pause();
  if (action === 'continue') await api.resume();

  await loadStrip();
}

async function load() {
  loadStrip();

  const res = await api.games();

  if (res.ok) {
    state.data = {
      games: res.body.games || [],
      choose: res.body.choose || [],
      names: res.body.names || [],
    };
  } else if (!state.importState.result) {
    setResult(refused(res.error));
  }

  render();
}

async function runImport(send) {
  state.importState = { busy: true, result: null };
  render();

  const res = await send();

  if (res.ok) {
    const line = importLine(res.body);
    setResult({ kind: 'added', added: line.added, rest: line.rest, batch: res.body.batch || null });
    state.ui.boxOpen = true;
    state.ui.shown = ROWS_PER_PAGE;
    state.ui.allNames = false;
    if (state.tab === 'today') location.hash = 'games';
  } else {
    setResult(refused(res.error));
  }

  await load();
}

const handlers = {
  onText: text => runImport(() => api.importText(text)),

  onFile: file => {
    const tooBig = fileRefusal(file.size);

    if (tooBig) {
      setResult({ kind: 'refused', text: tooBig });
      render();
      return;
    }

    runImport(() => api.importFile(file));
  },

  onUndo: async batch => {
    const res = await api.undo(batch);
    setResult(res.ok ? { kind: 'note', text: words.import.undone } : refused(res.error));
    await load();
  },

  onAdd: async name => {
    const res = await api.names({ names: [name] });
    if (!res.ok) setResult(refused(res.error));
    await load();
  },

  onRemove: async name => {
    const res = await api.names({ remove: [name] });
    if (!res.ok) setResult(refused(res.error));
    await load();
  },

  onMore: () => {
    state.ui.allNames = true;
    render();
  },

  onMoreRows: () => {
    state.ui.shown += ROWS_PER_PAGE;
    render();
  },

  onToggleBox: () => {
    state.ui.boxOpen = !state.ui.boxOpen;
    if (!state.ui.boxOpen) setResult(null);
    render();
  },
};


function renderTab(tab) {
  const now = Date.now();
  const ctx = { data: state.data, now, importState: state.importState, handlers, ui: state.ui };

  if (tab === 'today') renderToday(sections.today, ctx);
  if (tab === 'games') renderGames(sections.games, ctx);

  if (tab === 'progress') {
    renderProgress(sections.progress, {
      ...ctx,
      pick: state.pick,
      onPick: pick => {
        state.pick = pick;
        renderTab('progress');
      },
    });
  }
}

function render() {
  for (const tab of TABS) {
    const on = tab === state.tab;
    sections[tab].hidden = !on;
    tabButtons[tab].classList.toggle('on', on);
    tabButtons[tab].setAttribute('aria-selected', String(on));
  }

  renderTab(state.tab);
}

function readHash() {
  const tab = location.hash.slice(1);
  state.tab = TABS.includes(tab) ? tab : 'today';
}


function start() {
  document.title = words.page.title;
  followBoardTheme(window);

  const main = el('main');
  sections.today = el('section', 'today');
  sections.progress = el('section', 'prog');
  sections.games = el('section', 'games');
  main.append(sections.today, sections.progress, sections.games);

  document.body.append(topbar(), strip, main);

  readHash();

  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') loadStrip();
  });

  window.addEventListener('hashchange', () => {
    readHash();
    render();
  });

  let resizeTimer = 0;
  window.addEventListener('resize', () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      if (state.tab === 'progress') renderTab('progress');
    }, 150);
  });

  render();
  load();

  createEngineHost({ kind: 'coach' });
}

start();
