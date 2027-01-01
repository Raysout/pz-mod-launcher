use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::long;
use crate::profiles::write_atomic;
use crate::system::{now, timestamp};
use crate::{CoreResult, Error};

const SEEN: &str = "vistas.json";
pub const THUMB: &str = "thumb.png";
pub const MULTIPLAYER: &str = "Multiplayer";
const PLAYER_SUFFIX: &str = "_player";
const HALF: &str = "pzmm-recuperando";
const MARK: &str = "_copia_";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Game,
    Profile(String),
}

impl Place {
    pub fn folder(&self) -> String {
        match self {
            Place::Game => "juego".into(),
            Place::Profile(id) => format!("perfil-{id}"),
        }
    }

    pub fn of(folder: &str) -> Option<Place> {
        match folder.strip_prefix("perfil-") {
            Some(id) => Some(Place::Profile(id.into())),
            None => (folder == "juego").then_some(Place::Game),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostFiles {
    pub server_name: String,
    pub player_dir: Option<PathBuf>,
    pub db_files: Vec<PathBuf>,
    pub server_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Save {
    pub place: Place,
    pub mode: String,
    pub name: String,
    pub dir: PathBuf,
    pub changed: u64,
    pub server_name: Option<String>,
}

impl Save {
    pub fn key(&self) -> String {
        key(&self.place, &self.mode, &self.name)
    }

    pub fn is_host(&self) -> bool {
        self.server_name.is_some()
    }
}

pub fn host_save_folder(server_name: &str) -> String {
    server_name.replace(' ', "_")
}

fn ends_with_ignore_ascii_case(haystack: &str, suffix: &str) -> bool {
    haystack.len() >= suffix.len()
        && haystack[haystack.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

fn strip_prefix_ignore_ascii_case<'a>(haystack: &'a str, prefix: &str) -> Option<&'a str> {
    (haystack.len() >= prefix.len() && haystack[..prefix.len()].eq_ignore_ascii_case(prefix))
        .then(|| &haystack[prefix.len()..])
}

/// Finds the matching local host server name in `<cache>/Server/<name>.ini` for
/// a folder under `<cache>/Saves/Multiplayer/<save_folder>`.
/// Returns `None` for remote server caches and `*_player` companion folders.
pub fn find_host_server_name(cache: &Path, save_folder: &str) -> Option<String> {
    if save_folder.is_empty() || ends_with_ignore_ascii_case(save_folder, PLAYER_SUFFIX) {
        return None;
    }
    let server_dir = cache.join("Server");
    let mut fallback: Option<String> = None;
    for entry in fs::read_dir(&server_dir).into_iter().flatten().flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ini"))
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let mapped = host_save_folder(stem);
        if mapped == save_folder {
            return Some(stem.to_string());
        }
        if fallback.is_none() && mapped.eq_ignore_ascii_case(save_folder) {
            fallback = Some(stem.to_string());
        }
    }
    fallback
}

/// Collects companion host multiplayer files (`_player` folder, `db/<name>.db*`, `Server/<name>*`)
/// for a verified local host world in `<cache>/Saves/Multiplayer/<save_folder>`.
pub fn host_files(cache: &Path, save_folder: &str) -> Option<HostFiles> {
    let server_name = find_host_server_name(cache, save_folder)?;
    let player = cache
        .join("Saves")
        .join(MULTIPLAYER)
        .join(format!("{save_folder}{PLAYER_SUFFIX}"));
    let player_dir = player.is_dir().then_some(player);

    let db_exact = format!("{server_name}.db");
    let db_sidecar = format!("{server_name}.db-");
    let mut db_files: Vec<PathBuf> = fs::read_dir(cache.join("db"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.eq_ignore_ascii_case(&db_exact)
                || strip_prefix_ignore_ascii_case(&n, &db_sidecar).is_some()
        })
        .map(|e| e.path())
        .collect();
    db_files.sort();

    let ini_exact = format!("{server_name}.ini");
    let srv_prefix = format!("{server_name}_");
    let mut server_files: Vec<PathBuf> = fs::read_dir(cache.join("Server"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.eq_ignore_ascii_case(&ini_exact)
                || strip_prefix_ignore_ascii_case(&n, &srv_prefix).is_some()
        })
        .map(|e| e.path())
        .collect();
    server_files.sort();

    Some(HostFiles {
        server_name,
        player_dir,
        db_files,
        server_files,
    })
}

/// Reads the enabled mod IDs from `Server/<server_name>.ini` (`Mods=...`).
pub fn host_mods(cache: &Path, server_name: &str) -> Option<Vec<String>> {
    let text = fs::read_to_string(cache.join("Server").join(format!("{server_name}.ini"))).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Mods=") {
            let mods: Vec<String> = rest
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(crate::modinfo::normalize_id)
                .collect();
            return Some(mods);
        }
    }
    None
}

fn cache_of(save: &Save) -> Option<&Path> {
    save.dir.parent()?.parent()?.parent()
}

/// Locates the thumbnail image for a save (checking `<save>_player/thumb.png` for host worlds).
pub fn thumb_path(save: &Save) -> Option<PathBuf> {
    let direct = save.dir.join(THUMB);
    if direct.is_file() {
        return Some(direct);
    }
    if save.is_host() {
        let player = save
            .dir
            .with_file_name(format!("{}{PLAYER_SUFFIX}", save.name))
            .join(THUMB);
        if player.is_file() {
            return Some(player);
        }
    }
    None
}

/// Computes total disk bytes for a save (including `_player`, `db/`, and `Server/` for host worlds).
pub fn save_size(save: &Save) -> u64 {
    let mut total = crate::trial::folder_size(&save.dir);
    if save.is_host()
        && let Some(cache) = cache_of(save)
        && let Some(hf) = host_files(cache, &save.name)
    {
        if let Some(ref p) = hf.player_dir {
            total = total.saturating_add(crate::trial::folder_size(p));
        }
        for f in hf.db_files.iter().chain(hf.server_files.iter()) {
            if let Ok(m) = fs::metadata(f) {
                total = total.saturating_add(m.len());
            }
        }
    }
    total
}

fn host_changed_at(dir: &Path, hf: &HostFiles) -> u64 {
    let mut latest = changed_at(dir);
    if let Some(ref p) = hf.player_dir {
        latest = latest.max(changed_at(p));
    }
    for f in hf.db_files.iter().chain(hf.server_files.iter()) {
        if let Ok(m) = fs::metadata(f) {
            latest = latest.max(seconds(&m));
        }
    }
    latest
}

pub fn split_key(key: &str) -> Option<(Place, String, String)> {
    let parts: Vec<&str> = key.split('/').collect();
    let bad = |p: &&str| p.is_empty() || p.trim_matches('.').is_empty() || p.contains(['\\', ':']);
    match parts[..] {
        [place, mode, name] if !parts.iter().any(bad) => {
            Some((Place::of(place)?, mode.into(), name.into()))
        }
        _ => None,
    }
}

pub fn save_at(cache: &Path, place: Place, mode: &str, name: &str) -> Option<Save> {
    let dir = cache.join("Saves").join(mode).join(name);
    if !dir.is_dir() {
        return None;
    }
    if mode.eq_ignore_ascii_case(MULTIPLAYER) {
        let hf = host_files(cache, name)?;
        let changed = host_changed_at(&dir, &hf);
        Some(Save {
            place,
            mode: mode.into(),
            name: name.into(),
            changed,
            dir,
            server_name: Some(hf.server_name),
        })
    } else {
        Some(Save {
            place,
            mode: mode.into(),
            name: name.into(),
            changed: changed_at(&dir),
            dir,
            server_name: None,
        })
    }
}

fn key(place: &Place, mode: &str, name: &str) -> String {
    format!("{}/{mode}/{name}", place.folder())
}

fn seconds(m: &fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

pub fn changed_at(dir: &Path) -> u64 {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    files
        .filter_map(|e| e.metadata().ok().filter(fs::Metadata::is_file))
        .chain(fs::metadata(dir).ok())
        .map(|m| seconds(&m))
        .max()
        .unwrap_or(0)
}

fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .collect()
}

pub fn saves(cache: &Path, place: Place) -> Vec<Save> {
    let mut out = Vec::new();
    for (mode, dir) in folders(&cache.join("Saves")) {
        if mode.eq_ignore_ascii_case(MULTIPLAYER) {
            for (name, save_dir) in folders(&dir) {
                let Some(hf) = host_files(cache, &name) else {
                    continue;
                };
                let changed = host_changed_at(&save_dir, &hf);
                out.push(Save {
                    place: place.clone(),
                    mode: mode.clone(),
                    name,
                    dir: save_dir,
                    changed,
                    server_name: Some(hf.server_name),
                });
            }
        } else {
            for (name, save_dir) in folders(&dir) {
                out.push(Save {
                    place: place.clone(),
                    mode: mode.clone(),
                    name,
                    changed: changed_at(&save_dir),
                    dir: save_dir,
                    server_name: None,
                });
            }
        }
    }
    out.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.name.cmp(&b.name)));
    out
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen(BTreeMap<String, u64>);

