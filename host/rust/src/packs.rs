// THE PACKS (K2, D899; D885, D896; pkg1 section 3): the model files an adapter reads with, found, verified, fetched and handed over.
//
// WHAT IS KIN'S. Which packs exist, what each is for, their SHA-256 and sizes (`emon.packdata`, generated from release/packs/packs.edn), which packs a conversion needs and which
// are missing (`emon.engines`' `pk-resolve`), and what to do about one that is missing (`emon.adapters`' `ad-pack-action`: never and offline win over every hook; a turnkey with no
// hook requests a fetch; a hook requests a fetch, provides, declines or substitutes). This file handles directories, files, hashes and the app's callbacks.
//
// EVERY PACK IS VERIFIED against the catalogue's SHA-256 (and size) before it is used, wherever it came from: the store, a directory the app named, bytes or a path the app
// provided, a download. A file that does not match is never used. One in the store (the cache) is deleted and the pack is missing again (`pack-hash-mismatch:<id>`); one in a
// directory that is the app's is left alone and not used. A hook cannot make an unverified byte an adapter's input.
//
// LAYOUT. The STORE is a directory the library owns: `<store>/<id>/<file>` (a pack is a directory of its files, named as the catalogue names them) and, for each adapter,
// `<store>/.views/<engine>/<file>`: a flat directory of links to the verified files of the packs that engine reads, which is what the adapter is given (`packs_dir`,
// emon_adapter.h). Other directories (the archive's `share/emon/packs`, `EMON_MODELS`, the app's own) are searched read-only, as `<dir>/<id>/<file>` or `<dir>/<file>`.
//
// OFFLINE. `EMON_OFFLINE=1` wins over a mode and a hook alike. A fetch decision delegates to the host's fetcher, if configured. Without one it returns `pack-fetch-unavailable`.
use crate::emon::{adapters as ka, engines as ke, packdata as kp};
use crate::port::{cells_at, cells_len, cells_push, Cells, Sha256};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

// ------------------------------------------------------------------------------------------------ the catalogue, as kin holds it

pub fn pack_count() -> i32 {
    ke::pk_pack_count()
}

pub fn pack_id(p: i32) -> String {
    let mut s = String::new();
    kp::pkid_emit_name(&mut s, p);
    s
}

pub fn pack_find(name: &str) -> Option<i32> {
    let c = kp::pkid_find(name.as_bytes(), 0, name.len() as i32);
    if c > 0 && ke::pk_pack_known(c) == 1 {
        Some(c)
    } else {
        None
    }
}

#[derive(Debug, Clone)]
pub struct PackFile {
    pub name: String,
    pub bytes: u64,
    pub sha: [u8; 32],
}

impl PackFile {
    pub fn matches(&self, bytes: &[u8]) -> bool {
        if bytes.len() as u64 != self.bytes {
            return false;
        }
        let mut hash = Sha256::new();
        hash.update(bytes);
        hash.finish() == self.sha
    }
}

#[derive(Debug, Clone)]
pub struct PackInfo {
    pub code: i32,
    pub id: String,
    pub rev: i32,
    // kin's `eng` of the engine the pack is for; 0 for a pack every engine may read
    pub engine: i32,
    pub engine_name: String,
    pub kind: i32,
    pub kind_name: String,
    pub licence: String,
    pub bytes: u64,
    pub files: Vec<PackFile>,
}

