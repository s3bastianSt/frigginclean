import { Releases } from "./Releases";
import { Hardware } from "./Hardware";
import { Dashboard } from "./Dashboard";
import { ScanAnimation } from "./Removal";
import { Network } from "./Network";
import { Storage } from "./Storage";
import { Tweaks } from "./Tweaks";
import { Drivers } from "./Drivers";
import { Startup } from "./Startup";
import { Apps } from "./Apps";
import { useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { ScanLine, ShieldCheck, ChevronRight, FolderClock } from "lucide-react";
import "./style.css";

import { Results, type Report } from "./Results";
import { size } from "./size";
const tabs = [
  "Temp Files",
  "Startup",
  "Apps",
  "Drivers",
  "Tweaks",
  "Storage",
  "NetOptimizer",
  "Hardware",
];
function App() {
  const [source, scope] = useState("temp");
  const [network, showNetwork] = useState(false);
  const [driveRequest, requestDrive] = useState<string>();
  const [stored, showStorage] = useState(false);
  const [tweaked, showTweaks] = useState(false);
  const [visited, visit] = useState(false);
  const [tab, T] = useState(-1),
    [days, D] = useState(0),
    [busy, B] = useState(false),
    [report, R] = useState<Report>(),
    [error, E] = useState(false),
    [moving, lock] = useState(false);
  function go(i: number) {
    if (i === 6) showNetwork(true);
    if (i === 5) showStorage(true);
    if (i === 4) showTweaks(true);
    if (i === 3) visit(true);
    T(i);
  }
  async function run(quick = false) {
    if (quick) {
      scope("temp");
      D(0);
    }
    B(true);
    E(false);
    R(undefined);

    try {
      R(
        await invoke<Report>(
          "scan",
          quick ? { days: 0, source: "temp" } : { days, source },
        ),
      );
    } catch {
      E(true);
    } finally {
      B(false);
    }
  }
  return (
    <main>
      <header>
        <img
          className="brand"
          src="/frigginclean-logo.png"
          alt="FrigginClean"
        />
        <button
          className="coffee"
          onClick={() =>
            invoke("tweak_settings", { page: "coffee" }).catch((e) =>
              alert(String(e)),
            )
          }
        >
          <svg
            width="40"
            height="38"
            viewBox="0 0 44 40"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.9"
            strokeLinecap="round"
          >
            <path d="M5 15Q17 12 32 15Q31 34 19 32Q7 34 5 15M6 17Q18 20 31 16M32 17C44 11 41 28 30 26M3 34Q18 39 38 33M9 35L29 36" />
            <g>
              <path d="M13 11C18 7 9 7 14 3M21 11Q24 9 21 6T22 2M27 10L28 6" />
            </g>
          </svg>
          Buy me a coffee
        </button>
        <Releases />
      </header>
      <nav>
        <button aria-pressed={tab === -1} onClick={() => go(-1)}>
          Dashboard
        </button>
        {tabs.map((name, i) => (
          <button key={name} aria-pressed={tab === i} onClick={() => go(i)}>
            {name}
          </button>
        ))}
      </nav>
      <div hidden={tab !== -1}>
        <Dashboard
          active={tab === -1}
          go={go}
          scan={() => run(true)}
          busy={busy || moving}
          report={source === "temp" && days === 0 ? report : undefined}
        />
      </div>
      {visited && (
        <div hidden={tab !== 3}>
          <Drivers />
        </div>
      )}
      {tweaked && (
        <div hidden={tab !== 4}>
          <Tweaks />
        </div>
      )}
      {network && (
        <div hidden={tab !== 6}>
          <Network />
        </div>
      )}{" "}
      {stored && (
        <div hidden={tab !== 5}>
          <Storage
            requested={driveRequest}
            consumed={() => requestDrive(undefined)}
          />
        </div>
      )}
      {tab === 7 ? (
        <Hardware
          analyze={(root) => {
            requestDrive(root);
            go(5);
          }}
        />
      ) : tab === 1 ? (
        <Startup />
      ) : tab === 2 ? (
        <Apps />
      ) : tab !== 0 ? null : (
        <>
          <ScanAnimation active={busy} />
          <section>
            <b>01　/　 STORAGE</b>
            <h1>
              Temp Files<span>.</span>
            </h1>
            <p>
              {source === "temp"
                ? "Find files in your temporary folder"
                : "Close the browser before clearing its web cache."}
              <br />
              {days
                ? "last modified at least " + days + " days ago."
                : "color-coded by time since last modification."}
            </p>
            <button
              className="scan"
              disabled={busy || moving}
              onClick={() => run()}
            >
              <ScanLine size={19} />
              {busy ? "Scanning…" : report ? "Scan again" : "Scan files"}
              <ChevronRight size={17} />
            </button>
          </section>
          <div className="filter">
            <FolderClock />
            <select
              aria-label="Cleanup source"
              disabled={busy || moving}
              value={source}
              onChange={(e) => {
                scope(e.target.value);
                R(undefined);
                E(false);
              }}
            >
              <option value="temp">Temporary files</option>
              {["Chrome", "Edge", "Brave", "Firefox"].map((n) => (
                <option key={n} value={n.toLowerCase()}>
                  {n} cache
                </option>
              ))}
            </select>
            <label>
              Minimum age{" "}
              <select
                aria-label="Minimum age"
                disabled={busy || moving}
                value={days}
                onChange={(e) => {
                  D(Number(e.target.value));
                  R(undefined);
                  E(false);
                }}
              >
                <option value={0}>All ages</option>
                <option value={30}>30 days</option>
                <option value={90}>90 days</option>
              </select>
            </label>
          </div>
          <div aria-live="polite">
            <h3>
              {busy
                ? "Reading file details…"
                : error
                  ? "Source unavailable. Check that the selected profile exists."
                  : report
                    ? report.items.length + " matching files"
                    : "Scan results"}
              <span>
                {report && size(report.items.reduce((a, x) => a + x.bytes, 0))}
              </span>
            </h3>
            <p>
              <ShieldCheck size={17} /> Expand a file name for details. File age
              alone cannot tell you what’s safe to delete.
            </p>
            {report?.skipped ? (
              <p>{report.skipped} entries could not be read.</p>
            ) : null}
          </div>
          {report && <Results report={report} update={R} lock={lock} />}
        </>
      )}
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
