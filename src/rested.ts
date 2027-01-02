// Rested XP while a character is logged out, from what the TuxForge addon
// saved as they left. Classic's rules: in an inn or a city, 5% of a level
// every 8 hours; anywhere else a quarter of that; at most 1.5 levels.
// Each login checks the rule against the game (`restedChecks`), and the
// rate is scaled to match if Forever differs.

export type RestedCheck = {
  /** Seconds logged out. */
  away: number;
  before: number;
  after: number;
  resting: boolean;
  xpMax: number;
};
export type RestedInfo = {
  level?: number;
  maxLevel?: number;
  xpMax?: number;
  rested?: number;
  resting?: boolean;
  /** Saved as the character logged out (true) or at a /reload (false). */
  loggedOut?: boolean;
  restedChecks?: RestedCheck[];
  time?: number;
};

const LEVEL_PER_SECOND = 0.05 / (8 * 3600);
export const CAP = 1.5;
const OUTSIDE = 0.25;

/** XP per second for a level needing `xpMax`, before any scaling. */
export function rate(xpMax: number, resting: boolean) {
  return xpMax * LEVEL_PER_SECOND * (resting ? 1 : OUTSIDE);
}

/** How Forever's rate compares with the rule, from every character's
 * checks: 1 when it matches or nothing is known yet. Checks that hit the
 * cap, or gained nothing, say nothing about the rate. */
export function factor(all: RestedInfo[]) {
  const ratios: number[] = [];
  for (const c of all)
    for (const k of c.restedChecks ?? []) {
      const gained = k.after - k.before;
      const expected = rate(k.xpMax, k.resting) * k.away;
      if (gained <= 0 || expected <= 0 || k.after >= k.xpMax * CAP * 0.98)
        continue;
      ratios.push(gained / expected);
    }
  if (!ratios.length) return { factor: 1, checks: 0 };
  ratios.sort((a, b) => a - b);
  const mid = ratios[Math.floor(ratios.length / 2)];
  // Within 10% is the rule itself: rounding and time spent loading.
  return { factor: Math.abs(mid - 1) <= 0.1 ? 1 : mid, checks: ratios.length };
}

export type Rested = {
  /** Rested XP now, or as saved when it can't be worked out. */
  xp: number;
  /** As a share of the level. */
  share: number;
  full: boolean;
  /** When it will be full, in seconds, while logged out. */
  fullAt?: number;
  /** Worked out for now (true) or as the game last saved it (false). */
  live: boolean;
};

/** Rested XP for a character at `now` (seconds), or undefined at the
 * level cap or without the data. `playing` is true when it may be the
 * character in game right now, whose rest isn't growing. */
export function restedNow(
  c: RestedInfo,
  now: number,
  scale: number,
  playing: boolean,
): Rested | undefined {
  if (!c.xpMax || c.rested === undefined) return;
  if (c.maxLevel && c.level && c.level >= c.maxLevel) return;
  const cap = c.xpMax * CAP;
  const saved = Math.min(cap, c.rested);
  // Older saves don't say; most were made at logout.
  const offline = c.loggedOut !== false && !playing && c.time !== undefined;
  if (!offline)
    return {
      xp: saved,
      share: saved / c.xpMax,
      full: saved >= cap,
      live: false,
    };
  const perSecond = rate(c.xpMax, !!c.resting) * scale;
  const xp = Math.min(cap, saved + perSecond * Math.max(0, now - c.time!));
  return {
    xp,
    share: xp / c.xpMax,
    full: xp >= cap,
    fullAt: xp < cap ? now + (cap - xp) / perSecond : undefined,
    live: true,
  };
}
