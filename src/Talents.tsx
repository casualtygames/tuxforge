import { useEffect, useState } from "react";
import { ask } from "./Ask";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  Plus,
  Trash2,
  Copy,
  ClipboardPaste,
  RotateCcw,
  ExternalLink,
  Search,
} from "lucide-react";
import {
  decodeLink,
  autoOrder,
  slug,
  prereqsMet,
  encodeGameCode,
  isIcyVeins,
  pointSplit,
  type Prereq,
} from "./buildImport";

type Talent = {
  id: number;
  name: string | null;
  tier: number;
  column: number;
  ranks: number;
  icon: number;
  spells: number[];
  requires: Prereq[];
  /** The classic talent this replaces, for converting older builds. */
  legacy?: number | null;
  /** Tooltip text at each rank, from the game's spell descriptions. */
  descriptions?: (string | null)[];
};
type Tree = {
  id: number;
  name: string;
  class: number;
  order: number;
  icon: number;
  /** The tab's skill line, used by in-game build codes. */
  skill: number;
  talents: Talent[];
};
type Data = {
  build: string;
  /** Changes with the game's build and hotfixes. */
  stamp?: string;
  classes: { id: number; name: string; color: string }[];
  trees: Tree[];
  icons: Record<string, string>;
  backgrounds: Record<string, string>;
  unknown: number;
};
/** One point per entry, in the order they're spent from level 10. */
type Build = {
  id: string;
  name: string;
  class: number;
  order: number[];
  /** The site page the build was imported from, to open again later. */
  link?: string;
};
/** How a decoded build's order came about: as the source recorded it, from
 * a site's leveling order for the spec, or made up here. */
type How = "recorded" | "guided" | "made";
type Decoded = {
  name: string;
  class: number;
  order: number[];
  how: How;
  link?: string;
};
/** A published build found by lookup. */
type Found = {
  source: string;
  title: string;
  page: string;
  kind: string;
  link: string;
  about?: string;
  /** Points per tree as the site states them, e.g. "17 / 33 / 0". */
  split?: string;
  level?: number;
  /** A leveling order link for the build's main spec, to level it by. */
  order?: string | null;
};
type Lookup = {
  class: number;
  loading: boolean;
  builds: Found[];
  failed: string[];
};

const POINTS = 51;
// Grid cell and icon size in pixels, close to the in-game talent frame.
const CELL = 60;
const ICON = 40;
const FIRST_LEVEL = 10;
const CODE = "FFB1.";

function loadBuilds(): Build[] {
  try {
    const b = JSON.parse(localStorage.getItem("builds") ?? "[]");
    return Array.isArray(b) ? b : [];
  } catch {
    return [];
  }
}
const nameOf = (t: Talent) => t.name ?? "Unrevealed talent";

/** Replays an order and returns the index of the first point that breaks
 * the game's rules (-1 if it's all valid). */
function firstInvalid(order: number[], trees: Tree[]) {
  const talent = new Map<number, [Talent, Tree]>();
  for (const tree of trees)
    for (const t of tree.talents) talent.set(t.id, [t, tree]);
  const rank = new Map<number, number>();
  const spent = new Map<number, number>();
  for (let i = 0; i < order.length; i++) {
    const found = talent.get(order[i]);
    if (!found || i >= POINTS) return i;
    const [t, tree] = found;
    const r = rank.get(t.id) ?? 0;
    if (r >= t.ranks) return i;
    if ((spent.get(tree.id) ?? 0) < t.tier * 5) return i;
    if (!prereqsMet(t.requires, (id) => rank.get(id) ?? 0)) return i;
    rank.set(t.id, r + 1);
    spent.set(tree.id, (spent.get(tree.id) ?? 0) + 1);
  }
  return -1;
}

/** Sites a build's page can be opened on, by host. */
const SITES: Record<string, string> = {
  "talentsforever.com": "Talents Forever",
  "forevertalents.net": "ForeverTalent",
  "icy-veins.com": "Icy Veins",
};
/** A site page's https address, if it's on one of `SITES`. */
function siteLink(raw: string) {
  try {
    const text = raw.trim();
    const url = new URL(text.includes("://") ? text : "https://" + text);
    const host = url.hostname.replace(/^www\./, "");
    if (!SITES[host] || !/^https?:$/.test(url.protocol)) return undefined;
    url.protocol = "https:";
    return url.toString();
  } catch {
    return undefined;
  }
}
const siteName = (link: string) =>
  SITES[new URL(link).hostname.replace(/^www\./, "")] ?? "site";

/** The talent trees last shown, kept while the app runs so coming back to
 * the page shows them straight away. */
let shownTrees: Data | undefined;

