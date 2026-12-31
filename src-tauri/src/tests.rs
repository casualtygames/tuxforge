use super::*;
fn addon(dir: &Path, n: &str, suffix: &str, v: &str, interface: &str) {
    let d = dir.join(n);
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join(format!("{n}{suffix}.toc")),
        format!("\u{feff}## Interface: {interface}\r\n## Version: {v}\n"),
    )
    .unwrap()
}
#[test]
fn priority() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    addon(d, "Questie", "_Camelot", "1", "16001");
    addon(d, "Questie", "_Forever", "2", "16001,120107");
    let a = inspect(d, "Questie").unwrap();
    assert_eq!(a.camelot, Some(true));
    assert_eq!(a.version, "2");
    assert!(a.compatible);
    addon(d, "Questie", "_Forever", "3", "116001");
    assert!(!inspect(d, "Questie").unwrap().compatible);
    addon(d, "Data", "_Mainline", "1", "16001");
    assert!(inspect(d, "Data").unwrap().compatible)
}
#[test]
fn backup_and_reverse() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("AddOns");
    let stage = tmp.path().join("incoming");
    for n in ["First", "Second"] {
        addon(&base, n, "", "1", "16001");
        addon(&stage, n, "", "2", "16001")
    }
    commit(&base, &stage, true).unwrap();
    let id = backups(&base).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let backup = history(&base).join(id);
    assert_eq!(inspect(&backup, "First").unwrap().version, "1");
    assert_eq!(inspect(&base, "Second").unwrap().version, "2");
    std::thread::sleep(std::time::Duration::from_millis(3));
    commit(&base, &backup, false).unwrap();
    assert!(scan(&base).unwrap().iter().all(|a| a.version == "1"))
}
#[test]
fn contract() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let stage = base.join("incoming");
    addon(base, "Questie", "", "1", "16001");
    addon(
        base,
        "QuestieDB",
        "",
        "1\n## X-Contract-Version: 4",
        "16001",
    );
    addon(
        &stage,
        "Questie",
        "",
        "2\n## X-QuestieDB-Contract: 5",
        "16001",
    );
    assert!(validate(base, &stage, true).is_err());
    addon(
        &stage,
        "QuestieDB",
        "",
        "2\n## X-Contract-Version: 5",
        "16001",
    );
    assert!(validate(base, &stage, true).is_ok())
}
#[test]
fn contract_range() {
    // Questie v12.22.0 asks for 6; QuestieDB v1.1.16 provides 7 and accepts 1 to 7.
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let stage = base.join("incoming");
    addon(base, "Questie", "", "1\n## X-QuestieDB-Contract: 4", "16001");
    addon(base, "QuestieDB", "", "1\n## X-Contract-Version: 4", "16001");
    addon(&stage, "Questie", "", "2\n## X-QuestieDB-Contract: 6", "16001");
    addon(&stage, "QuestieDB", "", "2\n## X-Contract-Version: 7", "16001");
    // No floor published: exact match only.
    assert!(validate(base, &stage, true).is_err());
    let config = stage.join("QuestieDB/src");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("config.lua"), "config.contractVersion = 7\nconfig.minSupportedContract = 1\n").unwrap();
    assert!(validate(base, &stage, true).is_ok());
    // A floor above the requested contract refuses it.
    fs::write(config.join("config.lua"), "config.minSupportedContract = 7\n").unwrap();
    assert!(validate(base, &stage, true).is_err());
    // A request above what QuestieDB provides is refused.
    addon(&stage, "Questie", "", "2\n## X-QuestieDB-Contract: 8", "16001");
    fs::write(config.join("config.lua"), "config.minSupportedContract = 1\n").unwrap();
    assert!(validate(base, &stage, true).is_err());
}
fn zipfile(name: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"## Interface: 16001\n## Version: 2").unwrap();
    z.finish().unwrap().into_inner()
}
#[test]
fn zip_safety() {
    for name in [
        "Questie/../bad",
        "/tmp/bad",
        "Questie/..\\bad",
        "Other/Other.toc",
        "Questie/C:bad",
        "Questie/Questie.toc",
    ] {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(
            unpack(&zipfile(name), temp.path(), "Questie").is_ok(),
            name == "Questie/Questie.toc"
        )
    }
}
#[test]
fn version_order() {
    assert!(number("v12.10.0").unwrap() > number("12.9.5").unwrap());
    assert!(number("2-beta").is_err())
}
#[test]
#[ignore = "requires a copy of the original addon metadata"]
fn installed_metadata_fixture() {
    let Some(dir) = std::env::var_os("FORGE_TOC_FIXTURE") else {
        return;
    };
    let rows = scan(Path::new(&dir)).unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[1].project, Some(350035));
    for (a, v) in rows
        .iter()
        .zip(["1.52.5", "v2026-10-17", "12.6.2", "1.0.11"])
    {
        println!("{} {} {}", a.name, a.version, a.toc);
        assert_eq!(a.version, v);
        assert!(a.compatible)
    }
    assert_eq!(rows[3].contract.as_deref(), Some("4"));
}
#[test]
fn rejects_zip_symlink() {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.add_symlink(
        "Questie/Questie.toc",
        "/etc/passwd",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    let bytes = z.finish().unwrap().into_inner();
    let dir = tempfile::tempdir().unwrap();
    assert!(unpack(&bytes, dir.path(), "Questie").is_err());
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}
#[test]
fn failed_preflight_preserves_every_folder() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("AddOns");
    let incoming = temp.path().join("stage");
    for n in ["Questie", "Second"] {
        addon(&base, n, "", "2", "16001");
        addon(&incoming, n, "", "3", "16001")
    }
    addon(&incoming, "Second", "", "1", "16001");
    assert!(commit(&base, &incoming, true).is_err());
    assert_eq!(
        scan(&base)
            .unwrap()
            .iter()
            .filter(|a| a.version == "2")
            .count(),
        2
    );
    assert!(backups(&base).unwrap().is_empty());
}

