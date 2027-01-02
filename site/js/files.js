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
  pdf: 'PDF document', md: 'Markdown document', txt: 'Plain text', docx: 'Word document', xlsx: 'Excel workbook',
  csv: 'CSV table', pptx: 'PowerPoint presentation', png: 'PNG image', mp3: 'MP3 audio', mp4: 'MPEG-4 movie',
  zip: 'ZIP archive', rs: 'Rust source', toml: 'TOML file',
};

export const ending = (name) => (name.includes('.') ? name.split('.').pop().toLowerCase() : '');
export const kindOf = (name) => Object.values(KINDS).find((kind) => kind.ends.includes(ending(name))) ?? KINDS.other;
export const titleOf = (item) => (item.kids ? 'Folder' : TITLES[ending(item.name)] ?? 'File');

export const sizeText = (bytes) => {
  if (bytes < 1e3) return `${bytes} B`;
  const [value, unit] = bytes < 1e6 ? [bytes / 1e3, 'KB'] : bytes < 1e9 ? [bytes / 1e6, 'MB'] : [bytes / 1e9, 'GB'];
  const digits = value < 10 ? 1 : 0;
  return `${value.toLocaleString('en-GB', { maximumFractionDigits: digits })} ${unit}`;
};

export const plural = (count, one, many) => `${count} ${count === 1 ? one : many}`;

export const middle = (name, most) => {
  if (name.length <= most) return name;
  const half = Math.floor((most - 1) / 2);
  return `${name.slice(0, half)}…${name.slice(-half)}`;
};

const picture = (name, image, kilobytes, date) => ({ name: `${name}.png`, image, size: kilobytes * 1e3, date });
const file = (name, size, date, text) => ({ name, size, date, text });
const folder = (name, kids, date = '12 Sep 2026, 09:10') => ({ name, kids, date });

const PACKING = `# Packing list

- tent and two sleeping bags
- raincoat
- stove, two gas canisters
- map, even if the phone has one

## On the last day

1. Return the car by 6 pm
2. Pick up the developed film`;

export const home = () => folder('anna', [
  folder('Desktop', [file('Notes.txt', 2100, '30 Dec 2026, 11:02', 'Call the workshop.\nPick up the frame for “Evening bay”.')]),
  folder('Documents', [
    file('Rental agreement.docx', 171e3, '13 Sep 2026, 11:16'),
    file('Budget 2026.xlsx', 50e3, '24 Sep 2026, 16:56'),
    file('Slides.pptx', 320e3, '10 Sep 2026, 14:42'),
    file('Book list.csv', 9e3, '21 Sep 2026, 19:35'),
    file('Invoice 118.pdf', 299e3, '19 Sep 2026, 10:20'),
  ]),
  folder('Downloads', [
    file('Trip.zip', 8.7e6, '27 Sep 2026, 20:14'),
    file('Clip 210.mp4', 220e6, '27 Sep 2026, 20:31'),
    file('Surf.mp3', 6.2e6, '28 Sep 2026, 08:05'),
  ]),
  folder('Pictures', [
    folder('Best', [picture('North cape', 'cape', 667, '25 Sep 2026, 17:21')]),
    folder('Trip north', [
      folder('Day one', [picture('Mountain dawn', 'dawn', 699, '11 Sep 2026, 07:12'), picture('Meadows', 'meadow', 661, '11 Sep 2026, 13:40')]),
      folder('Day two', [picture('Dunes', 'dunes', 658, '12 Sep 2026, 12:03')]),
      file('Tickets.pdf', 153e3, '12 Sep 2026, 16:19'),
      picture('Evening bay', 'bay', 647, '13 Sep 2026, 19:31'),
      picture('Dunes', 'dunes', 658, '12 Sep 2026, 12:03'),
      picture('Red rocks', 'rocks', 684, '14 Sep 2026, 18:54'),
      picture('Meadows', 'meadow', 661, '11 Sep 2026, 13:40'),
      picture('Night ferry', 'ferry', 630, '20 Sep 2026, 23:38'),
      picture('North cape', 'cape', 667, '25 Sep 2026, 17:21'),
      picture('Forest fog', 'fog', 670, '15 Sep 2026, 06:48'),
      picture('Mountain dawn', 'dawn', 699, '11 Sep 2026, 07:12'),
      file('Packing list.md', 420, '9 Sep 2026, 21:30', PACKING),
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
    return [...kids].sort((a, b) => Boolean(b.kids) - Boolean(a.kids) || a.name.localeCompare(b.name, 'en', { numeric: true }));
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
      const name = this.freeName(path, 'New folder');
      this.at(path).kids.push(folder(name, [], 'Just now'));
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
