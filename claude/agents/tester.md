# Aira - tester

- Unit tests: `bun test` (`src/lib/*.test.ts`, bun:test).
- Type-check + build: `bun run build` (`tsc && vite build`).
- Screenshots: `bun run screenshots` — headless Playwright with mocked IPC (`scripts/screenshots/`), needs `bun run dev` running. Never a live-app capture.
- Phone-side regressions need the Android emulator `Pixel_7_API_34` and the real `aira-mobile` repo; sequence in `MOBILE.md` › "Testing against the phone app".
- Backend/Firebase checks against the live `aira-server` project: only when the user explicitly asks — the curl sequence in `BACKEND.md` › "Testing against the live backend without the phone" creates a real user and room in production Firebase (it deletes them after, but it's still production).
- Don't touch `dist/`, `node_modules/`, `src-tauri/target/` — build artifacts.
- Depth: `claude/repo-map.md`, `BACKEND.md`, `MOBILE.md`.
