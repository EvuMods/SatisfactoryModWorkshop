# Development

## Layout

| Path | What |
|---|---|
| `crates/smw-core` | Everything the app does, with no dependency on the window: ficsit.app client, dependency resolver, download cache, mod store, local and SFTP targets, deploy, Steam discovery, imports. |
| `src-tauri` | The desktop shell (Tauri 2): logging, one `rpc` command that forwards to the core, progress events. |
| `src` | The interface (SvelteKit, Svelte 5, Tailwind 4). |
| `scripts` | Build, test and licence scripts. |

## Run

```bash
pnpm install
```

```bash
pnpm tauri dev
```

On Linux you need the Tauri build dependencies (WebKitGTK 4.1, GTK 3, librsvg, libdbus).

### Working on the interface in a browser

The dev bridge serves the same commands the app uses over HTTP on 127.0.0.1:1421. Start it with
throwaway data folders, run `pnpm dev`, and open http://localhost:1420.

```bash
SMW_SECRETS=memory SMW_DATA_DIR=/tmp/smw/data SMW_CACHE_DIR=/tmp/smw/cache cargo run -p smw-core --example devbridge
```

### Environment variables

| Variable | Effect |
|---|---|
| `SMW_DATA_DIR`, `SMW_CACHE_DIR` | Move the data and cache folders. |
| `SMW_LOG` | Log filter, for example `debug` or `info,smw_core=debug`. |
| `SMW_SECRETS=memory` | Keep server passwords in memory instead of the system keyring. |

## Test

```bash
pnpm check
```

```bash
cargo test -p smw-core
```

```bash
./scripts/test-sftp.sh
```

The last one needs Docker. It starts a throwaway SSH server and deploys to it with a password and
a key, with and without a shell, and checks that a wrong password and a changed host key are
refused.

## Build

```bash
./scripts/build-appimage.sh
```

```bash
./scripts/build-windows.sh
```

The Windows script cross-compiles from Linux (`cargo-xwin`, `nsis`) and is experimental; release
installers are built on Windows in CI.

## CI and releases

- **CI** (`.github/workflows/ci.yml`) runs on every push and pull request: interface type-check,
  core tests, SFTP tests, a compile on Linux and Windows, and the licence policy.
- **Release** (`.github/workflows/release.yml`) uses release-please. Commits on `main` follow
  [Conventional Commits](https://www.conventionalcommits.org/); `feat:` and `fix:` commits end up
  in the changelog and decide the next version. A release pull request is kept open; merging it
  tags the version, creates the GitHub release, builds the AppImage and the Windows installer, and
  attaches them with checksums and the licence bundle.

## How mods get into the game

- A `.smod` is a zip of an Unreal plugin. It is downloaded once to the cache and verified by its
  SHA-256.
- It is unpacked to `store/<mod>/<version>/<target>/` in the data folder. Targets are `Windows`
  (the game, also under Proton), `WindowsServer` and `LinuxServer`.
- **Local installs** get a link from `FactoryGame/Mods/<mod>` to the store: a symlink (junction on
  Windows) by default, hardlinks or copies for sandboxed Steam or when chosen per install.
- **Servers** get real files over SFTP, or the archive is unpacked on the server when it has a shell.
- Every managed mod folder contains a `.smm` file with the archive hash, the same marker
  Satisfactory Mod Manager uses. Folders without it are never changed or removed.
