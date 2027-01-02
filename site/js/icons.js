const OUTLINES = {
  back: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<path d="M15 18l-6-6 6-6"/>'],
  forward: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<path d="M9 18l6-6-6-6"/>'],
  search: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>'],
  plus: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<path d="M12 5v14M5 12h14"/>'],
  close: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<path d="M6 6l12 12M18 6L6 18"/>'],
  down: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<path d="M6 9l6 6 6-6"/>'],
  list: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/>'],
  grid: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/>'],
  columns: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"', '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M15 4v16"/>'],
  sidebar: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>'],
  details: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>'],
  panes: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M12 4v16"/>'],
  terminal: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M7 9l3 3-3 3M12.5 15H17"/>'],
  branch: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<circle cx="7" cy="5.5" r="2.5"/><circle cx="7" cy="18.5" r="2.5"/><circle cx="17" cy="8.5" r="2.5"/><path d="M7 8v8M17 11c0 3-3 3.5-6 3.5-2.5 0-4 .5-4 1.5"/>'],
  home: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6h-6v6H5a1 1 0 0 1-1-1z"/>'],
  desktop: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>'],
  documents: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M6 3h8l5 5v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5"/>'],
  downloads: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>'],
  pictures: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="M4 18l5.5-5 3.5 3 3-2.5 4.5 4"/>'],
  settings: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>'],
  eye: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>'],
  copy: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>'],
  pencil: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M4 20l1-4.5L16.5 4a1.5 1.5 0 0 1 2.1 0L20 5.4a1.5 1.5 0 0 1 0 2.1L8.5 19zM14 6.5l3.5 3.5"/>'],
  trash: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>'],
  archive: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="5" rx="1"/><path d="M5 9v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M10 13h4"/>'],
  lock: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3M12 14.5v2"/>'],
  clock: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>'],
  link: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M10 7H7.5a5 5 0 0 0 0 10H10M14 7h2.5a5 5 0 0 1 0 10H14M8.5 12h7"/>'],
  layers: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M12 4l8.5 4-8.5 4-8.5-4zM3.5 12l8.500 4 8.500-4M3.5 16l8.500 4 8.500-4"/>'],
  undo: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3"/>'],
  sort: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M7 4v16M3.5 16.5L7 20l3.5-3.5M17 20V4M13.5 7.5L17 4l3.5 3.5"/>'],
  command: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M5 6l6 6-6 6M13 18h6"/>'],
  play: ['fill="currentColor"', '<path d="M7 4.5v15a1 1 0 0 0 1.5.87l12.5-7.5a1 1 0 0 0 0-1.74L8.5 3.63A1 1 0 0 0 7 4.5z"/>'],
  music: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M9 18V6l11-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="17.5" cy="16" r="2.5"/>'],
  lines: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M4 6h16M4 12h16M4 18h10"/>'],
  table: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M3 15h18M10 4v16"/>'],
  slides: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M5 20v-7M12 20V4M19 20V9"/>'],
  code: ['fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"', '<path d="M8 6l-6 6 6 6M16 6l6 6-6 6"/>'],
};

export const MARK = 'M648 186H530C360 186 222 324 222 494C222 615 300 745 385 745H395L424 665Q428 656 419 651C367 616 336 558 336 494C336 391 414 308 510 308C523 308 535 310 546 312Q554 314 558 305L576 257Q580 246 592 246H623ZM375 803H493C663 803 801 665 801 495C801 374 723 244 638 244H628L599 324Q595 333 604 338C656 373 687 431 687 495C687 598 609 681 513 681C500 681 488 679 477 677Q469 675 465 684L447 732Q443 743 431 743H400Z';
export const LETTERS = 'M2.25 4V15M2.25 9.6C2.25 6.6 4.2 5.1 7.2 5.3M9.6 4L14.3 14.4M18.9 4L13.9 15.6C13.1 17.6 12 18.5 9.9 18.4M22.75 4V15M22.75 9.4C22.75 6.6 24.4 5.2 26.7 5.2C29 5.2 30.45 6.6 30.45 9.2V15';
export const FOLDER_BACK = 'M2 4a2 2 0 0 1 2-2h5l2 2.5h9a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z';

export const icon = (name) => {
  const [attributes, body] = OUTLINES[name];
  return `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true" ${attributes}>${body}</svg>`;
};
