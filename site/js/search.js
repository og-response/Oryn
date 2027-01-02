import { kindOf, sizeText } from './files.js';
import { icon } from './icons.js';
import { paint } from './themes.js';

const SIZE = 60000;
const SHOWN = 60;
const TOPICS = ['отчёт', 'договор', 'смета', 'счёт', 'презентация', 'письмо', 'заметки', 'план', 'протокол', 'каталог', 'макет', 'чертёж'];
const WHO = ['Северный порт', 'Маяк', 'Лебедева', 'Типография', 'Мастерская', 'Ласточка', 'Кедр', 'Орбита', 'Гончарная', 'Причал'];
const CODE = ['lamp', 'fog', 'harbour', 'tide', 'signal', 'engine', 'route', 'cache', 'worker', 'parser'];
const PLACES = ['Документы', 'Загрузки', 'Изображения', 'Проекты', 'Архив', 'Музыка'];

const random = (seed) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

export class Library {
  constructor() {
    const next = random(118);
    const pick = (list) => list[Math.floor(next() * list.length)];
    const two = (most) => String(1 + Math.floor(next() * most)).padStart(2, '0');
    const makers = [
      () => [`${pick(TOPICS)} ${pick(WHO)} ${2019 + Math.floor(next() * 8)}.${pick(['docx', 'pdf', 'xlsx', 'pdf'])}`, 9e5],
      () => [`IMG_${2019 + Math.floor(next() * 8)}${two(12)}${two(28)}_${two(99)}${two(99)}.jpg`, 9e6],
      () => [`${pick(CODE)}_${pick(CODE)}.${pick(['rs', 'js', 'toml', 'json'])}`, 6e4],
      () => [`${pick(WHO)} ${two(40)}.${pick(['mp3', 'mp4', 'flac'])}`, 2e8],
      () => [`архив ${pick(WHO)} ${2019 + Math.floor(next() * 8)}-${two(12)}.${pick(['zip', '7z'])}`, 6e8],
    ];
    this.files = Array.from({ length: SIZE }, () => {
      const [name, most] = pick(makers)();
      return { name, low: name.toLowerCase(), size: Math.ceil(next() ** 2 * most) + 900, place: `${pick(PLACES)} › ${2019 + Math.floor(next() * 8)}` };
    });
  }

  find(query) {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return [];
    const tests = words.map((word) => {
      if (!/[*?]/.test(word)) return (name) => name.includes(word);
      const pattern = new RegExp(`^${word.replace(/[.+^${}()|[\]\\]/g, '\\$&').replaceAll('*', '.*').replaceAll('?', '.')}$`);
      return (name) => pattern.test(name);
    });
    const found = [];
    this.files.forEach(({ low }, index) => { if (tests.some((test) => test(low))) found.push(index); });
    return found;
  }
}

const mark = (name, query) => {
  const line = document.createElement('span');
  line.className = 'name';
  const word = query.toLowerCase().split(/\s+/).find((part) => part && !/[*?]/.test(part) && name.toLowerCase().includes(part));
  const start = word ? name.toLowerCase().indexOf(word) : -1;
  if (start < 0) { line.textContent = name; return line; }
  const hit = document.createElement('mark');
  hit.textContent = name.slice(start, start + word.length);
  line.append(name.slice(0, start), hit, name.slice(start + word.length));
  return line;
};

export class SearchDemo {
  constructor(element, library, tell) {
    Object.assign(this, { library, tell });
    element.classList.add('oryn', 'finder');
    paint(element, 'rolynDark');
    element.innerHTML = `
      <div class="body">
        <label class="ask">${icon('search')}<input id="ask" type="search" autocomplete="off" spellcheck="false" aria-label="Искать среди придуманных файлов" placeholder="Часть имени или образец, например *.pdf"></label>
        <div class="cards"><section class="files list" aria-label="Найденные файлы"><div class="titles"><span>Имя</span><span>Где</span><span>Размер</span></div><div class="items"></div></section></div>
        <div class="status"><span class="said" role="status"></span></div>
      </div>`;
    this.field = element.querySelector('input');
    this.items = element.querySelector('.items');
    this.said = element.querySelector('.said');
    this.field.addEventListener('input', () => this.run());
  }

  ask(query) {
    this.field.value = query;
    this.run();
  }

  run() {
    const query = this.field.value;
    const start = performance.now();
    const found = this.library.find(query);
    const time = performance.now() - start;
    const count = (number) => number.toLocaleString('ru-RU');
    this.items.replaceChildren(...found.slice(0, SHOWN).map((index) => this.row(this.library.files[index], query)));
    this.said.textContent = query.trim()
      ? `Найдено ${count(found.length)} из ${count(SIZE)} за ${Math.max(1, Math.round(time))} мс, прямо в вашем браузере`
      : `${count(SIZE)} придуманных файлов. Начните вводить имя`;
    this.tell(query.trim() ? found : null);
  }

  row(file, query) {
    const row = document.createElement('div');
    row.className = 'item';
    const { tones, glyph } = kindOf(file.name);
    row.innerHTML = `<span class="symbol"><span class="sheet" style="--a:${tones[0]};--b:${tones[1]}">${icon(glyph)}</span></span>`;
    const [place, size] = [file.place, sizeText(file.size)].map((text) => Object.assign(document.createElement('span'), { textContent: text }));
    row.append(mark(file.name, query), place, size);
    return row;
  }
}