/** Plan talent builds per class from the game's own talent data. */
export function Talents({ enabled }: { enabled: boolean }) {
  const [data, setData] = useState<Data | undefined>(shownTrees),
    [error, setError] = useState(""),
    [builds, keep] = useState<Build[]>(loadBuilds),
    [cls, chooseClass] = useState(
      Number(localStorage.getItem("talentclass")) || 1,
    ),
    [current, chooseBuild] = useState(
      localStorage.getItem("talentbuild") ?? "",
    ),
    [level, setLevel] = useState(
      Number(localStorage.getItem("talentlevel")) || 60,
    ),
    [code, setCode] = useState(""),
    [importing, setImporting] = useState(""),
    [note, setNote] = useState(""),
    [lookup, setLookup] = useState<Lookup | null>(null),
    [ingame, setIngame] = useState(localStorage.getItem("ingame") === "1"),
    [ingameError, setIngameError] = useState(""),
    [picks, setPicks] = useState<Picks>(loadPicks),
    [characters, setCharacters] = useState<Character[] | null>(null),
    [hover, setHover] = useState(0);
  // Show the trees last read straight away (kept in memory, or saved on
  // disk from an earlier run), then check in the background whether the
  // game changed since and take the new trees if it did.
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    const show = (d: Data) => {
      shownTrees = d;
      setData(d);
    };
    const call = <T,>(action: string) =>
      invoke<T>("execute", { action, args: null, progress: new Channel() });
    const saved = shownTrees
      ? Promise.resolve(shownTrees)
      : call<Data | null>("talents_cached")
          .then((d) => {
            if (live && d && !shownTrees) show(d);
            return d ?? undefined;
          })
          .catch(() => undefined);
    saved.then((had) => {
      if (!live) return;
      call<Data>("talents")
        .then((d) => {
          if (!live) return;
          setError("");
          if (had && had.stamp === d.stamp) return;
          show(d);
          if (had)
            setNote(
              d.build === had.build
                ? "Talent trees updated from your game's latest hotfixes."
                : "Talent trees updated for game build " + d.build + ".",
            );
        })
        .catch((e) => {
          if (!live) return;
          // Keep showing the saved trees if the game can't be read now.
          if (!had) setError(String(e));
        });
    });
    return () => {
      live = false;
    };
  }, [enabled]);
  // Builds saved before Forever's own trees were read use classic talent
  // IDs; convert them to the matching Forever talents.
  useEffect(() => {
    if (!data) return;
    const current = new Set(
      data.trees.flatMap((t) => t.talents.map((x) => x.id)),
    );
    const legacy = new Map<number, number>();
    for (const tree of data.trees)
      for (const t of tree.talents) if (t.legacy) legacy.set(t.legacy, t.id);
    let changed = false;
    const next = builds.map((b) => {
      if (b.order.every((id) => current.has(id))) return b;
      changed = true;
      return {
        ...b,
        order: b.order.map((id) =>
          current.has(id) ? id : (legacy.get(id) ?? id),
        ),
      };
    });
    if (changed) save(next);
  }, [data]);
  function choose(next: Picks) {
    localStorage.setItem("talentpicks", JSON.stringify(next));
    setPicks(next);
  }
  /** Sets which build a class's spec follows in game ("" for none). */
  function pickForClass(cls: number, spec: Spec, id: string) {
    choose({
      ...picks,
      classes: {
        ...picks.classes,
        [cls]: { ...picks.classes[cls], [spec]: id || undefined },
      },
    });
  }
  /** Sets a character's own build for a spec ("" for its class's). */
  function pickForCharacter(key: string, spec: Spec, id: string) {
    choose({
      ...picks,
      characters: {
        ...picks.characters,
        [key]: { ...picks.characters[key], [spec]: id || undefined },
      },
    });
  }
  // The characters the addon has seen, from its saved settings.
  function loadCharacters() {
    invoke<Character[]>("execute", {
      action: "ingame_characters",
      args: null,
      progress: new Channel(),
    })
      .then(setCharacters)
      .catch(() => setCharacters([]));
  }
  useEffect(() => {
    if (enabled && ingame) loadCharacters();
  }, [enabled, ingame]);
  // While the in-game addon is on, keep its plans in step with the chosen
  // builds.
  useEffect(() => {
    if (!data || !ingame) return;
    const timer = setTimeout(() => {
      invoke("execute", {
        action: "ingame_write",
        args: plansFor(data, builds, picks),
        progress: new Channel(),
      })
        .then(() => setIngameError(""))
        .catch((e) => setIngameError(String(e)));
    }, 400);
    return () => clearTimeout(timer);
  }, [data, ingame, builds, picks]);
  function toggleIngame(on: boolean) {
    setIngame(on);
    localStorage.setItem("ingame", on ? "1" : "0");
    if (!on)
      invoke("execute", {
        action: "ingame_remove",
        args: null,
        progress: new Channel(),
      })
        .then(() => setIngameError(""))
        .catch((e) => setIngameError(String(e)));
  }
  function save(next: Build[]) {
    localStorage.setItem("builds", JSON.stringify(next));
    keep(next);
  }
  if (!enabled)
    return <p>Choose your AddOns folder in Settings to read talent trees.</p>;
  if (error) return <p className="text-orange-300">{error}</p>;
  if (!data) return <p>Reading talent trees from your game…</p>;

  const trees = data.trees
    .filter((t) => t.class === cls)
    .sort((a, b) => a.order - b.order);
  const mine = builds.filter((b) => b.class === cls);
  const build = mine.find((b) => b.id === current) ?? mine[0];
  const order = build?.order ?? [];
  const rank = new Map<number, number>();
  const spent = new Map<number, number>();
  const treeOf = new Map<number, Tree>();
  const talentOf = new Map<number, Talent>();
  for (const tree of trees)
    for (const t of tree.talents) {
      treeOf.set(t.id, tree);
      talentOf.set(t.id, t);
    }
  for (const id of order) {
    rank.set(id, (rank.get(id) ?? 0) + 1);
    const tree = treeOf.get(id);
    if (tree) spent.set(tree.id, (spent.get(tree.id) ?? 0) + 1);
  }
  const have = Math.max(0, Math.min(level - FIRST_LEVEL + 1, POINTS));

  function update(next: number[]) {
    if (!build) return;
    save(builds.map((b) => (b.id === build.id ? { ...b, order: next } : b)));
  }
  function add(t: Talent) {
    setNote("");
    if (!build) {
      const b = newBuild([t.id]);
      if (firstInvalid(b.order, trees) !== -1) setNote("Not available yet.");
      else save([...builds, b]);
      return;
    }
    const next = [...order, t.id];
    if (firstInvalid(next, trees) === -1) update(next);
  }
  function remove(t: Talent) {
    setNote("");
    const at = order.lastIndexOf(t.id);
    if (at < 0) return;
    const next = order.filter((_, i) => i !== at);
    if (firstInvalid(next, trees) === -1) update(next);
    else
      setNote(
        "Other talents depend on that point. Remove those first, or reset the build.",
      );
  }
  function newBuild(first: number[] = []): Build {
    const b = {
      id: Date.now().toString(36),
      name: "Build " + (mine.length + 1),
      class: cls,
      order: first,
    };
    chooseBuild(b.id);
    localStorage.setItem("talentbuild", b.id);
    return b;
  }
  function exportCode() {
    if (!build) return;
    const text =
      CODE +
      btoa(
        JSON.stringify({
          c: build.class,
          n: build.name,
          o: build.order,
          ...(build.link ? { l: build.link } : {}),
        }),
      );
    setCode(text);
    navigator.clipboard?.writeText(text).catch(() => {});
  }
  /** Our own FFB1 code, or a link from a WoW Forever talent site. */
  async function decode(raw: string, guideLink?: string): Promise<Decoded> {
    if (isIcyVeins(raw)) {
      const v = await invoke<{
        class: string;
        order: number[];
        unknown: number;
      }>("execute", {
        action: "icy_veins_link",
        args: raw,
        progress: new Channel(),
      });
      const c = data!.classes.find((c) => slug(c.name) === v.class);
      if (!c) throw new Error("This game has no " + v.class + " class");
      const own = data!.trees.filter((t) => t.class === c.id);
      if (!v.unknown && firstInvalid(v.order, own) === -1)
        return {
          name: "Icy Veins " + c.name,
          class: c.id,
          order: v.order,
          how: "recorded",
        };
      // Talents changed since the guide: keep what still fits, reordered.
      const ranks = new Map<number, number>();
      for (const id of v.order) ranks.set(id, (ranks.get(id) ?? 0) + 1);
      const order = autoOrder(ranks, own);
      if (!order)
        throw new Error(
          "That build no longer fits this game version's talents",
        );
      return { name: "Icy Veins " + c.name, class: c.id, order, how: "made" };
    }
    if (raw.startsWith(CODE)) {
      const v = JSON.parse(atob(raw.slice(CODE.length)));
      return {
        name: String(v.n || "Imported build"),
        class: Number(v.c),
        order: (v.o as unknown[]).map(Number),
        how: "recorded",
        link: siteLink(String(v.l ?? "")),
      };
    }
    const d = decodeLink(raw, data!.trees, data!.classes);
    const own = data!.trees.filter((t) => t.class === d.class);
    // The link's own order, or else a leveling order for its spec.
    let guide = d.order ?? [];
    let how: How = d.order ? "recorded" : "made";
    if (!d.order && guideLink) {
      try {
        guide = decodeLink(guideLink, data!.trees, data!.classes).order ?? [];
        if (guide.length) how = "guided";
      } catch {
        guide = [];
      }
    }
    let order = autoOrder(d.ranks, own, guide);
    if (how === "recorded" && order && order.join() !== d.order!.join()) {
      // Some points weren't in the recorded order; they were added after.
      how = "guided";
    }
    if (!order) {
      order = autoOrder(d.ranks, own);
      how = "made";
    }
    if (!order) throw new Error("That build breaks Forever's talent rules");
    return { name: d.name, class: d.class, order, how };
  }
  function importCode() {
    importBuild(importing.trim()).then((ok) => ok && setImporting(""));
  }
  /** Imports a pasted code or link as a new build; false if it failed. */
  async function importBuild(raw: string, name?: string, guide?: string) {
    setNote("");
    try {
      const v = await decode(raw, guide);
      if (name) v.name = name;
      const own = data!.trees.filter((t) => t.class === v.class);
      if (!own.length || firstInvalid(v.order, own) !== -1)
        throw new Error("Doesn't fit this game version's talents");
      const b = {
        id: Date.now().toString(36),
        name: v.name.slice(0, 60),
        class: v.class,
        order: v.order,
        link: v.link ?? siteLink(raw),
      };
      if (v.how === "made")
        setNote(
          "Imported. The site doesn't record the order points were taken, so a leveling order was made: main tree first, lower tiers first. Rearrange it by removing and re-adding points.",
        );
      else if (v.how === "guided")
        setNote(
          "Imported, leveled in Talents Forever's leveling order for this spec where it fits the build; the rest goes main tree first, lower tiers first.",
        );
      else setNote("Imported with the site's leveling order.");
      save([...builds, b]);
      chooseClass(b.class);
      localStorage.setItem("talentclass", String(b.class));
      chooseBuild(b.id);
      localStorage.setItem("talentbuild", b.id);
      return true;
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e || "");
      setNote((message || "That isn't a build code or link") + ".");
      return false;
    }
  }
  function lookUp() {
    const name = slug(data!.classes.find((c) => c.id === cls)?.name ?? "");
    setLookup({ class: cls, loading: true, builds: [], failed: [] });
    invoke<{ builds: Found[]; failed: string[] }>("execute", {
      action: "lookup_builds",
      args: { class: name },
      progress: new Channel(),
    })
      .then((r) => setLookup({ class: cls, loading: false, ...r }))
      .catch((e) =>
        setLookup({
          class: cls,
          loading: false,
          builds: [],
          failed: [String(e)],
        }),
      );
  }
  const open = (url: string) =>
    invoke("execute", {
      action: "open_url",
      args: url,
      progress: new Channel(),
    }).catch((e) => setNote("Couldn't open the browser: " + String(e)));
  const icon = (id: number) =>
    data!.icons[id] ?? data!.icons[data!.unknown] ?? "";
  const total = order.length;
  const next = order.slice(have, have + 3);
  const color = data.classes.find((c) => c.id === cls)?.color;
  return (
    <>
      <div className="flex flex-wrap gap-2 mb-4">
        {data.classes.map((c) => (
          <button
            key={c.id}
            className={"chip " + (c.id === cls ? "active" : "")}
            aria-pressed={c.id === cls}
            style={{ color: c.color }}
            onClick={() => {
              chooseClass(c.id);
              localStorage.setItem("talentclass", String(c.id));
            }}
          >
            {c.name}
          </button>
        ))}
      </div>
      <div className="ingame mb-4">
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={ingame}
            onChange={(e) => toggleIngame(e.target.checked)}
          />
          Follow builds in game
        </label>
        <span className="text-xs text-zinc-400">
          {ingame
            ? "The ForeverAnvil addon shows your next talent for the build your active spec follows. Its panel appears while you have a point to spend. In the talent window the next talent glows blue when you can take it and grey until then, and a list beside it shows every talent still to take. After changing a build, type /reload in game. /fanvil or the minimap button turns the panel on or off."
            : "Adds a small ForeverAnvil addon that shows your next talent while you level."}
        </span>
        {ingameError && (
          <span className="text-xs text-orange-300">{ingameError}</span>
        )}
      </div>
      {ingame && (
        <InGame
          data={data}
          cls={cls}
          builds={builds}
          picks={picks}
          characters={characters}
          onPickClass={pickForClass}
          onPickCharacter={pickForCharacter}
          onRefresh={loadCharacters}
        />
      )}
      <div className="flex flex-wrap items-center gap-2 mb-4">
        <select
          aria-label="Build"
          value={build?.id ?? ""}
          onChange={(e) => {
            chooseBuild(e.target.value);
            localStorage.setItem("talentbuild", e.target.value);
          }}
        >
          {!mine.length && <option value="">No builds yet</option>}
          {mine.map((b) => (
            <option key={b.id} value={b.id}>
              {b.name}
            </option>
          ))}
        </select>
        {build && (
          <label>
            <input
              aria-label="Build name"
              style={{ width: 170 }}
              value={build.name}
              onChange={(e) =>
                save(
                  builds.map((b) =>
                    b.id === build.id
                      ? { ...b, name: e.target.value.slice(0, 60) }
                      : b,
                  ),
                )
              }
            />
          </label>
        )}
        <button onClick={() => save([...builds, newBuild()])}>
          <Plus />
          New
        </button>
        {build && (
          <>
            <button onClick={() => update([])}>
              <RotateCcw />
              Reset
            </button>
            <button onClick={exportCode}>
              <Copy />
              Copy code
            </button>
            <button
              disabled={!order.length}
              title="The build code format the game and talent sites use (final ranks only)"
              onClick={() => {
                const text = encodeGameCode(rank, trees);
                setCode(text);
                navigator.clipboard?.writeText(text).catch(() => {});
              }}
            >
              <Copy />
              Copy game code
            </button>
            {build.link && (
              <button
                title={
                  "Open the page this build was imported from: " + build.link
                }
                onClick={() => open(build.link!)}
              >
                <ExternalLink />
                Open on {siteName(build.link)}
              </button>
            )}
            <button
              onClick={async () => {
                const yes = await ask({
                  kind: "delete",
                  title: `Delete ${build.name}?`,
                  action: "Delete build",
                  body: (
                    <p className="mt-3 text-orange-300">
                      This build is removed permanently.
                    </p>
                  ),
                });
                if (yes) save(builds.filter((b) => b.id !== build.id));
              }}
            >
              <Trash2 />
              Delete
            </button>
          </>
        )}
      </div>
      {code && (
        <label className="mb-3">
          <input
            readOnly
            className="text-xs"
            value={code}
            onFocus={(e) => e.target.select()}
            aria-label="Build code (copied)"
          />
        </label>
      )}
      <div className="flex gap-2 mb-4">
        <label className="flex-1">
          <input
            className="text-xs"
            placeholder="Paste a build: an Icy Veins, Talents Forever or ForeverTalent link, an in-game v9_ code or a ForeverAnvil code"
            value={importing}
            onChange={(e) => setImporting(e.target.value)}
          />
        </label>
        <button disabled={!importing.trim()} onClick={importCode}>
          <ClipboardPaste />
          Import
        </button>
      </div>
      <BuildLookup
        className={data.classes.find((c) => c.id === cls)?.name ?? ""}
        result={lookup?.class === cls ? lookup : null}
        trees={data.trees}
        classes={data.classes}
        onLookUp={lookUp}
        onClose={() => setLookup(null)}
        onImport={(link, name, guide) => importBuild(link, name, guide)}
        onOpen={open}
      />
      {note && <p className="text-orange-300 mb-3">{note}</p>}
      <div className="flex items-center justify-between mb-3">
        <p>
          <span style={{ color }} className="font-semibold">
            {total} / {POINTS} points
          </span>{" "}
          · {trees.map((t) => spent.get(t.id) ?? 0).join(" / ")} · Click to add
          a point, right-click to remove the last one.
        </p>
        <label className="text-sm">
          My level
          <input
            type="number"
            min={1}
            max={60}
            style={{ width: 52 }}
            value={level}
            onChange={(e) => {
              const v = Math.max(1, Math.min(60, Number(e.target.value) || 1));
              setLevel(v);
              localStorage.setItem("talentlevel", String(v));
            }}
          />
        </label>
      </div>
      {build && level < 60 && total > have && (
        <p className="mb-3">
          Next:{" "}
          {next
            .map((id, i) => {
              const t = talentOf.get(id);
              return (
                "level " +
                (FIRST_LEVEL + have + i) +
                " " +
                (t ? nameOf(t) : "?")
              );
            })
            .join(" · ")}
        </p>
      )}
      <div className="flex flex-wrap gap-3 justify-center">
        {trees.map((tree) => {
          const tiers = Math.max(0, ...tree.talents.map((t) => t.tier)) + 1;
          const points = spent.get(tree.id) ?? 0;
          const at = (t: Talent) => ({
            x: (t.column + 0.5) * CELL,
            y: (t.tier + 0.5) * CELL,
          });
          const tip = tree.talents.find((t) => t.id === hover);
          return (
            <section key={tree.id} className="talent-tree">
              <h2>
                <img src={icon(tree.icon)} alt="" />
                {tree.name}
                <span>{points}</span>
              </h2>
              <div
                className="talent-grid"
                style={{
                  width: 4 * CELL,
                  height: tiers * CELL,
                  backgroundImage: data.backgrounds[tree.id]
                    ? `url(${data.backgrounds[tree.id]})`
                    : undefined,
                }}
              >
                <svg
                  className="talent-arrows"
                  width={4 * CELL}
                  height={tiers * CELL}
                  aria-hidden
                >
                  {tree.talents.flatMap((t) =>
                    t.requires.map((q) => {
                      const p = talentOf.get(q.id);
                      // Links from lower rows are alternatives, not drawn.
                      if (!p || p.tier > t.tier) return null;
                      const a = at(p),
                        b = at(t),
                        half = ICON / 2 + 3,
                        met = (rank.get(q.id) ?? 0) >= q.rank;
                      // Down the column, across the tier, or across then down.
                      const path =
                        p.column === t.column
                          ? `M${a.x},${a.y + half} V${b.y - half - 6}`
                          : p.tier === t.tier
                            ? `M${a.x + Math.sign(b.x - a.x) * half},${a.y} H${b.x - Math.sign(b.x - a.x) * (half + 6)}`
                            : `M${a.x + Math.sign(b.x - a.x) * half},${a.y} H${b.x} V${b.y - half - 6}`;
                      return (
                        <path
                          key={p.id + "-" + t.id}
                          d={path}
                          className={met ? "met" : ""}
                          markerEnd={`url(#${met ? "head-met" : "head"})`}
                        />
                      );
                    }),
                  )}
                  <defs>
                    {["head", "head-met"].map((id) => (
                      <marker
                        key={id}
                        id={id}
                        viewBox="0 0 10 10"
                        refX="2"
                        refY="5"
                        markerWidth="3.2"
                        markerHeight="3.2"
                        orient="auto"
                      >
                        <path
                          d="M0,0 L10,5 L0,10 z"
                          className={id === "head-met" ? "met" : ""}
                        />
                      </marker>
                    ))}
                  </defs>
                </svg>
                {tree.talents.map((t) => {
                  const r = rank.get(t.id) ?? 0;
                  const open =
                    points >= t.tier * 5 &&
                    prereqsMet(t.requires, (id) => rank.get(id) ?? 0);
                  const state =
                    r === t.ranks
                      ? "maxed"
                      : r || (open && total < POINTS)
                        ? "open"
                        : "locked";
                  const { x, y } = at(t);
                  return (
                    <button
                      key={t.id}
                      className={"talent " + state}
                      style={{ left: x - ICON / 2, top: y - ICON / 2 }}
                      aria-label={nameOf(t) + " " + r + " of " + t.ranks}
                      onMouseEnter={() => setHover(t.id)}
                      onMouseLeave={() => setHover(0)}
                      onFocus={() => setHover(t.id)}
                      onBlur={() => setHover(0)}
                      onClick={() => add(t)}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        remove(t);
                      }}
                    >
                      <img src={icon(t.icon)} alt="" draggable={false} />
                      <span className="rank">
                        {r}/{t.ranks}
                      </span>
                    </button>
                  );
                })}
                {tip &&
                  (() => {
                    const r = rank.get(tip.id) ?? 0;
                    const { x, y } = at(tip);
                    const due = order.indexOf(tip.id);
                    const right = tip.column < 2;
                    return (
                      <div
                        className="talent-tip"
                        style={{
                          // Lower rows open upward so the text stays in view.
                          ...(tip.tier >= 4
                            ? {
                                top: y + ICON / 2,
                                transform: "translateY(-100%)",
                              }
                            : { top: y - ICON / 2 }),
                          ...(right
                            ? { left: x + ICON / 2 + 8 }
                            : { right: 4 * CELL - x + ICON / 2 + 8 }),
                        }}
                      >
                        <strong>{nameOf(tip)}</strong>
                        <p>
                          Rank {r}/{tip.ranks}
                        </p>
                        {points < tip.tier * 5 && (
                          <p className="bad">
                            Requires {tip.tier * 5} points in {tree.name}
                          </p>
                        )}
                        {tip.requires
                          .filter((q) => !q.any)
                          .map((q) => {
                            const p = talentOf.get(q.id);
                            const ok = (rank.get(q.id) ?? 0) >= q.rank;
                            return (
                              <p key={q.id} className={ok ? "" : "bad"}>
                                Requires {q.rank} point{q.rank > 1 ? "s" : ""}{" "}
                                in {p ? nameOf(p) : "?"}
                              </p>
                            );
                          })}
                        {(() => {
                          const any = tip.requires.filter((q) => q.any);
                          if (!any.length) return null;
                          const ok = any.some(
                            (q) => (rank.get(q.id) ?? 0) >= q.rank,
                          );
                          const list = any
                            .map((q) => {
                              const p = talentOf.get(q.id);
                              return q.rank + " in " + (p ? nameOf(p) : "?");
                            })
                            .join(" or ");
                          return (
                            <p className={ok ? "" : "bad"}>Requires {list}</p>
                          );
                        })()}
                        {due >= 0 && (
                          <p className="when">
                            First point at level {FIRST_LEVEL + due}
                          </p>
                        )}
                        {!tip.name && (
                          <p className="when">
                            Name not released yet (spell {tip.spells[0]})
                          </p>
                        )}
                        {(() => {
                          const text = (rank: number) =>
                            tip.descriptions?.[rank - 1] ?? null;
                          const now = text(Math.max(r, 1));
                          const next =
                            r > 0 && r < tip.ranks ? text(r + 1) : null;
                          return (
                            <>
                              {now && <p className="desc">{now}</p>}
                              {next && next !== now && (
                                <>
                                  <p className="next">Next rank:</p>
                                  <p className="desc">{next}</p>
                                </>
                              )}
                            </>
                          );
                        })()}
                        <p className="hint">
                          {r < tip.ranks ? "Click to add" : ""}
                          {r < tip.ranks && r > 0 ? " · " : ""}
                          {r > 0 ? "Right-click to remove" : ""}
                        </p>
                      </div>
                    );
                  })()}
              </div>
            </section>
          );
        })}
      </div>
      {build && order.length > 0 && (
        <details className="panel p-4 mt-4">
          <summary className="cursor-pointer">Leveling order</summary>
          <ol className="mt-3 columns-3 text-sm">
            {order.map((id, i) => {
              const t = talentOf.get(id);
              const n = order.slice(0, i + 1).filter((x) => x === id).length;
              return (
                <li key={i} className={i < have ? "text-zinc-500" : ""}>
                  {FIRST_LEVEL + i}: {t ? nameOf(t) : "?"} {n}
                </li>
              );
            })}
          </ol>
        </details>
      )}
      <p className="mt-4 text-sm">
        Talent trees read from your game files (build {data.build}). Builds are
        saved on this computer.
      </p>
    </>
  );
}

