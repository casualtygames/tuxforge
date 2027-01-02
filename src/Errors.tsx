import { useEffect, useState } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { Bug, ChevronDown } from "lucide-react";

/** A Lua error the TuxForge addon saw in game. Times are in seconds. */
export type LuaError = {
  message: string;
  stack?: string;
  /** The addon folder the error came from, when it could be told. */
  addon?: string;
  /** That addon's version when the error last happened. */
  version?: string;
  count: number;
  first: number;
  last: number;
};

function ago(seconds: number) {
  const min = Math.floor((Date.now() / 1000 - seconds) / 60);
  if (min < 1) return "just now";
  if (min < 60) return min + " min ago";
  const h = Math.floor(min / 60);
  return h < 24 ? h + " h ago" : Math.floor(h / 24) + " d ago";
}
const times = (n: number) => (n === 1 ? "once" : n.toLocaleString() + " times");

// The Lua errors addons threw in game, by addon, with a way to update the
// ones that have an update. Hiding them only hides what's listed now: the
// addon's saved data is never changed.
export function LuaErrors(props: {
  /** Changes when the addon list is read again. */
  refresh: unknown;
  /** The installed addon (by name) each folder belongs to, and its version. */
  owner: (folder: string) => { name: string; version: string } | undefined;
  /** Whether an installed addon has an update waiting. */
  hasUpdate: (name: string) => boolean;
  onUpdate: (name: string) => void;
  busy: boolean;
}) {
  const [errors, setErrors] = useState<LuaError[]>([]);
  const [hidden, setHidden] = useState(
    () => Number(localStorage.getItem("errorshidden")) || 0,
  );
  const [open, setOpen] = useState<string>();
  useEffect(() => {
    invoke<LuaError[]>("execute", {
      action: "ingame_errors",
      args: null,
      progress: new Channel(),
    }).then(setErrors, () => setErrors([]));
  }, [props.refresh]);

  const shown = errors.filter((e) => e.last > hidden);
  if (!shown.length) return null;
  const groups = new Map<string, LuaError[]>();
  for (const e of shown) {
    const key = e.addon ?? "";
    groups.set(key, [...(groups.get(key) ?? []), e]);
  }
  const list = [...groups].sort(
    ([, a], [, b]) =>
      Math.max(...b.map((e) => e.last)) - Math.max(...a.map((e) => e.last)),
  );
  function hide() {
    const last = Math.max(...shown.map((e) => e.last));
    localStorage.setItem("errorshidden", String(last));
    setHidden(last);
  }
  return (
    <section className="panel health p-4 mb-4">
      <div className="flex items-center justify-between gap-2 mb-2">
        <div className="name flex items-center gap-2 text-orange-300">
          <Bug />
          {list.length === 1
            ? "1 addon reported Lua errors in game"
            : list.length + " addons reported Lua errors in game"}
        </div>
        <button onClick={hide} title="Hide these until new errors happen">
          Hide these
        </button>
      </div>
      <ul>
        {list.map(([folder, errs]) => {
          const owner = folder ? props.owner(folder) : undefined;
          const count = errs.reduce((n, e) => n + e.count, 0);
          const last = Math.max(...errs.map((e) => e.last));
          const reported = errs.find((e) => e.last === last)?.version;
          const blizzard = folder.startsWith("Blizzard_");
          const title = owner?.name ?? (folder || "Unknown addon");
          const isOpen = open === folder;
          return (
            <li key={folder} className="lua-error-group">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0">
                  <div className="text-zinc-200">
                    {title}
                    {owner && owner.name !== folder ? (
                      <span className="text-zinc-400"> ({folder})</span>
                    ) : null}
                  </div>
                  <p>
                    {errs.length === 1
                      ? "1 error"
                      : errs.length + " different errors"}
                    , {times(count)}, last {ago(last)}.
                    {blizzard &&
                      " Part of the game's own interface: another addon is often the cause."}
                    {!folder &&
                      " The error didn't say which addon it came from."}
                    {owner && reported && reported !== owner.version
                      ? ` Seen in version ${reported}; you now have ${owner.version}, which may have fixed it.`
                      : ""}
                    {folder && !owner && !blizzard && " Not installed now."}
                  </p>
                </div>
                <div className="flex gap-2">
                  {owner && props.hasUpdate(owner.name) && (
                    <button
                      className="primary"
                      disabled={props.busy}
                      onClick={() => props.onUpdate(owner.name)}
                    >
                      Update
                    </button>
                  )}
                  <button
                    aria-expanded={isOpen}
                    onClick={() => setOpen(isOpen ? undefined : folder)}
                  >
                    <ChevronDown
                      style={{ transform: isOpen ? "rotate(180deg)" : "none" }}
                    />
                    {isOpen ? "Hide errors" : "Show errors"}
                  </button>
                </div>
              </div>
              {isOpen && (
                <div className="lua-errors">
                  {errs.map((e) => (
                    <div key={e.message}>
                      <small>
                        {times(e.count)} · last {ago(e.last)}
                        {e.version ? ` · version ${e.version}` : ""}
                      </small>
                      <pre>{e.message}</pre>
                      {e.stack && (
                        <details>
                          <summary>Where it happened</summary>
                          <pre>{e.stack}</pre>
                        </details>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </li>
          );
        })}
      </ul>
      <p className="mt-2 text-xs">
        Recorded by the TuxForge addon while you play, and saved when you log
        out or /reload. Errors in addons that load before it can be missed.
      </p>
    </section>
  );
}
