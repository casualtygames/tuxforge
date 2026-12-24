// Reading talent builds shared by WoW Forever talent sites. Links are
// decoded locally; nothing is fetched from the sites.

export type ImportTalent = {
  id: number;
  name: string | null;
  tier: number;
  column: number;
  ranks: number;
  requires: Prereq[];
};
/** `any`: one of the talent's `any` prerequisites is enough; the others
 * are all required. */
export type Prereq = { id: number; rank: number; any?: boolean };
/** Whether a talent's prerequisites are met for the given ranks. */
export function prereqsMet(requires: Prereq[], rank: (id: number) => number) {
  const met = (q: Prereq) => rank(q.id) >= q.rank;
  const any = requires.filter((q) => q.any);
  return (
    requires.filter((q) => !q.any).every(met) && (!any.length || any.some(met))
  );
}
export type ImportTree = {
  id: number;
  class: number;
  /** The tab's skill line, which in-game build codes use. */
  skill: number;
  talents: ImportTalent[];
};
export type ImportClass = { id: number; name: string };
/** A decoded build: final ranks per talent, without a spend order. */
export type Decoded = {
  source: string;
  class: number;
  name: string;
  ranks: Map<number, number>;
  /** A spend order, when the source records one. */
  order?: number[];
};

/** "Nature's Grasp" -> "natures-grasp", the slug style talent sites use. */
export function slug(name: string) {
  return name
    .toLowerCase()
    .replace(/['’]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}
function base64url(s: string) {
  const b = s.replace(/-/g, "+").replace(/_/g, "/");
  const bin = atob(b + "=".repeat((4 - (b.length % 4)) % 4));
  return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
}

/** ForeverTalent (forevertalents.net) share links: /<class>/#b=<base64 JSON>
 * with `c` the class slug and `a` mapping "<class>:<talent-slug>" to ranks. */
function foreverTalents(
  url: URL,
  trees: ImportTree[],
  classes: ImportClass[],
): Decoded {
  const payload = new URLSearchParams(url.hash.slice(1)).get("b");
  if (!payload) throw new Error("This ForeverTalent link has no build in it");
  const v = JSON.parse(base64url(payload));
  const cls = classes.find((c) => slug(c.name) === String(v.c));
  if (!cls || typeof v.a !== "object" || !v.a)
    throw new Error("This ForeverTalent link isn't a WoW Forever build");
  const bySlug = new Map<string, ImportTalent>();
  for (const tree of trees.filter((t) => t.class === cls.id))
    for (const t of tree.talents)
      if (t.name) {
        // Sites differ on apostrophes: "natures-focus" or "nature-s-focus".
        const key = cls.name.toLowerCase() + ":";
        bySlug.set(key + slug(t.name), t);
        bySlug.set(key + slug(t.name.replace(/['’]/g, " ")), t);
      }
  const ranks = new Map<number, number>();
  const unknown: string[] = [];
  for (const [key, rank] of Object.entries(v.a)) {
    const t = bySlug.get(key.toLowerCase());
    const r = Number(rank);
    if (!t) unknown.push(key.split(":").pop() ?? key);
    else if (r > 0) ranks.set(t.id, Math.min(r, t.ranks));
  }
  if (unknown.length)
    throw new Error(
      "Some talents aren't in your game's talent data yet: " +
        unknown.join(", "),
    );
  return {
    source: "ForeverTalent",
    class: cls.id,
    name: cls.name + " build (ForeverTalent)",
    ranks,
  };
}

/** The game's own build codes, e.g. "v9_594.50002-184.552333…": per tab,
 * its skill line and one rank digit per talent in tier then column order. */
function gameCode(
  code: string,
  trees: ImportTree[],
  classes: ImportClass[],
): Decoded {
  const m = /^v9_((?:\d+\.\d+)(?:-\d+\.\d+)*)$/.exec(code);
  if (!m) throw new Error("Unknown build code version");
  const ranks = new Map<number, number>();
  let cls = 0;
  for (const part of m[1].split("-")) {
    const [skill, digits] = part.split(".");
    const tree = trees.find((t) => t.skill === Number(skill));
    if (!tree)
      throw new Error("This code is for a tree your game doesn't have");
    if (cls && tree.class !== cls)
      throw new Error("This code mixes trees from different classes");
    cls = tree.class;
    const talents = [...tree.talents].sort(
      (a, b) => a.tier - b.tier || a.column - b.column,
    );
    if (digits.length > talents.length)
      throw new Error("This code doesn't match your game's talent trees");
    [...digits].forEach((d, i) => {
      const r = Number(d);
      if (r > talents[i].ranks)
        throw new Error("This code doesn't match your game's talent trees");
      if (r) ranks.set(talents[i].id, r);
    });
  }
  const name = classes.find((c) => c.id === cls)?.name ?? "Imported";
  return { source: "in-game code", class: cls, name: name + " build", ranks };
}

/** The game's build code for final ranks: tabs in order, each as its skill
 * line and rank digits in tier then column order, trailing zeros dropped. */
export function encodeGameCode(
  ranks: Map<number, number>,
  trees: (ImportTree & { order: number })[],
) {
  const parts = [...trees]
    .sort((a, b) => a.order - b.order)
    .map((tree) => {
      const digits = [...tree.talents]
        .sort((a, b) => a.tier - b.tier || a.column - b.column)
        .map((t) => ranks.get(t.id) ?? 0)
        .join("")
        .replace(/0+$/, "");
      return digits ? tree.skill + "." + digits : "";
    })
    .filter(Boolean);
  return parts.length ? "v9_" + parts.join("-") : "";
}

/** A Talents Forever link: `talentsforever.com/<class>/<level>/<tree>-<tree>-<tree>-<version>`,
 * one rank digit per talent in tier then column order, tabs in order. */
function talentsForever(
  url: URL,
  trees: (ImportTree & { order?: number })[],
  classes: ImportClass[],
): Decoded {
  const [, cls, , code] = url.pathname.split("/");
  const c = classes.find((c) => slug(c.name) === cls);
  const parts = code?.split("-") ?? [];
  if (
    !c ||
    parts.length !== 4 ||
    !parts.slice(0, 3).every((p) => /^\d*$/.test(p))
  )
    throw new Error("That isn't a Talents Forever build link");
  const own = trees
    .filter((t) => t.class === c.id)
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  const ranks = new Map<number, number>();
  parts.slice(0, 3).forEach((digits, i) => {
    const talents = [...(own[i]?.talents ?? [])].sort(
      (a, b) => a.tier - b.tier || a.column - b.column,
    );
    if (digits.length > talents.length)
      throw new Error("This build doesn't match your game's talent trees");
    [...digits].forEach((d, j) => {
      const r = Number(d);
      if (r > talents[j].ranks)
        throw new Error("This build doesn't match your game's talent trees");
      if (r) ranks.set(talents[j].id, r);
    });
  });
  return {
    source: "Talents Forever",
    class: c.id,
    name: c.name + " build",
    ranks,
  };
}

/** Decodes a pasted link or code from a supported WoW Forever site. */
export function decodeLink(
  text: string,
  trees: ImportTree[],
  classes: ImportClass[],
): Decoded {
  const raw = text.trim();
  if (/^v\d+_/.test(raw)) return gameCode(raw, trees, classes);
  let url: URL;
  try {
    url = new URL(raw.includes("://") ? raw : "https://" + raw);
  } catch {
    throw new Error("That isn't a build link or code");
  }
  const host = url.hostname.replace(/^www\./, "");
  if (host === "forevertalents.net") return foreverTalents(url, trees, classes);
  if (host === "talentsforever.com") return talentsForever(url, trees, classes);
  if (host === "icy-veins.com") {
    if (!url.pathname.startsWith("/wow-forever/"))
      throw new Error("Only WoW Forever builds can be imported");
    throw new Error(
      "Icy Veins links aren't supported yet. Send one to the developer so its format can be added",
    );
  }
  throw new Error("Links from " + host + " aren't supported");
}

/** A legal spend order for final ranks: the main tree first, lower tiers
 * first, each point only once the game would allow it. Null if the ranks
 * can't be reached legally. */
export function autoOrder(
  ranks: Map<number, number>,
  trees: ImportTree[],
): number[] | null {
  const own = trees.filter((t) => t.talents.some((x) => ranks.has(x.id)));
  const target = (tree: ImportTree) =>
    tree.talents.reduce((n, t) => n + (ranks.get(t.id) ?? 0), 0);
  own.sort((a, b) => target(b) - target(a));
  const have = new Map<number, number>();
  const spent = new Map<number, number>();
  const order: number[] = [];
  const total = [...ranks.values()].reduce((a, b) => a + b, 0);
  while (order.length < total) {
    let picked: ImportTalent | undefined, from: ImportTree | undefined;
    for (const tree of own) {
      picked = [...tree.talents]
        .sort((a, b) => a.tier - b.tier || a.column - b.column)
        .find(
          (t) =>
            (have.get(t.id) ?? 0) < (ranks.get(t.id) ?? 0) &&
            (spent.get(tree.id) ?? 0) >= t.tier * 5 &&
            prereqsMet(t.requires, (id) => have.get(id) ?? 0),
        );
      if (picked) {
        from = tree;
        break;
      }
    }
    if (!picked || !from) return null;
    order.push(picked.id);
    have.set(picked.id, (have.get(picked.id) ?? 0) + 1);
    spent.set(from.id, (spent.get(from.id) ?? 0) + 1);
  }
  return order;
}

/** Pages listing WoW Forever builds, per class slug. */
/** Icy Veins' WoW Forever guides per class: spec and role, as in their
 * page addresses. */
const ICY_VEINS_SPECS: Record<string, [string, string][]> = {
  druid: [
    ["balance", "ranged-dps"],
    ["feral", "melee-dps-and-tank"],
    ["restoration", "healer"],
  ],
  hunter: [
    ["beast-mastery", "ranged-dps"],
    ["marksmanship", "ranged-dps"],
    ["survival", "melee-dps"],
  ],
  mage: [
    ["arcane", "ranged-dps"],
    ["fire", "ranged-dps"],
    ["frost", "ranged-dps"],
  ],
  paladin: [
    ["holy", "healer"],
    ["protection", "tank"],
    ["retribution", "melee-dps"],
  ],
  priest: [
    ["discipline", "healer"],
    ["holy", "healer"],
    ["shadow", "ranged-dps"],
  ],
  rogue: [
    ["assassination", "melee-dps"],
    ["combat", "melee-dps"],
    ["subtlety", "melee-dps"],
  ],
  shaman: [
    ["elemental", "ranged-dps"],
    ["enhancement", "melee-dps"],
    ["restoration", "healer"],
  ],
  warlock: [
    ["affliction", "ranged-dps"],
    ["demonology", "ranged-dps"],
    ["destruction", "ranged-dps"],
  ],
  warrior: [
    ["arms", "melee-dps"],
    ["fury", "melee-dps"],
    ["protection", "tank"],
  ],
};
const ICY_VEINS = "https://www.icy-veins.com/wow-forever/";
/** Icy Veins guide pages for a class ("warrior"). */
export function icyVeinsGuides(cls: string) {
  return (ICY_VEINS_SPECS[cls] ?? []).map(([spec, role]) => ({
    spec: spec
      .split("-")
      .map((w) => w[0].toUpperCase() + w.slice(1))
      .join(" "),
    leveling: `${ICY_VEINS}${spec}-${cls}-leveling`,
    endgame: `${ICY_VEINS}${spec}-${cls}-${role}-pve-spec-builds-talents`,
  }));
}
/** Whether text is an Icy Veins link, which the app decodes with Icy
 * Veins' talent data. */
export function isIcyVeins(raw: string) {
  return /^(https?:)?\/\/(www\.)?icy-veins\.com\//i.test(raw.trim());
}
/** Points per tree for final ranks, e.g. "0 / 51 / 0". */
export function pointSplit(
  ranks: Map<number, number>,
  trees: { order: number; talents: { id: number }[] }[],
) {
  return [...trees]
    .sort((a, b) => a.order - b.order)
    .map((t) => t.talents.reduce((n, x) => n + (ranks.get(x.id) ?? 0), 0))
    .join(" / ");
}

export const BUILD_SITES: { name: string; url: (cls: string) => string }[] = [
  {
    name: "Icy Veins",
    url: (cls) =>
      "https://www.icy-veins.com/wow-forever/" + cls + "-talent-calculator",
  },
  {
    name: "Talents Forever",
    url: (cls) => "https://talentsforever.com/" + cls,
  },
  {
    name: "ForeverTalent",
    url: (cls) => "https://forevertalents.net/" + cls + "/",
  },
  {
    name: "Forever Calc",
    url: (cls) => "https://forevercalc.com/" + cls + "/",
  },
];
