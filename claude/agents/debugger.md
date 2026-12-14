# Aira - debugger

- Dev environments: `bun run dev` → Vite at `http://localhost:5173`; `bun run app` → Tauri dev window; `bun run site` → `docs/` on `:8765`.
- Firebase: Realtime DB `https://aira-server-default-rtdb.firebaseio.com`; `createRoom` callable `https://us-central1-aira-server.cloudfunctions.net/createRoom`. The curl sequence in `BACKEND.md` › "Testing against the live backend without the phone" reproduces backend behavior without a phone — only run it when the user explicitly asks, it creates a real user in production Firebase.
- Phone side lives in the `aira-mobile` repo, reproduced on the Android emulator `Pixel_7_API_34`; build/install/repro steps in `MOBILE.md` › "Testing against the phone app" (`adb push` + `pm install`, not `flutter run` — the debug APK is too large for streamed install).
- Known flake: the Cloud Run `createRoom` frontend has returned an HTML `401` for a valid token under a burst of calls — retry once on an HTML body before treating it as a real auth failure (`BACKEND.md` › createRoom).
- Depth: `BACKEND.md`, `MOBILE.md` in full.
