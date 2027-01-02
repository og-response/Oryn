import { FOLDER_BACK, LETTERS, MARK, icon } from './icons.js';
import { ending, kindOf, middle, plural, sizeText, titleOf } from './files.js';
import { keysOf } from './keys.js';
import { TAGS, VIEWS, commandsFor, panel } from './panels.js';
import { paint } from './themes.js';

const PLACES = [
  ['home', 'Домашняя папка', []],
  ['desktop', 'Рабочий стол', ['Рабочий стол']],
  ['documents', 'Документы', ['Документы']],
  ['downloads', 'Загрузки', ['Загрузки']],
  ['pictures', 'Изображения', ['Изображения']],
];
const PLACE_TONES = ['#3b82ff', '#7a5cff', '#f59a23', '#19b3c5', '#f0509a'];
const DRAG_AFTER = 6;
const LONG_PRESS = 280;
const COPY_TIME = 850;

const same = (a, b) => a.join('/') === b.join('/');
const clean = (text) => text.replace(/[&<>"]/g, (sign) => `&#${sign.charCodeAt(0)};`);
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export const wordmark = () => `
  <svg class="wordmark" viewBox="0 0 54 22" role="img" aria-label="Oryn">
    <svg x="0" y="1.2" width="18" height="18" viewBox="203 186 617 617"><path d="${MARK}" fill="url(#mark)"/></svg>
    <svg x="19.5" y="0.6" width="34" height="21.25" viewBox="0 0 32 20"><path d="${LETTERS}" fill="none" stroke="currentColor" stroke-width="2.5"/></svg>
  </svg>`;

const sheet = (name) => {
  const { tones, glyph } = kindOf(name);
  return `<span class="sheet" style="--a:${tones[0]};--b:${tones[1]}">${icon(glyph)}<b>${clean(ending(name).toUpperCase())}</b></span>`;
};
const folder = `<span class="folder"><svg viewBox="0 0 24 20" aria-hidden="true"><path d="${FOLDER_BACK}"/></svg><i></i></span>`;

export const symbol = (item) => {
  if (item.kids) return folder;
  if (item.image) return `<img src="img/${item.image}.webp" alt="" draggable="false" loading="lazy">`;
  return sheet(item.name);
};

class Pane {
  constructor(path, view) {
    Object.assign(this, { path, view, before: [], after: [], chosen: new Set(), anchor: null, query: '' });
  }

  go(path) {
    if (same(path, this.path)) return;
    this.before.push(this.path);
    this.after = [];
    this.land(path);
  }

  step(from, to) {
    if (!this[from].length) return;
    this[to].push(this.path);
    this.land(this[from].pop());
  }

  land(path) {
    Object.assign(this, { path, query: '', anchor: null });
    this.chosen.clear();
  }

  items(disk) {
    const query = this.query.trim().toLowerCase();
    return disk.list(this.path).filter((item) => item.name.toLowerCase().includes(query));
  }
}

export class OrynWindow extends EventTarget {
  constructor(element, disk, { paths, view = 'grid', theme = 'rolynDark', details = true }) {
    super();
    Object.assign(this, { element, disk, details, theme, editing: null, note: '', peeked: null, sheet: null });
    this.recent = [['Изображения', 'Поездка на север', 'Вечерний залив.png'], ['Документы', 'Смета 2026.xlsx'], ['Изображения', 'Лучшее'], ['Загрузки']];
    this.sides = paths.map((path) => ({ tabs: [new Pane(path, view)], now: 0 }));
    this.active = 0;
    this.dual = paths.length > 1;
    element.classList.add('oryn');
    element.tabIndex = 0;
    disk.listeners.add(() => this.draw());
    element.addEventListener('click', (event) => this.click(event));
    element.addEventListener('keydown', (event) => this.key(event));
    element.addEventListener('input', (event) => this.input(event));
    element.addEventListener('pointerdown', (event) => this.press(event));
    element.addEventListener('contextmenu', (event) => this.held && event.preventDefault());
    element.addEventListener('focusout', (event) => event.target.matches('.edit') && this.endEdit(event.target.value));
    this.dress(theme);
    this.draw();
  }

  get panes() {
    return this.sides.map(({ tabs, now }) => tabs[now]);
  }

  get pane() {
    return this.panes[this.active];
  }

  dress(theme) {
    this.theme = theme;
    paint(this.element, theme);
  }

  chosenItems() {
    return this.pane.items(this.disk).filter((item) => this.pane.chosen.has(item.name));
  }

  draw() {
    for (const pane of this.sides.flatMap(({ tabs }) => tabs)) while (pane.path.length && !this.disk.at(pane.path)?.kids) pane.path = pane.path.slice(0, -1);
    const shown = this.dual ? this.panes : [this.pane];
    const scrolls = [...this.element.querySelectorAll('.files')].map((files) => files.scrollTop);
    this.element.innerHTML = `
      ${this.sidebar()}
      <div class="body">
        ${this.header()}
        <div class="cards">
          ${shown.map((pane) => this.files(pane)).join('')}
          ${this.details && !this.dual ? this.aside() : ''}
        </div>
        ${this.status()}
      </div>
      ${this.peeked ? this.peek() : ''}${this.sheet ? panel(this, clean) : ''}`;
    this.element.querySelectorAll('.columns').forEach((files) => { files.scrollLeft = files.scrollWidth; });
    const [lines, at] = ['.lines', '.line.at'].map((name) => this.element.querySelector(name));
    if (at) lines.scrollTop = at.offsetTop - lines.offsetTop - lines.clientHeight / 2;
    if (this.sheet?.kind === 'palette') this.askAgain();
    this.element.querySelectorAll('.files').forEach((files, index) => { files.scrollTop = scrolls[index] ?? 0; });
    const edit = this.element.querySelector('.edit');
    if (edit) {
      edit.focus({ preventScroll: true });
      const dot = edit.value.lastIndexOf('.');
      edit.setSelectionRange(0, dot > 0 ? dot : edit.value.length);
    }
  }

  askAgain() {
    const ask = this.element.querySelector('.ask-in');
    ask.focus({ preventScroll: true });
    ask.setSelectionRange(ask.value.length, ask.value.length);
  }

  sidebar() {
    const tags = Object.entries(TAGS).filter(([key]) => this.disk.tagged(key).length);
    const places = PLACES.map(([glyph, label, path], index) => `
      <button class="place" data-place="${index}" data-drop='${JSON.stringify(path)}' ${same(path, this.pane.path) ? 'aria-current="true"' : ''}>
        <span class="tile" style="--tone:${PLACE_TONES[index]}">${icon(glyph)}</span>${label}
      </button>`);
    return `<nav class="side" aria-label="Места в окне Oryn">
      <div class="brand">${wordmark()}</div>
      ${places[0]}${this.sideAct('recent', 'clock', 'Недавнее', '#3fa556')}<p>Избранное</p>${places.slice(1).join('')}
      <p>Диски</p><button class="place disk" data-place="0"><span class="tile" style="--tone:#6c7080">${icon('archive')}</span><span>Основной диск<i></i><small>Свободно 364 ГБ</small></span></button>
      ${tags.length ? `<p>Теги</p>${tags.map(([key, [title, tone]]) => `<button class="place" data-act="tagged:${key}"><i class="dot" style="background:${tone}"></i>${title}</button>`).join('')}` : ''}
      ${this.sideAct('bin', 'trash', 'Корзина', '#6c7080', this.disk.bin.length || '')}
      <div class="foot"><button class="place" data-act="palette">${icon('command')}Все команды<kbd>${keysOf('Ctrl+P')}</kbd></button><button class="place" data-act="settings">${icon('settings')}Настройки<kbd>${keysOf('Ctrl+,')}</kbd></button></div>
    </nav>`;
  }

  sideAct(act, glyph, title, tone, count = '') {
    return `<button class="place ${act}" data-act="${act}"><span class="tile" style="--tone:${tone}">${icon(glyph)}</span>${title}${count && `<kbd>${count}</kbd>`}</button>`;
  }

  tabs() {
    const { tabs, now } = this.sides[this.active];
    return tabs.map((pane, index) => `<span class="tab ${index === now ? '' : 'far'}"><button data-act="turn:${index}">${clean(pane.path.at(-1) ?? 'Домашняя папка')}</button>${
      tabs.length > 1 ? `<button data-act="shut:${index}" aria-label="Закрыть вкладку">${icon('close')}</button>` : ''}</span>`).join('');
  }

  header() {
    const { path, query, view, before, after } = this.pane;
    const last = path.length;
    const crumbs = ['anna', ...path].map((name, index) => `
      <button class="crumb" data-depth="${index}" data-drop='${JSON.stringify(path.slice(0, index)).replace(/'/g, '&#39;')}' ${index === last ? 'aria-current="page"' : ''}>${clean(name)}</button>`);
    return `<div class="head">
      <div class="row tabs">
        <button class="quiet" data-act="back" aria-label="Назад" ${before.length ? '' : 'disabled'}>${icon('back')}</button>
        <button class="quiet" data-act="forward" aria-label="Вперёд" ${after.length ? '' : 'disabled'}>${icon('forward')}</button>
        ${this.tabs()}<button class="quiet" data-act="tab" aria-label="Новая вкладка">${icon('plus')}</button>
        <button class="quiet menu" data-act="palette" aria-label="Все команды">${icon('command')}</button>
      </div>
      <div class="row">
        <div class="path"><div class="crumbs">${crumbs.join('<i>›</i>')}</div>
          <label>${icon('search')}<input class="find" type="search" placeholder="Поиск" aria-label="Поиск в открытой папке" value="${clean(query)}"></label></div>
        <button class="tool" data-act="folder" title="Новая папка">${icon('plus')}<span>Создать</span></button>
        <button class="tool" data-act="view">${icon(view)}<span>${VIEWS[view]}</span></button>
        <button class="tool" data-act="dual" aria-pressed="${this.dual}">${icon('panes')}<span>Две панели</span></button>
      </div>
    </div>`;
  }

  files(pane) {
    const items = pane.items(this.disk);
    const index = this.panes.indexOf(pane);
    const rows = items.map((item) => this.item(pane, item)).join('');
    const empty = pane.query ? 'Ничего не нашлось' : 'Папка пуста. Перетащите файлы сюда';
    const head = pane.view === 'list' && items.length ? '<div class="titles"><span>Имя ↑</span><span>Изменено</span><span>Размер</span></div>' : '';
    const before = pane.view === 'columns' ? pane.path.map((name, depth) => this.column(pane.path, depth)).join('') : '';
    return `<section class="files ${pane.view} ${this.dual && index === this.active ? 'active' : ''}" data-pane="${index}"
      data-drop='${JSON.stringify(pane.path).replace(/'/g, '&#39;')}' aria-label="Файлы: ${clean(pane.path.at(-1) ?? 'Домашняя папка')}">
      ${head}${before}<div class="items">${rows || `<p class="empty">${empty}</p>`}</div></section>`;
  }

  column(path, depth) {
    const here = path.slice(0, depth);
    return `<div class="column">${this.disk.list(here).map((item) => `<button class="step" ${item.kids ? `data-go="${clean(JSON.stringify([...here, item.name]))}"` : ''} ${item.name === path[depth] ? 'aria-current="true"' : ''}>
      <span class="symbol">${symbol(item)}</span><span class="name">${clean(item.name)}</span>${item.kids ? '<i>›</i>' : ''}</button>`).join('')}</div>`;
  }

  item(pane, item) {
    const chosen = pane.chosen.has(item.name);
    const edits = this.editing === item.name && pane === this.pane;
    const label = edits
      ? `<input class="edit" value="${clean(item.name)}" aria-label="Новое имя">`
      : `<span class="name">${clean(pane.view === 'grid' ? middle(item.name, this.dual || innerWidth < 760 ? 13 : 15) : item.name)}</span>`;
    const drop = item.kids ? `data-drop='${JSON.stringify([...pane.path, item.name]).replace(/'/g, '&#39;')}'` : '';
    const facts = pane.view === 'list' ? `<span>${item.date}</span><span>${item.kids ? '–' : sizeText(item.size)}</span>` : '';
    return `<div class="item ${chosen ? 'chosen' : ''}" data-name="${clean(item.name)}" ${drop} title="${clean(item.name)}">
      <span class="symbol">${symbol(item)}</span>${label}${item.tag ? `<i class="dot" style="background:${TAGS[item.tag][1]}"></i>` : ''}${facts}</div>`;
  }

  aside() {
    const items = this.chosenItems();
    if (!items.length) return '<aside class="about"><p>Выберите файл, чтобы увидеть его содержимое, размер и даты.</p></aside>';
    if (items.length > 1) return `<aside class="about"><h4>Выбрано: ${items.length}</h4><p>${sizeText(items.reduce((sum, item) => sum + (item.size ?? 0), 0))}</p></aside>`;
    const [item] = items;
    return `<aside class="about"><div class="shown ${item.image ? 'photo' : ''}">${symbol(item)}</div>
      <h4>${clean(item.name)}</h4><p>${titleOf(item)}</p>
      <dl><dt>Размер</dt><dd>${item.kids ? `${item.kids.length} внутри` : sizeText(item.size)}</dd><dt>Изменено</dt><dd>${item.date}</dd></dl></aside>`;
  }

  status() {
    const items = this.pane.items(this.disk);
    const chosen = this.chosenItems();
    const bytes = chosen.reduce((sum, item) => sum + (item.size ?? 0), 0);
    const count = chosen.length
      ? `Выбрано ${chosen.length} из ${items.length}${bytes ? `, ${sizeText(bytes)}` : ''}`
      : `${items.length} ${plural(items.length, 'объект', 'объекта', 'объектов')}`;
    const undo = this.disk.past.length ? `<button data-act="undo">Отменить <kbd>${keysOf('Ctrl+Z')}</kbd></button>` : '';
    const acts = chosen.length
      ? `${this.dual ? '<button data-act="copy">Копировать <kbd>F5</kbd></button>' : '<button data-act="peek">Просмотр <kbd>F3</kbd></button>'}
         ${chosen.length === 1 ? '<button data-act="rename">Переименовать <kbd>F2</kbd></button>' : ''}<button data-act="trash">Корзина <kbd>F8</kbd></button>`
      : '';
    return `<div class="status"><span class="said" role="status">${clean(this.note) || count}</span><i class="bar"></i><span class="acts">${undo}${acts}<button class="term" data-act="look:terminal">${icon('terminal')}Терминал</button></span></div>`;
  }

  peek() {
    const item = this.peeked;
    const inside = item.image
      ? `<img src="img/${item.image}.webp" alt="">`
      : item.text ? `<pre>${clean(item.text)}</pre>` : `<div class="lone">${symbol(item)}<p>Этот пример внутри пуст. Настоящий Oryn покажет здесь PDF, документ, таблицу, звук или видео.</p></div>`;
    return `<div class="peek" data-act="unpeek"><div class="leaf" role="dialog" aria-label="Быстрый просмотр: ${clean(item.name)}">
      <header><b>${clean(item.name)}</b><span>${titleOf(item)}, ${sizeText(item.size)}</span><button data-act="unpeek" aria-label="Закрыть">${icon('close')}</button></header>
      <div class="inside">${inside}</div></div></div>`;
  }

  say(text) {
    this.note = text;
    this.draw();
    clearTimeout(this.hush);
    this.hush = setTimeout(() => { this.note = ''; this.draw(); }, 3200);
  }

  act(full) {
    const [name, ...rest] = full.split(':');
    const more = rest.join(':');
    const { pane } = this;
    const side = this.sides[this.active];
    const from = this.sheet;
    if (!['wear', 'details', 'restore', 'tag'].includes(name) && !(from?.kind === 'settings' && (name === 'dual' || VIEWS[name]))) this.sheet = null;
    const chosen = this.chosenItems();
    const acts = {
      back: () => pane.step('before', 'after'),
      forward: () => pane.step('after', 'before'),
      view: () => { pane.view = { grid: 'list', list: 'columns', columns: 'grid' }[pane.view]; },
      grid: () => { pane.view = 'grid'; },
      list: () => { pane.view = 'list'; },
      columns: () => { pane.view = 'columns'; },
      all: () => { pane.chosen = new Set(pane.items(this.disk).map((item) => item.name)); },
      tab: () => { side.now = side.tabs.push(new Pane([...pane.path], pane.view)) - 1; },
      turn: () => { side.now = Number(more); },
      shut: () => {
        side.tabs.splice(more, 1);
        side.now = Math.max(0, side.now - (side.now >= Number(more) ? 1 : 0));
      },
      close: () => {},
      palette: () => { this.sheet = { kind: 'palette', query: '', at: 0 }; },
      settings: () => { this.sheet = { kind: 'settings' }; },
      bin: () => { this.sheet = { kind: 'bin' }; },
      recent: () => { this.sheet = { kind: 'recent' }; },
      tags: () => { if (chosen.length) this.sheet = { kind: 'tags' }; },
      tagged: () => { this.sheet = { kind: 'tagged', tag: more }; },
      look: () => { this.sheet = { kind: 'look', key: more }; },
      wear: () => this.dress(more),
      details: () => { this.details = !this.details; },
      restore: () => this.disk.restore(Number(more)),
      tag: () => {
        this.sheet = null;
        this.disk.tag(pane.path, new Set(pane.chosen), more);
      },
      recall: () => this.reveal(this.recent[more]),
      reveal: () => this.reveal(more.split('/')),
      dual: () => this.toggleDual(),
      folder: () => {
        this.editing = this.disk.makeFolder(pane.path);
        pane.chosen = new Set([this.editing]);
      },
      undo: () => this.disk.undo() && this.say('Последнее действие отменено'),
      copy: () => chosen.length && this.dual && this.transfer(chosen, this.panes[1 - this.active].path, false),
      rename: () => { if (chosen.length === 1) this.editing = chosen[0].name; },
      trash: () => {
        if (!chosen.length) return;
        this.disk.remove(pane.path, new Set(pane.chosen));
        pane.chosen.clear();
        this.say(`В Корзине: ${chosen.length}. «Отменить» вернёт обратно`);
      },
      peek: () => { if (chosen.length && !chosen[0].kids) [this.peeked] = chosen; },
      unpeek: () => { this.peeked = null; },
      up: () => pane.path.length && pane.go(pane.path.slice(0, -1)),
      open: () => chosen.length && this.open(chosen[0]),
    };
    acts[name]();
    this.draw();
    if (name !== 'rename' && name !== 'folder' && name !== 'palette') this.element.focus({ preventScroll: true });
  }

  reveal(path) {
    if (this.disk.at(path).kids) this.pane.go(path);
    else {
      this.pane.go(path.slice(0, -1));
      this.pane.chosen = new Set([path.at(-1)]);
    }
  }

  remember(path) {
    if (path.length) this.recent = [path, ...this.recent.filter((old) => !same(old, path))].slice(0, 8);
  }

  toggleDual() {
    this.dual = !this.dual;
    if (this.sides.length < 2) this.sides.push({ tabs: [new Pane(['Изображения', 'Лучшее'], this.pane.view)], now: 0 });
    if (!this.dual && this.active) {
      this.sides.reverse();
      this.active = 0;
    }
  }

  open(item) {
    this.remember([...this.pane.path, item.name]);
    if (item.kids) this.pane.go([...this.pane.path, item.name]);
    else this.peeked = item;
    this.draw();
  }

  click(event) {
    if (this.dragged) { this.dragged = false; return; }
    const { target } = event;
    const paneElement = target.closest('[data-pane]');
    const button = target.closest('[data-act]');
    const item = target.closest('.item');
    if (target.closest('.edit')) return;
    if (button) {
      if (button.matches('.peek') && target !== button) return;
      this.act(button.dataset.act);
    } else if (this.sheet) return;
    else if (target.closest('.step')) {
      const { go } = target.closest('.step').dataset;
      if (go) this.pane.go(JSON.parse(go));
      this.draw();
    } else if (target.closest('.place')) {
      this.pane.go(PLACES[target.closest('.place').dataset.place][2]);
      this.draw();
    } else if (target.closest('.crumb')) {
      this.pane.go(this.pane.path.slice(0, target.closest('.crumb').dataset.depth));
      this.draw();
    } else if (paneElement) {
      this.active = Number(paneElement.dataset.pane);
      const again = item && (event.detail === 2 || (event.pointerType === 'touch' && this.pane.chosen.has(item.dataset.name)));
      this.choose(item?.dataset.name, event);
      if (again) this.act('open');
      this.element.focus({ preventScroll: true });
    }
  }

  choose(name, { ctrlKey, metaKey, shiftKey }) {
    const { pane } = this;
    if (!name) pane.chosen.clear();
    else if (ctrlKey || metaKey) pane.chosen.has(name) ? pane.chosen.delete(name) : pane.chosen.add(name);
    else if (shiftKey && pane.anchor) this.span(pane.anchor, name);
    else pane.chosen = new Set([name]);
    if (!shiftKey) pane.anchor = name ?? null;
    this.draw();
  }

  span(from, to) {
    const names = this.pane.items(this.disk).map((item) => item.name);
    const [start, end] = [names.indexOf(from), names.indexOf(to)].sort((a, b) => a - b);
    this.pane.chosen = new Set(names.slice(start, end + 1));
  }

  input({ target }) {
    if (target.matches('.ask-in')) {
      Object.assign(this.sheet, { query: target.value, at: 0 });
      this.draw();
    }
    if (!target.matches('.find')) return;
    this.pane.query = target.value;
    const { selectionStart } = target;
    this.draw();
    const find = this.element.querySelector('.find');
    find.focus({ preventScroll: true });
    find.setSelectionRange(selectionStart, selectionStart);
  }

  endEdit(value) {
    const from = this.editing;
    const to = value.trim().replaceAll('/', '');
    this.editing = null;
    if (!from) return;
    if (to && to !== from && this.disk.freeName(this.pane.path, to) === to) {
      this.pane.chosen = new Set([to]);
      this.disk.rename(this.pane.path, from, to);
    } else if (to !== from && to) this.say(`Имя «${to}» уже занято`);
    else this.draw();
  }

  key(event) {
    const { key, target } = event;
    if (this.sheet && key === 'Escape') {
      event.preventDefault();
      this.act('close');
      return;
    }
    if (target.matches('.ask-in')) { this.steer(event); return; }
    if (target.matches('.edit')) {
      if (key === 'Enter') { target.blur(); this.element.focus({ preventScroll: true }); }
      if (key === 'Escape') { this.editing = null; this.draw(); this.element.focus({ preventScroll: true }); }
      return;
    }
    if (target.matches('input')) return;
    if (target.matches('button') && (key === 'Enter' || key === ' ')) return;
    const held = event.ctrlKey || event.metaKey;
    const plain = {
      F2: 'rename', F3: 'peek', F5: 'copy', F7: 'folder', F8: 'trash', Delete: 'trash', Backspace: 'up', Enter: 'open',
    };
    const heldKeys = { KeyZ: 'undo', KeyP: 'palette', Comma: 'settings', Digit1: 'list', Digit2: 'grid', Digit3: 'columns', Backslash: 'dual' };
    if (key === 'F9') {
      event.preventDefault();
      this.act('look:terminal');
      return;
    }
    const name = held && heldKeys[event.code] ? heldKeys[event.code] : this.peeked && ['Escape', 'F3', 'Enter'].includes(key) ? 'unpeek' : !held && plain[key];
    if (name) {
      event.preventDefault();
      this.act(name);
    } else if (held && event.code === 'KeyA') {
      event.preventDefault();
      this.pane.chosen = new Set(this.pane.items(this.disk).map((item) => item.name));
      this.draw();
    } else if (key.startsWith('Arrow')) {
      event.preventDefault();
      this.move(key, event.shiftKey);
    } else if (key === 'Escape') this.choose(null, {});
  }

  steer(event) {
    const found = commandsFor(this, this.sheet.query);
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step && found.length) {
      event.preventDefault();
      this.sheet.at = (this.sheet.at + step + found.length) % found.length;
      this.draw();
    } else if (event.key === 'Enter' && found[this.sheet.at]) {
      event.preventDefault();
      this.act(found[this.sheet.at][0]);
    }
  }

  move(key, shiftKey) {
    const { pane } = this;
    const names = pane.items(this.disk).map((item) => item.name);
    const items = [...this.element.querySelectorAll(`[data-pane="${this.active}"] .item`)];
    const across = pane.view !== 'grid' ? 1 : Math.max(1, items.filter((item) => item.offsetTop === items[0].offsetTop).length);
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -across, ArrowDown: across }[key];
    const now = names.indexOf(shiftKey ? this.reach ?? pane.anchor : [...pane.chosen].at(-1));
    const next = now < 0 ? 0 : Math.min(names.length - 1, Math.max(0, now + step));
    this.reach = names[next];
    this.choose(names[next], { shiftKey });
    const files = this.element.querySelector(`[data-pane="${this.active}"]`);
    const item = files.querySelectorAll('.item')[next];
    if (!item) return;
    const [box, tile] = [files.getBoundingClientRect(), item.getBoundingClientRect()];
    if (tile.bottom > box.bottom) files.scrollTop += tile.bottom - box.bottom + 8;
    if (tile.top < box.top) files.scrollTop -= box.top - tile.top + 8;
    if (this.peeked) [this.peeked] = this.chosenItems().filter(({ kids }) => !kids);
  }

  press(event) {
    const element = event.target.closest('.item');
    if (!element || event.button || event.target.closest('.edit')) return;
    const { clientX, clientY, pointerType } = event;
    const pane = Number(element.closest('[data-pane]').dataset.pane);
    const { name } = element.dataset;
    const start = () => {
      this.active = pane;
      if (!this.pane.chosen.has(name)) this.pane.chosen = new Set([name]);
      this.held = new Drag(this, this.chosenItems());
      this.draw();
    };
    const timer = pointerType === 'touch' ? setTimeout(() => { start(); this.held.move(clientX, clientY, false); }, LONG_PRESS) : 0;
    const stopScroll = (touch) => this.held && touch.preventDefault();
    const move = (moved) => {
      const far = Math.hypot(moved.clientX - clientX, moved.clientY - clientY) > DRAG_AFTER;
      if (!this.held && far) pointerType === 'touch' ? clearTimeout(timer) : start();
      this.held?.move(moved.clientX, moved.clientY, moved.shiftKey);
    };
    const end = (ended) => {
      clearTimeout(timer);
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', end);
      removeEventListener('pointercancel', end);
      removeEventListener('touchmove', stopScroll);
      removeEventListener('keydown', escape);
      if (!this.held) return;
      const { target, items } = this.held;
      this.held.end();
      this.held = null;
      this.dragged = ended.type === 'pointerup';
      setTimeout(() => { this.dragged = false; });
      if (target && ended.type === 'pointerup') this.transfer(items, target, ended.shiftKey);
    };
    const escape = (pressed) => pressed.key === 'Escape' && end(pressed);
    addEventListener('pointermove', move);
    addEventListener('pointerup', end);
    addEventListener('pointercancel', end);
    addEventListener('touchmove', stopScroll, { passive: false });
    addEventListener('keydown', escape);
  }

  transfer(items, path, moves) {
    const from = [...this.pane.path];
    const into = this.disk.at(path)?.name;
    if (same(from, path) || items.some((item) => item.kids && same([...from, item.name], path.slice(0, from.length + 1)))) return;
    const finish = () => {
      const made = this.disk.copy(items, path);
      if (moves) {
        this.disk.remove(from, new Set(items.map(({ name }) => name)), false);
        this.disk.past.pop();
      }
      const other = this.panes.find((pane) => this.dual && same(pane.path, path));
      if (other) other.chosen = new Set(made);
      const title = path.length ? into : 'Домашняя папка';
      this.say(`${moves ? 'Перемещено' : 'Скопировано'} в «${title}»: ${items.length}`);
    };
    this.dispatchEvent(new CustomEvent('transfer', { detail: { count: items.length } }));
    if (calm()) { finish(); return; }
    this.note = `${moves ? 'Перемещаю' : 'Копирую'} в «${path.length ? into : 'Домашняя папка'}»…`;
    this.draw();
    this.element.querySelector('.bar').animate([{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], { duration: COPY_TIME, easing: 'cubic-bezier(.3,.1,.3,1)', fill: 'forwards' });
    this.element.querySelector('.bar').classList.add('on');
    setTimeout(finish, COPY_TIME);
  }
}

class Drag {
  constructor(owner, items) {
    Object.assign(this, { owner, items, target: null });
    this.ghost = document.createElement('div');
    this.ghost.className = 'ghost oryn-look';
    paint(this.ghost, owner.theme);
    this.ghost.innerHTML = `${items.slice(0, 3).map((item) => `<span class="symbol">${symbol(item)}</span>`).join('')}<em></em>`;
    document.body.append(this.ghost);
  }

  move(x, y, moves) {
    this.ghost.style.transform = `translate(${x}px, ${y}px)`;
    const over = document.elementFromPoint(x, y)?.closest('[data-drop]');
    const inside = over && this.owner.element.contains(over) ? over : null;
    const path = inside ? JSON.parse(inside.dataset.drop) : null;
    const own = path && same(path, this.owner.pane.path);
    const itself = path && this.items.some((item) => item.kids && same([...this.owner.pane.path, item.name], path));
    this.target = own || itself ? null : path;
    this.owner.element.querySelectorAll('.over').forEach((element) => element.classList.remove('over'));
    if (this.target) inside.classList.add('over');
    const count = this.items.length > 1 ? ` (${this.items.length})` : '';
    this.ghost.querySelector('em').textContent = this.target
      ? `${moves ? 'Переместить' : 'Копировать'} в «${path.at(-1) ?? 'Домашняя папка'}»${count}`
      : middle(this.items[0].name, 24) + count;
  }

  end() {
    this.ghost.remove();
    this.owner.element.querySelectorAll('.over').forEach((element) => element.classList.remove('over'));
  }
}