/** Published builds for the chosen class: ForeverTalent's, looked up on
 * request, and Icy Veins' guides, which open in the browser and import from
 * their "Open in Calculator" links. */
function BuildLookup(props: {
  className: string;
  result: Lookup | null;
  trees: Tree[];
  classes: Data["classes"];
  onLookUp: () => void;
  onClose: () => void;
  onImport: (link: string, name: string, guide?: string) => void;
  onOpen: (url: string) => void;
}) {
  const { className, result, trees, classes } = props;
  const [kind, setKind] = useState("All");
  const kinds = [
    "All",
    "Leveling order",
    "Most popular",
    "Leveling",
    "PvE",
    "PvP",
  ].filter((k) => k === "All" || result?.builds.some((b) => b.kind === k));
  const shown = (result?.builds ?? []).filter(
    (b) => kind === "All" || b.kind === kind,
  );
  const own = trees.filter(
    (t) => t.class === classes.find((c) => c.name === className)?.id,
  );
  const split = (link: string) => {
    try {
      return pointSplit(decodeLink(link, trees, classes).ranks, own);
    } catch {
      return "";
    }
  };
  return (
    <section className="lookup mb-4">
      <div className="flex flex-wrap items-center gap-2">
        <strong>Find {className} builds</strong>
        <span className="flex-1" />
        {result && !result.loading && (
          <button className="chip" onClick={props.onClose}>
            Hide results
          </button>
        )}
        <button
          disabled={result?.loading}
          onClick={props.onLookUp}
          title="Reads published WoW Forever builds from Talents Forever and ForeverTalent"
        >
          <Search />
          {result?.loading
            ? "Looking up…"
            : result
              ? "Look up again"
              : "Look up builds"}
        </button>
      </div>
      {result && !result.loading && (
        <div className="mt-3">
          <div className="flex flex-wrap gap-2 mb-2">
            {kinds.map((k) => (
              <button
                key={k}
                className={"chip " + (k === kind ? "active" : "")}
                aria-pressed={k === kind}
                onClick={() => setKind(k)}
              >
                {k} (
                {
                  result.builds.filter((b) => k === "All" || b.kind === k)
                    .length
                }
                )
              </button>
            ))}
          </div>
          <div className="lookup-list">
            {shown.map((b) => {
              const mine = split(b.link);
              const stale = !!b.split && !!mine && mine !== b.split;
              return (
                <div key={b.kind + b.link} className="lookup-row">
                  <div className="flex-1 min-w-0">
                    <div>
                      {b.title} <span className="badge">{b.kind}</span>
                      {b.level && b.level < 60 && (
                        <span className="badge">level {b.level}</span>
                      )}
                    </div>
                    <div className="text-xs text-zinc-400">
                      {b.source}
                      {mine && " · " + mine}
                      {b.about && " · " + b.about}
                    </div>
                    {(stale || !mine) && (
                      <div className="text-xs text-orange-300">
                        Doesn't match this game version's talents
                      </div>
                    )}
                  </div>
                  <button
                    disabled={stale || !mine}
                    onClick={() =>
                      props.onImport(
                        b.link,
                        b.source + ": " + b.title,
                        b.order ?? undefined,
                      )
                    }
                  >
                    <ClipboardPaste />
                    Import
                  </button>
                  <button
                    className="chip"
                    title="Open this build on the site"
                    onClick={() => props.onOpen(siteLink(b.link) ?? b.page)}
                  >
                    <ExternalLink />
                    Page
                  </button>
                </div>
              );
            })}
          </div>
          {result.builds.length > 0 && (
            <p className="text-xs text-zinc-400 mt-2">
              Leveling orders import in the order players take the points. Other
              builds follow their spec's leveling order where it fits, and the
              rest goes main tree first, lower rows first.
            </p>
          )}
          {!result.builds.length && !result.failed.length && (
            <p className="text-zinc-400">No published builds found.</p>
          )}
          {result.failed.map((f) => (
            <p key={f} className="text-orange-300">
              Couldn't reach {f}
            </p>
          ))}
        </div>
      )}
    </section>
  );
}