pub fn pack_info(p: i32) -> PackInfo {
    let mut files = Vec::new();
    for i in 0..ke::pk_pack_file_count(p) {
        let mut name = String::new();
        ke::pk_pack_file_name(p, i, &mut name);
        let mut sha = [0u8; 32];
        for w in 0..8 {
            sha[4 * w as usize..4 * w as usize + 4].copy_from_slice(&(ke::pk_pack_file_sha(p, i, w) as u32).to_be_bytes());
        }
        files.push(PackFile { name, bytes: ke::pk_pack_file_bytes(p, i) as u64, sha });
    }
    let engine = ke::pk_pack_engine(p);
    let mut engine_name = String::new();
    if engine != 0 {
        ke::eng_emit_name(&mut engine_name, engine);
    } else {
        engine_name.push_str("any");
    }
    let kind = ke::pk_pack_kind(p);
    let mut kind_name = String::new();
    ke::pkind_emit_name(&mut kind_name, kind);
    let mut licence = String::new();
    kp::plic_emit_name(&mut licence, ke::pk_pack_licence(p));
    PackInfo { code: p, id: pack_id(p), rev: ke::pk_pack_rev(p), engine, engine_name, kind, kind_name, licence, bytes: ke::pk_pack_bytes(p) as u64, files }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

// ------------------------------------------------------------------------------------------------ where a pack file can be downloaded (D933)
//
// ONE DEFINITION for every host (release/packs/hosting.edn names it; `bb packs-hosting` fails if a host's constants differ). A pack file lives in the content-addressed mirror at
// `<base>/sha256/<hex>` and, as the fallback and the place to download by hand, in the append-only `packs` GitHub release as the asset `<id>@<rev>-<file>`. The app's mirrors come
// after those (or replace them): each is a base URL (the file is `<base>/sha256/<hex>`) or a template with `{sha}`, `{id}`, `{rev}`, `{file}`.
pub const MIRROR_R2: &str = "https://emon-packs.3sln.com";
pub const MIRROR_GITHUB: &str = "https://github.com/3sln/emon/releases/download/packs/{id}@{rev}-{file}";

// A mirror list as text: separated by commas or line breaks, empty items dropped.
pub fn parse_mirrors(text: &str) -> Vec<String> {
    text.split(|c| c == ',' || c == '\n' || c == '\r').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

// The URL of a file under one mirror.
pub fn mirror_url(mirror: &str, id: &str, rev: i32, file: &str, sha_hex: &str) -> String {
    if mirror.contains('{') {
        mirror.replace("{sha}", sha_hex).replace("{id}", id).replace("{rev}", &rev.to_string()).replace("{file}", file)
    } else {
        format!("{}/sha256/{}", mirror.trim_end_matches('/'), sha_hex)
    }
}

// The known URLs of a file in priority order: the default mirrors (R2, then the GitHub asset) then the app's, or only the app's when `replace` and it has any.
pub fn file_urls(id: &str, rev: i32, file: &str, sha_hex: &str, app: &[String], replace: bool) -> Vec<String> {
    let mut list: Vec<&str> = Vec::new();
    if !(replace && !app.is_empty()) {
        list.push(MIRROR_R2);
        list.push(MIRROR_GITHUB);
    }
    list.extend(app.iter().map(String::as_str));
    let mut urls: Vec<String> = Vec::new();
    for m in list {
        let u = mirror_url(m, id, rev, file, sha_hex);
        if !urls.contains(&u) {
            urls.push(u);
        }
    }
    urls
}

// The store's directory for one revision of a pack: `<id>@<rev>`. A newer revision is written beside an older one, never over it (D933).
pub fn store_dir(id: &str, rev: i32) -> String {
    format!("{}@{}", id, rev)
}

// Delete the store's directories of revisions of `id` older than `rev`. Called only after `rev` is whole and verified. A revision the catalogue still references stays (the catalogue
// holds one revision per pack, so that is `rev` itself), and so does a newer one (another version of the library shares the store).
pub fn prune_older_revs(store: &Path, id: &str, rev: i32) {
    let Ok(rd) = std::fs::read_dir(store) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(r) = name.strip_prefix(id).and_then(|t| t.strip_prefix('@')).and_then(|t| t.parse::<i32>().ok()) else { continue };
        if r < rev {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

// ------------------------------------------------------------------------------------------------ the app's callbacks (emon.h declares them)

pub const PACK_FETCH: i32 = 1;
pub const PACK_PROVIDE: i32 = 2;
pub const PACK_DECLINE: i32 = 3;
pub const PACK_SUBSTITUTE: i32 = 4;

pub const PACK_EVENT_START: i32 = 1;
pub const PACK_EVENT_PROGRESS: i32 = 2;
pub const PACK_EVENT_DONE: i32 = 3;
pub const PACK_EVENT_FAILED: i32 = 4;
pub const PACK_EVENT_CANCELLED: i32 = 5;

pub const PACK_BY_LIBRARY: i32 = 1;
pub const PACK_BY_APP: i32 = 2;

// One file of the pack: its plain name, SHA-256 (lower-case hex), size and the known URLs in priority order (D933).
#[repr(C)]
pub struct PackFileRequest {
    pub name: *const c_char,
    pub sha256: *const c_char,
    pub bytes: u64,
    pub urls: *const *const c_char,
    pub url_count: usize,
}

// What the library tells the hook about the pack it needs.
#[repr(C)]
pub struct PackRequest {
    pub pack: *const c_char,
    pub rev: i32,
    pub engine: *const c_char,
    pub kind: *const c_char,
    pub licence: *const c_char,
    pub bytes: u64,
    pub reason: *const c_char,
    pub request_engine: *const c_char,
    pub files: *const PackFileRequest,
    pub file_count: usize,
}

// What the hook answers. Its pointers are the app's and need only be valid until the hook returns: the library copies what it keeps.
#[repr(C)]
pub struct PackDecision {
    pub action: i32,
    pub data: *const u8,
    pub len: usize,
    pub path: *const c_char,
    pub engine: *const c_char,
}

#[repr(C)]
pub struct PackEvent {
    pub kind: i32,
    pub pack: *const c_char,
    pub engine: *const c_char,
    pub done: u64,
    pub total: u64,
    pub initiator: i32,
    pub message: *const c_char,
}

// ------------------------------------------------------------------------------------------------ the status of each pack (D933)
//
// What an app's UI shows. Every pack is in one state: missing, queued (waiting for a download), downloading (bytes done of total, from which mirror), verifying, ready (at its revision)
// or failed (why, and whether the next request will try again). It is built on the same places the pack events come from, so a download the library starts, one the app starts with
// `ensure`, and bytes or a path the app provides all pass through verifying to ready or failed.
pub const PS_MISSING: i32 = 0;
pub const PS_QUEUED: i32 = 1;
pub const PS_DOWNLOADING: i32 = 2;
pub const PS_VERIFYING: i32 = 3;
pub const PS_READY: i32 = 4;
pub const PS_FAILED: i32 = 5;

pub fn status_state_name(s: i32) -> &'static str {
    ["missing", "queued", "downloading", "verifying", "ready", "failed"].get(s as usize).copied().unwrap_or("missing")
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackStatus {
    pub id: String,
    pub rev: i32,
    pub engine: String,
    pub state: i32,
    pub done: u64,
    pub total: u64,
    // the URL being downloaded from, while downloading
    pub mirror: String,
    // why, when failed
    pub reason: String,
    // failed, and the next request that needs the pack will try it again (a download that failed on the network; not a hash mismatch, a cancel or a refused provide)
    pub will_retry: bool,
    pub by_app: bool,
}

// What the app's status callback is given. The pointers live until it returns.
#[repr(C)]
pub struct PackStatusC {
    pub pack: *const c_char,
    pub rev: i32,
    pub engine: *const c_char,
    pub state: i32,
    pub done: u64,
    pub total: u64,
    pub mirror: *const c_char,
    pub reason: *const c_char,
    pub will_retry: i32,
    pub initiator: i32,
}

pub type PackStatusFn = unsafe extern "C" fn(ctx: *mut c_void, st: *const PackStatusC) -> c_int;

// What an app's simple UI reads: is anything loading, how many downloads, how far along (bytes of the packs in flight).
#[derive(Debug, Clone, PartialEq)]
pub struct PackSummary {
    pub busy: bool,
    pub active_downloads: i32,
    pub queued: i32,
    pub done: u64,
    pub total: u64,
}

impl PackSummary {
    // 0.0 to 1.0 (1.0 when nothing is in flight)
    pub fn progress(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.done as f64 / self.total as f64
        }
    }
}

pub fn status_json(list: &[PackStatus], sum: &PackSummary) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let items: Vec<String> = list
        .iter()
        .map(|p| {
            format!(
                "{{\"id\":{},\"rev\":{},\"engine\":{},\"state\":{},\"done\":{},\"total\":{},\"mirror\":{},\"reason\":{},\"will_retry\":{}}}",
                q(&p.id), p.rev, q(&p.engine), q(status_state_name(p.state)), p.done, p.total, q(&p.mirror), q(&p.reason), p.will_retry
            )
        })
        .collect();
    format!(
        "{{\"busy\":{},\"active_downloads\":{},\"queued\":{},\"done\":{},\"total\":{},\"packs\":[{}]}}",
        sum.busy, sum.active_downloads, sum.queued, sum.done, sum.total, items.join(",")
    )
}

pub type PackNeededFn = unsafe extern "C" fn(ctx: *mut c_void, req: *const PackRequest, out: *mut PackDecision) -> c_int;
pub type PackEventFn = unsafe extern "C" fn(ctx: *mut c_void, ev: *const PackEvent) -> c_int;
// A turnkey host supplies the transport. Report bytes received and stop if the progress callback returns true.
// The third argument is told each URL as it is tried (the status names the mirror a pack is downloading from).
pub type PackFetcher = dyn Fn(&PackInfo, &PackFile, &mut dyn FnMut(u64) -> bool, &mut dyn FnMut(&str)) -> Result<Vec<u8>, String> + Send + Sync;

#[derive(Clone, Copy)]
struct Hook {
    f: PackNeededFn,
    ctx: usize,
}

#[derive(Clone, Copy)]
struct StatusHook {
    f: PackStatusFn,
    ctx: usize,
}

#[derive(Clone, Copy)]
struct Events {
    f: PackEventFn,
    ctx: usize,
}

// What a hook decided, owned.
#[derive(Debug, Default)]
struct Decision {
    action: i32,
    data: Option<Vec<u8>>,
    path: Option<PathBuf>,
    engine: Option<String>,
}

// What becomes of a pack a request needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    // verified and here
    Ready,
    // not here and not coming: the page is unread, `pack-missing:<id>` or the like
    Unread(String),
    // the hook named another engine to answer instead
    Substitute(String),
}

// One row of `pk-resolve`'s answer (kin's `pstate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub state: i32,
    pub engine: i32,
    pub pack: i32,
    pub lang: i32,
}

