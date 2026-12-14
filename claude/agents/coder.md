# Aira - coder

- Rust backend: `src-tauri/src/` — `agent.rs` (Claude Code session), `ai.rs` (LLM), `browser.rs` (webview), `fs.rs` (file I/O), `git.rs`, `pty.rs` (terminal), `phone.rs` (Keychain pairings + sign-in loopback; protocol is `src/lib/phone.ts`; dev builds only until it ships), `ports.rs`, `env.rs`, `mem.rs`.
- Commands: `bun run dev` (Vite, :5173), `bun run app` (Tauri dev), `bun run build` (`tsc && vite build`), `bun test` (`src/lib/*.test.ts`), `bun run screenshots`, `bun run site` (docs/ on :8765). `bun tauri build` builds a local Aira.app (needs the updater key, see README); CI builds the signed release DMG.
- Cloud: Firebase project `aira-server` (us-central1) is only a WebRTC signaling mailbox plus one push trigger — Realtime Database at `aira-server-default-rtdb.firebaseio.com`, callable `createRoom`. Full contract: `BACKEND.md`.
- `BACKEND.md` and `MOBILE.md` are mirrors of `aira-server` and `aira-mobile` — change the source repo first, then here.
- Don't touch `dist/`, `node_modules/`, `src-tauri/target/` — build artifacts. AI provider keys live only in the macOS Keychain; nothing is sent to an AI provider until the user explicitly acts.
- Depth: `claude/repo-map.md`, `BACKEND.md`, `MOBILE.md`.
