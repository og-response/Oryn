import { GROUPS, MORE } from './features.js';
import { keysOf } from './keys.js';

const STEPS = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 };

export const picture = ([key, title, , text]) => Object.assign(new Image(1920, 1105), { src: `img/tool-${key}.webp`, alt: `The Oryn window: ${title}. ${text}` });

class Tabs {
  constructor(element, chosen) {
    Object.assign(this, { element, chosen });
    element.addEventListener('click', ({ target }) => target.closest('button') && this.choose(this.buttons.indexOf(target.closest('button'))));
    element.addEventListener('keydown', (event) => {
      if (!STEPS[event.key]) return;
      event.preventDefault();
      this.choose((this.now + STEPS[event.key] + this.buttons.length) % this.buttons.length);
      this.buttons[this.now].focus();
    });
  }

  fill(html) {
    this.element.innerHTML = html;
    this.buttons = [...this.element.querySelectorAll('button')];
    this.choose(0);
  }

  choose(index) {
    this.now = index;
    this.buttons.forEach((button, place) => {
      button.setAttribute('aria-selected', place === index);
      button.tabIndex = place === index ? 0 : -1;
    });
    this.chosen(index);
  }
}

export class ToolShow {
  constructor(groups, list, show, more) {
    Object.assign(this, { show, group: 0 });
    this.list = new Tabs(list, (index) => this.look(GROUPS[this.group][1][index]));
    this.groups = new Tabs(groups, (index) => {
      this.group = index;
      this.list.fill(GROUPS[index][1].map(([key, title, keys, text]) => `
        <button role="tab" id="tool-${key}" aria-controls="show"><b>${title}${keys ? `<kbd>${keysOf(keys)}</kbd>` : ''}</b><span>${text}</span></button>`).join(''));
    });
    this.groups.fill(GROUPS.map(([title, shots]) => `<button role="tab" aria-controls="tool-list">${title} <small>${shots.length}</small></button>`).join(''));
    more.innerHTML = MORE.map(([title, lines]) => `<div><h3>${title}</h3><ul>${lines.map((line) => `<li>${line}</li>`).join('')}</ul></div>`).join('');
  }

  look(shot) {
    this.now = shot;
    this.show.setAttribute('aria-labelledby', `tool-${shot[0]}`);
    const image = picture(shot);
    image.decode().catch(() => {}).then(() => {
      if (this.now !== shot) return;
      this.show.replaceChildren(image);
      this.show.scrollLeft = (this.show.scrollWidth - this.show.clientWidth) / 2;
    });
  }
}
