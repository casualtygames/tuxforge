//! Published WoW Forever talent builds: Talents Forever's most popular
//! builds and ForeverTalent's leveling builds, looked up when asked, and
//! Icy Veins calculator links, decoded with Icy Veins' static talent data.
//! Responses are kept for an hour.
use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ICY_VEINS_DATA: &str = "https://static.icy-veins.com/r2/icydb/wowf/talents";
const FOREVER_TALENTS: &str = "https://forevertalents.net";
const TALENTS_FOREVER: &str = "https://talentsforever.com";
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

/// Text with tags removed, entities decoded and spaces collapsed.
fn text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",").replace(" .", ".")
}

/// The inner HTML of the last `open` element before `at`, up to `close`.
fn last_before<'a>(html: &'a str, at: usize, open: &str, close: &str) -> Option<&'a str> {
    let start = html[..at].rfind(open)? + open.len();
    let end = start + html[start..].find(close)?;
    (end <= at).then(|| &html[start..end])
}

/// Talents Forever's most popular builds for a class, by what players tag
/// them for (leveling, PvE, PvP). Ranks per tree in the link, one digit per
/// talent in tier then column order: `/<class>/<level>/<tree>-<tree>-<tree>-<version>`.
/// Points per tree in a Talents Forever build path ("60/0502-55-003-…-12").
fn tree_points(rest: &str) -> Vec<u32> {
    let code = rest.split('/').nth(1).unwrap_or_default();
    code.split('-').take(3).map(|t| t.chars().filter_map(|c| c.to_digit(10)).sum()).collect()
}

/// The tree a build spends the most points in.
fn main_tree(rest: &str) -> Option<usize> {
    let points = tree_points(rest);
    let most = *points.iter().max()?;
    (most > 0).then(|| points.iter().position(|&p| p == most)).flatten()
}

/// Each spec's leveling order from a class's leveling page: the order
/// players planning on the site place their points in. Its links carry the
/// order; build lists don't. Returns (spec, path after the class, link).
fn talents_forever_orders(html: &str, class: &str) -> Vec<(String, String, String)> {
    let mut found: Vec<(String, String, String)> = vec![];
    for (at, href) in attributes(html, "href") {
        if !html[..at].ends_with("<a class=\"bp-cta\" href=\"") {
            continue;
        }
        let Some(rest) = href.strip_prefix(&format!("/{class}/")) else { continue };
        let label = html[at..].split_once('>').and_then(|(_, r)| r.split_once('<')).map_or("", |(t, _)| t);
        let spec = ["Open this ", "Open the "]
            .iter()
            .find_map(|p| label.trim().strip_prefix(p))
            .and_then(|r| r.split_once(" order"))
            .map(|(spec, _)| spec.trim().to_string());
        let Some(spec) = spec else { continue };
        if rest.split('/').nth(1).map_or(0, |c| c.split('-').count()) < 5 || found.iter().any(|f| f.1 == rest) {
            continue;
        }
        found.push((spec, rest.to_string(), format!("{TALENTS_FOREVER}{href}")));
    }
    found
}

fn talents_forever(client: &reqwest::blocking::Client, class: &str) -> Result<Vec<Value>> {
    let page = format!("{TALENTS_FOREVER}/{class}/builds");
    let html = get(client, &page)?;
    let mut builds = vec![];
    // The leveling orders, as builds of their own and to level the builds
    // below by: those links carry no order.
    let leveling = format!("{TALENTS_FOREVER}/{class}/leveling");
    let orders = get(client, &leveling).map(|h| talents_forever_orders(&h, class)).unwrap_or_default();
    for (spec, rest, link) in &orders {
        let level: u32 = rest.split('/').next().and_then(|l| l.parse().ok()).unwrap_or(60);
        builds.push(json!({
            "source": "Talents Forever",
            "title": format!("{spec} leveling order"),
            "kind": "Leveling order",
            "about": format!("The order players planning on Talents Forever take these points in, to level {level}"),
            "level": level,
            "split": tree_points(rest).iter().map(u32::to_string).collect::<Vec<_>>().join(" / "),
            "page": link,
            "link": link,
        }));
    }
    let order_for = |rest: &str| {
        let tree = main_tree(rest)?;
        orders.iter().find(|(_, r, _)| main_tree(r) == Some(tree)).map(|(_, _, link)| link.clone())
    };
    for (at, href) in attributes(&html, "href") {
        // Only the rows' "Load" links.
        if !html[..at].ends_with("<a class=\"load\" href=\"") {
            continue;
        }
        let Some(rest) = href.strip_prefix(&format!("/{class}/")) else { continue };
        if !rest.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '/') {
            continue;
        }
        let kind = ["leveling", "pve", "pvp"]
            .iter()
            .filter_map(|k| html[..at].rfind(&format!("id=\"for-{k}\"")).map(|i| (i, *k)))
            .max()
            .map_or("", |(_, k)| k);
        let row = html[..at].rfind("<li").unwrap_or(0);
        let inside = |open: &str, close: &str| last_before(&html, at, open, close).filter(|_| html[..at].rfind(open).is_some_and(|i| i > row)).map(text);
        let Some(title) = inside("<h3 class=\"bn\">", "</h3>") else { continue };
        let points = inside("<span class=\"pts\">", "</span>");
        // The description, without the point split and talent lists the
        // planner shows itself.
        let mut about = inside("<span class=\"meta\">", "</span></span>").unwrap_or_default();
        for cut in [" Maxes ", " Takes "] {
            if let Some(i) = about.find(cut) {
                about.truncate(i);
            }
        }
        if let Some(i) = points.as_deref().and_then(|p| about.find(p)) {
            about.truncate(i);
        }
        let level: u32 = rest.split('/').next().and_then(|l| l.parse().ok()).unwrap_or(60);
        builds.push(json!({
            "source": "Talents Forever",
            "title": title,
            "kind": match kind { "leveling" => "Leveling", "pve" => "PvE", "pvp" => "PvP", _ => "Most popular" },
            "about": about.trim().trim_end_matches('·').trim(),
            "level": level,
            "split": points.map(|p| p.split('/').map(|t| t.split_whitespace().last().unwrap_or("0").to_string()).collect::<Vec<_>>().join(" / ")),
            // The build's own page, where the site shows it in its calculator.
            "page": format!("{TALENTS_FOREVER}{href}"),
            "link": format!("{TALENTS_FOREVER}{href}"),
            "order": order_for(rest),
        }));
    }
    Ok(builds)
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
/// apps to read them. A site that can't be reached is reported by name and
/// the others are still returned.
pub fn lookup(args: &Value) -> Result<Value> {
    let class = args["class"].as_str().unwrap_or_default().to_lowercase();
    ensure!(CLASSES.contains(&class.as_str()), "Unknown class");
    let client = client()?;
    let mut builds = vec![];
    let mut failed = vec![];
    for (site, result) in [
        ("Talents Forever", talents_forever(&client, &class)),
        ("ForeverTalent", forever_talents(&client, &class)),
    ] {
        match result {
            Ok(found) => builds.extend(found),
            Err(e) => failed.push(format!("{site}: {e:#}")),
        }
    }
    Ok(json!({ "builds": builds, "failed": failed }))
}

