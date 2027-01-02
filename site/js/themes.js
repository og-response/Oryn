const BLUE = { accent: '#2f5fe3', fill: '#2f5fe3', selected: '#2f5fe329', back: '#3873ee', front: '#6a9eff' };
const BLUE_AT_NIGHT = { ...BLUE, accent: '#6b97ff', selected: '#6b97ff3d' };
const NIGHT = {
  ...BLUE_AT_NIGHT, dark: true, window: '#0e0f13', card: '#191a20', line: '#ffffff12', text: '#ecedf2',
  muted: '#a9acba', dim: '#8d91a1', hover: '#ffffff0f', field: '#26282f', from: '#3b82ff', to: '#9b5cff',
};

export const THEMES = {
  light: {
    ...BLUE, name: 'Светлая', window: '#e9ebf1', card: '#ffffff', line: '#1418281a', text: '#17181d',
    muted: '#525666', dim: '#5a5e6e', hover: '#1418280f', field: '#dcdfe8', from: '#0a5bff', to: '#6a1fff',
  },
  dark: { ...NIGHT, name: 'Тёмная' },
  space: { ...NIGHT, name: 'Космос', window: '#000000', card: '#0c0c0e', field: '#1a1a1e' },
  currant: {
    name: 'Смородина', dark: true, window: '#190d14', card: '#25151e', line: '#ffffff12', text: '#f7eaf0',
    muted: '#cdb0be', dim: '#ad8d9c', hover: '#ffffff0f', field: '#372230', accent: '#ff8fb3', fill: '#c2316b',
    selected: '#ff8fb33d', from: '#ff7fa8', to: '#b455e0', back: '#c93a72', front: '#ff86ae',
  },
  sand: {
    name: 'Песок', window: '#efe6d8', card: '#fbf6ec', line: '#4a351414', text: '#2e2418', muted: '#65553f',
    dim: '#6b5a42', hover: '#4a35140f', field: '#e3d7c3', accent: '#9a4a12', fill: '#a94e08',
    selected: '#c9691f2b', from: '#d9701a', to: '#a8321e', back: '#c46a1d', front: '#eda557',
  },
  mint: {
    name: 'Мята', window: '#dcebe4', card: '#f7fcf9', line: '#0f3d2a12', text: '#10261d', muted: '#3e5c4f',
    dim: '#446355', hover: '#0f3d2a0f', field: '#cbe0d6', accent: '#0b6b4b', fill: '#0e7a56',
    selected: '#12a07040', from: '#0e8f66', to: '#1c6fb0', back: '#138a63', front: '#4cc79b',
  },
  rolyn: {
    ...BLUE, name: 'Rolyn', soft: true, window: '#efeff4', card: '#ffffff', line: '#00000000', text: '#0a0a0c',
    muted: '#5b5d68', dim: '#5b5d68', hover: '#0a0a0c0a', field: '#e4e4ea', from: '#0a5bff', to: '#6a9eff',
  },
  rolynDark: {
    ...BLUE_AT_NIGHT, name: 'Rolyn, тёмная', soft: true, dark: true, window: '#0b0b0d', card: '#18181b',
    line: '#00000000', text: '#f5f5f7', muted: '#a5a6b0', dim: '#a5a6b0', hover: '#ffffff0a', field: '#2a2a2f',
    from: '#3b82ff', to: '#6a9eff',
  },
};

const SLOTS = ['window', 'card', 'line', 'text', 'muted', 'dim', 'hover', 'field', 'accent', 'fill', 'selected', 'from', 'to', 'back', 'front'];

export const paint = (element, key) => {
  const theme = THEMES[key];
  for (const slot of SLOTS) element.style.setProperty(`--${slot}`, theme[slot]);
  element.classList.toggle('soft', Boolean(theme.soft));
  element.classList.toggle('night', Boolean(theme.dark));
};
