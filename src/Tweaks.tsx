import { DNS } from "./NetworkTools";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw, ExternalLink, History, Undo2 } from "lucide-react";

type Edit = { id: string; before: string; after: string };
type Batch = { time: number; changes: Edit[]; undo: number | null };
type View = {
  values: Record<string, string>;
  plans: Record<string, string>;
  history: Batch[];
  errors: string[];
};
const tabs = [
  "Recommended",
  "Performance",
  "Privacy & ads",
  "Advanced",
  "Recovery",
  "DNS",
];
const catalog = [
  [
    "locktips",
    "Hide lock screen tips",
    "Applies to this account where supported by Windows.",
    2,
  ],
  [
    "settingsTips",
    "Reduce Settings suggestions",
    "Applies to this account where supported by Windows.",
    2,
  ],
  [
    "welcome",
    "Skip the welcome experience",
    "Applies to this account where supported by Windows.",
    2,
  ],
  [
    "setup",
    "Hide finish-setup prompts",
    "Applies to this account where supported by Windows.",
    2,
  ],
  [
    "tailored",
    "Disable tailored experiences",
    "Applies to this account where supported by Windows.",
    2,
  ],
  [
    "startAds",
    "Reduce Start recommendations",
    "Applies to this account where supported by Windows.",
    2,
  ],
  [
    "extensions",
    "Show file extensions",
    "See the full names of known file types in Explorer.",
    0,
  ],
  [
    "widgets",
    "Hide Widgets",
    "Remove the Widgets button from the Windows 11 taskbar.",
    0,
  ],
  [
    "tips",
    "Reduce Windows tips",
    "Turn off suggestions from the Windows tips channel.",
    0,
  ],
  [
    "glass",
    "Disable transparency",
    "Use opaque surfaces in supported Windows interfaces.",
    1,
  ],
  [
    "animation",
    "Reduce window animations",
    "Skip the minimize and restore animation. Takes effect immediately.",
    1,
  ],
  [
    "taskbar",
    "Disable taskbar animations",
    "Reduce motion when opening and switching apps.",
    1,
  ],
  ["game", "Enable Game Mode", "Ask Windows to prioritize gameplay.", 1],
  [
    "capture",
    "Disable background recording",
    "Stop automatic game clip recording. Recent gameplay may no longer be available.",
    1,
  ],
  [
    "ads",
    "Disable advertising ID",
    "Limit app personalization using your Windows advertising ID. Re-enabling may create a new ID.",
    2,
  ],
  [
    "promos",
    "Hide Explorer promotions",
    "Hide sync provider notifications in File Explorer. You may miss cloud storage reminders.",
    2,
  ],
] as const;
const manual = [
  [
    "cleanup",
    "System drive cleanup",
    "Review temporary files in Windows Storage.",
  ],
  [
    "env",
    "Environment variables",
    "Choose Environment Variables to edit PATH.",
  ],
  [
    "delivery",
    "Delivery Optimization",
    "Limit bandwidth used by Windows Update downloads and uploads.",
  ],
  [
    "storage",
    "Storage Sense",
    "Review cleanup intervals, Downloads and Recycle Bin rules before enabling automatic removal.",
  ],
  [
    "background",
    "Background permissions",
    "Open an app's advanced options to limit background activity where supported.",
  ],
  [
    "index",
    "Search indexing",
    "Choose which folders Windows indexes. Exclusions can affect search results.",
  ],
  [
    "privacy",
    "Diagnostic data",
    "Review optional diagnostic data and feedback preferences.",
  ],
  [
    "startup",
    "OneDrive and startup apps",
    "Choose which apps launch at sign-in. Sync may not start automatically.",
  ],
  [
    "power",
    "Power and sleep",
    "Review screen and sleep timers for AC and battery power.",
  ],
  [
    "devices",
    "Device power management",
    "Check the Power Management tab in a device's properties, when available.",
  ],
  [
    "hibernate",
    "Hibernation and Fast Startup",
    "Review power button and shutdown options. Disabling hibernation also affects Fast Startup.",
  ],
];
const standard = [
  "381b4222-f694-41f0-9685-ff5bb260df2e",
  "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
  "a1841308-3541-4fab-bc81-f71556f20b4a",
];
const title = (id: string) =>
  id === "power" ? "Power plan" : (catalog.find((t) => t[0] === id)?.[1] ?? id);
