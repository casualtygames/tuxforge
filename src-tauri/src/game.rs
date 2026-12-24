//! The WoW Forever client version the player has installed.
//!
//! Battle.net records every installed flavor in `World of Warcraft/.build.info`,
//! and each flavor folder names its product in `.flavor.info` (`wowf` for
//! Forever). The client version, such as 1.60.1.71619, gives both the
//! CurseForge game version tag (1.60.1) and the TOC interface number (16001).
use super::*;
use std::sync::RwLock;

/// The first Forever interface. TOCs and releases from this one up to the
/// installed client count as Forever; anything below (Classic Era's 11507,
/// for example) is a different game.
pub const FIRST: u32 = 16000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Game {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// False when the client files could not be read and the fallback is used.
    pub detected: bool,
}
impl Game {
    /// What the app assumed before detection existed.
    pub const FALLBACK: Game = Game {
        major: 1,
        minor: 60,
        patch: 1,
        detected: false,
    };
    /// The CurseForge game version tag, such as 1.60.1.
    pub fn tag(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
    /// The TOC interface number, such as 16001.
    pub fn interface(&self) -> u32 {
        self.major * 10000 + self.minor * 100 + self.patch
    }
    /// How well a TOC interface or CurseForge tag fits this client.
    pub fn fit(&self, interface: u32) -> Fit {
        if interface == self.interface() {
            Fit::Current
        } else if (FIRST..self.interface()).contains(&interface) {
            Fit::Outdated
        } else {
            Fit::None
        }
    }
    /// The fit of a CurseForge game version tag such as "1.60.1".
    pub fn fit_tag(&self, tag: &str) -> Fit {
        parse(tag).map_or(Fit::None, |g| self.fit(g.interface()))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    None,
    /// Built for an earlier Forever patch.
    Outdated,
    Current,
}

static CURRENT: RwLock<Game> = RwLock::new(Game::FALLBACK);
pub fn current() -> Game {
    *CURRENT.read().unwrap()
}
/// Reads the client version for the AddOns folder and makes it current.
pub fn refresh(addons: &Path) -> Game {
    let game = detect(addons).unwrap_or(Game::FALLBACK);
    *CURRENT.write().unwrap() = game;
    game
}

/// Parses "1.60.1" or "1.60.1.71619" into a version, ignoring the build.
fn parse(version: &str) -> Option<Game> {
    let mut parts = version.trim().split('.').map(|p| p.parse::<u32>().ok());
    let (major, minor, patch) = (parts.next()??, parts.next()??, parts.next()??);
    (major < 100 && minor < 100 && patch < 100).then_some(Game {
        major,
        minor,
        patch,
        detected: true,
    })
}
fn read_small(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(64 << 10)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}
/// Finds the client version for `product` in a .build.info table.
fn build_version(build_info: &str, product: &str) -> Option<Game> {
    let mut lines = build_info.lines();
    let columns: Vec<&str> = lines
        .next()?
        .split('|')
        .map(|c| c.split('!').next().unwrap_or(""))
        .collect();
    let col = |name: &str| columns.iter().position(|c| *c == name);
    let (product_col, version_col) = (col("Product")?, col("Version")?);
    let active_col = col("Active");
    let rows: Vec<Vec<&str>> = lines
        .map(|l| l.split('|').collect::<Vec<_>>())
        .filter(|r| r.get(product_col) == Some(&product))
        .collect();
    // Prefer the active install of this flavor.
    rows.iter()
        .find(|r| active_col.is_some_and(|c| r.get(c) == Some(&"1")))
        .or(rows.first())
        .and_then(|r| parse(r.get(version_col)?))
}
fn detect(addons: &Path) -> Option<Game> {
    // AddOns is <WoW>/_forever_/Interface/AddOns.
    let flavor = addons.parent()?.parent()?;
    let product = read_small(&flavor.join(".flavor.info"))
        .and_then(|t| t.lines().nth(1).map(|l| l.trim().to_string()))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "wowf".into());
    let game = build_version(&read_small(&flavor.parent()?.join(".build.info"))?, &product)?;
    (game.interface() >= FIRST).then_some(game)
}

#[test]
fn reads_build_info() {
    let info = "Branch!STRING:0|Active!DEC:1|Build Key!HEX:16|Version!STRING:0|Product!STRING:0\n\
us|1|aa|2.5.6.71321|wow_anniversary\n\
us|0|bb|1.60.0.70000|wowf\n\
us|1|cc|1.60.1.71619|wowf\n";
    let g = build_version(info, "wowf").unwrap();
    assert_eq!((g.tag(), g.interface()), ("1.60.1".into(), 16001));
    assert_eq!(build_version(info, "wow_anniversary").unwrap().tag(), "2.5.6");
    assert!(build_version(info, "wow").is_none());
}
#[test]
fn fits() {
    let g = parse("1.60.2.72000").unwrap();
    assert_eq!(g.interface(), 16002);
    assert_eq!(g.fit(16002), Fit::Current);
    assert_eq!(g.fit(16001), Fit::Outdated);
    assert_eq!(g.fit(16003), Fit::None);
    assert_eq!(g.fit(11507), Fit::None);
    assert_eq!(g.fit_tag("1.60.1"), Fit::Outdated);
    assert_eq!(g.fit_tag("1.15.9"), Fit::None);
    assert_eq!(g.fit_tag("12.1.7"), Fit::None);
    assert_eq!(parse("1.60"), None);
}
#[test]
fn detects_install() {
    let tmp = tempfile::tempdir().unwrap();
    let addons = tmp.path().join("World of Warcraft/_forever_/Interface/AddOns");
    fs::create_dir_all(&addons).unwrap();
    assert_eq!(detect(&addons), None);
    fs::write(
        tmp.path().join("World of Warcraft/.build.info"),
        "Active!DEC:1|Version!STRING:0|Product!STRING:0\n1|1.60.1.71619|wowf\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("World of Warcraft/_forever_/.flavor.info"),
        "Product Flavor!STRING:0\nwowf\n",
    )
    .unwrap();
    assert_eq!(detect(&addons).unwrap().interface(), 16001);
}
