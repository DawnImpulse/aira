//! Files, config persistence, file watching, runner detection.
//! ponytail: no project-root guard on fs commands — `pty_spawn` already gives the
//! webview arbitrary exec, so the real boundary is CSP + never rendering raw HTML.

use crate::{env, git::SKIP_DIRS};
use notify_debouncer_full::notify::{Config, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer_opt, DebounceEventResult, Debouncer, NoCache};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct Entry {
    name: String,
    path: String,
    dir: bool,
}

#[tauri::command]
pub async fn read_dir(path: String) -> Result<Vec<Entry>, String> {
    let mut rd = tokio::fs::read_dir(&path).await.map_err(err)?;
    let mut out = Vec::new();
    while let Some(e) = rd.next_entry().await.map_err(err)? {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == ".DS_Store" {
            continue;
        }
        // metadata() follows symlinks, so a symlinked dir shows as a dir
        let dir = tokio::fs::metadata(e.path()).await.is_ok_and(|m| m.is_dir());
        out.push(Entry { name, path: e.path().to_string_lossy().into_owned(), dir });
    }
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// Text only: refuses binary / non-UTF-8 so saving can never corrupt a file.
#[tauri::command]
pub async fn read_file(path: String) -> Result<String, String> {
    let bytes = tokio::fs::read(&path).await.map_err(err)?;
    if bytes.len() > 10 * 1024 * 1024 {
        return Err("File too large to open (>10MB)".into());
    }
    if bytes[..bytes.len().min(8000)].contains(&0) {
        return Err("binary".into());
    }
    String::from_utf8(bytes).map_err(|_| "binary".into())
}

#[tauri::command]
pub async fn read_file_bytes(path: String) -> Result<tauri::ipc::Response, String> {
    Ok(tauri::ipc::Response::new(tokio::fs::read(&path).await.map_err(err)?))
}

#[tauri::command]
pub async fn write_file(path: String, content: String) -> Result<(), String> {
    tokio::fs::write(&path, content).await.map_err(err)
}

/// New empty file or directory; fails if the path already exists (never overwrites).
#[tauri::command]
pub async fn create_path(path: String, dir: bool) -> Result<(), String> {
    if dir {
        tokio::fs::create_dir(&path).await.map_err(err)
    } else {
        tokio::fs::OpenOptions::new().write(true).create_new(true).open(&path).await.map(drop).map_err(err)
    }
}

/// Resolves `path` to an absolute, existing location inside `root`: the parent is canonicalized
/// (so `..` and symlinked parents are caught) and the final name is joined back without
/// resolving it, so a symlink itself is the target, not whatever it points to. Refuses root
/// itself and anything with a `.git` path component. Private: `root` comes from the caller (the
/// UI), so this guards against UI bugs, not a hostile webview (see the module header note).
fn inside(root: &str, path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err("Outside the project".into());
    }
    let root_c = std::fs::canonicalize(root).map_err(|_| "Outside the project".to_string())?;
    let name = p.file_name().ok_or("Not found".to_string())?;
    let parent = p.parent().ok_or("Outside the project".to_string())?;
    let parent_c = std::fs::canonicalize(parent).map_err(|_| "Outside the project".to_string())?;
    if !parent_c.starts_with(&root_c) {
        return Err("Outside the project".into());
    }
    let out = parent_c.join(name);
    if out == root_c {
        return Err("Outside the project".into());
    }
    if let Ok(rest) = out.strip_prefix(&root_c) {
        if rest.components().any(|c| c.as_os_str() == ".git") {
            return Err("Outside the project".into());
        }
    }
    out.symlink_metadata().map_err(|_| "Not found".to_string())?;
    Ok(out)
}

