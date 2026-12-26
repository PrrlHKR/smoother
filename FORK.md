# About this fork

Smoother is a fork of [fursonek/smooth](https://github.com/fursonek/smooth) with a Windows 7 style Start button and menu, and a bar that can be arranged.

## What is different

Everything is under *Settings → Bar*.

| Setting | Choices |
|---|---|
| Alignment | on the left, centered, on the right, or spread out evenly |
| Start button | a glass orb like the one in Windows 7, or the mark of the program |
| Start menu | classic (two columns, *All programs*, search at the bottom), or the original tiles |
| Folders open to the side | point at Documents, This PC and the others to look into them, as deep as you like; *All programs* can do the same |
| Divider | pinned apps first, then a line, then the others that are open; can be switched off |
| Magnification | how much the apps grow under the pointer, as a slider in the settings |
| Space for the islands | maximized windows end where the islands begin, at all four edges, with a gap to choose for each |
| rustyfiles as File Explorer | if rustyfiles is installed, its windows share the File Explorer icon, which opens it, and so does Win+E; can be switched off |
| Snap points | while an island or a size handle is dragged, the places it can snap to are outlined |
| Lock islands | in the menu of the bar and in the settings: islands then only move with "Move islands" |
| Apps, style | an island like the others, a glass shelf that mirrors larger icons like the Dock of older Macs, or a flat modern dock |
| Places | every island can be dragged to any edge of the screen; at the sides it stands upright; two ready-made layouts |
| Move islands | from any island's right-click menu or Settings → Bar: every island gets a handle and a cross; ends with *Done* or after 30 seconds without a change |
| Sizes | pull the small bar at the end of an island while moving islands: it snaps between small, medium and full |
| Islands of a screen | the same on every screen, or an own set for one of them; Settings shows a small picture of where they are |
| AI limits | readings of the Claude app that are too old are left out instead of shown as nothing used |
| Open apps | on each screen only its own (our default), all on the main one, or all everywhere |
| Screen | with several screens, each has its own choice of islands |

- Start is an island of its own. It stands in the left corner while it is first in the row. Drag it anywhere else along the bar, and back.
- Every island can be dragged, including the pill.
- Right-click Start for its settings.
- `Shift`+click on Start, or `Shift`+`Win` with `Shift` first, opens the Start menu of Windows.
- The classic menu always opens above the Start button.
- Programs with a jump list have an arrow. It shows what is pinned, recent files and tasks in place of the folders on the right; `Esc` goes back.
  Right-click an entry to pin, unpin or remove it. That changes the list Windows keeps, so its own taskbar shows the same.
  *Settings → Start and search → Show recent files* also decides whether recent files appear there.
- `Win`+`E` in full-screen games opens the default file manager instead of always File Explorer.
- The built-in updater looks for releases of this fork. Otherwise *Update now* would replace this version with the original.

The classic menu is new Rust code modeled on the Windows 7 style of [Open-Shell](https://github.com/Open-Shell/Open-Shell-Menu). It contains none of
Open-Shell's code, so changes there cannot be merged; they have to be rebuilt here. Not covered yet: the one-column and two-column classic styles, skins, drag and drop, and most of its settings.

## The name

Only what people see is called Smoother: the name in the program, its folders, the repository. The code still says Smooth, and so do the
texts in `crates/core/src/lang`; `tr` puts the new name in. That keeps merges easy. The file is still `smooth.exe`.

## Running the latest code

`run-latest.ps1` builds this folder, installs the result for the current user, and starts it in place of the copy that is running.

## Getting updates from the original

`main` follows the original and has no changes of ours. Our work is on `movable-start-and-bar-alignment`.

```
git fetch upstream
git switch main
git merge --ff-only upstream/main
git push origin main
git switch movable-start-and-bar-alignment
git merge main
cargo test --workspace
```

If the merge reports conflicts, they will most likely be in `crates/shell/src/layout.rs`, `crates/shell/src/views/bar.rs` or the language files.
In a fresh clone, run `git remote add upstream https://github.com/fursonek/smooth` first.

If Cargo says `LNK1104: cannot open file`, the folder is too deep for the linker. Set `CARGO_TARGET_DIR` to a short path.
