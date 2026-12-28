import { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
type Adapter = {
  name: string;
  id: string;
  dns4: string;
  automatic: boolean;
  physical: boolean;
  dnsReady: boolean;
};
const presets = [
  ["Cloudflare", "1.1.1.1,1.0.0.1"],
  ["Google", "8.8.8.8,8.8.4.4"],
  ["Quad9", "9.9.9.9,149.112.112.112"],
  ["Automatic", ""],
];
export function DNS() {
  const [info, set] = useState<{ safe: boolean; cards: Adapter[] }>(),
    [busy, lock] = useState(true),
    [message, notify] = useState(""),
    [index, select] = useState(-1);
  const dialog = useRef<HTMLDialogElement>(null);
  const a = info?.cards[0],
    [name, ips] = presets[index] ?? ["", ""];
  const current =
    index >= 0 && !!a && (ips ? !a.automatic && ips === a.dns4 : a.automatic);
  async function refresh(note = "") {
    lock(true);
    notify(note);
    try {
      set(await invoke("network", { key: null, undo: false }));
    } catch (e) {
      set(undefined);
      notify(note + " " + String(e));
    } finally {
      lock(false);
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  async function apply() {
    if (!a) return;
    dialog.current?.close();
    lock(true);
    notify("");
    let note = "";
    try {
      await invoke("dns_change", {
        id: a.id,
        preset: name.toLowerCase(),
        old: a.dns4,
        auto: a.automatic,
      });
      note = "Applied " + name + " on " + a.name + ".";
    } catch (e) {
      note = String(e);
    }
    await refresh(note);
  }
  return (
    <article className="dnsPanel">
      <div className="row">
        <strong>IPv4 DNS servers</strong>
        <button className="scan" disabled={busy} onClick={() => refresh()}>
          {busy ? "Checking Windows…" : "Refresh"}
        </button>
      </div>
      {message && <p role="status">{message}</p>}
      {info?.cards.map((c) => (
        <p key={c.id}>
          {c.name} · {c.automatic ? "Automatic" : "Manual"}
          <strong>{c.dns4?.split(",").join("  /  ") || "Unavailable"}</strong>
        </p>
      ))}
      {info && (!info.safe || !a?.dnsReady || !a.dns4) && (
        <p>
          Review only. Use one active physical connection with an IPv4 gateway
          on an unmanaged PC.
        </p>
      )}
      <div className="row">
        <select
          aria-label="DNS provider"
          value={index}
          disabled={busy}
          onChange={(event) => select(Number(event.target.value))}
        >
          <option value={-1} disabled>
            Choose a DNS provider
          </option>
          {presets.map(([label, values], i) => (
            <option key={label} value={i}>
              {label} · {values.split(",").join(" / ") || "Network default"}
            </option>
          ))}
        </select>
        <button
          disabled={
            busy ||
            index < 0 ||
            current ||
            !a?.dnsReady ||
            !a.dns4 ||
            !info?.safe
          }
          onClick={() => dialog.current?.showModal()}
        >
          {current ? "Current" : "Apply"}
        </button>
      </div>
      <dialog ref={dialog}>
        <h2>
          Use {name} on {a?.name}?
        </h2>
        <p>Current IPv4 DNS · {a?.dns4}</p>
        <p>New IPv4 DNS · {ips || "Automatic"}</p>
        <p>
          This replaces the current IPv4 settings. Save any custom addresses
          first. Your provider can see DNS requests. Private names may stop
          working. IPv6 stays as configured.
        </p>
        <div className="row">
          <button onClick={() => dialog.current?.close()}>Cancel</button>
          <button className="scan" onClick={apply}>
            Apply as admin
          </button>
        </div>
      </dialog>
    </article>
  );
}
export function Hosts() {
  const [rows, set] = useState<string[][]>(),
    [q, search] = useState(""),
    [error, fail] = useState("");
  async function load() {
    fail("");
    try {
      set(await invoke("host_entries"));
    } catch (e) {
      fail(String(e));
    }
  }
  const matches = rows?.filter((r) =>
    r.join(" ").toLowerCase().includes(q.trim().toLowerCase()),
  );
  return (
    <article>
      <div className="row">
        <strong>Local website rules · HOSTS</strong>
        <button onClick={load}>{rows ? "Refresh rules" : "Check rules"}</button>
      </div>
      <p>
        Windows can send a site to a different address before asking DNS. If a
        site will not load, search for its name below.
      </p>
      {error}
      {rows && (
        <>
          <input
            aria-label="Find a website"
            placeholder="Search name or address"
            value={q}
            onChange={(e) => search(e.target.value)}
          />
          <p>{matches?.length} matching entries · Showing up to 100</p>
          {matches?.slice(0, 100).map(([domain, ip], i) => (
            <div className="row" key={i}>
              <strong>{domain}</strong>
              {ip} ·{" "}
              {["0.0.0.0", "::", "::1"].includes(ip) || ip.startsWith("127.")
                ? "Local address or block"
                : "Redirect"}
            </div>
          ))}
        </>
      )}
    </article>
  );
}