struct Inner {
    store: Mutex<PathBuf>,
    extra: Mutex<Vec<PathBuf>>,
    mode: AtomicI32,
    hook: Mutex<Option<Hook>>,
    events: Mutex<Option<Events>>,
    // the status of the packs in flight or failed (by catalogue code), and the app's callback for changes
    status: Mutex<HashMap<i32, PackStatus>>,
    status_hook: Mutex<Option<StatusHook>>,
    cancel: AtomicBool,
    // files that were hashed and matched: (length, modified time) at that moment
    good: Mutex<HashMap<PathBuf, (u64, u128)>>,
    notes: Mutex<Vec<String>>,
    fetcher: Mutex<Option<Arc<PackFetcher>>>,
    // the app's mirrors, and whether they replace the default ones
    mirrors: Mutex<(Vec<String>, bool)>,
    // one fetch at a time: a second conversion needing the same pack waits for the first and finds it
    fetch: Mutex<()>,
    class: i32,
}

#[derive(Clone)]
pub struct Packs(Arc<Inner>);

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|s| !s.is_empty())
}

// The store when nobody names one: `$EMON_PACK_CACHE`, else the user's cache directory (pkg1 3.4).
pub fn default_store() -> PathBuf {
    if let Some(d) = env("EMON_PACK_CACHE") {
        return PathBuf::from(d);
    }
    let home = env("HOME");
    let p = if cfg!(any(target_os = "macos", target_os = "ios")) {
        home.map(|h| PathBuf::from(h).join("Library/Caches/emon/packs"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| PathBuf::from(d).join("emon").join("packs"))
    } else {
        env("XDG_CACHE_HOME").map(|d| PathBuf::from(d).join("emon/packs")).or_else(|| home.map(|h| PathBuf::from(h).join(".cache/emon/packs")))
    };
    // a cache directory this process cannot make (an Android shell's HOME is `/`, a sandbox has none) is not a store: the temporary directory is
    p.filter(|d| std::fs::create_dir_all(d).is_ok()).unwrap_or_else(|| std::env::temp_dir().join("emon-packs"))
}

// `EMON_OFFLINE=1` (pkg1 3.4, D896): nothing is fetched and no hook is asked, whatever the mode says.
pub fn offline() -> bool {
    env("EMON_OFFLINE").map(|v| v == "1").unwrap_or(false)
}

fn mtime_ns(m: &std::fs::Metadata) -> u128 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)
}

