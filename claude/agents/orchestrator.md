# Aira - orchestrator

- Stack: Tauri 2 (macOS) desktop app, React 19 + Vite 8 + TypeScript frontend, Rust backend, Bun runtime/package manager. Website is static HTML in `docs/`, deployed to Vercel.
- Folder → agent:
  - `src/components/` → design-coder (plan), ui-builder (build).
  - `src/lib/`, `src/store.ts`, `src/ipc.ts` (non-UI logic, e.g. `src/lib/phone.ts`) → coder, with ui-builder when a component also changes.
  - `src-tauri/src/` (Rust) → coder.
  - `docs/` (website) and its content → design agents, docs.
  - `scripts/screenshots/` → tester, coder.
  - `plans/` (numbered decision docs) → planner, architect. Dispatch implementation only after the plan is saved there and approved.
- Other repos, not in this one:
  - `aira-mobile` (Dart) — the phone companion app; owns the wire protocol this repo mirrors in `MOBILE.md`.
  - `aira-server` (private) — the Firebase backend; owns the contract this repo mirrors in `BACKEND.md`.
  - A protocol or contract change is dispatched to the owning repo first, never straight to `MOBILE.md`/`BACKEND.md` here.
- Depth: `claude/repo-map.md`.
