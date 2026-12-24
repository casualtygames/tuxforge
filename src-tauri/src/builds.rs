//! Published WoW Forever talent builds: ForeverTalent's leveling builds,
//! looked up when asked, and Icy Veins calculator links, decoded with Icy
//! Veins' static talent data. Responses are kept for an hour.
use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ICY_VEINS_DATA: &str = "https://static.icy-veins.com/r2/icydb/wowf/talents";
const FOREVER_TALENTS: &str = "https://forevertalents.net";
const KEEP: Duration = Duration::from_secs(3600);
const CLASSES: [&str; 9] = ["druid", "hunter", "mage", "paladin", "priest", "rogue", "shaman", "warlock", "warrior"];

fn client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("ForeverForge/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

/// A page's text, from the cache when fetched within the last hour.
fn get(client: &reqwest::blocking::Client, url: &str) -> Result<String> {
    static CACHE: Mutex<Option<HashMap<String, (Instant, String)>>> = Mutex::new(None);
    if let Some((at, text)) = CACHE.lock().unwrap().get_or_insert_default().get(url) {
        if at.elapsed() < KEEP {
            return Ok(text.clone());
        }
    }
    let response = client.get(url).send()?;
    ensure!(response.status().is_success(), "{url} answered {}", response.status());
    let text = response.text()?;
    CACHE.lock().unwrap().get_or_insert_default().insert(url.to_string(), (Instant::now(), text.clone()));
    Ok(text)
}

/// Every value of `attr="..."` in `html`, with its position.
fn attributes<'a>(html: &'a str, attr: &str) -> Vec<(usize, &'a str)> {
    let needle = format!("{attr}=\"");
    let mut out = vec![];
    let mut from = 0;
    while let Some(i) = html[from..].find(&needle) {
        let start = from + i + needle.len();
        let Some(len) = html[start..].find('"') else { break };
        out.push((start, &html[start..start + len]));
        from = start + len;
    }
    out
}

/// Icy Veins talent letters -> TraitNode IDs, per data version and class.
fn icy_veins_nodes(client: &reqwest::blocking::Client, version: &str, class: &str) -> Result<HashMap<char, u32>> {
    ensure!(version.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "Unexpected data version");
    let data: Value = serde_json::from_str(&get(client, &format!("{ICY_VEINS_DATA}/{version}/{class}.json"))?)?;
    let mut map = HashMap::new();
    for group in data["talentGroups"].as_array().into_iter().flatten() {
        for t in group["talents"].as_array().into_iter().flatten() {
            if let (Some(letter), Some(node)) = (t["urlId"].as_str().and_then(|u| u.chars().next()), t["nodeId"].as_u64()) {
                map.insert(letter, node as u32);
            }
        }
    }
    Ok(map)
}

/// Decodes an Icy Veins WoW Forever calculator link
/// (`…/wow-forever/<class>-talent-calculator#tc-<letters>~<version>`): one
/// letter per point in the order spent. Icy Veins' talent data, which maps
/// letters to talents, is a static file; the guide pages themselves are not
/// fetched (Icy Veins refuses non-browser clients there).
pub fn icy_veins_link(args: &Value) -> Result<Value> {
    let link = args.as_str().context("Missing link")?.trim();
    let link = if link.starts_with("//") { format!("https:{link}") } else { link.to_string() };
    let url = reqwest::Url::parse(&link).context("Not a link")?;
    ensure!(
        url.host_str().map(|h| h.trim_start_matches("www.")) == Some("icy-veins.com"),
        "Not an Icy Veins link"
    );
    let page = url.path().trim_end_matches('/');
    let class = page
        .strip_prefix("/wow-forever/")
        .and_then(|p| p.strip_suffix("-talent-calculator"))
        .filter(|c| CLASSES.contains(c))
        .context("Only Icy Veins WoW Forever talent calculator links can be imported. On a guide, use its \"Open in Calculator\" link")?;
    let points = url.fragment().and_then(|f| f.strip_prefix("tc-")).context("This link has no build in it")?;
    let client = client()?;
    let (letters, version) = match points.split_once('~') {
        Some((l, v)) => (l, v.to_string()),
        None => {
            let index: Value = serde_json::from_str(&get(&client, &format!("{ICY_VEINS_DATA}/index.json"))?)?;
            (points, index["latest"].as_str().context("No Icy Veins data version")?.to_string())
        }
    };
    let nodes = icy_veins_nodes(&client, &version, class)?;
    let order: Vec<u32> = letters.chars().filter_map(|c| nodes.get(&c).copied()).collect();
    ensure!(!order.is_empty(), "This link has no build in it");
    Ok(json!({
        "class": class,
        "order": order,
        "unknown": letters.chars().count() - order.len(),
    }))
}