impl Seen {
    pub fn baseline(saves: &[Save]) -> Seen {
        Seen(saves.iter().map(|s| (s.key(), s.changed)).collect())
    }

    pub fn read(root: &Path) -> Option<Seen> {
        serde_json::from_str(&fs::read_to_string(root.join(SEEN)).ok()?).ok()
    }

    pub fn write(&self, root: &Path) -> CoreResult<()> {
        fs::create_dir_all(root).map_err(Error::io(root))?;
        let text = serde_json::to_string(self).expect("a map of dates serializes");
        write_atomic(&root.join(SEEN), &text)
    }

    pub fn changed(&self, saves: &[Save]) -> Vec<Save> {
        saves
            .iter()
            .filter(|s| self.0.get(&s.key()) != Some(&s.changed))
            .cloned()
            .collect()
    }

    pub fn mark(&mut self, save: &Save) {
        self.0.insert(save.key(), save.changed);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CopyMod {
    pub id: String,
    #[serde(rename = "version")]
    pub stamp: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Data {
    #[serde(rename = "hecha")]
    made: u64,
    #[serde(rename = "partida_cambio")]
    changed: u64,
    #[serde(rename = "tamaño")]
    bytes: u64,
    #[serde(rename = "juego")]
    game: Option<String>,
    mods: Option<Vec<CopyMod>>,
    #[serde(rename = "fijada", default)]
    pinned: bool,
    #[serde(rename = "host_bundle", default)]
    host_bundle: bool,
    #[serde(rename = "servidor", default)]
    server_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CopyInfo {
    pub id: String,
    pub place: Place,
    pub mode: String,
    pub name: String,
    pub made: u64,
    pub changed: u64,
    pub bytes: u64,
    pub game: Option<String>,
    pub mods: Option<Vec<CopyMod>>,
    pub pinned: bool,
    pub damaged: bool,
    pub host_bundle: bool,
    pub server_name: Option<String>,
}

impl CopyInfo {
    pub fn key(&self) -> String {
        key(&self.place, &self.mode, &self.name)
    }
}

fn file(root: &Path, id: &str, extension: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    p.extend(id.split('/'));
    p.with_extension(extension)
}

fn read_copy(root: &Path, id: String, place: Place, mode: &str, name: &str) -> CopyInfo {
    let zip = fs::metadata(file(root, &id, "zip"));
    let data = fs::read_to_string(file(root, &id, "json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Data>(&t).ok());
    let size = zip.as_ref().map_or(0, fs::Metadata::len);
    let (mode, name) = (mode.to_string(), name.to_string());
    match data {
        Some(d) => CopyInfo {
            damaged: zip.is_err() || size != d.bytes,
            id,
            place,
            mode,
            name,
            made: d.made,
            changed: d.changed,
            bytes: size,
            game: d.game,
            mods: d.mods,
            pinned: d.pinned,
            host_bundle: d.host_bundle,
            server_name: d.server_name,
        },
        None => CopyInfo {
            damaged: true,
            id,
            place,
            mode,
            name,
            made: zip.as_ref().map_or(0, seconds),
            changed: 0,
            bytes: size,
            game: None,
            mods: None,
            pinned: false,
            host_bundle: false,
            server_name: None,
        },
    }
}

pub fn list(root: &Path) -> Vec<CopyInfo> {
    let mut out = Vec::new();
    for (place_name, dir) in folders(root) {
        let Some(place) = Place::of(&place_name) else {
            continue;
        };
        for (mode, dir) in folders(&dir) {
            for (name, dir) in folders(&dir) {
                out.extend(read_copies(root, &dir, &place, &mode, &name));
            }
        }
    }
    newest_first(&mut out);
    out
}

fn newest_first(v: &mut [CopyInfo]) {
    v.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.id.cmp(&a.id)));
}

fn read_copies(root: &Path, dir: &Path, place: &Place, mode: &str, name: &str) -> Vec<CopyInfo> {
    let mut ids: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "zip" || x == "json"))
        .filter_map(|p| Some(p.file_stem()?.to_string_lossy().to_string()))
        .collect();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .map(|stem| {
            let id = format!("{}/{stem}", key(place, mode, name));
            read_copy(root, id, place.clone(), mode, name)
        })
        .collect()
}

pub fn copies_of(root: &Path, save: &str) -> Vec<CopyInfo> {
    let Some((place, mode, name)) = split_key(save) else {
        return Vec::new();
    };
    let dir = root.join(place.folder()).join(&mode).join(&name);
    let mut out = read_copies(root, &dir, &place, &mode, &name);
    newest_first(&mut out);
    out
}

pub fn find(root: &Path, id: &str) -> CoreResult<CopyInfo> {
    let save = id.rsplit_once('/').map_or("", |(save, _)| save);
    copies_of(root, save)
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| Error::NotFound(format!("la copia {id}")))
}

pub fn thumb(root: &Path, id: &str) -> Option<Vec<u8>> {
    let c = find(root, id).ok()?;
    fs::read(file(root, &c.id, "png")).ok()
}

pub fn pin(root: &Path, id: &str, on: bool) -> CoreResult<()> {
    let c = find(root, id)?;
    let path = file(root, &c.id, "json");
    let text = fs::read_to_string(&path).map_err(Error::io(&path))?;
    let json = |source| Error::Json {
        path: path.clone(),
        source,
    };
    let mut d: Data = serde_json::from_str(&text).map_err(json)?;
    d.pinned = on;
    write_atomic(&path, &serde_json::to_string_pretty(&d).map_err(json)?)
}

pub fn extra(copies: &[CopyInfo], keep: usize) -> Vec<String> {
    let mut v: Vec<&CopyInfo> = copies.iter().filter(|c| !c.pinned && !c.damaged).collect();
    v.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.id.cmp(&a.id)));
    v.into_iter().skip(keep).map(|c| c.id.clone()).collect()
}

