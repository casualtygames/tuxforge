import { useEffect, useMemo, useState, type ReactNode } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { RefreshCw } from "lucide-react";
import {
  CLASS_COLORS,
  Icon,
  Tooltip,
  duration,
  gold,
  quality,
  type Described,
  type Item,
  type Tip,
} from "./Characters";
import { Select } from "./Select";

/** One play session, as the in-game addon recorded it. */
export type Session = {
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
  /** XP from kills; where the character's XP bar stood at the end. */
  killXP?: number;
  xpNow?: number;
  xpMax?: number;
  /** Copper by where it came from and went: quests, loot, vendor, ... */
  income?: Record<string, number>;
  expenses?: Record<string, number>;
  /** Gear by slot at login and after each change; false is empty. */
  gearStart?: Record<string, Gear | false>;
  gearNow?: Record<string, Gear | false>;
  runs?: Record<string, Run>;
  /** Where and when each death happened (from 1.11.0). */
  deathLog?: Record<
    string,
    {
      time?: number;
      zone?: string;
      subzone?: string;
      level?: number;
      run?: string;
    }
  >;
  /** Gold at the end, and seconds played at the start (from 1.9.0). */
  money?: number;
  playedStart?: number;
  /** The character's latest session, which the next login finishes. */
  latest?: boolean;
};

type Gear = Item & { id?: number; l?: number };
/** A dungeon or raid visit: Unix times in and out, kills, bosses beaten. */
type Run = {
  name?: string;
  kind?: string;
  difficulty?: number;
  enter?: number;
  out?: number;
  kills?: number;
  bosses?: Record<string, string>;
};

const SHOWN = 20;
const INCOME: Record<string, string> = {
  quests: "Quest rewards",
  loot: "Looted coin",
  vendor: "Sold to vendors",
  auction: "Auction house",
  mail: "Mail",
  trade: "Trades",
};
const EXPENSES: Record<string, string> = {
  training: "Training",
  repairs: "Repairs",
  vendor: "Vendor purchases",
  flights: "Flights",
  auction: "Auction house",
  mail: "Mail and postage",
  trade: "Trades",
  quests: "Quests",
};
const SLOTS: Record<string, string> = {
  1: "Head",
  2: "Neck",
  3: "Shoulders",
  5: "Chest",
  6: "Waist",
  7: "Legs",
  8: "Feet",
  9: "Wrists",
  10: "Hands",
  11: "Ring",
  12: "Ring",
  13: "Trinket",
  14: "Trinket",
  15: "Back",
  16: "Main hand",
  17: "Off hand",
  18: "Ranged",
};

/** Gear slots whose item changed, with what was there before. */
export function gearChanges(s: Session) {
  return Object.entries(s.gearNow ?? {})
    .map(([slot, now]) => [slot, s.gearStart?.[slot], now] as const)
    .filter(([, was, now]) => (was ? was.id : 0) !== (now ? now.id : 0))
    .sort(([a], [b]) => Number(a) - Number(b));
}

/** Copper by source, largest first, with anything unaccounted for as Other. */
function breakdown(
  total: number,
  parts: Record<string, number> | undefined,
  names: Record<string, string>,
) {
  const rows = Object.entries(parts ?? {})
    .filter(([k, n]) => k !== "other" && n > 0)
    .map(([k, n]) => [names[k] ?? "Other", n] as [string, number]);
  const known = rows.reduce((t, [, n]) => t + n, 0);
  if (parts && total > known) rows.push(["Other", total - known]);
  return rows.sort((a, b) => b[1] - a[1]);
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="recap-section">
      <small>{title}</small>
      {children}
    </section>
  );
}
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

