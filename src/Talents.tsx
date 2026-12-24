import { useEffect, useState } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { Plus, Trash2, Copy, ClipboardPaste, RotateCcw } from "lucide-react";

type Talent = {
  id: number;
  name: string | null;
  tier: number;
  column: number;
  ranks: number;
  icon: number;
  spells: number[];
  requires: { id: number; rank: number }[];
};
type Tree = {
  id: number;
  name: string;
  class: number;
  order: number;
  icon: number;
  talents: Talent[];
};
type Data = {
  build: string;
  classes: { id: number; name: string; color: string }[];
  trees: Tree[];
  icons: Record<string, string>;
  backgrounds: Record<string, string>;
  unknown: number;
};
/** One point per entry, in the order they're spent from level 10. */
type Build = { id: string; name: string; class: number; order: number[] };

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
    if (t.requires.some((q) => (rank.get(q.id) ?? 0) < q.rank)) return i;
    rank.set(t.id, r + 1);
    spent.set(tree.id, (spent.get(tree.id) ?? 0) + 1);
  }
  return -1;
}

/** Plan talent builds per class from the game's own talent data. */
export function Talents({ enabled }: { enabled: boolean }) {
  const [data, setData] = useState<Data>(),
    [error, setError] = useState(""),
    [loading, setLoading] = useState(false),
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
    [hover, setHover] = useState(0);
  useEffect(() => {
    if (!enabled || data) return;
    setLoading(true);
    invoke<Data>("execute", {
      action: "talents",
      args: null,
      progress: new Channel(),
    })
      .then(setData)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, [enabled]);
  function save(next: Build[]) {
    localStorage.setItem("builds", JSON.stringify(next));
    keep(next);
  }
  if (!enabled)
    return <p>Choose your AddOns folder in Settings to read talent trees.</p>;
  if (error) return <p className="text-orange-300">{error}</p>;
  if (loading || !data) return <p>Reading talent trees from your game…</p>;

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
      btoa(JSON.stringify({ c: build.class, n: build.name, o: build.order }));
    setCode(text);
    navigator.clipboard?.writeText(text).catch(() => {});
  }
  function importCode() {
    setNote("");
    try {
      const raw = importing.trim();
      if (!raw.startsWith(CODE)) throw new Error();
      const v = JSON.parse(atob(raw.slice(CODE.length)));
      const order = (v.o as unknown[]).map(Number);
      const own = data!.trees.filter((t) => t.class === Number(v.c));
      if (!own.length || firstInvalid(order, own) !== -1)
        throw new Error("Doesn't fit this game version's talents");
      const b = {
        id: Date.now().toString(36),
        name: String(v.n || "Imported build").slice(0, 60),
        class: Number(v.c),
        order,
      };
      save([...builds, b]);
      chooseClass(b.class);
      localStorage.setItem("talentclass", String(b.class));
      chooseBuild(b.id);
      localStorage.setItem("talentbuild", b.id);
      setImporting("");
    } catch (e) {
      setNote(
        "That isn't a ForeverForge build code" +
          (e instanceof Error && e.message ? ": " + e.message : "") +
          ".",
      );
    }
  }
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
              onClick={() => {
                if (window.confirm("Delete " + build.name + "?"))
                  save(builds.filter((b) => b.id !== build.id));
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
            placeholder="Paste a ForeverForge build code to import it"
            value={importing}
            onChange={(e) => setImporting(e.target.value)}
          />
        </label>
        <button disabled={!importing.trim()} onClick={importCode}>
          <ClipboardPaste />
          Import
        </button>
      </div>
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
                      if (!p) return null;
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
                    t.requires.every((q) => (rank.get(q.id) ?? 0) >= q.rank);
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
                          top: y - ICON / 2,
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
                        {tip.requires.map((q) => {
                          const p = talentOf.get(q.id);
                          const ok = (rank.get(q.id) ?? 0) >= q.rank;
                          return (
                            <p key={q.id} className={ok ? "" : "bad"}>
                              Requires {q.rank} point{q.rank > 1 ? "s" : ""} in{" "}
                              {p ? nameOf(p) : "?"}
                            </p>
                          );
                        })}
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
