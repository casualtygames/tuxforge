import { useEffect, useMemo, useState, type ReactNode } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { RefreshCw } from "lucide-react";
import {
  CLASS_COLORS,
  Icon,
  Tooltip,
  duration,
  gold,
  type Described,
  type Item,
  type Tip,
} from "./Characters";

/** One play session, as the in-game addon recorded it. */
type Session = {
  key?: string;
  name?: string;
  realm?: string;
  classID?: number;
  className?: string;
  /** Unix times of login and of the last thing that happened. */
  start: number;
  last?: number;
  startLevel?: number;
  level?: number;
  xp?: number;
  /** Copper earned and spent. */
  gained?: number;
  spent?: number;
  kills?: number;
  deaths?: number;
  quests?: Record<
    string,
    { id?: number; name?: string; xp?: number; money?: number }
  >;
  loot?: Record<string, Item>;
  lootOrder?: Record<string, number>;
  zones?: Record<string, string>;
  profStart?: Record<string, number>;
  prof?: Record<string, number>;
  /** The character's latest session, which the next login finishes. */
  latest?: boolean;
};

const SHOWN = 20;
const WEEK = 7 * 86400;

function when(s: Session) {
  const start = new Date(s.start * 1000);
  const end = new Date((s.last ?? s.start) * 1000);
  const day = start.toLocaleDateString(undefined, {
    weekday: "short",
    day: "numeric",
    month: "short",
  });
  const time = (d: Date) =>
    d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return `${day}, ${time(start)}–${time(end)}`;
}

function length(s: Session) {
  return Math.max(0, (s.last ?? s.start) - s.start);
}

function Signed({ copper }: { copper: number }) {
  return (
    <span className={copper < 0 ? "text-red-300" : ""}>
      {copper < 0 ? "−" : "+"}
      {gold(Math.abs(copper))}
    </span>
  );
}

