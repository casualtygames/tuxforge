//! Read-only access to the game's local data storage (CASC) and its database
//! tables (WDC5 DB2). ForeverForge only reads these files; it never writes to
//! the game folder or touches the running game.
//!
//! Lookup chain: .build.info -> build config -> encoding (content key to
//! encoded key) -> local index (encoded key to archive offset) -> BLTE blocks.
//! The root file maps file IDs to content keys.
use super::*;
use std::collections::{HashMap, HashSet};
use std::io::{Seek, SeekFrom};

/// Never decode more than this from one file.
const MAX_FILE: usize = 512 << 20;

fn be(b: &[u8]) -> usize {
    b.iter().fold(0, |v, x| (v << 8) | *x as usize)
}
fn le32(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(at..at + 4).context("Truncated data")?.try_into()?,
    ))
}
fn hex16(s: &str) -> Result<[u8; 16]> {
    ensure!(s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()), "Bad key");
    let mut out = [0; 16];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)?;
    }
    Ok(out)
}

pub struct Storage {
    data: PathBuf,
    index: HashMap<[u8; 9], (u32, u64, u32)>,
    pub keys: HashMap<u64, [u8; 16]>,
    encoding: Vec<u8>,
    root: Vec<u8>,
    pub version: String,
}
impl Storage {
    /// Opens the storage under `root` (the World of Warcraft folder) for
    /// `product`, e.g. "wowf".
    pub fn open(root: &Path, product: &str) -> Result<Self> {
        let info = fs::read_to_string(root.join(".build.info")).context("No .build.info")?;
        let mut lines = info.lines();
        let head: Vec<&str> = lines
            .next()
            .context("Empty .build.info")?
            .split('|')
            .map(|h| h.split('!').next().unwrap_or(""))
            .collect();
        let col = |n: &str| head.iter().position(|h| *h == n);
        let (p, k, v, a) = (
            col("Product").context("No product column")?,
            col("Build Key").context("No build key column")?,
            col("Version").context("No version column")?,
            col("Active"),
        );
        let rows: Vec<Vec<&str>> = lines
            .map(|l| l.split('|').collect::<Vec<_>>())
            .filter(|r| r.get(p) == Some(&product))
            .collect();
        let row = rows
            .iter()
            .find(|r| a.is_some_and(|a| r.get(a) == Some(&"1")))
            .or(rows.first())
            .with_context(|| format!("{product} isn't installed"))?;
        let build_key = row.get(k).context("No build key")?;
        let version = row.get(v).unwrap_or(&"").to_string();
        ensure!(build_key.len() == 32 && build_key.bytes().all(|b| b.is_ascii_hexdigit()), "Bad build key");
        let data = root.join("Data");
        let config = fs::read_to_string(
            data.join("config").join(&build_key[0..2]).join(&build_key[2..4]).join(build_key),
        )
        .context("Missing build config")?;
        let value = |name: &str| {
            config.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == name).then(|| v.split_whitespace().map(str::to_string).collect::<Vec<_>>())
            })
        };
        let mut storage = Storage {
            index: load_index(&data)?,
            data,
            keys: HashMap::new(),
            encoding: vec![],
            root: vec![],
            version,
        };
        let enc = value("encoding").context("No encoding in build config")?;
        storage.encoding = storage.read_ekey(&hex16(enc.get(1).context("No encoding key")?)?)?;
        ensure!(storage.encoding.get(..2) == Some(b"EN"), "Bad encoding file");
        let root_ckey = hex16(value("root").context("No root in build config")?.first().context("No root")?)?;
        let root_ekey = *storage
            .ekeys(&[root_ckey])?
            .get(&root_ckey)
            .context("Root file missing")?;
        storage.root = storage.read_ekey(&root_ekey)?;
        Ok(storage)
    }
    fn read_ekey(&self, ekey: &[u8; 16]) -> Result<Vec<u8>> {
        let key: [u8; 9] = ekey[..9].try_into()?;
        let (archive, offset, size) = *self.index.get(&key).context("File not in local storage")?;
        ensure!(size > 30 && (size as usize) < MAX_FILE, "Bad archive entry");
        let mut f = fs::File::open(self.data.join("data").join(format!("data.{archive:03}")))?;
        f.seek(SeekFrom::Start(offset))?;
        let mut raw = vec![0; size as usize];
        f.read_exact(&mut raw)?;
        blte(&raw[30..], &self.keys)
    }
    /// Encoded keys for content keys.
    fn ekeys(&self, wanted: &[[u8; 16]]) -> Result<HashMap<[u8; 16], [u8; 16]>> {
        let b = &self.encoding;
        ensure!(b.len() > 22 && b[3] == 16 && b[4] == 16, "Unsupported encoding file");
        let page = be(&b[5..7]) * 1024;
        let pages = be(&b[9..13]);
        let espec = be(&b[18..22]);
        let start = 22 + espec + pages * 32;
        let wanted: HashSet<&[u8; 16]> = wanted.iter().collect();
        let mut out = HashMap::new();
        for p in 0..pages {
            let Some(page) = b.get(start + p * page..start + (p + 1) * page) else { break };
            let mut q = 0;
            while q + 22 <= page.len() {
                let count = page[q] as usize;
                if count == 0 {
                    break;
                }
                let ckey: [u8; 16] = page[q + 6..q + 22].try_into()?;
                if wanted.contains(&ckey) {
                    if let Some(e) = page.get(q + 22..q + 38) {
                        out.insert(ckey, e.try_into()?);
                    }
                }
                q += 22 + 16 * count;
            }
        }
        Ok(out)
    }
    /// Reads files by file ID, preferring English (US) versions.
    pub fn files(&self, ids: &[u32]) -> Result<HashMap<u32, Vec<u8>>> {
        let ckeys = root_lookup(&self.root, ids)?;
        let list: Vec<[u8; 16]> = ckeys.values().copied().collect();
        let ekeys = self.ekeys(&list)?;
        let mut out = HashMap::new();
        for (id, ckey) in ckeys {
            if let Some(e) = ekeys.get(&ckey) {
                out.insert(id, self.read_ekey(e)?);
            }
        }
        Ok(out)
    }
}

