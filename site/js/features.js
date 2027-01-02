export const GROUPS = [
  ['Look', [
    ['details', 'Grid and details', 'Ctrl+2', 'Large thumbnails, with the contents, size and dates of a file beside them.'],
    ['list', 'List', 'Ctrl+1', 'Name, date, size. Choose the columns, down to the width of pictures and the length of videos.'],
    ['columns', 'Columns', 'Ctrl+3', 'The whole way to a file at a glance, folder by folder.'],
    ['panes', 'Two panes', 'Ctrl+\\', 'Each with its own tabs, history, sorting and view.'],
    ['quick', 'Quick View', 'F3', 'PDFs, documents, tables, code, pictures and sound without opening the file. Texts can be edited right there.'],
    ['flat', 'Files of all folders below', '', 'In one list, each file with the name of its folder.'],
    ['view', 'View of a folder', '', 'Icon size, sorting, buttons for file types. For every folder or just this one.'],
  ]],
  ['Find', [
    ['commands', 'All commands', 'Ctrl+P', 'One line for commands, folders and paths.'],
    ['find', 'Search in folders below', '', 'By name, text inside, size and date. A search can be saved to the sidebar.'],
    ['tags', 'Colour tags', '', 'They stay on a file when Oryn renames or moves it.'],
    ['dups', 'Duplicates', 'Ctrl+Shift+U', 'Compares whole files. One of every group always stays.'],
    ['space', 'Disk space', 'Ctrl+Shift+S', 'Shows which folders and files take the most room.'],
  ]],
  ['Change', [
    ['rename', 'Rename', 'F2', 'Many files at once. You see the new names before anything changes.'],
    ['compare', 'Compare folders', 'Ctrl+Shift+D', 'Finds what differs and copies it the way you choose.'],
    ['replace', 'Replace text', 'Ctrl+Shift+H', 'In many files at once. Every place is shown before and after.'],
    ['resize', 'Resize and convert pictures', '', 'PNG, JPEG and WebP. The place and camera data are taken out.'],
    ['shelf', 'Shelf', 'Ctrl+Shift+E', 'Collect files from different folders and move them together.'],
    ['split', 'Split into parts', '', 'A large file in pieces, with a checksum, and back into one.'],
  ]],
  ['Archives and safety', [
    ['zip', 'Archives', 'Enter', 'ZIP, 7z and TAR open like ordinary folders.'],
    ['zipkey', 'ZIP with a password', '', 'AES-256. Old ZIPs with a password open too.'],
    ['encrypt', 'Encryption', '', 'In the age format, with a passphrase or a key. The original file stays.'],
    ['sums', 'Checksums', 'Ctrl+Shift+K', 'SHA-256, SHA-512 and BLAKE3. Paste a checksum and it is compared.'],
  ]],
  ['Code', [
    ['git', 'Git', 'Ctrl+Shift+G', 'What changed, line by line. Commit, branches, pull and push.'],
    ['history', 'History of a file', 'Ctrl+Shift+L', 'Every commit of the file, and who wrote each line.'],
    ['terminal', 'Terminal', 'F9', 'Opens under the files and follows the folder you are in.'],
  ]],
  ['Make it yours', [
    ['settings', 'Appearance', 'Ctrl+,', 'Theme, colour, background, size and language change at once.'],
    ['keys', 'Keyboard shortcuts', '', 'Change any of them. Add your own programs beside them.'],
  ]],
];

export const SHOTS = Object.fromEntries(GROUPS.flatMap(([, shots]) => shots.map((shot) => [shot[0], shot])));

export const MORE = [
  ['Window', ['Tabs that can be pinned', 'A closed tab comes back', 'Recent files and folders', 'Favourites in the sidebar', 'Disks and their free space', 'A background of glass, glow or your own picture']],
  ['Files', ['Undo and redo', 'A Trash that puts things back', 'Copying with pause, verification and a speed limit', 'Selecting by pattern, such as *.png', 'New file, duplicate, folder from the selection', 'Pasting text and pictures as files', 'Copying a path in several forms', 'Changing the date', 'Finding empty folders', 'Hidden files']],
  ['Around it', ['Folders on SFTP and FTP servers, read-only for now', 'Dragging to other programs and back', 'Opening in another program', 'Links to files and folders', 'Updates right from the window', 'English, Russian and Czech']],
];