pub fn files_of(root: &Path, id: &str) -> CoreResult<Vec<PathBuf>> {
    let c = find(root, id)?;
    Ok(["zip", "json", "png"]
        .map(|x| file(root, &c.id, x))
        .into_iter()
        .filter(|p| p.is_file())
        .collect())
}

pub fn restored_size(root: &Path, id: &str) -> CoreResult<u64> {
    let c = find(root, id)?;
    let size = open_zip(&file(root, &c.id, "zip"))?.decompressed_size();
    Ok(size.map_or(c.bytes, |n| u64::try_from(n).unwrap_or(u64::MAX)))
}

pub fn clean_leftovers(root: &Path) {
    for e in walkdir::WalkDir::new(root).into_iter().flatten() {
        if e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "tmp") {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub fn clean_half_restored(cache: &Path) {
    let half = cache.join(HALF);
    if half.is_dir() {
        let _ = fs::remove_dir_all(long(&half));
    }
}

fn zip_error(path: &Path) -> impl Fn(zip::result::ZipError) -> Error + '_ {
    move |source| Error::Zip {
        path: path.to_path_buf(),
        source,
    }
}

fn walk_error(e: walkdir::Error) -> Error {
    let path = e.path().map(Path::to_path_buf).unwrap_or_default();
    Error::Io {
        path,
        source: e.into(),
    }
}

pub fn create(
    root: &Path,
    save: &Save,
    game: Option<String>,
    mods: Option<Vec<CopyMod>>,
    on: &mut dyn FnMut(u64) -> bool,
) -> CoreResult<Option<CopyInfo>> {
    let made = now();
    let folder = file(root, &format!("{}/x", save.key()), "tmp");
    let folder = folder.parent().unwrap_or(root).to_path_buf();
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    let date = timestamp(made);
    let id = (1..)
        .map(|n| match n {
            1 => format!("{}/{date}", save.key()),
            n => format!("{}/{date}-{n}", save.key()),
        })
        .find(|id| !file(root, id, "zip").exists() && !file(root, id, "json").exists())
        .expect("some number is free");
    let tmp = file(root, &id, "tmp");
    let host = save
        .server_name
        .as_deref()
        .and_then(|_| cache_of(save).and_then(|c| host_files(c, &save.name)));
    let whole = match &host {
        Some(hf) => write_host_zip(&save.dir, hf, &tmp, on),
        None => write_zip(&save.dir, &tmp, on),
    };
    if !matches!(whole, Ok(true)) {
        let _ = fs::remove_file(&tmp);
        return whole.map(|_| None);
    }
    let bytes = fs::metadata(&tmp).map_err(Error::io(&tmp))?.len();
    let data = Data {
        made,
        changed: save.changed,
        bytes,
        game,
        mods,
        pinned: false,
        host_bundle: host.is_some(),
        server_name: host.as_ref().map(|hf| hf.server_name.clone()),
    };
    if let Some(thumb) = thumb_path(save) {
        let _ = fs::copy(thumb, file(root, &id, "png"));
    }
    let zip = file(root, &id, "zip");
    fs::rename(&tmp, &zip).map_err(Error::io(&zip))?;
    let json = serde_json::to_string_pretty(&data).expect("the data of a copy serializes");
    write_atomic(&file(root, &id, "json"), &json)?;
    find(root, &id).map(Some)
}

struct ZipPack<'a> {
    z: zip::ZipWriter<io::BufWriter<fs::File>>,
    options: zip::write::SimpleFileOptions,
    target: &'a Path,
    done: u64,
    entries: usize,
}