/// The newest index file of each of the 16 buckets.
fn load_index(data: &Path) -> Result<HashMap<[u8; 9], (u32, u64, u32)>> {
    let mut latest: BTreeMap<String, (u64, PathBuf)> = BTreeMap::new();
    for e in fs::read_dir(data.join("data")).context("No local game data")? {
        let e = e?;
        let name = e.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".idx") else { continue };
        if stem.len() != 10 {
            continue;
        }
        let Ok(version) = u64::from_str_radix(&stem[2..], 16) else { continue };
        let bucket = stem[..2].to_string();
        if latest.get(&bucket).is_none_or(|(v, _)| version > *v) {
            latest.insert(bucket, (version, e.path()));
        }
    }
    ensure!(!latest.is_empty(), "No local game data");
    let mut index = HashMap::new();
    for (_, path) in latest.values() {
        let b = fs::read(path)?;
        let header = le32(&b, 0)? as usize;
        let mut pos = (8 + header + 15) & !15;
        let size = le32(&b, pos)? as usize;
        pos += 8;
        let entries = b.get(pos..pos + size).context("Truncated index")?;
        for e in entries.chunks_exact(18) {
            let key: [u8; 9] = e[..9].try_into()?;
            let packed = be(&e[9..14]) as u64;
            let len = u32::from_le_bytes(e[14..18].try_into()?);
            index.entry(key).or_insert(((packed >> 30) as u32, packed & 0x3FFF_FFFF, len));
        }
    }
    Ok(index)
}

/// Content keys for file IDs from the root file.
fn root_lookup(b: &[u8], ids: &[u32]) -> Result<HashMap<u32, [u8; 16]>> {
    let wanted: HashSet<u32> = ids.iter().copied().collect();
    let mut out: HashMap<u32, ([u8; 16], bool)> = HashMap::new();
    let (mut pos, version) = if b.get(..4) == Some(b"TSFM") {
        (le32(b, 4)? as usize, le32(b, 8)?)
    } else {
        (0, 0)
    };
    while pos + 12 <= b.len() {
        let n = le32(b, pos)? as usize;
        let (locale, flags) = if version >= 2 {
            let f = le32(b, pos + 8)? | le32(b, pos + 12)? | ((*b.get(pos + 16).context("Truncated root")? as u32) << 17);
            pos += 17;
            (le32(b, pos - 13)?, f)
        } else {
            pos += 12;
            (le32(b, pos - 4)?, le32(b, pos - 8)?)
        };
        let named = version == 0 || flags & 0x1000_0000 == 0;
        let ckeys = pos + 4 * n;
        let mut id: i64 = -1;
        for i in 0..n {
            id += le32(b, pos + 4 * i)? as i32 as i64 + 1;
            let Ok(fid) = u32::try_from(id) else { continue };
            if wanted.contains(&fid) {
                let english = locale & 0x2 != 0;
                if out.get(&fid).is_none_or(|(_, e)| !e && english) {
                    let k = b.get(ckeys + 16 * i..ckeys + 16 * i + 16).context("Truncated root")?;
                    out.insert(fid, (k.try_into()?, english));
                }
            }
        }
        pos = ckeys + 16 * n + if named { 8 * n } else { 0 };
    }
    Ok(out.into_iter().map(|(k, (v, _))| (k, v)).collect())
}

