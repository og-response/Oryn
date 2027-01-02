import { icon } from './icons.js';
import { titleOf } from './files.js';
import { GROUPS, SHOTS } from './features.js';
import { keysOf } from './keys.js';
import { THEMES } from './themes.js';

export const TAGS = { red: ['Красный', '#f0533f'], orange: ['Оранжевый', '#f2a03d'], yellow: ['Жёлтый', '#e8c62e'], green: ['Зелёный', '#4fb45d'], blue: ['Синий', '#3b82ff'], purple: ['Фиолетовый', '#a259f0'] };
export const VIEWS = { grid: 'Сетка', list: 'Список', columns: 'Колонки' };

const COMMANDS = [
  ['peek', 'Быстрый просмотр', 'F3', 'eye', 1], ['rename', 'Переименовать', 'F2', 'pencil', 1], ['tags', 'Теги', '', 'sort', 1], ['trash', 'В Корзину', 'F8', 'trash', 1],
  ['folder', 'Новая папка', 'F7', 'plus'], ['all', 'Выбрать всё', 'Ctrl+A', 'grid'], ['undo', 'Отменить', 'Ctrl+Z', 'undo'],
  ['grid', 'Показать сеткой', 'Ctrl+2', 'grid'], ['list', 'Показать списком', 'Ctrl+1', 'list'], ['columns', 'Показать колонками', 'Ctrl+3', 'columns'],
  ['dual', 'Две панели или одна', 'Ctrl+\\', 'panes'], ['tab', 'Новая вкладка', '', 'plus'], ['recent', 'Недавнее', '', 'clock'], ['bin', 'Открыть Корзину', '', 'trash'], ['settings', 'Настройки', 'Ctrl+,', 'settings'],
];
const KNOWN = ['details', 'list', 'columns', 'panes', 'commands', 'settings', 'rename', 'tags'];
const LOOKS = GROUPS.flatMap(([, shots]) => shots).filter(([key]) => !KNOWN.includes(key)).map(([key, title, keys]) => [`look:${key}`, title, keys, 'pictures']);

export const commandsFor = (owner, query) => {
  const words = query.trim().toLowerCase();
  const some = owner.chosenItems().length > 0;
  return [...COMMANDS.filter(([, , , , needs]) => !needs || some), ...LOOKS].filter(([, title]) => title.toLowerCase().includes(words));
};

const top = (title) => `<header><b>${title}</b><button data-act="close" aria-label="Закрыть">${icon('close')}</button></header>`;
const row = (act, glyph, title, text, side = '') => `<button class="line" data-act="${act}">${icon(glyph)}<span>${title}${text ? `<small>${text}</small>` : ''}</span>${side}</button>`;

const SHEETS = {
  palette: (owner, { query, at }, clean) => {
    const found = commandsFor(owner, query);
    return `<div class="asked"><input class="ask-in" placeholder="Введите команду" aria-label="Команда" value="${clean(query)}"></div>
      <div class="lines">${found.map(([act, title, keys, glyph], index) => `<button class="line ${index === at ? 'at' : ''}" data-act="${act}">${icon(glyph)}<span>${title}</span>${keys ? `<kbd>${keysOf(keys)}</kbd>` : act.startsWith('look:') ? '<small>снимок</small>' : ''}</button>`).join('') || '<p>Ничего не найдено</p>'}</div>`;
  },
  settings: (owner) => `${top('Настройки')}<div class="sets">
      <h5>Тема</h5><div>${Object.entries(THEMES).map(([key, theme]) => `<button data-act="wear:${key}" aria-pressed="${owner.theme === key}"><i style="background:linear-gradient(135deg, ${theme.window} 50%, ${theme.front} 50%)"></i>${theme.name}</button>`).join('')}</div>
      <h5>Вид</h5><div>${Object.entries(VIEWS).map(([key, title]) => `<button data-act="${key}" aria-pressed="${owner.pane.view === key}">${title}</button>`).join('')}</div>
      <h5>Окно</h5><div><button data-act="dual" aria-pressed="${owner.dual}">Две панели</button><button data-act="details" aria-pressed="${owner.details}">Сведения</button></div>
      <button class="line" data-act="look:settings">${icon('pictures')}<span>Как это выглядит в настоящем Oryn</span></button></div>`,
  bin: (owner, sheet, clean) => `${top('Корзина')}<div class="lines">${owner.disk.bin.map(({ item, path }, index) =>
    row(`restore:${index}`, item.kids ? 'documents' : 'pictures', clean(item.name), clean(path.join(' › ') || 'Домашняя папка'), '<em>Вернуть</em>')).join('') || '<p>Корзина пуста. Выберите файл и нажмите F8.</p>'}</div>`,
  recent: (owner, sheet, clean) => `${top('Недавнее')}<div class="lines">${owner.recent.map((path, index) =>
    [owner.disk.at(path), path, index]).filter(([item]) => item).map(([item, path, index]) => row(`recall:${index}`, item.kids ? 'documents' : 'lines', clean(item.name), clean(path.slice(0, -1).join(' › ')))).join('')}</div>`,
  tagged: (owner, { tag }, clean) => `${top(`Тег «${TAGS[tag][0]}»`)}<div class="lines">${owner.disk.tagged(tag).map((path) =>
    row(`reveal:${path.join('/')}`, 'pictures', clean(path.at(-1)), clean(path.slice(0, -1).join(' › ')))).join('') || '<p>Файлов с этим тегом нет</p>'}</div>`,
  tags: (owner) => `${top('Теги')}<div class="lines">${Object.entries(TAGS).map(([key, [title, tone]]) =>
    `<button class="line" data-act="tag:${key}"><i class="dot" style="background:${tone}"></i><span>${title}</span>${owner.chosenItems().every(({ tag }) => tag === key) ? '<em>✓</em>' : ''}</button>`).join('')}</div>`,
  look: (owner, { key }) => `${top(SHOTS[key][1])}<img src="img/tool-${key}.webp" width="1456" height="838" alt="Настоящее окно Oryn: ${SHOTS[key][1]}"><p>${SHOTS[key][3]}</p>`,
};

export const panel = (owner, clean) => {
  const { sheet } = owner;
  return `<div class="peek ${sheet.kind}" data-act="close"><div class="leaf" role="dialog" aria-label="${sheet.kind === 'palette' ? 'Все команды' : 'Oryn'}">${SHEETS[sheet.kind](owner, sheet, clean)}</div></div>`;
};