#[test]
#[ignore = "live public services and copied TOCs required"]
fn public_round_trip() -> Result<()> {
    let src = PathBuf::from(std::env::var("FORGE_TOC_FIXTURE")?);
    let temp = tempfile::tempdir()?;
    let base = temp.path().join("AddOns");
    for a in scan(&src)? {
        let dir = base.join(&a.name);
        fs::create_dir_all(&dir)?;
        fs::copy(src.join(&a.name).join(&a.toc), dir.join(a.toc))?;
    }
    let before = scan(&base)?;
    assert_eq!(before.len(), 4);
    let result = api::check(&base, true, &|_, _, _| {})?;
    println!("{result}");
    let selection: BTreeMap<String, Value> = serde_json::from_value(result["results"].clone())?;
    assert_eq!(selection.len(), 4);
    assert!(selection.values().all(|v| v["newer"] == true));
    api::update(&base, selection)?;
    let after = scan(&base)?;
    assert_eq!(after.len(), 4);
    for (a, b) in after.iter().zip(&before) {
        assert_eq!(a.name, b.name);
        assert!(a.compatible && number(&a.version)? > number(&b.version)?)
    }
    let id = backups(&base)?[0]["id"].as_str().unwrap().to_owned();
    commit(&base, &history(&base).join(id), false)?;
    assert_eq!(scan(&base)?, before);
    Ok(())
}

#[test]
#[ignore = "local copies of public release archives"]
fn real_bundles() -> Result<()> {
    for (file, id, slug) in [("details", 61284, "details"), ("bagnon", 1592, "bagnon")] {
        let bytes = fs::read(format!("target/{file}.zip"))?;
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("base");
        fs::create_dir(&base)?;
        let a = Addon {
            slug: slug.into(),
            project: Some(id),
            ..Default::default()
        };
        let plan = api::inspect_release(&bytes, &base, &a, id, 100, String::new(), true, false)?;
        println!("{plan}");
        let rows = scan(&base)?;
        assert_eq!(rows.len(), 1);
        assert!(rows[0].name.eq_ignore_ascii_case(slug));
        assert!(rows[0].bundle.as_ref().unwrap().folders.len() > 1);
        let stage = temp.path().join("stage");
        fs::create_dir(&stage)?;
        api::inspect_release(&bytes, &stage, &rows[0], id, 101, String::new(), true, false)?;
        commit(&base, &stage, true)?;
        assert_eq!(scan(&base)?[0].bundle.as_ref().unwrap().file, 101);
        let backup = backups(&base)?[0]["id"].as_str().unwrap().to_string();
        commit(&base, &history(&base).join(backup), false)?;
        assert_eq!(scan(&base)?, rows)
    }
    Ok(())
}