fn forever_talents(client: &reqwest::blocking::Client, class: &str) -> Result<Vec<Value>> {
    let page = format!("{FOREVER_TALENTS}/builds/");
    let html = get(client, &page)?;
    let prefix = format!("/{class}/#b=");
    let detail = format!("{FOREVER_TALENTS}/builds/{class}-leveling-build/");
    Ok(attributes(&html, "href")
        .into_iter()
        .filter(|(_, href)| href.starts_with(&prefix))
        .map(|(_, href)| {
            json!({
                "source": "ForeverTalent",
                "guide": "ForeverTalent leveling builds",
                "title": format!("{} leveling build", class[..1].to_uppercase() + &class[1..]),
                "page": detail,
                "kind": "Leveling",
                "link": format!("{FOREVER_TALENTS}{href}"),
            })
        })
        .take(1)
        .collect())
}

/// Published builds for a class ("warrior", ...) from sites that allow
/// apps to read them: ForeverTalent's leveling builds.
pub fn lookup(args: &Value) -> Result<Value> {
    let class = args["class"].as_str().unwrap_or_default().to_lowercase();
    ensure!(CLASSES.contains(&class.as_str()), "Unknown class");
    let client = client()?;
    let (builds, failed) = match forever_talents(&client, &class) {
        Ok(found) => (found, vec![]),
        Err(e) => (vec![], vec![format!("ForeverTalent: {e:#}")]),
    };
    Ok(json!({ "builds": builds, "failed": failed }))
}

#[test]
fn parsing() {
    let html = r##"<h2>Talents</h2><h3 class="x">Bloodthirst <b>Build</b></h3><div data-talentcalculator-pointsurl="#tc-abc~1-ff"></div>"##;
    let found = attributes(html, "data-talentcalculator-pointsurl");
    assert_eq!(found[0].1, "#tc-abc~1-ff");
}

#[test]
#[ignore]
fn live_lookup() -> Result<()> {
    for class in CLASSES {
        let found = lookup(&json!({ "class": class }))?;
        let builds = found["builds"].as_array().unwrap();
        println!("{class}: {} builds, failed {:?}", builds.len(), found["failed"]);
        for b in builds {
            println!(
                "  [{}] {} / {} ({}) {} points {}",
                b["source"].as_str().unwrap(),
                b["guide"].as_str().unwrap(),
                b["title"].as_str().unwrap(),
                b["kind"].as_str().unwrap(),
                b["order"].as_array().map_or(0, |o| o.len()),
                b["unknown"]
            );
        }
    }
    let link = "//www.icy-veins.com/wow-forever/warrior-talent-calculator#tc-iiiiikkkkklllnnoooootnwwQppvvvxss11111334446yyqqqqq~70959-a8fe1dab";
    let decoded = icy_veins_link(&json!(link))?;
    println!("icy veins: {decoded}");
    assert_eq!(decoded["order"].as_array().unwrap().len(), 51);
    assert_eq!(decoded["unknown"], 0);
    assert!(icy_veins_link(&json!("https://www.icy-veins.com/wow-forever/fury-warrior-leveling")).is_err());
    Ok(())
}
