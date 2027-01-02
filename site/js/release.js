const PAGE = 'https://github.com/og-response/Oryn/releases';

export const RELEASE = { version: '0.2.2', page: PAGE };

const url = (name) => `${PAGE}/download/v${RELEASE.version}/${name}`;
const { version } = RELEASE;

export const installers = [
  { system: 'macos', title: 'macOS', needs: 'macOS 14 or later, Apple silicon', label: 'Disk image .dmg', size: '15 MB', url: url(`Oryn_${version}_aarch64.dmg`), main: true },
  { system: 'windows', title: 'Windows', needs: 'Windows 10 version 1809 or later, x64', label: 'Installer', size: '10 MB', url: url(`Oryn_${version}_x64-setup.exe`), main: true },
  { system: 'windows', title: 'Windows', label: 'Portable', size: '36 MB', url: url(`Oryn_${version}_x64_portable.exe`) },
  { system: 'linux', title: 'Linux', needs: 'x86-64, X11 and Wayland', label: 'Package .deb', size: '12 MB', url: url(`oryn_${version}_amd64.deb`), main: true },
  { system: 'linux', title: 'Linux', label: 'Archive .tar.gz', size: '15 MB', url: url(`Oryn_${version}_linux_x86_64.tar.gz`) },
];

export const systemOf = ({ userAgent }) => {
  if (/Mac|iPhone|iPad/.test(userAgent)) return 'macos';
  if (/Linux|Android|X11/.test(userAgent)) return 'linux';
  return 'windows';
};
