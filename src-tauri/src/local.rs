#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct Bundle {
    pub owner: String,
    pub folders: Vec<String>,
    pub id: u64,
    pub file: u64,
}
use super::*;
#[derive(Default, Clone, Serialize, Debug, PartialEq)]
pub struct Addon {
    #[serde(skip)]
    pub slug: String,
    pub optional: String,
    pub bundle: Option<Bundle>,
    pub name: String,
    pub version: String,
    pub toc: String,
    pub compatible: bool,
    /// The TOC only declares an earlier Forever interface.
    pub outdated: bool,
    pub camelot: Option<bool>,
    pub project: Option<u64>,
    /// The project comes from a link the user made (a .tuxforge.json
    /// holding just an ID), not from the TOC or a managed bundle.
    pub linked: bool,
    pub contract: Option<String>,
    pub requires: String,
    /// When the folder last changed (ms), roughly when it was installed or
    /// updated, for sorting.
    pub modified: u64,
}
/// The file in an addon folder holding its CurseForge link or bundle.
pub const LINK: &str = ".tuxforge.json";
/// The link file in `dir`. Under the app's earlier names it was
/// `.foreveranvil.json` or `.foreverforge.json`, which are still read until
/// an update writes the current one.
pub fn link_file(dir: &Path) -> PathBuf {
    let new = dir.join(LINK);
    if new.symlink_metadata().is_err() {
        for old in [".foreveranvil.json", ".foreverforge.json"] {
            if dir.join(old).symlink_metadata().is_ok() {
                return dir.join(old);
            }
        }
    }
    new
}
pub fn safe(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _-+.!()".contains(&b))
        && !s.ends_with([' ', '.'])
}
/// Whether the Questie in `questie_root` can load the QuestieDB in `db_root`.
/// QuestieDB accepts any requested contract from its minSupportedContract
/// (src/config.lua) up to its X-Contract-Version. Without that floor, only an
/// exact match is accepted.
pub fn questie_compatible(questie_root: &Path, db_root: &Path) -> Result<bool> {
    let number = |s: Option<String>| s.and_then(|v| v.trim().parse::<u32>().ok());
    let required = number(inspect(questie_root, "Questie")?.contract);
    let provided = number(inspect(db_root, "QuestieDB")?.contract);
    let (Some(required), Some(provided)) = (required, provided) else {
        return Ok(false);
    };
    let mut config = String::new();
    if let Ok(f) = fs::File::open(db_root.join("QuestieDB/src/config.lua")) {
        f.take(256 << 10).read_to_string(&mut config).ok();
    }
    let floor = config.lines().find_map(|l| {
        l.trim()
            .strip_prefix("config.minSupportedContract")?
            .trim()
            .strip_prefix('=')?
            .trim()
            .parse::<u32>()
            .ok()
    });
    Ok(match floor {
        Some(min) => (min..=provided).contains(&required),
        None => required == provided,
    })
}
pub fn directory(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}
pub fn detect() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    for steam in [
        ".local/share/Steam",
        ".steam/steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ] {
        let base = home.join(steam).join("steamapps");
        let prefix = base.join("compatdata");
        let mut roots = vec![prefix.join("2804293554")];
        if let Ok(entries) = prefix.read_dir() {
            roots.extend(entries.flatten().map(|e| e.path()))
        }
        for root in roots {
            for sub in [
                "pfx/drive_c/Program Files (x86)",
                "pfx/drive_c/Program Files",
            ] {
                let p = root
                    .join(sub)
                    .join("World of Warcraft/_forever_/Interface/AddOns");
                if directory(&p) {
                    return Some(p);
                }
            }
        }
    }
    None
}
pub fn root(path: &str) -> Result<PathBuf> {
    let p = Path::new(path).canonicalize()?;
    ensure!(
        p.ends_with("_forever_/Interface/AddOns") && directory(&p),
        "Select the Forever Interface/AddOns directory"
    );
    Ok(p)
}
type Fields = BTreeMap<String, String>;
fn fields(p: &Path) -> Result<Fields> {
    ensure!(p.symlink_metadata()?.is_file(), "Invalid TOC");
    // QuestieDB stores its entire database after the metadata header.
    let mut header = Vec::new();
    fs::File::open(p)?
        .take(256 * 1024)
        .read_to_end(&mut header)?;
    Ok(String::from_utf8_lossy(&header)
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| {
            let (k, v) = l.trim().strip_prefix("##")?.split_once(':')?;
            Some((k.trim().to_lowercase(), v.trim().to_owned()))
        })
        .collect())
}
/// The best fit among the interfaces a TOC declares.
fn fit(f: &Fields) -> game::Fit {
    let game = game::current();
    f.get("interface")
        .into_iter()
        .flat_map(|s| s.split([',', ' ', '\t']))
        .filter_map(|n| n.trim().parse::<u32>().ok())
        .map(|n| game.fit(n))
        .max()
        .unwrap_or(game::Fit::None)
}
fn supports(f: &Fields) -> bool {
    fit(f) != game::Fit::None
}
pub fn inspect(base: &Path, name: &str) -> Result<Addon> {
    let dir = base.join(name);
    ensure!(safe(name) && directory(&dir), "Invalid addon directory");
    let mut options = vec![];
    let mut camelot = None;
    for entry in dir.read_dir()? {
        let toc = entry?.file_name().into_string().unwrap_or_default();
        let Some(suffix) = toc.strip_prefix(name).and_then(|s| s.strip_suffix(".toc")) else {
            continue;
        };
        let f = fields(&dir.join(&toc))?;
        let rank = match suffix.to_ascii_lowercase().as_str() {
            "_forever" | "-forever" => 0,
            "_camelot" | "-camelot" => {
                camelot = Some(supports(&f));
                1
            }
            "" => 2,
            "_mainline" => 3,
            _ => 4,
        };
        options.push((rank, toc, f))
    }
    // A Forever TOC always wins. Among fallbacks, prefer ones that declare the
    // current interface, then an earlier Forever one.
    options.sort_by_key(|(r, t, f)| {
        let fallback = *r >= 1;
        (
            fallback && fit(f) == game::Fit::None,
            fallback && fit(f) != game::Fit::Current,
            *r,
            t.clone(),
        )
    });
    let (rank, toc, f) = options.into_iter().next().context("Missing TOC")?;
    let expected = match name {
        "Questie" => Some(334372),
        "QuestieDB" => Some(1696795),
        "GatherMate2" => Some(26120),
        "GatherMate2_Data"
            if f.get("author")
                .is_some_and(|s| s.split(",").any(|a| a.trim() == "Marrtin"))
                && f.get("dependencies").is_some_and(|s| s == "GatherMate2") =>
        {
            Some(350035)
        }
        _ => None,
    };
    let project = match f.get("x-curse-project-id") {
        Some(id) => {
            let n = id.parse()?;
            ensure!(expected.is_none_or(|v| v == n), "Conflicting project ID");
            Some(n)
        }
        None => expected.or_else(|| {
            let p = link_file(&dir);
            if p.symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() < 64)
            {
                serde_json::from_slice(&fs::read(p).ok()?).ok()
            } else {
                None
            }
        }),
    };
    let marker = link_file(&dir);
    let bundle: Option<Bundle> = if marker
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 65536)
    {
        serde_json::from_slice(&fs::read(marker)?).ok()
    } else {
        None
    };
    if let Some(b) = &bundle {
        ensure!(
            b.folders.iter().all(|s| safe(s))
                && b.folders.contains(&b.owner)
                && b.folders.iter().any(|s| s == name)
                && project.is_none_or(|v| v == b.id),
            "Invalid bundle membership"
        )
    }
    let linked = bundle.is_none()
        && project.is_some()
        && expected.is_none()
        && !f.contains_key("x-curse-project-id");
    let project = bundle.as_ref().map(|b| b.id).or(project);
    Ok(Addon {
        slug: String::new(),
        optional: f.get("optionaldeps").cloned().unwrap_or_default(),
        bundle,
        name: name.into(),
        version: f.get("version").cloned().unwrap_or_default(),
        toc,
        compatible: rank < 4 && supports(&f),
        outdated: rank < 4 && fit(&f) == game::Fit::Outdated,
        camelot,
        project,
        linked,
        contract: f
            .get(if name == "Questie" {
                "x-questiedb-contract"
            } else {
                "x-contract-version"
            })
            .cloned(),
        requires: f
            .get("dependencies")
            .or(f.get("requireddeps"))
            .cloned()
            .unwrap_or_default(),
        modified: dir
            .symlink_metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64),
    })
}
pub fn scan(base: &Path) -> Result<Vec<Addon>> {
    let mut rows = vec![];
    for e in base.read_dir()? {
        let name = e?.file_name().to_string_lossy().to_string();
        // The in-game addon the app writes itself isn't managed as an addon.
        if name == ingame::FOLDER && ingame::managed(&base.join(&name)) {
            continue;
        }
        if let Ok(a) = inspect(base, &name) {
            if a.bundle.as_ref().is_none_or(|b| b.owner == a.name) {
                rows.push(a)
            }
        }
    }
    rows.sort_by_key(|a| a.name.clone());
    Ok(rows)
}
pub fn number(s: &str) -> Result<Vec<u64>> {
    let mut v = s
        .trim_start_matches(['v', 'V'])
        .split(['.', '-'])
        .map(str::parse)
        .collect::<std::result::Result<Vec<u64>, _>>()?;
    while v.last() == Some(&0) {
        v.pop();
    }
    Ok(v)
}
pub fn validate(base: &Path, incoming: &Path, upgrade: bool) -> Result<Vec<String>> {
    let mut names = vec![];
    for e in incoming.read_dir()? {
        let n = e?
            .file_name()
            .into_string()
            .map_err(|_| anyhow!("Invalid name"))?;
        let new = inspect(incoming, &n)?;
        let old = inspect(base, &n)?;
        ensure!(
            new.compatible,
            "{n} does not support interface {}",
            game::current().interface()
        );
        if let Some(b) = &new.bundle {
            let prior = old
                .bundle
                .as_ref()
                .context("Current folder is no longer managed by this bundle")?;
            ensure!(
                prior.id == b.id && prior.owner == b.owner && prior.folders == b.folders,
                "Bundle ownership changed for {n}"
            );
            ensure!(
                !upgrade || b.file > prior.file,
                "Older or identical bundle release"
            );
            for member in &b.folders {
                ensure!(
                    inspect(incoming, member)?.bundle.as_ref() == Some(b)
                        && inspect(base, member)?.bundle.as_ref() == Some(prior),
                    "Incomplete bundle at {member}"
                )
            }
        } else if old.bundle.is_some() {
            return Err(anyhow!("Cannot replace a managed bundle member separately"));
        } else if upgrade {
            ensure!(
                number(&new.version)? >= number(&old.version)?,
                "Would downgrade {n}"
            );
        }
        validate_requirements(base, incoming, &new)?;
        names.push(n)
    }
    ensure!(!names.is_empty(), "Empty package");
    if names
        .iter()
        .any(|s| matches!(s.as_str(), "Questie" | "QuestieDB"))
        && directory(&base.join("QuestieDB"))
        && directory(&base.join("Questie"))
    {
        let root = |n: &str| {
            if incoming.join(n).exists() {
                incoming
            } else {
                base
            }
        };
        ensure!(
            questie_compatible(root("Questie"), root("QuestieDB"))?,
            "Questie and QuestieDB contracts are incompatible. Update both together."
        )
    }
    Ok(names)
}

pub fn validate_requirements(base: &Path, incoming: &Path, new: &Addon) -> Result<()> {
    for dep in new
        .requires
        .split(',')
        .map(str::trim)
        .filter(|d| !d.is_empty() && !d.starts_with("Blizzard_"))
    {
        ensure!(
            safe(dep) && (directory(&incoming.join(dep)) || directory(&base.join(dep))),
            "Missing dependency {dep}"
        )
    }
    Ok(())
}