fn blte(b: &[u8], keys: &HashMap<u64, [u8; 16]>) -> Result<Vec<u8>> {
    ensure!(b.get(..4) == Some(b"BLTE"), "Bad BLTE data");
    let header = be(b.get(4..8).context("Truncated BLTE")?);
    let mut chunks = vec![];
    let mut pos = 8;
    if header > 0 {
        let count = be(b.get(9..12).context("Truncated BLTE")?);
        for i in 0..count {
            let h = b.get(12 + 24 * i..20 + 24 * i).context("Truncated BLTE")?;
            chunks.push((be(&h[..4]), Some(be(&h[4..8]))));
        }
        pos = header;
    } else {
        chunks.push((b.len() - 8, None));
    }
    let mut out = vec![];
    for (i, (len, size)) in chunks.into_iter().enumerate() {
        let chunk = b.get(pos..pos + len).context("Truncated BLTE")?;
        pos += len;
        chunk_into(chunk, i, size, keys, &mut out)?;
        ensure!(out.len() <= MAX_FILE, "File too large");
    }
    Ok(out)
}
fn chunk_into(c: &[u8], index: usize, size: Option<usize>, keys: &HashMap<u64, [u8; 16]>, out: &mut Vec<u8>) -> Result<()> {
    match c.first() {
        Some(b'N') => out.extend_from_slice(&c[1..]),
        Some(b'Z') => {
            let mut z = flate2::read::ZlibDecoder::new(&c[1..]).take(MAX_FILE as u64);
            z.read_to_end(out)?;
        }
        Some(b'E') => {
            // Encrypted: decrypt with a known key, else leave zeros. The game
            // only gets some keys once that content is released.
            let name = c.get(2..10).map(|k| u64::from_le_bytes(k.try_into().unwrap()));
            let ivlen = *c.get(10).context("Truncated block")? as usize;
            let key = name.and_then(|n| keys.get(&n));
            match (key, c.get(11..11 + ivlen), c.get(11 + ivlen)) {
                (Some(key), Some(iv), Some(b'S')) if ivlen <= 8 => {
                    let mut nonce = [0u8; 8];
                    nonce[..ivlen].copy_from_slice(iv);
                    for (i, n) in nonce.iter_mut().take(4).enumerate() {
                        *n ^= (index >> (8 * i)) as u8;
                    }
                    let plain = salsa20(key, &nonce, &c[12 + ivlen..]);
                    chunk_into(&plain, index, size, keys, out)?
                }
                _ => out.resize(out.len() + size.context("Encrypted file")?, 0),
            }
        }
        _ => return Err(anyhow!("Unsupported BLTE block")),
    }
    Ok(())
}
fn salsa20(key: &[u8; 16], nonce: &[u8; 8], data: &[u8]) -> Vec<u8> {
    let w = |b: &[u8], i: usize| u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap());
    let c = b"expand 16-byte k";
    let mut out = Vec::with_capacity(data.len());
    for (counter, chunk) in data.chunks(64).enumerate() {
        let state = [
            w(c, 0), w(key, 0), w(key, 1), w(key, 2), w(key, 3), w(c, 1), w(nonce, 0), w(nonce, 1),
            counter as u32, (counter as u64 >> 32) as u32, w(c, 2), w(key, 0), w(key, 1), w(key, 2), w(key, 3), w(c, 3),
        ];
        let mut x = state;
        let quarter = |x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize| {
            x[b] ^= x[a].wrapping_add(x[d]).rotate_left(7);
            x[c] ^= x[b].wrapping_add(x[a]).rotate_left(9);
            x[d] ^= x[c].wrapping_add(x[b]).rotate_left(13);
            x[a] ^= x[d].wrapping_add(x[c]).rotate_left(18);
        };
        for _ in 0..10 {
            quarter(&mut x, 0, 4, 8, 12);
            quarter(&mut x, 5, 9, 13, 1);
            quarter(&mut x, 10, 14, 2, 6);
            quarter(&mut x, 15, 3, 7, 11);
            quarter(&mut x, 0, 1, 2, 3);
            quarter(&mut x, 5, 6, 7, 4);
            quarter(&mut x, 10, 11, 8, 9);
            quarter(&mut x, 15, 12, 13, 14);
        }
        let stream: Vec<u8> = (0..16).flat_map(|i| x[i].wrapping_add(state[i]).to_le_bytes()).collect();
        out.extend(chunk.iter().zip(stream).map(|(a, b)| a ^ b));
    }
    out
}

