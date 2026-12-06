import { el } from '../dom.js';
import { words } from '../words.js';
import { momentView, nextUnchecked } from './model.js';
import { momentCard } from './view.js';


export function createCheck({ api, root }) {
  const state = { loaded: false, failed: false, moments: [], done: 0, total: 0, current: null, busy: false };


  function render() {
    root.replaceChildren();
    root.append(el('h1', null, words.check.title));

    if (!state.loaded || state.failed) return;

    root.append(el('p', 'progress', words.check.progress(state.done, state.total)));

    if (!state.current) {
      root.append(el('p', 'end', words.check.done));
      return;
    }

    root.append(momentCard(momentView(state.current), { busy: state.busy, onVerdict: answer }));
  }


  async function answer(verdict) {
    if (state.busy || !state.current) return;

    state.busy = true;
    render();

    const res = await api.verdict(state.current.id, verdict);
    state.busy = false;

    if (res.ok) {
      state.current.verdict = verdict;
      if (Number.isFinite(res.body.done)) state.done = res.body.done;
      if (Number.isFinite(res.body.total)) state.total = res.body.total;
      state.current = nextUnchecked(state.moments);
    }

    render();
  }


  async function load() {
    const res = await api.check();
    state.loaded = true;

    if (res.ok) {
      state.moments = Array.isArray(res.body.moments) ? res.body.moments : [];
      state.done = res.body.done ?? 0;
      state.total = res.body.total ?? state.moments.length;
      state.current = nextUnchecked(state.moments);
    } else {
      state.failed = true;
    }

    render();
  }


  render();

  return { load, answer, state };
}
