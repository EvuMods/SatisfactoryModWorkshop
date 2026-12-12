//! Every operation the UI can ask for, by name. The desktop app forwards its single IPC
//! command here; the dev bridge (examples/devbridge.rs) does the same over HTTP for UI testing.

use crate::model::{Install, LinkMode, Profile, ProfileMod, Settings, ShellOpts};
use crate::state::{Core, ServerParams};
use anyhow::{bail, Context, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .with_context(|| format!("argument `{name}` is missing or has the wrong type"))
}

fn out<T: Serialize>(v: T) -> Result<Value> {
    Ok(serde_json::to_value(v)?)
}

pub async fn dispatch(core: &Core, cmd: &str, a: Value) -> Result<Value> {
    match cmd {
        // ---- reading ----
        "snapshot" => out(core.snapshot().await),
        "get_index" => out(core.index().await),
        "refresh_index" => out(core.refresh_index(arg(&a, "force")?).await?),
        "mod_details" => out(core.mod_details(&arg::<String>(&a, "reference")?).await?),
        "changelogs" => out(core
            .changelogs(
                &arg::<String>(&a, "reference")?,
                arg::<Option<String>>(&a, "from")?.as_deref(),
                &arg::<String>(&a, "to")?,
            )
            .await?),
        "announcements" => out(core.client.announcements().await?),

        // ---- profiles ----
        "profile_create" => out(core
            .create_profile(&arg::<String>(&a, "name")?, arg::<Option<String>>(&a, "copy_from")?.as_deref())
            .await?),
        "profile_rename" => out(core.rename_profile(&arg::<String>(&a, "old")?, &arg::<String>(&a, "new")?).await?),
        "profile_delete" => out(core.delete_profile(&arg::<String>(&a, "name")?).await?),
        "profile_export" => out(core
            .export_profile(&arg::<String>(&a, "name")?, Path::new(&arg::<String>(&a, "path")?))
            .await?),
        "profile_import" => out(core.import_profile(Path::new(&arg::<String>(&a, "path")?)).await?),

        "mod_install" => {
            let profile: String = arg(&a, "profile")?;
            let reference: String = arg(&a, "reference")?;
            let version: Option<String> = arg(&a, "version")?;
            core.edit_profile(
                &profile,
                Box::new(move |p: &mut Profile| {
                    p.mods.insert(
                        reference,
                        ProfileMod { version: version.unwrap_or_else(|| ">=0.0.0".into()), enabled: true },
                    );
                    Ok(())
                }),
            )
            .await?;
            out(core.sync_local(&profile).await)
        }
        "mod_remove" => {
            let profile: String = arg(&a, "profile")?;
            let reference: String = arg(&a, "reference")?;
            core.edit_profile(
                &profile,
                Box::new(move |p: &mut Profile| {
                    p.mods.remove(&reference);
                    Ok(())
                }),
            )
            .await?;
            out(core.sync_local(&profile).await)
        }
        "mod_set_enabled" => {
            let profile: String = arg(&a, "profile")?;
            let references: Vec<String> = arg(&a, "references")?;
            let enabled: bool = arg(&a, "enabled")?;
            core.edit_profile(
                &profile,
                Box::new(move |p: &mut Profile| {
                    for r in &references {
                        if let Some(m) = p.mods.get_mut(r) {
                            m.enabled = enabled;
                        }
                    }
                    Ok(())
                }),
            )
            .await?;
            out(core.sync_local(&profile).await)
        }
        "mod_set_constraint" => {
            let profile: String = arg(&a, "profile")?;
            let reference: String = arg(&a, "reference")?;
            let constraint: String = arg(&a, "constraint")?;
            core.edit_profile(
                &profile,
                Box::new(move |p: &mut Profile| {
                    let enabled = p.mods.get(&reference).map(|m| m.enabled).unwrap_or(true);
                    p.mods.insert(reference, ProfileMod { version: constraint, enabled });
                    Ok(())
                }),
            )
            .await?;
            out(core.sync_local(&profile).await)
        }

        // ---- installs ----
        "discover" => out(core.discover().await),
        "install_add_local" => out(core.add_local(&arg::<String>(&a, "path")?, None).await?),
        "server_probe" => out(core.probe_host_key(arg::<String>(&a, "host")?.trim(), arg(&a, "port")?).await?),
        "server_list" => out(core
            .remote_list(
                &arg::<ServerParams>(&a, "params")?,
                arg::<Option<String>>(&a, "install_id")?.as_deref(),
                &arg::<String>(&a, "path")?,
            )
            .await?),
        "server_save" => out(core
            .save_server(
                arg::<Option<String>>(&a, "id")?.as_deref(),
                &arg::<String>(&a, "name")?,
                &arg::<ServerParams>(&a, "params")?,
                &arg::<String>(&a, "root")?,
                arg::<ShellOpts>(&a, "shell")?,
            )
            .await?),
        "install_update" => {
            let id: String = arg(&a, "id")?;
            let name: Option<String> = arg(&a, "name")?;
            let link_mode: Option<LinkMode> = arg(&a, "link_mode")?;
            // `Some("")` clears the override.
            let launch_command: Option<String> = arg(&a, "launch_command")?;
            let relink = link_mode.is_some();
            core.update_install(
                &id,
                Box::new(move |i: &mut Install| {
                    if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
                        i.name = n.trim().to_string();
                    }
                    if let Some(m) = link_mode {
                        i.link_mode = m;
                    }
                    if let Some(c) = launch_command {
                        i.launch_command = Some(c).filter(|c| !c.trim().is_empty());
                    }
                }),
            )
            .await?;
            if relink {
                // Re-place everything so the new link mode takes effect.
                core.apply(&id, true).await?;
            }
            out(())
        }
        "install_remove" => out(core.remove_install(&arg::<String>(&a, "id")?).await?),
        "install_select" => out(core.select_install(&arg::<String>(&a, "id")?).await?),
        "install_set_profile" => {
            let profile: String = arg(&a, "profile")?;
            core.set_install_profile(&arg::<String>(&a, "id")?, &profile).await?;
            out(core.sync_local(&profile).await)
        }
        "install_set_vanilla" => out(core.set_vanilla(&arg::<String>(&a, "id")?, arg(&a, "vanilla")?).await?),
        "install_refresh" => out(core.refresh_install(&arg::<String>(&a, "id")?).await?),
        "plan" => out(core.plan(&arg::<String>(&a, "id")?).await?),
        "apply" => out(core.apply(&arg::<String>(&a, "id")?, arg(&a, "force")?).await?),
        "launch" => out(core.launch(&arg::<String>(&a, "id")?).await?),

        // ---- updates ----
        "updates_check" => out(core.check_updates(&arg::<String>(&a, "profile")?).await?),
        "updates_apply" => {
            let profile: String = arg(&a, "profile")?;
            core.apply_updates(&profile, &arg::<Vec<String>>(&a, "selected")?).await?;
            out(core.sync_local(&profile).await)
        }
        "update_ignore" => {
            let reference: String = arg(&a, "reference")?;
            let version: Option<String> = arg(&a, "version")?;
            out(core
                .update_settings(Box::new(move |s: &mut Settings| match version {
                    Some(v) => {
                        s.ignored_updates.insert(reference, v);
                    }
                    None => {
                        s.ignored_updates.remove(&reference);
                    }
                }))
                .await?)
        }

        // ---- settings and maintenance ----
        "favourite_toggle" => {
            let reference: String = arg(&a, "reference")?;
            out(core
                .update_settings(Box::new(move |s: &mut Settings| {
                    if let Some(i) = s.favourites.iter().position(|f| f == &reference) {
                        s.favourites.remove(i);
                    } else {
                        s.favourites.push(reference);
                    }
                }))
                .await?)
        }
        "settings_set_concurrency" => {
            let value: usize = arg(&a, "value")?;
            out(core.update_settings(Box::new(move |s: &mut Settings| s.concurrency = value.clamp(1, 8))).await?)
        }
        "storage" => out(core.storage().await),
        "storage_clean" => out(core.clean_storage().await?),
        "smm_available" => out(core.smm_available()),
        "smm_import" => out(core.import_smm().await?),
        "smm_dismiss" => out(core.update_settings(Box::new(|s: &mut Settings| s.smm_import_done = true)).await?),
        "log_dir" => out(core.paths.logs().to_string_lossy().to_string()),
        "debug_info" => out(core.debug_info().await),
        "log_frontend" => {
            let message: String = arg(&a, "message")?;
            match arg::<String>(&a, "level")?.as_str() {
                "error" => tracing::error!(source = "ui", "{message}"),
                "warn" => tracing::warn!(source = "ui", "{message}"),
                _ => tracing::info!(source = "ui", "{message}"),
            }
            out(())
        }
        other => bail!("unknown command `{other}`"),
    }
}
