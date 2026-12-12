<div align="center">

<img src="static/icon.png" width="96" alt="">

# Satisfactory Mod Workshop

A mod manager for Satisfactory, for your own game and your dedicated servers.

[![CI](https://github.com/EvuMods/SatisfactoryModWorkshop/actions/workflows/ci.yml/badge.svg)](https://github.com/EvuMods/SatisfactoryModWorkshop/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/EvuMods/SatisfactoryModWorkshop)](https://github.com/EvuMods/SatisfactoryModWorkshop/releases/latest)
[![Licence](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)

**[Download for Linux and Windows](https://github.com/EvuMods/SatisfactoryModWorkshop/releases/latest)**

![Installed mods with the details of one mod open](docs/images/installed.png)

</div>

## What it does

- **Browse ficsit.app.** Search, filter by tag and sort the whole catalogue. Every mod shows whether
  it works with the game version of the install you have selected.
- **Profiles.** A profile is a list of mods. Several installs can share one, so your game and your
  server stay on the same set. Imports and exports `.smmprofile` files, and can bring over
  everything from Satisfactory Mod Manager in one step.
- **Instant on and off.** Mods are unpacked once into a central store and linked into the game.
  Enabling, disabling, switching profile or going back to vanilla does not download or copy
  anything again.
- **Dedicated servers.** Deploy over SFTP with a password, a key file or your ssh-agent. You see
  exactly what will be added, updated and removed before anything is sent. If the server has a
  shell, mods are unpacked there and a command of yours (such as a restart) can run afterwards.
- **Update all.** See old and new version of every mod, read the changelogs in between, skip
  versions you do not want, then confirm.
- **Launch.** Starts the game through Steam, whether Steam is installed natively, as a Flatpak or
  as a Snap, or through a command of your own.
- **Careful with your files.** Only mod folders this app (or Satisfactory Mod Manager) installed
  are ever changed. Mods you dropped in by hand are left alone.

![Browsing the mod catalogue](docs/images/browse.png)

## Install

Get the latest version from the [releases page](https://github.com/EvuMods/SatisfactoryModWorkshop/releases/latest).

- **Linux:** download the `.AppImage`, make it executable and run it.
- **Windows:** run the `-setup.exe` installer. It is not code-signed, so Windows SmartScreen may
  ask for confirmation.

Steam installs are found automatically. Anything else (Epic, Heroic, a custom folder) is added by
choosing its folder under **Installs**.

## Where your data is

| | Linux | Windows |
|---|---|---|
| Settings, profiles, mod store, logs | `~/.local/share/smw` | `%APPDATA%\smw` |
| Downloaded archives, catalogue | `~/.cache/smw` | `%LOCALAPPDATA%\smw` |

Server passwords and key passphrases are kept in the system keyring, never in these files.

If something goes wrong, **Settings → Open log folder** has one log file per day for the last week.
Start the app with `SMW_LOG=debug` for more detail.

## Development

Building, testing, releasing and how the app is put together: see [docs/development.md](docs/development.md).

## Licence

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party licences ship inside
every release; details are in [docs/licensing.md](docs/licensing.md).

Not affiliated with Coffee Stain Studios, ficsit.app or the Satisfactory Mod Manager project.
