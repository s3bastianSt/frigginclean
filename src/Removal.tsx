import { useEffect, useState } from "react";
export function Removal({ active }: { active: boolean }) {
  return <ActivityGif active={active} kind="removing" />;
}
export function ScanAnimation({ active }: { active: boolean }) {
  return <ActivityGif active={active} kind="scanning" />;
}
export function NetworkAnimation({ active }: { active: boolean }) {
  return <ActivityGif active={active} kind="network" />;
}
export function ActivityGif({
  active,
  kind,
}: {
  active: boolean;
  kind: "samurai" | "network" | "scanning" | "removing";
}) {
  const [visible, set] = useState(false);
  useEffect(() => {
    if (active) {
      set(true);
      return;
    }
    const timer = setTimeout(() => set(false), 450);
    return () => clearTimeout(timer);
  }, [active]);
  return visible ? (
    <div
      className={kind !== "removing" ? "removing scanAnimation" : "removing"}
      style={{ opacity: active ? 1 : 0 }}
      role="status"
    >
      <img
        src={"/" + kind + ".gif"}
        alt={
          kind === "samurai"
            ? "DNS benchmark in progress"
            : kind === "network"
              ? "Network check in progress"
              : kind === "scanning"
                ? "Scanning files"
                : "Removal in progress"
        }
      />
    </div>
  ) : null;
}