impl<'a> ZipPack<'a> {
    fn create(target: &'a Path) -> CoreResult<Self> {
        let out = fs::File::create(long(target)).map_err(Error::io(target))?;
        Ok(Self {
            z: zip::ZipWriter::new(io::BufWriter::new(out)),
            options: zip::write::SimpleFileOptions::default().compression_level(Some(1)),
            target,
            done: 0,
            entries: 0,
        })
    }

    fn add_dir(
        &mut self,
        dir: &Path,
        prefix: &str,
        on: &mut dyn FnMut(u64) -> bool,
    ) -> CoreResult<bool> {
        let bad = zip_error(self.target);
        let dir = long(dir);
        for e in walkdir::WalkDir::new(&dir).min_depth(1).sort_by_file_name() {
            let e = e.map_err(walk_error)?;
            let rel = e
                .path()
                .strip_prefix(&dir)
                .expect("inside the walked folder");
            let rel = rel.to_string_lossy().replace('\\', "/");
            let entry_name = if prefix.is_empty() {
                rel
            } else {
                format!("{prefix}/{rel}")
            };
            if e.file_type().is_dir() {
                self.z.add_directory(entry_name, self.options).map_err(&bad)?;
            } else if e.file_type().is_file() {
                let mut f = fs::File::open(e.path()).map_err(Error::io(e.path()))?;
                let size = f.metadata().map_err(Error::io(e.path()))?.len();
                self.z
                    .start_file(
                        entry_name,
                        self.options.large_file(size >= u64::from(u32::MAX)),
                    )
                    .map_err(&bad)?;
                self.done += io::copy(&mut f, &mut self.z).map_err(Error::io(e.path()))?;
                drop(f);
                if !on(self.done) {
                    return Ok(false);
                }
            } else {
                continue;
            }
            self.entries += 1;
        }
        Ok(true)
    }