fn hash_file(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finish())
}

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

unsafe fn text_of(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(CStr::from_ptr(p).to_string_lossy().to_string())
    }
}

// Write `bytes` to `dst` atomically: a file of its own beside it, renamed.
fn write_atomic(dst: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = dst.with_extension(format!("part{}", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
    }
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    std::fs::rename(&tmp, dst).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e
    })
}

fn link_or_copy(src: &Path, dst: &Path, staging: &Path) -> std::io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // Another process can install a hard link at `dst` at any time. Copying
    // directly there could follow that link and truncate the verified model.
    let work = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let work = staging.join(format!(".pack-view-{}-{id}", std::process::id()));
        match std::fs::create_dir(&work) {
            Ok(()) => break work,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let tmp = work.join("model");
    let result = std::fs::hard_link(src, &tmp)
        .or_else(|_| std::fs::copy(src, &tmp).map(|_| ()))
        .and_then(|_| std::fs::rename(&tmp, dst));
    let _ = std::fs::remove_file(tmp);
    let _ = std::fs::remove_dir(work);
    result
}

impl Packs {
    pub fn new() -> Packs {
        Packs(Arc::new(Inner {
            store: Mutex::new(default_store()),
            extra: Mutex::new(Vec::new()),
            mode: AtomicI32::new(ke::pfetch_never()),
            hook: Mutex::new(None),
            events: Mutex::new(None),
            status: Mutex::new(HashMap::new()),
            status_hook: Mutex::new(None),
            cancel: AtomicBool::new(false),
            good: Mutex::new(HashMap::new()),
            notes: Mutex::new(Vec::new()),
            fetcher: Mutex::new(None),
            mirrors: Mutex::new((env("EMON_PACKS_URL").map(|v| parse_mirrors(&v)).unwrap_or_default(), true)),
            fetch: Mutex::new(()),
            class: crate::plan::platform_class(),
        }))
    }

    pub fn class(&self) -> i32 {
        self.0.class
    }

    pub fn store(&self) -> PathBuf {
        self.0.store.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_store(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("the pack directory {} cannot be made: {}", dir.display(), e))?;
        *self.0.store.lock().unwrap_or_else(|e| e.into_inner()) = dir.to_path_buf();
        Ok(())
    }

    // A directory that is searched, read-only, for packs.
    pub fn add_dir(&self, dir: &Path) {
        let mut v = self.0.extra.lock().unwrap_or_else(|e| e.into_inner());
        if !v.iter().any(|d| d == dir) {
            v.push(dir.to_path_buf());
        }
    }

    pub fn mode(&self) -> i32 {
        self.0.mode.load(Ordering::SeqCst)
    }

    pub fn set_mode(&self, mode: i32) {
        self.0.mode.store(mode, Ordering::SeqCst);
    }

    pub fn set_hook(&self, f: Option<PackNeededFn>, ctx: *mut c_void) {
        *self.0.hook.lock().unwrap_or_else(|e| e.into_inner()) = f.map(|f| Hook { f, ctx: ctx as usize });
    }

    pub fn set_fetcher(&self, fetcher: Arc<PackFetcher>) {
        *self.0.fetcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(fetcher);
    }

    // The app's mirrors (base URLs or templates), after the default ones or, with `replace`, instead of them. `$EMON_PACKS_URL` (a comma list) is the app's list until this is called.
    pub fn set_mirrors(&self, mirrors: Vec<String>, replace: bool) {
        *self.0.mirrors.lock().unwrap_or_else(|e| e.into_inner()) = (mirrors, replace);
    }

    // The known URLs of one file of a pack, in priority order.
    pub fn urls(&self, info: &PackInfo, f: &PackFile) -> Vec<String> {
        let (app, replace) = self.0.mirrors.lock().unwrap_or_else(|e| e.into_inner()).clone();
        file_urls(&info.id, info.rev, &f.name, &hex(&f.sha), &app, replace)
    }

