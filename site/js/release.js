const PAGE = 'https://github.com/og-response/Oryn/releases';

export const RELEASE = { version: '0.2.2', page: PAGE };

const url = (name) => `${PAGE}/download/v${RELEASE.version}/${name}`;
const { version } = RELEASE;

export const installers = [
  { system: 'macos', title: 'macOS', needs: 'macOS 14 или новее, Apple silicon', label: 'Образ .dmg', size: '15 МБ', url: url(`Oryn_${version}_aarch64.dmg`), main: true },
  { system: 'windows', title: 'Windows', needs: 'Windows 10 версии 1809 или новее, x64', label: 'Установщик', size: '10 МБ', url: url(`Oryn_${version}_x64-setup.exe`), main: true },
  { system: 'windows', title: 'Windows', label: 'Без установки', size: '36 МБ', url: url(`Oryn_${version}_x64_portable.exe`) },
  { system: 'linux', title: 'Linux', needs: 'x86-64, X11 и Wayland', label: 'Пакет .deb', size: '12 МБ', url: url(`oryn_${version}_amd64.deb`), main: true },
  { system: 'linux', title: 'Linux', label: 'Архив .tar.gz', size: '15 МБ', url: url(`Oryn_${version}_linux_x86_64.tar.gz`) },
];

export const systemOf = ({ userAgent }) => {
  if (/Mac|iPhone|iPad/.test(userAgent)) return 'macos';
  if (/Linux|Android|X11/.test(userAgent)) return 'linux';
  return 'windows';
};
