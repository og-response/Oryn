import { Disk } from './files.js';
import { icon } from './icons.js';
import { RELEASE, installers, systemOf } from './release.js';
import { dressKeys } from './keys.js';
import { Library, SearchDemo } from './search.js';
import { Sheets, color } from './sheets.js';
import { THEMES } from './themes.js';
import { ToolShow } from './tools.js';
import { OrynWindow, wordmark } from './window.js';

const find = (selector) => document.querySelector(selector);
const all = (selector) => [...document.querySelectorAll(selector)];
const TRIP = ['Изображения', 'Поездка на север'];
const FIRST = 'rolynDark';
const BEST = ['Изображения', 'Лучшее'];

const startSheets = () => {
  try {
    return new Sheets(find('#back'), find('#front'), innerWidth < 700 ? 900 : 2200);
  } catch {
    document.body.classList.add('flat');
    return null;
  }
};

const boxOf = (element) => {
  const { left, top, width, height } = element.getBoundingClientRect();
  return { x: left, y: top + scrollY, w: width, h: height };
};

const fillDownloads = () => {
  const system = systemOf(navigator);
  const main = installers.find((file) => file.system === system && file.main);
  for (const link of all('[data-download]')) {
    link.href = main.url;
    link.querySelector('span').textContent = `Скачать для ${main.title}`;
  }
  for (const line of all('[data-facts]')) line.textContent = `Версия ${RELEASE.version}, ${main.size}. Бесплатно, с открытым кодом`;
  find('#files').innerHTML = ['macos', 'windows', 'linux'].map((key) => {
    const files = installers.filter((file) => file.system === key);
    return `<li><h3>${files[0].title}</h3><p>${files[0].needs}</p>${files.map((file) => `<a href="${file.url}">${file.label}<span>${file.size}</span></a>`).join('')}</li>`;
  }).join('');
};

const startThemes = (sheets) => {
  const section = find('#themes');
  const demo = new OrynWindow(find('#theme-window'), new Disk(), { paths: [TRIP], theme: FIRST });
  demo.pane.chosen = new Set(['Красные скалы.png']);
  const row = find('#swatches');
  const wear = (key) => {
    const theme = THEMES[key];
    demo.dress(key);
    demo.draw();
    section.style.setProperty('--ground', `color-mix(in oklab, ${theme.fill} ${theme.dark ? 42 : 30}%, ${theme.window})`);
    section.style.setProperty('--ink', theme.text);
    if (sheets) sheets.themes = [color(theme.front), color(theme.back)];
    row.querySelectorAll('button').forEach((button) => button.setAttribute('aria-pressed', button.dataset.theme === key));
  };
  row.innerHTML = Object.entries(THEMES).map(([key, theme]) => `
    <button data-theme="${key}"><i style="background:linear-gradient(135deg, ${theme.window} 50%, ${theme.front} 50%)"></i>${theme.name}</button>`).join('');
  row.addEventListener('click', ({ target }) => target.closest('button') && wear(target.closest('button').dataset.theme));
  wear(FIRST);
};

const startSearch = (sheets) => {
  const library = new Library();
  const demo = new SearchDemo(find('#search-window'), library, (found) => sheets?.light(found, library.files.length));
  find('#queries').addEventListener('click', ({ target }) => target.closest('button') && demo.ask(target.closest('button').dataset.query));
  demo.ask('маяк');
};

const run = (sheets) => {
  let last = performance.now();
  const frame = (now) => {
    sheets.frame(Math.min(0.05, (now - last) / 1000));
    last = now;
    requestAnimationFrame(frame);
  };
  const fit = () => sheets.fit({
    hero: boxOf(find('#hero-window')), panes: boxOf(find('#panes-window')), search: boxOf(find('#search-window')),
    themes: boxOf(find('#theme-window')), tools: boxOf(find('#show')), finish: boxOf(find('#ring')),
  });
  new ResizeObserver(fit).observe(document.body);
  addEventListener('resize', fit);
  addEventListener('pointermove', ({ clientX, clientY, pointerType }) => { if (pointerType === 'mouse') sheets.pointer = [clientX, clientY]; }, { passive: true });
  document.documentElement.addEventListener('pointerleave', () => { sheets.pointer = [-9999, -9999]; });
  document.fonts.ready.then(fit);
  fit();
  requestAnimationFrame(frame);
};

all('[data-wordmark]').forEach((place) => { place.innerHTML = wordmark(); });
all('[data-icon]').forEach((place) => { place.innerHTML = icon(place.dataset.icon); });
fillDownloads();
dressKeys(document);

const sheets = startSheets();
const hero = new OrynWindow(find('#hero-window'), new Disk(), { paths: [TRIP], theme: FIRST });
hero.pane.chosen = new Set(['Вечерний залив.png']);
hero.draw();
const panes = new OrynWindow(find('#panes-window'), new Disk(), { paths: [TRIP, BEST], theme: 'rolyn' });
panes.pane.chosen = new Set(['Вечерний залив.png', 'Красные скалы.png']);
panes.draw();
for (const demo of [hero, panes]) demo.addEventListener('transfer', () => sheets?.burst());
find('#panes-acts').addEventListener('click', ({ target }) => {
  const button = target.closest('button');
  if (button) panes.act(button.dataset.do);
});
startSearch(sheets);
startThemes(sheets);
new ToolShow(find('#tool-groups'), find('#tool-list'), find('#show'), find('#more'));
if (sheets) run(sheets);