#[test]
fn talents_forever_rows() {
    let html = r##"<h2 id="for-pve">PvE</h2><ol><li><span class="rank">1</span><div class="bt"><h3 class="bn">Fury Warrior 17/33/0, with Improved Execute</h3>
      <span class="meta">DPS · <em>50</em> PvE tags<span class="tmi"> of its 61 · across 13 close builds</span></span>
      <span class="pts">Arms <i></i>17 <i>/</i> Fury <i></i>33 <i>/</i> Protection <i></i>0</span></div>
      <span class="tfgo"><a class="load" href="/warrior/60/30303213002-050530055120100231--12">Load</a></span></li></ol>"##;
    let at = html.find("/warrior/60/").unwrap();
    assert_eq!(text(last_before(html, at, "<h3 class=\"bn\">", "</h3>").unwrap()), "Fury Warrior 17/33/0, with Improved Execute");
    assert_eq!(text(last_before(html, at, "<span class=\"meta\">", "</span></span>").unwrap()), "DPS · 50 PvE tags of its 61 · across 13 close builds");
    assert!(html[..at].ends_with("<a class=\"load\" href=\""));
}

#[test]
fn talents_forever_leveling_orders() {
    let html = r##"<a class="bp-cta2" href="/mage/30/0500052031003101---BFGJIMNP-12">Its first 21 points at level 30</a>
      <a class="bp-cta" href="/mage/39/--05053200012130125-kmnosvutyxz-12">Open the Frost order in the calculator &rsaquo;</a>
      <a class="bp-cta" href="/mage/39/--05053200012130125-kmnosvutyxz-12">Open this Frost order in the calculator &rsaquo;</a>
      <a class="bp-cta" href="/mage/49/-0551030103013303-20352-TUXVZbdefhl2jlmn-12">Open this Fire order in the calculator &rsaquo;</a>"##;
    let orders = talents_forever_orders(html, "mage");
    assert_eq!(orders.len(), 2);
    assert_eq!(orders[0].0, "Frost");
    assert_eq!(orders[1].0, "Fire");
    assert_eq!(orders[1].1, "49/-0551030103013303-20352-TUXVZbdefhl2jlmn-12");
    assert_eq!(main_tree(&orders[1].1), Some(1));
    assert_eq!(tree_points("60/050225223120311531-55-003-BFGJ-12"), vec![38, 10, 3]);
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
        for b in builds.iter().step_by(6) {
            println!("  [{}] {} ({}) {} | {} | {}", b["source"], b["title"], b["kind"], b["split"], b["about"], b["link"]);
        }
        assert!(builds.len() > 20, "{class}: too few builds");
        assert!(builds.iter().all(|b| b["link"].as_str().is_some_and(|l| l.starts_with("https://"))));
    }
    let link = "//www.icy-veins.com/wow-forever/warrior-talent-calculator#tc-iiiiikkkkklllnnoooootnwwQppvvvxss11111334446yyqqqqq~70959-a8fe1dab";
    let decoded = icy_veins_link(&json!(link))?;
    println!("icy veins: {decoded}");
    assert_eq!(decoded["order"].as_array().unwrap().len(), 51);
    assert_eq!(decoded["unknown"], 0);
    assert!(icy_veins_link(&json!("https://www.icy-veins.com/wow-forever/fury-warrior-leveling")).is_err());
    Ok(())
}
