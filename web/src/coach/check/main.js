import '../coach.css';
import './check.css';
import { el } from '../dom.js';
import { words } from '../words.js';
import { createApi } from '../api.js';
import { followBoardTheme } from '../theme.js';
import { createCheck } from './page.js';


function start() {
  document.title = words.check.title;
  followBoardTheme(window);

  const root = el('main', 'check');
  document.body.append(root);

  createCheck({ api: createApi(), root }).load();
}

start();
