# Licensing

Satisfactory Mod Workshop is under the Apache License 2.0 (`LICENSE`, `NOTICE`).

## Dependencies

- Rust crates and npm packages are under permissive licences (MIT, Apache-2.0, BSD, ISC, Zlib,
  Unicode-3.0 and similar).
- A few crates are under the MPL-2.0 and are used unmodified: `pubgrub`, `version-ranges`,
  `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext`. If you change their
  source files, those files stay under the MPL-2.0.
- The policy is in `deny.toml` (Rust) and `scripts/npm-licenses.mjs` (npm). CI fails when a
  dependency with a licence outside the policy is added.

## What ships with a release

Every release build has a `licenses` folder inside the app, and the same files are attached to the
GitHub release as an archive:

| File | Content | Written by |
|---|---|---|
| `LICENSE`, `NOTICE` | This project's licence | |
| `THIRD-PARTY-RUST.html` | Licence texts of all Rust crates in the build | `scripts/licenses.sh` (cargo-about) |
| `THIRD-PARTY-NPM.txt` | Licence texts of the npm packages in the interface | `scripts/licenses.sh` |
| `system/` (AppImage only) | Licence files, package versions and source instructions for the shared libraries copied from the build machine, such as WebKitGTK and GTK (LGPL) | `scripts/system-licenses.sh` |

The AppImage loads those system libraries dynamically. To replace one, unpack the AppImage with
`--appimage-extract`, swap the file under `usr/lib` and start `AppRun`.

The Windows installer does not contain a browser engine; it uses the WebView2 runtime that is part
of Windows (and downloads Microsoft's installer for it if it is missing).
