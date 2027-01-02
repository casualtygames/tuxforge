import { Discover, type Plan, type Project } from "./Discover";
import { LinkPanel } from "./Link";
import { AddonListTools, type Missing } from "./AddonList";
import { Talents } from "./Talents";
import { Characters } from "./Characters";
import { Sessions } from "./Sessions";
import { Progress } from "./Progress";
import { AskHost, Dialog, ask } from "./Ask";
import { useAppUpdate, AppUpdateBanner, AppUpdateSettings } from "./AppUpdate";
import { useState, useEffect, useRef } from "react";
import { createRoot } from "react-dom/client";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  Boxes,
  History,
  Settings,
  RefreshCw,
  ArrowDownToLine,
  Map,
  Database,
  ScrollText,
  Compass,
  ShieldCheck,
  ChevronDown,
  Search,
  HardDrive,
  Lock,
  RotateCcw,
  Trash2,
  Unlink,
  Pin,
  PinOff,
  SkipForward,
  Sparkles,
  CalendarClock,
  TrendingUp,
  Users,
  Play,
  Stethoscope,
} from "lucide-react";
import "./style.css";
import { Select } from "./Select";
import { LuaErrors } from "./Errors";
type Addon = {
  name: string;
  version: string;
  project?: number;
  linked: boolean;
  toc: string;
  compatible: boolean;
  outdated: boolean;
  camelot: boolean | null;
  contract?: string;
  requires: string;
  modified: number;
  part_of?: string | null;
  bundle?: { folders: string[]; file: number };
};
type Backup = { id: string; addons: Addon[]; size: number; removed: boolean };
const foldersOf = (a: Addon) => a.bundle?.folders ?? [a.name];
function Confirm({
  title,
  action,
  busy,
  onCancel,
  onConfirm,
  children,
  restore = false,
}: {
  title: string;
  action: string;
  /** A restore rather than a deletion: different icon and button. */
  restore?: boolean;
  busy: boolean;
  onCancel: () => void;
  onConfirm: () => void;
  children: React.ReactNode;
}) {
  return (
    <Dialog
      kind={restore ? "restore" : "delete"}
      title={title}
      action={action}
      busy={busy}
      onCancel={onCancel}
      onConfirm={onConfirm}
    >
      {children}
    </Dialog>
  );
}
/** Sizes as 820 B, 14 KB, 3.2 MB, 1.1 GB. */
const bytes = {
  format(n: number) {
    const units = ["B", "KB", "MB", "GB", "TB"];
    let i = 0;
    while (n >= 1024 && i < units.length - 1) {
      n /= 1024;
      i++;
    }
    const shown = i && n < 10 ? n.toFixed(1) : Math.round(n).toString();
    return `${shown} ${units[i]}`;
  },
};
const describe = (b: Backup) =>
  b.addons
    .map(
      (a) =>
        a.name +
        " " +
        a.version +
        (a.bundle
          ? " (" +
            a.bundle.folders.length +
            (a.bundle.folders.length === 1 ? " folder)" : " folders)")
          : ""),
    )
    .join(", ");
type Progress = { done: number; total: number; name: string };
type Game = { version: string; interface: number; detected: boolean };
type Library = {
  path: string;
  addons: Addon[];
  history: Backup[];
  settings?: { id: string; size: number; auto?: boolean }[];
  folders?: string[];
  channels?: Record<string, string>;
  game?: Game;
  health?: Health[];
};
/** A problem that keeps WoW from loading installed addons. */
type Health =
  | { kind: "misnamed"; folder: string; target: string; fixable: boolean }
  | { kind: "nested"; folder: string; inner: string[]; fixable: boolean }
  | { kind: "broken"; folder: string }
  | { kind: "disabled"; addons: string[]; characters: number }
  | { kind: "outOfDateOff"; addons: string[] };