    fn add_file(
        &mut self,
        path: &Path,
        prefix: &str,
        on: &mut dyn FnMut(u64) -> bool,
    ) -> CoreResult<bool> {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return Ok(true);
        };
        let bad = zip_error(self.target);
        let mut f = fs::File::open(long(path)).map_err(Error::io(path))?;
        let size = f.metadata().map_err(Error::io(path))?.len();
        self.z
            .start_file(
                format!("{prefix}/{name}"),
                self.options.large_file(size >= u64::from(u32::MAX)),
            )
            .map_err(&bad)?;
        self.done += io::copy(&mut f, &mut self.z).map_err(Error::io(path))?;
        drop(f);
        self.entries += 1;
        Ok(on(self.done))
    }

    fn finish_and_verify(self, on: &mut dyn FnMut(u64) -> bool) -> CoreResult<bool> {
        let bad = zip_error(self.target);
        let out = self.z.finish().map_err(&bad)?;
        let out = out.into_inner().map_err(|e| Error::Io {
            path: self.target.to_path_buf(),
            source: e.into_error(),
        })?;
        out.sync_all().map_err(Error::io(self.target))?;
        drop(out);

        let mut back = open_zip(self.target)?;
        if back.len() != self.entries {
            return Err(Error::Backup(
                "la copia de la partida quedó incompleta".into(),
            ));
        }
        for k in 0..back.len() {
            let mut f = back.by_index(k).map_err(&bad)?;
            io::copy(&mut f, &mut io::sink()).map_err(Error::io(self.target))?;
            if !on(self.done) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn write_host_zip(
    world_dir: &Path,
    hf: &HostFiles,
    target: &Path,
    on: &mut dyn FnMut(u64) -> bool,
) -> CoreResult<bool> {
    let mut pack = ZipPack::create(target)?;
    if !pack.add_dir(world_dir, "world", on)? {
        return Ok(false);
    }
    if let Some(ref player_dir) = hf.player_dir
        && !pack.add_dir(player_dir, "player", on)?
    {
        return Ok(false);
    }
    for db_file in &hf.db_files {
        if !pack.add_file(db_file, "db", on)? {
            return Ok(false);
        }
    }
    for srv_file in &hf.server_files {
        if !pack.add_file(srv_file, "server", on)? {
            return Ok(false);
        }
    }
    pack.finish_and_verify(on)
}

fn write_zip(dir: &Path, target: &Path, on: &mut dyn FnMut(u64) -> bool) -> CoreResult<bool> {
    let mut pack = ZipPack::create(target)?;
    if !pack.add_dir(dir, "", on)? {
        return Ok(false);
    }
    pack.finish_and_verify(on)
}

fn open_zip(path: &Path) -> CoreResult<zip::ZipArchive<io::BufReader<fs::File>>> {
    let f = fs::File::open(long(path)).map_err(Error::io(path))?;
    zip::ZipArchive::new(io::BufReader::new(f)).map_err(zip_error(path))
}

fn original_name(name: &str) -> &str {
    match name.split_once(MARK) {
        Some((first, rest))
            if !first.is_empty()
                && rest.chars().all(|c| c.is_ascii_digit() || "-_".contains(c)) =>
        {
            first
        }
        _ => name,
    }
}

pub fn restore(
    root: &Path,
    id: &str,
    cache: &Path,
    label: &str,
    on: &mut dyn FnMut(u64) -> bool,
) -> CoreResult<Option<PathBuf>> {
    let copy = find(root, id)?;
    if copy.damaged {
        return Err(Error::Backup("la copia de la partida está dañada".into()));
    }
    if label.is_empty()
        || !label
            .chars()
            .all(|c| c.is_ascii_digit() || "-_".contains(c))
    {
        return Err(Error::Backup("fecha de la copia no válida".into()));
    }
    let tmp = cache.join(HALF);
    let whole = extract(&file(root, &copy.id, "zip"), &tmp, on);
    let moved = whole.and_then(|whole| {
        if !whole {
            return Ok(None);
        }
        if copy.host_bundle {
            return restore_host(&copy, &tmp, cache, label);
        }
        let mode = cache.join("Saves").join(&copy.mode);
        fs::create_dir_all(&mode).map_err(Error::io(&mode))?;
        let base = format!("{}{MARK}{label}", original_name(&copy.name));
        let target = (1..)
            .map(|n| match n {
                1 => mode.join(&base),
                n => mode.join(format!("{base}_{n}")),
            })
            .find(|p| !p.exists())
            .expect("some number is free");
        fs::rename(&tmp, &target).map_err(Error::io(&target))?;
        Ok(Some(target))
    });
    if !matches!(moved, Ok(Some(_))) {
        let _ = fs::remove_dir_all(long(&tmp));
    }
    moved
}

fn rename_server_prefix(file_name: &str, old_server: &str, new_server: &str) -> String {
    match strip_prefix_ignore_ascii_case(file_name, old_server) {
        Some(rest) => format!("{new_server}{rest}"),
        None => format!("{new_server}_{file_name}"),
    }
}

fn host_target_free(cache: &Path, new_server: &str) -> bool {
    let save_folder = host_save_folder(new_server);
    let mp = cache.join("Saves").join(MULTIPLAYER);
    !mp.join(&save_folder).exists()
        && !mp.join(format!("{save_folder}{PLAYER_SUFFIX}")).exists()
        && !cache.join("db").join(format!("{new_server}.db")).exists()
        && !cache
            .join("Server")
            .join(format!("{new_server}.ini"))
            .exists()
}

fn restore_host(
    copy: &CopyInfo,
    tmp: &Path,
    cache: &Path,
    label: &str,
) -> CoreResult<Option<PathBuf>> {
    let world_src = tmp.join("world");
    if !world_src.is_dir() {
        return Err(Error::Backup("la copia de la partida está dañada".into()));
    }
    let old_server = copy.server_name.as_deref().unwrap_or(&copy.name);
    let base_server = format!("{}{MARK}{label}", original_name(old_server));
    let new_server = (1..)
        .map(|n| match n {
            1 => base_server.clone(),
            n => format!("{base_server}_{n}"),
        })
        .find(|cand| host_target_free(cache, cand))
        .expect("some host copy name is free");
    let new_save_folder = host_save_folder(&new_server);

    let mp_dir = cache.join("Saves").join(MULTIPLAYER);
    let db_dir = cache.join("db");
    let srv_dir = cache.join("Server");
    fs::create_dir_all(&mp_dir).map_err(Error::io(&mp_dir))?;
    fs::create_dir_all(&db_dir).map_err(Error::io(&db_dir))?;
    fs::create_dir_all(&srv_dir).map_err(Error::io(&srv_dir))?;

    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut created_files: Vec<PathBuf> = Vec::new();
    let rollback = |dirs: &[PathBuf], files: &[PathBuf]| {
        for f in files {
            let _ = fs::remove_file(long(f));
        }
        for d in dirs {
            let _ = fs::remove_dir_all(long(d));
        }
    };

    let world_dst = mp_dir.join(&new_save_folder);
    if let Err(e) = fs::rename(long(&world_src), long(&world_dst)).map_err(Error::io(&world_dst)) {
        rollback(&created_dirs, &created_files);
        return Err(e);
    }
    created_dirs.push(world_dst.clone());

    let player_src = tmp.join("player");
    if player_src.is_dir() {
        let player_dst = mp_dir.join(format!("{new_save_folder}{PLAYER_SUFFIX}"));
        if let Err(e) =
            fs::rename(long(&player_src), long(&player_dst)).map_err(Error::io(&player_dst))
        {
            rollback(&created_dirs, &created_files);
            return Err(e);
        }
        created_dirs.push(player_dst);
    }

    for (sub, dst_dir) in [("db", &db_dir), ("server", &srv_dir)] {
        let src_dir = tmp.join(sub);
        if !src_dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&src_dir).into_iter().flatten().flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let renamed = rename_server_prefix(&file_name, old_server, &new_server);
            let dst = dst_dir.join(&renamed);
            if dst.exists() {
                rollback(&created_dirs, &created_files);
                return Err(Error::Backup(format!(
                    "el archivo de destino ya existe: {}",
                    dst.display()
                )));
            }
            if let Err(e) = fs::rename(long(&entry.path()), long(&dst)).map_err(Error::io(&dst)) {
                rollback(&created_dirs, &created_files);
                return Err(e);
            }
            created_files.push(dst);
        }
    }

    let _ = fs::remove_dir_all(long(tmp));
    Ok(Some(world_dst))
}

