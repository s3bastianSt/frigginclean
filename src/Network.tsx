import { Benchmark } from "./Hardware";
import { NetworkAnimation } from "./Removal";
import { Hosts } from "./NetworkTools";
import { useState, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Activity, Network as Adapter, ShieldCheck } from "lucide-react";
type Key = "auto" | "rss";
type Card = {
  id: string;
  physical: boolean;
  name: string;
  model: string;
  speed: string;
  driver: string;
  mtu: number;
  dns: string;
  queues: number | null;
  rss: boolean | null;
  rx: number;
  tx: number;
  dropped: number;
};
type Report = {
  safe: boolean;
  uniform: boolean;
  auto: string;
  source: string;
  rss: string;
  coalescing: string;
  congestion: string;
  heuristics: string;
  cards: Card[];
  actions: Record<Key, "apply" | "restore" | null>;
};
const items = {
  auto: [
    "TCP receive window",
    "Normal",
    "Lets Windows adjust how much data can be received before acknowledgement.",
  ],
  rss: [
    "Receive-side scaling",
    "Enabled",
    "Distributes incoming traffic across processors on compatible adapters.",
  ],
};
export function Network() {
  const [ip, address] = useState("");
  const [data, set] = useState<Report>(),
    [before, save] = useState<Report>(),
    [busy, lock] = useState(false),
    [error, fail] = useState(""),
    [key, choose] = useState<Key>("auto");
  const dialog = useRef<HTMLDialogElement>(null);
  const [pending, task] = useState(""),
    [notice, tell] = useState(""),
    [card, pick] = useState<Card>();
  const [tests, record] = useState<
    Record<string, { target: string; samples: number[]; time: string }>
  >({});
  const confirmRestart = useRef<HTMLDialogElement>(null);
  async function ping(label: string, quiet = false) {
    if (!quiet) {
      task(label);
      record((prev) => {
        const next = { ...prev };
        delete next[label];
        return next;
      });
      lock(true);
      fail("");
      tell("");
    }
    try {
      const result = await invoke<{ target: string; samples: number[] }>(
        "network_ping",
        {
          local: label === "Gateway",
          target: label === "IP" ? ip.trim() : null,
        },
      );
      record((previous) => ({
        ...previous,
        [label]: { ...result, time: new Date().toLocaleTimeString() },
      }));
    } catch (e) {
      if (quiet) throw e;
      fail(String(e));
    } finally {
      if (!quiet) {
        lock(false);
        task("");
      }
    }
  }
  async function restart() {
    if (!card) return;
    confirmRestart.current?.close();
    task("Restarting " + card.name);
    lock(true);
    fail("");
    tell("");
    record({});
    let message = "";
    try {
      await invoke("restart_adapter", { id: card.id });
      message =
        card.name + " restarted. Link is up. Run a ping to check connectivity.";
    } catch (e) {
      message = String(e);
    }
    task("");
    await run(null);
    tell(message);
  }
  async function page(page: string) {
    try {
      await invoke("tweak_settings", { page });
    } catch (e) {
      if (page === "nethelp") return void (await pageFallback());
      fail(String(e));
    }
  }
  async function pageFallback() {
    await page("troubleshoot");
  }
  async function run(k: Key | null) {
    tell("");
    record({});
    task("Analyzing network…");
    lock(true);
    fail("");
    try {
      const result = await invoke<Report>("network", {
        key: k,
        undo: !!k && data?.actions[k] === "restore",
      });
      save(data);
      set(result);
      task("Measuring…");
      const results = await Promise.allSettled(
        ["Gateway", "Internet"].map((label) => ping(label, true)),
      );
      const rejected = results.find((r) => r.status === "rejected");
      if (rejected?.status === "rejected") fail(String(rejected.reason));
    } catch (e) {
      fail(String(e));
    } finally {
      lock(false);
      task("");
    }
  }
  return (
    <div className="network">
      <NetworkAnimation active={busy} />
      <section>
        <b>07　/　 NETWORK</b>
        <h1>
          NetOptimizer<span>.</span>
        </h1>
        <p>Analyze locally with six gateway and internet pings.</p>
        <button
          className="scan"
          data-idle={["Gateway", "Internet", "IP"].includes(pending)}
          disabled={busy}
          onClick={() => run(null)}
        >
          {busy &&
          pending !== "Gateway" &&
          pending !== "Internet" &&
          pending !== "IP"
            ? pending || "Checking Windows…"
            : data
              ? "Analyze again"
              : "Analyze network"}
          <Activity size={18} />
        </button>
      </section>
      <article>
        <strong>
          <Activity size={18} />
          Connection check
        </strong>
        <p>
          Six pings per test. Compare your IPv4 gateway with Cloudflare
          (1.1.1.1). Missing replies can also mean ICMP filtering.
        </p>
        <div className="netGrid pingGrid">
          {["Gateway", "Internet", "IP"].map((label) => {
            const test = tests[label],
              ok = test?.samples.filter((n) => n >= 0) ?? [];
            const mean = ok.length
              ? ok.reduce((a, b) => a + b, 0) / ok.length
              : Infinity;
            const [good, fair] = label === "Gateway" ? [10, 30] : [50, 100];
            const missed = (test?.samples.length ?? 0) - ok.length;
            const rating = !ok.length
              ? "No replies"
              : missed >= 2
                ? "Multiple misses"
                : mean > fair
                  ? "High latency"
                  : missed
                    ? "One missed reply"
                    : mean > good
                      ? "Elevated latency"
                      : "Good";
            const tone =
              !ok.length || missed >= 2 || mean > fair
                ? "poor"
                : missed || mean > good
                  ? "fair"
                  : "good";
            const avg = ok.length ? mean.toFixed(1) + " ms" : "—";
            return (
              <div
                className={label === "IP" ? "customPing" : "pingTile"}
                key={label}
              >
                {label === "IP" && <strong>Custom ping</strong>}
                {label === "IP" && (
                  <input
                    placeholder="google.de or IP address"
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !busy && ip.trim())
                        void ping("IP");
                    }}
                    aria-label="Ping address"
                    value={ip}
                    disabled={busy}
                    onChange={(e) => {
                      address(e.target.value);
                      record((prev) => {
                        const next = { ...prev };
                        delete next.IP;
                        return next;
                      });
                    }}
                  />
                )}
                <button
                  className="pingButton"
                  aria-busy={
                    pending === label ||
                    (pending === "Measuring…" && label !== "IP")
                  }
                  disabled={busy || (label === "IP" && !ip.trim())}
                  onClick={() => ping(label)}
                >
                  {label === "IP" ? "Ping host" : "Ping " + label}
                </button>
                {test && (
                  <div role="status" className="pingReading" data-tone={tone}>
                    <small>
                      {test.target} · {test.time}
                    </small>
                    <h2>{avg}</h2>
                    <strong className="pingRating">
                      {rating} · {ok.length}/{test.samples.length} replies
                    </strong>
                    <strong>
                      {test.samples.map((n) => (n < 0 ? "—" : n)).join("  /  ")}{" "}
                      ms
                    </strong>
                  </div>
                )}
              </div>
            );
          })}
        </div>
        <details>
          <summary>How we rate ping</summary>
          <p>
            With all six replies, green means up to 10 ms for the gateway or 50
            ms for the internet. Yellow extends to 30 ms or 100 ms respectively.
            Higher averages are red. One missing reply raises the rating to at
            least yellow, two or more to red. These are guidelines for this
            short test.
          </p>
        </details>
      </article>
      <Benchmark disabled={busy} />
      {notice && <article role="status">{notice}</article>}
      <dialog ref={confirmRestart}>
        <b>CONNECTION INTERRUPTION</b>
        <h2>Restart {card?.name}?</h2>
        <strong>{card?.model}</strong>
        <p>
          Windows will disable and re-enable this adapter. Calls, downloads,
          VPNs and remote sessions may disconnect. You may need to reconnect
          manually. Adapter settings are preserved.
        </p>
        <div className="row">
          <button autoFocus onClick={() => confirmRestart.current?.close()}>
            Cancel
          </button>
          <button className="scan" disabled={busy} onClick={restart}>
            Restart as admin
          </button>
        </div>
      </dialog>
      {error && <article role="alert">{error}</article>}
      {data && (
        <>
          <h3>
            <ShieldCheck size={19} />
            {!data.safe
              ? "Review only"
              : Object.values(data.actions).includes("apply")
                ? "Review available changes"
                : "No new changes recommended"}
          </h3>
          {!data.safe && (
            <p>
              Changes require a single active physical adapter, one matching
              IPv4 default route and no detected domain or TCP policy.
            </p>
          )}
          <div className="netGrid">
            {(["auto", "rss"] as Key[]).map((k) => {
              const action = data.actions[k],
                [title, target, why] = items[k];
              return (
                <article key={k}>
                  <strong>{title}</strong>
                  <h2>
                    {before && before[k] !== data[k] && (
                      <small>Previously {before[k]} → </small>
                    )}
                    {data[k] || "Unknown"}
                  </h2>
                  <p>{why}</p>
                  <small>
                    {k === "auto"
                      ? !data.uniform
                        ? "Mixed or incomplete TCP profiles · Review only"
                        : "Internet profile · " + data.source
                      : "Global setting · See adapter support below"}
                  </small>
                  {action ? (
                    <button
                      disabled={busy}
                      onClick={() => {
                        choose(k);
                        dialog.current?.showModal();
                      }}
                    >
                      {action === "restore"
                        ? "Restore Disabled"
                        : "Review change to " + target}{" "}
                      →
                    </button>
                  ) : (
                    data[k] !== target && (
                      <p>
                        Review only. Only disabled settings with verified
                        prerequisites qualify.
                      </p>
                    )
                  )}
                </article>
              );
            })}
          </div>
          <div className="netStats">
            <div>
              Congestion control<strong>{data.congestion || "Unknown"}</strong>
            </div>
            <div>
              Scaling heuristics<strong>{data.heuristics || "Unknown"}</strong>
            </div>
            <div>
              Receive coalescing<strong>{data.coalescing || "Unknown"}</strong>
            </div>
          </div>
          <h3>
            <Adapter size={19} /> Active adapters
          </h3>
          {!data.cards.length && <p>No active adapter detected.</p>}
          {data.cards.map((a) => (
            <article key={a.name}>
              <strong>
                {a.name} · {a.model}
              </strong>
              {a.physical && (
                <button
                  disabled={busy}
                  onClick={() => {
                    pick(a);
                    confirmRestart.current?.showModal();
                  }}
                >
                  {pending === "Restarting " + a.name
                    ? "Restarting…"
                    : "Restart adapter"}
                </button>
              )}
              <div className="netStats">
                {Object.entries({
                  "Link speed": a.speed,
                  "IPv4 MTU": a.mtu,
                  Driver: a.driver,
                  "Adapter RSS":
                    a.rss == null
                      ? "Not reported"
                      : a.rss
                        ? "Enabled"
                        : "Disabled",
                  "RSS queues": a.queues,
                  "Receive / send errors":
                    (a.rx ?? "—") + " / " + (a.tx ?? "—"),
                  "Receive discards": a.dropped,
                  "DNS servers": a.dns,
                }).map(([label, value]) => (
                  <div key={label}>
                    {label}
                    <strong>
                      {value == null || value === "" ? "—" : value}
                    </strong>
                  </div>
                ))}
              </div>
            </article>
          ))}
          <p>
            Link speed is local. Error counters are cumulative. Compare repeat
            scans under similar conditions.
          </p>
          <dialog ref={dialog}>
            <b>GLOBAL TCP SETTINGS</b>
            <h2>{items[key][0]}</h2>
            <strong>
              {data[key]} →{" "}
              {data.actions[key] === "restore" ? "Disabled" : items[key][1]}
            </strong>
            <p>
              {data.actions[key] === "restore"
                ? "Restore the saved setting and retire its backup."
                : "Save the current setting locally before applying."}{" "}
              This affects all connections. Skip this change on managed PCs,
              VPNs or intentionally customized networks.
            </p>
            <div className="row">
              <button onClick={() => dialog.current?.close()}>Cancel</button>
              <button
                className="scan"
                onClick={() => {
                  dialog.current?.close();
                  run(key);
                }}
              >
                Continue as admin
              </button>
            </div>
          </dialog>
        </>
      )}
      <Hosts />
      <h3>Windows shortcuts</h3>
      <div className="netLinks">
        <button
          disabled={busy}
          onClick={() =>
            invoke("network_tool", { tool: "flush" })
              .then(() => tell("DNS cache flushed."))
              .catch((e) => fail(String(e)))
          }
        >
          Flush DNS cache
        </button>
        <button onClick={() => page("dns")}>DNS settings ↗</button>
        <button
          onClick={() =>
            invoke("network_tool", { tool: "hosts" }).catch((e) =>
              fail(String(e)),
            )
          }
        >
          Open HOSTS in Notepad ↗
        </button>
        <button onClick={() => page("nethelp")}>
          Windows network diagnostics ↗
        </button>
        <button onClick={() => page("troubleshoot")}>
          Troubleshoot settings ↗
        </button>
        <button onClick={() => page("netstatus")}>Network settings ↗</button>
      </div>
    </div>
  );
}