/** Spec 1 is the game's Primary talents, 2 its Secondary. */
type Spec = 1 | 2;
const SPECS: Spec[] = [1, 2];
const SPEC_NAMES = { 1: "Primary", 2: "Secondary" };
type SpecPicks = { 1?: string; 2?: string };
/** Which build each spec follows in game: per class, and per character
 * where one has its own. */
type Picks = {
  classes: Record<number, SpecPicks>;
  characters: Record<string, SpecPicks>;
};
/** A character as the in-game addon last saw it. */
type Character = {
  key: string;
  name?: string;
  realm?: string;
  classID?: number;
  className?: string;
  level?: number;
  spec?: number;
  /** Applied ranks per talent, per spec ("1", "2"). */
  specs?: Record<string, Record<string, number>>;
  time?: number;
};

function loadPicks(): Picks {
  try {
    const v = JSON.parse(localStorage.getItem("talentpicks") ?? "{}");
    if (v && typeof v === "object" && "classes" in v)
      return { classes: v.classes ?? {}, characters: v.characters ?? {} };
    // Saved before both specs: one build per class, for Primary.
    const classes: Record<number, SpecPicks> = {};
    for (const [c, id] of Object.entries(v ?? {}))
      if (typeof id === "string") classes[Number(c)] = { 1: id };
    return { classes, characters: {} };
  } catch {
    return { classes: {}, characters: {} };
  }
}