/// Renames/moves `path` to a sibling named `name`. Refuses to overwrite an existing target
/// unless it is the same inode as the source (a case-only rename, e.g. `foo` → `Foo`, on
/// case-insensitive APFS). Returns the new path in the caller's spelling (a sibling of `path`),
/// not the canonical one `inside()` resolved, so it still matches tab ids and `models` keys
/// elsewhere in the app, which never canonicalize.
#[tauri::command]
pub fn rename_path(root: String, path: String, name: String) -> Result<String, String> {
    use std::os::unix::fs::MetadataExt;
    let from = inside(&root, &path)?;
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains('/') {
        return Err("Invalid name".into());
    }
    let to = from.with_file_name(trimmed);
    let same_inode = match to.symlink_metadata() {
        Ok(to_meta) => {
            let from_meta = from.symlink_metadata().map_err(err)?;
            if (to_meta.dev(), to_meta.ino()) != (from_meta.dev(), from_meta.ino()) {
                return Err(format!("\"{trimmed}\" already exists"));
            }
            true
        }
        Err(_) => false,
    };
    if same_inode {
        // The target is the same file (a case-only rename): a plain rename can't clobber anything.
        std::fs::rename(&from, &to).map_err(err)?;
    } else {
        rename_excl(&from, &to, trimmed)?;
    }
    Ok(Path::new(&path).with_file_name(trimmed).to_string_lossy().into_owned())
}

/// Atomic rename that refuses to replace a target created in the gap between the `lstat` check
/// above and the rename itself.
#[cfg(target_os = "macos")]
fn rename_excl(from: &Path, to: &Path, trimmed: &str) -> Result<(), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from_c = CString::new(from.as_os_str().as_bytes()).map_err(err)?;
    let to_c = CString::new(to.as_os_str().as_bytes()).map_err(err)?;
    // SAFETY: both pointers come from CStrings kept alive for the call, and the call itself just
    // renames a file; its only failure modes are reported through errno.
    let r = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
    if r == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::EEXIST) => Err(format!("\"{trimmed}\" already exists")),
        // The volume doesn't support RENAME_EXCL (no VOL_CAP_INT_RENAME_EXCL): fall back to the
        // plain check-then-rename race rather than fail renames on it outright.
        Some(libc::ENOTSUP) => std::fs::rename(from, to).map_err(err),
        _ => Err(err(e)),
    }
}

#[cfg(not(target_os = "macos"))]
fn rename_excl(from: &Path, to: &Path, _trimmed: &str) -> Result<(), String> {
    // ponytail: RENAME_EXCL is macOS-only; other platforms keep the check-then-rename race.
    std::fs::rename(from, to).map_err(err)
}

/// Moves `path` to the Trash, like Finder (and VS Code) do — restorable, not permanent. A
/// symlink is trashed as a link, never following into its target. The Trash call blocks, so it
/// runs on a blocking thread and never ties up the main thread.
#[tauri::command]
pub async fn delete_path(root: String, path: String) -> Result<(), String> {
    let p = inside(&root, &path)?;
    // Decided before the URL is built, from the symlink itself: `NSURL`'s own stat would follow a
    // symlink and then trash its target instead of the link.
    let is_dir = p.symlink_metadata().map_err(err)?.is_dir();
    tauri::async_runtime::spawn_blocking(move || trash(&p, is_dir)).await.map_err(err)?
}

#[cfg(target_os = "macos")]
fn trash(p: &Path, is_dir: bool) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&p.to_string_lossy()), is_dir);
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.localizedDescription().to_string())
}

#[cfg(not(target_os = "macos"))]
fn trash(_p: &Path, _is_dir: bool) -> Result<(), String> {
    // ponytail: Trash wired for macOS only; there is no permanent-delete fallback, by design —
    // a Windows/Linux build needs its own Trash API before this command can work there.
    Err("Trash is macOS-only".into())
}

/// Clipboard write from native-menu actions (the web clipboard API needs a user gesture there).
#[tauri::command]
pub async fn copy_text(text: String) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    // ponytail: macOS pbcopy; Windows port would use `clip` or the clipboard plugin.
    let mut child = tokio::process::Command::new("pbcopy").stdin(std::process::Stdio::piped()).spawn().map_err(err)?;
    child.stdin.take().ok_or("no stdin")?.write_all(text.as_bytes()).await.map_err(err)?;
    child.wait().await.map_err(err).map(drop)
}