    pub fn has_fetcher(&self) -> bool {
        self.0.fetcher.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn set_events(&self, f: Option<PackEventFn>, ctx: *mut c_void) {
        *self.0.events.lock().unwrap_or_else(|e| e.into_inner()) = f.map(|f| Events { f, ctx: ctx as usize });
    }

    // The app's status callback (a state change of any pack); `None` removes it.
    pub fn set_status_hook(&self, f: Option<PackStatusFn>, ctx: *mut c_void) {
        *self.0.status_hook.lock().unwrap_or_else(|e| e.into_inner()) = f.map(|f| StatusHook { f, ctx: ctx as usize });
    }

    // Record a state of pack `info` and tell the app.
    fn set_status(&self, info: &PackInfo, state: i32, done: u64, total: u64, app: bool, mirror: &str, reason: &str, will_retry: bool) {
        let st = PackStatus { id: info.id.clone(), rev: info.rev, engine: info.engine_name.clone(), state, done, total, mirror: mirror.to_string(), reason: reason.to_string(), will_retry, by_app: app };
        {
            let mut m = self.0.status.lock().unwrap_or_else(|e| e.into_inner());
            if state == PS_READY {
                m.remove(&info.code);
            } else {
                m.insert(info.code, st.clone());
            }
        }
        let hook = *self.0.status_hook.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(StatusHook { f, ctx }) = hook {
            let (pack, engine, mirror, reason) = (cstr(&st.id), cstr(&st.engine), cstr(&st.mirror), cstr(&st.reason));
            let c = PackStatusC { pack: pack.as_ptr(), rev: st.rev, engine: engine.as_ptr(), state, done, total, mirror: mirror.as_ptr(), reason: reason.as_ptr(), will_retry: will_retry as i32, initiator: if app { PACK_BY_APP } else { PACK_BY_LIBRARY } };
            unsafe { f(ctx as *mut c_void, &c) };
        }
    }

    // The status of every pack (`id` None) or of one: what is in flight or failed as recorded, else ready (here and verified) or missing.
    pub fn status(&self, id: Option<&str>) -> Vec<PackStatus> {
        let mut out = Vec::new();
        for p in 1..=pack_count() {
            let info = pack_info(p);
            if !id.map(|i| i == info.id).unwrap_or(true) {
                continue;
            }
            let held = self.0.status.lock().unwrap_or_else(|e| e.into_inner()).get(&p).cloned();
            out.push(match held {
                Some(s) => s,
                None => {
                    let ready = self.locate(p).is_some();
                    PackStatus { id: info.id, rev: info.rev, engine: info.engine_name, state: if ready { PS_READY } else { PS_MISSING }, done: if ready { info.bytes } else { 0 }, total: info.bytes, mirror: String::new(), reason: String::new(), will_retry: false, by_app: false }
                }
            });
        }
        out
    }

    // The aggregate over the packs in flight.
    pub fn summary(&self) -> PackSummary {
        let m = self.0.status.lock().unwrap_or_else(|e| e.into_inner());
        let live = |s: &&PackStatus| matches!(s.state, PS_QUEUED | PS_DOWNLOADING | PS_VERIFYING);
        PackSummary {
            busy: m.values().any(|s| live(&s)),
            active_downloads: m.values().filter(|s| s.state == PS_DOWNLOADING).count() as i32,
            queued: m.values().filter(|s| s.state == PS_QUEUED).count() as i32,
            done: m.values().filter(live).map(|s| s.done).sum(),
            total: m.values().filter(live).map(|s| s.total).sum(),
        }
    }

    pub fn has_hook(&self) -> bool {
        self.0.hook.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    // Ask the running fetch to stop (any thread): the pack is then missing, `pack-fetch-cancelled:<id>`.
    pub fn cancel(&self) {
        self.0.cancel.store(true, Ordering::SeqCst);
    }

    fn note(&self, s: String) {
        self.0.notes.lock().unwrap_or_else(|e| e.into_inner()).push(s);
    }

    fn fetch_unavailable(&self, info: &PackInfo) -> String {
        let error = format!("pack-fetch-unavailable:{}", info.id);
        self.note(error.clone());
        error
    }

    // What happened to packs since the last call: mismatches, failed fetches (for the app's log and for the tests).
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.notes.lock().unwrap_or_else(|e| e.into_inner()))
    }

    // ---------------------------------------------------------------------------------------- finding and verifying