function names(list: string[]) {
  return list.length <= 3
    ? list.join(", ")
    : list.slice(0, 3).join(", ") + " and " + (list.length - 3) + " more";
}
function healthText(h: Health): [string, string] {
  switch (h.kind) {
    case "misnamed":
      return [
        `${h.folder} won't load`,
        h.fixable
          ? `Its addon is ${h.target}, so the folder must be called ${h.target}.`
          : `Its addon is ${h.target}, but a ${h.target} folder is already installed. Remove one of them.`,
      ];
    case "nested":
      return [
        `${h.folder} won't load`,
        `The addon is one folder too deep: ${h.inner.join(", ")} must sit directly in AddOns.` +
          (h.fixable ? "" : " A folder with that name is already installed."),
      ];
    case "broken":
      return [
        `${h.folder} won't load`,
        "It has no addon (.toc) file WoW can find. It may be an incomplete download or a leftover folder.",
      ];
    case "disabled":
      return [
        `${names(h.addons)} ${h.addons.length === 1 ? "is" : "are"} turned off`,
        `Disabled on all ${h.characters} of your characters. Turn ${h.addons.length === 1 ? "it" : "them"} on with the AddOns button on the character screen.`,
      ];
    case "outOfDateOff":
      return [
        `${names(h.addons)} ${h.addons.length === 1 ? "isn't" : "aren't"} loading`,
        `${h.addons.length === 1 ? "It's" : "They're"} made for an older game version and "Load out of date AddOns" is off. Tick it on the AddOns screen, or update ${h.addons.length === 1 ? "it" : "them"}.`,
      ];
  }
}
type FileInfo = {
  contract?: string;
  version: string;
  file: number;
  newer: boolean;
  outdated?: boolean;
  changelog?: string;
  folders: string[];
  error?: string;
  /** An update held back by the user. */
  held?: "pinned" | "skipped";
  /** The release's type, and the channel it was looked up on. */
  release?: string;
  channel?: string;
  /** Nothing on this channel, but there is on this less stable one. */
  needs?: string;
};
const CHANNELS: [string, string][] = [
  ["stable", "Stable releases only"],
  ["beta", "Beta and stable"],
  ["alpha", "Alpha, beta and stable"],
];
const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
type Check = { kind: number | null; results: Record<string, FileInfo> };
// A startup check is skipped when the last one finished this recently; its
// saved results are shown instead.
const FRESH = 30 * 60 * 1000;
type Saved = { at: number; check: Check };
function saved(): Saved | undefined {
  try {
    const s = JSON.parse(localStorage.getItem("lastcheck") ?? "");
    return typeof s?.at === "number" && s.check?.results ? s : undefined;
  } catch {
    return undefined;
  }
}
function ago(at: number) {
  const min = Math.floor((Date.now() - at) / 60000);
  if (min < 1) return "just now";
  if (min < 60) return min + " min ago";
  const h = Math.floor(min / 60);
  return h < 24 ? h + " h ago" : Math.floor(h / 24) + " d ago";
}
/** Per addon: pinned at its installed version, or one release skipped. */
type Holds = Record<string, { pin?: boolean; skip?: number }>;
function loadHolds(): Holds {
  try {
    const h = JSON.parse(localStorage.getItem("holds") ?? "{}");
    return h && typeof h === "object" ? h : {};
  } catch {
    return {};
  }
}
/** The check with held-back updates marked and no longer offered. */
function applyHolds(c: Check, holds: Holds): Check {
  const results = Object.fromEntries(
    Object.entries(c.results).map(([n, f]) => {
      const held: FileInfo["held"] = !f.newer
        ? undefined
        : holds[n]?.pin
          ? "pinned"
          : holds[n]?.skip === f.file
            ? "skipped"
            : undefined;
      return [n, held ? { ...f, newer: false, held } : f];
    }),
  );
  return { ...c, results };
}
/** One line for the result of an update check. */
function summarize(c: Check) {
  const all = Object.values(c.results);
  const updates = all.filter((f) => f.newer).length,
    failed = all.filter((f) => f.error).length,
    held = all.filter((f) => f.held).length;
  const parts = [
    updates
      ? updates + (updates === 1 ? " update available" : " updates available")
      : "Everything checked is up to date",
  ];
  if (held) parts.push(held + " held back");
  if (failed)
    parts.push(
      failed + (failed === 1 ? " addon" : " addons") + " couldn't be checked",
    );
  return parts.join(" · ") + ".";
}
const pages = [
  "My addons",
  "Discover",
  "Backups",
  "Settings",
  "Talents",
  "Characters",
  "Sessions",
  "Progress",
];
const icons = [
  Boxes,
  Search,
  History,
  Settings,
  Sparkles,
  Users,
  CalendarClock,
  TrendingUp,
];
// Sidebar order; page numbers stay stable.
const sidebar = [0, 1, 4, 5, 6, 7, 2, 3];
function App() {
  const [projects, list] = useState<Project[]>([]),
    [plan, review] = useState<Plan>();
  const [page, go] = useState(0),
    [official, chooseOfficial] = useState(
      localStorage.getItem("provider") === "official",
    ),
    // When to check for addon updates on its own: never, when TuxForge
    // opens, or every few hours while it runs (also in the tray).
    [checkEvery, chooseCheckEvery] = useState(
      localStorage.getItem("checkevery") ??
        (localStorage.getItem("autocheck") === "1" ? "open" : "off"),
    ),
    [autoInstall, chooseAutoInstall] = useState(
      localStorage.getItem("autoinstall") === "1",
    ),
    // Days between automatic settings backups; 0 for none.
    [settingsEvery, chooseSettingsEvery] = useState(
      Number(localStorage.getItem("settingsauto")) || 0,
    ),
    // 0 means never delete backups automatically.
    [pruneDays, choosePruneDays] = useState(
      Number(localStorage.getItem("prunedays")) || 0,
    ),
    [library, set] = useState<Library>({ path: "", addons: [], history: [] }),
    [busy, work] = useState(""),
    [message, say] = useState(""),
    [check, verified] = useState<Check>(),
    [path, edit] = useState(""),
    [key, secret] = useState(""),
    [filter, search] = useState(""),
    [open, expand] = useState(""),
    [doomed, condemn] = useState<Backup>(),
    [leaving, abandon] = useState<Addon>(),
    [settingsAction, confirmSettings] = useState<{
      id: string;
      size: number;
      restore: boolean;
    }>(),
    [progress, track] = useState<Progress>(),
    [checkedAt, stamp] = useState(saved()?.at),
    [showFailed, toggleFailed] = useState(false),
    [holds, keepHolds] = useState(loadHolds),
    [view, choose] = useState("all"),
    [order, sortBy] = useState(localStorage.getItem("sort") ?? "name");
  /** Saves an addon's release channel, then checks again to use it. */
  async function setChannel(project: number, channel: string) {
    if (await run("channel", { project, channel }))
      run("check", official ? "official" : "public");
  }
  function hold(name: string, h: { pin?: boolean; skip?: number }) {
    const next = { ...holds };
    if (h.pin || h.skip !== undefined) next[name] = h;
    else delete next[name];
    localStorage.setItem("holds", JSON.stringify(next));
    keepHolds(next);
  }
  const appUpdate = useAppUpdate();
  const [launching, setLaunching] = useState(false);
  // Whether closing the window hides it to the tray, and if a tray exists.
  const [tray, setTray] = useState<{
    closeToTray: boolean;
    available: boolean;
  }>();
  useEffect(() => {
    invoke<typeof tray>("execute", {
      action: "tray",
      args: null,
      progress: new Channel(),
    })
      .then(setTray)
      .catch(() => {});
  }, []);
  function chooseTray(on: boolean) {
    invoke<typeof tray>("execute", {
      action: "tray",
      args: on,
      progress: new Channel(),
    })
      .then(setTray)
      .catch((e) => say(String(e)));
  }
  async function play() {
    setLaunching(true);
    say("");
    try {
      const how = await invoke<string>("execute", {
        action: "play",
        args: null,
        progress: new Channel(),
      });
      say(
        how === "starting"
          ? "Starting Battle.net. Once it's signed in, it opens on WoW Forever: press Play there."
          : "Battle.net is open on WoW Forever: press Play there.",
      );
    } catch (e) {
      say(String(e));
    }
    // Battle.net takes a moment; don't start it twice.
    setTimeout(() => setLaunching(false), 8000);
  }
  const results = check ? applyHolds(check, holds).results : {};
  // Required folders that aren't installed, ignoring the game's own.
  const present = new Set(
    (library.folders ?? library.addons.flatMap(foldersOf)).map((f) =>
      f.toLowerCase(),
    ),
  );
  const lacking = (a: Addon) =>
    a.requires
      .split(",")
      .map((d) => d.trim())
      .filter(
        (d) => d && !/^blizzard_/i.test(d) && !present.has(d.toLowerCase()),
      );
  const missing: Missing[] = [];
  for (const a of library.addons)
    for (const d of lacking(a)) {
      const m = missing.find((x) => x.folder.toLowerCase() === d.toLowerCase());
      if (m) m.by.push(a.name);
      else missing.push({ folder: d, by: [a.name] });
    }
  // One row per addon: folders that are parts of another (translations,
  // modules) show under it. Addons made only for other WoW versions get
  // their own view and aren't counted.
  const listed = library.addons.filter((a) => !a.part_of);
  const partsOf = (a: Addon) =>
    library.addons.filter((b) => b.part_of === a.name).map((b) => b.name);
  const views: [string, string, (a: Addon) => boolean][] = [
    ["all", "All", (a) => a.compatible],
    ["updates", "Updates", (a) => !!results[a.name]?.newer],
    ["failed", "Couldn't check", (a) => !!results[a.name]?.error],
    ["unmapped", "Unmapped", (a) => a.compatible && !a.project],
    ["missing", "Missing dependency", (a) => lacking(a).length > 0],
    [
      "outdated",
      "Out of date",
      (a) => a.outdated || !!results[a.name]?.outdated,
    ],
    [
      "held",
      "Pinned or skipped",
      (a) => !!holds[a.name]?.pin || !!results[a.name]?.held,
    ],
    ["other", "Other WoW versions", (a) => !a.compatible],
  ];
  const inView = views.find((v) => v[0] === view)?.[2] ?? (() => true);
  const game = library.game,
    iface = game?.interface ?? 16001;
  const updates = Object.keys(results).filter((n) => results[n].newer);
  const all = updates.filter(
    (n) =>
      !updates.some(
        (other) => other !== n && results[other].folders.includes(n),
      ),
  );
  // The desktop's folder dialog; the folder chosen is saved right away.
  async function browse() {
    try {
      const chosen = await invoke<string | null>("execute", {
        action: "pick_folder",
        args: null,
        progress: new Channel<Progress>(),
      });
      if (chosen) {
        edit(chosen);
        run("path", chosen);
      }
    } catch (e) {
      say(String(e));
    }
  }
  async function run(action: string, args: unknown = null) {
    work(action);
    if (action !== "install") review(undefined);
    say("");
    if (
      ![
        "restore",
        "update",
        "delete",
        "prune",
        "uninstall",
        "link",
        "unlink",
        "settings_backup",
        "settings_restore",
        "settings_delete",
      ].includes(action)
    )
      verified(undefined);
    try {
      // Long operations stream {done, total, name} back over a channel.
      const channel = new Channel<Progress>();
      channel.onmessage = track;
      const data = await invoke<any>("execute", {
        action,
        args,
        progress: channel,
      });
      if (action === "catalogue") {
        list(data);
        return;
      }
      if (action === "preview") {
        review(data);
        return;
      }
      if (action === "check") {
        verified(data);
        say(summarize(applyHolds(data, holds)));
        const at = Date.now();
        localStorage.setItem("lastcheck", JSON.stringify({ at, check: data }));
        stamp(at);
        return data as Check;
      }
      if (action === "key") {
        secret("");
        say(args ? "Key saved in Secret Service." : "Key removed.");
        return;
      }
      // Folders just replaced or removed; other pending updates stay.
      const gone = library.addons.find((a) => a.name === args);
      const replaced =
        action === "update"
          ? new Set(
              Object.entries(args as Record<string, FileInfo>).flatMap(
                ([n, f]) => [n, ...(f.folders ?? [])],
              ),
            )
          : action === "uninstall" && gone
            ? new Set(foldersOf(gone))
            : undefined;
      if (replaced && check) {
        // The backend re-verifies the remaining results on apply.
        const left = Object.fromEntries(
          Object.entries(check.results).filter(
            ([n, f]) =>
              // Failed checks carry only an error and no folder list.
              !replaced.has(n) &&
              !(f.folders ?? []).some((x) => replaced.has(x)),
          ),
        );
        // What was just installed is the release that was checked: it is
        // current now, not unchecked.
        if (action === "update")
          for (const [n, f] of Object.entries(args as Record<string, FileInfo>))
            left[n] = { ...f, newer: false };
        verified(
          Object.keys(left).length ? { ...check, results: left } : undefined,
        );
      } else if (action === "link") {
        // The link was verified against this release: show it as checked.
        const name = (args as { name: string }).name;
        verified((c) => ({
          kind: c?.kind ?? null,
          results: { ...(c?.results ?? {}), [name]: data.linked },
        }));
      } else if (action === "unlink" && check) {
        const { [args as string]: _, ...rest } = check.results;
        verified({ ...check, results: rest });
      } else if (
        ![
          "delete",
          "prune",
          "unlink",
          "settings_backup",
          "settings_restore",
          "settings_delete",
        ].includes(action)
      )
        verified(undefined);
      set(data);
      edit(data.path);
      if (!data.path) go(3);
      if (action === "install") {
        review(undefined);
        search("");
        go(0);
        say("Installed " + plan?.folder + ". Restart WoW to load the addon.");
      } else if (action === "delete") say("Backup deleted.");
      else if (action === "settings_backup") say("Saved settings backed up.");
      else if (action === "settings_restore")
        say(
          "Saved settings restored. Your previous settings were backed up first.",
        );
      else if (action === "settings_delete") say("Settings backup deleted.");
      else if (action === "prune") {
        if (data.pruned)
          say(
            "Deleted " +
              data.pruned +
              (data.pruned === 1 ? " backup" : " backups") +
              " older than " +
              args +
              " days.",
          );
      } else if (action === "link")
        say(
          "Linked " +
            (args as { name: string }).name +
            " to CurseForge #" +
            data.linked.id +
            (data.linked.newer
              ? ". Update available: " + data.linked.version + "."
              : ". It's up to date."),
        );
      else if (action === "unlink") say("Unlinked " + args + ".");
      else if (action === "channel") say("");
      else if (action === "import") {
        const r = data.imported as { ok: boolean }[];
        const ok = r.filter((x) => x.ok).length;
        say(
          "Installed " +
            ok +
            " of " +
            r.length +
            (r.length === 1 ? " addon" : " addons") +
            ". Restart WoW or /reload to load them.",
        );
      } else if (action === "uninstall")
        say("Uninstalled " + args + ". You can reinstall it from Backups.");
      else if (action === "health_fix")
        say("Fixed " + args + ". Restart WoW or /reload to load it.");
      else if (
        action === "restore" &&
        library.history.find((b) => b.id === args)?.removed
      )
        say("Reinstalled. Restart WoW to load it.");
      else if (["update", "restore"].includes(action))
        say("Changes applied. Previous folders are available in Backups.");
      else if (action !== "scan") say("Installation saved.");
      return data;
    } catch (e) {
      say(String(e));
      if (action === "scan") go(3);
    } finally {
      work("");
      track(undefined);
    }
  }
  useEffect(() => {
    (async () => {
      const data = await run("scan");
      if (!data?.path) return;
      if (pruneDays) await run("prune", pruneDays);
      if (!data.addons.length) return;
      // The last check's results come back on every start. Update
      // re-verifies each release, so older results are safe to show.
      const last = saved();
      if (last) {
        verified(last.check);
        say(
          "Checked " +
            ago(last.at) +
            ": " +
            summarize(applyHolds(last.check, holds)),
        );
      }
      // A fresh check only if asked for, and the last one isn't recent.
      if (checkDue(last)) await backgroundCheck();
    })();
  }, []);
  /** Whether an automatic check is due, after the last one. */
  function checkDue(last = saved()) {
    if (checkEvery === "off") return false;
    const every =
      checkEvery === "open" ? FRESH : Number(checkEvery) * 3600 * 1000;
    return !(last && Date.now() - last.at < every);
  }
  /**
   * A check TuxForge starts on its own. With updates found, it installs
   * them when that's turned on and WoW isn't running (each is backed up, as
   * always), or says so in a desktop notification when TuxForge isn't in
   * front, once per release.
   */
  async function backgroundCheck() {
    const data = await run("check", official ? "official" : "public");
    if (!data?.results) return;
    const held = applyHolds(data, loadHolds());
    const ready = Object.keys(held.results).filter(
      (n) => held.results[n].newer,
    );
    const top = ready.filter(
      (n) => !ready.some((o) => o !== n && held.results[o].folders.includes(n)),
    );
    if (!top.length) return;
    const list = names(top);
    if (autoInstall && !(await quiet<boolean>("wow_running"))) {
      const done = await run(
        "update",
        Object.fromEntries(top.map((n) => [n, held.results[n]])),
      );
      if (!done) return;
      const results = { ...data.results };
      for (const n of top) results[n] = { ...results[n], newer: false };
      verified({ ...data, results });
      say(`Updated ${list} automatically. The old versions are in Backups.`);
      notify(
        top.length === 1 ? `Updated ${top[0]}` : `Updated ${top.length} addons`,
        top.length === 1 ? "The old version is in Backups." : list,
      );
      return;
    }
    let told: Record<string, number> = {};
    try {
      told = JSON.parse(localStorage.getItem("notified") ?? "{}") ?? {};
    } catch {}
    const fresh = top.filter((n) => told[n] !== held.results[n].file);
    localStorage.setItem(
      "notified",
      JSON.stringify(
        Object.fromEntries(top.map((n) => [n, held.results[n].file])),
      ),
    );
    if (fresh.length && !document.hasFocus())
      notify(
        top.length === 1
          ? `An update for ${top[0]}`
          : `${top.length} addon updates`,
        top.length === 1 ? "Open TuxForge to update it." : list,
      );
  }
  /** A backend action that changes nothing on screen. */
  function quiet<T>(action: string, args: unknown = null) {
    return invoke<T>("execute", { action, args, progress: new Channel() });
  }
  function notify(title: string, body: string) {
    quiet("notify", { title, body }).catch(() => {});
  }
  /** An automatic settings backup when one is due. */
  async function autoSettings() {
    if (!settingsEvery || !library.path) return;
    const r = await quiet<{ created?: string }>("settings_auto", {
      days: settingsEvery,
      keep: 10,
    }).catch(() => undefined);
    if (r?.created) set(await quiet("scan"));
  }
  // Every few minutes while TuxForge runs, hidden in the tray too: the
  // scheduled update check and settings backup, when they're due and
  // nothing else is going on.
  const tick = useRef<() => void>(undefined);
  tick.current = () => {
    if (busy || !library.path) return;
    autoSettings();
    if (checkEvery !== "off" && checkEvery !== "open" && checkDue())
      backgroundCheck();
  };
  useEffect(() => {
    const t = setTimeout(() => tick.current?.(), 20 * 1000);
    const i = setInterval(() => tick.current?.(), 5 * 60 * 1000);
    return () => {
      clearTimeout(t);
      clearInterval(i);
    };
  }, []);
  // Keep the saved results in step as updates, uninstalls and links change
  // them, without moving the time of the check itself.
  useEffect(() => {
    const last = saved();
    if (check && last)
      localStorage.setItem("lastcheck", JSON.stringify({ ...last, check }));
  }, [check]);
  async function install(names: string[]) {
    if (
      await askUpdate(
        names,
        names.flatMap((n) => results[n].folders),
      )
    )
      run("update", Object.fromEntries(names.map((n) => [n, results[n]])));
  }
  function askUpdate(names: string[], list: string[]) {
    return ask({
      kind: "update",
      title:
        names.length === 1
          ? `Update ${names[0]}?`
          : `Update ${names.length} addons?`,
      action: names.length === 1 ? "Update" : `Update ${names.length}`,
      body: (
        <>
          <p className="mt-3 text-orange-300">
            Close World of Warcraft first. The game holds addon files open while
            it runs.
          </p>
          <p className="mt-3">
            {list.length === 1
              ? "This folder is"
              : `These ${list.length} folders are`}{" "}
            backed up, then replaced. You can restore the old version from
            Backups.
          </p>
          <ul className="folder-list">
            {list.map((f) => (
              <li key={f}>{f}</li>
            ))}
          </ul>
        </>
      ),
    });
  }
  return (
    <div className="flex min-h-screen">
      <aside className="sticky top-0 flex flex-col h-screen overflow-y-auto p-4 w-[205px] shrink-0">
        <div className="flex items-center gap-2 px-2 mt-3 mb-12 text-lg font-bold">
          <img src="/forge.png" width="31" />
          TuxForge
        </div>
        <small className="px-3 mb-3">Workspace</small>
        {sidebar.map((i) => {
          const p = pages[i],
            Icon = icons[i];
          return (
            <button
              className={page === i ? "active" : ""}
              key={p}
              disabled={!!busy}
              onClick={() => {
                go(i);
                review(undefined);
                say("");
                if (i === 1 && !projects.length) run("catalogue");
              }}
            >
              <Icon />
              {p}
            </button>
          );
        })}
        <div className="mt-auto px-2 pt-10">
          {library.path && (
            <button
              className="play mb-4"
              disabled={launching}
              onClick={play}
              title="Opens Battle.net on WoW Forever, ready to press Play"
            >
              <Play />
              {launching ? "Starting…" : "Play"}
            </button>
          )}
          <div className="flex gap-2 items-center text-sm font-semibold">
            <Compass className="text-orange-300" />
            WoW Forever {game?.version}
          </div>
          <p className="ml-7">
            Interface {iface}
            {game && !game.detected && " · not detected"}
          </p>
        </div>
      </aside>
      <main className="flex-1 min-w-0 px-8 py-9">
        {/* Settings shows the same notice beside its check button. */}
        {page !== 3 && <AppUpdateBanner u={appUpdate} />}
        <header className="flex items-center justify-between mb-7">
          <h1>{pages[page]}</h1>
          {page === 0 && (
            <div className="flex gap-2 items-center">
              {checkedAt && busy !== "check" && (
                <p
                  className="mr-2"
                  title={new Date(checkedAt).toLocaleString()}
                >
                  Checked {ago(checkedAt)}
                </p>
              )}
              <button
                className={
                  "relative overflow-hidden" +
                  (busy === "check" ? " checking" : "")
                }
                disabled={!!busy || !library.path}
                onClick={() => run("check", official ? "official" : "public")}
                title={
                  busy === "check" && progress?.name
                    ? "Checking " + progress.name
                    : undefined
                }
              >
                {busy === "check" && (
                  <span
                    role="progressbar"
                    aria-label="Update check progress"
                    aria-valuemin={0}
                    aria-valuemax={progress?.total || 1}
                    aria-valuenow={progress?.done ?? 0}
                    className="progress"
                    style={{
                      width: progress?.total
                        ? (100 * progress.done) / progress.total + "%"
                        : "0%",
                    }}
                  />
                )}
                <RefreshCw
                  className={
                    "relative " + (busy === "check" ? "animate-spin" : "")
                  }
                />
                <span className="relative tabular-nums">
                  {busy === "check" && progress?.total
                    ? "Checking " +
                      Math.min(progress.done + 1, progress.total) +
                      " of " +
                      progress.total
                    : "Check for updates"}
                </span>
              </button>
              <button
                disabled={!!busy || !all.length}
                className="primary"
                onClick={() => install(all)}
              >
                <ArrowDownToLine />
                Update all {all.length || ""}
              </button>
            </div>
          )}
        </header>
        {(busy || message) && (
          <div role="status" className="panel p-4 mb-4 break-words">
            {busy
              ? (
                  {
                    catalogue: "Loading Forever projects…",
                    preview: "Checking release, folders and dependencies…",
                    install: "Verifying and installing addon…",
                    check: "Checking CurseForge and validating downloads…",
                    update: "Verifying and applying updates…",
                    restore: "Restoring backup…",
                    settings_backup: "Backing up saved settings…",
                    settings_restore: "Restoring saved settings…",
                    import: progress?.total
                      ? "Installing " +
                        Math.min(progress.done + 1, progress.total) +
                        " of " +
                        progress.total +
                        (progress.name ? " · " + progress.name : "") +
                        "…"
                      : "Installing addons…",
                  } as Record<string, string>
                )[busy] || "Working…"
              : message}
          </div>
        )}
        {!page && (
          <>
            <div className="grid grid-cols-3 gap-3 mb-7">
              {["Installed", "Updates", "Backups"].map((label, i) => (
                <div className="panel px-5 py-4" key={label}>
                  <small>{label}</small>
                  <div className="text-3xl font-semibold mt-1">
                    {
                      [
                        listed.filter((a) => a.compatible).length,
                        check ? all.length : "—",
                        library.history.length,
                      ][i]
                    }
                  </div>
                </div>
              ))}
            </div>
            {!!library.health?.length && (
              <section className="panel health p-4 mb-4">
                <div className="name text-orange-300 mb-2">
                  <Stethoscope />
                  {library.health.length === 1
                    ? "1 problem with your addons"
                    : library.health.length + " problems with your addons"}
                </div>
                <ul>
                  {library.health.map((h, i) => {
                    const [title, detail] = healthText(h);
                    return (
                      <li key={i}>
                        <div className="min-w-0">
                          <div className="text-zinc-200">{title}</div>
                          <p>{detail}</p>
                        </div>
                        {(h.kind === "misnamed" || h.kind === "nested") &&
                          h.fixable && (
                            <button
                              disabled={!!busy}
                              onClick={() => run("health_fix", h.folder)}
                            >
                              Fix
                            </button>
                          )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            )}
            <LuaErrors
              refresh={library}
              owner={(folder) => {
                const f = folder.toLowerCase();
                const a = library.addons.find((a) =>
                  foldersOf(a).some((n) => n.toLowerCase() === f),
                );
                return a && { name: a.name, version: a.version };
              }}
              hasUpdate={(n) => !!results[n]?.newer && !results[n]?.held}
              onUpdate={(n) => install([n])}
              busy={!!busy}
            />
            {(() => {
              const failed = Object.entries(results).filter(([, f]) => f.error);
              if (!failed.length) return null;
              return (
                <section className="panel p-4 mb-4">
                  <button
                    className="name text-orange-300"
                    aria-expanded={showFailed}
                    onClick={() => toggleFailed(!showFailed)}
                  >
                    <ChevronDown />
                    {failed.length} {failed.length === 1 ? "addon" : "addons"}{" "}
                    couldn't be checked
                  </button>
                  {showFailed &&
                    failed.map(([n, f]) => (
                      <p key={n} className="break-words">
                        <span className="text-zinc-200">
                          {n.replace("_", " ")}
                        </span>{" "}
                        · {f.error}
                      </p>
                    ))}
                </section>
              );
            })()}
            <div className="flex flex-wrap justify-between items-center gap-3 mb-4">
              <label className="flex items-center gap-2">
                <Search />
                <input
                  placeholder="Filter addons"
                  value={filter}
                  onChange={(e) => search(e.target.value)}
                />
              </label>
              <AddonListTools
                missing={missing}
                busy={!!busy}
                official={official}
                enabled={!!library.path}
                run={run}
              >
                <button disabled={!!busy} onClick={() => run("scan")}>
                  <HardDrive />
                  Rescan
                </button>
              </AddonListTools>
            </div>
            <div className="flex flex-wrap items-center gap-2 mb-4">
              {views.map(([id, label, test]) => {
                const count = listed.filter(test).length;
                if (id !== "all" && id !== view && !count) return null;
                return (
                  <button
                    key={id}
                    className={"chip " + (view === id ? "active" : "")}
                    aria-pressed={view === id}
                    onClick={() => choose(id)}
                  >
                    {label} <span className="text-zinc-400">{count}</span>
                  </button>
                );
              })}
              <label className="ml-auto flex items-center gap-2">
                <small>Sort</small>
                <Select
                  label="Sort"
                  value={order}
                  options={[
                    ["name", "Name"],
                    ["recent", "Recently updated"],
                  ]}
                  onChange={(v) => {
                    sortBy(v);
                    localStorage.setItem("sort", v);
                  }}
                />
              </label>
            </div>
            <section className="panel overflow-hidden">
              <div className="row heading">
                {["Addon", "Installed", "Release", "Status"].map((v) => (
                  <small key={v}>{v}</small>
                ))}
              </div>
              {view === "other" && (
                <p className="px-5 py-4 text-zinc-400">
                  These folders are made for retail or Classic, not WoW Forever,
                  so the game skips them unless Load out of date AddOns is
                  ticked. You can remove them from the AddOns folder.
                </p>
              )}
              {listed
                .filter(
                  (a) =>
                    inView(a) &&
                    a.name.toLowerCase().includes(filter.toLowerCase()),
                )
                .sort((a, b) =>
                  order === "recent"
                    ? b.modified - a.modified
                    : a.name.localeCompare(b.name),
                )
                .map((a) => {
                  const n = a.name,
                    f = results[n],
                    Icon =
                      n === "Questie"
                        ? ScrollText
                        : n === "GatherMate2"
                          ? Map
                          : Database;
                  // Questie's requested contract and QuestieDB's provided one
                  // can differ and still be compatible, so pair them whenever
                  // both have updates and either contract changes.
                  const pair = ["Questie", "QuestieDB"];
                  const paired =
                    pair.includes(n) &&
                    pair.every((x) => results[x]?.newer) &&
                    pair.some(
                      (x) =>
                        results[x].contract !==
                        library.addons.find((b) => b.name === x)?.contract,
                    );
                  return (
                    <article key={n}>
                      <div className="row">
                        <button
                          className="name"
                          onClick={() => expand(open === n ? "" : n)}
                        >
                          <span
                            className={
                              n.startsWith("Quest") ? "purple" : "green"
                            }
                          >
                            <Icon />
                          </span>
                          {n.replace("_", " ")}
                          <ChevronDown />
                        </button>
                        <span>
                          {a.version || "Unknown"}
                          {lacking(a).length > 0 && (
                            <small className="block text-orange-300">
                              Missing {lacking(a).join(", ")}
                            </small>
                          )}
                        </span>
                        <span>
                          {f?.version || "—"}
                          {f?.release && f.release !== "stable" && (
                            <small className="block text-sky-300">
                              {cap(f.release)}
                            </small>
                          )}
                          {f?.outdated && (
                            <small
                              className="block text-orange-300"
                              title="No release targets your client yet. This one was built for an earlier Forever patch."
                            >
                              Out of date
                            </small>
                          )}
                        </span>
                        {f?.newer ? (
                          <button
                            className="primary"
                            disabled={!!busy}
                            onClick={() =>
                              install(
                                paired
                                  ? all.filter((x) =>
                                      ["Questie", "QuestieDB"].includes(x),
                                    )
                                  : [n],
                              )
                            }
                          >
                            {paired ? "Update pair" : "Update"}
                          </button>
                        ) : (
                          <button
                            className={"status " + (f?.version ? "ok" : "")}
                            onClick={() => expand(n)}
                          >
                            {!a.project
                              ? "Unmapped"
                              : f?.held === "skipped"
                                ? "Skipped " + check?.results[n]?.version
                                : f?.held || holds[n]?.pin
                                  ? "Pinned"
                                  : f?.needs
                                    ? cap(f.needs) + " only"
                                    : f?.error
                                      ? "Review"
                                      : f?.version
                                        ? "Current"
                                        : a.compatible
                                          ? "Not checked"
                                          : "Check TOC"}
                          </button>
                        )}
                      </div>
                      {(open === n || f?.error) && (
                        <div className="details">
                          <p>
                            {a.toc} ·{" "}
                            {a.outdated
                              ? "Out of date · declares an earlier Forever interface"
                              : a.compatible
                                ? "Supports " + iface
                                : "Unsupported interface"}{" "}
                            {a.camelot !== null &&
                              " · Camelot " +
                                (a.camelot ? iface : "incompatible")}
                          </p>
                          <p>
                            {a.project
                              ? "CurseForge #" +
                                a.project +
                                (a.linked ? " (linked by you)" : "")
                              : "No verified project ID"}{" "}
                            {a.contract &&
                              " · QuestieDB contract " + a.contract}{" "}
                            {a.requires && " · Requires " + a.requires}
                          </p>
                          {partsOf(a).length > 0 && (
                            <p>Includes {partsOf(a).join(", ")}</p>
                          )}
                          {a.bundle && (
                            <p>
                              Managed release #{a.bundle.file} ·{" "}
                              {a.bundle.folders.join(", ")}
                            </p>
                          )}
                          {f?.folders && (
                            <p>Archive contains {f.folders.join(", ")}</p>
                          )}
                          {f?.newer && f.changelog && (
                            <details className="mt-2">
                              <summary className="cursor-pointer text-zinc-200">
                                What's new in {f.version}
                              </summary>
                              <p className="mt-2 whitespace-pre-wrap max-h-72 overflow-auto">
                                {f.changelog}
                              </p>
                            </details>
                          )}
                          {f?.error && (
                            <p className="text-orange-300">{f.error}</p>
                          )}
                          {f?.needs && a.project && (
                            <div className="flex items-center gap-3 mt-2">
                              <p>
                                This addon only publishes {f.needs} releases.
                                They're less tested than stable ones.
                              </p>
                              <button
                                className="primary shrink-0"
                                disabled={!!busy}
                                onClick={() => setChannel(a.project!, f.needs!)}
                              >
                                Allow {f.needs} releases
                              </button>
                            </div>
                          )}
                          {!a.project && (
                            <LinkPanel
                              name={n}
                              official={official}
                              busy={!!busy}
                              link={(target) =>
                                run("link", { name: n, target, official })
                              }
                            />
                          )}
                          <div className="flex flex-wrap gap-2 mt-3">
                            {a.project && (
                              <label>
                                <small>Releases</small>
                                <Select
                                  label={"Release channel for " + n}
                                  disabled={!!busy}
                                  value={
                                    library.channels?.[a.project] ?? "stable"
                                  }
                                  options={CHANNELS}
                                  onChange={(v) => setChannel(a.project!, v)}
                                />
                              </label>
                            )}
                            {a.project && (
                              <button
                                disabled={!!busy}
                                title={
                                  holds[n]?.pin
                                    ? undefined
                                    : "Keep this version: updates aren't offered until you unpin"
                                }
                                onClick={() =>
                                  hold(n, { ...holds[n], pin: !holds[n]?.pin })
                                }
                              >
                                {holds[n]?.pin ? <PinOff /> : <Pin />}
                                {holds[n]?.pin ? "Unpin" : "Pin version"}
                              </button>
                            )}
                            {f?.newer && (
                              <button
                                disabled={!!busy}
                                title="Ignore this release; a later one is offered again"
                                onClick={() =>
                                  hold(n, { ...holds[n], skip: f.file })
                                }
                              >
                                <SkipForward />
                                Skip {f.version}
                              </button>
                            )}
                            {f?.held === "skipped" && (
                              <button
                                disabled={!!busy}
                                onClick={() =>
                                  hold(n, { ...holds[n], skip: undefined })
                                }
                              >
                                <SkipForward />
                                Stop skipping
                              </button>
                            )}
                            {a.linked && (
                              <button
                                disabled={!!busy}
                                onClick={() => run("unlink", n)}
                              >
                                <Unlink />
                                Unlink
                              </button>
                            )}
                            <button
                              disabled={!!busy}
                              onClick={() => abandon(a)}
                            >
                              <Trash2 />
                              Uninstall
                            </button>
                          </div>
                        </div>
                      )}
                    </article>
                  );
                })}
              {!listed.length && (
                <p className="p-6">
                  No addons detected. Check the installation path in Settings.
                </p>
              )}
            </section>
            <p className="mt-5 flex items-center gap-2">
              <ShieldCheck />
              {official
                ? check
                  ? "Verified Forever 1.60.1 · CurseForge type " + check.kind
                  : "Official CurseForge API · Key required"
                : "Keyless · CFWidget receives project IDs · CurseForge downloads · Forever 1.60.1"}
            </p>
          </>
        )}
        {page === 4 && <Talents enabled={!!library.path} />}
        {page === 5 && <Characters enabled={!!library.path} />}
        {page === 6 && <Sessions enabled={!!library.path} />}
        {page === 7 && <Progress enabled={!!library.path} />}
        {page === 1 && (
          <Discover
            projects={projects}
            plan={plan}
            installed={new Set(library.addons.map((a) => a.project))}
            busy={busy}
            official={official}
            iface={iface}
            enabled={!!library.path}
            run={run}
            clear={() => review(undefined)}
          />
        )}
        {page === 2 && (
          <>
            <p className="mb-5">
              Restoring a backup saves the current folders for undo.
              {!!library.history.length &&
                " " +
                  library.history.length +
                  (library.history.length === 1 ? " backup" : " backups") +
                  " · " +
                  bytes.format(
                    library.history.reduce((t, b) => t + b.size, 0),
                  ) +
                  " in total."}
            </p>
            {!library.history.length && (
              <div className="panel p-6">
                Your first update will create a backup here.
              </div>
            )}
            {library.history.map((b) => (
              <section
                className="panel p-5 mb-3 flex justify-between items-center"
                key={b.id}
              >
                <div className="min-w-0">
                  {new Date(+b.id).toLocaleString()}
                  <span className="ml-3 text-sm text-zinc-400">
                    {bytes.format(b.size)}
                  </span>
                  <p>{describe(b)}</p>
                </div>
                <div className="flex gap-2 shrink-0">
                  <button
                    disabled={!!busy}
                    onClick={async () => {
                      const yes = await ask({
                        kind: "restore",
                        title: b.removed
                          ? "Reinstall these addons?"
                          : "Restore this backup?",
                        action: b.removed ? "Reinstall" : "Restore",
                        body: (
                          <>
                            <p className="mt-3 text-orange-300">
                              Close World of Warcraft first.
                            </p>
                            <p className="mt-3">
                              {new Date(+b.id).toLocaleString()} ·{" "}
                              {bytes.format(b.size)}
                            </p>
                            <p className="break-words">{describe(b)}</p>
                          </>
                        ),
                      });
                      if (yes) run("restore", b.id);
                    }}
                  >
                    <RotateCcw />
                    {b.removed ? "Reinstall" : "Restore"}
                  </button>
                  <button
                    disabled={!!busy}
                    aria-label="Delete backup"
                    onClick={() => condemn(b)}
                  >
                    <Trash2 />
                    Delete
                  </button>
                </div>
              </section>
            ))}
            <h2 className="mt-8 mb-1">Saved settings (WTF)</h2>
            <p className="mb-4">
              UI layouts, keybindings and addon settings. Not included in the
              addon backups above.
            </p>
            <button
              className="mb-3"
              disabled={!!busy || !library.path}
              onClick={() => run("settings_backup")}
            >
              <HardDrive />
              Back up settings now
            </button>
            {(library.settings ?? []).map((b) => (
              <section
                className="panel p-5 mb-3 flex justify-between items-center"
                key={b.id}
              >
                <div>
                  {new Date(+b.id).toLocaleString()}
                  <span className="ml-3 text-sm text-zinc-400">
                    {bytes.format(b.size)}
                    {b.auto ? " · automatic" : ""}
                  </span>
                </div>
                <div className="flex gap-2 shrink-0">
                  <button
                    disabled={!!busy}
                    onClick={() => confirmSettings({ ...b, restore: true })}
                  >
                    <RotateCcw />
                    Restore
                  </button>
                  <button
                    disabled={!!busy}
                    aria-label="Delete settings backup"
                    onClick={() => confirmSettings({ ...b, restore: false })}
                  >
                    <Trash2 />
                    Delete
                  </button>
                </div>
              </section>
            ))}
            {settingsAction && (
              <Confirm
                restore={settingsAction.restore}
                title={
                  settingsAction.restore
                    ? "Restore these saved settings?"
                    : "Delete this settings backup?"
                }
                action={
                  settingsAction.restore ? "Restore settings" : "Delete backup"
                }
                busy={!!busy}
                onCancel={() => confirmSettings(undefined)}
                onConfirm={() => {
                  const { id, restore } = settingsAction;
                  confirmSettings(undefined);
                  run(restore ? "settings_restore" : "settings_delete", id);
                }}
              >
                <p className="mt-3">
                  {new Date(+settingsAction.id).toLocaleString()} ·{" "}
                  {bytes.format(settingsAction.size)}
                </p>
                {settingsAction.restore ? (
                  <>
                    <p className="mt-3 text-orange-300">
                      Exit WoW completely first. WoW saves settings on /reload
                      and logout, so a running game would overwrite them.
                    </p>
                    <p className="mt-3">
                      Your current settings are backed up first, so you can undo
                      this.
                    </p>
                  </>
                ) : (
                  <p className="mt-3 text-orange-300">
                    This backup is removed permanently.
                  </p>
                )}
              </Confirm>
            )}
            {doomed && (
              <Confirm
                title="Delete this backup?"
                action="Delete backup"
                busy={!!busy}
                onCancel={() => condemn(undefined)}
                onConfirm={() => {
                  condemn(undefined);
                  run("delete", doomed.id);
                }}
              >
                <p className="mt-3">
                  {new Date(+doomed.id).toLocaleString()} ·{" "}
                  {bytes.format(doomed.size)}
                </p>
                <p className="break-words">{describe(doomed)}</p>
                <p className="mt-3 text-orange-300">
                  These folders are removed permanently. You won't be able to
                  restore this version afterwards.
                </p>
              </Confirm>
            )}
          </>
        )}
        {page === 3 && (
          <fieldset disabled={!!busy}>
            <section className="panel p-6 mb-5">
              <h2>Installation</h2>
              <p>
                Your WoW Forever AddOns folder. Auto-detect looks in Steam,
                Lutris and Wine prefixes. Otherwise choose your World of
                Warcraft folder with Browse, or paste its path.
              </p>
              <textarea
                className="w-full my-4"
                value={path}
                rows={3}
                onChange={(e) => edit(e.target.value)}
              />
              <div className="flex gap-3">
                <button onClick={() => run("path", path)} className="primary">
                  Save path
                </button>
                <button onClick={() => run("detect")}>Auto-detect</button>
                <button onClick={browse}>Browse…</button>
              </div>
            </section>
            <section className="panel p-6 mb-5">
              <h2>Closing the window</h2>
              {(
                [
                  [true, "Minimize to the tray"],
                  [false, "Quit TuxForge"],
                ] as const
              ).map(([on, label]) => (
                <label
                  key={label}
                  className="flex items-center gap-3 mt-3 cursor-pointer"
                >
                  <input
                    type="radio"
                    name="close"
                    style={{ width: "auto" }}
                    disabled={!tray?.available}
                    checked={
                      !!tray &&
                      (tray.available ? tray.closeToTray : false) === on
                    }
                    onChange={() => chooseTray(on)}
                  />
                  {label}
                </label>
              ))}
              <p className="mt-2">
                {tray && !tray.available
                  ? "Your desktop has no system tray, so closing the window quits TuxForge."
                  : "In the tray, TuxForge keeps running: use its tray icon's menu to show the window again or quit."}
              </p>
            </section>
            <section className="panel p-6 mb-5">
              <h2>Updates and backups</h2>
              <div className="flex items-center gap-3 mt-3">
                <span>Check for addon updates</span>
                <Select
                  label="Check for addon updates"
                  value={checkEvery}
                  options={[
                    ["off", "Only when I ask"],
                    ["open", "When TuxForge opens"],
                    ...[3, 6, 12].map((h): [number, string] => [
                      h,
                      `Every ${h} hours`,
                    ]),
                  ]}
                  onChange={(v) => {
                    localStorage.setItem("checkevery", v);
                    chooseCheckEvery(v);
                  }}
                />
              </div>
              <p className="mt-2">
                {checkEvery === "off"
                  ? "Use Check for updates on My addons."
                  : checkEvery === "open"
                    ? "Skipped if the last check was under 30 minutes ago; its results are shown instead."
                    : "While TuxForge runs, also from the tray. When it isn't in front, a notification tells you about new updates."}
              </p>
              <label
                className={
                  "flex items-center gap-3 mt-4 " +
                  (checkEvery === "off" ? "opacity-50" : "cursor-pointer")
                }
              >
                <input
                  type="checkbox"
                  style={{ width: "auto" }}
                  disabled={checkEvery === "off"}
                  checked={autoInstall && checkEvery !== "off"}
                  onChange={(e) => {
                    localStorage.setItem(
                      "autoinstall",
                      e.target.checked ? "1" : "0",
                    );
                    chooseAutoInstall(e.target.checked);
                  }}
                />
                Install updates automatically when WoW isn't running
              </label>
              <p className="mt-2">
                Each addon is backed up first, as always, so you can undo it in
                Backups. Pinned and skipped updates are left alone. Off, checks
                only tell you; nothing is installed until you choose Update.
              </p>
              <div className="flex items-center gap-3 mt-4">
                <span>Back up saved settings automatically</span>
                <Select
                  label="Back up saved settings automatically"
                  value={settingsEvery}
                  options={[
                    [0, "Never"],
                    [1, "Every day"],
                    [7, "Every week"],
                  ]}
                  onChange={(v) => {
                    localStorage.setItem("settingsauto", v);
                    chooseSettingsEvery(Number(v));
                  }}
                />
              </div>
              <p className="mt-2">
                Your UI layouts, keybindings and addon settings, kept in
                Backups. The latest 10 automatic backups are kept; ones you make
                yourself are never deleted automatically.
              </p>
              <div className="flex items-center gap-3 mt-4">
                <span>Delete backups automatically</span>
                <Select
                  label="Delete backups automatically"
                  value={pruneDays}
                  options={[
                    [0, "Never"],
                    ...[7, 14, 30, 60, 90].map((d): [number, string] => [
                      d,
                      `Older than ${d} days`,
                    ]),
                  ]}
                  onChange={(v) => {
                    localStorage.setItem("prunedays", v);
                    choosePruneDays(Number(v));
                  }}
                />
              </div>
              <p className="mt-2">
                Runs when TuxForge opens. Covers addon and saved-settings
                backups, always keeping your newest settings backup. Deleted
                backups can't be restored.
              </p>
            </section>
            <section className="panel p-6">
              <h2 className="flex gap-2 items-center">
                <Lock />
                Update source
              </h2>
              <Select
                label="Update source"
                className="my-4 p-3"
                value={official ? "official" : "public"}
                options={[
                  ["public", "CFWidget + CurseForge downloads (no key)"],
                  ["official", "Official CurseForge API (key required)"],
                ]}
                onChange={(v) => {
                  localStorage.setItem("provider", v);
                  chooseOfficial(v === "official");
                  verified(undefined);
                  // Results from the other source don't carry over.
                  localStorage.removeItem("lastcheck");
                  stamp(undefined);
                  say("");
                }}
              />
              <p>
                Checks download stable archives to verify interface {iface},
                read from your installed client. When no release targets it yet,
                the newest one for an earlier Forever patch is offered and
                marked Out of date. Optional tracing and Retail storage folders
                are skipped.
              </p>
              {!official ? (
                <p>
                  CFWidget is a third-party index. It receives project IDs and
                  may lag behind CurseForge. No wallet access is needed.
                </p>
              ) : (
                <>
                  <p>
                    Your CurseForge API key is stored by Linux Secret Service.
                  </p>
                  <label className="my-4">
                    <input
                      type="password"
                      autoComplete="off"
                      value={key}
                      placeholder="Enter API key"
                      onChange={(e) => secret(e.target.value)}
                    />
                  </label>
                  <div className="flex gap-3">
                    <button
                      disabled={!key.trim()}
                      className="primary"
                      onClick={() => run("key", key)}
                    >
                      Save key
                    </button>
                    <button
                      onClick={async () => {
                        const yes = await ask({
                          kind: "key",
                          title: "Remove the stored key?",
                          action: "Remove key",
                          body: (
                            <p className="mt-3">
                              Your CurseForge API key is removed from the Linux
                              keyring. Paste it again here to use CurseForge.
                            </p>
                          ),
                        });
                        if (yes) run("key", "");
                      }}
                    >
                      Remove key
                    </button>
                  </div>
                </>
              )}
            </section>
            <AppUpdateSettings u={appUpdate} />
          </fieldset>
        )}
        {leaving &&
          (() => {
            const folders = foldersOf(leaving);
            // Installed addons that declare a dependency on a removed folder.
            const broken = library.addons.filter(
              (o) =>
                !folders.includes(o.name) &&
                o.requires.split(",").some((d) => folders.includes(d.trim())),
            );
            return (
              <Confirm
                title={"Uninstall " + leaving.name + "?"}
                action="Uninstall"
                busy={!!busy}
                onCancel={() => abandon(undefined)}
                onConfirm={() => {
                  abandon(undefined);
                  run("uninstall", leaving.name);
                }}
              >
                <p className="mt-3">
                  {leaving.version || "Unknown version"} · Removes{" "}
                  {folders.length === 1
                    ? "1 folder"
                    : folders.length + " folders"}
                  : {folders.join(", ")}
                </p>
                {!!broken.length && (
                  <p className="mt-3 text-orange-300">
                    {broken.map((o) => o.name).join(", ")}{" "}
                    {broken.length === 1 ? "requires" : "require"} it and will
                    stop working.
                  </p>
                )}
                <p className="mt-3">
                  Close WoW first. The folders move to Backups, where you can
                  reinstall them
                  {pruneDays
                    ? " until they're deleted automatically after " +
                      pruneDays +
                      " days."
                    : "."}{" "}
                  Saved settings in WTF are kept.
                </p>
              </Confirm>
            );
          })()}
      </main>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(
  <>
    <App />
    <AskHost />
  </>,
);
