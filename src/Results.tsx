import { Removal } from "./Removal";
import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { size } from "./size";
type Item = {
  id: number;
  path: string;
  bytes: number;
  age_ms: number;
  eligible: boolean;
  blocked?: string;
  modified: number;
  created: number | null;
};
export type Report = { items: Item[]; generation: number; skipped: number };
const date = (t: number | null) =>
  t === null ? "Unavailable" : new Date(t).toLocaleString("en-GB");
const name = (i: Item) => i.path.split(/[\\/]/).pop()!;
const day = 86400000;
function ageBand(ms: number) {
  return ms <= day ? "recent" : ms <= 7 * day ? "week" : "older";
}
function Age({ ms }: { ms: number }) {
  const band = ageBand(ms);
  const value =
    ms < 60000
      ? "<1 min"
      : ms < 3600000
        ? Math.floor(ms / 60000) + " min"
        : ms <= day
          ? Math.floor(ms / 3600000) + " hr"
          : Math.floor(ms / day) +
            "d " +
            Math.floor((ms % day) / 3600000) +
            "h";
  return <span className={"badge " + band}>{value}</span>;
}
const labels = ["Name", "Folder path", "Size", "Age", "Created"];
const collator = new Intl.Collator("en", {
  numeric: true,
  sensitivity: "base",
});
export function Results({
  report,
  update,
  lock,
}: {
  report: Report;
  update: (r: Report) => void;
  lock: (v: boolean) => void;
}) {
  const [band, setBand] = useState("all");
  const filtered = useMemo(
    () =>
      band === "all"
        ? report.items
        : report.items.filter((i) => ageBand(i.age_ms) === band),
    [report, band],
  );
  const candidates = useMemo(
    () => filtered.filter((i) => i.eligible).map((i) => i.id),
    [filtered],
  );
  const [sort, S] = useState(2),
    [asc, A] = useState(false),
    [limit, L] = useState(50),
    [selected, P] = useState(() => new Set<number>(candidates)),
    [status, M] = useState(""),
    [busy, B] = useState(false);
  const [errors, setErrors] = useState<[number, string][]>([]);
  const anchor = useRef<number | null>(null);
  const pivot = useRef<HTMLDivElement>(null),
    dialog = useRef<HTMLDialogElement>(null);
  const rows = useMemo(
    () =>
      [...filtered].sort((a, b) => {
        const diff =
          sort === 0
            ? collator.compare(name(a), name(b))
            : sort === 1
              ? collator.compare(a.path, b.path)
              : sort === 2
                ? a.bytes - b.bytes
                : sort === 3
                  ? b.modified - a.modified
                  : (a.created ?? 0) - (b.created ?? 0);
        return (asc ? diff : -diff) || a.id - b.id;
      }),
    [filtered, sort, asc],
  );
  useEffect(() => {
    if (!pivot.current || limit >= rows.length) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) L(limit + 50);
      },
      { rootMargin: "400px" },
    );
    observer.observe(pivot.current);
    return () => observer.disconnect();
  }, [limit, rows]);
  const chosen = rows.filter((i) => selected.has(i.id));
  const [menu, setMenu] = useState<{ item: Item; x: number; y: number }>();
  const [single, setSingle] = useState<Item>();
  const pending = single ? [single] : chosen;
  function show(item: Item, x: number, y: number) {
    setMenu({
      item,
      x: Math.max(0, Math.min(x, innerWidth - 225)),
      y: Math.max(0, Math.min(y, innerHeight - 180)),
    });
  }
  useEffect(() => {
    const close = () => setMenu(undefined);
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("scroll", close);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("scroll", close);
      window.removeEventListener("keydown", key);
    };
  }, []);
  async function openFile(item: Item, reveal: boolean) {
    setMenu(undefined);
    try {
      await invoke("open_item", {
        id: item.id,
        generation: report.generation,
        reveal,
      });
    } catch (e) {
      window.alert(String(e));
    }
  }
  const summary =
    chosen.length +
    " selected · " +
    size(chosen.reduce((n, i) => n + i.bytes, 0));
  async function recycle() {
    dialog.current?.close();
    B(true);
    lock(true);
    try {
      const result = await invoke<{
        done: number[];
        failed: [number, string][];
      }>("recycle", {
        ids: pending.map((i) => i.id),
        generation: report.generation,
      });
      const done = new Set(result.done);
      setErrors(result.failed);
      update({ ...report, items: report.items.filter((i) => !done.has(i.id)) });
      P(new Set([...selected].filter((id) => !done.has(id))));
      M(
        done.size +
          " moved to the Recycle Bin. " +
          (result.failed.length
            ? result.failed.length + " failed. See details below."
            : ""),
      );
    } catch (error) {
      setErrors([]);
      M("Recycle request failed: " + String(error));
    } finally {
      lock(false);
      B(false);
      dialog.current?.close();
      requestAnimationFrame(() =>
        document
          .querySelector("[role=status]")
          ?.scrollIntoView({ block: "center" }),
      );
    }
  }
  return (
    <>
      <Removal active={busy} />
      <div className="auto">
        <div>
          <strong>Safe Delete &middot; {candidates.length} candidates</strong>
          Preselected files passed the delete access check and were both created
          and last modified over 45 days ago. Review before recycling.
        </div>
        <button
          disabled={!candidates.length}
          onClick={() => {
            anchor.current = null;
            P(new Set(candidates));
          }}
        >
          Select only these
        </button>
      </div>
      <div className="tools">
        <label>
          Age{" "}
          <select
            aria-label="Age group"
            value={band}
            onChange={(e) => {
              setBand(e.target.value);
              anchor.current = null;
              P(new Set());
              L(50);
            }}
          >
            <option value="all">All results</option>
            <option value="recent">Up to 24h</option>
            <option value="week">Over 24h to 7 days</option>
            <option value="older">Over 7 days</option>
          </select>
        </label>
        <label>
          Sort by{" "}
          <select value={sort} onChange={(e) => S(Number(e.target.value))}>
            {labels.map((v, i) => (
              <option value={i} key={v}>
                {v}
              </option>
            ))}
          </select>
        </label>
        <button onClick={() => A(!asc)}>
          {asc ? "↑ Ascending" : "↓ Descending"}
        </button>
        <button
          className="select-all"
          disabled={!rows.length}
          onClick={() => {
            anchor.current = null;
            P(new Set(rows.map((i) => i.id)));
          }}
        >
          Select all ({rows.length})
        </button>
        <small>{summary}</small>
        {selected.size > 0 && (
          <button
            onClick={() => {
              anchor.current = null;
              P(new Set());
            }}
          >
            Clear
          </button>
        )}
        <button
          className="danger"
          disabled={!selected.size}
          onClick={() => dialog.current?.showModal()}
        >
          Recycle
        </button>
      </div>
      {!rows.length && (
        <p>No files match this age group in the current scan.</p>
      )}
      <div role="status">{status}</div>
      {errors.length > 0 && (
        <div className="errors">
          {errors.map(([id, reason]) => (
            <div key={id}>
              <strong>{reason}</strong>
              <code>{report.items.find((i) => i.id === id)?.path}</code>
            </div>
          ))}
        </div>
      )}
      {rows.slice(0, limit).map((i, index) => (
        <div
          className="file"
          key={i.id}
          onContextMenu={(e) => {
            e.preventDefault();
            show(i, e.clientX, e.clientY);
          }}
        >
          <input
            type="checkbox"
            aria-label={"Select " + i.path}
            checked={selected.has(i.id)}
            onChange={(e) => {
              const next = new Set(selected);
              const from = (e.nativeEvent as MouseEvent).shiftKey
                ? rows.findIndex((row) => row.id === anchor.current)
                : -1;
              const start = from < 0 ? index : from;
              for (
                let n = Math.min(start, index);
                n <= Math.max(start, index);
                n++
              ) {
                if (e.currentTarget.checked) next.add(rows[n].id);
                else next.delete(rows[n].id);
              }
              if (from < 0) anchor.current = i.id;
              P(next);
            }}
          />
          <details>
            <summary>
              {name(i)}{" "}
              {i.blocked && <small className="blocked">{i.blocked}</small>}
              {!i.blocked && !i.eligible && i.age_ms > 45 * day && (
                <small>Created {date(i.created)}</small>
              )}
              {i.eligible && <small className="candidate">Over 45 days</small>}
            </summary>
            <code>{i.path}</code>
            <p>
              Created {date(i.created)}
              <br />
              Modified {date(i.modified)}
              <br />
              {i.bytes.toLocaleString("en-US")} bytes
            </p>
          </details>
          <div>
            <Age ms={i.age_ms} />
            <small>Last modified</small>
          </div>
          <strong>{size(i.bytes)}</strong>
          <button
            className="more"
            aria-label={"Actions for " + name(i)}
            onClick={(e) => {
              const box = e.currentTarget.getBoundingClientRect();
              show(i, box.left, box.bottom);
            }}
          >
            •••
          </button>
        </div>
      ))}
      <div ref={pivot} />
      {menu && (
        <div
          className="overlay"
          onClick={() => setMenu(undefined)}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu(undefined);
          }}
        >
          <div className="popup" style={{ left: menu.x, top: menu.y }}>
            <button
              autoFocus
              disabled={
                !/\.(txt|log|json|xml|csv|ini|md|tmp|conf|jpg|jpeg|png|gif|webp|bmp)$/i.test(
                  menu.item.path,
                )
              }
              onClick={() => openFile(menu.item, false)}
            >
              Open file
            </button>
            <button onClick={() => openFile(menu.item, true)}>
              Show in Explorer
            </button>
            <button
              onClick={() => {
                setSingle(menu.item);
                dialog.current?.showModal();
              }}
            >
              Move to Recycle Bin
            </button>
          </div>
        </div>
      )}
      <dialog
        onClose={() => setSingle(undefined)}
        ref={dialog}
        onCancel={(e) => {
          if (busy) e.preventDefault();
        }}
      >
        <h2>Move to Recycle Bin?</h2>
        <p>{single ? size(single.bytes) : summary}</p>
        {pending.some((i) => !i.eligible) && (
          <p className="week">
            Includes {pending.filter((i) => !i.eligible).length} file(s) outside
            the automatic selection.
          </p>
        )}
        <div className="review">
          {pending.map((i) => (
            <p key={i.id}>
              <Age ms={i.age_ms} /> {i.path} · {size(i.bytes)}
            </p>
          ))}
        </div>
        <p>
          Check these paths before continuing. Older files may still be needed.
        </p>
        <footer>
          <button disabled={busy} onClick={() => dialog.current?.close()}>
            Cancel
          </button>
          <button className="scan" disabled={busy} onClick={recycle}>
            {busy ? "Moving…" : "Move to Recycle Bin"}
          </button>
        </footer>
      </dialog>
    </>
  );
}