export function length(s: Session) {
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

function GearItem({
  item,
  icons,
  tip,
}: {
  item: Gear;
  icons: Record<string, string>;
  tip: (t?: Tip) => void;
}) {
  return (
    <span className="flex items-center gap-2">
      <Icon id={String(item.id ?? "")} item={item} icons={icons} tip={tip} />
      <span style={{ color: quality(item.q) }}>{item.n}</span>
      {item.l ? <span className="text-zinc-500 text-sm">{item.l}</span> : null}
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
  // XP by source: quests, kills (recorded from this version on), the rest.
  const questXP = quests.reduce((t, q) => t + (q.xp ?? 0), 0);
  const killXP = Math.min(s.killXP ?? 0, Math.max(0, (s.xp ?? 0) - questXP));
  const otherXP = Math.max(0, (s.xp ?? 0) - questXP - killXP);
  const xpParts = (
    [
      ["Quests", questXP, "xp-quests"],
      ["Kills", killXP, "xp-kills"],
      [
        s.killXP === undefined ? "Kills and other" : "Other",
        otherXP,
        "xp-other",
      ],
    ] as [string, number, string][]
  ).filter(([, n]) => n > 0);
  const hours = length(s) / 3600;
  const perHour = hours >= 0.1 ? (s.xp ?? 0) / hours : 0;
  const left = (s.xpMax ?? 0) - (s.xpNow ?? 0);
  const toLevel =
    s.latest && perHour > 0 && s.xpMax && left > 0
      ? (left / perHour) * 3600
      : 0;
  const earned = breakdown(s.gained ?? 0, s.income, INCOME);
  const spent = breakdown(s.spent ?? 0, s.expenses, EXPENSES);
  const gear = gearChanges(s);
  const runs = Object.entries(s.runs ?? {})
    .sort(([a], [b]) => Number(a) - Number(b))
    .map(([, r]) => r);
  const deathLog = Object.entries(s.deathLog ?? {})
    .sort(([a], [b]) => Number(a) - Number(b))
    .map(([, d]) => d);
  const facts: [string, ReactNode][] = [];
  if (levels > 0)
    facts.push([
      levels === 1 ? "Level up" : "Levels",
      `${s.startLevel} → ${s.level}`,
    ]);
  if (s.xp) facts.push(["Experience", `+${s.xp.toLocaleString()} XP`]);
  if (s.gained || s.spent) facts.push(["Gold", <Signed copper={net} />]);
  if (quests.length) facts.push(["Quests", quests.length]);
  if (s.kills) facts.push(["Kills", s.kills]);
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
      {s.xp ? (
        <Section title="Experience">
          <div className="xpbar">
            {xpParts.map(([label, n, cls]) => (
              <span
                key={label}
                className={cls}
                style={{ width: `${(n / s.xp!) * 100}%` }}
              />
            ))}
          </div>
          <div className="legend">
            {xpParts.map(([label, n, cls]) => (
              <span key={label}>
                <i className={cls} />
                {label} {n.toLocaleString()} XP
              </span>
            ))}
          </div>
          {perHour > 0 && (
            <p className="text-sm text-zinc-400 mt-2">
              {Math.round(perHour).toLocaleString()} XP per hour
              {toLevel
                ? ` · about ${duration(toLevel)} to level ${(s.level ?? 0) + 1} at this pace`
                : ""}
            </p>
          )}
        </Section>
      ) : null}
      {!!(s.gained || s.spent) && (
        <Section title="Gold">
          <div className="money">
            <div>
              <div className="flex justify-between font-semibold">
                <span>Earned</span>
                <span>{gold(s.gained)}</span>
              </div>
              {earned.map(([label, n]) => (
                <div key={label} className="flex justify-between text-sm">
                  <span className="text-zinc-400">{label}</span>
                  <span>{gold(n)}</span>
                </div>
              ))}
            </div>
            <div>
              <div className="flex justify-between font-semibold">
                <span>Spent</span>
                <span>{gold(s.spent)}</span>
              </div>
              {spent.map(([label, n]) => (
                <div key={label} className="flex justify-between text-sm">
                  <span className="text-zinc-400">{label}</span>
                  <span>{gold(n)}</span>
                </div>
              ))}
            </div>
          </div>
        </Section>
      )}
      {gear.length > 0 && (
        <Section title="Gear changes">
          {gear.map(([slot, was, now]) => (
            <div key={slot} className="gear-change">
              <span className="text-zinc-400 slot">
                {SLOTS[slot] ?? "Slot"}
              </span>
              {was ? (
                <GearItem item={was} icons={icons} tip={tip} />
              ) : (
                <span className="text-zinc-500">empty</span>
              )}
              <span className="text-zinc-500">→</span>
              {now ? (
                <GearItem item={now} icons={icons} tip={tip} />
              ) : (
                <span className="text-zinc-500">removed</span>
              )}
            </div>
          ))}
        </Section>
      )}
      {runs.length > 0 && (
        <Section title="Dungeons">
          {runs.map((r, n) => {
            const bosses = Object.values(r.bosses ?? {});
            return (
              <div key={n} className="run">
                <span className="font-semibold">{r.name}</span>
                <span className="text-zinc-400 text-sm">
                  {r.kind === "raid" ? "Raid" : "Dungeon"}
                  {r.enter
                    ? ` · ${duration(Math.max(0, (r.out ?? s.last ?? r.enter) - r.enter))}`
                    : ""}
                  {r.kills ? ` · ${r.kills} kills` : ""}
                  {bosses.length ? ` · ${bosses.join(", ")}` : ""}
                </span>
              </div>
            );
          })}
        </Section>
      )}
      {deathLog.length > 0 && (
        <Section title="Deaths">
          {deathLog.map((d, n) => {
            const place = d.run ?? d.zone ?? "Somewhere";
            return (
              <div key={n} className="run">
                <span className="font-semibold">
                  {place}
                  {d.subzone && d.subzone !== place ? `, ${d.subzone}` : ""}
                </span>
                <span className="text-zinc-400 text-sm">
                  {d.time
                    ? new Date(d.time * 1000).toLocaleTimeString([], {
                        hour: "numeric",
                        minute: "2-digit",
                      })
                    : ""}
                  {d.level ? ` · level ${d.level}` : ""}
                </span>
              </div>
            );
          })}
        </Section>
      )}
      {(zones.length > 0 || skillUps.length > 0) && (
        <Section title="Journey">
          {zones.length > 0 && (
            <p className="text-sm">
              <span className="text-zinc-400">Where </span>
              {zones.join(" → ")}
            </p>
          )}
          {skillUps.length > 0 && (
            <p className="text-sm mt-1">
              <span className="text-zinc-400">Professions </span>
              {skillUps
                .map(([n, was, now]) => `${n} ${was} → ${now}`)
                .join(" · ")}
            </p>
          )}
        </Section>
      )}
      {(good.length > 0 || others > 0) && (
        <Section title="Loot">
          {good.length > 0 && (
            <div className="icons">
              {good.map(([id, item]) => (
                <Icon key={id} id={id} item={item} icons={icons} tip={tip} />
              ))}
            </div>
          )}
          {others > 0 && (
            <p className="text-sm text-zinc-400 mt-1">
              {good.length ? "and " : ""}
              {others} common item{others === 1 ? "" : "s"}
            </p>
          )}
        </Section>
      )}
      {quests.length > 0 && (
        <Section title="Quests">
          <details>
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
        </Section>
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
          visible.flatMap((s) => [
            ...Object.values(s.loot ?? {})
              .filter((i) => (i.q ?? 1) >= 2 && i.i)
              .map((i) => i.i!),
            ...gearChanges(s)
              .flatMap(([, was, now]) => [was, now])
              .filter((g): g is Gear => !!g && !!g.i)
              .map((g) => g.i!),
          ]),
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
          A recap of each time you play, recorded by the TuxForge addon. It
          appears here after you log out or type /reload.
        </p>
        <div className="flex items-center gap-2">
          {characters.length > 1 && (
            <Select
              label="Character"
              value={who}
              options={[
                ["", "All characters"],
                ...characters.map((c): [string, string] => [
                  c.key!,
                  c.name ?? c.key!,
                ]),
              ]}
              onChange={(v) => {
                setWho(v);
                setShown(SHOWN);
              }}
            />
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
