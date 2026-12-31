import { useEffect, useMemo, useState, type ReactNode } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { RefreshCw } from "lucide-react";
import { CLASS_COLORS, duration, gold, type Alt } from "./Characters";
import { length, type Session } from "./Sessions";
import { ColumnChart, LineChart, compact, ticks } from "./charts";
import { Select } from "./Select";

/** When a level was reached, and after how many seconds played. */
type LevelUp = { time: number; played?: number };
type LevelUps = Record<string, Record<string, LevelUp>>;

const DAY = 86400,
  WEEK = 7 * DAY;

function call<T>(action: string) {
  return invoke<T>("execute", { action, args: null, progress: new Channel() });
}
/** Play time in hours for long spans: 45m, 3h 20m, 207h. */
const playTime = (s: number) =>
  s < 10 * 3600 ? duration(s) : Math.round(s / 3600) + "h";
const hours = (s: number) => {
  const h = s / 3600;
  return h < 10 ? h.toFixed(1).replace(/\.0$/, "") + "h" : Math.round(h) + "h";
};
const shortDate = (t: number) =>
  new Date(t * 1000).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
  });
const net = (s: Session) => (s.gained ?? 0) - (s.spent ?? 0);
const levelsIn = (s: Session) =>
  Math.max(0, (s.level ?? 0) - (s.startLevel ?? s.level ?? 0));

/** A level the character reached: when, where on the recorded-play axis
 * (seconds of recorded sessions before it), and the time played then, if
 * the addon knew it. */
type Reached = { level: number; time: number; at?: number; played?: number };

/**
 * The character's levels over its recorded sessions, oldest first. Each
 * session adds its length to the recorded-play axis; a level reached in it
 * sits where the addon saw it happen, or spread evenly through the session
 * for sessions from before level-ups were recorded.
 */
function leveling(asc: Session[], ups: Record<string, LevelUp>) {
  const points: { x: number; y: number; time: number }[] = [];
  const reached = new Map<number, Reached>();
  let at = 0;
  for (const s of asc) {
    const len = length(s),
      from = s.startLevel ?? s.level ?? 0,
      to = s.level ?? from;
    if (!points.length && from) points.push({ x: 0, y: from, time: s.start });
    for (let l = from + 1; l <= to; l++) {
      const u = ups[l];
      const inside =
        u && u.time >= s.start && u.time <= (s.last ?? s.start) + 60;
      const into = inside
        ? Math.min(len, u.time - s.start)
        : (len * (l - from - 0.5)) / (to - from);
      points.push({ x: at + into, y: l, time: s.start + into });
      reached.set(l, {
        level: l,
        time: u?.time ?? s.start + into,
        at: at + into,
        played: u?.played,
      });
    }
    at += len;
    if (points.length) points.push({ x: at, y: to, time: s.last ?? s.start });
  }
  // Levels the addon saw that no kept session covers.
  for (const [l, u] of Object.entries(ups)) {
    const n = Number(l);
    if (!reached.has(n))
      reached.set(n, { level: n, time: u.time, played: u.played });
  }
  return { points, reached, total: at };
}

/** Seconds spent on each finished level, exact from /played when the addon
 * recorded both ends, else from recorded sessions (an estimate). */
function levelTimes(reached: Map<number, Reached>) {
  const out = new Map<number, { secs: number; exact: boolean }>();
  for (const [l, r] of reached) {
    const next = reached.get(l + 1);
    if (!next) continue;
    if (r.played !== undefined && next.played !== undefined)
      out.set(l, { secs: next.played - r.played, exact: true });
    else if (r.at !== undefined && next.at !== undefined)
      out.set(l, { secs: next.at - r.at, exact: false });
  }
  return out;
}

/**
 * Seconds of play to reach max level at the recent pace: hours per level
 * over the last few finished levels, with their trend (later levels take
 * longer), less the time already spent on the current level.
 */
function toMax(
  times: Map<number, { secs: number }>,
  level: number,
  max: number,
  elapsed: number,
) {
  const recent = [...times.entries()]
    .filter(([, t]) => t.secs > 0)
    .sort(([a], [b]) => a - b)
    .slice(-6);
  if (!recent.length || level >= max) return undefined;
  const mean = recent.reduce((n, [, t]) => n + t.secs, 0) / recent.length;
  let slope = 0;
  if (recent.length >= 3) {
    const lm = recent.reduce((n, [l]) => n + l, 0) / recent.length;
    const num = recent.reduce((n, [l, t]) => n + (l - lm) * (t.secs - mean), 0);
    const den = recent.reduce((n, [l]) => n + (l - lm) ** 2, 0);
    // Only growth counts: a few quick levels don't make the rest quicker.
    slope = den ? Math.max(0, num / den) : 0;
    let total = 0;
    for (let l = level; l < max; l++)
      total += Math.max(mean * 0.5, mean + slope * (l - lm));
    return { secs: Math.max(0, total - elapsed), perLevel: mean };
  }
  return {
    secs: Math.max(0, mean * (max - level) - elapsed),
    perLevel: mean,
  };
}