fn extract(zip: &Path, to: &Path, on: &mut dyn FnMut(u64) -> bool) -> CoreResult<bool> {
    let bad = zip_error(zip);
    let mut z = open_zip(zip)?;
    let _ = fs::remove_dir_all(long(to));
    fs::create_dir_all(long(to)).map_err(Error::io(to))?;
    let mut done = 0;
    for k in 0..z.len() {
        let mut f = z.by_index(k).map_err(&bad)?;
        let Some(rel) = f.enclosed_name() else {
            return Err(Error::Backup("la copia de la partida está dañada".into()));
        };
        let target = long(&to.join(rel));
        if f.is_dir() {
            fs::create_dir_all(&target).map_err(Error::io(&target))?;
            continue;
        }
        if let Some(d) = target.parent() {
            fs::create_dir_all(d).map_err(Error::io(d))?;
        }
        let mut out = fs::File::create(&target).map_err(Error::io(&target))?;
        done += io::copy(&mut f, &mut out).map_err(Error::io(&target))?;
        if !on(done) {
            return Ok(false);
        }
    }
    Ok(true)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ModChanges {
    pub updated: Vec<String>,
    pub missing: Vec<String>,
}

pub fn mod_changes(copy: &CopyInfo, now: &BTreeMap<String, u64>) -> ModChanges {
    let mut out = ModChanges::default();
    for m in copy.mods.iter().flatten() {
        let Some(before) = m.stamp else { continue };
        match now.get(&m.id) {
            None => out.missing.push(m.id.clone()),
            Some(s) if *s != before => out.updated.push(m.id.clone()),
            Some(_) => {}
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatestBackup {
    pub made: u64,
    pub from_game: bool,
}

/// Picks the latest intact world backup timestamp for `profile_id`.
/// Prefers backups stored under `Place::Profile(profile_id)` and falls back to
/// `Place::Game` when the profile has no dedicated backups of its own.
pub fn latest_backup_for(
    profile_id: &str,
    entries: impl IntoIterator<Item = (Place, u64, bool)>,
) -> Option<LatestBackup> {
    let mut profile_best: Option<u64> = None;
    let mut game_best: Option<u64> = None;
    for (place, made, damaged) in entries {
        if damaged || made == 0 {
            continue;
        }
        match place {
            Place::Profile(id) if id == profile_id => {
                profile_best = Some(profile_best.map_or(made, |prev| prev.max(made)));
            }
            Place::Game => {
                game_best = Some(game_best.map_or(made, |prev| prev.max(made)));
            }
            Place::Profile(_) => {}
        }
    }
    if let Some(made) = profile_best {
        Some(LatestBackup {
            made,
            from_game: false,
        })
    } else {
        game_best.map(|made| LatestBackup {
            made,
            from_game: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_profile_backup_over_game_backup() {
        let entries = [
            (Place::Game, 2000, false),
            (Place::Profile("coop".into()), 1500, false),
            (Place::Profile("coop".into()), 1800, false),
            (Place::Profile("other".into()), 9999, false),
        ];
        assert_eq!(
            latest_backup_for("coop", entries),
            Some(LatestBackup {
                made: 1800,
                from_game: false,
            })
        );
    }

    #[test]
    fn falls_back_to_game_backup_when_profile_has_none() {
        let entries = [
            (Place::Game, 1200, false),
            (Place::Game, 2400, false),
            (Place::Profile("other".into()), 5000, false),
        ];
        assert_eq!(
            latest_backup_for("solo", entries),
            Some(LatestBackup {
                made: 2400,
                from_game: true,
            })
        );
    }

    #[test]
    fn ignores_damaged_and_zero_timestamp_backups() {
        let entries = [
            (Place::Profile("coop".into()), 9000, true),
            (Place::Profile("coop".into()), 0, false),
            (Place::Game, 5000, true),
            (Place::Game, 3000, false),
        ];
        assert_eq!(
            latest_backup_for("coop", entries),
            Some(LatestBackup {
                made: 3000,
                from_game: true,
            })
        );
    }

    #[test]
    fn returns_none_when_no_usable_backup_exists() {
        let entries = [
            (Place::Profile("other".into()), 4000, false),
            (Place::Profile("coop".into()), 5000, true),
        ];
        assert_eq!(latest_backup_for("coop", entries), None);
        assert_eq!(latest_backup_for("coop", []), None);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pzmm_save_copies_{tag}_{}_{}",
            std::process::id(),
            now()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn discovers_only_local_host_worlds_and_ignores_remote_cache_and_player_dirs() {
        let cache = temp_dir("discover");
        // Singleplayer save
        fs::create_dir_all(cache.join("Saves/Apocalypse/SoloRun")).unwrap();
        fs::write(cache.join("Saves/Apocalypse/SoloRun/map_t.bin"), b"sp").unwrap();

        // Host world with spaces in server name
        fs::create_dir_all(cache.join("Saves/Multiplayer/My_Coop_World")).unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/My_Coop_World/players.db"),
            b"players",
        )
        .unwrap();
        fs::create_dir_all(cache.join("Saves/Multiplayer/My_Coop_World_player")).unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/My_Coop_World_player/thumb.png"),
            b"png",
        )
        .unwrap();
        fs::create_dir_all(cache.join("db")).unwrap();
        fs::write(cache.join("db/My Coop World.db"), b"sqlite").unwrap();
        fs::create_dir_all(cache.join("Server")).unwrap();
        fs::write(
            cache.join("Server/My Coop World.ini"),
            "DefaultPort=16261\nMods=ModA;\\ModB;\n",
        )
        .unwrap();
        fs::write(
            cache.join("Server/My Coop World_SandboxVars.lua"),
            "SandboxVars = {}",
        )
        .unwrap();

        // Remote server cache (no matching Server/*.ini)
        fs::create_dir_all(cache.join("Saves/Multiplayer/10.122.108.89_16261_deadbeef")).unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/10.122.108.89_16261_deadbeef/serverid.dat"),
            b"1234",
        )
        .unwrap();

        let found = saves(&cache, Place::Game);
        let keys: Vec<String> = found.iter().map(Save::key).collect();
        assert!(keys.contains(&"juego/Apocalypse/SoloRun".to_string()));
        assert!(keys.contains(&"juego/Multiplayer/My_Coop_World".to_string()));
        assert_eq!(found.len(), 2);

        let host = found
            .iter()
            .find(|s| s.name == "My_Coop_World")
            .expect("host world found");
        assert_eq!(host.server_name.as_deref(), Some("My Coop World"));
        assert_eq!(
            host_mods(&cache, "My Coop World"),
            Some(vec!["ModA".to_string(), "ModB".to_string()])
        );
        assert_eq!(
            thumb_path(host),
            Some(cache.join("Saves/Multiplayer/My_Coop_World_player/thumb.png"))
        );

        let _ = fs::remove_dir_all(&cache);
    }

    #[test]
    fn host_world_backup_and_restore_creates_new_world_db_and_server_files() {
        let base = temp_dir("host_roundtrip");
        let cache = base.join("Zomboid");
        let backups = base.join("copias");
        fs::create_dir_all(cache.join("Saves/Multiplayer/My_Coop_World/map")).unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/My_Coop_World/players.db"),
            b"hero-characters",
        )
        .unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/My_Coop_World/map/chunk.bin"),
            b"world-data",
        )
        .unwrap();
        fs::create_dir_all(cache.join("Saves/Multiplayer/My_Coop_World_player")).unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/My_Coop_World_player/map_symbols.bin"),
            b"symbols",
        )
        .unwrap();
        fs::write(
            cache.join("Saves/Multiplayer/My_Coop_World_player/thumb.png"),
            b"thumb-bytes",
        )
        .unwrap();
        fs::create_dir_all(cache.join("db")).unwrap();
        fs::write(cache.join("db/My Coop World.db"), b"server-sqlite").unwrap();
        fs::create_dir_all(cache.join("Server")).unwrap();
        fs::write(
            cache.join("Server/My Coop World.ini"),
            "PublicName=Coop\nMods=Viewpoint;\n",
        )
        .unwrap();
        fs::write(
            cache.join("Server/My Coop World_SandboxVars.lua"),
            "SandboxVars = { Zombies = 2 }",
        )
        .unwrap();

        let save = save_at(&cache, Place::Game, MULTIPLAYER, "My_Coop_World")
            .expect("host save located");
        let copy = create(&backups, &save, Some("42.23.0".into()), None, &mut |_| true)
            .unwrap()
            .expect("copy created");
        assert!(copy.host_bundle);
        assert_eq!(copy.server_name.as_deref(), Some("My Coop World"));
        assert_eq!(thumb(&backups, &copy.id).as_deref(), Some(&b"thumb-bytes"[..]));

        // First restore under a new name
        let restored = restore(&backups, &copy.id, &cache, "2026-10-02", &mut |_| true)
            .unwrap()
            .expect("restored path");
        assert_eq!(
            restored,
            cache.join("Saves/Multiplayer/My_Coop_World_copia_2026-10-02")
        );
        assert_eq!(
            fs::read(restored.join("players.db")).unwrap(),
            b"hero-characters"
        );
        assert_eq!(
            fs::read(
                cache.join("Saves/Multiplayer/My_Coop_World_copia_2026-10-02_player/map_symbols.bin")
            )
            .unwrap(),
            b"symbols"
        );
        assert_eq!(
            fs::read(cache.join("db/My Coop World_copia_2026-10-02.db")).unwrap(),
            b"server-sqlite"
        );
        assert_eq!(
            fs::read_to_string(cache.join("Server/My Coop World_copia_2026-10-02.ini")).unwrap(),
            "PublicName=Coop\nMods=Viewpoint;\n"
        );
        assert_eq!(
            fs::read_to_string(
                cache.join("Server/My Coop World_copia_2026-10-02_SandboxVars.lua")
            )
            .unwrap(),
            "SandboxVars = { Zombies = 2 }"
        );
        // Originals remain intact
        assert!(cache.join("Saves/Multiplayer/My_Coop_World/players.db").is_file());
        assert!(cache.join("db/My Coop World.db").is_file());
        assert!(cache.join("Server/My Coop World.ini").is_file());

        // Second restore with same label uses _2 and never overwrites first restore
        let second = restore(&backups, &copy.id, &cache, "2026-10-02", &mut |_| true)
            .unwrap()
            .expect("second restored path");
        assert_eq!(
            second,
            cache.join("Saves/Multiplayer/My_Coop_World_copia_2026-10-02_2")
        );
        assert!(cache.join("db/My Coop World_copia_2026-10-02_2.db").is_file());
        assert!(cache.join("Server/My Coop World_copia_2026-10-02_2.ini").is_file());

        let _ = fs::remove_dir_all(&base);
    }
}
