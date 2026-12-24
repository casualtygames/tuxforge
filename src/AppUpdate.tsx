import { useState, useEffect } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { Download, RefreshCw, RotateCw } from "lucide-react";

type Release = {
  current: string;
  latest: string;
  newer: boolean;
  notes: string;
  url?: string;
};
// Codeberg is asked at most this often on startup; the answer is cached.
const EVERY = 6 * 60 * 60 * 1000;
const call = <T,>(action: string) =>
  invoke<T>("execute", { action, args: null, progress: new Channel() });

/** Checks Codeberg for a newer ForeverForge and installs it on request. */
export function useAppUpdate() {
  const [version, setVersion] = useState(""),
    [release, setRelease] = useState<Release>(),
    [state, setState] = useState<
      "idle" | "checking" | "installing" | "installed"
    >("idle"),
    [error, setError] = useState("");
  async function check() {
    setState("checking");
    setError("");
    try {
      const r = await call<Release>("selfcheck");
      setRelease(r);
      localStorage.setItem(
        "appcheck",
        JSON.stringify({ at: Date.now(), release: r }),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setState("idle");
    }
  }
  useEffect(() => {
    call<string>("version").then((v) => {
      setVersion(v);
      try {
        const c = JSON.parse(localStorage.getItem("appcheck") ?? "");
        // A cached answer only counts for the version that asked.
        if (Date.now() - c.at < EVERY && c.release?.current === v) {
          setRelease(c.release);
          return;
        }
      } catch {}
      check();
    });
  }, []);
  async function install() {
    setState("installing");
    setError("");
    try {
      await call("selfupdate");
      setState("installed");
    } catch (e) {
      setError(String(e));
      setState("idle");
    }
  }
  return { version, release, state, error, check, install };
}
type Update = ReturnType<typeof useAppUpdate>;

export function AppUpdateBanner({ u }: { u: Update }) {
  const [notes, toggle] = useState(false);
  if (!u.release?.newer && u.state !== "installed") return null;
  return (
    <section className="panel p-4 mb-5 border-orange-400/40">
      {u.state === "installed" ? (
        <div className="flex items-center justify-between gap-4">
          <p className="text-zinc-200">
            ForeverForge {u.release?.latest} is installed. Restart to use it.
          </p>
          <button className="primary" onClick={() => call("restart")}>
            <RotateCw />
            Restart now
          </button>
        </div>
      ) : (
        <>
          <div className="flex items-center justify-between gap-4">
            <p className="text-zinc-200">
              ForeverForge {u.release?.latest} is available. You have{" "}
              {u.version}.
            </p>
            <div className="flex gap-2 shrink-0">
              {u.release?.notes && (
                <button onClick={() => toggle(!notes)}>
                  {notes ? "Hide notes" : "What's new"}
                </button>
              )}
              <button
                className="primary"
                disabled={u.state === "installing"}
                onClick={u.install}
              >
                <Download />
                {u.state === "installing" ? "Updating…" : "Update"}
              </button>
            </div>
          </div>
          {notes && (
            <p className="mt-3 whitespace-pre-wrap">{u.release?.notes}</p>
          )}
        </>
      )}
      {u.error && <p className="mt-2 text-orange-300">{u.error}</p>}
    </section>
  );
}

export function AppUpdateSettings({ u }: { u: Update }) {
  return (
    <section className="panel p-6 mt-5">
      <h2>ForeverForge</h2>
      <p className="mt-2">
        Version {u.version || "…"}
        {u.release &&
          !u.release.newer &&
          " · Up to date (latest is " + u.release.latest + ")"}
        {u.release?.newer && " · " + u.release.latest + " is available"}
      </p>
      <p>
        Updates come from signed releases on Codeberg and are checked when the
        app opens, at most every 6 hours.
      </p>
      <button className="mt-3" disabled={u.state !== "idle"} onClick={u.check}>
        <RefreshCw className={u.state === "checking" ? "animate-spin" : ""} />
        Check for app updates
      </button>
      {u.error && <p className="mt-2 text-orange-300">{u.error}</p>}
    </section>
  );
}