/// Paths of files on the clipboard (a Finder ⌘C), so a terminal can paste them like Terminal.app does.
#[tauri::command]
pub fn clipboard_paths() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSPasteboard;
        use objc2_foundation::{NSString, NSURL};
        let kind = NSString::from_str("public.file-url");
        let items = NSPasteboard::generalPasteboard().pasteboardItems();
        return items
            .map(|items| {
                items
                    .iter()
                    .filter_map(|it| {
                        let url = it.stringForType(&kind)?;
                        NSURL::URLWithString(&url)?.path().map(|p| p.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

// ---------- fonts ----------

#[derive(Serialize, Default)]
pub struct Fonts {
    all: Vec<String>,
    mono: Vec<String>,
}

/// Installed font families (and the monospace subset) for the font pickers.
#[tauri::command]
pub async fn list_fonts() -> Fonts {
    tauri::async_runtime::spawn_blocking(system_fonts).await.unwrap_or_default()
}

/// Uses only CoreText calls that can't panic: release builds use panic=abort, and
/// CTFontDescriptor::traits() asserts on fonts without a traits dictionary.
#[cfg(target_os = "macos")]
fn system_fonts() -> Fonts {
    use core_text::font_descriptor::SymbolicTraitAccessors;
    let mut all: Vec<String> = core_text::font_collection::get_family_names()
        .iter()
        .map(|s| s.to_string())
        .filter(|n| !n.starts_with('.')) // hidden system UI faces
        .collect();
    all.sort_by_key(|s| s.to_lowercase());
    all.dedup();
    let mono = all
        .iter()
        .filter(|f| core_text::font::new_from_name(f, 12.0).is_ok_and(|font| font.symbolic_traits().is_monospace()))
        .cloned()
        .collect();
    Fonts { all, mono }
}

#[cfg(not(target_os = "macos"))]
fn system_fonts() -> Fonts {
    Fonts::default() // ponytail: the frontend falls back to a curated list
}

// ---------- config ----------

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(err)?.join("config.json"))
}

#[tauri::command]
pub async fn load_config(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    let path = config_path(&app)?;
    let Ok(text) = tokio::fs::read_to_string(&path).await else { return Ok(None) };
    match serde_json::from_str(&text) {
        Ok(v) => Ok(Some(v)),
        Err(_) => {
            // Keep the broken file instead of silently overwriting it with defaults.
            let _ = tokio::fs::rename(&path, path.with_extension("corrupt.json")).await;
            Ok(None)
        }
    }
}

#[tauri::command]
pub async fn save_config(app: AppHandle, config: serde_json::Value) -> Result<(), String> {
    let path = config_path(&app)?;
    tokio::fs::create_dir_all(path.parent().unwrap()).await.map_err(err)?;
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(&config).map_err(err)?;
    tokio::fs::write(&tmp, text).await.map_err(err)?;
    tokio::fs::rename(&tmp, &path).await.map_err(err)
}

// ---------- runners ----------

/// Which of `names` are executables on the login-shell PATH.
#[tauri::command]
pub async fn which(names: Vec<String>) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let path = env::get().get("PATH").cloned().unwrap_or_default();
    names
        .into_iter()
        .filter(|n| {
            std::env::split_paths(&path).any(|dir| {
                std::fs::metadata(dir.join(n)).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
        .collect()
}

// ---------- watcher ----------

type Watcher = Debouncer<RecommendedWatcher, NoCache>;

#[derive(Default)]
pub struct Watch(Mutex<Option<(Watcher, HashSet<String>)>>);

/// Drops build-output noise; inside `.git/` only keeps what changes status/branches.
fn relevant(p: &Path) -> bool {
    let s = p.to_string_lossy();
    if let Some(i) = s.find("/.git/") {
        let mut rest = &s[i + 6..];
        if let Some(wt) = rest.strip_prefix("worktrees/") {
            rest = wt.split_once('/').map_or("", |(_, r)| r);
        }
        return !rest.ends_with(".lock")
            && (rest == "HEAD" || rest == "index" || rest == "packed-refs" || rest.starts_with("refs/"));
    }
    !p.components().any(|c| SKIP_DIRS.contains(&c.as_os_str().to_string_lossy().as_ref()))
}

/// Replaces the watched set (project roots + worktrees outside them).
#[tauri::command]
pub fn watch_set(app: AppHandle, state: State<Watch>, paths: Vec<String>) -> Result<(), String> {
    let mut guard = state.0.lock().unwrap();
    if guard.is_none() {
        // NoCache: the default file-id cache walks every file (node_modules included) on watch().
        let debouncer = new_debouncer_opt::<_, RecommendedWatcher, NoCache>(
            Duration::from_millis(300),
            None,
            move |res: DebounceEventResult| {
                let Ok(events) = res else { return };
                let mut paths: Vec<String> = events
                    .iter()
                    .flat_map(|e| e.paths.iter())
                    .filter(|p| relevant(p))
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                paths.sort();
                paths.dedup();
                if !paths.is_empty() {
                    let _ = app.emit("fs-changed", paths);
                }
            },
            NoCache::new(),
            Config::default(),
        )
        .map_err(err)?;
        *guard = Some((debouncer, HashSet::new()));
    }
    let (debouncer, watched) = guard.as_mut().unwrap();
    let want: HashSet<String> = paths.into_iter().collect();
    for p in watched.difference(&want) {
        let _ = debouncer.unwatch(p);
    }
    for p in want.difference(watched) {
        let _ = debouncer.watch(p, RecursiveMode::Recursive);
    }
    *watched = want;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn create_path_never_overwrites() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a.txt").to_string_lossy().to_string();
        let d = tmp.path().join("sub").to_string_lossy().to_string();
        create_path(f.clone(), false).await.unwrap();
        std::fs::write(&f, "keep").unwrap();
        assert!(create_path(f.clone(), false).await.is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "keep");
        create_path(d.clone(), true).await.unwrap();
        assert!(std::path::Path::new(&d).is_dir());
        assert!(create_path(d, true).await.is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn lists_installed_fonts() {
        let f = system_fonts();
        assert!(f.all.len() > 20, "{} families", f.all.len());
        assert!(f.all.iter().any(|n| n == "Helvetica"));
        assert!(f.mono.iter().any(|n| n == "Menlo"), "mono: {:?}", f.mono);
        assert!(!f.mono.iter().any(|n| n == "Helvetica"));
    }

    #[test]
    fn filters_watch_events() {
        let yes = ["/p/src/a.ts", "/p/.git/HEAD", "/p/.git/index", "/p/.git/refs/heads/x", "/p/.git/worktrees/wt/HEAD"];
        let no = ["/p/node_modules/x/a.js", "/p/.git/index.lock", "/p/.git/objects/ab/cd", "/p/target/debug/x", "/p/.git/worktrees/wt/index.lock"];
        for p in yes {
            assert!(relevant(Path::new(p)), "{p}");
        }
        for p in no {
            assert!(!relevant(Path::new(p)), "{p}");
        }
    }

    fn root_str(tmp: &tempfile::TempDir) -> String {
        tmp.path().to_string_lossy().into_owned()
    }

    #[test]
    fn inside_refuses_outside_and_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        std::fs::write(tmp.path().join("a.txt"), "x").unwrap();
        std::fs::create_dir(tmp.path().join("sub")).unwrap();
        std::fs::write(tmp.path().join("sub").join("b"), "x").unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        std::fs::write(tmp.path().join(".git").join("config"), "x").unwrap();

        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(outside.path().join("odir")).unwrap();

        // escapes via ".."
        assert!(inside(&root, &tmp.path().join("../x").to_string_lossy()).is_err());
        assert!(inside(&root, &tmp.path().join("a/../../x").to_string_lossy()).is_err());
        // relative path
        assert!(inside(&root, "a.txt").is_err());
        // root itself
        assert!(inside(&root, &root).is_err());
        // .git component
        assert!(inside(&root, &tmp.path().join(".git/config").to_string_lossy()).is_err());
        // symlinked parent pointing outside root
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(outside.path().join("odir"), &link).unwrap();
        std::fs::write(outside.path().join("odir").join("f"), "x").unwrap();
        assert!(inside(&root, &link.join("f").to_string_lossy()).is_err());

        // accepted
        assert!(inside(&root, &tmp.path().join("a.txt").to_string_lossy()).is_ok());
        assert!(inside(&root, &tmp.path().join("sub/b").to_string_lossy()).is_ok());
    }

    #[test]
    fn rename_path_refuses_overwrite_and_keeps_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        let a = tmp.path().join("a.txt");
        let b = tmp.path().join("b.txt");
        std::fs::write(&a, "a-content").unwrap();
        std::fs::write(&b, "b-content").unwrap();
        let err = rename_path(root, a.to_string_lossy().into_owned(), "b.txt".into()).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "a-content");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b-content");
    }

    #[test]
    fn rename_path_rejects_bad_names() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        let a = tmp.path().join("a.txt");
        std::fs::write(&a, "x").unwrap();
        for bad in ["../x", "a/b", "", "..", ".", "   "] {
            let p = a.to_string_lossy().into_owned();
            assert!(rename_path(root.clone(), p, bad.into()).is_err(), "{bad}");
        }
    }

    #[test]
    fn rename_path_moves_folder_and_children() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        let dir = tmp.path().join("dir");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("f.txt"), "child").unwrap();
        let to = rename_path(root, dir.to_string_lossy().into_owned(), "newname".into()).unwrap();
        // The caller's own spelling of the sibling, not `inside()`'s canonicalized path.
        assert_eq!(Path::new(&to), tmp.path().join("newname"));
        assert_eq!(std::fs::read_to_string(Path::new(&to).join("f.txt")).unwrap(), "child");
        assert!(!dir.exists());
    }

    #[test]
    fn rename_path_case_only_succeeds_on_case_insensitive_fs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        let a = tmp.path().join("a.txt");
        std::fs::write(&a, "x").unwrap();
        let upper = tmp.path().join("A.txt");
        if !upper.exists() {
            // Case-sensitive filesystem (not APFS default): this test doesn't apply.
            return;
        }
        let to = rename_path(root, a.to_string_lossy().into_owned(), "A.txt".into()).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "x");
        // Confirm the directory entry itself is now spelled "A.txt", not just that the
        // case-insensitive lookup still resolves "a.txt" to the same inode.
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["A.txt"]);
    }

    #[test]
    fn rename_path_of_a_symlink_moves_the_link_not_its_target() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("f.txt");
        std::fs::write(&target, "outside-content").unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let to = rename_path(root, link.to_string_lossy().into_owned(), "link2".into()).unwrap();
        let to = Path::new(&to);
        assert!(to.symlink_metadata().unwrap().file_type().is_symlink(), "renamed item should still be a symlink");
        assert!(!link.exists(), "old link name should be gone");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "outside-content", "the symlink's target must be untouched");
    }

    // ponytail: delete_path now moves to the real macOS Trash (see `trash`), so these only cover
    // the `inside` guard — a real Trash move is checked by hand, not in an automated unit test.
    #[tokio::test]
    async fn delete_path_refuses_root_and_outside() {
        let tmp = tempfile::tempdir().unwrap();
        let root = root_str(&tmp);
        assert!(delete_path(root.clone(), root.clone()).await.is_err());
        assert!(tmp.path().exists());

        let outside = tempfile::tempdir().unwrap();
        let f = outside.path().join("f.txt");
        std::fs::write(&f, "x").unwrap();
        assert!(delete_path(root, f.to_string_lossy().into_owned()).await.is_err());
        assert!(f.exists());
    }
}
