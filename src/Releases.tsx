/// <reference types="vite/client" />
import notices from "../THIRD_PARTY_NOTICES.txt?raw";
import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
const repo = "s3bastianSt/frigginclean";
export function Releases() {
  const licenses = useRef<HTMLDialogElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, lock] = useState(false),
    [message, status] = useState(""),
    [version, v] = useState("1.4.1"),
    [opened, show] = useState(false);
  async function check() {
    lock(true);
    status("");
    try {
      const r = await invoke<{ tag: string; newer: boolean }>("check_release", {
        repo,
      });
      status(
        r.newer
          ? "New release available · " + r.tag
          : "No newer release found · " + r.tag,
      );
    } catch (e) {
      status(String(e));
    } finally {
      lock(false);
    }
  }
  return (
    <>
      <button
        className="version"
        title="Updates and open source licenses"
        onClick={() => {
          show(true);
          getVersion()
            .then(v)
            .catch(() => {});
          requestAnimationFrame(() => dialog.current?.showModal());
        }}
      >
        <small>WINDOWS / V{version} ↗</small>
      </button>
      {opened && (
        <dialog
          className="releaseDialog"
          ref={dialog}
          onClose={() => show(false)}
        >
          <h2>FrigginClean updates</h2>
          <button onClick={() => licenses.current?.showModal()}>
            Open source licenses
          </button>
          <dialog
            ref={licenses}
            className="licenseView"
            aria-label="Open source licenses"
            onClose={(e) => e.stopPropagation()}
          >
            <div className="row">
              <h2>Open source licenses</h2>
              <button onClick={() => licenses.current?.close()}>Close</button>
            </div>
            <pre tabIndex={0}>{notices}</pre>
          </dialog>
          <p>Installed · {version}</p>
          <p>
            Check the latest public release on GitHub. Downloads open in your
            browser.
          </p>
          {message && <p role="status">{message}</p>}
          <button
            onClick={() =>
              invoke("release_page", { repo }).catch((e) => status(String(e)))
            }
          >
            Open GitHub releases ↗
          </button>
          <div className="row">
            <button onClick={() => dialog.current?.close()}>Close</button>
            <button className="scan" disabled={busy} onClick={check}>
              {busy ? "Checking…" : "Check for updates"}
            </button>
          </div>
        </dialog>
      )}
    </>
  );
}
