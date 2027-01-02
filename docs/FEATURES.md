# Oryn features

Oryn looks and works the same on macOS 14 and newer, on Windows and on Linux. The keys below are those of Windows and Linux. On a Mac, Command takes the place of Ctrl, and [the shortcuts](SHORTCUTS.md) list both.

## The window

- Tabs, a list, a grid and [columns](#columns), sorting, and a search by name in the open folder.
- Recent, in the sidebar below Home and in the list of all commands, shows the files that you used last beside the folders that you use often. A file is listed when you open it with Oryn, or when Oryn makes, copies or moves it. A click opens it, and the button beside it shows it in its folder. Files that are gone are left out, and those in archives are never listed. Up to 200 files are kept, only on this computer, and Clear both lists forgets them and the folders.
- Hold Back or Forward for half a second, or right-click it, to see up to 15 folders before or after this one, the nearest first. A click goes there at once, and the folders between stay in the history. Go back to… and Go forward to… in the list of all commands open the same lists.
- A tab can be pinned, in its menu (a right-click) or in the list of all commands. It goes to the front of the tabs, shows a pin and has no button to close it, and it is there again when Oryn starts, on its side when there are two panes. A pinned tab can go to other folders and keeps its name; Back to the pinned folder returns. It is listed only when you come to it. If its folder is gone, for example on a disk that is not connected, the nearest folder above opens and the tab stays pinned. The tabs that were pinned in 0.0.22 are there too.
- The menu of a tab also closes the other tabs, or those to the right, and leaves the pinned ones.
- Ctrl+Shift+T (Cmd+Shift+T on macOS) opens the last closed tab again, at its old place and with the folders for Back and Forward, how far it was scrolled and the file you were on. If its folder is gone, the nearest folder above it opens. A closed search is done again. Each pane remembers its last 20 closed tabs until Oryn is closed.
- Letters typed in the files go to the first name that starts with them, without regard to letter case and accents. The same letter again goes to the next one, and round to the first. After a second without a key a new word starts. A space counts only within a word; on its own it selects, as before.
- View for, in the View panel, says whether the view counts for all folders or only for the open one. With This folder it keeps its own view: list, grid or columns, the order, the height of the rows and the size of the icons. What you change there then stays there. All folders gives it the common view again. Oryn keeps this for the 500 folders that were changed last, and a folder that Oryn renames or moves takes its view along.
- The columns of the list are chosen with a right-click on their titles, or with Choose the columns of the list in the list of all commands: Modified, Dimensions, Length and Size. Dimensions is the width and height of a picture or a video, and Length is how long a sound or a video is. Only the files in view are read for them, and never those that are only in the cloud. In a narrow pane Dimensions goes first, then Length and Modified, so that the names keep their room. Oryn remembers the columns for each pane. The files are not sorted by Dimensions or Length.
- Buttons for types, in the View panel, puts a row of buttons above the files: Folders, Pictures, Videos, Sound, Documents, Archives and Code. A press leaves only the files of that type, and several can be chosen together. They go by the ending of the name, so files that are only in the cloud are not loaded. Another folder starts with all files. Oryn remembers for each pane whether the buttons are shown.
- Ctrl+F finds the files with a text in their names, without regard to letter case and accents. With `*` for any letters or `?` for one letter the text is a pattern for the whole name, such as `*.txt`. A name that has a real `*` or `?` is found by it too.
- Ctrl+L, or a click on the empty part of the path, turns the path into a field. Type the path of a folder and press Enter to go there. `~` stands for your home folder, and a path in quotes works too. The path of a file, or of an application on a Mac, opens its folder and selects it; for a hidden file, hidden files are shown. If a path does not open, the field stays and the row at the bottom says why. Esc, or a click elsewhere, brings the path back.
- Ctrl+Shift+F searches the open folder and all folders below it, by name, text in the files, size and date of the last change. All that you fill in has to fit. The name can be a part of it, or several words of which any may fit. A word with `*` or `?` is a pattern for the whole name, such as `*.txt`; `[ab]` in it stands for one of the letters, and `{jpg,png}` for one of the words. A word with brackets alone, such as `[01]`, also finds them as they are written. An accent is the same whether the disk keeps it with its letter or after it. Unlike in Ctrl+F, a letter with an accent is another one than the letter without it. Match case, Regular expressions and Hidden files are options. With Subfolders off, only the open folder is searched. What cannot be searched for is told before the search begins.
- The results come into a new tab while the search goes on, and Stop search ends it. They look like a folder with one more column, Where, and can be sorted, searched by name and previewed. Enter opens a file, and Show in Folder opens its folder in a new tab and selects it. Oryn shows up to 10,000 results and says when there are more, or when something could not be read. Ctrl+Shift+F in the results changes the search.
- A search can be kept. Save… in the search dialog and Save the search… in the menu beside the results ask for a name, and the search then stands under Saved searches in the sidebar. A click searches again, in the same folder. The menu of a saved search edits, renames or removes it. They are saved in the same `saved_searches.json` as before, so those from 0.0.22 are still there. When the folder of one has gone, Oryn says so.
- Files can be changed right in the results: Rename, also many at once, Copy to…, Move to…, Copy, Cut, Compress, Extract here, Trash, Delete permanently…, Tags… and Properties do the same as in a folder, each file where it was found. Results can be dragged to any folder in sight and to other apps. Files can be dropped on a folder among the results, but not into the list itself, as it is no folder, so there is no Paste and no New folder either. Files of several folders cannot be compressed together.
- The list keeps in step. A file with a new name stays under it, one that goes to the Trash or out of the searched folder leaves the list, and Undo brings it back. When a folder and a file in it are both selected, the file goes with its folder. Files that another program has moved or deleted leave the list the next time you come to its tab, or when Oryn changes any files. A name that is taken is refused, also when the file that has it was not found by the search, and then no file is renamed.
- Show the files of all folders below, in the menu of an empty place or in the list of all commands, lists every file below the open folder in one tab, each with the folder it is in. They come while Oryn still looks, and Stop search ends that. Hidden files are left out unless the pane shows them, links to folders are not followed, and at most 100,000 files are shown. The files can be sorted, opened, copied and changed like the results of a search.
- There is one search at a time, so a new one stops the one before. Links to folders are found but not followed, and text is searched in text files up to 20 MB, in every encoding that Quick View reads. A file that is only in the cloud is not downloaded for that, and counts as one that could not be read. The next start opens the folder that was searched, not the results.
- The shelf gathers files from several folders, to copy or move them to one place later. Add to the shelf, in the menu of the files or in the list of all commands, puts them on it, also from the results of a search. They stay where they are. While there is something on the shelf, it is in the sidebar with the number of files, and Ctrl+Shift+E (Cmd+Shift+E on macOS) opens it from anywhere. Copy here and Move here bring all of them to the open folder. What was moved leaves the shelf, and what was copied stays on it. Files that Oryn renames or moves are followed; one that is gone is marked and left out. The shelf is empty again when Oryn starts.
- Two panes side by side, with the Two panes button or Ctrl+\. Each has its own tabs, history, selection, sorting and view. The tabs, the path, the search, the side panel and the row at the bottom are those of the active pane, which has a blue line above it. With Path bar in each pane in Settings, each has its own path too. Tab in the files, or a click, goes to the other pane; Tab and Shift+Tab anywhere else go through the controls and pass the pane that is not active. With one pane again, the active one stays and the other keeps its tabs until it comes back.
- Ctrl+U (Cmd+U on macOS) swaps the two panes: each side gets the tabs, pins, history and view of the other, and the pane you were in stays active.
- Browse both panes together or apart, in the list of all commands, makes the other pane go along: the folder you enter, or leave, on one side is entered or left on the other, as long as both are below the folders that were open when it started. When the other side has no folder of that name, the row at the bottom says so and that pane stays where it is. The same command ends it, and so does going to a folder outside or back to one pane.
- When a window has too little room for two panes, the side panel gives way first and then the sidebar. In one that is narrower still, only the active pane is shown until there is room. Two panes can be turned off there, but not on.
- Beside another pane the column with the dates is narrower, so that names have more room. A screen reader hears the folder and the side of each list, such as "Photos, files on the right".
- Select by a pattern… takes a pattern such as `*.png`, or a part of the name, and says how many files fit. Deselect by a pattern…, all with the same extension, and Invert the selection are in the list of commands. Only what is shown is selected, so hidden files and those that the search leaves out stay as they are.
- Space marks a file and goes to the next one. The arrows then move a frame, and what is marked stays so. Space on a marked file takes the mark away, and Esc ends it.
- The grid shows pictures, and a side panel shows a picture, size and dates of the selected file.
- The sidebar shows your home folder, the folders from your Favourites (or Desktop, Documents, Downloads and Pictures when you have none), the disks, the [tags](#tags) that some file has, and the [Trash](#the-trash).
- Each disk in the sidebar has a bar that shows how full it is, and says how much of it is free. The bar is red when less than a tenth is left. It is brought up to date after Oryn copied or deleted something, when files change in the open folder, and while you use the window. A disk of the network that does not answer has no bar and holds up nothing. On Linux a home folder with a disk of its own is listed too, and the mounts of the system are not.
- Ctrl+D adds the selected folder to your Favourites, or the open one when none is selected, and takes it away again. The menu of a folder does the same, and so does a right click on a favourite in the sidebar.
- Oryn opens the folder you had open last, or the one you start it with, and the other pane as it was, without its other tabs. A folder refreshes on its own when files change on the disk.
- Hidden files stay out of sight until you press Ctrl+H, or press Hidden files in the View panel. They are fainter than the others then, and Oryn remembers the choice. Each of two panes has its own.
- Oryn speaks English, Russian and Czech. It takes the language of the system, or the one you choose with Language in Settings, and changes at once. Counts, sizes and dates are written as the language does.
- Settings opens with its button in the sidebar or with Ctrl+,. Its sections are on the left. Each option works at once, without a restart, and all are saved in the same `settings.json` as before, so what you chose in the old window still counts.
  - Appearance has Language, Theme (as the system, light, dark, Space, Currant, Sand, Mint, Rolyn or Rolyn, dark), Look of the window (islands with gaps between them, or without gaps), Background, Colour, and Size, from 80 % to 150 %, which makes the whole window smaller or larger. Currant, Sand and Mint have their own colour, so Colour is not there with them. Rolyn, by day and by night, has other shapes too: round controls, cards without borders, coloured tiles in the sidebar and a soft light in the colour that was chosen. Background is one colour, a glow in the colours of the theme, a picture of yours, or glass, which shows the desktop through the window, blurred. Glass is there on macOS and on Windows 11 from version 22H2 on, where the system shows a plain colour instead while another window is in use. Oryn darkens or lightens the picture as much as words need to be read on it, and keeps the file as it is. A terminal that runs takes the new colours too. Those who used Oryn before are asked once, when it starts, whether they would like to try Rolyn. Another answer than yes changes nothing, and the question does not come back.
  - Files has Folders first (always, except when sorted by date, or never), When you delete files (move them to the Trash, ask before that, or delete them permanently), Open folders while dragging (after 0.4, 0.7 or 1.2 seconds, or never), Always count folder sizes, Check copies, Copy speed, and Start in the home folder, which opens it in each pane when Oryn starts. A folder that Oryn is opened with still comes first. Otherwise the folders that were open last come back. Before files are deleted permanently, Oryn always asks.
  - Sidebar and toolbar hides and shows Favourites, the disks, the saved searches and the tags, and has the position of the toolbar, Show shortcuts, Path bar in each pane, and three more buttons for the toolbar. While the disks are hidden, Oryn does not look at them.
  - Programs and keys has Compare files with, [Keyboard shortcuts and Your own commands](#commands-and-keys), and on Windows the two switches of [Explorer](#explorer-on-windows).
  - Updates has Look for updates.
- Position puts the buttons of the toolbar at the top, in a row under the files, or in a column on the left or right of them. These are New, the view, Two panes and the side panel. The path and the search do not move with them, and nor do Back and Forward. In a column the buttons have an icon and no word, and the View panel opens beside it. The column needs some room, so the side panel, the second pane and the sidebar give way a little earlier.
- The toolbar can have three more buttons, each with its own switch: Browse both panes together, which is lit while they go together, Show the files of all folders below, and Shelf. A button that can do nothing at the moment is faint. While the buttons are at the top, a narrow window has no room for these three and leaves them out; their commands work all the same. They are off at first.
- Show shortcuts writes the keys of a command on its button: New, Two panes, Back and Forward, and the three above when they have some. The view and the side panel have none. While all buttons are at the top, a narrow window has no room for the keys and leaves them out. It is off at first.
- Path bar in each pane puts the path of each of two panes above its files, and the search takes the whole row at the top. A click on a folder opens it in the pane of that path, which gets active. So does a click on the empty part, which opens the field for a path there. Files can be dropped on the folders of both paths. A narrow pane leaves out the first folders of a path; the open one and the one it is in always stay. Tab passes the path of the pane that is not active, as it passes its files: go to that pane with Tab in the files, and then to its path with Shift+Tab. A screen reader hears "Path on the left" and "Path on the right". On a Mac these paths do not move the window; the row of the tabs does. With one pane, or in a window that is too narrow for two, the path is at the top as before. It is off at first.
- On Windows and on a Mac the header is the title bar: its empty places move the window. On Windows the buttons of the window are at the right end of it, and a right click on an empty place, or Alt+Space, opens the menu of the window. On Linux the title bar is the one of your desktop.
- It is dark or light, as the system is when Oryn starts.

## Explorer on Windows

- Open in Oryn in Explorer adds Open in Oryn to the menu of folders, of the empty place in a folder and of drives. Windows 11 shows it under Show more options.
- Open folders with Oryn makes a double click on a folder or a drive open Oryn, also when another program opens a folder through the system. Each one opens a window of its own. The entry is in the menu of folders and drives then, too. Win+E, the taskbar button of Explorer and special places such as This PC stay with Explorer.
- Both are off at first. Turn them on in Settings, under Programs and keys, or with the boxes of the installer. They are for your user only and need no administrator. Turning one off, or uninstalling Oryn, removes what it added and brings back what opened folders before. A choice that another program made since stays.
- A portable Oryn that you move or delete cannot take its entries back by itself, so turn both off first. A switch shows off when the entry leads to another copy of Oryn; turning it on makes it lead to this one.

## Commands and keys

Ctrl+P, or All commands in the sidebar, opens a field with every command that can be used now, each with its keys. Type some letters of a name to find it, go through the list with the arrows, and press Enter. Escape closes it.

- A command that cannot be used now is not in the list, such as Paste in the results of a search, or Rename with nothing selected.
- While the terminal has the keyboard, Ctrl+P goes to the shell. All commands in the sidebar opens the list then.
- English names find a command in every language of Oryn.
- A path takes you there, such as `~/Downloads` or the path of a file.
- The folders that you open often are found by a part of their name or path. Ctrl+J lists them alone, with the ones that you use most at the top. Forget the folders that you use often empties that list.

Keyboard shortcuts in Settings lists the keys of every command. Press the keys of one and then the new ones. When another command has them, Oryn says which one and asks before it takes them. The cross leaves a command without keys, the arrow beside it brings back its first ones, and Reset all does so for every command. A letter needs Ctrl or Alt with it, and the keys that move the cursor or quit Oryn cannot be taken.

Your own commands in Settings start a program with the selected files. Give each one a name and a line such as `zip -r files.zip %s`. They are in the list of Ctrl+P, and can have keys like the others.

| In the line | Stands for |
| --- | --- |
| `%f` | the file with the cursor |
| `%s` | all selected files, each on its own |
| `%d` | the open folder |
| `%o` | the folder in the other pane |
| `%%` | a percent sign |

- The program runs in the open folder of the active pane. Put quotes around what has spaces in it. The files need none: a name with spaces or quotes arrives whole.
- No shell reads the line, so `~`, `$HOME`, `*` and `|` have no meaning there.
- The row at the bottom says when it is done, or why it failed. While it runs, Ctrl+P has a command that stops it. A program that still runs when you quit Oryn goes on.

The keys, the commands and the folders are saved in the same `keymap.json`, `commands.json` and `frecency.json` as before, so what you set in the old window counts again. If `commands.json` is damaged, Oryn says so and keeps it as `commands.json.bad`.

## Columns

Ctrl+3, or Columns in the View panel, shows each folder on the way to the open one in a column of its own, from left to right. The folder that is selected in a column is open in the next one, where you can look into it without going there.

- Up and Down select a file. Right goes into the selected folder, and Left to the column before. Right on an archive opens it as the next column.
- A click in any column goes there and selects the file. The path, the search, new folders and Paste belong to the column you are in.
- The menu of a file, dragging, tags, hidden files and sorting work in every column. Files can be dropped on a folder or on the empty part of a column.
- When the side panel is closed or has no room, the details of the selected file stand in the last column.
- Each of two panes can have its own view. The results of a search and the files with a tag are shown as a list, as they are in many folders.
- Long paths scroll sideways, and the column you are in stays in sight. A column is read from the disk when it comes into sight.

## Files

- Enter or a double click opens a folder, or a file in its default app.
- Copy and move with F5 and F6. A small dialog asks for the folder. It starts with the path of the other pane when there are two, or else of the folder you are in, so Enter is enough or you type another path. `~` stands for your home folder. Choose… opens the folder dialog of the system. A path that is no folder is told, and nothing is copied or made.
- Copy and move with Ctrl+C, Ctrl+X and Ctrl+V, also between Oryn and other apps. What was cut in another app is copied and stays there.
- Drag files to a folder, to the other pane, to a place in the sidebar or to a folder of the path at the top. A drag copies, and with Shift it moves. While you drag, a label at the pointer says what will happen, and a frame shows where. Escape ends the drag, also outside of the window. Files dragged in from another app are copied.
- Hold the files over a folder for a moment, and it opens, so that they can go into a folder inside it. This works in all three views, in the sidebar, in the path at the top and in the other pane, also for files from another app. The folder stays open after the drag. Settings has how long it takes, and can turn it off.
- Drag files out of the window to other apps, such as the file manager, a browser or a mail app. The other app gets a copy, or on Windows and Linux makes a link if it prefers that. Oryn never offers to move them, so they stay where they are. A file that is gone by then is left out. If you come back over the window, the drag goes on inside Oryn. On Wayland, files go out past the edge of the window, and not where another window covers it.
- Rename one file or several with a preview, make folders, and put files in the Trash, which is the Recycle Bin on Windows.
- Undo (Ctrl+Z, or Cmd+Z on macOS) takes back what was done with files, one step at a time, and Redo (Ctrl+Shift+Z, Cmd+Shift+Z) does it again. Something new that you do with files ends what can be redone. A file that another one has replaced since is left alone.
- Enter on an archive opens it like a folder: ZIP, 7z, TAR, TAR.GZ, TAR.BZ2, TAR.XZ and TAR.ZST. The files in it open, show in Quick View, and are copied out with copy and paste, with Copy to… or by dragging them. A file that opens from an archive is a copy that can only be read, so changes to it are not lost unnoticed. Nothing in an archive is changed, and an archive in an archive opens in its own program. Names that lead out of the archive are not shown. A ZIP with a password asks for it first.
- New file (Shift+F7), in the menu of the open folder, asks for a name and makes an empty file. It never replaces one that is there.
- Copy the path (Ctrl+Shift+C, or Cmd+Option+C on macOS), in the menu of files and of the open folder, copies whole paths, one in a line. The list of all commands (Ctrl+P) has the other forms: the name, the name without its ending, the folder, the path in quotes for a terminal, a file URL, the path from the folder of the other pane, and on Windows the path with forward slashes.
- Duplicate (Shift+F5), in the menu of files, puts a copy of each beside it, with a number in its name.
- New folder with the selection, in the menu of several files, moves them into a new folder. Its name starts as what the names of the files have in common, such as `Trip` for `Trip 1.jpg` and `Trip 2.jpg`. Undo brings them back and takes the folder away.
- Open with…, in the menu of files, opens them in the program whose name you type, and offers the last ones again. On macOS that is the name of an app, on Windows and Linux a command such as `gimp`, or a path in quotes. F4 opens each selected file in the text editor: the one from Settings, Programs and keys, or that of the system.
- A copied text or picture becomes a file with Paste (Ctrl+V, Cmd+V), when no files were copied: `Pasted text.txt`, or `Pasted picture.png` for a picture of the screen or of a browser. A taken name gets a number, and Undo removes the file. Paste as a file, in the list of all commands (Ctrl+P), does the same. Copy the contents of the files, also there, puts the text of the selected files on the clipboard, up to 10 MB, with a line with the name above each when there are more than one. A PNG, JPEG, GIF, WebP or BMP goes there as a picture, one at a time.
- Change the date…, in the list of all commands (Ctrl+P), sets when the selected files and folders were modified, typed as `2026-12-31 18:30`. Undo brings the old dates back, except for a file that has changed since.
- Make a link, in the list of all commands (Ctrl+P), puts a symbolic link beside each selected file or folder, such as `Report link.pdf`. Windows allows that only in Developer Mode or for an administrator, and Oryn says so. Show what the link leads to, in the menu of a link, goes to that file or folder.
- Extract here, in the menu of an archive, puts what is in it into a new folder beside it. It takes ZIP, 7z, TAR, TAR.GZ, TAR.BZ2, TAR.XZ and TAR.ZST, one or several at once. Nothing is written outside the new folder: an item whose name or link leads out of it is left out and named, and so are devices and pipes. An archive that is damaged, or unpacks to far more than its size, is refused. Files from a downloaded archive keep the mark that they come from the internet, on macOS and Windows. A ZIP with a password asks for it, and a 7z with a password cannot be extracted.
- Compress, in the menu of the files, makes a ZIP of them. Compress as… asks for the name, for ZIP, TAR.GZ, TAR.XZ or TAR.ZST, and for Fast, Normal or Smallest. A name that is taken gets a number.
- Compress with password…, in the same menu, makes a ZIP that is locked with AES-256. The password is typed twice, and without it nobody can open the files, but their names can be seen. Oryn, 7-Zip and similar programs open such a ZIP. What comes with Windows and macOS may not.
- A ZIP with a password, from Oryn or another program, asks for it once when it is opened or extracted, with AES as well as with the older ZipCrypto. A file in it that has another password is asked for by name. Oryn keeps the password in memory only while the archive is open, and never saves it. When you leave the archive, the password is forgotten, and the copies of its files that were opened in other programs are deleted. If Oryn ends unexpectedly, they go at the next start.
- Encrypt…, in the menu of the files, makes an encrypted copy of each file beside it, in the [age](https://age-encryption.org) format: `plan.txt` gives `plan.txt.age`, and a folder is packed first and gives `Photos.tar.age`. It takes a passphrase, typed twice, or public keys of age or SSH, also from a file such as `id_ed25519.pub`. New key… under Public keys makes a key in a folder that you choose: `age-key.txt` is the private key, which you keep safe and have a copy of, and `age-key.pub` is the public one, which you can give to others. Such a key starts with `age1pq1` and joins X25519 with ML-KEM-768, so files for it are also safe from quantum computers as far as is known today; the other side needs age 1.3 or newer. Older keys (`age1…` and SSH) still work, but Oryn first says that a quantum computer may break them one day. The two sorts cannot be used together in one file. A passphrase is not affected. Oryn does not keep the passphrase, and without it nobody can open the files. The originals stay, so delete them yourself if only the encrypted copy should be left.
- Decrypt…, in the menu of `.age` files, or Enter on one of them, asks for the passphrase, or for the file with the private key of age or SSH, whichever the file needs. SSH keys that have a passphrase of their own cannot be used. The key is tried on the first file before anything is written. The decrypted file is put beside the encrypted one, which stays, and keeps the mark that it comes from the internet. Files from the age program and from Oryn 0.0.22 open too.
- A wrong key, a damaged file, a full disk or Stop leaves nothing half made, whether files are encrypted or decrypted. On macOS and Linux only you can read the new files.
- Both run in the background and can be stopped. What is stopped or fails, for example because the disk is full, leaves nothing half made.
- Split into parts…, in the menu of a file, cuts it into parts of 10 MB, 100 MB, 700 MB, the most that a FAT32 disk takes, or another size such as 1.5 GB. The parts `name.001`, `name.002` and so on go beside the file, with a checksum in `name.sha256` that `sha256sum -c` reads too. At most 9,999 parts are made, and a name that is taken stops it before anything is written.
- Join the parts, in the menu of the first part, puts them together again and compares the result with the checksum in `name.sha256`. When it does not match, or a part between two others is missing, nothing is kept. Without that file the parts are joined as they are, and Oryn says that there was no checksum. A name that is taken gets a number. The original and the parts stay, and Undo takes away what was made.
- Resize and convert…, in the menu of PNG, JPEG, WebP, GIF and BMP pictures, fits them into a largest size such as 1920 or 1920×1080, makes PNG, JPEG or WebP of them, or both. They keep their shape and never grow, and a photo that was turned stands upright.
- The place and the camera data are removed unless you turn that off. The new pictures go beside the originals. With Replace the originals they take their place, and the originals go to the Trash. Undo takes all of it back.
- WebP is saved without loss, a GIF gives its first picture, and a picture of more than 32,768 pixels a side or 512 MB of pixels is refused. What cannot be read is named, and the others go on.
- Shift+Delete deletes files for good. Oryn asks first, as nothing brings them back, and the keyboard starts on Cancel, so Enter alone deletes nothing. A link goes without what it leads to.
- Compare files, in the menu of a file, says whether two files are the same, and opens them in another program when they differ. See [below](#comparing-two-files).
- Ctrl+Z takes back each of these: copy, move, rename, new folder, extract, compress, encrypt, decrypt and Trash.
- A name that is taken is never replaced without asking, and a replaced file goes to the Trash.
- When something cannot be done with some of the files, the row at the bottom names the first of them and why. Show all lists each one with its reason. Try again copies or moves only those that failed.
- Work on files runs in the background and can be stopped. Pause holds it until Continue, and lets other copies on the same disk go first. Oryn asks first when you quit while it still works on files.
- On Windows and Linux the small files of a folder are copied several at a time where both disks are SSDs or on the network. A copy is done when the system has all of it, which may write it to the disk a little later, so let the system eject a USB stick before you pull it out. When files are moved to another disk, Oryn waits until they are on it before it removes the originals.
- Small work does not wait for a large copy: folders are made, files are renamed, moved on the same disk, deleted and put in the Trash while the copy goes on. Only work on the same files and folders waits for it. Copies that share a disk go one after the other, and those between other disks go at the same time. The row at the bottom shows the oldest one and how many more there are, and Pause and Stop are for the one that it shows. Show all lists all of them, also those that wait, and each can be paused or stopped there.
- Check copies in Settings reads each copy again from the disk and compares it with the original, byte by byte. A copy that differs is removed, the file that it was to replace comes back, and a file that is moved to another disk stays where it was. It is off at first, as a copy takes about twice as long. The dialog of F5 and F6 has Compare the copies with the originals for that one copy or move, set as in Settings when it opens. It is not there for files in an archive, as there is no original on the disk to compare with.
- Copy speed in Settings holds all copies to another disk or a server to 1, 5, 10, 25, 50 or 100 MB per second together. A change counts at once, also for a copy that runs. Copies on the same disk go as fast as they can.
- Ctrl+Z takes back the last thing that is done. While a copy that you started after it goes on, Oryn says so and changes nothing.

## The terminal

Ctrl+` or F9, or Terminal in the row at the bottom, opens a terminal under the files and closes it again. On a Mac the key is Ctrl+` too. Your own shell runs in it: the one that `$SHELL` names on macOS and Linux, and PowerShell on Windows.

- It starts in the folder of the active pane, and goes along when you open another folder or go to the other pane. Oryn types the `cd` for that, but only while the shell waits for a command and you have not begun to type one. While a program runs, the shell stays where it is, also when the program has ended; it goes along with the next folder that you open.
- bash, zsh, fish, ksh and PowerShell go along. Another shell works too, but stays in its folder. So does `dash`, and so does any shell for a folder whose name has a character that would press a key. For the results of a search, for tags and for what is in an archive the shell stays too.
- All keys go to the shell while it has the keyboard, also F9 while a program runs in it. A click on the files takes the keyboard back, and so does Ctrl+Tab. Ctrl+` closes the terminal, also while a program runs in it. Both keys that open it can be changed in [Keyboard shortcuts](#commands-and-keys).
- Ctrl+Shift+C copies what is selected and Ctrl+Shift+V pastes; on a Mac Cmd+C and Cmd+V. A shell that knows it, such as bash, zsh or fish, does not run several pasted lines before you press Enter.
- What runs goes on while the terminal is closed. When the shell ends, for example with `exit`, the terminal closes, and the next one starts anew. Quitting and closing the window ask first while a program runs in it, and a restart for an update waits.
- On Windows it needs Windows 10 version 1809 or newer, as Oryn itself does now.
- There is one terminal for the window, and none on a server.

## Servers

Ctrl+L takes the address of a server too, and shows its folders. So far you can only look at them.

- `sftp://`, `ftps://` and `ftp://` work, as in `sftp://name@server:2222/srv/www`. Without a name it is the one you have on this computer, or `anonymous` for `ftp://`, without a port the usual one, and without a folder the one that you start in. `~/` after the server is that folder too, as in `sftp://server/~/www`. A `..` cannot lead out of it, as Oryn does not know yet where it is. An IPv6 address stands in brackets: `sftp://[::1]`. `%20` and the like are read as in a web address, and an `@` in the name of a folder is `%40`. A server whose name has letters of other languages is written in its `xn--` form. A path that begins with `/` or `~` is always one on this computer.
- Tabs, two panes, back and forward, sorting, the buttons for one type, the search field, typing a name, selecting by a pattern, hidden files, the list and the grid work as in any folder. [Columns](#columns) are shown as a list there, so that Oryn reads no other folder of the server. The path begins with the server. The row at the bottom says how many files are left out because nothing can be done with their names.
- Copy the path copies the address, as in `sftp://name@server/srv/www`, never with a password, and the lists of Back and Forward show it. Reopen closed tab asks the server for the folder again. A tab that was pinned on this computer can go to a server and keeps its pinned folder.
- While a server is slow you can go on working. Esc in the path or the files, or Cancel in the row at the bottom, gives up at once. In the search Esc only leaves the search. An address that you type over the results of a search opens in another tab, which goes again if you leave it without a folder. If the folder does not open after you have gone on to something else, the tab stays, and the row at the bottom says why.
- Before Oryn trusts an SFTP server that it does not know, it shows the fingerprint of the key, to compare with the one from whoever runs the server. A key that you trust goes into `~/.ssh/known_hosts`, which `ssh` reads too. If the key is another one than before, or must not be used any more, Oryn says where that is written and does not connect.
- A question about a server opens only while its tab is in front and you type nowhere else, and not within a second of a letter that you type in the files. Until then the row at the bottom says that it waits, or nothing while its pane is hidden. One answer goes for all tabs that wait for the same server.
- An FTPS server needs a certificate of a public authority. Oryn brings the list of them along, so authorities that were added to this computer, as in a company, do not count, and neither does a certificate that the server made itself.
- For SFTP Oryn tries the keys of the SSH agent, then `id_ed25519`, `id_ecdsa` and `id_rsa` in `~/.ssh`, and asks for a password only after that. It may ask for the passphrase of such a key, and goes on without the key if you leave the field empty. The password also answers a server that asks for it with a question of its own. Servers that ask for a code besides do not work yet.
- FTP sends the password and all files unencrypted. Oryn says so and asks before it sends a password.
- A password or a passphrase is kept in memory until Oryn quits, and never on the disk. An address that may have a password in it is not taken, and the field is emptied.
- When a server has closed a connection that was not used for a while, Oryn connects once more. When a connection is lost while a folder is read, Oryn says so; open the folder again to connect again. The key of the server is checked each time. Read again in the menu of the folder, or a click on the folder in the path, reads it anew, as Oryn does not notice changes on a server.
- Opening files and archives, other programs and the text editor, extracting, compressing and encrypting, splitting and joining, Quick View, pictures and their sizes, copying, dragging, the shelf, renaming, duplicating, links, dates, New folder, New file, deleting, Properties, comparing files, comparing and syncing folders, browsing both panes together, replacing text, checksums, duplicates, empty folders, disk space, the sizes of folders, Git, tags, your own commands, searching in all folders below and listing their files, a view of its own, pinning the tab, and the Favourites do not work there yet. Oryn says so.
- No folder on a server is saved: Recent does not list it, its tabs are not there after a restart, and Oryn does not open it at the next start.
- [The terminal](#the-terminal) is one on this computer, so it does not open for a folder on a server. One that is open stays in its folder when you go to a server, and a question about the server waits while you type in it.
- All commands (Ctrl+P) takes paths of this computer only. Type the address of a server with Ctrl+L.

## Quick View

F3 or Ctrl+Y, or Quick View in the menu of a file, shows what is in the selected file without opening it. The same key or Escape closes it.

- The arrows go to the next file and to the one before, and select it. When several files are selected, they go through these, which stay selected.
- Text and code have line numbers, and code has colours. Oryn finds out the encoding of a text by itself: UTF-8, UTF-16 or an older one such as Windows-1251.
- E or the Edit button turns a text, code or the source of a Markdown page into a field to write in. Ctrl+S, or Cmd+S on a Mac, saves it, and Escape or Done ends it. Closing Quick View or the window with changes that are not saved asks first. The encoding and the line ends stay as they were, and a letter that the encoding does not have is named instead of written wrong. When another program changed the file in the meantime, Oryn asks before it replaces that. A save that fails, on a full disk for example, leaves the old file as it was. Only a text that is shown whole can be edited, up to 1 MB or 131 KB of a Markdown page, and not in an archive.
- Pictures are fitted to the window and never enlarged. Their width and height in pixels stand at the top.
- Markdown is shown as a page. Ctrl+R or R shows its source, and the page again. HTML in it is shown as it is written.
- A PDF is shown page by page, and only the pages near the view are drawn. The line at the bottom says which page it is.
- Word, PowerPoint, OpenDocument and RTF documents show their text, without pictures and layout. Excel and OpenDocument sheets are shown as tables, with a button for each sheet: up to 24 sheets of 2,000 rows and 64 columns.
- Sound plays in the panel: MP3, WAV, FLAC, OGG and M4A. The button or Space plays and stops it, and the slider or Shift+Left and Shift+Right go to another place. It never starts by itself, and ends when Quick View closes or goes to another file.
- A video shows one picture of it, its length and its size in pixels. The button or Space opens it in its own app. On Linux the picture comes from `ffmpegthumbnailer` or `totem-video-thumbnailer`, or from those that the file manager of the desktop has kept.
- PDFs, documents, sound and the facts of videos are read by a separate process that may use up to 2 GB of memory and has 20 seconds. A file that is damaged, or made to do harm, ends only this process, and Quick View says why the file is not shown.
- Tab shows the bytes of any file, and goes back. A file that is none of these starts with its bytes.
- Of a long file only the beginning is shown, and a line at the bottom says how much: 1 MB of a text, 131 KB of a Markdown page and 262 KB of bytes.
- A file that changes while it is shown is read again. When it goes, Quick View says so.
- In the results of a search it works as in a folder. A file that changes there is read again only when it is opened again or when the arrows come back to it.
- A file that is only in the cloud is not downloaded for this. Ctrl+O opens a file in its default app, which downloads it.

## Comparing two files

Compare files is in the menu when two files are selected in one pane, or one file in each of two panes that are on the screen. When two files are selected in the active pane, those are the ones, whatever is selected beside it. For two folders there is [Compare folders](#comparing-and-syncing-folders).

Oryn first checks whether the files have the same content, whatever their names and dates. This runs in the background and changes nothing. It cannot be stopped, but ends when you quit Oryn. If they are the same, the row at the bottom says so and nothing opens. If they differ, both open in the program for that, the file of the left pane first, or the upper one of two in one pane. That program goes on when Oryn quits.

Compare files with in Settings has the programs that Oryn finds: Meld, KDiff3, Beyond Compare, VS Code, and on a Mac FileMerge, which comes with Xcode. Automatic takes the first of them in this order and says which one that is. Own command takes a command such as `mydiff --wait`, with quotes around what has spaces in it, and the two files come at its end. No shell reads it, so `~`, `$HOME` and `|` have no meaning there, and on Windows it cannot be a `.cmd` or `.bat` file. Without a program Oryn still says whether the files differ.

Oryn looks in the folders for applications and in those of `PATH`, and on a Mac in those of Homebrew too. It finds FileMerge only when Xcode is the one that `xcode-select -p` shows. A program from Flatpak is not found, but works as an own command, such as `flatpak run org.gnome.meld`.

## Properties

Alt+Enter, or Properties at the end of the menu of the files, shows the kind, size and place of the selected files, and when a single one was created and last changed. On a Mac the key is Cmd+I.

- The size of a folder is that of all files in it. It is counted in the background, one selected folder after the other. What cannot be read is not in it, and neither is another disk that is mounted in the folder. Oryn says so.
- Several files are shown together, with the size of all of them.
- A link shows what it leads to, and whether that is there. Its target is not counted.
- On macOS and Linux you can tick read, write and execute for the owner, the group and others, or type the octal value, such as 644. Setuid, setgid and sticky are shown and stay as they are.
- Apply to the contents changes all that is in a folder too. The folders in it get the same permissions. A file in it never gains execute, and links stay as they are.
- On Windows you can tick Read-only and Hidden. Read-only on a folder does not protect what is in it.
- With several files, a box with a dash stands for what only some of them have. It stays so for each file until you press it.
- The change is made in the background and can be stopped. Ctrl+Z does not take it back. Access control lists, the owner and the group cannot be changed here.

## Tags

Tags… in the menu of the files opens a small panel with every tag and its colour. A tick stands at a tag that all selected files have, and a dash at one that only some of them have. A click gives the tag to all of them, or takes it away when all have it. The panel stays open for the next tag; Escape or a click beside it closes it.

- A file shows the colours of its tags after its name. The grid has room for four of them.
- Tags in the sidebar has the tags that some file has. A click on one lists all files with it, from every folder, and says of each where it is, in a column Where as for the results of a search. Files that are gone are left out, and hidden ones follow the same rule as in a folder.
- In such a list a file can do what it can in its own folder. Nothing can be pasted or dropped into the list itself.
- A file keeps its tags when Oryn renames or moves it, and so does all that is in a folder. Ctrl+Z brings them back with it, and also those of a file that was replaced. A copy starts without tags, and one that replaces a file has the tags of that file. When another program moves a file, its tags stay behind.
- Tags are saved in the same `tags.json` and `tag_defs.json` as before, so those that you gave in the old window are still there. Each change reads the file again first, so two open windows keep the changes of both. If the tags cannot be saved, Oryn says so.
- Edit tags…, at the bottom of the panel and in the list of Ctrl+P, lists all tags with how many files have each. There a tag is made, gets another name or one of twelve colours, or is deleted. The menu of a tag in the sidebar does the last two for that one.
- A tag with another name stays on its files, and an open list of its files goes along. Deleting a tag that files have asks first and says how many lose it; the files themselves stay. There can be up to 30 tags, and two cannot differ only in capital letters.
- There are no tags on servers yet. The tags of Finder are others.

## Checksums

Checksums… in the menu of files, or Ctrl+Shift+K (Cmd+Shift+K on macOS), reads the selected files, and all files in selected folders.

- One file shows its SHA-256, SHA-512 and BLAKE3 together. For more files, choose one of the three.
- SHA-1 and MD5 are there only when you turn them on, as they are not secure.
- Paste a checksum, and Oryn says whether one of those shown is the same.
- Create checksum file writes the shown kind into the open folder, in the form that `sha256sum -c` and its relatives read. It never replaces a file, and Undo takes it away.
- Checksums… on a checksum file checks every file it lists: right, changed or missing. What is wrong comes first. Lines that lead out of the folder are not followed. Oryn knows a checksum file by its name: `SHA256SUMS`, `checksums.txt`, or an ending such as `.sha256`, `.sha512`, `.b3`, `.sha1` or `.md5`.

## Duplicates and empty folders

Both are in the menu of the open folder, and look in it and in all folders below. Hidden files and folders are looked at only while they are shown, but a hidden file always keeps its folder from being empty. Folders of version control, such as `.git`, are left out, and on macOS so are packages, such as apps and photo libraries. The search goes on in the background, and ends when you close its dialog.

- Find duplicates…, or Ctrl+Shift+U (Cmd+Shift+U on macOS), lists the files whose whole contents are the same, in groups, with the room that can be freed. Tick files one by one, or all but the oldest or the newest of each group. One file of each group always stays.
- Find empty folders… lists the folders with nothing in them, or with only empty folders. Files that the system makes by itself, `.DS_Store`, `Thumbs.db` and `desktop.ini`, do not count, and go to the Trash with their folder.
- What you ticked goes to the Trash, and one Undo brings all of it back. Right before each file goes, Oryn looks again: a file that changed since stays, and so does one whose last copy changed or is gone.
- Hard links to one file are no duplicates, as they take no room of their own. Links are not followed, other disks are left out, and files that are only in the cloud are not downloaded. How many items could not be read is shown.

## The Trash

Trash in the sidebar, or Recycle Bin on Windows, shows what is in it, the newest first: each file and folder with the place it came from, when it was deleted, and its size. Show the Trash, in the list of all commands (Ctrl+P), does the same, and Settings can take it out of the sidebar.

- Tick what you want back and press Restore. Each file goes to its old place, and a folder that is gone by then is made again. When something else has the name by now, Oryn asks whether to replace it, keep both or skip the file, and what is replaced goes to the Trash. Two files that were in the same place both come back, the later one with a number. Undo puts all of it in the Trash again.
- Delete permanently… deletes what is ticked, and Empty the Trash… all that is listed. Both ask first, as nothing brings the files back, and the keyboard starts on Cancel, so Enter alone deletes nothing.
- Right before each file, Oryn looks at it again, and leaves it alone when it is not the one that was listed.
- The Trash of other disks is shown too, but not that of servers.
- macOS does not tell where a file came from that another app put in the Trash, so Oryn cannot restore it, and says so. It also shows other apps nothing of the Trash until they get Full Disk Access in System Settings. Without it Oryn lists only what it put there itself.

## Replacing text in files

Replace text…, in the menu of the open folder or with Ctrl+Shift+H (Cmd+Shift+H on macOS), looks for a text in the files of the folder and of all below it, and puts another one in its place. Search lists every place with its line before and after. Nothing is written until you press Replace.

- Each place and each file has a tick, and only what is ticked is replaced.
- Names of the files takes names or patterns with spaces between them, such as `*.txt *.md`. Without any, all files are searched.
- Match case tells `Oryn` from `oryn`. Regular expression reads the text as one, `^` and `$` stand for the ends of a line, and `$1` in the new text is what the first group found.
- The encoding of each file, its mark and its line ends stay as they were, and so do its tags, its rights and its other names (hard links). A letter that the encoding of a file does not have is named, and that file is left alone.
- A file that changed after the search is left alone too, and the row at the bottom says so. One Undo puts back the old text of all files, except of those that have changed again.
- Files over 20 MB and those that are no text are left out, and so are links, folders such as `.git`, files that are only in the cloud, and hidden files while they are not shown. A file that is read-only is listed with the reason.
- A search ends after about 10,000 places and says that there are more. Replace these, then search again.

## Comparing and syncing folders

Compare folders…, in the menu of the open folder or with Ctrl+Shift+D (Cmd+Shift+D on macOS), compares two folders and all folders below them. It starts with the folders of the two panes, or with the open folder on the left when there is one pane. Each side has a field for its path and Choose…, which opens the folder dialog of the system. After a change, Oryn compares again. It lists what is only on one side, what is newer on one side and what is different. Nothing changes until you press Sync.

- Size and date is quick: two files are the same when their sizes are equal and their dates are at most two seconds apart, as some disks keep dates no closer than that. Contents reads both files to the end.
- To the right, To the left and Both ways choose where the files go. Each row then says what will happen to it, and has a tick. Both ways copies what one side does not have and puts the newer file over the older one. Files whose dates do not say which is newer stay as they are.
- A file that would replace a newer one, or one where the dates do not say which is newer, is not ticked at first. Tick it yourself if you want it.
- Make it like the left, or like the right, makes one folder exactly like the other: extra files go to the Trash, and newer ones are replaced too. It is off at first, and it ticks all rows.
- What is replaced goes to the Trash as well, and one Undo takes back the whole sync. Right before each file, Oryn looks at both sides again, and at all that is in a folder, and leaves alone what has changed since.
- Compare, beside a file that is on both sides, shows how the two differ, as in [Comparing two files](#comparing-two-files).
- Hidden files count too, but `.DS_Store`, `Thumbs.db` and `desktop.ini` do not. When you compare whole disks, their trash and the folders of the system on them are left out. Links are not followed. What cannot be read on one side is left out on both, and the dialog says how many items that were. A folder cannot be compared with itself or with a folder in it.

## Disk space and folder sizes

Disk space…, in the menu of the open folder or with Ctrl+Shift+S (Cmd+Shift+S on macOS), lists the folders and files in it, the largest first, each with its share of the whole. Above them stand the size of the folder and the free room of the disk.

- A click on a folder goes into it, and the arrow at the top leads back. Open this folder closes the dialog and shows the folder in the window. A click on a file shows it in its folder.
- Count folder sizes, in the same menu, fills in the sizes of the folders in the list, one after the other. Sorting by size then puts the folders in order too. Stop counting folder sizes ends it, and so does leaving the folder.
- Always count folder sizes in Settings does it in every list. It is off at first, and is the same choice as in the old window.
- A size is the length of all files in the folder, hidden ones too. Links are not followed. A file with several hard links counts once in each folder, and once in the whole, but on Windows each of them counts.
- Another disk that is mounted in the folder is not counted, and Disk space says so. `≥` before a size means that not all of it could be read.
- A size in the list is counted again when the folder itself changes, but not when something changes deeper in it. Count folder sizes brings all of them up to date.

## Git

In a folder that belongs to a Git repository, a letter after the name of a file or a folder says what Git knows of it, and the row at the bottom has the branch.

- `M` is changed, `A` is added, `?` is not tracked yet, `D` is deleted and `!` is a conflict. A folder has the letter of what is in it, as far below as it may be. What is ignored has none.
- `↑` and `↓` after the branch count the commits to push and to pull, as of the last time that Git fetched. Without a branch, the row has the short name of the commit.
- Oryn looks again when the open folder changes, or when Git changes its own files, as after a commit in the terminal. A change deeper in the folder shows the next time.
- To look, Oryn runs the `git` that is installed. It takes no locks, never goes to the network, and runs no program that a repository names in its settings. Without Git there are no letters.
- It goes on in the background. When one look at a folder takes more than five seconds, Oryn does not look again while the folder stays open.

Git…, in the menu of the open folder or with Ctrl+Shift+G (Cmd+Shift+G on macOS), lists all changed files of the repository. A click on a file shows what has changed in it since the last commit.

- A tick puts a file into the next commit, and All files does it for all. A file that changed again after its tick has a line in the box: only what it was then goes into the commit, until you tick it again.
- Write what you changed and press Commit. When a hook refuses it, its words stand in place of the changes, and your message stays.
- The arrow beside a file discards its changes since it was ticked, or since the last commit. Nothing brings them back, so Oryn asks first. A file that Git does not know yet goes to the Trash instead, with Undo.
- The button with the branch lists the 30 branches with the newest commits, and New branch… makes one from here. When a change of the branch would write over your changes, Git refuses and nothing happens.
- Pull takes the new commits when they go on from yours. When both sides have new ones, Git says so and nothing changes. Push sends yours, and tells Git where a new branch belongs. It never forces.
- For passwords and keys, Git asks the programs that it is set up with. Oryn has no field for them.
- Conflicts are shown but not solved here, and there is no commit while there are any.
- Staging, committing, pulling and pushing work as in the terminal, so they run the hooks and filters that the repository is set up with. Do that only in repositories that you trust.
- At most 10,000 files are listed, and the first 5,000 lines of a change.

History of the file…, in the menu of one file or with Ctrl+Shift+L (Cmd+Shift+L on macOS), lists the commits that changed the file, the newest first. A click on one shows what it changed. What is not committed yet stands above them.

- A file that was renamed is followed to its old name.
- Who wrote each line shows the author and the date beside the lines as they are now. A click on a line shows the commit it comes from.
- The window only reads. It lists at most 1,000 commits and the first 10,000 lines.

## Updates

Oryn looks for a newer release on GitHub when it starts, and every four hours while it is open. If GitHub can't be reached, it tries again after five minutes. When there is one, Update to its version stands at the bottom of the window. Click it and go on working: Oryn downloads the build for your system, checks the two signatures of the release and its SHA-256 checksums, and puts it in place. Then click Restart to update. On macOS it replaces the whole Oryn.app and checks its code signature first. Copies installed by a package manager, such as the `.deb`, are updated from the package manager instead, and the button opens the release page.

Look for updates in Settings turns the check off and on. Off works at once: Oryn looks no more, and an update that it only offers goes away. One that you have already clicked goes on. If it fails, Oryn says why, and does not offer it again while the check is off. On looks right away. If you had turned the check off in the old window, it is still off. The choice is saved in the same `settings.json`, where the other values stay as they are. If that file can't be read or is damaged, Oryn leaves it alone, the switch goes back, and Settings says why. Another Oryn that is open at the time keeps its own choice until it starts again. When the environment variable `ORYN_NO_UPDATE_CHECK` is set, there is no check at all, and Settings says so in place of the switch.

## Not there yet

Oryn had another window up to 0.0.22. The new one does not have these parts of it yet: changing files on servers (SFTP, FTPS and FTP), saved servers, and some tools.

Your settings, tags, favourites and saved servers stay on the disk.
