//! Starts the game for a local install.

use crate::discovery::GAME_APP_ID;
use crate::model::{Install, Launcher};
use anyhow::{bail, Context, Result};
use std::process::{Command, Stdio};

/// Variables an AppImage sets for itself that would break programs started from it.
const APPIMAGE_ENV: &[&str] = &[
    "LD_LIBRARY_PATH", "GTK_PATH", "GTK_EXE_PREFIX", "GTK_DATA_PREFIX", "GTK_IM_MODULE_FILE",
    "GDK_PIXBUF_MODULE_FILE", "GDK_PIXBUF_MODULEDIR", "GIO_MODULE_DIR", "GIO_EXTRA_MODULES",
    "GSETTINGS_SCHEMA_DIR", "GST_PLUGIN_SYSTEM_PATH", "GST_PLUGIN_SYSTEM_PATH_1_0", "GST_PLUGIN_PATH",
    "WEBKIT_EXEC_PATH", "PYTHONHOME", "PYTHONPATH", "PERLLIB", "QT_PLUGIN_PATH", "XDG_DATA_DIRS",
];

/// The command that would be run, as program + arguments.
pub fn command_for(install: &Install) -> Result<Vec<String>> {
    if let Some(custom) = install.launch_command.as_deref().filter(|c| !c.trim().is_empty()) {
        return Ok(if cfg!(windows) {
            vec!["cmd".into(), "/C".into(), custom.into()]
        } else {
            vec!["sh".into(), "-c".into(), custom.into()]
        });
    }
    if !install.is_local() {
        bail!("{} is a remote server; there is nothing to launch", install.name);
    }
    if install.info.as_ref().is_some_and(|i| i.target.is_server()) {
        bail!("{} is a dedicated server; set a launch command for it in the install's settings", install.name);
    }
    let url = format!("steam://rungameid/{GAME_APP_ID}");
    Ok(match install.launcher {
        Some(Launcher::Steam) if cfg!(windows) => vec!["cmd".into(), "/C".into(), "start".into(), "".into(), url],
        Some(Launcher::Steam) => vec!["steam".into(), url],
        Some(Launcher::SteamFlatpak) => vec!["flatpak".into(), "run".into(), "com.valvesoftware.Steam".into(), url],
        Some(Launcher::SteamSnap) => vec!["snap".into(), "run".into(), "steam".into(), url],
        Some(Launcher::Manual) | None => {
            bail!("{} was added by path; set a launch command for it in the install's settings", install.name)
        }
    })
}

pub fn launch(install: &Install) -> Result<()> {
    let argv = command_for(install)?;
    tracing::info!(install = %install.name, command = ?argv, "launching");
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if std::env::var_os("APPIMAGE").is_some() {
        for var in APPIMAGE_ENV {
            cmd.env_remove(var);
        }
    }
    cmd.spawn().with_context(|| format!("could not start `{}`", argv.join(" ")))?;
    Ok(())
}
