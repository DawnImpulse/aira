# Aira - repo map

## Stack
- Frontend: React 19 + Vite 8 + TypeScript 6
- Desktop shell: Tauri 2 (macOS). Browser tab is a native child webview.
- Runtime: Bun (package manager and scripts)
- Website: Static HTML in `docs/` served locally (deployed to Vercel at aira.codevry.com)

## Folder Map
- `src/` — React frontend: components (panels, dialogs, tabs), `store.ts` (Zustand), `ipc.ts` (command layer), `lib/` (runners, identity, usage, AI providers), assets
- `src-tauri/src/` — Rust backend: agent.rs (Claude Code session), ai.rs (LLM), browser.rs (webview), fs.rs (file I/O), git.rs (git ops), pty.rs (terminal), phone.rs (Keychain pairings + sign-in loopback; protocol in `src/lib/phone.ts`), ports.rs, env.rs, mem.rs
- `docs/` — Website: index.html (hero), features.html, guide.html, feedback.html, media/ (videos), agents/ (agent logos), fonts
- `scripts/screenshots/` — Playwright shots.mjs (browser automation), mock.js (fake IPC), og.mjs (social cards), scene.mjs
- `plans/` — Numbered plans (NNN-name.md format) and decision docs
- Updater: `src-tauri/tauri.conf.json` plugins.updater, `src/lib/updates.ts`, `UpdateCard` in `src/App.tsx`, `src/components/UpdateStatus.tsx`
- `.github/workflows/release.yml` — macOS CI: conventional commits decide the version bump (`feat`→minor, `fix`/`perf`→patch, breaking→major) for commits touching `src/`, `src-tauri/`, `bun.lock`; signs and notarizes the DMG; publishes to GitHub releases

## Commands
- `bun run dev` — Vite dev server (http://localhost:5173)
- `bun run app` — Tauri dev (loads src-tauri/tauri.dev.conf.json)
- `bun run build` — `tsc && vite build` (type check + bundle)
- `bun test` — unit tests (`src/lib/*.test.ts`, bun:test)
- `bun run screenshots` — Playwright: headless shots with mocked IPC (needs `bun run dev` running)
- `bun run site` — Python server on :8765 for docs/
- `bun tauri build` — Aira.app locally (needs the updater key, see README); CI adds `--target universal-apple-darwin` for the signed release DMG

## Conventions
- **Commits**: type(scope): message (e.g. `feat(scripts)`, `fix(agents)`, `docs(todo)`, `ci(release)`)
- **Plans**: `plans/NNN-name.md` (numbered)
- **TODO.md**: `- [ ] What · ~YYYY-MM-DD` (Open); `- [x] What · vX.Y.Z · YYYY-MM-DD` (Done); kept by hand
- **Docs**: DESIGN.md (UI/visual), BACKEND.md (Firebase + phone protocol), PRODUCT.md (product schema), MOBILE.md (phone wire contract)

## Related Repos & Services
- **aira-mobile** — Phone companion app (Dart); consumes MOBILE.md wire protocol
- **aira-server** — Private backend repo; source of truth for BACKEND.md contract, Firebase project `aira-server`, WebRTC signaling
- **Firebase** — Realtime Database (us-central1), Callable function `createRoom`, authentication (Google + passwordless email)
- **Vercel** — Website host (aira.codevry.com, deployed via vercel.json)
- **horm** (horm.codevry.com) — Feedback form backend
