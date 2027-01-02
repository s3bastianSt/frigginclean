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
  parts: {
    number: number;
    root: string | null;
    format: string | null;
    free: number | null;
    size: number;
    kind: string;
    label: string | null;
  }[];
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
  maintenance: string | null;
  disks: Disk[];
  gpu: { name: string; driver: string }[];
  temps: { name: string; temp: string; load: string }[];
  cpu: {
    model: string;
    cores: number;
    threads: number;
    l2: number;
    l3: number;
  }[];
  features?: string[];
  board: { maker: string; model: string; bios: string; date: string };
  ram: {
    maker: string;
    model: string;
    slot: string;
    capacity: number;
    speed: number;
  }[];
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
export function Hardware({ analyze }: { analyze: (root: string) => void }) {
  async function check(root: string) {
    if (
      !window.confirm(
        "Run an online NTFS check on " +
          root +
          "? Windows will ask for administrator approval and show the results in a separate window. No repair is requested.",
      )
    )
      return;
    try {
      await invoke("check_filesystem", { root });
    } catch (e) {
      fail(String(e));
    }
  }
  const [data, set] = useState<Health>(),
    [busy, lock] = useState(false),
    [error, fail] = useState(""),
    [stamp, time] = useState("");
  async function refresh() {
    lock(true);
    fail("");
    try {
      const result = await invoke<Health>("health");
      for (const disk of result.disks) {
        for (const part of disk.parts) {
          if (typeof part.root !== "string" || !/^[A-Z]:\\$/.test(part.root))
            part.root = null;
        }
      }
      set(result);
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
          <div className="healthNav">
            {["Processor", "Mainboard", "Drives", "Graphics", "Memory"].map(
              (label) => (
                <button
                  key={label}
                  onClick={() =>
                    document
                      .getElementById("health-" + label)
                      ?.scrollIntoView({ block: "start" })
                  }
                >
                  {label}
                </button>
              ),
            )}
          </div>
          <h3 id="health-Processor">Processor</h3>
          {!data.cpu.length && <p>Processor details unavailable.</p>}
          {data.cpu.map((cpu, i) => (
            <article key={i}>
              <strong>{cpu.model || "Unavailable"}</strong>
              <Metrics
                items={{
                  "Physical cores": cpu.cores || null,
                  Threads: cpu.threads || null,
                  "L2 cache": cpu.l2 ? size(cpu.l2 * 1024) : null,
                  "L3 cache": cpu.l3 ? size(cpu.l3 * 1024) : null,
                }}
              />
            </article>
          ))}
          <article>
            <strong>Supported instructions</strong>
            <p>{data.features?.join(" · ") || "Unavailable"}</p>
          </article>
          <h3 id="health-Mainboard">Mainboard & BIOS</h3>
          <article>
            <Metrics
              items={{
                Manufacturer: data.board.maker || null,
                Model: data.board.model || null,
                "BIOS version": data.board.bios || null,
                "BIOS date": data.board.date || null,
              }}
            />
          </article>
          <h3 id="health-Drives">
            <HardDrive size={19} /> Physical drives
          </h3>
          <p>
            Windows reports overall drive health. Detailed counters may require
            administrator access or driver support.
          </p>
          <details className="driveHelp">
            <summary>
              Windows drive maintenance ·{" "}
              {data.maintenance === "Ready" || data.maintenance === "Running"
                ? "Scheduled"
                : data.maintenance === "Disabled"
                  ? "Disabled"
                  : "Status unavailable"}
            </summary>
            <p>
              Windows normally runs maintenance weekly. It reorganizes
              fragmented files on hard drives and uses TRIM to tell SSDs which
              blocks are free. This status covers the Windows task. Individual
              drives may have different settings.
            </p>
            <p>
              A one-click boost cannot tell whether a drive is slow because of
              fragmentation, low space or hardware trouble. Repeating
              maintenance can add disk activity without improving performance.
              Check free space and drive health first.
            </p>
          </details>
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
                  Temperature:
                    d.temperature != null ? d.temperature + " °C" : null,
                  "Power-on hours": d.hours,
                  "Wear used": d.wear == null ? null : d.wear + "%",
                  "Uncorrected reads": d.readErrors,
                  "Uncorrected writes": d.writeErrors,
                }}
              />
              <details className="driveHelp">
                <summary>
                  Partitions · {d.parts.length || "Unavailable"}
                </summary>
                {d.parts.map((part) => (
                  <div key={part.number} className="row">
                    <div>
                      <strong>
                        {part.root || "Partition " + part.number} {part.label} ·{" "}
                        {part.format || part.kind}
                      </strong>
                      {part.free != null && part.size > 0 && (
                        <progress
                          aria-label="Space used"
                          max={part.size}
                          value={part.size - part.free}
                        />
                      )}
                      {size(part.size)}{" "}
                      {part.free != null && " · " + size(part.free) + " free"}
                    </div>
                    {part.root && (
                      <div className="tools">
                        <button onClick={() => analyze(part.root!)}>
                          Analyze storage
                        </button>
                        {part.format?.toUpperCase() === "NTFS" && (
                          <button onClick={() => check(part.root!)}>
                            Check file system
                          </button>
                        )}
                      </div>
                    )}
                  </div>
                ))}
              </details>
            </article>
          ))}
          <h3 id="health-Graphics">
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
          <h3 id="health-Memory">
            <MemoryStick size={19} /> Memory ·{" "}
            {size(data.ram.reduce((sum, r) => sum + r.capacity, 0))}
          </h3>
          {!data.ram.length && <p>Module data unavailable.</p>}
          {data.ram.map((r, i) => (
            <article key={i}>
              <strong>
                Module {i + 1} · {r.slot}
              </strong>
              <Metrics
                items={{
                  Manufacturer:
                    r.maker && r.maker.toLowerCase() !== "unknown"
                      ? r.maker
                      : null,
                  Model: r.model || null,
                  Capacity: size(r.capacity),
                  "Configured speed": r.speed ? r.speed + " MT/s" : null,
                }}
              />
            </article>
          ))}
        </>
      )}
    </div>
  );
}
