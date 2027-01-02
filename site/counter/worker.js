// Counts AppImage downloads on downloads.casualty.games, for
// site/download-stats.sh. Every request goes on to R2 untouched; the count
// is written after the response has started, and a failure there never
// affects the download. No IP address is stored: only a keyed hash of it
// (the /64 for IPv6), so repeat requests from one place count once and the
// stats script can leave out your own.
const FILE = /^\/[a-z]+\/[A-Za-z]+-(\d+\.\d+\.\d+)-x86_64\.AppImage$/;

export default {
  async fetch(request, env, ctx) {
    const response = await fetch(request);
    try {
      const m = new URL(request.url).pathname.match(FILE);
      if (m && request.method === "GET" && (response.status === 200 || response.status === 206)) {
        ctx.waitUntil(record(env, request, response, m[1]).catch(() => {}));
      }
    } catch {}
    return response;
  },
};

async function record(env, request, response, version) {
  const cf = request.cf || {};
  await env.DB.prepare(
    "INSERT INTO downloads (at, path, version, status, range, country, asn, org, ua, who) VALUES (?,?,?,?,?,?,?,?,?,?)",
  )
    .bind(
      new Date().toISOString(),
      new URL(request.url).pathname,
      version,
      response.status,
      request.headers.get("range"),
      cf.country || null,
      cf.asn || null,
      cf.asOrganization || null,
      (request.headers.get("user-agent") || "").slice(0, 300),
      await who(env.SALT, request.headers.get("cf-connecting-ip") || ""),
    )
    .run();
}

// The network a request came from: the whole IPv4 address, or the first
// half of an IPv6 one, which is what a home connection is given.
export function network(ip) {
  if (!ip.includes(":")) return ip;
  const [head, tail = ""] = ip.split("::");
  const a = head ? head.split(":") : [];
  const b = tail ? tail.split(":") : [];
  const full = [...a, ...Array(8 - a.length - b.length).fill("0"), ...b];
  return full
    .slice(0, 4)
    .map((p) => parseInt(p, 16).toString(16))
    .join(":");
}

async function who(salt, ip) {
  if (!salt || !ip) return null;
  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey("raw", enc.encode(salt), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const sig = new Uint8Array(await crypto.subtle.sign("HMAC", key, enc.encode(network(ip))));
  return [...sig.slice(0, 8)].map((x) => x.toString(16).padStart(2, "0")).join("");
}