/// A WDC5 database table. Values are raw 32-bit words; arrays are vectors.
pub struct Table {
    pub hash: u32,
    pub layout: u32,
    pub rows: Vec<Row>,
    strings: Vec<u8>,
    record_size: usize,
    total_records: usize,
    field_bytes: Vec<usize>,
}
#[derive(Clone)]
pub struct Row {
    pub id: u32,
    global: usize,
    pub vals: Vec<Vec<u32>>,
    /// The foreign key from the relationship map, e.g. SpellMisc's SpellID.
    pub rel: Option<u32>,
}
impl Row {
    pub fn get(&self, field: usize) -> u32 {
        self.vals.get(field).and_then(|v| v.first()).copied().unwrap_or(0)
    }
}
fn bits(rec: &[u8], offset: usize, n: usize) -> u32 {
    if n == 0 {
        return 0;
    }
    let start = offset / 8;
    let mut v: u64 = 0;
    for i in 0..(offset % 8 + n).div_ceil(8).min(8) {
        v |= (*rec.get(start + i).unwrap_or(&0) as u64) << (8 * i);
    }
    ((v >> (offset % 8)) & ((1u64 << n.min(32)) - 1)) as u32
}
impl Table {
    pub fn parse(b: &[u8]) -> Result<Self> {
        ensure!(b.get(..4) == Some(b"WDC5"), "Unsupported table format");
        let h = |i: usize| le32(b, 136 + 4 * i);
        let (fields, record_size, hash, layout) = (h(1)? as usize, h(2)? as usize, h(4)?, h(5)?);
        let flags = u16::from_le_bytes(b.get(172..174).context("Truncated table")?.try_into()?);
        ensure!(flags & 1 == 0, "Sparse tables aren't supported");
        let (info_size, common_size, pallet_size, sections) = (
            le32(b, 188)? as usize,
            le32(b, 192)? as usize,
            le32(b, 196)? as usize,
            le32(b, 200)? as usize,
        );
        let mut pos = 204;
        let mut secs = vec![];
        for _ in 0..sections {
            let s = b.get(pos..pos + 40).context("Truncated table")?;
            let w = |i: usize| u32::from_le_bytes(s[8 + 4 * i..12 + 4 * i].try_into().unwrap()) as usize;
            let tact = u64::from_le_bytes(s[..8].try_into()?);
            // Offset, records, string bytes, ID list bytes, copy count, relationship bytes.
            secs.push((tact, w(0), w(1), w(2), w(4), w(7), w(5)));
            pos += 40;
        }
        let sizes: Vec<i16> = (0..fields)
            .map(|i| Ok(i16::from_le_bytes(b.get(pos + 4 * i..pos + 4 * i + 2).context("Truncated table")?.try_into()?)))
            .collect::<Result<_>>()?;
        pos += 4 * fields;
        let mut info = vec![];
        for i in 0..info_size / 24 {
            let at = pos + 24 * i;
            let w = |k: usize| le32(b, at + 4 + 4 * k);
            let off = u16::from_le_bytes(b.get(at..at + 2).context("Truncated table")?.try_into()?) as usize;
            let size = u16::from_le_bytes(b[at + 2..at + 4].try_into()?) as usize;
            info.push((off, size, w(0)? as usize, w(1)?, w(2)?, w(3)? as usize, w(4)? as usize));
        }
        pos += info_size;
        let pallet = b.get(pos..pos + pallet_size).context("Truncated table")?;
        pos += pallet_size;
        let common = b.get(pos..pos + common_size).context("Truncated table")?;
        let (mut p, mut c) = (0, 0);
        let mut pallet_at = vec![];
        let mut commons: Vec<HashMap<u32, u32>> = vec![];
        for &(_, _, extra, storage, ..) in &info {
            pallet_at.push(p);
            let mut map = HashMap::new();
            if storage == 3 || storage == 4 {
                p += extra;
            }
            if storage == 2 {
                for k in 0..extra / 8 {
                    map.insert(le32(common, c + 8 * k)?, le32(common, c + 8 * k + 4)?);
                }
                c += extra;
            }
            commons.push(map);
        }
        let total_records: usize = secs.iter().map(|s| s.2).sum();
        let mut strings = vec![];
        for s in &secs {
            strings.extend_from_slice(b.get(s.1 + s.2 * record_size..s.1 + s.2 * record_size + s.3).context("Truncated table")?);
        }
        let mut rows: Vec<Row> = vec![];
        let mut global = 0;
        for &(tact, offset, count, string_size, id_size, copies, rel_size) in &secs {
            let records = b.get(offset..offset + count * record_size).context("Truncated table")?;
            let mut q = offset + count * record_size + string_size;
            let ids: Vec<u32> = (0..id_size / 4).map(|i| le32(b, q + 4 * i)).collect::<Result<_>>()?;
            q += id_size;
            let copy: Vec<(u32, u32)> = (0..copies).map(|i| Ok((le32(b, q + 8 * i)?, le32(b, q + 8 * i + 4)?))).collect::<Result<_>>()?;
            q += 8 * copies;
            // Relationship map: count, min, max, then (foreign ID, record index).
            let mut rel: HashMap<usize, u32> = HashMap::new();
            if rel_size >= 12 {
                let n = le32(b, q)? as usize;
                for k in 0..n.min((rel_size - 12) / 8) {
                    rel.insert(le32(b, q + 16 + 8 * k)? as usize, le32(b, q + 12 + 8 * k)?);
                }
            }
            if tact != 0 && records.iter().all(|x| *x == 0) {
                // Still encrypted: not released to this client.
                global += count;
                continue;
            }
            for r in 0..count {
                let rec = &records[r * record_size..(r + 1) * record_size];
                let id = ids.get(r).copied().unwrap_or(0);
                let mut vals = vec![];
                for (f, &(off, size, _, storage, v1, v2, v3)) in info.iter().enumerate() {
                    vals.push(match storage {
                        0 => {
                            let each = (32 - *sizes.get(f).unwrap_or(&0) as i32).clamp(1, 32) as usize;
                            (0..(size / each).max(1)).map(|k| bits(rec, off + k * each, each)).collect()
                        }
                        1 | 5 => vec![bits(rec, off, v2 as usize)],
                        2 => vec![*commons[f].get(&id).unwrap_or(&v1)],
                        3 => {
                            let i = bits(rec, off, v2 as usize) as usize;
                            vec![le32(pallet, pallet_at[f] + 4 * i)?]
                        }
                        4 => {
                            let i = bits(rec, off, v2 as usize) as usize;
                            (0..v3).map(|k| le32(pallet, pallet_at[f] + 4 * (i * v3 + k))).collect::<Result<_>>()?
                        }
                        _ => return Err(anyhow!("Unknown field storage")),
                    });
                }
                rows.push(Row { id, global, vals, rel: rel.get(&r).copied() });
                global += 1;
            }
            for (new, old) in copy {
                if let Some(row) = rows.iter().find(|r| r.id == old).cloned() {
                    rows.push(Row { id: new, ..row });
                }
            }
        }
        Ok(Table {
            hash,
            layout,
            rows,
            strings,
            record_size,
            total_records,
            field_bytes: info.iter().map(|i| i.0 / 8).collect(),
        })
    }
    /// A sparse table made only of strings (like Spell.db2's texts): record
    /// ID -> its strings, and the table hash for hotfixes.
    pub fn sparse_strings(b: &[u8]) -> Result<(u32, HashMap<u32, Vec<String>>)> {
        ensure!(b.get(..4) == Some(b"WDC5"), "Unsupported table format");
        let hash = le32(b, 152)?;
        let flags = u16::from_le_bytes(b.get(172..174).context("Truncated table")?.try_into()?);
        ensure!(flags & 1 == 1, "Not a sparse table");
        let mut out = HashMap::new();
        for k in 0..le32(b, 200)? as usize {
            let s = b.get(204 + 40 * k..244 + 40 * k).context("Truncated table")?;
            let w = |i: usize| u32::from_le_bytes(s[8 + 4 * i..12 + 4 * i].try_into().unwrap()) as usize;
            let tact = u64::from_le_bytes(s[..8].try_into()?);
            // Offset, offset-records end, ID list bytes, relationship bytes,
            // offset map entries, copy count.
            let (offset, end, id_size, rel_size, map_count, copies) = (w(0), w(3), w(4), w(5), w(6), w(7));
            if tact != 0 && b.get(offset..end).is_none_or(|d| d.iter().all(|x| *x == 0)) {
                continue;
            }
            let mut q = end;
            let ids: Vec<u32> = (0..id_size / 4).map(|i| le32(b, q + 4 * i)).collect::<Result<_>>()?;
            q += id_size + 8 * copies;
            let map = q;
            q += 6 * map_count + rel_size;
            for i in 0..map_count {
                let at = le32(b, map + 6 * i)? as usize;
                let size = u16::from_le_bytes(b.get(map + 6 * i + 4..map + 6 * i + 6).context("Truncated table")?.try_into()?) as usize;
                let id = le32(b, q + 4 * i).ok().or_else(|| ids.get(i).copied()).unwrap_or(0);
                let Some(rec) = b.get(at..at + size) else { continue };
                out.insert(id, split_strings(rec));
            }
        }
        Ok((hash, out))
    }
    /// A string field: its value is an offset from the field's own position.
    pub fn string(&self, row: &Row, field: usize) -> Option<String> {
        let at = (row.global * self.record_size + self.field_bytes.get(field)?) as i64 + row.get(field) as i64
            - (self.total_records * self.record_size) as i64;
        let start = usize::try_from(at).ok()?;
        let rest = self.strings.get(start..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
}

/// Null-terminated strings, back to back.
pub fn split_strings(data: &[u8]) -> Vec<String> {
    let mut v: Vec<String> = data.split(|b| *b == 0).map(|s| String::from_utf8_lossy(s).into_owned()).collect();
    if data.last() == Some(&0) {
        v.pop();
    }
    v
}
/// Hotfix records the client cached (DBCache.bin, version 9): table hash,
/// record ID and row bytes for each valid record.
pub fn hotfixes(path: &Path) -> Vec<(u32, u32, Vec<u8>)> {
    let Ok(b) = fs::read(path) else { return vec![] };
    if b.get(..4) != Some(b"XFTH") || le32(&b, 4).ok() != Some(9) {
        return vec![];
    }
    let mut out = vec![];
    let mut pos = 44;
    while pos + 32 <= b.len() && &b[pos..pos + 4] == b"XFTH" {
        let (Ok(table), Ok(id), Ok(size)) = (le32(&b, pos + 16), le32(&b, pos + 20), le32(&b, pos + 24)) else { break };
        let Some(data) = b.get(pos + 32..pos + 32 + size as usize) else { break };
        if b[pos + 28] == 1 {
            out.push((table, id, data.to_vec()));
        }
        pos += 32 + size as usize;
    }
    out
}

#[test]
fn salsa20_vector() {
    // eSTREAM Salsa20/12-free 128-bit test vector set 1, vector 0 (20 rounds).
    let mut key = [0u8; 16];
    key[0] = 0x80;
    let out = salsa20(&key, &[0; 8], &[0; 64]);
    assert_eq!(
        out[..16].iter().map(|b| format!("{b:02X}")).collect::<String>(),
        "4DFA5E481DA23EA09A31022050859936"
    );
}
#[test]
fn reads_bits() {
    let rec = [0b1010_1100, 0b0000_0011, 0xFF];
    assert_eq!(bits(&rec, 2, 3), 0b011);
    assert_eq!(bits(&rec, 6, 4), 0b1110);
    assert_eq!(bits(&rec, 0, 0), 0);
}