#[test]
fn unknown_layout_and_mixed_interfaces() -> Result<()> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n,toc) in [("Core","## Interface: 16001\n## X-Curse-Project-ID: 55\n## OptionalDeps: Extra\n## Dependencies: Lib"),("Extra","## Interface: 16001"),("Lib","## Interface: 16001"),("Retail","## Interface: 120107")]{
zip.start_file(format!("{n}/{n}.toc"),zip::write::SimpleFileOptions::default())?;
zip.write_all(toc.as_bytes())?;
}
    let bytes = zip.finish()?.into_inner();
    let tmp = tempfile::tempdir()?;
    let plan = api::inspect_release(
        &bytes,
        tmp.path(),
        &Addon::default(),
        55,
        20,
        "test".into(),
        true,
        false,
    )?;
    assert_eq!(plan["folders"], json!(["Core", "Extra", "Lib"]));
    assert_eq!(plan["modules"][1]["role"], "Optional");
    assert_eq!(plan["modules"][2]["role"], "Required");
    assert!(!tmp.path().join("Retail").exists());
    assert!(plan["skipped"]["Retail"].is_string());
    assert_eq!(scan(tmp.path())?.len(), 1);
    Ok(())
}
#[test]
fn delete_backup_stays_inside() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    let outside = tmp.path().join("keep");
    fs::create_dir(&outside)?;
    fs::write(outside.join("data"), vec![0u8; 5000])?;
    let backup = history(&base).join("1700000000000");
    addon(&backup, "Demo", "", "1", "16001");
    fs::write(backup.join("Demo/file"), vec![0u8; 1000])?;
    std::os::unix::fs::symlink(&outside, backup.join("Demo/link"))?;
    // The link counts as a link, not as the 5000 bytes it points at.
    let total = size(&backup);
    assert!(total >= 1000 && total < 5000, "size {total}");
    for bad in ["", "../keep", "12a", "1700000000001"] {
        assert!(delete_backup(&base, bad).is_err(), "{bad}");
    }
    delete_backup(&base, "1700000000000")?;
    assert!(!backup.exists());
    assert!(outside.join("data").exists());
    Ok(())
}
#[test]
fn prune_only_old_backups() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    let day: u128 = 86_400_000;
    let now = 100 * day;
    // 31 days old goes; 29 and 1 day old stay.
    for age in [31, 29, 1] {
        addon(&history(&base).join((now - age * day).to_string()), "Demo", "", "1", "16001");
    }
    let future = history(&base).join((now + day).to_string());
    addon(&future, "Demo", "", "1", "16001");
    let other = history(&base).join("notes");
    fs::create_dir_all(&other)?;
    assert_eq!(prune_backups(&base, 30, now)?, 1);
    assert!(!history(&base).join((now - 31 * day).to_string()).exists());
    assert!(history(&base).join((now - 29 * day).to_string()).exists());
    assert!(future.exists() && other.exists());
    assert!(prune_backups(&base, 0, now).is_err());
    Ok(())
}
#[test]
fn uninstall_and_reinstall_bundle() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    let bundle = Bundle {
        owner: "Bag".into(),
        folders: vec!["Bag".into(), "BagLib".into()],
        id: 7,
        file: 70,
    };
    for n in ["Bag", "BagLib"] {
        addon(&base, n, "", "1", "16001");
        fs::write(
            base.join(n).join(".tuxforge.json"),
            serde_json::to_vec(&bundle)?,
        )?;
    }
    addon(&base, "Other", "", "1", "16001");
    // Members go with their owner, never alone.
    assert!(uninstall(&base, "BagLib").is_err());
    uninstall(&base, "Bag")?;
    assert!(!base.join("Bag").exists() && !base.join("BagLib").exists());
    assert!(base.join("Other").exists());
    let list = backups(&base)?;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["removed"], true);
    let dir = backup_dir(&base, list[0]["id"].as_str().unwrap())?;
    // A folder that came back (even in another case) blocks reinstall.
    fs::create_dir(base.join("baglib"))?;
    assert!(reinstall(&base, &dir).is_err());
    assert!(dir.join("Bag").exists() && !base.join("Bag").exists());
    fs::remove_dir(base.join("baglib"))?;
    reinstall(&base, &dir)?;
    assert_eq!(inspect(&base, "BagLib")?.bundle, Some(bundle));
    assert!(!dir.exists());
    assert!(backups(&base)?.is_empty());
    Ok(())
}
#[test]
fn update_backups_still_restore() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    let stage = tmp.path().join("stage");
    addon(&base, "Demo", "", "1", "16001");
    addon(&stage, "Demo", "", "2", "16001");
    commit(&base, &stage, true)?;
    let list = backups(&base)?;
    assert_eq!(list[0]["removed"], false);
    Ok(())
}
#[test]
fn links_are_markers_only() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    addon(&base, "Loose", "", "1", "16001");
    addon(&base, "Tagged", "", "1\n## X-Curse-Project-ID: 55", "16001");
    let loose = inspect(&base, "Loose")?;
    assert_eq!((loose.project, loose.linked), (None, false));
    fs::write(base.join("Loose/.tuxforge.json"), "123")?;
    let loose = inspect(&base, "Loose")?;
    assert_eq!((loose.project, loose.linked), (Some(123), true));
    discover::unlink(&base, "Loose")?;
    assert_eq!(inspect(&base, "Loose")?.project, None);
    // Links made under the app's earlier names still count, and unlink.
    for old in [".foreveranvil.json", ".foreverforge.json"] {
        fs::write(base.join("Loose").join(old), "124")?;
        assert_eq!(inspect(&base, "Loose")?.project, Some(124));
        discover::unlink(&base, "Loose")?;
        assert!(!base.join("Loose").join(old).exists() && inspect(&base, "Loose")?.project.is_none());
    }
    // A TOC's own project ID is not a link and can't be removed.
    let tagged = inspect(&base, "Tagged")?;
    assert_eq!((tagged.project, tagged.linked), (Some(55), false));
    assert!(discover::unlink(&base, "Tagged").is_err());
    Ok(())
}
#[test]
#[ignore = "requires the live catalogue, CFWidget and CurseForge"]
fn live_link() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    addon(&base, "Leatrix_Maps", "", "1.0.0", "16001");
    let found = discover::suggest(&json!({"name":"Leatrix_Maps"}))?;
    println!("{found}");
    assert!(found
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"] == 298842 && s["folderMatch"] == true));
    // A project without a Leatrix_Maps folder is refused and leaves no link.
    assert!(discover::link(&base, &json!({"name":"Leatrix_Maps","target":"details"})).is_err());
    assert_eq!(inspect(&base, "Leatrix_Maps")?.project, None);
    let plan = discover::link(
        &base,
        &json!({"name":"Leatrix_Maps","target":"https://www.curseforge.com/wow/addons/leatrix-maps"}),
    )?;
    println!("{plan}");
    let a = inspect(&base, "Leatrix_Maps")?;
    assert_eq!((a.project, a.linked), (Some(298842), true));
    assert_eq!(plan["newer"], true);
    Ok(())
}

/// Host programs don't inherit the AppImage's library paths. Meaningful
/// when run with APPDIR, APPIMAGE and LD_LIBRARY_PATH set.
#[test]
fn host_programs_get_a_clean_environment() {
    let out = host_command("env").output().unwrap();
    let env = String::from_utf8_lossy(&out.stdout);
    if let (Some(appdir), Some(_)) = (std::env::var_os("APPDIR"), std::env::var_os("APPIMAGE")) {
        let appdir = appdir.to_string_lossy().to_string();
        assert!(!env.lines().any(|l| l.starts_with("LD_LIBRARY_PATH=")), "{env}");
        assert!(!env.lines().any(|l| l.contains(&appdir)), "{env}");
        assert!(env.lines().any(|l| l.starts_with("PATH=")));
    }
}
