import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Cpu,
  HardDrive,
  MemoryStick,
  ScanLine,
  Trash2,
  SlidersHorizontal,
  ChevronRight,
} from "lucide-react";
import { size } from "./size";
import { ScanAnimation } from "./Removal";
import type { Report } from "./Results";
type Vitals = {
  memory: number;
  available: number;
  idle: number;
  ticks: number;
};
type Drive = { root: string; total: number; free: number };
type Machine = { cpu: string; os: string; system: string };
type Props = {
  active: boolean;
  go: (n: number) => void;
  scan: () => Promise<void>;
  busy: boolean;
  report?: Report;
};
function Meter({
  value,
  label,
  detail,
  icon,
}: {
  value?: number;
  label: string;
  detail: string;
  icon: React.ReactNode;
}) {
  const pct =
    value === undefined
      ? undefined
      : Math.max(0, Math.min(100, Math.round(value)));
  return (
    <article>
      <strong>
        {icon}
        {label}
      </strong>
      <h2>{pct === undefined ? "—" : pct + "%"}</h2>
      <div className="gauge">
        <div style={{ width: (pct ?? 0) + "%" }} />
      </div>
      <p>{detail}</p>
    </article>
  );
}
export function Dashboard({ active, go, scan, busy, report }: Props) {
  const [machine, info] = useState<Machine>(),
    [stats, set] = useState<Vitals>(),
    [cpu, load] = useState<number>(),
    [drives, volumes] = useState<Drive[]>([]),
    [checking, check] = useState(false),
    [time, stamp] = useState(""),
    [startup, starts] = useState<number>(),
    [devices, issues] = useState<number>(),
    [updates, apps] = useState<string[]>(),
    [looking, lookup] = useState(false);
  function disks() {
    invoke<Drive[]>("storage_drives")
      .then(volumes)
      .catch(() => volumes([]));
  }
  useEffect(() => {
    if (!active) return;
    let live = true,
      previous: Vitals | undefined,
      timer: number;
    invoke<Machine>("machine")
      .then(info)
      .catch(() => info(undefined));
    disks();
    async function poll() {
      if (!live) return;
      if (!document.hidden)
        try {
          const next = await invoke<Vitals>("vitals");
          if (!live) return;
          if (previous && next.ticks > previous.ticks)
            load(
              100 *
                (1 -
                  (next.idle - previous.idle) / (next.ticks - previous.ticks)),
            );
          previous = next;
          set(next);
        } catch {
          load(undefined);
          set(undefined);
        }
      if (live) timer = window.setTimeout(poll, 1000);
    }
    void poll();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [active]);
  async function quick() {
    check(true);
    disks();
    stamp("");
    starts(undefined);
    issues(undefined);
    if (!looking) {
      lookup(true);
      apps(undefined);
      void invoke<string[]>("available_updates")
        .then(apps)
        .catch(() => apps(undefined))
        .finally(() => lookup(false));
    }
    try {
      await Promise.allSettled([
        scan(),
        invoke<{ enabled: boolean | null }[]>("startup_list").then((items) =>
          starts(items.filter((i) => i.enabled).length),
        ),
        invoke<{ code: number | null }[]>("drivers").then((items) =>
          issues(
            items.filter(
              (i) => i.code !== null && i.code !== 0 && i.code !== 22,
            ).length,
          ),
        ),
      ]);
    } finally {
      stamp(new Date().toLocaleTimeString());
      check(false);
    }
  }
  const disk = drives.find(
    (d) =>
      machine?.system &&
      d.root.toLowerCase().startsWith(machine.system.toLowerCase()),
  );
  const candidates = report?.items.filter((i) => i.eligible);
  const disabled = busy || checking;
  return (
    <div className="dash">
      <ScanAnimation active={checking} />
      <section>
        <b>00　/　 DASHBOARD</b>
        <h1>
          Overview<span>.</span>
        </h1>
        <p>{machine?.os || "Windows"}</p>
        <div className="dashActions">
          <button className="scan" disabled={disabled} onClick={quick}>
            <ScanLine size={17} />
            {checking ? "Scanning…" : "Quick scan"}
          </button>
          <button disabled={disabled} onClick={() => go(0)}>
            <Trash2 size={16} />
            Clean
          </button>
          <button onClick={() => go(4)}>
            <SlidersHorizontal size={16} />
            Optimize
          </button>
        </div>
      </section>
      <div className="meters">
        <Meter
          icon={<Cpu />}
          label="CPU"
          value={cpu}
          detail={machine?.cpu || "Processor"}
        />
        <Meter
          icon={<MemoryStick />}
          label="Memory"
          value={stats ? 100 * (1 - stats.available / stats.memory) : undefined}
          detail={
            stats
              ? size(stats.memory - stats.available) +
                " / " +
                size(stats.memory)
              : "Reading memory"
          }
        />
        <button className="diskMeter" onClick={() => go(5)}>
          <Meter
            icon={<HardDrive />}
            label={"Storage " + (machine?.system || "")}
            value={disk?.total ? 100 * (1 - disk.free / disk.total) : undefined}
            detail={
              disk
                ? size(disk.free) + " free of " + size(disk.total)
                : "Open Storage"
            }
          />
        </button>
      </div>
      <h3>
        Recommendations <small>{time ? "LAST SCAN " + time : ""}</small>
      </h3>
      {!time ? (
        <p>
          {checking
            ? "Checking temporary files, startup and devices…"
            : "Quick scan checks temporary files, startup apps and devices. It also asks WinGet for available updates. Review results before making changes."}
        </p>
      ) : (
        <>
          {[
            [
              0,
              candidates
                ? size(candidates.reduce((n, i) => n + i.bytes, 0)) +
                  " in " +
                  candidates.length +
                  " eligible temporary files"
                : "Temp scan unavailable",
              "Temp Files",
            ],
            [
              1,
              startup === undefined
                ? "Startup check unavailable"
                : startup + " enabled startup entries",
              "Startup",
            ],
            [
              3,
              devices === undefined
                ? "Device check unavailable"
                : devices + " devices reporting problems",
              "Drivers",
            ],
          ].map(([n, text, label]) => (
            <button className="dashRow" key={n} onClick={() => go(Number(n))}>
              <small>{label}</small>
              {text}
              <ChevronRight size={16} />
            </button>
          ))}
          <details>
            <summary>
              {looking
                ? "Checking WinGet…"
                : updates
                  ? updates.length + " available application updates"
                  : "WinGet could not confirm an update count"}
            </summary>
            <p>Open the app or its installer to update it.</p>
            {updates?.map((row, i) => (
              <code key={i}>{row}</code>
            ))}
          </details>
        </>
      )}
    </div>
  );
}
