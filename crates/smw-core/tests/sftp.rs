//! Deploys to a real SSH server. Ignored by default: `scripts/test-sftp.sh` starts a throwaway
//! container and runs these with the environment they need.
//!
//! `SMW_SFTP_SHELL`  host:port of an sshd with a normal shell and `unzip`
//! `SMW_SFTP_ONLY`   host:port of an sshd restricted to SFTP, with a different host key
//! `SMW_SFTP_USER`, `SMW_SFTP_PASS`, `SMW_SFTP_KEY` (private key file), `SMW_SFTP_ROOT`

use smw_core::deploy::{self, Action, Ctx};
use smw_core::model::*;
use smw_core::paths::AppPaths;
use smw_core::secrets::{self, Secret};
use smw_core::target::sftp;
use smw_core::{cache, progress};
use std::io::Write;

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set; run scripts/test-sftp.sh"))
}

fn addr(k: &str) -> (String, u16) {
    let v = env(k);
    let (h, p) = v.rsplit_once(':').unwrap();
    (h.to_string(), p.parse().unwrap())
}

fn seed(paths: &AppPaths, reference: &str, version: &str, game_feature: bool) -> LockedMod {
    let dest = cache::archive_path(paths, reference, version, "LinuxServer");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&dest).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file(format!("{reference}.uplugin"), opts).unwrap();
    write!(zip, r#"{{"SemVersion":"{version}","GameFeature":{game_feature}}}"#).unwrap();
    zip.start_file("Content/Paks/a file with spaces.pak", opts).unwrap();
    zip.write_all(format!("{reference} {version}").as_bytes()).unwrap();
    zip.start_file("Binaries/Linux/big.so", opts).unwrap();
    zip.write_all(&vec![7u8; 3_000_000]).unwrap();
    zip.finish().unwrap();
    let hash = cache::sha256_file(&dest).unwrap();
    let mut m = LockedMod { version: version.into(), ..Default::default() };
    m.targets.insert("LinuxServer".into(), LockedTarget { hash, link: "http://127.0.0.1:9/unused".into(), size: Some(1) });
    m
}

async fn install(id: &str, which: &str, auth: Auth, shell: bool, sub: &str) -> Install {
    let (host, port) = addr(which);
    let host_key = sftp::probe_host_key(&host, port).await.unwrap();
    assert!(host_key.starts_with("SHA256:"), "{host_key}");
    Install {
        id: id.into(),
        name: id.into(),
        location: Location::Sftp {
            host,
            port,
            user: env("SMW_SFTP_USER"),
            auth,
            root: format!("{}/{sub}", env("SMW_SFTP_ROOT")),
            host_key: Some(host_key),
        },
        profile: "Default".into(),
        vanilla: false,
        link_mode: LinkMode::Auto,
        launcher: None,
        launch_command: None,
        shell: ShellOpts { enabled: shell, post_apply: shell.then(|| "echo restarted > \"$HOME/restarted\"".to_string()) },
        info: None,
        applied: None,
    }
}

async fn read(inst: &Install, rel: &str) -> Option<String> {
    use smw_core::target::TargetFs;
    let r = deploy::connect(inst).await.unwrap();
    let out = if r.exists(rel).await.unwrap() { Some(String::from_utf8(r.read(rel).await.unwrap()).unwrap()) } else { None };
    r.close().await;
    out
}

