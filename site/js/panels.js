import { icon } from './icons.js';
import { titleOf } from './files.js';
import { GROUPS, SHOTS } from './features.js';
import { keysOf } from './keys.js';
import { THEMES } from './themes.js';

export const TAGS = { red: ['Red', '#f0533f'], orange: ['Orange', '#f2a03d'], yellow: ['Yellow', '#e8c62e'], green: ['Green', '#4fb45d'], blue: ['Blue', '#3b82ff'], purple: ['Purple', '#a259f0'] };
export const VIEWS = { grid: 'Grid', list: 'List', columns: 'Columns' };

const COMMANDS = [
  ['peek', 'Quick View', 'F3', 'eye', 1], ['rename', 'Rename', 'F2', 'pencil', 1], ['tags', 'Tags', '', 'sort', 1], ['trash', 'Move to Trash', 'F8', 'trash', 1],
  ['folder', 'New folder', 'F7', 'plus'], ['all', 'Select all', 'Ctrl+A', 'grid'], ['undo', 'Undo', 'Ctrl+Z', 'undo'],
  ['grid', 'Show as a grid', 'Ctrl+2', 'grid'], ['list', 'Show as a list', 'Ctrl+1', 'list'], ['columns', 'Show as columns', 'Ctrl+3', 'columns'],
  ['dual', 'Two panes or one', 'Ctrl+\\', 'panes'], ['tab', 'New tab', '', 'plus'], ['recent', 'Recent', '', 'clock'], ['bin', 'Show the Trash', '', 'trash'], ['settings', 'Settings', 'Ctrl+,', 'settings'],
];
const KNOWN = ['details', 'list', 'columns', 'panes', 'commands', 'settings', 'rename', 'tags'];
const LOOKS = GROUPS.flatMap(([, shots]) => shots).filter(([key]) => !KNOWN.includes(key)).map(([key, title, keys]) => [`look:${key}`, title, keys, 'pictures']);

export const commandsFor = (owner, query) => {
  const words = query.trim().toLowerCase();
  const some = owner.chosenItems().length > 0;
  return [...COMMANDS.filter(([, , , , needs]) => !needs || some), ...LOOKS].filter(([, title]) => title.toLowerCase().includes(words));
};

const top = (title) => `<header><b>${title}</b><button data-act="close" aria-label="Close">${icon('close')}</button></header>`;
const row = (act, glyph, title, text, side = '') => `<button class="line" data-act="${act}">${icon(glyph)}<span>${title}${text ? `<small>${text}</small>` : ''}</span>${side}</button>`;

const SHEETS = {
  palette: (owner, { query, at }, clean) => {
    const found = commandsFor(owner, query);
    return `<div class="asked"><input class="ask-in" placeholder="Type a command" aria-label="Command" value="${clean(query)}"></div>
      <div class="lines">${found.map(([act, title, keys, glyph], index) => `<button class="line ${index === at ? 'at' : ''}" data-act="${act}">${icon(glyph)}<span>${title}</span>${keys ? `<kbd>${keysOf(keys)}</kbd>` : act.startsWith('look:') ? '<small>picture</small>' : ''}</button>`).join('') || '<p>Nothing found</p>'}</div>`;
  },
  settings: (owner) => `${top('Settings')}<div class="sets">
      <h5>Theme</h5><div>${Object.entries(THEMES).map(([key, theme]) => `<button data-act="wear:${key}" aria-pressed="${owner.theme === key}"><i style="background:linear-gradient(135deg, ${theme.window} 50%, ${theme.front} 50%)"></i>${theme.name}</button>`).join('')}</div>
      <h5>View</h5><div>${Object.entries(VIEWS).map(([key, title]) => `<button data-act="${key}" aria-pressed="${owner.pane.view === key}">${title}</button>`).join('')}</div>
      <h5>Window</h5><div><button data-act="dual" aria-pressed="${owner.dual}">Two panes</button><button data-act="details" aria-pressed="${owner.details}">Details</button></div>
      <button class="line" data-act="look:settings">${icon('pictures')}<span>See it in the real Oryn</span></button></div>`,
  bin: (owner, sheet, clean) => `${top('Trash')}<div class="lines">${owner.disk.bin.map(({ item, path }, index) =>
    row(`restore:${index}`, item.kids ? 'documents' : 'pictures', clean(item.name), clean(path.join(' › ') || 'Home'), '<em>Restore</em>')).join('') || '<p>The Trash is empty. Select a file and press F8.</p>'}</div>`,
  recent: (owner, sheet, clean) => `${top('Recent')}<div class="lines">${owner.recent.map((path, index) =>
    [owner.disk.at(path), path, index]).filter(([item]) => item).map(([item, path, index]) => row(`recall:${index}`, item.kids ? 'documents' : 'lines', clean(item.name), clean(path.slice(0, -1).join(' › ')))).join('')}</div>`,
  tagged: (owner, { tag }, clean) => `${top(`Tag “${TAGS[tag][0]}”`)}<div class="lines">${owner.disk.tagged(tag).map((path) =>
    row(`reveal:${path.join('/')}`, 'pictures', clean(path.at(-1)), clean(path.slice(0, -1).join(' › ')))).join('') || '<p>No files have this tag</p>'}</div>`,
  tags: (owner) => `${top('Tags')}<div class="lines">${Object.entries(TAGS).map(([key, [title, tone]]) =>
    `<button class="line" data-act="tag:${key}"><i class="dot" style="background:${tone}"></i><span>${title}</span>${owner.chosenItems().every(({ tag }) => tag === key) ? '<em>✓</em>' : ''}</button>`).join('')}</div>`,
  look: (owner, { key }) => `${top(SHOTS[key][1])}<img src="img/tool-${key}.webp" width="1920" height="1105" alt="The real Oryn window: ${SHOTS[key][1]}"><p>${SHOTS[key][3]}</p>`,
};

export const panel = (owner, clean) => {
  const { sheet } = owner;
  return `<div class="peek ${sheet.kind}" data-act="close"><div class="leaf" role="dialog" aria-label="${sheet.kind === 'palette' ? 'All commands' : 'Oryn'}">${SHEETS[sheet.kind](owner, sheet, clean)}</div></div>`;
};
