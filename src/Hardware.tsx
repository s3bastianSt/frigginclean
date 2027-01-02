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
  device: string;
  reason: "denied" | "failed" | "missing" | "available";
  largestFree: number | null;
  parts: {
    number: number;
    hidden: boolean;
    gpt: string;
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
  l1: number | null;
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
  async function retry() {
    lock(true);
    fail("");
    try {
      const rows = await invoke<Disk[]>("retry_counters");
      set(
        (previous) =>
          previous && {
            ...previous,
            disks: previous.disks.map((d) => {
              const row = rows.find(
                (r) =>
                  r.device === d.device &&
                  r.name === d.name &&
                  r.size === d.size,
              );
              if (!row) return d;
              const {
                temperature,
                wear,
                hours,
                readErrors,
                writeErrors,
                reason,
              } = row;
              return {
                ...d,
                temperature,
                wear,
                hours,
                readErrors,
                writeErrors,
                reason,
              };
            }),
          },
      );
      setRetried(true);
    } catch (e) {
      fail(String(e));
    } finally {
      lock(false);
    }
  }
  const [retried, setRetried] = useState(false);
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
      setRetried(false);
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
                  "L1 cache": data.l1 ? size(data.l1 * 1024) : null,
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
          {data.disks.some((d) => d.reason === "denied") && (
            <div className="row">
              <p>
                {retried
                  ? "Windows still denied access to some counters."
                  : "Windows denied access to drive counters. Retry the read-only check for all drives with administrator approval."}
              </p>
              <button disabled={busy} onClick={retry}>
                {busy ? "Checking…" : "Retry as administrator"}
              </button>
            </div>
          )}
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
              {d.parts.map((part) =>
                part.root &&
                part.free != null &&
                part.size > 0 &&
                part.free / part.size < 0.1 ? (
                  <div className="row" key={part.number}>
                    <strong className="week">
                      {part.root} · {size(part.free)} free (
                      {((100 * part.free) / part.size).toFixed(1)}%)
                    </strong>
                    <button onClick={() => analyze(part.root!)}>
                      Analyze storage
                    </button>
                  </div>
                ) : null,
              )}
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
              {d.reason === "denied" ? (
                <p>
                  Access denied · Temperature, wear, hours and error counts
                  unavailable.
                </p>
              ) : d.reason === "failed" ? (
                <p>
                  Windows could not read reliability counters for this drive.
                </p>
              ) : d.reason === "missing" ||
                [
                  d.temperature,
                  d.wear,
                  d.hours,
                  d.readErrors,
                  d.writeErrors,
                ].some((x) => x == null) ? (
                <p>
                  Windows or the drive controller did not report all counters.
                  Missing readings show as Unavailable.
                </p>
              ) : null}
              <details className="driveHelp">
                <summary>
                  Partitions · {d.parts.length || "Unavailable"}
                </summary>
                {d.largestFree != null && (
                  <p>Largest unallocated block · {size(d.largestFree)}</p>
                )}
                {d.parts.map((part) => (
                  <div key={part.number} className="row partitionRow">
                    <div>
                      <strong>
                        {part.root || "Partition " + part.number} {part.label} ·{" "}
                        {part.kind === "Unknown"
                          ? +(part.size / 1073741824).toFixed(2) + " GiB"
                          : part.format || part.kind}
                        {part.hidden && " · Hidden"}
                      </strong>
                      {part.free != null && part.size > 0 && (
                        <progress
                          aria-label="Space used"
                          max={part.size}
                          value={part.size - part.free}
                        />
                      )}
                      {part.kind !== "Unknown" && size(part.size)}{" "}
                      {part.free != null && " · " + size(part.free) + " free"}
                    </div>
                    {part.kind === "Unknown" && (
                      <p>
                        Windows doesn’t recognize this partition type.
                        {!part.root && !part.format
                          ? " No drive letter or file system reported."
                          : !part.format
                            ? " No file system reported."
                            : " " + part.format}
                      </p>
                    )}
                    {part.gpt && (
                      <details>
                        <summary>Details</summary>
                        <code>GPT type · {part.gpt}</code>
                        <button
                          onClick={async (e) => {
                            const button = e.currentTarget;
                            try {
                              await navigator.clipboard.writeText(part.gpt);
                              button.textContent = "Copied";
                            } catch {
                              button.textContent =
                                "Select and copy the ID manually";
                            }
                          }}
                        >
                          Copy GPT type
                        </button>
                      </details>
                    )}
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
          {!!data.ram.length && (
            <div className="memoryCompare">
              <table>
                <thead>
                  <tr>
                    <th>Module</th>
                    {data.ram.map((r, i) => (
                      <th key={i}>
                        {i + 1} · {r.slot}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {(["maker", "model", "capacity", "speed"] as const).map(
                    (field, index) => {
                      const values = data.ram.map((r) => r[field]);
                      const known = values.filter(
                        (v) => v && String(v).toLowerCase() !== "unknown",
                      );
                      const different = new Set(known).size > 1;
                      return (
                        <tr key={field}>
                          <th>
                            {
                              [
                                "Manufacturer",
                                "Model",
                                "Capacity",
                                "Configured speed",
                              ][index]
                            }
                            {different && <small>Different</small>}
                          </th>
                          {values.map((v, i) => (
                            <td
                              key={i}
                              className={
                                different && known.includes(v) ? "week" : ""
                              }
                            >
                              {!known.includes(v)
                                ? "Unavailable"
                                : field === "capacity"
                                  ? size(Number(v))
                                  : field === "speed"
                                    ? v + " MT/s"
                                    : v}
                            </td>
                          ))}
                        </tr>
                      );
                    },
                  )}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </div>
  );
}
