const HEADERS = { 'X-Rukh': '1' };

async function answer(res) {
  let body = null;

  try {
    body = await res.json();
  } catch (_) {}

  if (res.ok && body && !body.error) return { ok: true, body };

  return { ok: false, error: (body && body.error) || { code: 'http_' + res.status, message: '' } };
}

async function call(fetch, url, init) {
  try {
    return await answer(await fetch(url, init));
  } catch (_) {
    return { ok: false, error: { code: 'network', message: '' } };
  }
}

export function createApi(fetch = globalThis.fetch.bind(globalThis)) {
  return {
    games: () => call(fetch, '/api/coach/games', { headers: HEADERS }),

    importText: text => call(fetch, '/api/coach/import/text', {
      method: 'POST',
      headers: { ...HEADERS, 'Content-Type': 'text/plain' },
      body: text,
    }),

    importFile: file => call(fetch, '/api/coach/import/text', {
      method: 'POST',
      headers: { ...HEADERS, 'Content-Type': 'application/octet-stream' },
      body: file,
    }),

    undo: batch => call(fetch, '/api/coach/import/undo', {
      method: 'POST',
      headers: { ...HEADERS, 'Content-Type': 'application/json' },
      body: JSON.stringify({ batch }),
    }),

    names: change => call(fetch, '/api/coach/names', {
      method: 'POST',
      headers: { ...HEADERS, 'Content-Type': 'application/json' },
      body: JSON.stringify(change),
    }),

    analysis: () => call(fetch, '/api/coach/analysis', { headers: HEADERS }),

    pause: () => call(fetch, '/api/coach/analysis/pause', { method: 'POST', headers: HEADERS }),

    resume: () => call(fetch, '/api/coach/analysis/continue', { method: 'POST', headers: HEADERS }),

    check: () => call(fetch, '/api/coach/check', { headers: HEADERS }),

    verdict: (id, verdict) => call(fetch, '/api/coach/check', {
      method: 'POST',
      headers: { ...HEADERS, 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, verdict }),
    }),
  };
}
