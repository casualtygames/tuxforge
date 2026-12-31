use super::*;
use reqwest::blocking::Client;
use sha1::{Digest, Sha1};
use std::process::Stdio;
use game::Fit;
pub fn secret(value: Option<String>) -> Result<String> {
    let lookup = value.is_none();
    if value.as_deref() == Some("") {
        // Removing the key removes ones saved under earlier names too.
        for old in legacy::OLD_IDS {
            let _ = keyring(Some(String::new()), old);
        }
    }
    let found = keyring(value, legacy::ID);
    if !lookup || found.as_ref().is_ok_and(|k| !k.is_empty()) {
        return found;
    }
    // A key saved under an earlier name: keep it under the current one too.
    for old in legacy::OLD_IDS {
        if let Ok(key) = keyring(None, old) {
            if !key.is_empty() {
                let _ = keyring(Some(key.clone()), legacy::ID);
                return Ok(key);
            }
        }
    }
    found
}
fn keyring(value: Option<String>, app: &str) -> Result<String> {
    let mut c = host_command("/usr/bin/secret-tool");
    match &value {
        None => {
            c.arg("lookup");
        }
        Some(s) if s.is_empty() => {
            c.arg("clear");
        }
        Some(_) => {
            c.args(["store", "--label=TuxForge CurseForge API"]);
        }
    }
    let mut child = c
        .args([
            "application",
            app,
            "service",
            "curseforge",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("Install secret-tool and enable KDE Secret Service")?;
    if let Some(s) = value {
        child.stdin.take().unwrap().write_all(s.trim().as_bytes())?
    }
    let out = child.wait_with_output()?;
    ensure!(
        out.status.success(),
        "Key unavailable. Unlock KDE Wallet or save a CurseForge API key in Settings."
    );
    Ok(String::from_utf8(out.stdout)?.trim().into())
}
fn array(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().context("Unexpected CurseForge response")
}
fn mapping(types: &Value, versions: &Value) -> Result<u64> {
    let mut ids = vec![];
    for t in array(types)? {
        let label = t["name"].as_str().unwrap_or("").to_ascii_lowercase();
        if !matches!(
            label.as_str(),
            "forever" | "wow forever" | "world of warcraft forever" | "wow: forever"
        ) {
            continue;
        }
        let id = t["id"].as_u64().context("Invalid version type")?;
        if id > 0
            && array(versions)?.iter().any(|v| {
                v["type"] == id
                    && v["versions"]
                        .as_array()
                        .is_some_and(|vs| {
                            vs.iter().any(|x| {
                                game::current().fit_tag(x.as_str().unwrap_or("")) != Fit::None
                            })
                        })
            })
        {
            ids.push(id)
        }
    }
    ensure!(
        ids.len() == 1,
        "Could not verify a unique Forever {} mapping. Updates locked.",
        game::current().tag()
    );
    Ok(ids[0])
}
/// Which release types an addon may update to. Ordered: each allows the
/// ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Channel {
    #[default]
    Stable,
    Beta,
    Alpha,
}
impl Channel {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "stable" | "release" => Some(Self::Stable),
            "beta" => Some(Self::Beta),
            "alpha" => Some(Self::Alpha),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Alpha => "alpha",
        }
    }
    /// The official API's releaseType: 1 release, 2 beta, 3 alpha.
    fn official(t: &Value) -> Option<Self> {
        [Self::Stable, Self::Beta, Self::Alpha].get(t.as_u64()?.checked_sub(1)? as usize).copied()
    }
}
/// Per-project channels chosen by the user, in .tuxforge/channels.json.
pub fn channels(base: &Path) -> BTreeMap<u64, Channel> {
    let text = fs::read_to_string(history(base).join("channels.json")).unwrap_or_default();
    serde_json::from_str::<BTreeMap<String, String>>(&text)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, c)| Some((id.parse().ok()?, Channel::parse(&c)?)))
        .filter(|(_, c)| *c != Channel::Stable)
        .collect()
}
pub fn channel_of(base: &Path, id: u64) -> Channel {
    channels(base).get(&id).copied().unwrap_or_default()
}
pub fn set_channel(base: &Path, id: u64, channel: Channel) -> Result<()> {
    let _lock = acquire(base)?;
    let mut all = channels(base);
    if channel == Channel::Stable {
        all.remove(&id);
    } else {
        all.insert(id, channel);
    }
    let text: BTreeMap<String, &str> = all.iter().map(|(id, c)| (id.to_string(), c.name())).collect();
    let dir = history(base);
    fs::create_dir_all(&dir)?;
    let tmp = tempfile::NamedTempFile::new_in(&dir)?;
    fs::write(tmp.path(), serde_json::to_vec_pretty(&text)?)?;
    tmp.persist(dir.join("channels.json"))?;
    Ok(())
}
/// No release on the addon's channel, but one on a less stable channel.
#[derive(Debug)]
pub struct NeedsChannel(pub Channel, pub String);
impl std::fmt::Display for NeedsChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "Only {} releases are available for Forever up to {}.",
            self.0.name(),
            self.1
        )
    }
}
impl std::error::Error for NeedsChannel {}
/// The best file allowed by `channel`; if none, whether a less stable
/// channel would have one.
fn pick<'a>(
    files: impl Iterator<Item = (Fit, Channel, &'a Value)> + Clone,
    channel: Channel,
    game: game::Game,
    date: &str,
) -> Result<(&'a Value, bool, Channel)> {
    let best = |allowed: Channel| {
        files
            .clone()
            .filter(|(fit, c, _)| *fit != Fit::None && *c <= allowed)
            .max_by_key(|(fit, _, f)| (*fit, f[date].as_str().map(str::to_owned)))
    };
    if let Some((fit, c, f)) = best(channel) {
        return Ok((f, fit == Fit::Outdated, c));
    }
    for wider in [Channel::Beta, Channel::Alpha] {
        if wider > channel && best(wider).is_some() {
            return Err(NeedsChannel(wider, game.tag()).into());
        }
    }
    Err(anyhow!("No Forever release up to {} for this project", game.tag()))
}
/// How well an available official-API file fits the installed client.
fn file_fit(f: &Value, id: u64, kind: u64, game: game::Game) -> Fit {
    if !(f["gameId"] == 1
        && f["modId"] == id
        && Channel::official(&f["releaseType"]).is_some()
        && f["isAvailable"] == true
        && f["isServerPack"] != true)
    {
        return Fit::None;
    }
    f["sortableGameVersions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["gameVersionTypeId"] == kind)
        .map(|v| game.fit_tag(v["gameVersionName"].as_str().unwrap_or("")))
        .max()
        .unwrap_or(Fit::None)
}
struct Api {
    http: Client,
    key: String,
    kind: u64,
}
impl Api {
    fn get(&self, path: &str) -> Result<Value> {
        self.fetch(reqwest::Url::parse(&format!("https://api.curseforge.com/v1/{path}"))?)
    }
    fn fetch(&self, url: reqwest::Url) -> Result<Value> {
        let v: Value = self
            .http
            .get(url)
            .header("x-api-key", &self.key)
            .send()?
            .error_for_status()?
            .json()?;
        Ok(v["data"].clone())
    }
    fn connect() -> Result<Self> {
        let mut api = Self {
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(45))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            key: secret(None)?,
            kind: 0,
        };
        api.kind = mapping(
            &api.get("games/1/version-types")?,
            &api.get("games/1/versions")?,
        )?;
        Ok(api)
    }
    fn search(&self, query: &str, id: Option<u64>) -> Result<Vec<Value>> {
        let mut found = vec![];
        if let Some(id) = id {
            if let Ok(m) = self.get(&format!("mods/{id}")) {
                let game = game::current();
                let forever = m["latestFilesIndexes"].as_array().is_some_and(|fs| {
                    fs.iter().any(|f| {
                        f["gameVersionTypeId"] == self.kind
                            && game.fit_tag(f["gameVersion"].as_str().unwrap_or("")) != Fit::None
                    })
                });
                if m["gameId"] == 1 && forever {
                    found.push(m)
                }
            }
        }
        let mut params = vec![
            ("gameId", "1".to_string()),
            ("gameVersionTypeId", self.kind.to_string()),
            ("sortField", "2".into()),
            ("sortOrder", "desc".into()),
            ("pageSize", "50".into()),
        ];
        match (query.contains("curseforge.com/"), slug_of(query)) {
            (true, Some(slug)) => params.push(("slug", slug)),
            _ => params.push(("searchFilter", query.into())),
        }
        let url =
            reqwest::Url::parse_with_params("https://api.curseforge.com/v1/mods/search", &params)?;
        found.extend(array(&self.fetch(url)?)?.iter().cloned());
        Ok(found
            .iter()
            .filter_map(|m| {
                Some(json!({
                    "id": m["id"].as_u64()?,
                    "name": m["name"].as_str()?,
                    "slug": m["slug"].as_str()?,
                    "downloads": m["downloadCount"].as_f64().unwrap_or(0.0) as u64,
                }))
            })
            .collect())
    }
    fn candidate(&self, a: &Addon, dest: &Path, channel: Channel) -> Result<Value> {
        let id = a.project.context("Unmapped project")?;
        // Not filtered by game version, so a release for an earlier Forever
        // patch can be the fallback when none targets the installed client.
        let files = self.get(&format!(
            "mods/{id}/files?gameVersionTypeId={}&pageSize=50",
            self.kind
        ))?;
        let game = game::current();
        let files = array(&files)?;
        let (f, outdated, release) = pick(
            files.iter().map(|f| {
                (
                    file_fit(f, id, self.kind, game),
                    Channel::official(&f["releaseType"]).unwrap_or(Channel::Alpha),
                    f,
                )
            }),
            channel,
            game,
            "fileDate",
        )?;
        let file = f["id"].as_u64().context("Missing file ID")?;
        let url = if let Some(u) = f["downloadUrl"].as_str() {
            u.to_string()
        } else {
            self.get(&format!("mods/{id}/files/{file}/download-url"))?
                .as_str()
                .context("Distribution unavailable")?
                .into()
        };
        let url = reqwest::Url::parse(&url)?;
        ensure!(
            url.scheme() == "https" && url.host_str().is_some_and(|s| s.ends_with(".forgecdn.net")),
            "Untrusted download origin"
        );
        let mut bytes = vec![];
        self.http
            .get(url)
            .send()?
            .error_for_status()?
            .take(MAX + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX && f["fileLength"] == bytes.len(),
            "Size mismatch"
        );
        let hash = format!("{:x}", Sha1::digest(&bytes));
        ensure!(
            array(&f["hashes"])?.iter().any(|h| h["algo"] == 1
                && h["value"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&hash))),
            "Checksum mismatch"
        );
        let mut result = inspect_release(&bytes, dest, a, id, file, hash, false, outdated)?;
        result["release"] = json!(release.name());
        result["channel"] = json!(channel.name());
        Ok(result)
    }
}
/// The newest CFWidget release on `channel` for the installed client, or
/// failing that for an earlier Forever patch. Returns the file, whether it's
/// that fallback, and its own release type.
fn public_file(data: &Value, id: u64, game: game::Game, channel: Channel) -> Result<(&Value, bool, Channel)> {
    ensure!(data["id"] == id, "CFWidget project mismatch");
    let files = array(&data["files"])?.iter().filter_map(|f| {
        let release = Channel::parse(f["type"].as_str()?)?;
        let genuine = f["url"].as_str().is_some_and(|s| {
            s.starts_with("https://www.curseforge.com/wow/addons/")
                && s.ends_with(&format!("/files/{}", f["id"]))
        });
        let fit = f["versions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| game.fit_tag(v.as_str().unwrap_or("")))
            .max()
            .unwrap_or(Fit::None);
        genuine.then_some((fit, release, f))
    });
    pick(files, channel, game, "uploaded_at").map_err(|e| {
        if e.is::<NeedsChannel>() {
            e
        } else {
            anyhow!(
                "CFWidget lists no {} Forever release up to {} for this project. Its index may be out of date.",
                channel.name(),
                game.tag()
            )
        }
    })
}
fn cdn(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.host_str().is_some_and(|s| s.ends_with(".forgecdn.net"))
}
enum Provider {
    Public(Client),
    Official(Api),
}
impl Provider {
    fn connect(public: bool) -> Result<Self> {
        if !public {
            return Ok(Self::Official(Api::connect()?));
        }
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() < 5 && cdn(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()?;
        Ok(Self::Public(client))
    }
    /// The release an addon would update to, with its changelog: the one
    /// in the release itself, else the notes posted on CurseForge.
    fn candidate(&self, a: &Addon, dest: &Path, channel: Channel) -> Result<Value> {
        let mut result = self.release(a, dest, channel)?;
        if result["newer"] == true && result["changelog"].is_null() {
            if let (Some(id), Some(file)) = (a.project, result["file"].as_u64()) {
                if let Some(notes) = posted_changelog(id, file) {
                    result["changelog"] = json!(notes);
                }
            }
        }
        Ok(result)
    }
    fn release(&self, a: &Addon, dest: &Path, channel: Channel) -> Result<Value> {
        let client = match self {
            Self::Official(api) => return api.candidate(a, dest, channel),
            Self::Public(c) => c,
        };
        let id = a.project.context("Unmapped project")?;
        let response = client
            .get(format!("https://api.cfwidget.com/{id}"))
            .send()?
            .error_for_status()?;
        ensure!(
            response.url().host_str() == Some("api.cfwidget.com"),
            "Unexpected metadata redirect"
        );
        let data: Value = serde_json::from_reader(response.take(16 << 20))?;
        let (f, outdated, release) = public_file(&data, id, game::current(), channel)?;
        let file = f["id"].as_u64().context("Missing file ID")?;
        let size = f["filesize"].as_u64().context("Missing size")?;
        ensure!(size > 0 && size <= MAX, "Invalid download size");
        let response = client
            .get(format!(
                "https://www.curseforge.com/api/v1/mods/{id}/files/{file}/download"
            ))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.without_url())?;
        ensure!(
            response.status().is_success() && cdn(response.url()),
            "Unexpected CurseForge download origin"
        );
        let mut bytes = Vec::new();
        response.take(size + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 == size, "Download length mismatch");
        let hash = <sha2::Sha256 as sha2::Digest>::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let mut result = inspect_release(&bytes, dest, a, id, file, hash, true, outdated)?;
        result["release"] = json!(release.name());
        result["channel"] = json!(channel.name());
        Ok(result)
    }
}
/// The changelog posted with a release on CurseForge, as plain text.
/// Nothing when there's none or it can't be fetched: it's only extra.
fn posted_changelog(id: u64, file: u64) -> Option<String> {
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let response = client
        .get(format!("https://www.curseforge.com/api/v1/mods/{id}/files/{file}/change-log"))
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let data: Value = serde_json::from_reader(response.take(1 << 20)).ok()?;
    let text = html_text(data["changelogBody"].as_str()?);
    (!text.is_empty()).then_some(text)
}

/// Readable text from a changelog's HTML: one line per paragraph, heading
/// or list item, list items marked with "- ", at most about 6,000
/// characters.
pub(super) fn html_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    // Line breaks in the source are only spaces in HTML.
    let text = |t: &str| t.replace(['\n', '\r'], " ");
    while let Some(start) = rest.find('<') {
        out.push_str(&text(&rest[..start]));
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        match name.as_str() {
            "li" => {
                if !tag.starts_with('/') {
                    out.push_str("\n- ")
                }
            }
            "br" | "p" | "div" | "ul" | "ol" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => out.push('\n'),
            _ => {}
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(&text(rest));
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&");
    let mut lines: Vec<&str> = vec![];
    for line in out.lines().map(str::trim) {
        // No more than one blank line in a row, none at the ends.
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let text = lines.join("\n");
    match text.char_indices().nth(6000) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text,
    }
}
#[test]
fn changelog_html_to_text() {
    let html = "<h1>Details!</h1>\n<h2><a href=\"x\">v2</a> (2026-12-30)</h2>\n<ul>\n<li>Fixed &amp; improved</li>\n<li>New <code>/details</code></li>\n</ul>\n<p></p>";
    assert_eq!(html_text(html), "Details!\n\nv2 (2026-12-30)\n\n- Fixed & improved\n- New /details");
}
/// Turns a name, slug or CurseForge project URL into a likely CurseForge slug.
fn slug_of(query: &str) -> Option<String> {
    let q = query.trim();
    let raw = match q.split_once("curseforge.com/wow/addons/") {
        Some((_, tail)) => tail.split(['/', '?', '#']).next().unwrap_or(""),
        None => q,
    };
    let mut slug = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase())
        } else if matches!(c, '\'' | '\u{2019}' | '!') {
            // CurseForge drops these rather than turning them into separators.
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-')
        }
    }
    let slug = slug.trim_end_matches('-');
    (!slug.is_empty() && slug.len() <= 100).then(|| slug.into())
}
/// Resolves one exact project through CFWidget, which has no text search.
fn public_lookup(client: &Client, id: Option<u64>, slug: Option<String>) -> Result<Vec<Value>> {
    let path = match (id, slug) {
        (Some(id), _) => id.to_string(),
        (None, Some(slug)) => format!("wow/addons/{slug}"),
        _ => return Ok(vec![]),
    };
    let response = client
        .get(format!("https://api.cfwidget.com/{path}"))
        .send()?;
    if response.status() != reqwest::StatusCode::OK
        || response.url().host_str() != Some("api.cfwidget.com")
    {
        return Ok(vec![]);
    }
    let data: Value = serde_json::from_reader(response.take(16 << 20))?;
    let Some(id) = data["id"].as_u64() else {
        return Ok(vec![]);
    };
    if data["game"] != "wow" || public_file(&data, id, game::current(), Channel::Alpha).is_err() {
        return Ok(vec![]);
    }
    let slug = data["urls"]["curseforge"]
        .as_str()
        .and_then(|u| u.strip_prefix("https://www.curseforge.com/wow/addons/"))
        .filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .unwrap_or_default();
    Ok(vec![json!({
        "id": id,
        "name": data["title"].as_str().unwrap_or(slug),
        "slug": slug,
        "downloads": data["downloads"]["total"].as_u64().unwrap_or(0),
    })])
}
/// Live lookup for projects the instawow catalogue is missing.
pub fn search(query: &str, public: bool) -> Result<Vec<Value>> {
    let q = query.trim();
    ensure!(!q.is_empty() && q.len() <= 200, "Invalid search");
    let id = q.trim_start_matches('#').parse::<u64>().ok();
    match Provider::connect(public)? {
        Provider::Official(api) => api.search(q, id),
        Provider::Public(client) => public_lookup(&client, id, slug_of(q)),
    }
}
#[test]
fn slugs() {
    assert_eq!(slug_of("Details!").as_deref(), Some("details"));
    assert_eq!(slug_of("Deadly Boss Mods").as_deref(), Some("deadly-boss-mods"));
    assert_eq!(slug_of("Prat 3.0").as_deref(), Some("prat-3-0"));
    assert_eq!(
        slug_of("https://www.curseforge.com/wow/addons/details/files").as_deref(),
        Some("details")
    );
    assert_eq!(slug_of("  !! "), None);
}
#[test]
#[ignore = "requires CFWidget"]
fn live_lookup() -> Result<()> {
    let found = search("Details!", true)?;
    assert_eq!(found[0]["id"], 61284);
    Ok(())
}
/// Checks every mapped addon. `progress(done, total, name)` reports the addon
/// about to be checked, then (total, total, "") when all are done.
pub fn check(
    base: &Path,
    public: bool,
    progress: &dyn Fn(usize, usize, &str),
) -> Result<Value> {
    let addons: Vec<Addon> = scan(base)?
        .into_iter()
        .filter(|a| a.project.is_some())
        .collect();
    let total = addons.len();
    progress(0, total, "");
    let api = Provider::connect(public)?;
    let chosen = channels(base);
    let mut results = BTreeMap::new();
    for (done, a) in addons.into_iter().enumerate() {
        progress(done, total, &a.name);
        let temp = tempfile::tempdir()?;
        let channel = a.project.and_then(|id| chosen.get(&id)).copied().unwrap_or_default();
        let result = api.candidate(&a, temp.path(), channel).unwrap_or_else(|e| match e.downcast_ref::<NeedsChannel>() {
            Some(n) => json!({"error":format!("{e:#}"),"needs":n.0.name(),"channel":channel.name()}),
            None => json!({"error":format!("{e:#}"),"channel":channel.name()}),
        });
        results.insert(a.name, result);
    }
    progress(total, total, "");
    let kind = match api {
        Provider::Public(_) => None,
        Provider::Official(api) => Some(api.kind),
    };
    Ok(json!({"kind":kind,"results":results}))
}
pub fn update(base: &Path, selection: BTreeMap<String, Value>) -> Result<()> {
    ensure!(!selection.is_empty(), "No selection");
    let public = selection.values().all(|v| v["public"] == true);
    let api = Provider::connect(public)?;
    let work = tempfile::tempdir_in(base.parent().unwrap())?;
    let stage = work.path().join("stage");
    fs::create_dir(&stage)?;
    for (name, expected) in selection {
        let a = inspect(base, &name)?;
        let tmp = tempfile::tempdir_in(work.path())?;
        let channel = expected["channel"].as_str().and_then(Channel::parse).unwrap_or_default();
        ensure!(
            a.project.is_some_and(|id| channel_of(base, id) == channel),
            "Release channel changed. Check again."
        );
        let result = api.release(&a, tmp.path(), channel)?;
        // The check may have added notes posted on CurseForge.
        let mut expected = expected;
        if result["changelog"].is_null() {
            if let Some(m) = expected.as_object_mut() {
                m.remove("changelog");
            }
        }
        ensure!(
            result == expected && result["newer"] == true,
            "Release changed. Check again."
        );
        for entry in tmp.path().read_dir()? {
            let e = entry?;
            let to = stage.join(e.file_name());
            ensure!(
                !to.exists(),
                "Overlapping bundles. Select the parent project alone."
            );
            fs::rename(e.path(), to)?
        }
    }
    commit(base, &stage, true)
}
#[test]
fn verify_mapping() {
    let t = json!([{"id":42,"name":"WoW Forever"}]);
    assert!(mapping(&t, &json!([{"type":41,"versions":["1.60.1"]}])).is_err());
    assert_eq!(
        mapping(&t, &json!([{"type":42,"versions":["1.60.1"]}])).unwrap(),
        42
    );
    let g = game::Game::FALLBACK;
    let mut f = json!({"gameId":1,"modId":26120,"releaseType":1,"isAvailable":true,"sortableGameVersions":[{"gameVersionTypeId":42,"gameVersionName":"1.60.1"}]});
    assert_eq!(file_fit(&f, 26120, 42, g), Fit::Current);
    assert_eq!(file_fit(&f, 26120, 43, g), Fit::None);
    let patched = game::Game { patch: 2, ..g };
    assert_eq!(file_fit(&f, 26120, 42, patched), Fit::Outdated);
    f["releaseType"] = json!(4);
    assert_eq!(file_fit(&f, 26120, 42, g), Fit::None)
}
#[test]
fn public_filters() {
    let data = json!({"id":1,"files":[
{"id":3,"url":"https://www.curseforge.com/wow/addons/a/files/3","type":"alpha","versions":["1.60.1"],"uploaded_at":"3"},
{"id":2,"url":"https://www.curseforge.com/wow/addons/a/files/2","type":"release","versions":["1.15.9"],"uploaded_at":"2"},
{"id":1,"url":"https://www.curseforge.com/wow/addons/a/files/1","type":"release","versions":["1.60.1"],"uploaded_at":"1"}]});
    let g = game::Game::FALLBACK;
    let s = Channel::Stable;
    assert_eq!(public_file(&data, 1, g, s).unwrap().0["id"], 1);
    assert!(public_file(&data, 2, g, s).is_err());
    // Alpha allows the newer alpha file and reports its type.
    let (f, _, release) = public_file(&data, 1, g, Channel::Alpha).unwrap();
    assert_eq!((f["id"].as_u64(), release), (Some(3), Channel::Alpha));
    // Beta doesn't include alphas.
    assert_eq!(public_file(&data, 1, g, Channel::Beta).unwrap().0["id"], 1);
    // After a patch, a release tagged for the new version wins; until one
    // exists, the newest earlier Forever release is offered as out of date.
    let patched = game::Game { patch: 2, ..g };
    let (f, outdated, _) = public_file(&data, 1, patched, s).unwrap();
    assert_eq!((f["id"].as_u64(), outdated), (Some(1), true));
    let mut newer = data.clone();
    newer["files"].as_array_mut().unwrap().push(json!(
        {"id":4,"url":"https://www.curseforge.com/wow/addons/a/files/4","type":"release","versions":["1.60.2"],"uploaded_at":"0"}));
    let (f, outdated, _) = public_file(&newer, 1, patched, s).unwrap();
    assert_eq!((f["id"].as_u64(), outdated), (Some(4), false));
    // A client older than every tag gets nothing.
    let old = game::Game { patch: 0, ..g };
    assert!(public_file(&data, 1, old, s).is_err());
    // A beta-only project asks for the beta channel.
    let betas = json!({"id":5,"files":[
{"id":9,"url":"https://www.curseforge.com/wow/addons/b/files/9","type":"beta","versions":["1.60.1"],"uploaded_at":"9"}]});
    let e = public_file(&betas, 5, g, s).unwrap_err();
    assert_eq!(e.downcast_ref::<NeedsChannel>().map(|n| n.0), Some(Channel::Beta));
    assert_eq!(public_file(&betas, 5, g, Channel::Beta).unwrap().2, Channel::Beta);
    assert!(!cdn(&"https://forgecdn.net.example.org/a".parse().unwrap()));
    assert!(!cdn(&"http://edge.forgecdn.net/a".parse().unwrap()));
}

