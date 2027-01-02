const TOOLS = [
  ['terminal', 'Терминал', 'F9', 'Открывается под файлами и сам переходит в папку, которая открыта.'],
  ['git', 'Git', 'Ctrl+Shift+G', 'Что изменилось, построчно. Коммит, ветки, получить и отправить.'],
  ['quick', 'Быстрый просмотр', 'F3', 'PDF, документы, таблицы, код, картинки и звук, не открывая файл.'],
  ['columns', 'Колонки', 'Ctrl+3', 'Весь путь к файлу виден сразу, папка за папкой.'],
  ['zip', 'Архивы', 'Enter', 'ZIP, 7z и TAR открываются как обычные папки.'],
  ['rename', 'Переименование', 'F2', 'Много файлов сразу. Новые имена видны до того, как они изменятся.'],
  ['compare', 'Сравнение папок', 'Ctrl+Shift+D', 'Находит различия и копирует в нужную сторону.'],
  ['dups', 'Дубликаты', 'Ctrl+Shift+U', 'Сравнивает файлы целиком. Один из каждой группы всегда остаётся.'],
  ['space', 'Место на диске', 'Ctrl+Shift+S', 'Показывает, какие папки и файлы занимают больше всего.'],
  ['encrypt', 'Шифрование', '', 'Формат age, с парольной фразой или ключом. Исходный файл остаётся.'],
];

export class ToolShow {
  constructor(list, show) {
    Object.assign(this, { list, show });
    list.innerHTML = TOOLS.map(([key, title, keys, text], index) => `
      <button role="tab" id="tool-${key}" aria-controls="show" data-index="${index}">
        <b>${title}${keys ? `<kbd>${keys}</kbd>` : ''}</b><span>${text}</span></button>`).join('');
    this.buttons = [...list.querySelectorAll('button')];
    list.addEventListener('click', ({ target }) => target.closest('button') && this.choose(Number(target.closest('button').dataset.index)));
    list.addEventListener('keydown', (event) => this.key(event));
    this.choose(0);
  }

  choose(index) {
    const [key, title, , text] = TOOLS[index];
    this.now = index;
    this.buttons.forEach((button, place) => {
      button.setAttribute('aria-selected', place === index);
      button.tabIndex = place === index ? 0 : -1;
    });
    this.show.setAttribute('aria-labelledby', `tool-${key}`);
    const image = Object.assign(new Image(1920, 1200), { src: `img/tool-${key}.webp`, alt: `Окно Oryn: ${title}. ${text}` });
    image.decode().catch(() => {}).then(() => this.now === index && this.show.replaceChildren(image));
  }

  key(event) {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const next = (this.now + step + TOOLS.length) % TOOLS.length;
    this.choose(next);
    this.buttons[next].focus();
  }
}
