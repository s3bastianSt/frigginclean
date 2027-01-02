import { Removal, ScanAnimation } from "./Removal";
import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import {
  ArrowUp,
  ChevronRight,
  Folder,
  File,
  FolderOpen,
  HardDrive,
  ScanLine,
  Search,
  History,
} from "lucide-react";
type Drive = { root: string; label: string; total: number; free: number };
type Progress = { folder: string; files: number; bytes: number };
type Point = { time: number; bytes: number; files: number; skipped: number };
type Report = Point & {
  generation: number;
  links: number;
  elapsed: number;
  root: string;
  history: Point[];
  warning: boolean;
};
type Item = {
  id: number;
  name: string;
  path: string;
  dir: boolean;
  size: number;
  count: number;
  accessed?: number;
  modified: number;
};
type Page = { items: Item[]; crumbs: Item[]; total: number; bytes: number };
const modes = {
  browse: "Treemap",
  folders: "Largest folders",
  files: "Largest files",
  types: "File types",
  downloads: "Old downloads",
  developer: "Dev folders",
  duplicates: "Duplicates",
};
type Mode = keyof typeof modes;
const num = (n: number) => n.toLocaleString("en-GB");
function space(n: number) {
  const i = Math.min(4, Math.floor(Math.log(Math.max(1, n)) / Math.log(1024)));
  return (
    (n / 1024 ** i).toLocaleString("en-GB", { maximumFractionDigits: 2 }) +
    " " +
    ["B", "KiB", "MiB", "GiB", "TiB"][i]
  );
}
const date = (v: number) =>
  v ? new Date(v).toLocaleDateString("en-GB") : "Unknown";
