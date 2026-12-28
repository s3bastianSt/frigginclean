import { Removal as Loader } from "./Removal";
import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, RefreshCw, Search, ExternalLink } from "lucide-react";
import { size } from "./size";
type Entry = {
  id: string;
  steam_id?: number;
  drive: string;
  last: number | null;
  evidence: string;
  source: string;
  name: string;
  publisher: string;
  version: string;
  date: string;
  bytes: number | null;
  scope: string;
  location: string;
  method: string;
};
type Inventory = {
  items: Entry[];
  skipped: number;
  drives: string[];
  warnings: string[];
};
function date(a: Entry) {
  const value = a.date.replace(/^(\d{4})(\d\d)(\d\d)$/, "$1-$2-$3");
  if (!/^\d{4}-\d\d-\d\d$/.test(value)) return "";
  const d = new Date(value);
  return Number.isFinite(+d) && d.toISOString().startsWith(value) ? value : "";
}
const direct = (a: Entry) =>
  !!a.steam_id || ["Windows Installer", "App uninstaller"].includes(a.method);
const collator = new Intl.Collator("en", {
  numeric: true,
  sensitivity: "base",
});
function Removal({
  app,
  close,
  removed,
}: {
  app: Entry;
  close: () => void;
  removed: (id: string) => void;
}) {
  const [round, retry] = useState(0),
    [result, setResult] = useState("checking");
  useEffect(() => {
    let active = true,
      timer: number,
      count = 0;
    setResult("checking");
    const deadline = window.setTimeout(() => {
      active = false;
      clearTimeout(timer);
      setResult("Status check timed out. Refresh Apps or retry.");
    }, 65000);
    async function check() {
      try {
        const value = await invoke<string>("removal_status", { id: app.id });
        if (!active) return;
        if (value === "present" && ++count < 20) {
          timer = window.setTimeout(check, 3000);
          return;
        }
        clearTimeout(deadline);
        setResult(value);
        if (["removed", "unregistered"].includes(value)) removed(app.id);
      } catch (e) {
        clearTimeout(deadline);
        if (active) setResult(String(e));
      }
    }
    timer = window.setTimeout(check, round ? 100 : 2000);
    return () => {
      active = false;
      clearTimeout(deadline);
      clearTimeout(timer);
    };
  }, [round, app.id]);
  const text: Record<string, string> = {
    checking: app.steam_id
      ? "Request sent. Check Steam for a prompt. Verifying the library for up to one minute..."
      : "Uninstaller started. Checking Windows registration for up to one minute...",
    present: app.steam_id
      ? "Still listed in Steam. If no prompt appeared, open the Steam Library and choose Manage > Uninstall for this game."
      : "Still registered in Windows. Check the uninstaller and try again.",
    remaining:
      "Steam manifest is gone but the game folder remains. Check the folder before removing any files.",
    removed: "Steam manifest and game folder are both gone.",
    unregistered: "No longer registered in Windows. Some files may remain.",
  };
  return (
    <div className="removal" role="status">
      <Loader active={!app.steam_id && result === "checking"} />
      <div>
        <strong>{app.name}</strong>
        {text[result] || result}
      </div>
      {!["removed", "unregistered", "checking"].includes(result) && (
        <button onClick={() => retry(round + 1)}>Check again</button>
      )}
      <button aria-label="Dismiss status" onClick={close}>
        Dismiss
      </button>
    </div>
  );
}
export function Apps() {
  const [pending, track] = useState<Entry[]>([]);
  const [data, setData] = useState<Inventory>(),
    [busy, setBusy] = useState(false),
    [query, setQuery] = useState(""),
    [scope, setScope] = useState("All scopes"),
    [drive, setDrive] = useState("All drives"),
    [source, setSource] = useState("All sources"),
    [usage, setUsage] = useState("All activity"),
    [sort, setSort] = useState("Name"),
    [desc, setDesc] = useState(false),
    [target, setTarget] = useState<Entry>(),
    [message, notify] = useState(""),
    [limit, setLimit] = useState(40);
  const dialog = useRef<HTMLDialogElement>(null),
    pivot = useRef<HTMLDivElement>(null);
  async function refresh() {
    setBusy(true);
    notify("");
    try {
      setData(await invoke<Inventory>("inventory"));
      setLimit(40);
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  const rows = useMemo(() => {
    const cutoff = Date.now() - 90 * 86400000;
    const q = query.trim().toLowerCase();
    return (data?.items ?? [])
      .filter(
        (a) =>
          (scope === "All scopes" ||
            scope === a.scope ||
            (scope === "Direct uninstall" && direct(a))) &&
          (drive === "All drives" || drive === (a.drive || "Unknown drive")) &&
          (source === "All sources" || a.source === source) &&
          (usage === "All activity" ||
            (usage === "Unknown launch"
              ? !a.last
              : !!a.last &&
                (usage === "Last 90 days"
                  ? a.last >= cutoff
                  : a.last < cutoff))) &&
          [a.name, a.publisher, a.version, a.location || ""].some((s) =>
            s.toLowerCase().includes(q),
          ),
      )
      .sort((a, b) => {
        const key = (x: Entry) =>
          sort === "Last launch"
            ? x.last
            : sort === "Size"
              ? x.bytes
              : sort === "Date"
                ? date(x)
                : sort === "Publisher"
                  ? x.publisher
                  : x.name;
        const x = key(a),
          y = key(b);
        if (!x || !y)
          return Number(!x) - Number(!y) || collator.compare(a.name, b.name);
        return (
          (desc ? -1 : 1) *
            (typeof x === "number"
              ? x - Number(y)
              : collator.compare(x, String(y))) ||
          collator.compare(a.name, b.name)
        );
      });
  }, [data, query, scope, sort, desc, drive, source, usage]);
  useEffect(() => {
    if (!pivot.current || rows.length <= limit) return;
    const observer = new IntersectionObserver(
      ([e]) => {
        if (e.isIntersecting) setLimit(limit + 40);
      },
      { rootMargin: "400px" },
    );
    observer.observe(pivot.current);
    return () => observer.disconnect();
  }, [rows, limit]);
  const known = rows.filter((a) => a.bytes !== null);
  async function settings() {
    try {
      await invoke("settings");
    } catch (e) {
      notify(String(e));
    }
  }
  const [removing, mark] = useState(false);
  async function uninstall() {
    if (!target || busy) return;
    dialog.current?.close();
    mark(true);
    setBusy(true);
    try {
      await Promise.race([
        invoke("uninstall", { id: target.id }),
        new Promise((_, reject) =>
          setTimeout(
            () =>
              reject(
                "Launch unconfirmed. Check the uninstaller before retrying.",
              ),
            15000,
          ),
        ),
      ]);
      track((list) => [target, ...list.filter((a) => a.id !== target.id)]);
    } catch (e) {
      notify(String(e));
    } finally {
      dialog.current?.close();
      mark(false);
      setBusy(false);
    }
  }
  return (
    <div className="apps">
      <Loader active={removing} />
      <section>
        <b>03 / SOFTWARE</b>
        <h1>
          Apps<span>.</span>
        </h1>
        <p>
          Desktop apps, packages and games.
          <br />
          {data?.drives?.join("  /  ") || "Checking local drives..."}
        </p>
        <button className="scan" disabled={busy} onClick={refresh}>
          <RefreshCw size={17} />
          {busy ? "Working..." : "Refresh list"}
        </button>
      </section>
      <div className="appStats">
        <div>
          <strong>{rows.length} entries</strong> in this view
        </div>
        <div>
          <strong>
            {known.length
              ? size(known.reduce((n, a) => n + a.bytes!, 0))
              : "Unknown"}
          </strong>
          estimated for {known.length} entries
        </div>
        <button onClick={settings}>
          Windows Settings <ExternalLink size={16} />
        </button>
      </div>
      <div className="appNote">
        {rows.filter((a) => a.last).length} with recorded launches. Windows and
        Steam history may be incomplete. Unknown does not mean never used.
        <details>
          <summary>Scan coverage</summary>Registered software, packaged apps,
          Steam and Xbox libraries, Epic Games folders with local manifests, and
          matching executable names in common app folders on fixed drives.
          Folder matches are unverified and can overlap with installed apps.
          Drive letters may be inferred from app icons or uninstallers.
        </details>
        {data?.warnings?.map((w) => (
          <p key={w}>{w}</p>
        ))}
      </div>
      <div className="tools">
        <select
          aria-label="Drive"
          value={drive}
          onChange={(e) => setDrive(e.target.value)}
        >
          {["All drives", ...(data?.drives ?? []), "Unknown drive"].map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
        <select
          aria-label="Source"
          value={source}
          onChange={(e) => setSource(e.target.value)}
        >
          {[
            "All sources",
            "Registry",
            "Packaged",
            "Steam",
            "Xbox",
            "Epic Games",
            "Folder match",
          ].map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
        <select
          aria-label="Launch history"
          value={usage}
          onChange={(e) => setUsage(e.target.value)}
        >
          {[
            "All activity",
            "Last 90 days",
            "Over 90 days ago",
            "Unknown launch",
          ].map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
        <button
          onClick={() => {
            setScope("All scopes");
            setQuery("");
            setSource("All sources");
            setDrive("All drives");
            setUsage("All activity");
          }}
        >
          Reset filters
        </button>
        <div className="appBreak" />
        <label className="search">
          <Search size={16} />
          <input
            aria-label="Search apps"
            type="search"
            placeholder="App, publisher, path"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <select
          aria-label="Filter apps"
          value={scope}
          onChange={(e) => setScope(e.target.value)}
        >
          {["All scopes", "Current user", "All users", "Direct uninstall"].map(
            (v) => (
              <option key={v}>{v}</option>
            ),
          )}
        </select>
        <select
          aria-label="Sort apps"
          value={sort}
          onChange={(e) => {
            setSort(e.target.value);
            setDesc(["Size", "Date", "Last launch"].includes(e.target.value));
          }}
        >
          {["Name", "Publisher", "Size", "Date", "Last launch"].map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
        <button onClick={() => setDesc(!desc)}>
          {desc ? "Descending" : "Ascending"}
        </button>
        {message && <div role="status">{message}</div>}
        {pending.length > 0 && (
          <div className="pending">
            {pending.map((a) => (
              <Removal
                key={a.id}
                app={a}
                close={() => track((list) => list.filter((x) => x.id !== a.id))}
                removed={(id) =>
                  setData(
                    (d) =>
                      d && { ...d, items: d.items.filter((i) => i.id !== id) },
                  )
                }
              />
            ))}
          </div>
        )}
      </div>
      {data?.skipped ? (
        <p>{data.skipped} registry entries could not be read.</p>
      ) : null}
      {!busy && data && !rows.length && <p>No apps match these filters.</p>}
      {rows.slice(0, limit).map((a) => (
        <div key={a.id} className="program">
          <div className="appTitle">
            <details>
              <summary>
                {a.name}
                <small>
                  {a.drive || "?"} &middot; {a.source} &middot;{" "}
                  {a.publisher || "Unknown publisher"}
                </small>
              </summary>
              <dl>
                {[
                  ["Version", a.version],
                  [
                    "Last recorded launch",
                    a.last
                      ? new Date(a.last).toLocaleString("en-GB")
                      : "Unknown",
                  ],
                  ["Launch source", a.evidence],
                  ["Scope", a.scope],
                  ["Reported install date", date(a)],
                  ["Location", a.location],
                  ["Removal", a.method],
                ].map(([k, v]) => (
                  <div key={k}>
                    <dt>{k}</dt>
                    <dd>{v || "Unknown"}</dd>
                  </div>
                ))}
              </dl>
            </details>
            {a.location && (
              <button
                className="folderBtn"
                title={"Show in Explorer · " + a.location}
                aria-label="Show in Explorer"
                onClick={() =>
                  invoke("open_folder", { id: a.id }).catch((e) =>
                    notify(String(e)),
                  )
                }
              >
                <FolderOpen size={17} />
              </button>
            )}
          </div>
          <div>
            {a.bytes ? size(a.bytes) : "Unknown"}
            <small>Estimated size</small>
          </div>
          <div>
            {a.last ? new Date(a.last).toLocaleDateString("en-GB") : "Unknown"}
            <small>Last launch</small>
          </div>
          {direct(a) ? (
            <button
              disabled={busy || pending.some((i) => i.id === a.id)}
              onClick={() => {
                setTarget(a);
                dialog.current?.showModal();
              }}
            >
              Uninstall
            </button>
          ) : a.method === "Manual review" ? (
            <small>
              {a.source === "Epic Games" ? "Epic folder" : "Folder match"}
            </small>
          ) : a.method === "Restricted" ? (
            <small>Restricted</small>
          ) : (
            <button
              title="Find this app in Windows Settings to uninstall it"
              onClick={settings}
            >
              Settings <ExternalLink size={14} />
            </button>
          )}
        </div>
      ))}
      <div ref={pivot} />
      <dialog
        ref={dialog}
        onCancel={(e) => {
          if (busy) e.preventDefault();
        }}
      >
        <h2>Start uninstalling {target?.name}?</h2>
        {target?.steam_id ? (
          <>
            <p>
              Steam App ID {target.steam_id} &middot;{" "}
              {target.bytes ? size(target.bytes) : "Size unknown"}
            </p>
            <code>{target.location}</code>
            <p>
              Steam will handle removal. Review the game in Steam before
              confirming. Back up local saves and mods you want to keep.
            </p>
          </>
        ) : (
          <>
            <p>
              {target?.publisher || "Unknown publisher"} &middot;{" "}
              {target?.version || "Unknown version"} &middot; {target?.scope}
            </p>
            <p>
              {target?.method} may remove the app and its data immediately. Save
              your work first.
            </p>
          </>
        )}
        <footer>
          <button disabled={busy} onClick={() => dialog.current?.close()}>
            Cancel
          </button>
          <button className="danger" disabled={busy} onClick={uninstall}>
            {target?.steam_id ? "Continue in Steam" : "Start uninstaller"}
          </button>
        </footer>
      </dialog>
    </div>
  );
}