/** The build a class's spec follows: the one chosen, or for Primary the
 * class's first build. */
function classBuild(picks: Picks, builds: Build[], cls: number, spec: Spec) {
  const own = builds.filter((b) => b.class === cls);
  return (
    own.find((b) => b.id === picks.classes[cls]?.[spec]) ??
    (spec === 1 ? own[0] : undefined)
  );
}
/** The build a character's spec follows: its own choice, or its class's. */
function characterBuild(
  picks: Picks,
  builds: Build[],
  ch: Character,
  spec: Spec,
) {
  const own = builds.filter((b) => b.class === ch.classID);
  return (
    own.find((b) => b.id === picks.characters[ch.key]?.[spec]) ??
    classBuild(picks, builds, ch.classID ?? 0, spec)
  );
}

/** How far applied ranks are through a build's order, read the way the
 * addon reads it: the n-th point in a talent is done once it has n ranks. */
function progress(order: number[], ranks: Record<string, number>) {
  const taken = new Map<number, number>();
  let followed = 0;
  let next: number | undefined;
  order.forEach((id, i) => {
    const n = (taken.get(id) ?? 0) + 1;
    taken.set(id, n);
    if ((ranks[id] ?? 0) >= n) {
      if (next === undefined) followed = i + 1;
    } else if (next === undefined) next = id;
  });
  let off = 0;
  for (const [id, r] of Object.entries(ranks))
    off += Math.max(0, r - (taken.get(Number(id)) ?? 0));
  return { followed, total: order.length, off, next };
}

