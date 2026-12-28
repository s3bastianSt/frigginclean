import { useEffect, useState, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw, Search, ExternalLink } from "lucide-react";
type Entry = {
  id: string;
  name: string;
  details: string;
  source: string;
  scope: string;
  enabled: boolean | null;
  editable: boolean;
};
export function Startup() {
  const [entries, setEntries] = useState<Entry[]>([]),
    [busy, setBusy] = useState(false),
    [message, notify] = useState(""),
    [query, search] = useState(""),
    [filter, setFilter] = useState("All entries");
  async function load(item?: Entry) {
    setBusy(true);
    notify("");
    try {
      const rows = await invoke<Entry[]>(
        item ? "startup_set" : "startup_list",
        item
          ? { id: item.id, details: item.details, enabled: !item.enabled }
          : {},
      );
      setEntries(rows);
      if (item)
        notify(
          item.name +
            (item.enabled ? " disabled" : " enabled") +
            " for the next sign-in.",
        );
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void load();
  }, []);
  const returning = useRef(false);
  useEffect(() => {
    const refresh = () => {
      if (returning.current) {
        returning.current = false;
        void load();
      }
    };
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);
  function settings() {
    returning.current = true;
    invoke("startup_settings").catch((e) => notify(String(e)));
  }
  const status = (a: Entry) =>
    a.enabled === null ? "Unknown" : a.enabled ? "Enabled" : "Disabled";
  const rows = entries.filter(
    (a) =>
      (filter === "All entries" ||
        filter === status(a) ||
        filter === (a.editable ? "Direct controls" : "Managed by Windows") ||
        filter === a.scope) &&
      [a.name, a.details, a.source]
        .join(" ")
        .toLowerCase()
        .includes(query.toLowerCase().trim()),
  );
  return (
    <div className="apps boot">
      <section>
        <b>02 / SIGN-IN</b>
        <h1>
          Startup<span>.</span>
        </h1>
        <p>
          Choose what starts at sign-in.
          <br />
          Running apps stay open.
        </p>
        <button className="scan" disabled={busy} onClick={() => load()}>
          <RefreshCw size={17} />
          {busy ? "Working..." : "Refresh list"}
        </button>
      </section>
      <div className="appStats">
        <div>
          <strong>{entries.filter((a) => a.enabled).length}</strong>Enabled
        </div>
        <div>
          <strong>{entries.filter((a) => a.enabled === false).length}</strong>
          Disabled
        </div>
        <button onClick={settings}>
          Windows Startup Apps <ExternalLink size={16} />
        </button>
      </div>
      <p className="appNote">
        Includes Run keys, Startup folders and packaged startup tasks. Changes
        take effect at your next sign-in.
      </p>
      <div className="tools">
        <label className="search">
          <Search size={16} />
          <input
            aria-label="Search startup"
            type="search"
            placeholder="Search name or command"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
        </label>
        <select
          aria-label="Filter startup"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        >
          {[
            "All entries",
            "Direct controls",
            "Managed by Windows",
            "Enabled",
            "Disabled",
            "Unknown",
            "Current user",
            "All users",
          ].map((s) => (
            <option key={s}>{s}</option>
          ))}
        </select>
        {message && <div role="status">{message}</div>}
      </div>
      {!busy && !rows.length && <p>No matching startup entries.</p>}
      {[true, false].map((editable) => {
        const group = rows.filter((a) => a.editable === editable);
        if (!group.length) return null;
        return (
          <div className="bootGroup" key={String(editable)}>
            <h3>
              {editable ? "Direct controls" : "Managed by Windows"}
              <span>{group.length}</span>
            </h3>
            {!editable && (
              <p>
                Open Windows Startup Apps to manage packaged apps and shared
                entries. Policy restrictions may apply.
              </p>
            )}
            {group.map((a) => (
              <div className="bootRow" key={a.id}>
                <details>
                  <summary>
                    {a.name}
                    <small>
                      {a.scope} &middot; {a.source}
                      {a.id.startsWith("package/") &&
                      entries.some((b) => b.name === a.name && b.id !== a.id)
                        ? " / " + a.id.split("/")[1].split("_")[0]
                        : ""}
                    </small>
                  </summary>
                  <code>{a.details}</code>
                </details>
                <span className={a.enabled ? "older" : "neutral"}>
                  {status(a)}
                </span>
                {a.editable ? (
                  <button
                    role="switch"
                    aria-label={a.name}
                    aria-checked={!!a.enabled}
                    disabled={busy}
                    onClick={() => load(a)}
                  />
                ) : (
                  <button className="shared" onClick={settings}>
                    Settings <ExternalLink size={14} />
                  </button>
                )}
              </div>
            ))}
          </div>
        );
      })}
    </div>
  );
}