function Recap({
  s,
  icons,
  tip,
}: {
  s: Session;
  icons: Record<string, string>;
  tip: (t?: Tip) => void;
}) {
  const color = CLASS_COLORS[s.classID ?? 0] ?? "#e4e4e7";
  const levels = (s.level ?? 0) - (s.startLevel ?? s.level ?? 0);
  const net = (s.gained ?? 0) - (s.spent ?? 0);
  const quests = Object.values(s.quests ?? {});
  const order = Object.values(s.lootOrder ?? {}).map(String);
  const loot = (order.length ? order : Object.keys(s.loot ?? {}))
    .map((id) => [id, s.loot?.[id]] as const)
    .filter((e): e is readonly [string, Item] => !!e[1]);
  // Worth showing: uncommon and better, best first; the rest are counted.
  const good = loot
    .filter(([, i]) => (i.q ?? 1) >= 2)
    .sort(([, a], [, b]) => (b.q ?? 0) - (a.q ?? 0));
  const others = loot
    .filter(([, i]) => (i.q ?? 1) < 2)
    .reduce((n, [, i]) => n + (i.c ?? 1), 0);
  const zones = Object.entries(s.zones ?? {})
    .sort(([a], [b]) => Number(a) - Number(b))
    .map(([, z]) => z);
  const skillUps = Object.entries(s.prof ?? {})
    .map(([name, now]) => [name, s.profStart?.[name] ?? now, now] as const)
    .filter(([, was, now]) => now > was);
  const facts: [string, ReactNode][] = [];
  if (levels > 0)
    facts.push([
      levels === 1 ? "Level up" : "Levels",
      `${s.startLevel} → ${s.level}`,
    ]);
  if (s.xp) facts.push(["Experience", `+${s.xp.toLocaleString()} XP`]);
  if (s.gained || s.spent) facts.push(["Gold", <Signed copper={net} />]);
  if (quests.length) facts.push(["Quests", quests.length]);
  if (s.kills) facts.push(["Killing blows", s.kills]);
  if (s.deaths) facts.push(["Deaths", s.deaths]);
  return (
    <div className="panel p-5 recap">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <div className="flex items-baseline gap-2">
          <span className="text-lg font-semibold" style={{ color }}>
            {s.name ?? s.key}
          </span>
          <span className="text-zinc-400 text-sm">
            Level {s.level}
            {s.className ? ` ${s.className}` : ""}
          </span>
        </div>
        <div className="text-zinc-400 text-sm">
          {when(s)} · {duration(length(s))}
        </div>
      </div>
      {facts.length ? (
        <div className="facts">
          {facts.map(([label, value]) => (
            <div key={label}>
              <small>{label}</small>
              <div className="font-semibold">{value}</div>
            </div>
          ))}
        </div>
      ) : (
        <p className="mt-3 text-zinc-400">A quiet session: nothing gained.</p>
      )}
      {!!(s.gained || s.spent) && (
        <p className="text-sm text-zinc-400 mt-2">
          Earned {gold(s.gained)} · spent {gold(s.spent)}
        </p>
      )}
      {zones.length > 0 && (
        <p className="text-sm mt-3">
          <span className="text-zinc-400">Where </span>
          {zones.join(" → ")}
        </p>
      )}
      {skillUps.length > 0 && (
        <p className="text-sm mt-1">
          <span className="text-zinc-400">Professions </span>
          {skillUps.map(([n, was, now]) => `${n} ${was} → ${now}`).join(" · ")}
        </p>
      )}
      {(good.length > 0 || others > 0) && (
        <div className="mt-3">
          <small>Loot</small>
          <div className="icons">
            {good.map(([id, item]) => (
              <Icon key={id} id={id} item={item} icons={icons} tip={tip} />
            ))}
          </div>
          {others > 0 && (
            <p className="text-sm text-zinc-400 mt-1">
              {good.length ? "and " : ""}
              {others} common item{others === 1 ? "" : "s"}
            </p>
          )}
        </div>
      )}
      {quests.length > 0 && (
        <details className="mt-3">
          <summary className="text-sm cursor-pointer">
            {quests.length} quest{quests.length === 1 ? "" : "s"} turned in
          </summary>
          <ul className="quests">
            {quests.map((q, n) => (
              <li key={n}>
                <span>{q.name}</span>
                <span className="text-zinc-400">
                  {q.xp ? `${q.xp.toLocaleString()} XP` : ""}
                  {q.xp && q.money ? " · " : ""}
                  {q.money ? gold(q.money) : ""}
                </span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}

export function Sessions({ enabled }: { enabled: boolean }) {
  const [list, setList] = useState<Session[]>();
  const [error, setError] = useState("");
  const [who, setWho] = useState("");
  const [shown, setShown] = useState(SHOWN);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [about, setAbout] = useState<Record<string, Described>>({});
  const [tip, setTip] = useState<Tip>();
  function load() {
    invoke<Session[]>("execute", {
      action: "ingame_sessions",
      args: null,
      progress: new Channel(),
    })
      .then((l) => {
        setList(l);
        setError("");
      })
      .catch((e) => {
        setList([]);
        setError(String(e));
      });
    invoke<Record<string, Described>>("execute", {
      action: "ingame_items",
      args: null,
      progress: new Channel(),
    }).then(setAbout, () => {});
  }
  useEffect(() => {
    if (enabled) load();
  }, [enabled]);
  const characters = useMemo(() => {
    const seen = new Map<string, Session>();
    for (const s of list ?? [])
      if (s.key && !seen.has(s.key)) seen.set(s.key, s);
    return [...seen.values()];
  }, [list]);
  const picked = (list ?? []).filter((s) => !who || s.key === who);
  const visible = picked.slice(0, shown);
  const iconIds = useMemo(
    () =>
      [
        ...new Set(
          visible.flatMap((s) =>
            Object.values(s.loot ?? {})
              .filter((i) => (i.q ?? 1) >= 2 && i.i)
              .map((i) => i.i!),
          ),
        ),
      ].filter((i) => !(i in icons)),
    [visible],
  );
  useEffect(() => {
    if (!iconIds.length) return;
    invoke<Record<string, string>>("execute", {
      action: "icons",
      args: iconIds,
      progress: new Channel(),
    })
      .then((found) => setIcons((old) => ({ ...old, ...found })))
      .catch(() => {});
  }, [iconIds.join()]);
  if (!enabled) return <p>Choose your WoW Forever folder in Settings first.</p>;
  if (!list) return <p>Reading your sessions…</p>;
  const now = Date.now() / 1000;
  const week = picked.filter((s) => now - s.start < WEEK);
  const weekTime = week.reduce((n, s) => n + length(s), 0);
  const weekLevels = week.reduce(
    (n, s) => n + Math.max(0, (s.level ?? 0) - (s.startLevel ?? s.level ?? 0)),
    0,
  );
  const weekGold = week.reduce(
    (n, s) => n + (s.gained ?? 0) - (s.spent ?? 0),
    0,
  );
  return (
    <>
      <div className="grid grid-cols-4 gap-3 mb-7">
        <div className="panel px-5 py-4">
          <small>Sessions this week</small>
          <div className="text-3xl font-semibold mt-1">{week.length}</div>
        </div>
        <div className="panel px-5 py-4">
          <small>Played this week</small>
          <div className="text-3xl font-semibold mt-1">
            {weekTime ? duration(weekTime) : "—"}
          </div>
        </div>
        <div className="panel px-5 py-4">
          <small>Levels this week</small>
          <div className="text-3xl font-semibold mt-1">{weekLevels}</div>
        </div>
        <div className="panel px-5 py-4">
          <small>Gold this week</small>
          <div className="text-xl font-semibold mt-2">
            {week.length ? <Signed copper={weekGold} /> : "—"}
          </div>
        </div>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
        <p>
          A recap of each time you play, recorded by the ForeverForge addon. It
          appears here after you log out or type /reload.
        </p>
        <div className="flex items-center gap-2">
          {characters.length > 1 && (
            <select
              aria-label="Character"
              value={who}
              onChange={(e) => {
                setWho(e.target.value);
                setShown(SHOWN);
              }}
            >
              <option value="">All characters</option>
              {characters.map((c) => (
                <option key={c.key} value={c.key}>
                  {c.name ?? c.key}
                </option>
              ))}
            </select>
          )}
          <button onClick={load}>
            <RefreshCw />
            Refresh
          </button>
        </div>
      </div>
      {error && <p className="text-red-300 mb-4">{error}</p>}
      {!list.length && !error && (
        <p className="text-zinc-400">
          No sessions yet. Turn on "Follow builds in game" on the Talents page,
          then play: each session shows up here after you log out.
        </p>
      )}
      <div className="flex flex-col gap-3">
        {visible.map((s) => (
          <Recap key={`${s.key}-${s.start}`} s={s} icons={icons} tip={setTip} />
        ))}
      </div>
      {picked.length > shown && (
        <button className="mt-4" onClick={() => setShown(shown + SHOWN)}>
          Show older sessions
        </button>
      )}
      {tip && <Tooltip tip={tip} about={about[tip.id]} missing="" />}
    </>
  );
}
