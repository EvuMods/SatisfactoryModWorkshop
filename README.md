# Satisfactory Mod Workshop

A mod manager for Satisfactory, for local games and dedicated servers. Linux (AppImage) and Windows.

- Browse, search and filter the ficsit.app catalogue, with per-install compatibility.
- Profiles (shared between installs), `.smmprofile` import and export, one-time import from
  Satisfactory Mod Manager.
- Local installs: mods are unpacked once into a central store and linked into the game, so
  enabling, disabling and switching profiles is instant.
- Servers over SFTP (password, key file or ssh-agent), with a preview before anything is uploaded.
  If the server has a shell, archives are unpacked there and a command can run after a deploy.
- Update all with version diffs and changelogs.
- Launch through Steam (native, Flatpak, Snap) or a custom command.

## Develop

```bash
pnpm install
```

```bash
pnpm tauri dev
```

Tests:

```bash
cargo test -p smw-core
```

```bash
./scripts/test-sftp.sh
```

The second one needs Docker: it starts a throwaway SSH server and deploys to it.

To work on the UI in an ordinary browser, start the bridge (it serves the same commands the app
uses over HTTP on 127.0.0.1:1421) and `pnpm dev`, then open http://localhost:1420:

```bash
SMW_DATA_DIR=/tmp/smw/data SMW_CACHE_DIR=/tmp/smw/cache cargo run -p smw-core --example devbridge
```

## Build

```bash
./scripts/build-appimage.sh
```

```bash
./scripts/build-windows.sh
```

The Windows script cross-compiles from Linux (`cargo-xwin`, `nsis`).

## Where things are

| | Linux | Windows |
|---|---|---|
| Settings, profiles, store, logs | `~/.local/share/smw` | `%APPDATA%\smw` |
| Downloaded archives, catalogue | `~/.cache/smw` | `%LOCALAPPDATA%\smw` |

Logs are in `logs/` under the data folder, one file per day, seven kept. `SMW_LOG=debug` raises the
level. `SMW_DATA_DIR` and `SMW_CACHE_DIR` move the folders. Server passwords and key passphrases are
kept in the system keyring, never in these files.

Mod folders the app manages carry a `.smm` file; folders without one are never changed or removed.

## Releases

Commits on `main` follow [Conventional Commits](https://www.conventionalcommits.org/). The Release
workflow keeps a release pull request open with the next version and changelog; merging it tags the
version, creates the GitHub release and attaches the AppImage, the Windows installer, checksums and
the licence bundle.

## Licence

Apache License 2.0, see `LICENSE` and `NOTICE`.

Dependencies are under permissive licences (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0 and
similar), plus a few unmodified MPL-2.0 crates (`pubgrub`, `version-ranges`, `cssparser`,
`selectors`, `dtoa-short`, `option-ext`). The policy is in `deny.toml` and is checked in CI.

Every release build carries its third-party notices in a `licenses` folder inside the app
(`scripts/licenses.sh` writes them). The AppImage also bundles shared libraries from the build
machine, such as WebKitGTK and GTK under the LGPL; their licence files, package versions and how to
get their source are in `licenses/system` (`scripts/system-licenses.sh`). The same files are
attached to each release.
