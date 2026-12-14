# 017 · Rename and delete files from the Files and Git panels

Goal: rename and delete files (and folders in the Files tree) from the Files panel and the Git panel.
Delete moves the item to the macOS Trash, after a confirm. Open tabs follow a rename and keep their
unsaved edits and undo history. Tabs close on a delete.

## Decisions (approved)

- **Delete moves to the macOS Trash, as VS Code does.** It is not permanent.
  - It uses `NSFileManager trashItemAtURL:resultingItemURL:error:` through `objc2-foundation`, which is
    already a dependency with `NSFileManager`, `NSURL` and `NSError` in its default features, so no new
    crate is added.
  - Finder's "Put Back" won't work for these items, which is accepted. You can still drag them out of the
    Trash.
  - The label is **"Delete"**. The confirm says the item can be restored from the Trash.
  - There is no separate permanent-delete action.
- **Rename keeps the editor buffer.** The same Monaco model instance moves to the new path, so its text,
  dirty flag and undo stack survive. Nothing is saved first (see "Model remap").
- **Rename UI:** reuse `NewPathDialog` (`src/components/SpaceDialog.tsx`) with an optional `rename`
  prop, so there is no new component.
- **Root guard (kept simple):** both commands take the caller's `root` (Files: `space.dir`,
  Git: `r.path`).
  - `root` and the item's *parent* are resolved with `canonicalize`. The parent must be inside root, and
    the final name is joined back without resolving it, so a symlink is removed as a link and its target
    is untouched.
  - The command refuses root itself and anything with a `.git` component.
  - Rename takes a bare `name`, so the target is always a sibling of the source.
- **No overwrite:** rename refuses when the target exists, unless the target is the same inode as the
  source. That is a case-only rename (`foo` → `Foo`) on case-insensitive APFS.
- **Hidden actions:** the Files root row and nested-space folders (`spaceDirs.has(e.path)`) get no
  Rename or Delete. Git rows with status `D` and folder rows (`f.path` ends in `/`) get none either.
- Docs: `DESIGN.md` and `PRODUCT.md` do not describe row actions, so they need no follow-up.

## Model remap (how the buffer survives a rename)

Today `src/lib/monaco.ts` finds a model by `monaco.editor.getModel(Uri.file(path))`. The last-saved
version lives in `saved: Map<path, versionId>` and the dirty flag in `store.dirty[path]`. The
`onDidChangeContent` closure captures `path`. Tab ids are `file:${path}`, and `FileView` is keyed by
`current.path` (`MainTabs.tsx:45`), so a path change remounts the editor, which calls
`openModel(newPath)`. A Monaco model's URI cannot change, so the model keeps its old URI and the
lookup moves instead:

- `models = new Map<string, ITextModel>()`: current path → model. This becomes the only lookup:
  `modelFor = (p) => models.get(p) ?? null`.
- `at = new WeakMap<ITextModel, string>()`: model → current path. `onDidChangeContent` calls
  `setDirty(at.get(model)!, …)` instead of using the captured `path`.
- `saved` is keyed by the model (`WeakMap<ITextModel, number>`), so a rename does not need to move it.
- `openModel(path)` creates the model with `languageFor(path)`. If `getModel(uri(path))` is already taken
  (a renamed model still holds that URI), it creates the new one at
  `uri(path).with({ fragment: crypto.randomUUID() })`.
- `renameModels(from, to)`: for every key in `models` where `isUnder(key, from)`:
  `next = to + key.slice(from.length)`, move the map entry, `at.set(m, next)`,
  `monaco.editor.setModelLanguage(m, languageFor(next))`, and move `store.dirty[key]` to `dirty[next]`
  in one `setState`. It covers the folder prefix, and it covers models with no tab.
- `// ponytail: renamed models keep their old URI; the TS language service sees the old filename until the tab is reopened.`
- Cursor and scroll reset on rename, because `viewStates` in `Editors.tsx` is keyed by path. The undo
  stack is in the model and survives.

**Order against the fs watcher:**
- Nothing on the `fs-changed` path closes tabs. `handleFsChange` only calls `reloadIfClean`,
  `refreshStatus` and the FileTree directory reloads.
- `reloadIfClean(old)` is a no-op either way. Before the remap the read of the old path fails, which
  returns null. After the remap no model sits under the old path.
- `reloadIfClean(new)` after the remap finds the moved model. If the model is dirty it does nothing. If
  it is clean, the disk text matches, so it also does nothing.
- To keep this certain anyway, `renamePath` runs `renameModels` and the tab remap synchronously,
  straight after `await api.renamePath(...)`, with no `await` in between and before any re-render.

## Fixed signatures (A and B build against these at the same time)

