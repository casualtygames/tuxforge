import { useEffect, useMemo, useState } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { RefreshCw, Moon, Search, Package } from "lucide-react";

/** What the in-game addon saves for each character when they log out. */
export type Alt = {
  key: string;
  name?: string;
  realm?: string;
  classID?: number;
  className?: string;
  race?: string;
  guild?: string;
  level?: number;
  money?: number;
  xp?: number;
  xpMax?: number;
  rested?: number;
  resting?: boolean;
  zone?: string;
  subzone?: string;
  itemLevel?: number;
  professions?: Record<string, { name?: string; level?: number; max?: number }>;
  /** Seconds played in total and at this level. */
  played?: number;
  playedLevel?: number;
  /** What the character carries, by item ID. The bank is as it was the
   * last time they opened it. */
  bags?: Record<string, Item>;
  bank?: Record<string, Item>;
  equipped?: Record<string, Item>;
  /** The character sheet's numbers, with gear and buffs at the time. */
  stats?: Stats;
  /** Every line of the game's Skills window. */
  skills?: Record<
    string,
    { name?: string; level?: number; max?: number; group?: string }
  >;
  time?: number;
};
type Stats = Partial<
  Record<
    | "strength"
    | "agility"
    | "stamina"
    | "intellect"
    | "spirit"
    | "health"
    | "power"
    | "armor"
    | "attackPower"
    | "rangedAttackPower"
    | "damageLow"
    | "damageHigh"
    | "speed"
    | "crit"
    | "rangedCrit"
    | "spellCrit"
    | "spellPower"
    | "healing"
    | "hit"
    | "spellHit"
    | "dodge"
    | "parry"
    | "block"
    | "fire"
    | "nature"
    | "frost"
    | "shadow"
    | "arcane",
    number
  > & { powerType: string }
