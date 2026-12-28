import { useEffect, useState, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Search, RefreshCw, ExternalLink } from "lucide-react";
type Device = {
  id: string;
  name: string;
  class: string;
  manufacturer: string;
  provider: string;
  version: string;
  date: string;
  inf: string;
  code: number | null;
  switchable: boolean;
  radio: boolean;
  started: boolean;
  service: string;
  event: string | null;
  hardware: string[];
};
type Offer = {
  id: string;
  revision: number;
  license: string | null;
  title: string;
  model: string;
  hardware: string;
};
type Result = {
  partial: boolean;
  offers: Offer[];
};
function status(d: Device) {
  return d.code === null
    ? "Unknown"
    : d.code === 22
      ? "Disabled"
      : d.code === 0
        ? "No issue reported"
        : "Needs attention";
}
function explanation(code: number | null) {
  switch (code) {
    case 0:
      return "Windows reports no device problem.";
    case 10:
      return "Device cannot start.";
    case 22:
      return "Device is disabled.";
    case 28:
      return "Drivers are not installed.";
    case 31:
      return "Windows cannot load the required drivers.";
    case 43:
      return "Windows stopped the device after it reported a problem.";
    case null:
      return "Status unavailable.";
    default:
      return "See Device Manager for more information.";
  }
}
function driverDate(v: string) {
  const parts = v.split(/[\/-]/);
  if (parts[0].length === 4) return v;
  return parts.length === 3
    ? [parts[1], parts[0], parts[2]].map((n) => n.padStart(2, "0")).join("/")
    : v;
}
export function Drivers() {
  const [data, set] = useState<Device[]>([]),
    [busy, B] = useState(false),
    [checking, C] = useState(false),
    [problem, P] = useState(""),
    [error, E] = useState(""),
    [results, R] = useState<Result>(),
    [query, Q] = useState(""),
    [filter, F] = useState("All devices"),
    [group, G] = useState("All classes"),
    [time, T] = useState("");
  const [installing, setInstalling] = useState(false),
    [notice, N] = useState(""),
    [accepted, accept] = useState("");
  async function install(o: Offer) {
    setInstalling(true);
    N("");
    E("");
    try {
      const restart = await invoke<boolean>("install_driver", {
        id: o.id,
        revision: o.revision,
        accepted: !!o.license && accepted === o.id,
      });
      N(
        o.title +
          " installed. " +
          (restart
            ? "Restart Windows to finish."
            : "Windows reported no restart required.") +
          " Check again for remaining offers.",
      );
      R(undefined);
      await load();
    } catch (e) {
      E(String(e));
    } finally {
      setInstalling(false);
      accept("");
    }
  }
  async function load() {
    B(true);
    P("");
    try {
      set(await invoke<Device[]>("drivers"));
    } catch (e) {
      P(String(e));
    } finally {
      B(false);
    }
  }
  useEffect(() => {
    void load();
  }, []);
  async function check() {
    C(true);
    accept("");
    N("");
    E("");
    R(undefined);
    try {
      R(await invoke<Result>("driver_updates"));
      T(new Date().toLocaleString("en-GB"));
    } catch (e) {
      E(String(e));
    } finally {
      C(false);
    }
  }
  function settings(manager: boolean) {
    invoke("driver_settings", { manager }).catch((e) => P(String(e)));
  }
  const menu = useRef<HTMLDialogElement>(null);
  const [target, select] = useState<Device>(),
    [changing, change] = useState(false),
    [feedback, report] = useState("");
  function showMenu(d: Device, x: number, y: number) {
    if (!menu.current) return;
    select(d);
    menu.current.style.left = Math.max(6, Math.min(x, innerWidth - 345)) + "px";
    menu.current.style.top = Math.max(6, Math.min(y, innerHeight - 400)) + "px";
    menu.current.showModal();
  }
  function actions(d: Device) {
    return (
      <button
        className="more"
        aria-label={"Device actions for " + d.name}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          showMenu(d, r.left, r.bottom);
        }}
      >
        &bull;&bull;&bull;
      </button>
    );
  }
  async function toggle(d: Device) {
    if (changing || installing || !d.switchable) return;
    menu.current?.close();
    change(true);
    report("Waiting for administrator approval and device confirmation...");
    try {
      report(
        await invoke<string>("device_state", {
          id: d.id,
          enable: d.code === 22,
        }),
      );
    } catch (e) {
      report(String(e));
    } finally {
      await load();
      change(false);
    }
  }
  const radios = data
    .filter((d) => d.radio)
    .sort((a, b) => Number(b.started) - Number(a.started));
  const active = radios.find((d) => d.started);
  const blocked = radios.find((d) => d.code === 31);
  const conflict = active && blocked && blocked.event;
  const classes = [
    ...new Set(data.map((d) => d.class || "Unclassified")),
  ].sort();
  const rank = ["Needs attention", "Disabled", "Unknown", "No issue reported"];
  const rows = data
    .filter(
      (d) =>
        (group === "All classes" || group === (d.class || "Unclassified")) &&
        (filter === "All devices" || status(d) === filter) &&
        [
          d.name,
          d.id,
          d.provider,
          d.manufacturer,
          d.version,
          d.inf,
          d.class,
          ...d.hardware,
        ]
          .join(" ")
          .toLowerCase()
          .includes(query.trim().toLowerCase()),
    )
    .sort(
      (a, b) =>
        rank.indexOf(status(a)) - rank.indexOf(status(b)) ||
        a.name.localeCompare(b.name),
    );
  return (
    <div className="apps boot drivers">
      <dialog
        className="deviceMenu"
        ref={menu}
        onClick={(e) => {
          if (e.target === e.currentTarget) menu.current?.close();
        }}
      >
        {target && (
          <div>
            <strong>{target.name}</strong>
            <code>{target.id}</code>
            {target.switchable ? (
              <>
                <p>
                  {target.code === 22
                    ? "Enable this device for Windows. It may still report a driver problem."
                    : target.radio
                      ? "Disabling this adapter can disconnect Bluetooth keyboards, mice and audio. Have another way to control your PC."
                      : "Disabling this device can interrupt connected hardware, network or audio. The change persists after restart."}
                </p>
                <button
                  className="danger"
                  disabled={busy || installing || changing}
                  onClick={() => toggle(target)}
                >
                  {target.code === 22 ? "Enable device" : "Disable device"}
                </button>
              </>
            ) : (
              <p>
                Direct switching is unavailable for this device. Review it in
                Device Manager.
              </p>
            )}
            <button
              onClick={() => {
                menu.current?.close();
                settings(true);
              }}
            >
              Device Manager <ExternalLink size={15} />
            </button>
            <button onClick={() => menu.current?.close()}>Cancel</button>
          </div>
        )}
      </dialog>
      {feedback && (
        <div className="deviceFeedback" role="status">
          {feedback}
          {!changing && <button onClick={() => report("")}>Dismiss</button>}
        </div>
      )}
      <section>
        <b>04 / HARDWARE</b>
        <h1>
          Drivers<span>.</span>
        </h1>
        <p>
          Review connected devices.
          <br />
          Updates are never installed automatically.
        </p>
        <button className="scan" disabled={busy || changing} onClick={load}>
          <RefreshCw size={17} />
          {busy ? "Reading..." : "Refresh devices"}
        </button>
      </section>
      <div className="appStats">
        <div>
          <strong>{data.length}</strong>Present devices
        </div>
        <div>
          <strong>{data.filter((d) => status(d) === rank[0]).length}</strong>
          Needs attention
        </div>
        <button onClick={() => settings(true)}>
          Device Manager <ExternalLink size={16} />
        </button>
      </div>
      {radios.length > 0 && (
        <div className="radios">
          <h3>
            Bluetooth adapters <span>{radios.length}</span>
          </h3>
          {radios.map((d) => (
            <div
              key={d.id}
              className="radioLine"
              onContextMenu={(e) => {
                e.preventDefault();
                showMenu(d, e.clientX, e.clientY);
              }}
            >
              <div>
                <strong>{d.name}</strong>
                <small>{d.version || "Unknown version"}</small>
              </div>
              <span
                className={
                  d.started
                    ? "older"
                    : d.code === 22
                      ? "week"
                      : d.code
                        ? "recent"
                        : "neutral"
                }
              >
                {d.started
                  ? "Started"
                  : d.code === null
                    ? "Unknown"
                    : d.code === 0
                      ? "Not started"
                      : d.code === 22
                        ? "Disabled"
                        : "Code " + d.code}
              </span>
              {actions(d)}
            </div>
          ))}
          {blocked && (
            <div className="radioIssue">
              <strong>Code 31 &middot; {blocked.name}</strong>
              Windows could not load the driver for this adapter.
              {conflict && (
                <>
                  <p>
                    Likely adapter conflict. Windows reported that only one
                    Bluetooth adapter can be active. {active.name} is already
                    started.
                  </p>
                  <small>
                    System log &middot; BTHUSB &middot; Event 6 &middot;{" "}
                    {new Date(conflict).toLocaleString("en-GB")}
                  </small>
                  <p>
                    If Bluetooth works with {active.name}, you can keep using
                    it. To use the other adapter, review both devices in Device
                    Manager first.
                  </p>
                </>
              )}
            </div>
          )}
          <button
            onClick={() => {
              G("Bluetooth");
              F("All devices");
              Q("");
              document.querySelector(".drivers .tools")?.scrollIntoView();
            }}
          >
            Show Bluetooth devices
          </button>
        </div>
      )}
      <div className="auto">
        <div>
          <strong>Windows Update</strong>Check online for driver offers.
          Manufacturer releases may differ.
        </div>
        <button
          className="scan"
          disabled={checking || installing}
          onClick={check}
        >
          {checking ? "Checking..." : "Check for updates"}
        </button>
      </div>
      <div aria-live="polite">
        {notice && <p role="status">{notice}</p>}
        {installing && (
          <p role="status">
            Waiting for Windows approval, verification or installation. Keep
            FrigginClean open.
          </p>
        )}
        {problem && <p role="alert">{problem}</p>}
        {error && <p role="alert">{error}</p>}
        {results && (
          <div className="offers">
            <strong>
              {results.offers.length} driver offers &middot; {time}
            </strong>
            {results.partial && (
              <p>Windows returned incomplete results. Try again later.</p>
            )}
            {results.offers.map((o, i) => (
              <details key={i}>
                <summary>{o.title}</summary>
                <code>
                  {o.model} {o.hardware}
                </code>
                {data
                  .filter(
                    (d) =>
                      o.hardware &&
                      d.hardware.some(
                        (h) => h.toLowerCase() === o.hardware.toLowerCase(),
                      ),
                  )
                  .map((d) => (
                    <p key={d.id}>
                      Hardware ID match: {d.name} &middot;{" "}
                      {d.version || "Unknown version"}
                    </p>
                  ))}
                {o.license !== null && (
                  <>
                    <pre>
                      {o.license ||
                        "License text unavailable. Use Windows Update."}
                    </pre>
                    <label>
                      <input
                        disabled={installing || !o.license}
                        type="checkbox"
                        checked={accepted === o.id}
                        onChange={(e) => accept(e.target.checked ? o.id : "")}
                      />{" "}
                      I accept these license terms
                    </label>
                  </>
                )}
                <p>
                  Windows will ask for administrator approval and confirm the
                  exact driver before download. Save your work first.
                </p>
                <button
                  className="scan"
                  disabled={
                    changing ||
                    installing ||
                    results.partial ||
                    (o.license !== null && (!o.license || accepted !== o.id))
                  }
                  onClick={() => install(o)}
                >
                  {installing ? "Please wait..." : "Review & install"}
                </button>
              </details>
            ))}
          </div>
        )}
      </div>
      <button onClick={() => settings(false)}>
        Open optional updates <ExternalLink size={15} />
      </button>
      <div className="tools">
        <label className="search">
          <Search size={16} />
          <input
            aria-label="Search drivers"
            placeholder="Device, provider or hardware ID"
            type="search"
            value={query}
            onChange={(e) => Q(e.target.value)}
          />
        </label>
        <select
          aria-label="Device class"
          value={group}
          onChange={(e) => G(e.target.value)}
        >
          {["All classes", ...classes].map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
        <select
          aria-label="Device status"
          value={filter}
          onChange={(e) => F(e.target.value)}
        >
          {["All devices", ...rank].map((s) => (
            <option key={s}>{s}</option>
          ))}
        </select>
      </div>
      {!busy && !rows.length && !problem && <p>No matching devices.</p>}
      {rows.map((d) => (
        <div
          className="driverRow"
          key={d.id}
          onContextMenu={(e) => {
            e.preventDefault();
            showMenu(d, e.clientX, e.clientY);
          }}
        >
          <details>
            <summary>
              {d.name}
              <small>
                {d.class || "Unclassified"} &middot;{" "}
                {d.provider || "Unknown provider"}
              </small>
            </summary>
            <p>
              {explanation(d.code)} {d.code !== null && "(Code " + d.code + ")"}
            </p>
            {[
              ["Driver service", d.service],
              ["Manufacturer", d.manufacturer],
              ["INF file", d.inf],
              ["Instance ID", d.id],
              ["Hardware and compatible IDs", d.hardware.join("\n")],
            ].map(([label, v]) => (
              <div key={label}>
                <small>{label}</small>
                <code>{v || "Unknown"}</code>
              </div>
            ))}
          </details>
          <div>
            {d.version || "Unknown version"}
            <small>{driverDate(d.date) || "Unknown date"}</small>
          </div>
          <span
            className={
              d.code === 0
                ? "older"
                : d.code === 22
                  ? "week"
                  : d.code === null
                    ? "neutral"
                    : "recent"
            }
          >
            {status(d)}
            {d.code !== null && d.code !== 0 && <small>Code {d.code}</small>}
          </span>
          {actions(d)}
          {d.code !== null && d.code !== 0 && (
            <div className="diagnosis">
              {explanation(d.code)}{" "}
              {d.radio && d.code === 31 && conflict
                ? "Likely conflict with " +
                  active.name +
                  ". See Bluetooth adapters above."
                : ""}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