async fn round_trip(inst: Install) {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(tmp.path().join("app"));
    let ctx = Ctx { paths: paths.clone(), http: reqwest::Client::new(), concurrency: 3, progress: progress::noop() };
    let info = deploy::inspect(&inst).await.unwrap();
    assert_eq!((info.target, info.changelist), (TargetName::LinuxServer, 520140));

    let mut lock = LockFile::default();
    lock.mods.insert("ModA".into(), seed(&paths, "ModA", "1.0.0", false));
    lock.mods.insert("Feature".into(), seed(&paths, "Feature", "2.0.0", true));

    let plan = deploy::plan(&inst, &info, &lock).await.unwrap();
    assert_eq!(plan.changes(), 2);
    assert_eq!(plan.unmanaged, vec!["HandMade"]);
    deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap();
    let pak = "FactoryGame/Mods/ModA/Content/Paks/a file with spaces.pak";
    assert_eq!(read(&inst, pak).await.as_deref(), Some("ModA 1.0.0"));
    assert_eq!(read(&inst, "FactoryGame/Mods/ModA/.smm").await, Some(lock.mods["ModA"].targets["LinuxServer"].hash.clone()));
    assert!(read(&inst, "FactoryGame/Mods/GameFeatures/Feature/Feature.uplugin").await.is_some());
    assert_eq!(deploy::plan(&inst, &info, &lock).await.unwrap().changes(), 0);

    lock.mods.insert("ModA".into(), seed(&paths, "ModA", "1.1.0", false));
    lock.mods.remove("Feature");
    let plan = deploy::apply(&ctx, &inst, &info, &lock, false).await.unwrap();
    assert_eq!(plan.items.iter().find(|i| i.reference == "ModA").unwrap().action, Action::Update);
    assert_eq!(read(&inst, pak).await.as_deref(), Some("ModA 1.1.0"));
    assert!(read(&inst, "FactoryGame/Mods/GameFeatures/Feature/Feature.uplugin").await.is_none());
    assert_eq!(read(&inst, "FactoryGame/Mods/HandMade/file.txt").await.as_deref(), Some("mine\n"));

    let mut off = inst.clone();
    off.vanilla = true;
    deploy::apply(&ctx, &off, &info, &lock, false).await.unwrap();
    assert!(read(&inst, "FactoryGame/Mods/ModA/ModA.uplugin").await.is_none());
    assert_eq!(read(&inst, "FactoryGame/Mods/HandMade/file.txt").await.as_deref(), Some("mine\n"));
}

#[tokio::test]
#[ignore]
async fn password_with_shell_unpack() {
    secrets::use_memory();
    secrets::set("pw-shell", &Secret::new(env("SMW_SFTP_PASS"))).unwrap();
    let inst = install("pw-shell", "SMW_SFTP_SHELL", Auth::Password, true, "a").await;
    round_trip(inst.clone()).await;
    // The post-deploy command ran in the server's shell.
    let r = deploy::connect(&inst).await.unwrap();
    let (code, out) = r.exec("cat \"$HOME/restarted\"").await.unwrap();
    assert_eq!((code, out.trim()), (0, "restarted"));
    r.close().await;
}

#[tokio::test]
#[ignore]
async fn key_file_without_shell() {
    secrets::use_memory();
    // Shell extras are switched on, but this server has no shell: it must fall back to plain
    // file upload on its own.
    let mut inst = install("key-sftp", "SMW_SFTP_ONLY", Auth::Key { path: env("SMW_SFTP_KEY") }, true, "b").await;
    inst.shell.post_apply = None;
    round_trip(inst).await;
}

#[tokio::test]
#[ignore]
async fn password_file_upload() {
    secrets::use_memory();
    secrets::set("pw-files", &Secret::new(env("SMW_SFTP_PASS"))).unwrap();
    let inst = install("pw-files", "SMW_SFTP_SHELL", Auth::Password, false, "c").await;
    round_trip(inst).await;
}

#[tokio::test]
#[ignore]
async fn wrong_password_and_changed_host_key_are_refused() {
    secrets::use_memory();
    secrets::set("bad", &Secret::new("not the password")).unwrap();
    let mut inst = install("bad", "SMW_SFTP_SHELL", Auth::Password, false, "a").await;
    let err = deploy::inspect(&inst).await.unwrap_err().to_string();
    assert!(err.contains("rejected the login"), "{err}");

    // Same stored fingerprint, but the server behind the address now has another key.
    secrets::set("bad", &Secret::new(env("SMW_SFTP_PASS"))).unwrap();
    let (host, port) = addr("SMW_SFTP_ONLY");
    if let Location::Sftp { host: h, port: p, .. } = &mut inst.location {
        (*h, *p) = (host, port);
    }
    let err = deploy::inspect(&inst).await.unwrap_err().to_string();
    assert!(err.contains("has changed"), "{err}");
}