```rust
// src-tauri/src/fs.rs
fn inside(root: &str, path: &str) -> Result<PathBuf, String>;     // guard, private
#[tauri::command] pub fn rename_path(root: String, path: String, name: String) -> Result<String, String>; // new abs path
#[tauri::command] pub fn delete_path(root: String, path: String) -> Result<(), String>;                   // to Trash; sync like clipboard_paths (Retained<NSError> is not Send)
```
```ts
// src/ipc.ts (in `api`, after createPath)
renamePath: (root: string, path: string, name: string) => invoke<string>("rename_path", { root, path, name }),
deletePath: (root: string, path: string) => invoke("delete_path", { root, path }),

// src/store.ts
| { kind: "renamePath"; root: string; path: string }                                      // dialog union (line 33)
export async function renamePath(root: string, path: string, name: string): Promise<void>; // throws on failure
export async function deletePath(root: string, path: string, dir: boolean): Promise<boolean>; // false = cancelled; throws on failure

// src/lib/monaco.ts (used only by A)
export function renameModels(from: string, to: string): void;
export const languageFor: (path: string) => string;   // moved here from Editors.tsx:184
```

## Work packages

| Pkg | Owner | Files | Waits for |
|---|---|---|---|
| A | `coder` | `src-tauri/src/fs.rs`, `src-tauri/src/lib.rs`, `src/ipc.ts`, `src/store.ts`, `src/lib/monaco.ts`, `src/components/Editors.tsx` | none |
| B | `ui-builder` | `src/components/RightPanel.tsx`, `src/components/GitPanel.tsx`, `src/components/SpaceDialog.tsx`, `src/App.tsx`, `src/styles.css` (expected: no change) | none (type-check passes once A lands) |

Shared files: none. `src/styles.css` has uncommitted local edits, so B should not touch it unless a change
is required.

### A: backend, store, models (`coder`)

1. `fs.rs`: add `inside(root, path)`:
   - `root_c = canonicalize(root)`.
   - `p` must be absolute, `name = p.file_name()`, `parent = canonicalize(p.parent())`.
   - Require `parent.starts_with(&root_c)`.
   - `out = parent.join(name)`. Refuse if `out == root_c` or if any component of
     `out.strip_prefix(&root_c)` is `.git`.
   - Require `out.symlink_metadata()` to be Ok, so the item exists.
   - Errors: `"Outside the project"`, `"Not found"`.
2. `fs.rs`: add `rename_path` (sync):
   - `from = inside(&root, &path)?`.
   - Validate `name`: trimmed, non-empty, no `/`, not `.` or `..`.
   - `to = from.with_file_name(name)`.
   - If `to.symlink_metadata()` is Ok and its `(dev, ino)` (`std::os::unix::fs::MetadataExt`) differs from
     `from`'s, return `Err(format!("\"{name}\" already exists"))`.
   - Call `std::fs::rename` and return `to`.
   - Add `// ponytail: check-then-rename race; renamex_np(RENAME_EXCL) if it matters`.
3. `fs.rs`: add `delete_path` (sync; a Trash move is a rename, so it is fast even for big folders):
   - `p = inside(&root, &path)?`.
   - `#[cfg(target_os = "macos")]`: `NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy())), None)`.
     Map the error through `e.localizedDescription().to_string()`.
   - Non-macOS: `Err("Trash is macOS-only".into())`.
   - `p`'s final component is never resolved, so a symlink goes to the Trash as a link.
4. `lib.rs`: register `fs::rename_path` and `fs::delete_path` after `fs::create_path` (line 165).
5. `ipc.ts`: add the two `api` entries exactly as in the signatures above.
6. `monaco.ts`: build the model remap exactly as in "Model remap":
   - Add `models`, `at` and the `WeakMap` version of `saved`. Rewrite `modelFor`, `openModel`,
     `saveModel`, `disposeModel` and `reloadIfClean` on top of them. `disposeModel` also does
     `models.delete(path)`.
   - Add `renameModels`.
   - Move `languageFor` here from `Editors.tsx:184` and export it. Import `isUnder` from `../store`;
     `monaco.ts` already imports from there.
7. `Editors.tsx`:
   - Import `languageFor` and `modelFor` from `../lib/monaco`, and delete the local `languageFor`.
   - Line 97 becomes `modelFor(path)?.getValue() ?? ""`, because a direct URI lookup misses moved models.
8. `store.ts`: add the `renamePath` member to the `dialog` union at line 33.
9. `store.ts`: add `renamePath(root, path, name)` after `closeTab`:
   - `const to = await api.renamePath(root, path, name)`.
   - Then, synchronously, call `renameModels(path, to)`.
   - Then, in one `updateConfig`, for every view (`c.layout` plus each `c.layout.views[id]`, pattern at
     line 821), retarget each file tab where `isUnder(t.path, path)`: `newPath = to + t.path.slice(path.length)`,
     `t.path = newPath`, `t.id = "file:" + newPath`. If `v.activeTab` was the old id, set it to the new id.
   - Finally run `refreshStatus` for `repoOf(to)` if a repo exists.
