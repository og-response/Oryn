const MAC = /Mac|iPhone|iPad/.test(navigator.platform);

export const keysOf = (keys) => (MAC && !keys.startsWith('Ctrl+`') ? keys.replaceAll('Ctrl+', '⌘').replaceAll('Shift+', '⇧').replace('Enter', '↵') : keys);

export const dressKeys = (root) => root.querySelectorAll('kbd').forEach((place) => { place.textContent = keysOf(place.textContent); });