/** What the in-game addon follows: for the chosen class, which build each
 * spec follows, and the characters the addon has seen, with how far each
 * is through its build and a build of its own if wanted. */
function InGame(props: {
  data: Data;
  cls: number;
  builds: Build[];
  picks: Picks;
  characters: Character[] | null;
  onPickClass: (cls: number, spec: Spec, id: string) => void;
  onPickCharacter: (key: string, spec: Spec, id: string) => void;
  onRefresh: () => void;
}) {
  const { data, cls, builds, picks, characters } = props;
  const own = builds.filter((b) => b.class === cls);
  const className = data.classes.find((c) => c.id === cls)?.name ?? "";
  const name = (id: number) => {
    for (const tree of data.trees)
      for (const t of tree.talents) if (t.id === id) return t.name ?? "?";
    return "?";
  };
  const mine = (characters ?? []).filter((c) => c.classID === cls);
  return (
    <section className="characters mb-4">
      <div className="flex flex-wrap items-center gap-3">
        {SPECS.map((spec) => (
          <label key={spec} className="flex items-center gap-2 text-sm">
            {className} {SPEC_NAMES[spec]} talents follow
            <select
              value={classBuild(picks, builds, cls, spec)?.id ?? ""}
              onChange={(e) => props.onPickClass(cls, spec, e.target.value)}
            >
              {spec === 2 && <option value="">No build</option>}
              {own.map((b) => (
                <option key={b.id} value={b.id}>
                  {b.name}
                </option>
              ))}
            </select>
          </label>
        ))}
        {!own.length && (
          <span className="text-xs text-zinc-400">
            No {className} builds yet.
          </span>
        )}
      </div>
      <div className="flex items-center gap-2 mt-3">
        <strong className="text-sm">Your {className} characters</strong>
        <span className="flex-1" />
        <button className="chip" onClick={props.onRefresh}>
          <RotateCcw />
          Refresh
        </button>
      </div>
      {characters && !characters.length && (
        <p className="text-xs text-zinc-400 mt-2">
          Characters appear here after you play them with the addon on. The game
          saves them when you log out or type /reload.
        </p>
      )}
      {characters && characters.length > 0 && !mine.length && (
        <p className="text-xs text-zinc-400 mt-2">
          No {className} characters seen yet.
        </p>
      )}
      {mine.map((ch) => (
        <div key={ch.key} className="character">
          <div className="text-sm">
            <strong>{ch.name ?? ch.key}</strong>
            <span className="text-zinc-400">
              {ch.realm ? " · " + ch.realm : ""} · level {ch.level ?? "?"}
              {ch.specs?.["2"] &&
                " · playing " + SPEC_NAMES[ch.spec === 2 ? 2 : 1].toLowerCase()}
              {ch.time
                ? " · seen " + new Date(ch.time * 1000).toLocaleDateString()
                : ""}
            </span>
          </div>
          {SPECS.filter((spec) => ch.specs?.[String(spec)]).map((spec) => {
            const b = characterBuild(picks, builds, ch, spec);
            const p = b && progress(b.order, ch.specs?.[String(spec)] ?? {});
            const fallback = classBuild(picks, builds, cls, spec);
            return (
              <div key={spec} className="flex flex-wrap items-center gap-2">
                {ch.specs?.["2"] && (
                  <span className="text-xs text-zinc-400 w-20">
                    {SPEC_NAMES[spec]}
                  </span>
                )}
                {(() => {
                  // The class's build is the first choice; listing it
                  // again would look like a duplicate, unless this
                  // character was set to it on purpose.
                  const pinned = picks.characters[ch.key]?.[spec];
                  const others = own.filter(
                    (o) => o.id !== fallback?.id || o.id === pinned,
                  );
                  const same = fallback
                    ? `Same as ${className} ${SPEC_NAMES[spec]}: ${fallback.name}`
                    : `Same as ${className} ${SPEC_NAMES[spec]} (no build)`;
                  if (!others.length)
                    return <span className="text-sm">{same}</span>;
                  return (
                    <select
                      aria-label={"Build for " + (ch.name ?? ch.key)}
                      value={pinned ?? ""}
                      onChange={(e) =>
                        props.onPickCharacter(ch.key, spec, e.target.value)
                      }
                    >
                      <option value="">{same}</option>
                      {others.map((o) => (
                        <option key={o.id} value={o.id}>
                          {o.name}
                        </option>
                      ))}
                    </select>
                  );
                })()}
                {p && (
                  <span className="text-xs">
                    {p.followed} of {p.total} points follow it
                    {p.next !== undefined && " · next: " + name(p.next)}
                    {p.off > 0 && (
                      <span className="text-orange-300">
                        {" "}
                        · {p.off} point{p.off === 1 ? "" : "s"} off the plan
                      </span>
                    )}
                  </span>
                )}
              </div>
            );
          })}
        </div>
      ))}
    </section>
  );
}