const on = (id: string) => (id === "game" ? "1" : "0");
const stamp = (time: number) => new Date(time).toLocaleString("en-GB");
export function Tweaks() {
  const [data, setData] = useState<View>(),
    [tab, T] = useState(0),
    [busy, B] = useState(false),
    [draft, setDraft] = useState<Record<string, string>>({}),
    [message, M] = useState(""),
    [review, setReview] = useState<{ changes: Edit[]; undo: number | null }>({
      changes: [],
      undo: null,
    });
  const dialog = useRef<HTMLDialogElement>(null);
  const values = data?.values ?? {},
    plans = data?.plans ?? {};
  const pending = Object.entries(draft).map(([id, after]) => ({
    id,
    before: values[id],
    after,
  }));
  const label = (id: string, value: string) =>
    id === "power"
      ? (plans[value] ?? value ?? "Unknown")
      : value === "default"
        ? "Windows default"
        : !["0", "1"].includes(value)
          ? "Unavailable"
          : value === on(id)
            ? "On"
            : "Off";
  async function sync(changes: Edit[] = [], undo: number | null = null) {
    B(true);
    M("");
    try {
      const view = await invoke<View>("tweaks", { changes, undo });
      setData(view);
      setDraft({});
      if (changes.length)
        M(
          view.errors.length
            ? view.errors.join(" / ")
            : (undo ? "Settings restored." : "Changes saved.") +
                " Sign out and back in if Windows still shows the old settings.",
        );
    } catch (e) {
      M(String(e));
    } finally {
      B(false);
      dialog.current?.close();
    }
  }
  useEffect(() => {
    void sync();
  }, []);
  function stage(id: string, value: string) {
    const next = { ...draft };
    if (value === values[id]) delete next[id];
    else next[id] = value;
    setDraft(next);
    M("");
  }
  function preview(changes: Edit[], undo: number | null = null) {
    setReview({ changes, undo });
    dialog.current?.showModal();
  }
  function restore(b: Batch, changes: Edit[]) {
    preview(
      changes.map((c) => ({ id: c.id, before: c.after, after: c.before })),
      b.time,
    );
  }
  function open(page: string) {
    invoke("tweak_settings", { page }).catch((e) => M(String(e)));
  }
  const plan = draft.power ?? values.power;
  return (
    <div className="tweaks">
      <section>
        <b>05 / WINDOWS</b>
        <h1>
          Tweaks<span>.</span>
        </h1>
        <p>
          Choose changes. Review before applying.
          <br />
          Original preferences are saved locally.
        </p>
        <button
          className="scan"
          disabled={busy || !!pending.length}
          onClick={() => sync()}
        >
          <RefreshCw size={17} />
          {busy ? "Working..." : "Refresh settings"}
        </button>
      </section>
      <div className="tweakNav">
        {tabs.map((name, i) => (
          <button key={i} aria-pressed={tab === i} onClick={() => T(i)}>
            {i === 4 && <History size={15} />}
            {name}
          </button>
        ))}
      </div>
      <div className="tools">
        <strong>{pending.length} pending</strong>
        <button disabled={busy || !pending.length} onClick={() => setDraft({})}>
          Discard
        </button>
        <button
          className="scan"
          disabled={busy || !pending.length}
          onClick={() => preview(pending)}
        >
          Review &amp; apply
        </button>
        {message && <div role="status">{message}</div>}
      </div>
      {data && tab < 3 && (
        <>
          <p className="tweakHint">
            Switches describe each tweak. Windows default means no explicit
            preference was found. Some changes take effect after signing in
            again.
          </p>
          {tab === 1 && (
            <div className="plan">
              <strong>
                Power plan{" "}
                {values.power && !standard.includes(values.power) && (
                  <span>Custom</span>
                )}
              </strong>
              <p>
                Current plan &middot; {label("power", values.power)}. Higher
                performance can increase power use and heat.
              </p>
              <select
                aria-label="Power plan"
                disabled={busy || !plans[values.power]}
                value={plan}
                onChange={(e) => stage("power", e.target.value)}
              >
                {!plans[values.power] && (
                  <option value={values.power}>Unavailable</option>
                )}
                {Object.entries(plans).map(([id, name]) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </select>
            </div>
          )}
          {catalog
            .filter((t) => t[3] === tab)
            .map(([id, name, desc]) => {
              const current = values[id],
                checked = (draft[id] ?? current) === on(id);
              return (
                <div className="preference" key={id}>
                  <div>
                    <strong>{name}</strong>
                    <p>{desc}</p>
                    <small>
                      {label(id, current)}
                      {draft[id] && <span> &rarr; {label(id, draft[id])}</span>}
                    </small>
                  </div>
                  {draft[id] && (
                    <button
                      aria-label={"Reset " + name}
                      onClick={() => stage(id, current)}
                    >
                      <Undo2 size={16} />
                    </button>
                  )}
                  <button
                    role="switch"
                    aria-label={name}
                    aria-checked={checked}
                    disabled={busy || !["0", "1", "default"].includes(current)}
                    onClick={() =>
                      stage(
                        id,
                        checked
                          ? current === "default"
                            ? current
                            : on(id) === "1"
                              ? "0"
                              : "1"
                          : on(id),
                      )
                    }
                  />
                </div>
              );
            })}
        </>
      )}
      {tab === 5 && <DNS />}
      {tab === 3 && (
        <>
          <p>
            These controls open Windows. Changes made there are outside
            FrigginClean recovery.
          </p>
          {manual.map(([id, name, desc]) => (
            <div key={id} className="preference">
              <div>
                <strong>{name}</strong>
                <p>{desc}</p>
              </div>
              <button onClick={() => open(id)}>
                Open <ExternalLink size={16} />
              </button>
            </div>
          ))}
        </>
      )}
      {tab === 4 && data && (
        <>
          <p>
            Restore a saved preference or a batch. Only values matching the
            saved change can be restored. Discard or apply pending changes
            first.
          </p>
          {!data.history.length && (
            <div className="plan">
              Your first backup will appear here before settings are written.
            </div>
          )}
          {data.history.map((batch) => {
            const eligible = batch.changes.filter(
              (c) =>
                values[c.id] === c.after &&
                (c.id !== "power" || !!plans[c.before]),
            );
            return (
              <div className="backup" key={batch.time}>
                <h3>
                  {batch.undo ? "Restore" : "Backup"} &middot;{" "}
                  {stamp(batch.time)}
                  {!batch.undo && (
                    <button
                      disabled={busy || !eligible.length || !!pending.length}
                      onClick={() => restore(batch, eligible)}
                    >
                      Restore matching ({eligible.length})
                    </button>
                  )}
                </h3>
                {batch.changes.map((c) => (
                  <div key={c.id} className="preference">
                    <div>
                      <strong>{title(c.id)}</strong>
                      <small>
                        {label(c.id, c.before)} &rarr; {label(c.id, c.after)}
                      </small>
                    </div>
                    {!batch.undo &&
                      (eligible.includes(c) ? (
                        <button
                          disabled={busy || !!pending.length}
                          onClick={() => restore(batch, [c])}
                        >
                          Restore
                        </button>
                      ) : (
                        <small>Not current</small>
                      ))}
                  </div>
                ))}
              </div>
            );
          })}
        </>
      )}
      <dialog
        ref={dialog}
        onCancel={(e) => {
          if (busy) e.preventDefault();
        }}
      >
        <h2>{review.undo ? "Restore settings?" : "Apply selected changes?"}</h2>
        <div className="review">
          {review.changes.map((c) => (
            <div key={c.id} className="preference">
              <div>
                <strong>{title(c.id)}</strong>
                <small>
                  {label(c.id, c.before)} &rarr; {label(c.id, c.after)}
                </small>
              </div>
            </div>
          ))}
        </div>
        <p>
          FrigginClean saves the current preferences first. Recovery restores
          settings only. It cannot recover lost clips or a previous advertising
          ID.
        </p>
        <footer>
          <button disabled={busy} onClick={() => dialog.current?.close()}>
            Cancel
          </button>
          <button
            className="scan"
            disabled={busy}
            onClick={() => sync(review.changes, review.undo)}
          >
            {busy
              ? "Working..."
              : review.undo
                ? "Restore settings"
                : "Apply selected"}
          </button>
        </footer>
      </dialog>
    </div>
  );
}