    fn candidates(&self, info: &PackInfo, f: &PackFile) -> Vec<(PathBuf, bool)> {
        // the store keeps each revision in a directory of its own (`<id>@<rev>`: what the library wrote), and still reads `<id>` (what an app placed by hand)
        let mut v = vec![(self.store().join(store_dir(&info.id, info.rev)).join(&f.name), true), (self.store().join(&info.id).join(&f.name), false)];
        for d in self.0.extra.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            v.push((d.join(&info.id).join(&f.name), false));
            v.push((d.join(&f.name), false));
        }
        if let Some(m) = env("EMON_MODELS") {
            for d in std::env::split_paths(&m) {
                v.push((d.join(&info.id).join(&f.name), false));
                v.push((d.join(&f.name), false));
            }
        }
        v
    }

    // Is this file the catalogue's: its size and its SHA-256? A file that was hashed and has not changed since is not hashed again.
    fn verify(&self, path: &Path, f: &PackFile) -> bool {
        let m = match std::fs::metadata(path) {
            Ok(m) if m.is_file() => m,
            _ => return false,
        };
        if m.len() != f.bytes {
            return false;
        }
        let stamp = (m.len(), mtime_ns(&m));
        if self.0.good.lock().unwrap_or_else(|e| e.into_inner()).get(path) == Some(&stamp) {
            return true;
        }
        match hash_file(path) {
            Ok(h) if h == f.sha => {
                self.0.good.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), stamp);
                true
            }
            _ => false,
        }
    }

    // The verified files of pack `p` (one per file of the pack, in the catalogue's order), or None when any is absent or does not match.
    pub fn locate(&self, p: i32) -> Option<Vec<PathBuf>> {
        let info = pack_info(p);
        let mut out = Vec::new();
        for f in &info.files {
            let mut found = None;
            for (path, ours) in self.candidates(&info, f) {
                if !path.exists() {
                    continue;
                }
                if self.verify(&path, f) {
                    found = Some(path);
                    break;
                }
                // a file that is there and is not the catalogue's: never used. In the store it is deleted and the pack is missing again; a directory that is the app's is left alone
                self.note(format!("pack-hash-mismatch:{}", info.id));
                if ours {
                    let _ = std::fs::remove_file(&path);
                }
            }
            out.push(found?);
        }
        Some(out)
    }

    pub fn installed(&self) -> Vec<i32> {
        (1..=pack_count()).filter(|p| self.locate(*p).is_some()).collect()
    }

    // The flat directory an adapter of `engine` (kin's engine name) reads: links to the verified files of the packs it reads. Rebuilt each time it is asked for, so a pack that
    // arrived since is in it and one that no longer verifies is not.
    pub fn view(&self, engine: &str) -> Result<PathBuf, String> {
        let staging = self.store().join(".views");
        let dir = staging.join(engine);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        let eng = {
            let c = ke::eng_find(engine.as_bytes(), 0, engine.len() as i32);
            if c < 0 { 0 } else { c }
        };
        // The bundled PP adapter uses the English Tesseract pack as its lexicon.
        let lexicon = if engine == "ppocr" { pack_find("tess-fast-eng") } else { None };
        let mut want: HashMap<String, PathBuf> = HashMap::new();
        for p in 1..=pack_count() {
            let pe = ke::pk_pack_engine(p);
            if pe != 0 && pe != eng && lexicon != Some(p) {
                continue;
            }
            if let Some(paths) = self.locate(p) {
                let info = pack_info(p);
                for (f, path) in info.files.iter().zip(paths) {
                    want.insert(f.name.clone(), path);
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.filter_map(|e| e.ok()) {
                let n = e.file_name().to_string_lossy().to_string();
                if !want.contains_key(&n) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        for (name, src) in want {
            let dst = dir.join(&name);
            let same = match (std::fs::metadata(&dst), std::fs::metadata(&src)) {
                (Ok(a), Ok(b)) => a.len() == b.len() && mtime_ns(&a) == mtime_ns(&b),
                _ => false,
            };
            if !same {
                link_or_copy(&src, &dst, &staging).map_err(|e| format!("{}: {}", dst.display(), e))?;
            }
        }
        Ok(dir)
    }

    // ---------------------------------------------------------------------------------------- what a conversion needs

    // D896's `prepare()`, as kin resolves it: the rows (state, engine, pack, language) for the engines (kin's `eng`), the languages (packed cells), and whether orientation
    // detection is wanted, given the packs that are installed.
    pub fn resolve(&self, engines: &[i32], langs: &[i32], osd: bool) -> Result<Vec<Row>, String> {
        let installed = self.installed();
        self.resolve_with(engines, langs, osd, &installed)
    }

    pub fn resolve_with(&self, engines: &[i32], langs: &[i32], osd: bool, installed: &[i32]) -> Result<Vec<Row>, String> {
        let (mut l, mut e, mut i) = (Cells::new(), Cells::new(), Cells::new());
        for v in langs {
            cells_push(&mut l, *v);
        }
        for v in engines {
            cells_push(&mut e, *v);
        }
        for v in installed {
            cells_push(&mut i, *v);
        }
        let (mut out, mut scratch) = (Cells::new(), Cells::new());
        let r = ke::pk_resolve(self.0.class, if osd { ke::pkf_osd() } else { 0 }, &mut l, &mut e, &mut i, &mut out, &mut scratch);
        if r != 0 {
            let mut msg = String::new();
            ke::pk_explain(r, &mut out, &mut msg);
            return Err(msg);
        }
        Ok((0..cells_len(&out) / 4).map(|k| Row { state: cells_at(&out, 4 * k), engine: cells_at(&out, 4 * k + 1), pack: cells_at(&out, 4 * k + 2), lang: cells_at(&out, 4 * k + 3) }).collect())
    }

    // ---------------------------------------------------------------------------------------- the hook, events

    // Tell the app (a pack event); true when the app, or `cancel`, asks to stop.
    fn emit(&self, kind: i32, info: &PackInfo, done: u64, total: u64, app: bool, message: &str) -> bool {
        let mirror = self.0.status.lock().unwrap_or_else(|e| e.into_inner()).get(&info.code).map(|s| s.mirror.clone()).unwrap_or_default();
        match kind {
            PACK_EVENT_START | PACK_EVENT_PROGRESS => self.set_status(info, PS_DOWNLOADING, done, total, app, &mirror, "", false),
            PACK_EVENT_DONE => self.set_status(info, PS_READY, total, total, app, "", "", false),
            PACK_EVENT_FAILED => self.set_status(info, PS_FAILED, done, total, app, "", message, !message.contains("pack-hash-mismatch") && !message.contains("pack-provide-failed")),
            PACK_EVENT_CANCELLED => self.set_status(info, PS_FAILED, done, total, app, "", &format!("pack-fetch-cancelled:{}", info.id), false),
            _ => {}
        }
        let ev = *self.0.events.lock().unwrap_or_else(|e| e.into_inner());
        let mut stop = false;
        if let Some(Events { f, ctx }) = ev {
            let (pack, engine, msg) = (cstr(&info.id), cstr(&info.engine_name), cstr(message));
            let e = PackEvent { kind, pack: pack.as_ptr(), engine: engine.as_ptr(), done, total, initiator: if app { PACK_BY_APP } else { PACK_BY_LIBRARY }, message: msg.as_ptr() };
            stop = unsafe { f(ctx as *mut c_void, &e) } != 0;
        }
        stop || self.0.cancel.load(Ordering::SeqCst)
    }

    fn ask(&self, info: &PackInfo, reason: &str, request_engine: &str) -> Decision {
        let hook = *self.0.hook.lock().unwrap_or_else(|e| e.into_inner());
        let Some(Hook { f, ctx }) = hook else { return Decision::default() };
        let (pack, engine, kind, licence, why, req_engine) = (cstr(&info.id), cstr(&info.engine_name), cstr(&info.kind_name), cstr(&info.licence), cstr(reason), cstr(request_engine));
        // the files, with what an app needs to host and route them (D933); the C strings live until the hook returns
        let owned: Vec<(CString, CString, Vec<CString>)> = info.files.iter().map(|f| (cstr(&f.name), cstr(&hex(&f.sha)), self.urls(info, f).iter().map(|u| cstr(u)).collect())).collect();
        let ptrs: Vec<Vec<*const c_char>> = owned.iter().map(|(_, _, u)| u.iter().map(|c| c.as_ptr()).collect()).collect();
        let files: Vec<PackFileRequest> = info
            .files
            .iter()
            .zip(owned.iter().zip(ptrs.iter()))
            .map(|(f, ((n, h, _), u))| PackFileRequest { name: n.as_ptr(), sha256: h.as_ptr(), bytes: f.bytes, urls: u.as_ptr(), url_count: u.len() })
            .collect();
        let req = PackRequest {
            pack: pack.as_ptr(),
            rev: info.rev,
            engine: engine.as_ptr(),
            kind: kind.as_ptr(),
            licence: licence.as_ptr(),
            bytes: info.bytes,
            reason: why.as_ptr(),
            request_engine: req_engine.as_ptr(),
            files: files.as_ptr(),
            file_count: files.len(),
        };
        let mut out = PackDecision { action: 0, data: std::ptr::null(), len: 0, path: std::ptr::null(), engine: std::ptr::null() };
        let r = unsafe { f(ctx as *mut c_void, &req, &mut out) };
        if r != 0 {
            return Decision::default();
        }
        unsafe {
            Decision {
                action: out.action,
                data: if !out.data.is_null() && out.len > 0 { Some(std::slice::from_raw_parts(out.data, out.len).to_vec()) } else { None },
                path: text_of(out.path).filter(|s| !s.is_empty()).map(PathBuf::from),
                engine: text_of(out.engine).filter(|s| !s.is_empty()),
            }
        }
    }

    // ---------------------------------------------------------------------------------------- a pack a request needs

    // D896: what becomes of pack `p`, which a conversion (or the app: `app`) needs. Kin decides what to do (`ad-pack-action`); this does it.
    pub fn need(&self, p: i32, reason: &str, request_engine: &str) -> Need {
        let info = pack_info(p);
        let present = self.locate(p).is_some();
        let (mode, off, hook) = (self.mode(), offline(), self.has_hook());
        let asks = ka::ad_asks_hook(present as i32, mode, off as i32, hook as i32) == 1;
        let decision = if asks { self.ask(&info, reason, request_engine) } else { Decision::default() };
        let action = ka::ad_pack_action(present as i32, mode, off as i32, hook as i32, decision.action);
        let id = info.id.clone();
        if action == ka::pact_use() {
            Need::Ready
        } else if action == ka::pact_fetch() {
            match self.fetch(&info, false) {
                Ok(()) => Need::Ready,
                Err(e) => Need::Unread(e),
            }
        } else if action == ka::pact_provided() {
            match self.install(&info, &decision) {
                Ok(()) => Need::Ready,
                Err(e) => Need::Unread(e),
            }
        } else if action == ka::pact_substitute() {
            Need::Substitute(decision.engine.unwrap_or_default())
        } else if asks && decision.action == PACK_FETCH && !self.has_fetcher() {
            Need::Unread(self.fetch_unavailable(&info))
        } else {
            // unread: never, offline, cache, a decline, an answer nobody defined
            Need::Unread(format!("pack-missing:{}", id))
        }
    }

    // The app's own bytes or path for a pack, installed into the store after they are verified (D896: every pack, including app-provided bytes, is verified).
    fn install(&self, info: &PackInfo, d: &Decision) -> Result<(), String> {
        self.set_status(info, PS_VERIFYING, info.bytes, info.bytes, true, "", "", false);
        match self.install_files(info, d) {
            Ok(()) => {
                self.set_status(info, PS_READY, info.bytes, info.bytes, true, "", "", false);
                Ok(())
            }
            Err(e) => {
                self.set_status(info, PS_FAILED, 0, info.bytes, true, "", &e, false);
                Err(e)
            }
        }
    }

    fn install_files(&self, info: &PackInfo, d: &Decision) -> Result<(), String> {
        let id = &info.id;
        let mut staged: Vec<(&PackFile, Vec<u8>)> = Vec::new();
        for f in &info.files {
            let bytes = if let Some(data) = &d.data {
                if info.files.len() != 1 {
                    return Err(format!("pack-provide-failed:{}", id));
                }
                data.clone()
            } else if let Some(path) = &d.path {
                let file = if path.is_dir() { path.join(&f.name) } else { path.clone() };
                std::fs::read(&file).map_err(|_| format!("pack-provide-failed:{}", id))?
            } else {
                return Err(format!("pack-provide-failed:{}", id));
            };
            if !f.matches(&bytes) {
                self.note(format!("pack-hash-mismatch:{}", id));
                return Err(format!("pack-hash-mismatch:{}", id));
            }
            staged.push((f, bytes));
        }
        self.keep(info, staged).map_err(|_| format!("pack-provide-failed:{}", id))
    }

    fn keep(&self, info: &PackInfo, staged: Vec<(&PackFile, Vec<u8>)>) -> Result<(), String> {
        let dir = self.store().join(store_dir(&info.id, info.rev));
        for (f, bytes) in staged {
            write_atomic(&dir.join(&f.name), &bytes).map_err(|e| e.to_string())?;
        }
        if self.locate(info.code).is_some() {
            // this revision is whole and verified: only now do the older ones of the same pack go (a failed or partial download never reaches here)
            prune_older_revs(&self.store(), &info.id, info.rev);
            Ok(())
        } else {
            Err("installed files could not be verified".to_string())
        }
    }

    // The packs of `ids`, fetched now (the app's `packs.ensure`): progress and cancel through the events. Only when the mode lets anything be fetched.
    pub fn ensure(&self, ids: &[i32]) -> Result<(), String> {
        if offline() {
            return Err("EMON_OFFLINE=1: nothing is fetched".to_string());
        }
        if self.mode() != ke::pfetch_auto() {
            return Err("the pack mode does not fetch (it is `never` or `cache`)".to_string());
        }
        // everything that is missing is queued now, so a UI shows the whole job
        for p in ids {
            if self.locate(*p).is_none() {
                let info = pack_info(*p);
                self.set_status(&info, PS_QUEUED, 0, info.bytes, true, "", "", false);
            }
        }
        for p in ids {
            if self.locate(*p).is_some() {
                continue;
            }
            self.fetch(&pack_info(*p), true)?;
        }
        Ok(())
    }

    // Ask the host for the files. Verify all of them before installing any of them.
    fn fetch(&self, info: &PackInfo, app: bool) -> Result<(), String> {
        self.set_status(info, PS_QUEUED, 0, info.bytes, app, "", "", false);
        let _one = self.0.fetch.lock().unwrap_or_else(|e| e.into_inner());
        if self.locate(info.code).is_some() {
            self.0.status.lock().unwrap_or_else(|e| e.into_inner()).remove(&info.code);
            return Ok(());
        }
        let id = &info.id;
        let fetcher = self.0.fetcher.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(fetcher) = fetcher else {
            let e = self.fetch_unavailable(info);
            self.set_status(info, PS_FAILED, 0, info.bytes, app, "", &e, false);
            return Err(e);
        };
        self.0.cancel.store(false, Ordering::SeqCst);
        self.emit(PACK_EVENT_START, info, 0, info.bytes, app, "");
        let mut base = 0u64;
        let mut staged = Vec::new();
        for f in &info.files {
            let mut cancelled = self.0.cancel.load(Ordering::SeqCst);
            let mut received = 0;
            let mut on_mirror = |url: &str| {
                self.set_status(info, PS_DOWNLOADING, base, info.bytes, app, url, "", false);
            };
            let result = fetcher(info, f, &mut |done| {
                let done = done.min(f.bytes);
                if done > received {
                    received = done;
                    cancelled |= self.emit(PACK_EVENT_PROGRESS, info, base + done, info.bytes, app, "");
                }
                cancelled |= self.0.cancel.load(Ordering::SeqCst);
                cancelled
            }, &mut on_mirror);
            if cancelled || self.0.cancel.load(Ordering::SeqCst) {
                self.emit(PACK_EVENT_CANCELLED, info, base, info.bytes, app, "");
                let error = format!("pack-fetch-cancelled:{}", id);
                self.note(error.clone());
                return Err(error);
            }
            let bytes = result.map_err(|e| {
                let error = format!("pack-fetch-failed:{}: {}", id, e);
                self.note(error.clone());
                self.emit(PACK_EVENT_FAILED, info, base, info.bytes, app, &error);
                error
            })?;
            self.set_status(info, PS_VERIFYING, base + f.bytes, info.bytes, app, "", "", false);
            if !f.matches(&bytes) {
                let error = format!("pack-hash-mismatch:{}", id);
                self.note(error.clone());
                self.emit(PACK_EVENT_FAILED, info, base, info.bytes, app, &error);
                return Err(error);
            }
            staged.push((f, bytes));
            base += f.bytes;
        }
        self.set_status(info, PS_VERIFYING, info.bytes, info.bytes, app, "", "", false);
        self.keep(info, staged).map_err(|e| {
            let error = format!("pack-fetch-failed:{}: {}", id, e);
            self.note(error.clone());
            self.emit(PACK_EVENT_FAILED, info, base, info.bytes, app, &error);
            error
        })?;
        self.emit(PACK_EVENT_DONE, info, info.bytes, info.bytes, app, "");
        Ok(())
    }
}

impl Default for Packs {
    fn default() -> Packs {
        Packs::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_views_do_not_modify_the_shared_model() {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("emon-pack-view-{}-{nonce}", std::process::id()));
        let staging = root.join(".views");
        let dir = staging.join("ppocr");
        std::fs::create_dir_all(&dir).unwrap();
        let src = root.join("verified.model");
        let dst = dir.join("model");
        let original = vec![47; 64 * 1024];
        std::fs::write(&src, &original).unwrap();

        let start = std::sync::Barrier::new(8);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    start.wait();
                    for _ in 0..32 {
                        link_or_copy(&src, &dst, &staging).unwrap();
                        assert_eq!(std::fs::read(&dst).unwrap(), original);
                    }
                });
            }
        });
        assert_eq!(std::fs::read(&src).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }
}