const colors = [
  "#bc1738",
  "#3d485c",
  "#83243c",
  "#55465e",
  "#824435",
  "#46444d",
  "#732238",
  "#40575a",
];
type Tile = { item: Item; x: number; y: number; w: number; h: number };
function split(items: Item[], x = 0, y = 0, w = 100, h = 100): Tile[] {
  if (!items.length) return [];
  if (items.length === 1) return [{ item: items[0], x, y, w, h }];
  const total = items.reduce((sum, n) => sum + n.size, 0);
  let n = 1,
    part = items[0].size;
  while (
    n < items.length - 1 &&
    Math.abs(part + items[n].size - total / 2) < Math.abs(part - total / 2)
  )
    part += items[n++].size;
  const v = part / total;
  return w * 2.7 > h
    ? [
        ...split(items.slice(0, n), x, y, w * v, h),
        ...split(items.slice(n), x + w * v, y, w * (1 - v), h),
      ]
    : [
        ...split(items.slice(0, n), x, y, w, h * v),
        ...split(items.slice(n), x, y + h * v, w, h * (1 - v)),
      ];
}
function MapView({
  rows,
  total,
  choose,
}: {
  rows: Item[];
  total: number;
  choose: (i: Item) => void;
}) {
  const [hover, H] = useState<Item>();
  const top = rows.filter((i) => i.size > 0).slice(0, 40);
  const rest = total - top.reduce((n, i) => n + i.size, 0);
  if (rest > 0)
    top.push({
      id: -1,
      name: "Other entries",
      path: "",
      count: 0,
      size: rest,
      dir: false,
      modified: 0,
    });
  if (!top.length) return null;
  return (
    <>
      <div className="spaceMap">
        {split(top).map(({ item: i, x, y, w, h }, n) => (
          <button
            key={i.id}
            style={{
              top: y + "%",
              left: x + "%",
              width: w + "%",
              height: h + "%",
              background: i.id < 0 ? "#292930" : colors[n % colors.length],
            }}
            aria-label={i.name + " " + space(i.size)}
            title={i.name + " · " + space(i.size)}
            onMouseEnter={() => H(i)}
            onMouseLeave={() => H(undefined)}
            onFocus={() => H(i)}
            onBlur={() => H(undefined)}
            onClick={() =>
              i.id < 0
                ? document.getElementById("spaceRows")?.scrollIntoView()
                : choose(i)
            }
          >
            {w > 7 && h > 8 && (
              <>
                <strong>{i.name}</strong>
                {h > 14 && <small>{space(i.size)}</small>}
              </>
            )}
          </button>
        ))}
      </div>
      <div className="mapHint">
        {hover
          ? hover.name +
            " · " +
            space(hover.size) +
            " · " +
            ((hover.size / total) * 100).toFixed(1) +
            "%"
          : "Select a folder to zoom in or a file to inspect it. Small entries are grouped."}
      </div>
    </>
  );
}
export function Storage({
  requested,
  consumed,
}: {
  requested?: string;
  consumed: () => void;
}) {
  const [drives, D] = useState<Drive[]>([]),
    [root, pick] = useState(""),
    [scan, S] = useState<Report>(),
    [progress, P] = useState<Progress>(),
    [busy, B] = useState(false),
    [stopping, stop] = useState(false),
    [error, E] = useState(""),
    [mode, M] = useState<Mode>("browse"),
    [folder, F] = useState(0),
    [ext, X] = useState<string | null>(null),
    [search, Q] = useState(""),
    [sort, O] = useState("size"),
    [asc, A] = useState(false),
    [page, V] = useState<Page>(),
    [loading, L] = useState(false),
    [target, T] = useState<Item>(),
    [offset, U] = useState(0);
  const dialog = useRef<HTMLDialogElement>(null),
    pivot = useRef<HTMLDivElement>(null),
    list = useRef<HTMLDivElement>(null);
  async function refresh() {
    try {
      const d = await invoke<Drive[]>("storage_drives");
      D(d);
      pick((current) =>
        d.some((item) =>
          current.toLowerCase().startsWith(item.root.toLowerCase()),
        )
          ? current
          : d[0]?.root || "",
      );
      if (!d.length) E("No accessible drives found.");
    } catch (e) {
      E(String(e));
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  const [byAccess, sortAccess] = useState(false);
  const ageKey = (i: Item) => (byAccess ? i.accessed || 0 : i.modified);
  const [quick, speed] = useState(true),
    [deleting, del] = useState(false);
  const [copies, duplicates] = useState<{
      groups: Item[][];
      checked: number;
      skipped: number;
      extra: number;
    }>(),
    [min, minimum] = useState(1048576),
    [hashing, hash] = useState(false),
    [shown, show] = useState(25);
  const more = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!more.current || !copies || shown >= copies.groups.length) return;
    const observer = new IntersectionObserver(
      ([e]) => {
        if (e.isIntersecting) show(shown + 25);
      },
      { rootMargin: "350px" },
    );
    observer.observe(more.current);
    return () => observer.disconnect();
  }, [shown, copies, mode, busy]);
  async function findCopies() {
    if (!scan) return;
    const progress = new Channel<Progress>();
    progress.onmessage = P;
    B(true);
    stop(false);
    E("");
    hash(true);
    duplicates(undefined);
    show(25);
    try {
      duplicates(
        await invoke("storage_duplicates", {
          quick,
          generation: scan.generation,
          folder,
          min,
          progress,
        }),
      );
    } catch (e) {
      E(String(e));
    } finally {
      B(false);
      P(undefined);
      hash(false);
      stop(false);
    }
  }
  function reset(id = 0, view: Mode = "browse", suffix: string | null = null) {
    duplicates(undefined);
    show(25);
    F(id);
    M(view);
    X(suffix);
    Q("");
    O("size");
    A(false);
    U(0);
    E("");
  }
  async function clearResults() {
    try {
      await invoke("storage_clear");
      reset();
      S(undefined);
      V(undefined);
      T(undefined);
      L(false);
    } catch (e) {
      E(String(e));
    }
  }
  async function chooseRoot() {
    try {
      const picked = await invoke<string | null>("storage_pick");
      if (picked) {
        pick(picked);
        E("");
      }
    } catch (e) {
      E(String(e));
    }
  }
  useEffect(() => {
    if (requested && !busy) {
      consumed();
      pick(requested);
      void start(requested);
    }
  }, [requested, busy]);
  async function start(selected = root) {
    B(true);
    stop(false);
    E("");
    P(undefined);
    const channel = new Channel<Progress>();
    channel.onmessage = P;
    try {
      const r = await invoke<Report>("storage_scan", {
        root: selected,
        progress: channel,
      });
      reset();
      S(r);
      await refresh();
    } catch (e) {
      E(String(e));
    } finally {
      B(false);
      P(undefined);
      stop(false);
    }
  }
  useEffect(() => {
    if (!scan) return;
    let valid = true;
    L(true);
    if (!offset) V(undefined);
    const timer = setTimeout(
      () => {
        invoke<Page>("storage_page", {
          request: {
            folder,
            mode: mode === "duplicates" ? "browse" : mode,
            query: search,
            sort,
            asc,
            extension: ext,
            generation: scan.generation,
            offset,
          },
        })
          .then((p) => {
            if (valid)
              V((old) =>
                offset && old ? { ...p, items: [...old.items, ...p.items] } : p,
              );
          })
          .catch((e) => {
            if (valid) E(String(e));
          })
          .finally(() => {
            if (valid) L(false);
          });
      },
      search && !offset ? 240 : 0,
    );
    return () => {
      valid = false;
      clearTimeout(timer);
    };
  }, [folder, mode, search, sort, asc, ext, scan, offset]);
  useEffect(() => {
    if (
      mode === "duplicates" ||
      !page ||
      !pivot.current ||
      loading ||
      page.items.length >= page.total
    )
      return;
    const observer = new IntersectionObserver(
      ([e]) => {
        if (e.isIntersecting) U(page.items.length);
      },
      { rootMargin: "350px" },
    );
    observer.observe(pivot.current);
    return () => observer.disconnect();
  }, [page, loading, busy, mode]);
  function choose(i: Item) {
    if (mode === "types") reset(folder, "files", i.name);
    else if (i.dir) reset(i.id);
    else {
      T(i);
      dialog.current?.showModal();
      return;
    }
    list.current?.scrollIntoView({ block: "start" });
  }
  async function reveal(id: number) {
    try {
      await invoke("storage_reveal", { generation: scan?.generation, id });
    } catch (e) {
      dialog.current?.close();
      E(String(e));
      list.current?.scrollIntoView();
    }
  }
  const current = page?.crumbs.at(-1);
  const [destination, toDrive] = useState(""),
    [operation, request] = useState(""),
    [working, work] = useState(false),
    [folderMessage, feedback] = useState("");
  const review = useRef<HTMLDialogElement>(null);
  const options = drives.filter(
    (d) =>
      current &&
      !current.path.toLowerCase().startsWith(d.root.toLowerCase()) &&
      d.free > current.size,
  );
  const drive =
    options.find((d) => d.root === destination)?.root ?? options[0]?.root ?? "";
  const destPath =
    drive + current?.path.split(String.fromCharCode(92)).filter(Boolean).at(-1);
  async function perform() {
    if (!current || !scan || working) return;
    work(true);
    feedback("");
    try {
      const message = await invoke<string>("folder_action", {
        generation: scan.generation,
        id: current.id,
        drive,
        action: operation,
      });
      review.current?.close();
      reset();
      S(undefined);
      V(undefined);
      T(undefined);
      E(message + " Scan again to refresh storage totals.");
      await refresh();
      list.current?.scrollIntoView();
    } catch (e) {
      feedback(String(e));
    } finally {
      work(false);
    }
  }
  const parent = page?.crumbs.at(-2);
  const available = drives
    .filter(
      (d) =>
        !scan?.root.toLowerCase().startsWith(d.root.toLowerCase()) &&
        d.free > (target?.size ?? 0),
    )
    .sort((a, b) => b.free - a.free);
  const previous = scan?.history[1];
  return (
    <div className="storage">
      <Removal active={deleting} />
      <ScanAnimation active={busy} />
      <section>
        <b>06 / DISK USAGE</b>
        <h1>
          Storage<span>.</span>
        </h1>
        <p>
          Find large files across local drives.
          <br />
          Read-only scan. Review duplicates separately.
        </p>
        <button
          className="scan"
          disabled={busy || !root}
          onClick={() => start()}
        >
          <ScanLine size={17} />
          {busy
            ? hashing
              ? "Comparing..."
              : "Scanning..."
            : root.length > 3
              ? "Scan folder"
              : "Scan " + root}
        </button>
      </section>
      <div className="rootPick">
        <button disabled={busy} onClick={chooseRoot}>
          <FolderOpen size={16} />
          Choose folder
        </button>
        <code>{root}</code>
        <button disabled={busy} onClick={refresh}>
          Refresh drives
        </button>
      </div>
      <div className="volumes">
        {drives.map((d) => (
          <button
            key={d.root}
            aria-pressed={root === d.root}
            disabled={busy}
            onClick={() => {
              pick(d.root);
              E("");
            }}
          >
            <strong>
              <HardDrive size={17} />
              {d.root.slice(0, 2)} {d.label}
            </strong>
            <div>
              <div
                style={{
                  width: 100 * (1 - d.free / d.total) + "%",
                  background: d.free / d.total < 0.1 ? "#ff3153" : "#aaaebd",
                }}
              />
            </div>
            <small>
              {space(d.free)} free of {space(d.total)}
            </small>
          </button>
        ))}
      </div>
      {scan && !busy && scan.root !== root && (
        <p>
          Ready to scan {root}. Results below still show {scan.root}.
        </p>
      )}
      {busy && (
        <div className="auto">
          <div>
            <strong>
              {num(progress?.files ?? 0)} files · {space(progress?.bytes ?? 0)}
            </strong>
            <code>{progress?.folder || "Preparing drive..."}</code>
          </div>
          <button
            disabled={stopping}
            onClick={() => {
              stop(true);
              invoke("storage_cancel").catch((e) => E(String(e)));
            }}
          >
            {stopping ? "Stopping..." : "Cancel scan"}
          </button>
        </div>
      )}
      <div ref={list} className="storageResults">
        {error && <p role="alert">{error}</p>}
        {scan && !busy && (
          <>
            <h3 className="scanTitle">
              <span>Scan of {scan.root}</span>
              <span>{space(scan.bytes)}</span>
              <button onClick={clearResults}>Clear results</button>
            </h3>
            <p>
              {num(scan.files)} files · {(scan.elapsed / 1000).toFixed(1)} s ·{" "}
              {num(scan.skipped)} skipped · {num(scan.links)} links or reparse
              points excluded
            </p>
            {scan.root.length === 3 && (
              <details className="trend">
                <summary>
                  <History size={15} /> Scan history{" "}
                  {previous &&
                    " · " +
                      (scan.bytes > previous.bytes
                        ? "+"
                        : scan.bytes < previous.bytes
                          ? "−"
                          : "") +
                      space(Math.abs(scan.bytes - previous.bytes)) +
                      " since previous scan"}
                </summary>
                <p>
                  Logical file sizes can differ from used disk space due to hard
                  links, compression and inaccessible folders. History is local
                  to this drive letter.
                </p>
                {scan.warning && <p>Could not save history.</p>}
                {scan.history.map((p) => (
                  <div key={p.time}>
                    {new Date(p.time).toLocaleString("en-GB")} ·{" "}
                    {space(p.bytes)} · {num(p.files)} files · {p.skipped}{" "}
                    skipped
                  </div>
                ))}
              </details>
            )}
            <div className="tweakNav">
              {(Object.keys(modes) as Mode[]).map((k) => (
                <button
                  key={k}
                  aria-pressed={mode === k}
                  onClick={() => reset(k === "downloads" ? 0 : folder, k)}
                >
                  {modes[k]}
                </button>
              ))}
            </div>
            <div className="bread">
              <button
                title="Up one folder"
                disabled={!parent}
                onClick={() => parent && reset(parent.id)}
              >
                <ArrowUp size={16} />
              </button>
              {page?.crumbs.map((i) => (
                <button key={i.id} onClick={() => reset(i.id)}>
                  {i.name}
                  <ChevronRight size={13} />
                </button>
              ))}
              {ext && (
                <button onClick={() => reset(folder, "types")}>{ext} ×</button>
              )}
            </div>
            {current && current.id === folder && current.path.length > 3 && (
              <article className="folderInfo">
                <strong>{current.path}</strong>
                <p>
                  {space(current.size)} · {num(current.count)} files{" "}
                  {current.modified > 0 &&
                    " · Modified " + date(current.modified)}{" "}
                  {current.accessed
                    ? " · Accessed " + date(current.accessed)
                    : ""}
                </p>
                <div className="tools">
                  <button onClick={() => reveal(current.id)}>
                    <FolderOpen size={17} /> Show in Explorer
                  </button>
                  <select
                    aria-label="Destination drive"
                    value={drive}
                    onChange={(e) => toDrive(e.target.value)}
                  >
                    {!options.length && (
                      <option value="">No suitable drive</option>
                    )}
                    {options.map((d) => (
                      <option key={d.root} value={d.root}>
                        {d.root} {d.label} · {space(d.free)} free
                      </option>
                    ))}
                  </select>
                  <button
                    disabled={!drive}
                    onClick={() => {
                      feedback("");
                      request("move");
                      review.current?.showModal();
                    }}
                  >
                    Move folder
                  </button>
                  <button
                    className="danger"
                    onClick={() => {
                      feedback("");
                      request("recycle");
                      review.current?.showModal();
                    }}
                  >
                    Recycle folder
                  </button>
                </div>
                <dialog
                  ref={review}
                  onCancel={(e) => {
                    if (working) e.preventDefault();
                  }}
                >
                  <h2>
                    {operation === "move"
                      ? "Move folder?"
                      : "Recycle entire folder?"}
                  </h2>
                  <strong>{current.path}</strong>
                  {operation === "move" && <p>Destination · {destPath}</p>}
                  <p>
                    This includes all contents, even files missing from the
                    scan. Apps and shortcuts using this path may stop working.
                  </p>
                  {folderMessage && <p role="alert">{folderMessage}</p>}
                  <Removal active={working && operation === "recycle"} />
                  <div className="row">
                    <button
                      disabled={working}
                      onClick={() => review.current?.close()}
                    >
                      Cancel
                    </button>
                    <button
                      className="scan"
                      disabled={working}
                      onClick={perform}
                    >
                      {working
                        ? "Working…"
                        : operation === "move"
                          ? "Confirm move"
                          : "Move to Recycle Bin"}
                    </button>
                  </div>
                </dialog>
              </article>
            )}
            {mode === "downloads" && (
              <p>
                Files in your Windows Downloads folder last modified over 90
                days ago. Check the drive containing Downloads.
              </p>
            )}
            {mode === "folders" && (
              <p>
                Nested folders overlap. Their sizes should not be added
                together.
              </p>
            )}
            {mode === "browse" &&
              page &&
              !search &&
              sort === "size" &&
              !asc && (
                <MapView
                  key={scan.generation + "-" + folder}
                  rows={page.items}
                  total={page.bytes}
                  choose={choose}
                />
              )}
            {mode === "developer" && (
              <p>
                Possible build outputs, environments and caches, grouped by the
                outermost matching folder name. Inspect contents first. These
                folders may contain local changes or work that cannot be
                rebuilt.
              </p>
            )}
            {mode === "duplicates" ? (
              <>
                <div className="plan">
                  <strong>Compare file contents</strong>
                  <p>
                    Quick checks up to three subfolder levels and 128 MiB per
                    file for about 12 seconds. Full searches all subfolders.
                    Both compare same-size files locally. Full BLAKE3 hashes
                    identify matches. Linked, unavailable and changed files are
                    skipped. A match does not mean a file is safe to remove.
                  </p>
                  <div className="dupeControls">
                    <select
                      aria-label="Scan depth"
                      value={quick ? "quick" : "full"}
                      onChange={(e) => {
                        speed(e.target.value === "quick");
                        duplicates(undefined);
                      }}
                    >
                      <option value="quick">Quick · limited results</option>
                      <option value="full">Full scan</option>
                    </select>
                    <select
                      aria-label="Minimum duplicate size"
                      value={min}
                      onChange={(e) => {
                        minimum(Number(e.target.value));
                        duplicates(undefined);
                      }}
                    >
                      <option value="1">All non-empty files</option>
                      <option value="1048576">At least 1 MiB</option>
                      <option value="10485760">At least 10 MiB</option>
                      <option value="104857600">At least 100 MiB</option>
                    </select>
                    <button
                      className="scan"
                      disabled={busy || !page}
                      onClick={findCopies}
                    >
                      Find duplicates
                    </button>
                  </div>
                </div>
                {copies && (
                  <>
                    <h3>
                      {num(copies.groups.length)} matching groups{" "}
                      <span>{space(copies.extra)} in extra copies</span>
                    </h3>
                    <p>
                      {num(copies.checked)} files compared ·{" "}
                      {num(copies.skipped)} skipped. Keep any copies required by
                      apps or backups.
                    </p>
                    <label>
                      Review by{" "}
                      <select
                        value={byAccess ? "access" : "modified"}
                        onChange={(e) =>
                          sortAccess(e.target.value === "access")
                        }
                      >
                        <option value="modified">Last modified</option>
                        <option value="access">Last access before scan</option>
                      </select>
                    </label>
                    {byAccess && (
                      <p>
                        Windows access times may be delayed or affected by
                        background apps.
                      </p>
                    )}
                    {copies.groups.slice(0, shown).map((group) => (
                      <details key={group[0].id} className="trend">
                        <summary>
                          {group.length} × {space(group[0].size)} ·{" "}
                          {group[0].name}
                        </summary>
                        {[...group]
                          .sort((a, b) => ageKey(a) - ageKey(b))
                          .map((i, index, ordered) => (
                            <div key={i.id}>
                              <small>
                                {byAccess ? "Accessed" : "Modified"}{" "}
                                {ageKey(i) ? date(ageKey(i)) : "Unknown"}
                              </small>
                              <button
                                className="copyFile"
                                key={i.id}
                                onClick={() => choose(i)}
                              >
                                <File size={16} />
                                {i.path}
                              </button>
                              {ageKey(i) > 0 &&
                                ageKey(i) <
                                  ageKey(ordered[ordered.length - 1]) && (
                                  <button
                                    disabled={deleting}
                                    onClick={async () => {
                                      const keep = ordered[ordered.length - 1];
                                      if (
                                        !window.confirm(
                                          "Recycle this older file?\n" +
                                            i.path +
                                            "\nKeep identical copy at\n" +
                                            keep.path,
                                        )
                                      )
                                        return;
                                      del(true);
                                      try {
                                        await invoke("recycle_copy", {
                                          generation: scan.generation,
                                          id: i.id,
                                          keep: keep.id,
                                        });
                                        duplicates({
                                          ...copies,
                                          extra: copies.extra - i.size,
                                          groups: copies.groups
                                            .map((g) =>
                                              g.filter((f) => f.id !== i.id),
                                            )
                                            .filter((g) => g.length > 1),
                                        });
                                        E(
                                          "Copy recycled. Rescan to update storage totals.",
                                        );
                                      } catch (e) {
                                        E(String(e));
                                      } finally {
                                        del(false);
                                      }
                                    }}
                                  >
                                    Recycle older copy
                                  </button>
                                )}
                            </div>
                          ))}
                      </details>
                    ))}
                    <div ref={more} />
                  </>
                )}
              </>
            ) : (
              <>
                <div className="tools" id="spaceRows">
                  <label className="search">
                    <Search size={16} />
                    <input
                      aria-label="Search storage"
                      placeholder={
                        mode === "browse"
                          ? "Filter this folder"
                          : "Filter names"
                      }
                      type="search"
                      value={search}
                      onChange={(e) => {
                        U(0);
                        Q(e.target.value);
                      }}
                    />
                  </label>
                  <select
                    aria-label="Storage sort"
                    value={sort}
                    onChange={(e) => {
                      U(0);
                      O(e.target.value);
                      A(e.target.value === "name");
                    }}
                  >
                    <option value="size">Size</option>
                    <option value="name">Name</option>
                    {mode !== "types" && <option value="date">Modified</option>}
                  </select>
                  <button
                    onClick={() => {
                      U(0);
                      A(!asc);
                    }}
                  >
                    {asc ? "Ascending" : "Descending"}
                  </button>
                  <small>
                    {page
                      ? num(page.total) +
                        " results" +
                        (mode === "folders" ? "" : " / " + space(page.bytes))
                      : "Reading..."}
                  </small>
                </div>
                {page?.items.map((i) => (
                  <div
                    className="spaceRow"
                    key={mode === "types" ? i.name : i.id}
                  >
                    <button className="spaceName" onClick={() => choose(i)}>
                      {i.dir ? <Folder size={17} /> : <File size={17} />}
                      <div>
                        <strong>{i.name}</strong>
                        <small>
                          {mode === "types"
                            ? num(i.count) + " files"
                            : mode !== "browse"
                              ? i.path
                              : i.dir
                                ? num(i.count) + " files"
                                : date(i.modified)}
                        </small>
                      </div>
                    </button>
                    <strong>{space(i.size)}</strong>
                    {mode !== "types" && (
                      <button
                        aria-label={"Show in Explorer " + i.name}
                        title="Show in Explorer"
                        onClick={() => reveal(i.id)}
                      >
                        <FolderOpen size={17} />
                      </button>
                    )}
                  </div>
                ))}
                {page?.total === 0 && <p>No matching entries.</p>}
                <div ref={pivot} />
                {loading && <p>Reading results...</p>}
              </>
            )}
          </>
        )}
      </div>
      <dialog ref={dialog}>
        <h2>{target?.name}</h2>
        <code>{target?.path}</code>
        <p>
          {space(target?.size ?? 0)} · Modified {date(target?.modified ?? 0)}
        </p>
        {available.length > 0 && (
          <p>
            {available[0].root} has {space(available[0].free)} free. Consider
            moving personal files there. Use the installer or launcher for
            applications and games.
          </p>
        )}
        <footer>
          <button onClick={() => dialog.current?.close()}>Close</button>
          <button
            className="danger"
            onClick={() => target && reveal(target.id)}
          >
            Show in Explorer
          </button>
        </footer>
      </dialog>
    </div>
  );
}