/** What the in-game addon gets: every build it may follow, which build
 * each class's spec follows, and characters' own choices. */
function plansFor(data: Data, builds: Build[], picks: Picks) {
  const talents = new Map<number, { t: Talent; tree: Tree }>();
  for (const tree of data.trees)
    for (const t of tree.talents) talents.set(t.id, { t, tree });
  const used = new Set<string>();
  const classes: Record<number, SpecPicks> = {};
  for (const c of data.classes) {
    const chosen: SpecPicks = {};
    for (const spec of SPECS) {
      const b = classBuild(picks, builds, c.id, spec);
      if (b?.order.length) {
        chosen[spec] = b.id;
        used.add(b.id);
      }
    }
    if (chosen[1] || chosen[2]) classes[c.id] = chosen;
  }
  const characters: Record<string, SpecPicks> = {};
  for (const [key, own] of Object.entries(picks.characters)) {
    const chosen: SpecPicks = {};
    for (const spec of SPECS) {
      const b = builds.find((b) => b.id === own[spec]);
      if (b?.order.length) {
        chosen[spec] = b.id;
        used.add(b.id);
      }
    }
    if (chosen[1] || chosen[2]) characters[key] = chosen;
  }
  const plans = builds
    .filter((b) => used.has(b.id))
    .map((b) => ({
      id: b.id,
      name: b.name || "Build",
      className: data.classes.find((c) => c.id === b.class)?.name ?? "",
      points: b.order.flatMap((id) => {
        const found = talents.get(id);
        if (!found) return [];
        const { t, tree } = found;
        return [
          {
            node: t.id,
            spell: t.spells[0] ?? 0,
            icon: t.icon,
            max: t.ranks,
            name: t.name ?? "Unknown talent",
            tree: tree.name,
          },
        ];
      }),
    }));
  return { plans, classes, characters };
}