10. `store.ts`: add `deletePath(root, path, dir)`:
    - Count `n`, the dirty open paths under `path`.
    - Confirm with `ask(\`Delete "${basename(path)}"?\` + (dir ? " The folder and everything inside it" : " It") + " will move to the Trash, where you can restore it." + (n ? \` Unsaved changes in ${n} open file(s) will be lost.\` : ""), { title: "Delete", kind: "warning", okLabel: "Delete" })`.
      Return false if the user cancels.
    - `await api.deletePath(root, path)`.
    - In one `updateConfig`, `dropTab(v, t.id)` for every file tab under `path`, in every view.
    - Then call `disposeModel` for each of those paths, run `refreshStatus` for the repo, and return true.

### B: UI (`ui-builder`)

1. `SpaceDialog.tsx` `NewPathDialog`: add optional prop `rename?: { root: string; path: string }`.
   - When it is set: the initial name is `basename(rename.path)`, the title is `"Rename"`, the submit label
     is `"Rename"`, and `valid` also requires `clean !== basename(rename.path)`.
   - Submit calls `await renamePath(rename.root, rename.path, clean)` and then `onClose()`.
   - Errors go to `notify`, and the dialog stays open.
   - The caller passes `dir = dirname(path)` and `isDir = false`.
2. `App.tsx` (next to line 185): `{dialog?.kind === "renamePath" && <NewPathDialog dir={dirname(dialog.path)} isDir={false} rename={dialog} onClose={close} />}`.
   - Add `dirname` to the `./store` import on line 3.
   - `SpaceDialog.tsx` needs `renamePath` and `basename` from `../store`.
   - `RightPanel.tsx` and `GitPanel.tsx` need `deletePath`.
3. `RightPanel.tsx` `rowMenu`: when `!spaceDirs.has(e.path)` (this also excludes root), append
   `"-"`, `{ text: "Rename…", action: () => useStore.setState({ dialog: { kind: "renamePath", root, path: e.path } }) }`
   and `{ text: "Delete", action: () => deletePath(root, e.path, e.dir).catch(notify) }`.
   There are no new hover buttons in the Files tree.
4. `GitPanel.tsx` row hover actions (line 256): for `!isDir && fileLetter(f) !== "D"`, with
   `abs = \`${r.path}/${f.path}\``, add:
   - `IconButton icon="edit" title="Rename"`, which opens the `renamePath` dialog with `root: r.path`.
   - `IconButton icon="delete" title="Delete"`, with
     `onClick={stop(() => run("delete", () => deletePath(r.path, abs, false), [r.path]))}`.

## Tests (`tester`)

Rust, in the existing `mod tests` in `fs.rs`, using `tempfile`:
- `inside` refuses `root/../x`, `root/a/../../x`, a relative path, root itself, `root/.git/config`, and a
  path whose parent is a symlink to a directory outside root. It accepts `root/a.txt` and `root/sub/b`.
- `rename_path` onto an existing sibling returns Err, and both files keep their contents.
- `rename_path` with name `../x`, `a/b`, `""` or `..` returns Err.
- `rename_path` of a folder moves its children. The returned path equals `root/newname`.
- Case-only rename `a.txt` → `A.txt` succeeds (skip the test if the tempdir's filesystem is case-sensitive).
- `delete_path` refuses root itself and a path outside root, before anything moves, and both stay intact.
  No unit test moves real files to the Trash.

Manual checks in the dev app (no GUI automation, see memory):
- Rename a **dirty** open file, then rename it back. The text is intact, "• unsaved" still shows, and ⌘Z
  undoes the pre-rename edits. ⌘S writes to the new path, and the old path is not recreated.
- Rename a folder that has two open tabs, one dirty and one in another space's view. Both tabs repoint
  and the dirty one keeps its edits. `/a/foo` must not match `/a/foobar`.
- Rename `x.js` → `x.ts`. The highlighting switches language.
- After renaming `a.txt` → `b.txt`, create a new `a.txt` and open it. It shows the new file's content,
  not the old buffer.
- Rename onto an existing name. The error shows, nothing changes on disk, and the dialog stays open.
- Delete a file that is open in a tab, and a folder that has a dirty open file.
  - The confirm says the item can be restored from the Trash, and for the folder it mentions everything
    inside and the unsaved changes.
  - Every matching tab closes and no stale model remains.
  - Both items appear in the macOS Trash and can be dragged back out intact.
- No Rename or Delete appears on the Files root, on nested-space folders, on Git `D` rows, or on Git
  folder rows.

## Security review (`security`)

- `inside()`: canonicalizing the parent but not the item, symlink handling, `..`, the `.git` refusal, and
  the root-itself refusal.
- **Trash call:** `trashItemAtURL` on a guarded path. Check the NSError mapping, and that a symlink is
  trashed as a link. There is no permanent-delete path anywhere.
- `root` is supplied by the caller, so the guard protects against UI bugs, not against a hostile webview.
  That matches the `fs.rs` header note.
- The race between the exists check and the rename (step A2).

## Out of scope

Permanent delete, Finder "Put Back", Windows/Linux trash, move/drag-and-drop, multi-select, renaming or deleting nested-space folders,
updating diff tabs, terminals whose working folder is under a renamed or deleted folder, folder rows in
the Git panel, and keeping cursor and scroll position across a rename.
