//! Applies lockfiles to a fake game directory with every link mode. No network: archives are
//! placed in the download cache up front, where the deployer finds them by hash.

use smw_core::deploy::{self, Action, Ctx};
use smw_core::model::*;
use smw_core::paths::AppPaths;
use smw_core::{cache, progress};
use std::io::Write;
use std::path::Path;

fn fake_game(root: &Path) {
    std::fs::create_dir_all(root.join("Engine/Binaries/Win64")).unwrap();
    std::fs::write(root.join("FactoryGameSteam.exe"), b"").unwrap();
    std::fs::write(
        root.join("Engine/Binaries/Win64/FactoryGameSteam-Win64-Shipping.version"),
        br#"{"MajorVersion":5,"Changelist":520140,"BranchName":"x"}"#,
    )
    .unwrap();
}

/// Builds a `.smod` in the cache and returns its lock entry.
fn seed(paths: &AppPaths, reference: &str, version: &str, game_feature: bool) -> LockedMod {
    let dest = cache::archive_path(paths, reference, version, "Windows");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&dest).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file(format!("{reference}.uplugin"), opts).unwrap();
    write!(zip, r#"{{"SemVersion":"{version}","GameFeature":{game_feature}}}"#).unwrap();
    zip.start_file("Content/Paks/data.pak", opts).unwrap();
    zip.write_all(format!("{reference} {version}").as_bytes()).unwrap();
    zip.finish().unwrap();
    let hash = cache::sha256_file(&dest).unwrap();
    let mut m = LockedMod { version: version.into(), ..Default::default() };
    m.targets.insert("Windows".into(), LockedTarget { hash, link: "http://127.0.0.1:9/unused".into(), size: Some(1) });
    m
}

fn install(game: &Path, mode: LinkMode) -> Install {
    Install {
        id: "t".into(),
        name: "Test".into(),
        location: Location::Local { path: game.to_string_lossy().into() },
        profile: "Default".into(),
        vanilla: false,
        link_mode: mode,
        launcher: Some(Launcher::Steam),
        launch_command: None,
        shell: ShellOpts::default(),
        info: None,
        applied: None,
    }
}

fn action(plan: &deploy::Plan, r: &str) -> Action {
    plan.items.iter().find(|i| i.reference == r).unwrap().action
}

async fn run(mode: LinkMode) {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(tmp.path().join("app"));
    let game = tmp.path().join("game");
    fake_game(&game);
    let mods = game.join("FactoryGame/Mods");
    // A mod the user dropped in by hand must survive everything.
    std::fs::create_dir_all(mods.join("HandMade")).unwrap();
    std::fs::write(mods.join("HandMade/file.txt"), b"mine").unwrap();

    let ctx = Ctx { paths: paths.clone(), http: reqwest::Client::new(), concurrency: 2, progress: progress::noop() };
    let mut inst = install(&game, mode);
    let info = deploy::inspect(&inst).await.unwrap();
    assert_eq!((info.target, info.changelist), (TargetName::Windows, 520140));

    let mut lock = LockFile::default();
    lock.mods.insert("ModA".into(), seed(&paths, "ModA", "1.0.0", false));
    lock.mods.insert("Feature".into(), seed(&paths, "Feature", "2.0.0", true));
    // Server-only mod: no Windows build, so it is skipped here.
    lock.mods.insert("ServerOnly".into(), LockedMod { version: "1.0.0".into(), ..Default::default() });

    let plan = deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap();
    assert_eq!(action(&plan, "ModA"), Action::Add);
    assert_eq!(plan.unmanaged, vec!["HandMade"]);
    assert_eq!(plan.skipped, vec!["ServerOnly"]);
    assert_eq!(std::fs::read_to_string(mods.join("ModA/Content/Paks/data.pak")).unwrap(), "ModA 1.0.0");
    assert!(mods.join("GameFeatures/Feature/Feature.uplugin").exists());
    assert!(mods.join("ModA/.smm").exists());
    let linked = std::fs::symlink_metadata(mods.join("ModA")).unwrap().file_type().is_symlink();
    assert_eq!(linked, mode == LinkMode::Symlink);

    // Applying again changes nothing.
    let plan = deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap();
    assert_eq!(plan.changes(), 0);

    // Update one mod, drop the other.
    lock.mods.insert("ModA".into(), seed(&paths, "ModA", "1.1.0", false));
    lock.mods.remove("Feature");
    let plan = deploy::plan(&inst, &info, &lock).await.unwrap();
    let a = plan.items.iter().find(|i| i.reference == "ModA").unwrap();
    assert_eq!((a.action, a.from.as_deref(), a.to.as_deref()), (Action::Update, Some("1.0.0"), Some("1.1.0")));
    assert_eq!(action(&plan, "Feature"), Action::Remove);
    deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap();
    assert_eq!(std::fs::read_to_string(mods.join("ModA/Content/Paks/data.pak")).unwrap(), "ModA 1.1.0");
    assert!(!mods.join("GameFeatures/Feature").exists());
    // The old version is still intact in the store (other profiles may use it).
    assert!(paths.store().join("ModA/1.0.0/Windows/ModA.uplugin").exists());

    // Mods off: everything managed goes, the hand-made mod stays.
    inst.vanilla = true;
    deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap();
    assert!(!mods.join("ModA").exists());
    assert_eq!(std::fs::read_to_string(mods.join("HandMade/file.txt")).unwrap(), "mine");
    assert!(paths.store().join("ModA/1.1.0/Windows/Content/Paks/data.pak").exists());
}

#[tokio::test]
async fn symlink_mode() {
    run(LinkMode::Symlink).await;
}

#[tokio::test]
async fn hardlink_mode() {
    run(LinkMode::Hardlink).await;
}

#[tokio::test]
async fn copy_mode() {
    run(LinkMode::Copy).await;
}

#[tokio::test]
async fn refuses_to_take_over_hand_installed_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(tmp.path().join("app"));
    let game = tmp.path().join("game");
    fake_game(&game);
    std::fs::create_dir_all(game.join("FactoryGame/Mods/ModA")).unwrap();
    let ctx = Ctx { paths: paths.clone(), http: reqwest::Client::new(), concurrency: 1, progress: progress::noop() };
    let inst = install(&game, LinkMode::Copy);
    let info = deploy::inspect(&inst).await.unwrap();
    let mut lock = LockFile::default();
    lock.mods.insert("ModA".into(), seed(&paths, "ModA", "1.0.0", false));
    let err = deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap_err().to_string();
    assert!(err.contains("installed by hand"), "{err}");
}

#[tokio::test]
async fn rejects_non_game_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let inst = install(tmp.path(), LinkMode::Copy);
    assert!(deploy::inspect(&inst).await.is_err());
}