>;
const POWER: Record<string, string> = {
  MANA: "Mana",
  RAGE: "Rage",
  ENERGY: "Energy",
  FOCUS: "Focus",
};
const pct = (n?: number) => (n === undefined ? undefined : n.toFixed(2) + "%");
/** The character sheet, in groups; empty rows and groups are left out. */
function StatSheet({ s }: { s: Stats }) {
  const groups: [string, [string, string | number | undefined][]][] = [
    [
      "Base",
      [
        ["Health", s.health],
        [POWER[s.powerType ?? ""] ?? "Power", s.power],
        ["Strength", s.strength],
        ["Agility", s.agility],
        ["Stamina", s.stamina],
        ["Intellect", s.intellect],
        ["Spirit", s.spirit],
      ],
    ],
    [
      "Melee",
      [
        [
          "Damage",
          s.damageHigh
            ? `${Math.round(s.damageLow ?? 0)}–${Math.round(s.damageHigh)}`
            : undefined,
        ],
        ["Speed", s.speed?.toFixed(2)],
        ["Attack power", s.attackPower],
        ["Crit", pct(s.crit)],
        ["Hit", s.hit ? pct(s.hit) : undefined],
      ],
    ],
    [
      "Ranged",
      [
        ["Attack power", s.rangedAttackPower],
        ["Crit", s.rangedAttackPower ? pct(s.rangedCrit) : undefined],
      ],
    ],
    [
      "Spell",
      [
        ["Spell power", s.spellPower || undefined],
        ["Healing", s.healing || undefined],
        ["Crit", pct(s.spellCrit)],
        ["Hit", s.spellHit ? pct(s.spellHit) : undefined],
      ],
    ],
    [
      "Defense",
      [
        ["Armor", s.armor],
        ["Dodge", pct(s.dodge)],
        ["Parry", s.parry ? pct(s.parry) : undefined],
        ["Block", s.block ? pct(s.block) : undefined],
      ],
    ],
    [
      "Resistances",
      [
        ["Fire", s.fire || undefined],
        ["Nature", s.nature || undefined],
        ["Frost", s.frost || undefined],
        ["Shadow", s.shadow || undefined],
        ["Arcane", s.arcane || undefined],
      ],
    ],
  ];
  return (
    <div className="sheet">
      {groups.map(([name, rows]) => {
        const shown = rows.filter(([, v]) => v !== undefined && v !== null);
        if (!shown.length) return null;
        return (
          <div key={name}>
            <small>{name}</small>
            <dl>
              {shown.map(([label, v]) => (
                <div key={label} className="contents">
                  <dt>{label}</dt>
                  <dd>{typeof v === "number" ? v.toLocaleString() : v}</dd>
                </div>
              ))}
            </dl>
          </div>
        );
      })}
    </div>
  );
}
/** The Skills window: groups in the game's order, with a bar per skill. */
function SkillList({ skills }: { skills: NonNullable<Alt["skills"]> }) {
  const groups = new Map<string, NonNullable<Alt["skills"]>[string][]>();
  for (const [, k] of Object.entries(skills).sort(
    ([a], [b]) => Number(a) - Number(b),
  )) {
    const g = k.group ?? "Other";
    groups.set(g, [...(groups.get(g) ?? []), k]);
  }
  return (
    <div className="skills">
      {[...groups].map(([group, list]) => (
        <div key={group}>
          <small>{group}</small>
          {list.map((k) => (
            <div key={k.name} className="skill">
              <span>{k.name}</span>
              <span className="text-zinc-400">
                {k.max && k.max > 1 ? `${k.level}/${k.max}` : ""}
              </span>
              {k.max && k.max > 1 ? (
                <div className="bar">
                  <span
                    style={{
                      width:
                        Math.min(100, ((k.level ?? 0) / k.max) * 100) + "%",
                    }}
                  />
                </div>
              ) : null}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}
/** One kind of item: name, quality, icon file ID and how many. */
type Item = { n?: string; q?: number; i?: number; c?: number };
const PLACES = [
  ["bags", "in bags", "Bags"],
  ["bank", "in the bank", "Bank"],
  ["equipped", "equipped", "Equipped"],
] as const;

const QUALITY = [
  "#9d9d9d",
  "#ffffff",
  "#1eff00",
  "#0070dd",
  "#a335ee",
  "#ff8000",
  "#e6cc80",
  "#00ccff",
];
const quality = (q?: number) => QUALITY[q ?? 1] ?? QUALITY[1];

/** An item's tooltip as the game shows it, read by the in-game addon. */
type Described = {
  v?: number;
  lines?: Record<string, { t?: string; c?: string; rt?: string; rc?: string }>;
};
type Tip = { id: string; item: Item; x: number; y: number };
/** Game text without its colour codes and inline textures. */
function plain(s = "") {
  return s
    .replace(/\|c[0-9a-f]{8}/gi, "")
    .replace(/\|r/g, "")
    .replace(/\|T[^|]*\|t/g, "")
    .replace(/\|n/g, "\n");
}

/** An item icon, read from the game's files, with its count over it. */
function Icon({
  id,
  item,
  icons,
  tip,
}: {
  id: string;
  item: Item;
  icons: Record<string, string>;
  tip: (t?: Tip) => void;
}) {
  const url = item.i ? icons[item.i] : undefined;
  return (
    <span
      className="icon"
      style={{ borderColor: quality(item.q) }}
      onMouseMove={(e) => tip({ id, item, x: e.clientX, y: e.clientY })}
      onMouseLeave={() => tip(undefined)}
    >
      {url ? <img src={url} alt={item.n ?? ""} /> : <Package size={16} />}
      {(item.c ?? 1) > 1 && <b>{item.c}</b>}
    </span>
  );
}

/** The tooltip that follows the cursor over an item. */
function Tooltip({ tip, about }: { tip: Tip; about?: Described }) {
  const lines = Object.entries(about?.lines ?? {})
    .sort(([a], [b]) => Number(a) - Number(b))
    .map(([, l]) => l)
    // Saved by an older addon: other addons' lines and the sell price,
    // which is shown below instead.
    .filter((l) => !l.t?.includes("|A:") && !l.t?.startsWith("Sell Price"));
  // Beside the cursor, on whichever side has room.
  const left = tip.x > window.innerWidth - 340;
  const up = tip.y > window.innerHeight / 2;
  return (
    <div
      className="tooltip"
      style={{
        left: left ? undefined : tip.x + 16,
        right: left ? window.innerWidth - tip.x + 16 : undefined,
        top: up ? undefined : tip.y + 16,
        bottom: up ? window.innerHeight - tip.y + 16 : undefined,
      }}
    >
      {lines.length ? (
        lines.map((l, n) => (
          <div key={n} className={n === 0 ? "tipname" : ""}>
            <span style={{ color: n === 0 ? quality(tip.item.q) : "#" + l.c }}>
              {plain(l.t)}
            </span>
            {l.rt && <span style={{ color: "#" + l.rc }}>{plain(l.rt)}</span>}
          </div>
        ))
      ) : (
        <>
          <div className="tipname" style={{ color: quality(tip.item.q) }}>
            {tip.item.n}
          </div>
          <div className="text-zinc-400">
            The rest of this tooltip is recorded the next time this character
            logs out or types /reload.
          </div>
        </>
      )}
      {!!about?.v && (
        <div>
          <span>Sell Price: {gold(about.v)}</span>
        </div>
      )}
    </div>
  );
}

const CLASS_COLORS: Record<number, string> = {
  1: "#C69B6D",
  2: "#F48CBA",
  3: "#AAD372",
  4: "#FFF468",
  5: "#FFFFFF",
  6: "#C41E3A",
  7: "#0070DD",
  8: "#3FC7EB",
  9: "#8788EE",
  11: "#FF7C0A",
};

export function gold(copper = 0) {
  const g = Math.floor(copper / 10000),
    s = Math.floor(copper / 100) % 100,
    c = copper % 100;
  return (
    <span className="whitespace-nowrap">
      {g > 0 && (
        <>
          {g.toLocaleString()}
          <span className="text-yellow-400">g</span>{" "}
        </>
      )}
      {(g > 0 || s > 0) && (
        <>
          {s}
          <span className="text-zinc-300">s</span>{" "}
        </>
      )}
      {c}
      <span className="text-orange-400">c</span>
    </span>
  );
}
function duration(seconds = 0) {
  const d = Math.floor(seconds / 86400),
    h = Math.floor(seconds / 3600) % 24,
    m = Math.floor(seconds / 60) % 60;
  if (d) return `${d}d ${h}h`;
  if (h) return `${h}h ${m}m`;
  return `${m}m`;
}
function seen(time?: number) {
  if (!time) return "";
  const s = Date.now() / 1000 - time;
  if (s < 3600) return "just now";
  if (s < 86400) return Math.floor(s / 3600) + "h ago";
  if (s < 86400 * 30) return Math.floor(s / 86400) + "d ago";
  return new Date(time * 1000).toLocaleDateString();
}
const sorts: [string, string, (a: Alt, b: Alt) => number][] = [
  ["recent", "Last played", (a, b) => (b.time ?? 0) - (a.time ?? 0)],
  ["level", "Level", (a, b) => (b.level ?? 0) - (a.level ?? 0)],
  ["gold", "Gold", (a, b) => (b.money ?? 0) - (a.money ?? 0)],
  ["played", "Time played", (a, b) => (b.played ?? 0) - (a.played ?? 0)],
  ["name", "Name", (a, b) => (a.name ?? a.key).localeCompare(b.name ?? b.key)],
];

type Tab = "items" | "stats" | "skills";

export function Characters({ enabled }: { enabled: boolean }) {
  const [alts, setAlts] = useState<Alt[]>(),
    [error, setError] = useState(""),
    [sort, setSort] = useState(localStorage.getItem("altsort") ?? "recent"),
    [query, setQuery] = useState(""),
    [open, setOpen] = useState<{ key: string; tab: Tab }>(),
    [icons, setIcons] = useState<Record<string, string>>({}),
    [about, setAbout] = useState<Record<string, Described>>({}),
    [tip, setTip] = useState<Tip>();
  // Every item icon any character has, read once from the game's files.
  const iconIds = useMemo(
    () =>
      [
        ...new Set(
          (alts ?? []).flatMap((a) =>
            PLACES.flatMap(([p]) =>
              Object.values(a[p] ?? {}).flatMap((i) => (i.i ? [i.i] : [])),
            ),
          ),
        ),
      ].filter((i) => !(i in icons)),
    [alts],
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
  }, [iconIds]);
  function load() {
    invoke<Alt[]>("execute", {
      action: "ingame_characters",
      args: null,
      progress: new Channel(),
    })
      .then((a) => {
        setAlts(a);
        setError("");
      })
      .then(() =>
        invoke<Record<string, Described>>("execute", {
          action: "ingame_items",
          args: null,
          progress: new Channel(),
        }).then(setAbout, () => {}),
      )
      .catch((e) => {
        setAlts([]);
        setError(String(e));
      });
  }
  useEffect(() => {
    if (enabled) load();
  }, [enabled]);
  if (!enabled) return <p>Choose your WoW Forever folder in Settings first.</p>;
  if (!alts) return <p>Reading your characters…</p>;
  const order = sorts.find((s) => s[0] === sort) ?? sorts[0];
  const list = [...alts].sort(order[2]);
  const totalGold = alts.reduce((n, a) => n + (a.money ?? 0), 0);
  const totalPlayed = alts.reduce((n, a) => n + (a.played ?? 0), 0);
  const ingame = localStorage.getItem("ingame") === "1";
  // Items whose name has the search in it, with who has how many where.
  const q = query.trim().toLowerCase();
  const found = new Map<
    string,
    { id: string; item: Item; total: number; who: [Alt, string, number][] }
  >();
  if (q.length >= 2)
    for (const a of list)
      for (const [place, label] of PLACES)
        for (const [id, item] of Object.entries(a[place] ?? {})) {
          if (!item.n?.toLowerCase().includes(q)) continue;
          const f = found.get(id) ?? { id, item, total: 0, who: [] };
          f.total += item.c ?? 1;
          f.who.push([a, label, item.c ?? 1]);
          found.set(id, f);
        }
  const results = [...found.values()].sort((x, y) =>
    (x.item.n ?? "").localeCompare(y.item.n ?? ""),
  );
  const carries = alts.some((a) => a.bags);
  return (
    <>
      <div className="grid grid-cols-3 gap-3 mb-7">
        <div className="panel px-5 py-4">
          <small>Characters</small>
          <div className="text-3xl font-semibold mt-1">{alts.length}</div>
        </div>
        <div className="panel px-5 py-4">
          <small>Gold on all characters</small>
          <div className="text-3xl font-semibold mt-1">
            {Math.floor(totalGold / 10000).toLocaleString()}
            <span className="text-yellow-400">g</span>
          </div>
        </div>
        <div className="panel px-5 py-4">
          <small>Time played</small>
          <div className="text-3xl font-semibold mt-1">
            {totalPlayed ? duration(totalPlayed) : "—"}
          </div>
        </div>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
        <p>
          The ForeverForge addon records each character when you log out or
          /reload.
        </p>
        <div className="flex items-center gap-2">
          <select
            aria-label="Sort characters"
            value={sort}
            onChange={(e) => {
              setSort(e.target.value);
              localStorage.setItem("altsort", e.target.value);
            }}
          >
            {sorts.map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
          <button onClick={load}>
            <RefreshCw />
            Refresh
          </button>
        </div>
      </div>
      {error && <p className="text-red-300 mb-4">{error}</p>}
      {carries && (
        <section className="panel p-4 mb-4">
          <label className="search">
            <Search size={16} />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Find an item on any character"
              aria-label="Find an item"
            />
          </label>
          {q.length >= 2 && (
            <ul className="finds">
              {!results.length && (
                <li>No character has an item called that.</li>
              )}
              {results.slice(0, 100).map(({ id, item, total, who }) => (
                <li key={item.n + "" + item.i}>
                  <Icon
                    id={id}
                    item={{ ...item, c: total }}
                    icons={icons}
                    tip={setTip}
                  />
                  <div>
                    <div style={{ color: quality(item.q) }}>
                      {item.n} <small>×{total}</small>
                    </div>
                    <small>
                      {who
                        .map(
                          ([a, where, n]) => `${a.name ?? a.key} ${n} ${where}`,
                        )
                        .join(" · ")}
                    </small>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {!alts.length && (
        <section className="panel p-5">
          <p>
            {ingame
              ? "No characters yet. Log in to WoW Forever with the ForeverForge addon on, then log out or /reload."
              : 'The ForeverForge addon isn\'t installed. Turn on "Follow builds in game" on the Talents page, then log in to WoW Forever and log out or /reload.'}
          </p>
        </section>
      )}
      <div className="alts">
        {list.map((a) => {
          const color = CLASS_COLORS[a.classID ?? 0] ?? "#e4e4e7";
          const professions = Object.values(a.professions ?? {});
          const xp = a.xpMax ? (a.xp ?? 0) / a.xpMax : 0;
          const rested = a.xpMax
            ? Math.min(1 - xp, (a.rested ?? 0) / a.xpMax)
            : 0;
          return (
            <section className="panel alt" key={a.key}>
              <div className="flex items-baseline justify-between gap-2">
                <div className="text-lg font-semibold" style={{ color }}>
                  {a.name ?? a.key}
                </div>
                <small
                  title={a.time ? new Date(a.time * 1000).toLocaleString() : ""}
                >
                  {seen(a.time)}
                </small>
              </div>
              <p>
                Level {a.level ?? "?"} {a.race} {a.className}
                {a.itemLevel ? ` · item level ${a.itemLevel}` : ""}
              </p>
              {(a.realm || a.guild) && (
                <p>
                  {a.realm}
                  {a.realm && a.guild && " · "}
                  {a.guild && (
                    <span style={{ color: "#40ff40" }}>&lt;{a.guild}&gt;</span>
                  )}
                </p>
              )}
              {a.xpMax ? (
                <div
                  className="xp"
                  title={
                    `${(a.xp ?? 0).toLocaleString()} / ${a.xpMax.toLocaleString()} XP` +
                    (a.rested ? ` · ${a.rested.toLocaleString()} rested` : "")
                  }
                >
                  <span className="done" style={{ width: xp * 100 + "%" }} />
                  <span
                    className="rested"
                    style={{ left: xp * 100 + "%", width: rested * 100 + "%" }}
                  />
                </div>
              ) : null}
              <dl>
                <dt>Gold</dt>
                <dd>{a.money !== undefined ? gold(a.money) : "—"}</dd>
                <dt>Where</dt>
                <dd>
                  {a.zone || "—"}
                  {a.subzone && a.subzone !== a.zone ? ", " + a.subzone : ""}
                  {a.resting && (
                    <span
                      title="Resting"
                      className="inline-flex ml-1 align-middle text-sky-300"
                    >
                      <Moon size={13} />
                    </span>
                  )}
                </dd>
                <dt>Played</dt>
                <dd>
                  {a.played
                    ? duration(a.played) +
                      (a.playedLevel
                        ? ` · ${duration(a.playedLevel)} this level`
                        : "")
                    : "—"}
                </dd>
                <dt>Professions</dt>
                <dd>
                  {professions.length
                    ? professions.map((p, i) => (
                        <div key={i}>
                          {p.name} {p.level ?? "?"}/{p.max ?? "?"}
                        </div>
                      ))
                    : "—"}
                </dd>
              </dl>
              <div className="flex gap-2 mt-2">
                {(
                  [
                    ["items", "Items", !!a.bags],
                    ["stats", "Stats", !!a.stats],
                    ["skills", "Skills", !!a.skills],
                  ] as const
                )
                  .filter(([, , has]) => has)
                  .map(([tab, label]) => (
                    <button
                      key={tab}
                      className={
                        open?.key === a.key && open.tab === tab ? "primary" : ""
                      }
                      onClick={() =>
                        setOpen(
                          open?.key === a.key && open.tab === tab
                            ? undefined
                            : { key: a.key, tab },
                        )
                      }
                    >
                      {label}
                    </button>
                  ))}
              </div>
              {open?.key === a.key && open.tab === "stats" && a.stats && (
                <StatSheet s={a.stats} />
              )}
              {open?.key === a.key && open.tab === "skills" && a.skills && (
                <SkillList skills={a.skills} />
              )}
              {open?.key === a.key &&
                open.tab === "items" &&
                PLACES.map(([place, , heading]) => {
                  const items = Object.entries(a[place] ?? {}).sort(
                    ([, x], [, y]) =>
                      (y.q ?? 0) - (x.q ?? 0) ||
                      (x.n ?? "").localeCompare(y.n ?? ""),
                  );
                  return (
                    <div key={place} className="mt-2">
                      <small>
                        {heading}
                        {place === "bank" && !a.bank
                          ? ": open the bank in game once to record it"
                          : ""}
                      </small>
                      <div className="icons">
                        {items.map(([id, item]) => (
                          <Icon
                            key={id}
                            id={id}
                            item={item}
                            icons={icons}
                            tip={setTip}
                          />
                        ))}
                      </div>
                    </div>
                  );
                })}
            </section>
          );
        })}
      </div>
      {alts.some((a) => a.money === undefined) && (
        <p className="mt-4">
          Characters without gold or professions were saved by an older version
          of the addon. Log in to them once to fill in the rest.
        </p>
      )}
      {tip && <Tooltip tip={tip} about={about[tip.id]} />}
    </>
  );
}
