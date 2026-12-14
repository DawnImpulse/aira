# Aira - security

- Auth and access control, including the pairing crypto (`BACKEND.md` › Auth, Pairing crypto, Rules the IDE must respect): every read/write requires signed-in uid == room `owner`, except a room that doesn't exist yet (readable by any signed-in user, so the IDE can listen before the phone scans) and delete (the owner may remove their own room). The HMAC `tag`, not Firebase auth, is what makes an SDP trustworthy — never apply an offer whose tag doesn't verify.
- Secrets: AI provider keys live only in the macOS Keychain; nothing is sent to an AI provider until the user explicitly acts. The pairing secret (32 random bytes per phone) lives in the OS keychain too. Firebase web config values are public by design — they identify the project, not grant access.
- Depth: `BACKEND.md` in full — Auth, Pairing crypto, Database layout, Rules the IDE must respect.
