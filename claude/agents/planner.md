# Aira - planner

- Code layout: `src/` (React components, `store.ts`, `ipc.ts` command layer, `lib/` for runners/identity/usage/AI providers, assets) and `src-tauri/src/` (Rust: `agent.rs`, `ai.rs`, `browser.rs`, `fs.rs`, `git.rs`, `pty.rs`, `phone.rs`, `ports.rs`, `env.rs`, `mem.rs`).
- Plans live at `plans/NNN-name.md` (numbered) — save the approved plan there before implementation starts.
- The four root docs: `DESIGN.md` (UI/visual), `BACKEND.md` (Firebase + phone protocol), `PRODUCT.md` (product schema), `MOBILE.md` (phone wire contract). A plan that changes behavior they describe should name which doc needs a follow-up update.
- Full map and conventions: `claude/repo-map.md`.
