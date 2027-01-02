const KINDS = {
  paper: { tones: ['#f57161', '#c12731'], glyph: 'lines', ends: ['pdf'] },
  text: { tones: ['#59a2f6', '#1e5ac9'], glyph: 'lines', ends: ['md', 'txt', 'docx'] },
  table: { tones: ['#3abb72', '#0f6a38'], glyph: 'table', ends: ['xlsx', 'csv'] },
  slides: { tones: ['#ee8b5a', '#a93810'], glyph: 'slides', ends: ['pptx'] },
  picture: { tones: ['#b08cff', '#6d3be0'], glyph: 'pictures', ends: ['png', 'jpg', 'webp', 'raw'] },
  sound: { tones: ['#f377ab', '#af2776'], glyph: 'music', ends: ['mp3', 'flac'] },
  film: { tones: ['#f377ab', '#af2776'], glyph: 'play', ends: ['mp4'] },
  archive: { tones: ['#dda83e', '#804a00'], glyph: 'archive', ends: ['zip', '7z'] },
  code: { tones: ['#47bcc9', '#096272'], glyph: 'code', ends: ['rs', 'toml', 'js', 'json'] },
  other: { tones: ['#9aa1b5', '#565b6d'], glyph: 'lines', ends: [] },
};

const TITLES = {
  pdf: 'Документ PDF', md: 'Документ Markdown', txt: 'Текст', docx: 'Документ Word', xlsx: 'Книга Excel',
  csv: 'Таблица CSV', pptx: 'Презентация PowerPoint', png: 'Изображение PNG', mp3: 'Звук MP3', mp4: 'Видео MP4',
  zip: 'Архив ZIP', rs: 'Исходный код Rust', toml: 'Файл TOML',
};

export const ending = (name) => (name.includes('.') ? name.split('.').pop().toLowerCase() : '');
export const kindOf = (name) => Object.values(KINDS).find((kind) => kind.ends.includes(ending(name))) ?? KINDS.other;
export const titleOf = (item) => (item.kids ? 'Папка' : TITLES[ending(item.name)] ?? 'Файл');

export const sizeText = (bytes) => {
  if (bytes < 1e3) return `${bytes} Б`;
  const [value, unit] = bytes < 1e6 ? [bytes / 1e3, 'КБ'] : bytes < 1e9 ? [bytes / 1e6, 'МБ'] : [bytes / 1e9, 'ГБ'];
  const digits = value < 10 ? 1 : 0;
  return `${value.toLocaleString('ru-RU', { maximumFractionDigits: digits })} ${unit}`;
};

export const plural = (count, one, few, many) => {
  const tens = count % 100;
  const ones = count % 10;
  if (tens > 10 && tens < 20) return many;
  if (ones === 1) return one;
  return ones > 1 && ones < 5 ? few : many;
};

export const middle = (name, most) => {
  if (name.length <= most) return name;
  const half = Math.floor((most - 1) / 2);
  return `${name.slice(0, half)}…${name.slice(-half)}`;
};

const picture = (name, image, kilobytes, date) => ({ name: `${name}.png`, image, size: kilobytes * 1e3, date });
const file = (name, size, date, text) => ({ name, size, date, text });
const folder = (name, kids, date = '12 сен 2026, 09:10') => ({ name, kids, date });

const PACKING = `# Что взять

- палатка и два спальника
- дождевик
- горелка, два баллона
- карта, даже если есть телефон

## В последний день

1. Сдать машину до 18:00
2. Забрать плёнку из проявки`;

