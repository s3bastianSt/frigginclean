import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw, HardDrive, MemoryStick, Monitor } from "lucide-react";
import { size } from "./size";
import { ActivityGif } from "./Removal";

type Result = {
  ip: string;
  label: string;
  median: number | null;
  min: number | null;
  max: number | null;
  count: number;
};
const ms = (n: number | null) => (n === null ? "—" : n.toFixed(1) + " ms");
export function Benchmark({ disabled }: { disabled: boolean }) {
  const [rows, set] = useState<Result[]>(),
    [busy, lock] = useState(false),
    [error, fail] = useState(""),
    [stamp, time] = useState("");
  async function run() {
    lock(true);
    fail("");
    set(undefined);
    try {
      const results = await invoke<Result[]>("dns_benchmark");
      set(
        results.sort(
          (a, b) =>
            b.count - a.count ||
            (a.median ?? Infinity) - (b.median ?? Infinity),
        ),
      );
      time(new Date().toLocaleTimeString());
    } catch (e) {
      fail(String(e));
    } finally {
      lock(false);
    }
  }
  return (
    <article className="benchmark">
      <ActivityGif active={busy} kind="samurai" />
      <strong>DNS Benchmark</strong>
      <p>
        Compare your active IPv4 resolvers with Cloudflare, Google and Quad9.
        Each receives ten public domain lookups over plain DNS. Results reflect
        response time and availability.
      </p>
      <button className="scan" disabled={busy || disabled} onClick={run}>
        {busy ? "Measuring DNS…" : rows ? "Run again" : "Run benchmark"}
      </button>
      {error && <p role="alert">{error}</p>}
      {rows && (
        <div aria-live="polite">
          <p>
            {stamp} · Ranked by replies, then median time. Change providers in
            Tweaks → DNS.
          </p>
          {!rows.some((r) => r.label.toLowerCase().includes("current")) && (
            <p>No current IPv4 resolver was available for comparison.</p>
          )}
          {rows.map((r, i) => (
            <div className="row" key={r.ip}>
              <div>
                <strong>{r.label}</strong>
                {r.ip}
              </div>
              <div>
                <small>Median</small>
                <strong className={r.count === 10 && i === 0 ? "older" : ""}>
                  {ms(r.median)}
                </strong>
              </div>
              <div>
                <small>Fastest / slowest</small>
                <strong>
                  {ms(r.min)} / {ms(r.max)}
                </strong>
              </div>
              <div>
                <small>Replies</small>
                <strong
                  className={
                    r.count === 10 ? "older" : r.count ? "week" : "recent"
                  }
                >
                  {r.count}/10
                </strong>
              </div>
            </div>
          ))}
          {rows.some((r) => r.count < 10) && (
            <p>
              Some lookups failed. Your network may restrict direct DNS
              requests.
            </p>
          )}
        </div>
      )}
    </article>
  );
}
type Disk = {
  name: string;
  health: string;
  kind: string;
  bus: string;
  size: number;
  letters: string;
  temperature: number | null;
  hours: number | null;
  wear: number | null;
  readErrors: number | null;
  writeErrors: number | null;
};
type Health = {
  disks: Disk[];
  gpu: { name: string; driver: string }[];
  temps: { name: string; temp: string; load: string }[];
  ram: { slot: string; capacity: number; speed: number }[];
};
function Metrics({ items }: { items: Record<string, string | number | null> }) {
  return (
    <div className="netStats">
      {Object.entries(items).map(([key, v]) => (
        <div key={key}>
          {key}
          <strong>{v ?? "Unavailable"}</strong>
        </div>
      ))}
    </div>
  );
}
export function Hardware() {
  const [data, set] = useState<Health>(),
    [busy, lock] = useState(false),
    [error, fail] = useState(""),
    [stamp, time] = useState("");
  async function refresh() {
    lock(true);
    fail("");
    try {
      set(await invoke<Health>("health"));
      time(new Date().toLocaleTimeString());
    } catch (e) {
      fail(String(e));
    } finally {
      lock(false);
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  return (
    <div className="hardware">
      <section>
        <b>08　/　 HARDWARE</b>
        <h1>
          Health<span>.</span>
        </h1>
        <p>
          {stamp ? "Last reading · " + stamp : "Checking Windows hardware data"}
        </p>
        <button className="scan" disabled={busy} onClick={refresh}>
          <RefreshCw size={17} />
          {busy ? "Reading sensors…" : "Refresh"}
        </button>
      </section>
      {error && <p role="alert">{error}</p>}
      {data && (
        <>
          <h3>
            <HardDrive size={19} /> Physical drives
          </h3>
          <p>
            Windows reports overall drive health. Detailed counters may require
            administrator access or driver support.
          </p>
          {!data.disks.length && <p>Drive data unavailable.</p>}
          {data.disks.map((d, i) => (
            <article key={i}>
              <div className="row">
                <strong>
                  {d.letters}　{d.name}
                </strong>
                <strong
                  className={
                    d.health === "Healthy"
                      ? "older"
                      : d.health === "Warning"
                        ? "week"
                        : d.health === "Unhealthy"
                          ? "recent"
                          : ""
                  }
                >
                  {d.health || "Unknown"}
                </strong>
              </div>
              <Metrics
                items={{
                  Capacity: size(d.size),
                  Interface: [
                    d.bus,
                    d.kind === "Unspecified" ? "" : d.kind,
                  ].join(" "),
                  Temperature: d.temperature ? d.temperature + " °C" : null,
                  "Power-on hours": d.hours,
                  "Wear used": d.wear == null ? null : d.wear + "%",
                  "Uncorrected reads": d.readErrors,
                  "Uncorrected writes": d.writeErrors,
                }}
              />
            </article>
          ))}
          <h3>
            <Monitor size={19} /> Graphics
          </h3>
          {!data.gpu.length && <p>Graphics data unavailable.</p>}
          {data.gpu.map((g, i) => {
            const t = data.temps.find((t) => t.name === g.name);
            return (
              <article key={i}>
                <strong>{g.name}</strong>
                <Metrics
                  items={{
                    Driver: g.driver,
                    Temperature:
                      t && Number.isFinite(+t.temp)
                        ? Math.round(+t.temp) + " °C"
                        : null,
                    Load: t && Number.isFinite(+t.load) ? t.load + "%" : null,
                  }}
                />
              </article>
            );
          })}
          <h3>
            <MemoryStick size={19} /> Memory ·{" "}
            {size(data.ram.reduce((sum, r) => sum + r.capacity, 0))}
          </h3>
          {!data.ram.length && <p>Module data unavailable.</p>}
          {data.ram.map((r, i) => (
            <div className="row" key={i}>
              <strong>
                Module {i + 1} · {r.slot}
              </strong>
              {size(r.capacity)} ·{" "}
              {r.speed ? r.speed + " MT/s" : "Speed unavailable"}
            </div>
          ))}
        </>
      )}
    </div>
  );
}
