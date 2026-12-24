import { useRef, useState } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  Upload,
  FileDown,
  FolderOpen,
  ArrowDownToLine,
  Puzzle,
  Search,
} from "lucide-react";

type Entry = {
  id: number;
  name: string;
  status: "installed" | "ready" | "error";
  plan?: { version: string; folders: string[] };
  error?: string;
  /** For dependencies: the missing folders this project ships. */
  provides?: string[];
};
/** A required folder that isn't installed, and the addons needing it. */
export type Missing = { folder: string; by: string[] };
type Progress = { done: number; total: number; name: string };
type Result = { id: number; name: string; ok: boolean; error?: string };

/** Export the installed addons as a list, or review and install one. */
export function AddonListTools({
  busy,
  official,
  enabled,
  run,
  missing,
  children,
}: {
  missing: Missing[];
  children?: React.ReactNode;
  busy: boolean;
  official: boolean;
  enabled: boolean;
  run: (action: string, args?: unknown) => Promise<any>;
}) {
  const picker = useRef<HTMLInputElement>(null);
  const [saved, setSaved] = useState(""),
    [review, setReview] = useState<Entry[]>(),
    [reviewing, setReviewing] = useState<Progress>(),
    [results, setResults] = useState<Result[]>(),
    [error, setError] = useState(""),
    [deps, setDeps] = useState(false),
    [unresolved, setUnresolved] = useState<string[]>([]);
  async function exportList() {
    setError("");
    try {
      setSaved(
        await invoke<string>("execute", {
          action: "export",
          args: null,
          progress: new Channel(),
        }),
      );
    } catch (e) {
      setError(String(e));
    }
  }
  async function importList(file: File) {
    setError("");
    setSaved("");
    setResults(undefined);
    setReview(undefined);
    setDeps(false);
    setUnresolved([]);
    const progress = new Channel<Progress>();
    progress.onmessage = setReviewing;
    setReviewing({ done: 0, total: 0, name: "" });
    try {
      setReview(
        await invoke<Entry[]>("execute", {
          action: "import_preview",
          args: { text: await file.text(), official },
          progress,
        }),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setReviewing(undefined);
    }
  }
  async function findDependencies() {
    setError("");
    setSaved("");
    setResults(undefined);
    setReview(undefined);
    setDeps(true);
    const progress = new Channel<Progress>();
    progress.onmessage = setReviewing;
    setReviewing({ done: 0, total: 0, name: "" });
    try {
      const found = await invoke<{ reviews: Entry[]; unresolved: string[] }>(
        "execute",
        {
          action: "dependencies",
          args: { folders: missing.map((m) => m.folder), official },
          progress,
        },
      );
      setReview(found.reviews);
      setUnresolved(found.unresolved);
    } catch (e) {
      setError(String(e));
    } finally {
      setReviewing(undefined);
    }
  }
  const ready = review?.filter((e) => e.status === "ready") ?? [];
  async function install() {
    const data = await run("import", {
      official,
      items: ready.map((e) => ({ id: e.id, name: e.name, plan: e.plan })),
    });
    if (data?.imported) {
      setResults(data.imported);
      setReview(undefined);
    }
  }
  return (
    <>
      <div className="flex gap-2">
        <button disabled={busy || !enabled} onClick={exportList}>
          <FileDown />
          Export list
        </button>
        <button
          disabled={busy || !enabled || !!reviewing}
          onClick={() => picker.current?.click()}
        >
          <Upload />
          Import list
        </button>
        <input
          ref={picker}
          type="file"
          accept=".json,application/json"
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = "";
            if (f) importList(f);
          }}
        />
        {children}
      </div>
      {missing.length > 0 && !review && !reviewing && (
        <section className="panel p-5 mb-4 basis-full order-last flex items-center justify-between gap-4">
          <div className="min-w-0 break-words">
            <h2 className="flex items-center gap-2">
              <Puzzle className="text-orange-300" />
              {missing.length === 1
                ? "1 required addon is missing"
                : missing.length + " required addons are missing"}
            </h2>
            {missing.map((m) => (
              <p key={m.folder}>
                {m.folder} · needed by {m.by.join(", ")}
              </p>
            ))}
          </div>
          <button
            className="primary shrink-0"
            disabled={busy || !enabled}
            onClick={findDependencies}
          >
            <Search />
            Find and review
          </button>
        </section>
      )}
      {(saved || error || reviewing || review || results) && (
        <section className="panel p-5 mb-4 basis-full order-last">
          {saved && (
            <div className="flex items-center justify-between gap-3">
              <p className="break-all">Addon list saved to {saved}</p>
              <button
                className="shrink-0"
                onClick={() =>
                  invoke("execute", {
                    action: "reveal",
                    args: saved,
                    progress: new Channel(),
                  }).catch(() => {})
                }
              >
                <FolderOpen />
                Show in folder
              </button>
            </div>
          )}
          {reviewing && (
            <p>
              Reviewing{" "}
              {reviewing.total
                ? Math.min(reviewing.done + 1, reviewing.total) +
                  " of " +
                  reviewing.total
                : "list"}
              {reviewing.name && " · " + reviewing.name}…
            </p>
          )}
          {review && (
            <>
              <h2>
                {deps ? "Install missing dependencies" : "Import addon list"}
              </h2>
              <p>
                Each addon was downloaded and checked like Review in Discover.
                Close WoW before installing.
              </p>
              {unresolved.length > 0 && (
                <p className="text-orange-300">
                  Couldn't find {unresolved.join(", ")} on CurseForge. Search
                  for it in Discover, or it may come bundled with another addon.
                </p>
              )}
              <div className="my-3">
                {review.map((e) => (
                  <div
                    key={e.id}
                    className="flex justify-between gap-3 border-t border-zinc-700 py-2"
                  >
                    <div className="min-w-0 break-words">
                      {e.name || "#" + e.id}
                      <p className={e.error ? "text-orange-300" : ""}>
                        {e.status === "installed"
                          ? "Already installed"
                          : e.status === "ready"
                            ? (e.provides?.length
                                ? "Provides " + e.provides.join(", ") + " · "
                                : "") +
                              e.plan?.version +
                              " · " +
                              e.plan?.folders.join(", ")
                            : e.error}
                      </p>
                    </div>
                    <span className={e.status === "ready" ? "ok" : ""}>
                      {
                        {
                          installed: "Skipped",
                          ready: "Ready",
                          error: "Can't install",
                        }[e.status]
                      }
                    </span>
                  </div>
                ))}
              </div>
              <div className="flex gap-2">
                <button
                  className="primary"
                  disabled={busy || !ready.length}
                  onClick={install}
                >
                  <ArrowDownToLine />
                  Install {ready.length}{" "}
                  {ready.length === 1 ? "addon" : "addons"}
                </button>
                <button disabled={busy} onClick={() => setReview(undefined)}>
                  Cancel
                </button>
              </div>
            </>
          )}
          {results && (
            <>
              <h2>Import finished</h2>
              {results.map((r) => (
                <p
                  key={r.id}
                  className={r.ok ? "" : "text-orange-300 break-words"}
                >
                  {r.name || "#" + r.id} · {r.ok ? "Installed" : r.error}
                </p>
              ))}
              <button className="mt-3" onClick={() => setResults(undefined)}>
                Done
              </button>
            </>
          )}
          {error && <p className="text-orange-300">{error}</p>}
        </section>
      )}
    </>
  );
}