export const home = () => folder('anna', [
  folder('Рабочий стол', [file('Заметки.txt', 2100, '30 дек 2026, 11:02', 'Позвонить в мастерскую.\nЗабрать раму для «Вечернего залива».')]),
  folder('Документы', [
    file('Договор аренды.docx', 171e3, '13 сен 2026, 11:16'),
    file('Смета 2026.xlsx', 50e3, '24 сен 2026, 16:56'),
    file('Презентация.pptx', 320e3, '10 сен 2026, 14:42'),
    file('Список книг.csv', 9e3, '21 сен 2026, 19:35'),
    file('Счёт 118.pdf', 299e3, '19 сен 2026, 10:20'),
  ]),
  folder('Загрузки', [
    file('Поездка.zip', 8.7e6, '27 сен 2026, 20:14'),
    file('Запись 210.mp4', 220e6, '27 сен 2026, 20:31'),
    file('Прибой.mp3', 6.2e6, '28 сен 2026, 08:05'),
  ]),
  folder('Изображения', [
    folder('Лучшее', [picture('Северный мыс', 'cape', 667, '25 сен 2026, 17:21')]),
    folder('Поездка на север', [
      folder('День первый', [picture('Утро в горах', 'dawn', 699, '11 сен 2026, 07:12'), picture('Луга', 'meadow', 661, '11 сен 2026, 13:40')]),
      folder('День второй', [picture('Дюны', 'dunes', 658, '12 сен 2026, 12:03')]),
      file('Билеты.pdf', 153e3, '12 сен 2026, 16:19'),
      picture('Вечерний залив', 'bay', 647, '13 сен 2026, 19:31'),
      picture('Дюны', 'dunes', 658, '12 сен 2026, 12:03'),
      picture('Красные скалы', 'rocks', 684, '14 сен 2026, 18:54'),
      picture('Луга', 'meadow', 661, '11 сен 2026, 13:40'),
      picture('Ночной паром', 'ferry', 630, '20 сен 2026, 23:38'),
      picture('Северный мыс', 'cape', 667, '25 сен 2026, 17:21'),
      picture('Туман над лесом', 'fog', 670, '15 сен 2026, 06:48'),
      picture('Утро в горах', 'dawn', 699, '11 сен 2026, 07:12'),
      file('Что взять.md', 420, '9 сен 2026, 21:30', PACKING),
    ]),
  ]),
]);

export class Disk {
  constructor() {
    this.root = home();
    this.root.bin = [];
    this.past = [];
    this.listeners = new Set();
  }

  get bin() {
    return this.root.bin;
  }

  tagged(tag, folder = this.root, path = []) {
    return folder.kids.flatMap((kid) => [...(kid.tag === tag ? [[...path, kid.name]] : []), ...(kid.kids ? this.tagged(tag, kid, [...path, kid.name]) : [])]);
  }

  at(path) {
    return path.reduce((found, name) => found?.kids?.find((kid) => kid.name === name), this.root);
  }

  list(path) {
    const kids = this.at(path)?.kids ?? [];
    return [...kids].sort((a, b) => Boolean(b.kids) - Boolean(a.kids) || a.name.localeCompare(b.name, 'ru', { numeric: true }));
  }

  freeName(path, name) {
    const taken = new Set((this.at(path)?.kids ?? []).map((kid) => kid.name));
    if (!taken.has(name)) return name;
    const dot = name.lastIndexOf('.');
    const [stem, end] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
    let number = 2;
    while (taken.has(`${stem} ${number}${end}`)) number += 1;
    return `${stem} ${number}${end}`;
  }

  change(act) {
    const before = structuredClone(this.root);
    const result = act();
    this.past.push(before);
    this.tell();
    return result;
  }

  copy(items, path) {
    return this.change(() => items.map((item) => {
      const made = { ...structuredClone(item), name: this.freeName(path, item.name) };
      this.at(path).kids.push(made);
      return made.name;
    }));
  }

  remove(path, names, keeps = true) {
    this.change(() => {
      const open = this.at(path);
      if (keeps) this.bin.unshift(...open.kids.filter((kid) => names.has(kid.name)).map((item) => ({ item, path: [...path] })));
      open.kids = open.kids.filter((kid) => !names.has(kid.name));
    });
  }

  restore(index) {
    return this.change(() => {
      const [{ item, path }] = this.bin.splice(index, 1);
      const place = this.at(path)?.kids ? path : [];
      item.name = this.freeName(place, item.name);
      this.at(place).kids.push(item);
      return item.name;
    });
  }

  tag(path, names, tag) {
    this.change(() => {
      const items = this.at(path).kids.filter((kid) => names.has(kid.name));
      const all = items.every((item) => item.tag === tag);
      for (const item of items) item.tag = all ? undefined : tag;
    });
  }

  makeFolder(path) {
    return this.change(() => {
      const name = this.freeName(path, 'Новая папка');
      this.at(path).kids.push(folder(name, [], 'Только что'));
      return name;
    });
  }

  rename(path, from, to) {
    this.change(() => {
      this.at(path).kids.find((kid) => kid.name === from).name = to;
    });
  }

  undo() {
    const before = this.past.pop();
    if (!before) return false;
    this.root = before;
    this.tell();
    return true;
  }

  tell() {
    for (const listener of this.listeners) listener();
  }
}