pub fn preview(addon: &Addon, dest: &Path, public: bool, channel: Channel) -> Result<Value> {
    Provider::connect(public)?.candidate(addon, dest, channel)
}

/// The start of a changelog shipped at the top of an addon folder, such as
/// CHANGELOG.md from the common packager, as plain text.
pub(super) fn changelog(dir: &Path) -> Option<String> {
    const NAMES: [&str; 6] = ["changelog", "changes", "whatsnew", "whats_new", "release_notes", "releasenotes"];
    let mut found: Vec<PathBuf> = dir
        .read_dir()
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
            NAMES.contains(&stem.replace(['-', ' '], "_").as_str())
                && matches!(ext, "" | "md" | "txt")
                && p.symlink_metadata().is_ok_and(|m| m.is_file())
        })
        .collect();
    found.sort();
    let mut bytes = vec![];
    fs::File::open(found.first()?).ok()?.take(8 << 10).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).replace('\r', "");
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}
// All archives are inspected in isolation. Only selected roots enter staging.
pub(super) fn inspect_release(
    bytes: &[u8],
    dest: &Path,
    a: &Addon,
    id: u64,
    file: u64,
    hash: String,
    public: bool,
    outdated: bool,
) -> Result<Value> {
    let interface = game::current().interface();
    let raw = tempfile::tempdir_in(dest)?;
    extract(bytes, raw.path())?;
    let mut compatible = BTreeMap::new();
    let mut skipped = BTreeMap::new();
    for entry in raw.path().read_dir()? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| anyhow!("Invalid folder name"))?;
        match inspect(raw.path(), &name) {
            Ok(module) if !module.compatible => {
                skipped.insert(
                    name,
                    format!("{} does not declare Forever {interface}", module.toc),
                );
            }
            Ok(module) if module.project.is_some_and(|v| v != id) => {
                skipped.insert(name, "Separate CurseForge project".to_string());
            }
            Ok(module) => {
                compatible.insert(name, module);
            }
            Err(err) => {
                skipped.insert(name, err.to_string());
            }
        }
    }
    ensure!(
        !compatible.is_empty(),
        "No compatible modules for interface {interface}. {}",
        skipped
            .iter()
            .map(|(n, r)| format!("{n} ({r})"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    ensure!(compatible.len() <= 128, "Too many addon folders");
    let fresh = a.name.is_empty();
    let owner = if fresh {
        compatible
            .values()
            .max_by_key(|m| {
                let links = compatible
                    .values()
                    .filter(|other| other.requires.split(',').any(|d| d.trim() == m.name))
                    .count();
                (
                    m.project == Some(id),
                    m.name.eq_ignore_ascii_case(&a.slug),
                    links,
                    !m.version.is_empty(),
                    std::cmp::Reverse(m.name.len()),
                )
            })
            .unwrap()
            .name
            .clone()
    } else {
        a.name.clone()
    };
    let primary = compatible
        .get(&owner)
        .with_context(|| format!("Missing compatible {owner} folder"))?;
    let notes = changelog(&raw.path().join(&owner));
    let mut required = std::collections::BTreeSet::from([owner.clone()]);
    loop {
        let before = required.len();
        for name in required.clone() {
            for dep in compatible[&name].requires.split(',').map(str::trim) {
                if compatible.contains_key(dep) {
                    required.insert(dep.to_string());
                }
            }
        }
        if required.len() == before {
            break;
        }
    }
    let mut modules = vec![];
    let mut folders = vec![];
    for (n, m) in &compatible {
        let optional = compatible
            .values()
            .any(|other| other.optional.split(',').any(|d| d.trim() == n));
        if n == "QuestieTrace" && id == 334372 && !required.contains(n) {
            skipped.insert(n.clone(), "Optional Questie tracing".into());
            continue;
        }
        if !fresh && a.bundle.is_none() && n != &owner {
            ensure!(
                !required.contains(n),
                "Required module {n} is outside the managed folder"
            );
            skipped.insert(n.clone(), "Not part of this existing installation".into());
            continue;
        }
        let role = if *n == owner {
            "Main"
        } else if required.contains(n) {
            "Required"
        } else if optional {
            "Optional"
        } else {
            "Bundled"
        };
        modules.push(json!({"name":n,"role":role,"toc":m.toc,"requires":m.requires}));
        folders.push(n.clone());
    }
    let managed = fresh || a.bundle.is_some();
    let bundle = Bundle {
        owner: owner.clone(),
        id,
        file,
        folders: folders.clone(),
    };
    let newer = if let Some(old) = &a.bundle {
        ensure!(
            old.owner == owner && old.folders == folders,
            "Module list changed. Installed [{}], release [{}]. Automatic replacement blocked.",
            old.folders.join(", "),
            folders.join(", ")
        );
        file > old.file
    } else if fresh {
        true
    } else {
        number(&primary.version)? > number(&a.version)?
    };
    for name in &folders {
        fs::rename(raw.path().join(name), dest.join(name))?;
        if managed || primary.project.is_none() {
            let marker = fs::File::create_new(dest.join(name).join(LINK))?;
            if managed {
                serde_json::to_writer(marker, &bundle)?
            } else {
                serde_json::to_writer(marker, &id)?
            }
        }
    }
    let version = if primary.version.is_empty() {
        format!("File {file}")
    } else {
        primary.version.clone()
    };
    Ok(
        json!({"id":id,"file":file,"version":version,"folder":owner,"folders":folders,"modules":modules,"skipped":skipped,"newer":newer,"hash":hash,"contract":primary.contract,"public":public,"outdated":outdated || primary.outdated,"changelog":notes}),
    )
}
#[test]
fn finds_changelogs() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    assert_eq!(changelog(d), None);
    fs::write(d.join("Addon.toc"), "## Interface: 16001").unwrap();
    fs::write(d.join("README.md"), "readme").unwrap();
    assert_eq!(changelog(d), None);
    fs::write(d.join("CHANGELOG.md"), "# v2\r\n- Fixed things\r\n").unwrap();
    assert_eq!(changelog(d).as_deref(), Some("# v2\n- Fixed things"));
    // Long changelogs are cut to the newest part at the top.
    fs::write(d.join("CHANGELOG.md"), "x".repeat(20_000)).unwrap();
    assert_eq!(changelog(d).unwrap().len(), 8 << 10);
}
