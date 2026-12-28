use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Instant, SystemTime},
};
use tauri::{ipc::Channel, Manager};
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    },
};
type Res<T> = Result<T, String>;
#[derive(Serialize)]
pub struct Drive {
    root: String,
    total: u64,
    free: u64,
    label: String,
}
fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = vec![];
    for n in 0..26 {
        if mask & (1 << n) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + n) as char);
        let ptr = HSTRING::from(root.as_str());
        let (mut total, mut free) = (0, 0);
        let mut name = [0u16; 256];
        unsafe {
            if !matches!(GetDriveTypeW(&ptr), 2 | 3)
                || GetDiskFreeSpaceExW(&ptr, None, Some(&mut total), Some(&mut free)).is_err()
                || total == 0
            {
                continue;
            }
            let _ = GetVolumeInformationW(&ptr, Some(&mut name), None, None, None, None);
        }
        drives.push(Drive {
            root,
            total,
            free,
            label: String::from_utf16_lossy(name.split(|x| *x == 0).next().unwrap()),
        })
    }
    drives
}
#[tauri::command]
pub async fn storage_drives() -> Res<Vec<Drive>> {
    tauri::async_runtime::spawn_blocking(drives)
        .await
        .map_err(|e| e.to_string())
}
#[derive(Default)]
pub struct Storage {
    tree: Mutex<Option<Arc<Tree>>>,
    picked: Mutex<Option<String>>,
    running: AtomicBool,
    cancel: AtomicBool,
    sequence: AtomicU64,
}
pub type State = Arc<Storage>;
struct Running<'a>(&'a AtomicBool);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst)
    }
}
impl Storage {
    fn begin(&self) -> Res<Running<'_>> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("Another scan is running.".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(Running(&self.running))
    }
}
#[tauri::command]
pub async fn storage_clear(state: tauri::State<'_, State>) -> Res<()> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = state.begin()?;
        let previous = state.tree.lock().unwrap().take();
        drop(previous);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
    generation: u64,
    skipped: u64,
    links: u64,
    files: u64,
    bytes: u64,
    downloads: Option<PathBuf>,
}
struct Node {
    name: Box<str>,
    parent: usize,
    dir: bool,
    size: u64,
    count: u64,
    accessed: u64,
    modified: u64,
    end: usize,
    download: bool,
}
#[derive(Serialize, Clone)]
pub struct Progress {
    files: u64,
    bytes: u64,
    folder: String,
}
#[derive(Serialize, Deserialize)]
pub struct Point {
    time: u64,
    bytes: u64,
    files: u64,
    skipped: u64,
}
#[derive(Serialize)]
pub struct Report {
    root: String,
    generation: u64,
    files: u64,
    bytes: u64,
    skipped: u64,
    links: u64,
    elapsed: u64,
    history: Vec<Point>,
    warning: bool,
}
#[derive(Serialize)]
struct Row {
    id: usize,
    name: String,
    path: String,
    dir: bool,
    size: u64,
    count: u64,
    accessed: u64,
    modified: u64,
}
#[derive(Serialize)]
pub struct Page {
    crumbs: Vec<Row>,
    items: Vec<Row>,
    total: usize,
    bytes: u64,
}
#[derive(Deserialize)]
pub struct Request {
    generation: u64,
    folder: usize,
    mode: String,
    query: String,
    sort: String,
    asc: bool,
    offset: usize,
    extension: Option<String>,
}
fn developer(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "node_modules"
            | "target"
            | ".venv"
            | "__pycache__"
            | ".gradle"
            | ".pnpm-store"
            | ".next"
            | ".nuxt"
            | ".turbo"
            | "npm-cache"
            | ".pytest_cache"
            | ".mypy_cache"
            | ".ruff_cache"
    )
}
fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|x| x.to_str())
        .filter(|x| !x.is_empty() && x.len() <= 24)
        .map(|x| format!(".{}", x.to_lowercase()))
        .unwrap_or_else(|| "Other / no extension".into())
}
impl Tree {
    fn path(&self, id: usize) -> PathBuf {
        let mut components = vec![];
        let mut pos = id;
        while pos > 0 {
            components.push(self.nodes[pos].name.as_ref());
            pos = self.nodes[pos].parent
        }
        let mut p = PathBuf::from(self.nodes[0].name.as_ref());
        for part in components.into_iter().rev() {
            p.push(part)
        }
        p
    }
    fn row(&self, id: usize) -> Row {
        let n = &self.nodes[id];
        Row {
            id,
            name: n.name.to_string(),
            path: self.path(id).display().to_string(),
            dir: n.dir,
            size: n.size,
            count: n.count,
            accessed: n.accessed,
            modified: n.modified,
        }
    }
    fn page(&self, q: Request) -> Res<Page> {
        let root = self
            .nodes
            .get(q.folder)
            .filter(|n| n.dir)
            .ok_or("Unknown folder")?;
        let mut crumbs = vec![];
        let mut pos = q.folder;
        loop {
            crumbs.push(self.row(pos));
            if pos == 0 {
                break;
            }
            pos = self.nodes[pos].parent
        }
        crumbs.reverse();
        let needle = q.query.trim().to_lowercase();
        let mut ids = vec![];
        let mut groups: HashMap<String, (u64, u64)> = HashMap::new();
        let mut bytes = 0;
        let cutoff = crate::millis(SystemTime::now())
            .unwrap_or_default()
            .saturating_sub(90 * 86400000);
        let mut i = q.folder + 1;
        while i < root.end {
            let id = i;
            let n = &self.nodes[id];
            i = if q.mode == "browse" { n.end } else { id + 1 };
            if !needle.is_empty() && !n.name.to_lowercase().contains(&needle) {
                continue;
            }
            if q.mode == "developer" {
                if !n.dir || !developer(&n.name) {
                    continue;
                }
                i = n.end;
            }
            if q.mode == "folders" && !n.dir
                || matches!(q.mode.as_str(), "files" | "types" | "downloads") && n.dir
            {
                continue;
            }
            if q.mode == "downloads" && (!n.download || n.modified == 0 || n.modified >= cutoff) {
                continue;
            }
            if let Some(ext) = &q.extension {
                if n.dir || extension(&n.name) != *ext {
                    continue;
                }
            }
            bytes += n.size;
            if q.mode == "types" {
                let e = groups.entry(extension(&n.name)).or_default();
                e.0 += n.size;
                e.1 += 1
            } else {
                ids.push(id)
            }
        }
        let compare = |a: &usize, b: &usize| {
            let (x, y) = (&self.nodes[*a], &self.nodes[*b]);
            let order = match q.sort.as_str() {
                "name" => x.name.cmp(&y.name),
                "date" => x.modified.cmp(&y.modified),
                _ => x.size.cmp(&y.size),
            };
            (if q.asc { order } else { order.reverse() }).then_with(|| a.cmp(b))
        };
        let (total, items) = if q.mode == "types" {
            let mut rows: Vec<_> = groups
                .into_iter()
                .map(|(name, (size, count))| Row {
                    name,
                    size,
                    count,
                    id: 0,
                    dir: false,
                    accessed: 0,
                    modified: 0,
                    path: String::new(),
                })
                .collect();
            rows.sort_by(|x, y| {
                let v = if q.sort == "name" {
                    x.name.cmp(&y.name)
                } else {
                    x.size.cmp(&y.size).then_with(|| x.name.cmp(&y.name))
                };
                if q.asc {
                    v
                } else {
                    v.reverse()
                }
            });
            (
                rows.len(),
                rows.into_iter().skip(q.offset).take(100).collect(),
            )
        } else {
            let total = ids.len();
            let end = q.offset.saturating_add(100).min(total);
            if end < total {
                ids.select_nth_unstable_by(end, compare);
            }
            let slice = &mut ids[..end];
            let start = q.offset.min(end);
            if start < end && start > 0 {
                slice.select_nth_unstable_by(start, compare);
            }
            slice[start..].sort_unstable_by(compare);
            (
                total,
                slice[start..].iter().map(|id| self.row(*id)).collect(),
            )
        };
        Ok(Page {
            crumbs,
            items,
            total,
            bytes,
        })
    }
}
type Listing = std::io::Result<Vec<std::io::Result<(fs::DirEntry, fs::Metadata)>>>;
type Response = crossbeam_channel::Receiver<Listing>;
type Work = (PathBuf, crossbeam_channel::Sender<Listing>);
fn read_folder(path: &Path, cancel: &AtomicBool) -> Listing {
    let mut entries = vec![];
    for entry in fs::read_dir(path)? {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        entries.push(entry.and_then(|e| e.metadata().map(|m| (e, m))));
    }
    Ok(entries)
}
struct Scanner<'a> {
    tree: Tree,
    cancel: &'a AtomicBool,
    last: Instant,
    progress: &'a dyn Fn(Progress),
    pool: crossbeam_channel::Sender<Work>,
}
impl Scanner<'_> {
    fn visit(&mut self, path: &Path, id: usize, depth: u32, listing: Listing) -> Res<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err("Scan cancelled.".into());
        }
        let files = self.tree.files;
        let bytes = self.tree.bytes;
        let download = self.tree.nodes[id].download
            || self
                .tree
                .downloads
                .as_deref()
                .is_some_and(|p| path.as_os_str().eq_ignore_ascii_case(p.as_os_str()));
        let entries = match listing {
            Ok(e) => e,
            Err(e) if id == 0 => return Err(format!("Cannot open this drive: {e}")),
            Err(_) => {
                self.tree.skipped += 1;
                return Ok(());
            }
        };
        let mut dirs = std::collections::VecDeque::new();
        for file in entries {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Scan cancelled.".into());
            }
            let Ok((e, m)) = file else {
                self.tree.skipped += 1;
                continue;
            };
            if !crate::plain(&m) {
                self.tree.links += 1;
                continue;
            }
            let Ok(name) = e.file_name().into_string() else {
                self.tree.skipped += 1;
                continue;
            };
            let dir = m.is_dir();
            let size = if dir { 0 } else { m.len() };
            let node = Node {
                name: name.into_boxed_str(),
                dir,
                parent: id,
                size,
                count: if dir { 0 } else { 1 },
                accessed: m
                    .accessed()
                    .ok()
                    .and_then(crate::millis)
                    .unwrap_or_default(),
                modified: m
                    .modified()
                    .ok()
                    .and_then(crate::millis)
                    .unwrap_or_default(),
                end: self.tree.nodes.len() + 1,
                download,
            };
            if dir {
                if depth >= 160 {
                    self.tree.skipped += 1;
                    continue;
                }
                dirs.push_back((node, None::<Response>));
            } else {
                self.tree.nodes.push(node);
                self.tree.files += 1;
                self.tree.bytes += size
            }
        }
        // Prefetch only nearby siblings. Append in depth-first order so subtree ranges stay contiguous.
        while !dirs.is_empty() {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Scan cancelled.".into());
            }
            if self.last.elapsed().as_millis() > 150 {
                (self.progress)(Progress {
                    files: self.tree.files,
                    bytes: self.tree.bytes,
                    folder: path.display().to_string(),
                });
                self.last = Instant::now()
            }
            for (n, rx) in dirs.iter_mut().take(5) {
                if rx.is_none() {
                    let (send, recv) = crossbeam_channel::bounded(1);
                    if self
                        .pool
                        .try_send((path.join(n.name.as_ref()), send))
                        .is_err()
                    {
                        break;
                    }
                    *rx = Some(recv)
                }
            }
            let (mut node, rx) = dirs.pop_front().unwrap();
            let child_path = path.join(node.name.as_ref());
            let listing = if let Some(r) = rx {
                r.recv().map_err(|_| {
                    if self.cancel.load(Ordering::Relaxed) {
                        "Scan cancelled."
                    } else {
                        "Directory reader stopped."
                    }
                })?
            } else {
                read_folder(&child_path, self.cancel)
            };
            let child = self.tree.nodes.len();
            node.end = child + 1;
            self.tree.nodes.push(node);
            self.visit(&child_path, child, depth + 1, listing)?;
        }
        let end = self.tree.nodes.len();
        let parent = &mut self.tree.nodes[id];
        parent.count = self.tree.files - files;
        parent.size = self.tree.bytes - bytes;
        parent.end = end;
        Ok(())
    }
}
fn scan(
    root: &Path,
    generation: u64,
    downloads: Option<PathBuf>,
    cancel: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> Res<Tree> {
    if !root.is_dir() || !root.symlink_metadata().is_ok_and(|m| crate::plain(&m)) {
        return Err("Select an accessible folder without links.".into());
    }
    let tree = Tree {
        generation,
        downloads,
        nodes: vec![Node {
            name: root.display().to_string().into_boxed_str(),
            dir: true,
            parent: 0,
            count: 0,
            accessed: 0,
            modified: 0,
            size: 0,
            end: 1,
            download: false,
        }],
        ..Default::default()
    };
    std::thread::scope(|scope| {
        let (pool, jobs) = crossbeam_channel::bounded::<Work>(8);
        for _ in 0..3 {
            let tasks = jobs.clone();
            scope.spawn(move || {
                while let Ok((path, reply)) = tasks.recv() {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let _ = reply.send(read_folder(&path, cancel));
                }
            });
        }
        drop(jobs);
        let mut scanner = Scanner {
            tree,
            cancel,
            last: Instant::now(),
            progress,
            pool,
        };
        scanner.visit(root, 0, 0, read_folder(root, cancel))?;
        Ok(scanner.tree)
    })
}
fn record(dir: &Path, t: &Tree) -> Res<Vec<Point>> {
    use std::io::Write;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!(
        "drive-{}.jsonl",
        t.nodes[0].name.chars().next().unwrap()
    ));
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let p = Point {
        time: crate::millis(SystemTime::now()).unwrap_or_default(),
        files: t.files,
        bytes: t.bytes,
        skipped: t.skipped,
    };
    writeln!(
        file,
        "{}",
        serde_json::to_string(&p).map_err(|e| e.to_string())?
    )
    .map_err(|e| e.to_string())?;
    Ok(fs::read_to_string(path)
        .map_err(|e| e.to_string())?
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str(line).ok())
        .take(20)
        .collect())
}
#[tauri::command]
pub async fn storage_scan(
    app: tauri::AppHandle,
    state: tauri::State<'_, State>,
    root: String,
    progress: Channel<Progress>,
) -> Res<Report> {
    let state = state.inner().clone();
    let downloads = app.path().download_dir().ok();
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("storage");
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = state.begin()?;
        if !drives().iter().any(|d| d.root == root)
            && state.picked.lock().unwrap().as_ref() != Some(&root)
        {
            return Err("Drive unavailable.".into());
        }
        if Path::new(&root)
            .ancestors()
            .any(|p| !p.symlink_metadata().is_ok_and(|m| crate::plain(&m)))
        {
            return Err("Folder path changed. Please select it again.".into());
        }
        let start = Instant::now();
        let generation = state.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let tree = scan(
            Path::new(&root),
            generation,
            downloads,
            &state.cancel,
            &|v| {
                let _ = progress.send(v);
            },
        )?;
        if state.cancel.load(Ordering::SeqCst) {
            return Err("Scan cancelled.".into());
        }
        let history = if Path::new(&root).parent().is_none() {
            record(&dir, &tree)
        } else {
            Ok(vec![])
        };
        let report = Report {
            generation,
            root,
            bytes: tree.bytes,
            files: tree.files,
            skipped: tree.skipped,
            links: tree.links,
            elapsed: start.elapsed().as_millis() as u64,
            warning: history.is_err(),
            history: history.unwrap_or_default(),
        };
        *state.tree.lock().unwrap() = Some(Arc::new(tree));
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn storage_cancel(state: tauri::State<'_, State>) {
    state.cancel.store(true, Ordering::SeqCst)
}
fn snapshot(state: &Storage, generation: u64) -> Res<Arc<Tree>> {
    state
        .tree
        .lock()
        .unwrap()
        .as_ref()
        .filter(|t| t.generation == generation)
        .cloned()
        .ok_or("Scan expired. Scan the drive again.".into())
}
#[tauri::command]
pub async fn storage_page(state: tauri::State<'_, State>, request: Request) -> Res<Page> {
    let t = snapshot(&state, request.generation)?;
    tauri::async_runtime::spawn_blocking(move || t.page(request))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn storage_reveal(state: tauri::State<'_, State>, generation: u64, id: usize) -> Res<()> {
    let t = snapshot(&state, generation)?;
    tauri::async_runtime::spawn_blocking(move || {
        if id >= t.nodes.len() {
            return Err("Invalid selection.".into());
        }
        let path = t.path(id);
        if path
            .ancestors()
            .any(|p| !p.symlink_metadata().is_ok_and(|m| crate::plain(&m)))
        {
            return Err("Path changed or unavailable. Scan again.".into());
        }
        let mut cmd = std::process::Command::new("explorer.exe");
        if id != 0 {
            cmd.arg("/select,");
        }
        cmd.arg(path).spawn().map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
#[ignore]
fn local_storage() {
    for d in drives().into_iter().filter(|d| {
        std::env::var("FC_TEST_DRIVE").map_or(true, |filter| d.root.starts_with(&filter))
    }) {
        let start = Instant::now();
        let t = scan(
            Path::new(&d.root),
            1,
            None,
            &AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        let page = t
            .page(Request {
                folder: 0,
                generation: t.generation,
                mode: "browse".into(),
                query: String::new(),
                sort: "size".into(),
                asc: false,
                offset: 0,
                extension: None,
            })
            .unwrap();
        assert_eq!(page.bytes, t.bytes);
        if d.root.starts_with("C:") {
            for row in page.items.iter().take(6) {
                println!(
                    "Top root {} {:.1} GiB",
                    row.name,
                    row.size as f64 / 1073741824.0
                )
            }
        }
        println!(
            "{} files {} bytes {} skipped {} links {} elapsed {:?}",
            d.root,
            t.files,
            t.bytes,
            t.skipped,
            t.links,
            start.elapsed()
        );
    }
}

#[tauri::command]
pub async fn storage_pick(state: tauri::State<'_, State>) -> Res<Option<String>> {
    use windows::Win32::{System::Com::*, UI::Shell::*};
    let selected = tauri::async_runtime::spawn_blocking(|| {
        std::thread::spawn(|| -> windows::core::Result<Option<String>> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                struct Apartment;
                impl Drop for Apartment {
                    fn drop(&mut self) {
                        unsafe { CoUninitialize() }
                    }
                }
                let _apartment = Apartment;
                let picker: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                picker.SetOptions(
                    FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_DONTADDTORECENT,
                )?;
                if let Err(e) = picker.Show(None) {
                    if e.code().0 as u32 == 0x800704c7 {
                        return Ok(None);
                    }
                    return Err(e);
                }
                let p = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let result = p.to_string();
                CoTaskMemFree(Some(p.as_ptr().cast()));
                Ok(Some(result?))
            }
        })
        .join()
        .map_err(|_| "Folder picker stopped.".to_string())?
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(path) = &selected {
        if !drives()
            .iter()
            .any(|d| Path::new(path).starts_with(&d.root))
            || Path::new(path)
                .ancestors()
                .any(|p| !p.symlink_metadata().is_ok_and(|m| crate::plain(&m)))
        {
            return Err("Choose a local folder without links.".into());
        }
        *state.picked.lock().unwrap() = selected.clone()
    }
    Ok(selected)
}

#[derive(Serialize)]
pub struct Copies {
    groups: Vec<Vec<Row>>,
    skipped: u64,
    checked: u64,
    extra: u64,
}
fn compare_files(
    quick: bool,
    pair: Option<[usize; 2]>,
    t: &Tree,
    folder: usize,
    min: u64,
    cancel: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> Res<Copies> {
    use std::{
        io::Read,
        os::windows::{fs::MetadataExt, io::AsRawHandle},
    };
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION},
    };
    let end = t
        .nodes
        .get(folder)
        .filter(|n| n.dir)
        .ok_or("Select a folder first.")?
        .end;
    let mut lengths = HashMap::<u64, usize>::new();
    let mut candidates = vec![];
    let start = Instant::now();
    let ids: Box<dyn Iterator<Item = usize>> = match pair {
        Some(ids) => Box::new(ids.into_iter()),
        None => Box::new(folder + 1..end),
    };
    for id in ids {
        let n = t.nodes.get(id).ok_or("Invalid file")?;
        if quick
            && (n.size > 128 * 1024 * 1024
                || n.parent != folder
                    && t.nodes[n.parent].parent != folder
                    && t.nodes[t.nodes[n.parent].parent].parent != folder
                    && t.nodes[t.nodes[t.nodes[n.parent].parent].parent].parent != folder)
        {
            continue;
        }
        if n.dir || n.size < min || n.size == 0 {
            continue;
        }
        if let Some(prev) = lengths.insert(n.size, id) {
            if prev != usize::MAX {
                candidates.push(prev)
            }
            candidates.push(id);
            lengths.insert(n.size, usize::MAX);
        }
    }
    drop(lengths);
    let mut groups: HashMap<blake3::Hash, Vec<usize>> = HashMap::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut last = Instant::now();
    let mut bytes = 0;
    let mut out = Copies {
        groups: vec![],
        skipped: 0,
        checked: 0,
        extra: 0,
    };
    let mut prefixes = HashMap::<(u64, blake3::Hash), usize>::new();
    let mut queue = std::collections::VecDeque::from(candidates);
    let mut full = std::collections::HashSet::new();
    while let Some(id) = queue.pop_front() {
        if quick && start.elapsed().as_secs() >= 12 {
            break;
        }
        let mut deferred = false;
        if cancel.load(Ordering::Relaxed) {
            return Err("Scan cancelled.".into());
        }
        let path = t.path(id);
        let node = &t.nodes[id];
        let hash = (|| -> Option<blake3::Hash> {
            if path.ancestors().any(|p| {
                !p.symlink_metadata()
                    .is_ok_and(|m| crate::plain(&m) && m.file_attributes() & 0x1000 == 0)
            }) {
                return None;
            }
            let mut file = fs::File::open(&path).ok()?;
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info).ok()? }
            if info.nNumberOfLinks != 1 {
                return None;
            }
            let unchanged = |m: fs::Metadata| {
                m.is_file()
                    && m.len() == node.size
                    && m.modified().ok().and_then(crate::millis) == Some(node.modified)
            };
            if !unchanged(file.metadata().ok()?) {
                return None;
            }
            if node.size > 65536 && !full.remove(&id) {
                use std::io::Seek;
                file.read_exact(&mut buf[..8192]).ok()?;
                bytes += 8192;
                let first = prefixes
                    .entry((node.size, blake3::hash(&buf[..8192])))
                    .or_insert(id);
                if *first == id {
                    deferred = true;
                    return None;
                }
                if *first != usize::MAX {
                    full.insert(*first);
                    queue.push_front(*first);
                    *first = usize::MAX;
                }
                file.rewind().ok()?;
            }
            let mut hasher = blake3::Hasher::new();
            let mut left = node.size;
            while left > 0 {
                if quick && start.elapsed().as_secs() >= 12 {
                    return None;
                }
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let len = (buf.len() as u64).min(left) as usize;
                file.read_exact(&mut buf[..len]).ok()?;
                hasher.update(&buf[..len]);
                bytes += len as u64;
                left -= len as u64;
                if last.elapsed().as_millis() > 180 {
                    progress(Progress {
                        bytes,
                        files: out.checked,
                        folder: path.display().to_string(),
                    });
                    last = Instant::now()
                }
            }
            if !unchanged(file.metadata().ok()?) {
                return None;
            }
            Some(hasher.finalize())
        })();
        if deferred {
            continue;
        }
        if let Some(hash) = hash {
            groups.entry(hash).or_default().push(id);
            out.checked += 1
        } else {
            out.skipped += 1
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Scan cancelled.".into());
    }
    for ids in groups.into_values().filter(|v| v.len() > 1) {
        out.extra += t.nodes[ids[0]].size * (ids.len() as u64 - 1);
        out.groups.push(ids.iter().map(|&id| t.row(id)).collect());
    }
    out.groups
        .sort_by_key(|g| std::cmp::Reverse(g[0].size * (g.len() as u64 - 1)));
    Ok(out)
}
#[tauri::command]
pub async fn storage_duplicates(
    quick: Option<bool>,
    state: tauri::State<'_, State>,
    generation: u64,
    folder: usize,
    min: u64,
    progress: Channel<Progress>,
) -> Res<Copies> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = state.begin()?;
        let tree = snapshot(&state, generation)?;
        compare_files(
            quick.unwrap_or(false),
            None,
            &tree,
            folder,
            min,
            &state.cancel,
            &|v| {
                let _ = progress.send(v);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
fn storage_fixture() {
    let root = std::env::temp_dir().join(format!("fc-storage-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let sub = root.join("node_modules");
    fs::create_dir(&sub).unwrap();
    let mut paths = Vec::new();
    for i in 0..105 {
        let path = sub.join(format!("file{i:03}.txt"));
        fs::write(&path, format!("{i:03}")).unwrap();
        paths.push(path);
    }
    let copy = root.join("copy.TXT");
    fs::copy(&paths[0], &copy).unwrap();
    let older = fs::OpenOptions::new().write(true).open(&copy).unwrap();
    older
        .set_modified(SystemTime::now() - std::time::Duration::from_secs(100 * 86400))
        .unwrap();
    drop(older);
    let cancel = AtomicBool::new(false);
    let tree = scan(&root, 1, Some(root.clone()), &cancel, &|_| {}).unwrap();
    assert_eq!(tree.files, 106);
    assert_eq!(tree.bytes, 318);
    let page = |mode: &str, folder: usize, offset: usize| {
        tree.page(Request {
            folder,
            mode: mode.into(),
            query: String::new(),
            sort: "size".into(),
            asc: false,
            offset,
            generation: 1,
            extension: None,
        })
        .unwrap()
    };
    let p = page("browse", 0, 0);
    assert_eq!(p.items.len(), 2);
    assert_eq!(p.items[0].size, 315);
    assert_eq!(page("browse", p.items[0].id, 100).items.len(), 5);
    assert_eq!(page("files", 0, 100).items.len(), 6);
    assert_eq!(page("downloads", 0, 0).items.len(), 1);
    assert_eq!(page("developer", 0, 0).items.len(), 1);
    assert_eq!(page("types", 0, 0).items[0].count, 106);
    let copies = compare_files(false, None, &tree, 0, 1, &cancel, &|_| {}).unwrap();
    assert_eq!(copies.groups.len(), 1);
    assert_eq!(copies.extra, 3);
    assert_eq!(
        compare_files(false, None, &tree, 0, 4, &cancel, &|_| {})
            .unwrap()
            .checked,
        0
    );
    cancel.store(true, Ordering::Relaxed);
    assert!(scan(&root, 1, None, &cancel, &|_| {}).is_err());
    for path in paths {
        fs::remove_file(path).unwrap()
    }
    fs::remove_file(copy).unwrap();
    fs::remove_dir(sub).unwrap();
    fs::remove_dir(root).unwrap()
}

#[tauri::command]
pub async fn recycle_copy(
    state: tauri::State<'_, State>,
    generation: u64,
    id: usize,
    keep: usize,
) -> Res<()> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = state.begin()?;
        let t = snapshot(&state, generation)?;
        if id == keep
            || compare_files(false, Some([id, keep]), &t, 0, 1, &state.cancel, &|_| {})?
                .groups
                .len()
                != 1
        {
            return Err("Files changed or are no longer identical.".into());
        }
        let path = t.path(id);
        let item = crate::inspect(&path, id, SystemTime::now()).ok_or("File unavailable")?;
        if item.modified != t.nodes[id].modified || item.bytes != t.nodes[id].size {
            return Err("File changed.".into());
        }
        crate::move_one(&t.path(0), &item)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn folder_action(
    state: tauri::State<'_, State>,
    generation: u64,
    id: usize,
    action: String,
    drive: String,
) -> Res<String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
use std::os::windows::{ffi::OsStrExt,fs::MetadataExt};
use windows_sys::Win32::UI::Shell::{SHFileOperationW,SHFILEOPSTRUCTW,FO_MOVE};
let _guard=state.begin()?;
let t=snapshot(&state,generation)?;
let n=t.nodes.get(id).filter(|n|n.dir).ok_or("Select a folder.")?;
let path=t.path(id);
let name=path.file_name().ok_or("Drive roots cannot be changed.")?;
if path.ancestors().any(|p|!p.symlink_metadata().is_ok_and(|m|m.is_dir() && crate::plain(&m))) {return Err("Folder unavailable or linked. Scan again.".into())}
let m=path.symlink_metadata().map_err(|e|e.to_string())?;
if m.file_attributes()&4!=0 || (n.modified!=0 && m.modified().ok().and_then(crate::millis)!=Some(n.modified)){return Err("System folder or changed folder. Review in Explorer.".into())}
let lower=path.to_string_lossy().to_lowercase();
let p=Path::new(&lower);
for key in ["WINDIR","ProgramFiles","ProgramFiles(x86)","ProgramData","USERPROFILE","LOCALAPPDATA","APPDATA","OneDrive"]{
if let Ok(value)=std::env::var(key){
let base=value.to_lowercase();
if Path::new(&base).starts_with(p) || (key!="USERPROFILE" && p.starts_with(&base)) || (key=="USERPROFILE" && p.parent()==Some(Path::new(&base)) && matches!(name.to_string_lossy().to_lowercase().as_str(),"desktop"|"documents"|"pictures"|"music"|"videos"|"downloads"|"appdata")){return Err("Protected location. Manage this folder in Explorer.".into())}
}}
if let Ok(exe)=std::env::current_exe(){if exe.to_string_lossy().to_lowercase().starts_with(&format!("{}\\",lower)){return Err("This folder contains the running app.".into())}}
let message=match action.as_str(){
"recycle"=>{trash::delete(&path).map_err(|e|format!("Could not recycle folder: {e}"))?;format!("Moved {} to the Recycle Bin.",path.display())},
"move"=>{
let dest=drives().into_iter().find(|d|d.root==drive && !lower.starts_with(&d.root.to_lowercase()) && d.free>n.size).ok_or("Choose another available drive with enough free space.")?;
let target=Path::new(&dest.root).join(name);
if target.try_exists().map_err(|e|e.to_string())?{return Err("The destination already exists. Choose another drive.".into())}
let wide=|p:&Path|p.as_os_str().encode_wide().chain([0,0]).collect::<Vec<_>>();
let from=wide(&path);let to=wide(Path::new(&dest.root));
let mut op=SHFILEOPSTRUCTW{wFunc:FO_MOVE,pFrom:from.as_ptr(),pTo:to.as_ptr(),..Default::default()};
let result=unsafe{SHFileOperationW(&mut op)};
if result!=0||op.fAnyOperationsAborted!=0||!target.is_dir()||path.try_exists().unwrap_or(true){return Err(format!("Move incomplete or cancelled (Windows {result}). Review both locations and rescan."))}
format!("Moved to {}.",target.display())
},_=>return Err("Invalid action.".into())};
*state.tree.lock().unwrap()=None;
Ok(message)
}).await.map_err(|e|e.to_string())?
}
