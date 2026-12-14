# Aira - db

- No database server. Local state: app config file (`store.ts`/`fs.rs`), Keychain (AI keys, phone pairings), `localStorage` (small UI prefs). The only shared store is Firebase RTDB, for signaling and push.
- Access exceptions to know: a room that doesn't exist yet is readable by any signed-in user (the IDE listens before the phone scans), and the owner may delete their own room — see `BACKEND.md` › Rules the IDE must respect for the rest.
- `BACKEND.md`'s schema is a mirror of the private `aira-server` repo — a schema change goes there first, then here.
- Don't touch `dist/`, `node_modules/`, `src-tauri/target/` — build artifacts.
- Depth: `BACKEND.md` › Database layout, Rules the IDE must respect.
