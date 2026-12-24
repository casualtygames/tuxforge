import { useState, useEffect } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  Search,
  RefreshCw,
  ArrowDownToLine,
  ShieldCheck,
  ExternalLink,
} from "lucide-react";
export type Project = {
  id: number;
  name: string;
  slug: string;
  downloads: number;
  folder: string | null;
};
export type Plan = {
  id: number;
  version: string;
  folder: string;
  folders: string[];
  modules: { name: string; toc: string; requires: string; role: string }[];
  skipped: Record<string, string>;
  errors: string[];
  file: number;
  outdated?: boolean;
  changelog?: string;
  /** The release's type and the channel it was reviewed on. */
  release?: string;
  channel?: string;
  /** Instead of a plan: only less stable releases exist. */
  needs?: string;
  message?: string;
};
type Props = {
  projects: Project[];
  plan?: Plan;
  installed: Set<number | undefined>;
  busy: string;
  official: boolean;
  iface: number;
  enabled: boolean;
  run: (action: string, args?: unknown) => void;
  clear: () => void;
};
const compact = new Intl.NumberFormat("en", { notation: "compact" });
export function Discover({
  projects,
  plan,
  installed,
  busy,
  official,
  iface,
  enabled,
  run,
  clear,
}: Props) {
  const [query, edit] = useState(""),
    [limit, more] = useState(20),
    [single, only] = useState(false),
    [live, found] = useState<{ query: string; projects: Project[] }>(),
    [searching, wait] = useState(false),
    [hide, hideInstalled] = useState(
      localStorage.getItem("hideinstalled") === "1",
    );
  const trimmed = query.trim();
  // The instawow catalogue stops at 10,000 CurseForge projects, so popular
  // addons can be missing. Ask CurseForge directly once typing pauses.
  useEffect(() => {
    if (trimmed.length < 3) return;
    let stale = false;
    wait(true);
    const timer = setTimeout(() => {
      invoke<Project[]>("execute", {
        action: "lookup",
        args: { query: trimmed, official },
        progress: new Channel(),
      })
        .then((projects) => !stale && found({ query: trimmed, projects }))
        .catch(() => !stale && found({ query: trimmed, projects: [] }))
        .finally(() => !stale && wait(false));
    }, 600);
    return () => {
      stale = true;
      clearTimeout(timer);
      wait(false);
    };
  }, [trimmed, official]);
  const remote = live?.query === trimmed ? live.projects : [];
  const terms = trimmed.toLowerCase().split(/\s+/);
  const local = projects.filter(
    (p) =>
      (!single || p.folder) &&
      terms.every((t) =>
        (p.name + " " + p.slug + " " + p.id + " " + (p.folder ?? ""))
          .toLowerCase()
          .includes(t),
      ),
  );
  const matches = (
    single
      ? local
      : [
          ...local,
          ...remote.filter((r) => !local.some((p) => p.id === r.id)),
        ].sort((a, b) => b.downloads - a.downloads)
  ).filter((p) => !hide || !installed.has(p.id));
  const selected = [...projects, ...remote].find((p) => p.id === plan?.id);
  return (
    <>
      <div className="flex gap-3 mb-4">
        <label className="flex-1">
          <Search />
          <input
            autoFocus
            aria-label="Search Forever addons"
            placeholder="Search by name, slug, CurseForge ID or project URL"
            value={query}
            onChange={(e) => {
              edit(e.target.value);
              more(20);
              clear();
            }}
          />
        </label>
        <button disabled={!!busy} onClick={() => run("catalogue")}>
          <RefreshCw />
          Refresh
        </button>
      </div>
      <div className="flex justify-between items-center mb-4">
        {trimmed || !projects.length ? (
          <p>
            {matches.length.toLocaleString()} Forever projects · Most downloaded
            first
            {searching && " · Searching CurseForge…"}
          </p>
        ) : (
          <h2 className="m-0">Most popular Forever addons</h2>
        )}
        <div className="flex gap-2">
          <label className="text-sm cursor-pointer">
            <input
              type="checkbox"
              style={{ width: "auto" }}
              checked={hide}
              onChange={(e) => {
                hideInstalled(e.target.checked);
                localStorage.setItem(
                  "hideinstalled",
                  e.target.checked ? "1" : "",
                );
                more(20);
              }}
            />
            Hide installed
          </label>
          <label className="text-sm cursor-pointer">
            <input
              type="checkbox"
              style={{ width: "auto" }}
              checked={single}
              onChange={(e) => {
                only(e.target.checked);
                more(20);
                clear();
              }}
            />
            Single-folder catalogue entries
          </label>
        </div>
      </div>
      {plan?.needs && selected && (
        <section className="panel p-5 mb-4">
          <h2>{selected.name}</h2>
          <p>
            {plan.message} Beta and alpha releases are less tested than stable
            ones.
          </p>
          <div className="flex gap-2 mt-3">
            <button
              className="primary"
              disabled={!!busy || !enabled}
              onClick={() =>
                run("preview", { id: plan.id, official, channel: plan.needs })
              }
            >
              Review the newest {plan.needs}
            </button>
            <button disabled={!!busy} onClick={clear}>
              Cancel
            </button>
          </div>
        </section>
      )}
      {plan && !plan.needs && selected && (
        <section className="panel p-5 mb-4">
          <h2 className="flex items-center gap-2">
            <ShieldCheck className="text-emerald-300" />
            {selected.name} · {plan.version}
            {plan.release && plan.release !== "stable" && (
              <span className="text-sky-300 text-sm">
                {plan.release[0].toUpperCase() + plan.release.slice(1)}
              </span>
            )}
          </h2>
          <p>
            {plan.outdated
              ? "Earlier Forever interface"
              : "Verified interface " + iface}{" "}
            · {plan.folders.length}{" "}
            {plan.folders.length === 1 ? "folder" : "folders"} · File #
            {plan.file}
          </p>
          <div className="my-3">
            {plan.modules.map((m) => (
              <div
                key={m.name}
                className="flex items-center justify-between border-t border-zinc-700 py-2 gap-2"
              >
                <div className="min-w-0 break-words">
                  {m.name}
                  <p>
                    {m.toc}
                    {m.requires && " · Requires " + m.requires}
                  </p>
                </div>
                <span className="ok">{m.role}</span>
              </div>
            ))}
            {Object.entries(plan.skipped).map(([name, reason]) => (
              <p key={name}>
                Skipped {name} · {reason}
              </p>
            ))}
          </div>
          {plan.changelog && (
            <details className="mb-2">
              <summary className="cursor-pointer text-zinc-200">
                Changelog
              </summary>
              <p className="mt-2 whitespace-pre-wrap max-h-72 overflow-auto">
                {plan.changelog}
              </p>
            </details>
          )}
          {plan.outdated && (
            <p className="text-orange-300">
              Out of date: no release targets interface {iface} yet. This one
              was built for an earlier Forever patch. Tick Load out of date
              AddOns in the game's AddOns menu if it doesn't load.
            </p>
          )}
          {plan.errors.map((e, i) => (
            <p key={i} className="text-orange-300">
              {e}
            </p>
          ))}
          {plan.channel && plan.channel !== "stable" && (
            <p>
              Updates for this addon will include {plan.channel} releases. You
              can change that in its row on My addons.
            </p>
          )}
          <p>
            Close WoW before installing. Only install addons from authors you
            trust.
          </p>
          <div className="flex gap-2 mt-3">
            <button
              className="primary"
              disabled={!!busy || !!plan.errors.length}
              onClick={() =>
                run("install", {
                  id: plan.id,
                  official,
                  plan,
                  channel: plan.channel,
                })
              }
            >
              <ArrowDownToLine />
              {plan.folders.length > 1 ? "Install bundle" : "Install addon"}
            </button>
            <button disabled={!!busy} onClick={clear}>
              Cancel
            </button>
          </div>
        </section>
      )}
      {!enabled && (
        <p>Choose your AddOns folder in Settings to review releases.</p>
      )}
      <section className="panel overflow-hidden">
        {matches.slice(0, limit).map((p) => (
          <article key={p.id} className="flex items-center gap-4 px-5 py-4">
            {!trimmed && !hide && (
              <span className="text-zinc-500 tabular-nums w-8 text-right">
                #{matches.indexOf(p) + 1}
              </span>
            )}
            <div className="flex-1 min-w-0 break-words">
              <strong>{p.name}</strong>
              <p>
                #{p.id} · {compact.format(p.downloads)} downloads
              </p>
            </div>
            {installed.has(p.id) && <span className="ok">Installed</span>}
            <button
              disabled={!!busy || !enabled}
              onClick={() => {
                window.scrollTo(0, 0);
                run("preview", { id: p.id, official });
              }}
            >
              Review
            </button>
          </article>
        ))}
        {!busy && !searching && !matches.length && (
          <p className="p-5">
            {projects.length
              ? "No matches. Try fewer words or a project ID."
              : "Refresh to load the catalogue."}
          </p>
        )}
      </section>
      {trimmed && !trimmed.includes("curseforge.com/") && (
        <div className="flex items-center justify-between gap-4 mt-4">
          <p>
            Not listed? Search CurseForge in your browser, then paste the
            addon's page URL here.
          </p>
          <button
            className="shrink-0"
            onClick={() =>
              invoke("execute", {
                action: "browse",
                args: trimmed,
                progress: new Channel(),
              }).catch(() => {})
            }
          >
            <ExternalLink />
            Search on CurseForge
          </button>
        </div>
      )}
      {matches.length > limit && (
        <button className="mx-auto mt-4" onClick={() => more(limit + 20)}>
          Show more
        </button>
      )}
      <p className="mt-4">
        Catalogue from instawow, plus a live CurseForge lookup{" "}
        {official
          ? "through the official API"
          : "of the exact name, slug, ID or URL through CFWidget"}
        . Review downloads the latest stable Forever release for inspection.
        Compatible modules are installed and updated together.
      </p>
    </>
  );
}