function Stat({
  label,
  value,
  delta,
}: {
  label: string;
  value: ReactNode;
  delta?: ReactNode;
}) {
  return (
    <div className="panel px-5 py-4">
      <small>{label}</small>
      <div className="text-2xl font-semibold mt-1">{value}</div>
      {delta && <p className="text-sm mt-1">{delta}</p>}
    </div>
  );
}

/** "+2h vs last week", or "same as last week". */
function versus(now: number, before: number, show: (n: number) => ReactNode) {
  if (now === before) return "Same as last week";
  return (
    <>
      {now > before ? "+" : "−"}
      {show(Math.abs(now - before))} vs last week
    </>
  );
}

function Week({ list }: { list: Session[] }) {
  const now = Date.now() / 1000;
  const sum = (from: number, to: number) => {
    const in_ = list.filter((s) => now - s.start >= from && now - s.start < to);
    return {
      list: in_,
      time: in_.reduce((n, s) => n + length(s), 0),
      levels: in_.reduce((n, s) => n + levelsIn(s), 0),
      gold: in_.reduce((n, s) => n + net(s), 0),
      xp: in_.reduce((n, s) => n + (s.xp ?? 0), 0),
    };
  };
  const week = sum(0, WEEK),
    last = sum(WEEK, 2 * WEEK);
  const best = [...week.list].sort(
    (a, b) => levelsIn(b) - levelsIn(a) || (b.xp ?? 0) - (a.xp ?? 0),
  )[0];
  const byCharacter = new Map<string, Session[]>();
  for (const s of week.list)
    byCharacter.set(s.key ?? "", [...(byCharacter.get(s.key ?? "") ?? []), s]);
  const rows = [...byCharacter.values()]
    .map((l) => ({
      s: l[0],
      time: l.reduce((n, s) => n + length(s), 0),
      levels: l.reduce((n, s) => n + levelsIn(s), 0),
      gold: l.reduce((n, s) => n + net(s), 0),
      count: l.length,
    }))
    .sort((a, b) => b.time - a.time);
  return (
    <section className="mb-8">
      <h2 className="mb-3">This week, all characters</h2>
      <div className="grid grid-cols-4 gap-3">
        <Stat
          label="Played"
          value={week.time ? duration(week.time) : "—"}
          delta={versus(week.time, last.time, duration)}
        />
        <Stat
          label="Levels gained"
          value={week.levels}
          delta={versus(week.levels, last.levels, String)}
        />
        <Stat
          label="Gold"
          value={
            week.list.length ? (
              <span className={week.gold < 0 ? "text-red-300" : ""}>
                {week.gold < 0 ? "−" : "+"}
                {gold(Math.abs(week.gold))}
              </span>
            ) : (
              "—"
            )
          }
          delta={versus(week.gold, last.gold, gold)}
        />
        <Stat
          label="Sessions"
          value={week.list.length}
          delta={versus(week.list.length, last.list.length, String)}
        />
      </div>
      {best && (
        <p className="mt-3">
          <span className="text-zinc-400">Best session: </span>
          <span style={{ color: CLASS_COLORS[best.classID ?? 0] }}>
            {best.name}
          </span>
          , {shortDate(best.start)}: {duration(length(best))}
          {levelsIn(best) ? `, level ${best.startLevel} → ${best.level}` : ""}
          {best.xp ? `, ${best.xp.toLocaleString()} XP` : ""}
        </p>
      )}
      {rows.length > 1 && (
        <table className="progress-table mt-3">
          <thead>
            <tr>
              <th>Character</th>
              <th>Played</th>
              <th>Sessions</th>
              <th>Levels</th>
              <th>Gold</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.s.key}>
                <td style={{ color: CLASS_COLORS[r.s.classID ?? 0] }}>
                  {r.s.name ?? r.s.key}
                </td>
                <td>{duration(r.time)}</td>
                <td>{r.count}</td>
                <td>{r.levels}</td>
                <td className={r.gold < 0 ? "text-red-300" : ""}>
                  {r.gold < 0 ? "−" : "+"}
                  {gold(Math.abs(r.gold))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

function Character({
  alt,
  list,
  ups,
}: {
  alt: Alt;
  list: Session[];
  ups: Record<string, LevelUp>;
}) {
  const asc = useMemo(
    () => list.filter((s) => s.key === alt.key).reverse(),
    [list, alt.key],
  );
  const { points, reached, total } = useMemo(
    () => leveling(asc, ups),
    [asc, ups],
  );
  const times = useMemo(() => levelTimes(reached), [reached]);
  const level = alt.level ?? asc[asc.length - 1]?.level ?? 0;
  const max = alt.maxLevel;
  // Time on the current level: /played's own count when known.
  const current = reached.get(level);
  const elapsed =
    alt.playedLevel ??
    (current?.at !== undefined ? total - current.at : undefined) ??
    0;
  const projection = max ? toMax(times, level, max, elapsed) : undefined;
  // XP per hour over the latest ten sessions with XP, for the next level.
  const recent = asc
    .filter((s) => (s.xp ?? 0) > 0 && length(s) >= 300)
    .slice(-10);
  const recentSecs = recent.reduce((n, s) => n + length(s), 0);
  const perHour = recentSecs
    ? recent.reduce((n, s) => n + (s.xp ?? 0), 0) / (recentSecs / 3600)
    : 0;
  const left = (alt.xpMax ?? 0) - (alt.xp ?? 0);
  const nextIn =
    perHour > 0 && alt.xpMax && left > 0 && (!max || level < max)
      ? (left / perHour) * 3600
      : 0;

  // Gold at the end of each session: as saved, else worked back from the
  // next known amount.
  const goldPoints = useMemo(() => {
    const out: { x: number; y: number }[] = [];
    let after = alt.money;
    for (let i = asc.length - 1; i >= 0; i--) {
      const s = asc[i];
      const end = s.money ?? after;
      if (end === undefined) break;
      out.push({ x: s.last ?? s.start, y: end });
      after = end - net(s);
    }
    return out.reverse();
  }, [asc, alt.money]);
  const xpBars = asc
    .filter((s) => (s.xp ?? 0) > 0 && length(s) >= 600)
    .slice(-30)
    .map((s) => ({
      s,
      value: (s.xp ?? 0) / (length(s) / 3600),
    }));
  const avg = xpBars.length
    ? xpBars.reduce((n, b) => n + b.value, 0) / xpBars.length
    : 0;
  const timeline = [...reached.values()].sort((a, b) => b.level - a.level);
  if (!asc.length)
    return (
      <p className="text-zinc-400">
        No sessions recorded for {alt.name} yet. They appear after you play with
        the TuxForge addon on.
      </p>
    );
  const dateTicks = (from: number, to: number) => {
    const days = ticks(from / DAY, to / DAY, 5).map((d) => d * DAY);
    return days.filter((d) => d >= from && d <= to);
  };
  return (
    <>
      <div className="grid grid-cols-3 gap-3 mb-5">
        <Stat
          label="Level"
          value={
            <>
              {level}
              {max ? <span className="text-zinc-500"> / {max}</span> : null}
            </>
          }
          delta={
            elapsed ? `${duration(elapsed)} played on this level` : undefined
          }
        />
        <Stat
          label="Next level"
          value={nextIn ? `≈ ${playTime(nextIn)}` : "—"}
          delta={
            perHour
              ? `of play, at ${compact(perHour)} XP per hour lately`
              : "Play a session to see your pace"
          }
        />
        <Stat
          label={max ? `To level ${max}` : "Max level"}
          value={
            !max
              ? "—"
              : level >= max
                ? "Reached"
                : projection
                  ? `≈ ${playTime(projection.secs)}`
                  : "—"
          }
          delta={
            !max
              ? "Known after your next login with this version"
              : level >= max
                ? undefined
                : projection
                  ? `of play, at about ${hours(projection.perLevel)} per level lately, rising as levels get longer`
                  : "Needs a level or two of history"
          }
        />
      </div>
      {points.length >= 2 && (
        <section className="panel p-5 mb-4">
          <h3>Level by time played</h3>
          <p className="text-sm mb-3">
            Hours played in the sessions TuxForge recorded.
          </p>
          <LineChart
            label={`${alt.name}'s level by hours played`}
            step
            integer
            points={points.map((p) => ({
              x: p.x,
              y: p.y,
              tip: (
                <>
                  <strong>Level {p.y}</strong>
                  <div>
                    {hours(p.x)} played · {shortDate(p.time)}
                  </div>
                </>
              ),
            }))}
            xLabel={(x) => hours(x)}
            xTicks={ticks(0, total / 3600, 5).map((h) => h * 3600)}
            yLabel={(y) => String(y)}
          />
        </section>
      )}
      <div className="grid grid-cols-2 gap-4 mb-4">
        {goldPoints.length >= 2 && (
          <section className="panel p-5">
            <h3>Gold over time</h3>
            <p className="text-sm mb-3">At the end of each session.</p>
            <LineChart
              label={`${alt.name}'s gold over time`}
              points={goldPoints.map((p) => ({
                ...p,
                tip: (
                  <>
                    <strong>{gold(p.y)}</strong>
                    <div>{shortDate(p.x)}</div>
                  </>
                ),
              }))}
              xLabel={shortDate}
              xTicks={dateTicks(
                goldPoints[0].x,
                goldPoints[goldPoints.length - 1].x,
              )}
              yLabel={(y) => compact(y / 10000) + "g"}
            />
          </section>
        )}
        {xpBars.length > 0 && (
          <section className="panel p-5">
            <h3>XP per hour</h3>
            <p className="text-sm mb-3">
              Each session of 10 minutes or more, latest {xpBars.length}.
            </p>
            <ColumnChart
              label={`${alt.name}'s XP per hour by session`}
              bars={xpBars.map((b) => ({
                label: shortDate(b.s.start),
                value: b.value,
                tip: (
                  <>
                    <strong>{compact(b.value)} XP per hour</strong>
                    <div>
                      {shortDate(b.s.start)} · {duration(length(b.s))} ·{" "}
                      {(b.s.xp ?? 0).toLocaleString()} XP
                    </div>
                  </>
                ),
              }))}
              yLabel={compact}
              average={{ value: avg, name: "Average" }}
            />
          </section>
        )}
      </div>
      {timeline.length > 0 && (
        <section className="panel p-5">
          <h3>Leveling timeline</h3>
          <p className="text-sm mb-3">
            Time on a level is exact when the addon saw both level-ups; ≈ marks
            an estimate from recorded sessions.
          </p>
          <table className="progress-table">
            <thead>
              <tr>
                <th>Level</th>
                <th>Reached</th>
                <th>Time on level</th>
              </tr>
            </thead>
            <tbody>
              {timeline.map((r) => {
                const t = times.get(r.level);
                return (
                  <tr key={r.level}>
                    <td>{r.level}</td>
                    <td>
                      {new Date(r.time * 1000).toLocaleString(undefined, {
                        day: "numeric",
                        month: "short",
                        hour: "2-digit",
                        minute: "2-digit",
                      })}
                    </td>
                    <td>
                      {r.level === level && !t
                        ? elapsed
                          ? `${duration(elapsed)} so far`
                          : "Current"
                        : t
                          ? `${t.exact ? "" : "≈ "}${duration(t.secs)}`
                          : "—"}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </section>
      )}
    </>
  );
}

export function Progress({ enabled }: { enabled: boolean }) {
  const [list, setList] = useState<Session[]>();
  const [alts, setAlts] = useState<Alt[]>([]);
  const [ups, setUps] = useState<LevelUps>({});
  const [who, setWho] = useState("");
  const [error, setError] = useState("");
  function load() {
    Promise.all([
      call<Session[]>("ingame_sessions"),
      call<Alt[]>("ingame_characters"),
      call<LevelUps>("ingame_levelups"),
    ])
      .then(([s, a, u]) => {
        setList(s);
        setAlts(a);
        setUps(u);
        setError("");
      })
      .catch((e) => {
        setList([]);
        setError(String(e));
      });
  }
  useEffect(() => {
    if (enabled) load();
  }, [enabled]);
  if (!enabled) return <p>Choose your WoW Forever folder in Settings first.</p>;
  if (!list) return <p>Reading your progress…</p>;
  const alt = alts.find((a) => a.key === who) ?? alts[0];
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-3 mb-6">
        <p>
          How your characters grow over time, from the sessions the TuxForge
          addon records. TuxForge keeps every session, even after the addon
          drops old ones.
        </p>
        <button onClick={load}>
          <RefreshCw />
          Refresh
        </button>
      </div>
      {error && <p className="text-red-300 mb-4">{error}</p>}
      {!list.length && !error ? (
        <p className="text-zinc-400">
          No sessions yet. Turn on "Follow builds in game" on the Talents page,
          then play: your progress builds up here as you go.
        </p>
      ) : (
        <>
          <Week list={list} />
          {alt && (
            <section>
              <div className="flex items-center justify-between gap-3 mb-4">
                <h2>
                  <span style={{ color: CLASS_COLORS[alt.classID ?? 0] }}>
                    {alt.name ?? alt.key}
                  </span>
                  {alt.className ? (
                    <span className="text-zinc-400 font-normal">
                      {" "}
                      {alt.className}
                    </span>
                  ) : null}
                </h2>
                {alts.length > 1 && (
                  <Select
                    label="Character"
                    value={alt.key}
                    options={alts.map((a) => [a.key, a.name ?? a.key])}
                    onChange={setWho}
                  />
                )}
              </div>
              <Character alt={alt} list={list} ups={ups[alt.key] ?? {}} />
            </section>
          )}
        </>
      )}
    </>
  );
}
