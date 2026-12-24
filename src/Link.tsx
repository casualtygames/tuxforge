import { useState, useEffect } from "react";
import { invoke, Channel } from "@tauri-apps/api/core";
import { Link2, Search } from "lucide-react";

type Suggestion = {
  id: number;
  name: string;
  slug: string;
  downloads: number;
  folderMatch: boolean;
};
const compact = new Intl.NumberFormat("en", { notation: "compact" });

/** Finds and links a CurseForge project for an unmapped addon folder. */
export function LinkPanel({
  name,
  official,
  busy,
  link,
}: {
  name: string;
  official: boolean;
  busy: boolean;
  link: (target: string) => void;
}) {
  const [found, show] = useState<Suggestion[]>(),
    [target, edit] = useState("");
  useEffect(() => {
    let stale = false;
    show(undefined);
    invoke<Suggestion[]>("execute", {
      action: "suggest",
      args: { name, official },
      progress: new Channel(),
    })
      .then((s) => !stale && show(s))
      .catch(() => !stale && show([]));
    return () => {
      stale = true;
    };
  }, [name, official]);
  return (
    <div className="mt-3 border-t border-zinc-700 pt-3">
      <p className="font-semibold text-zinc-200">Link to CurseForge</p>
      <p>
        Linking lets this addon get updates. The project's current release is
        downloaded first to check it contains a compatible {name} folder.
      </p>
      {!found && <p>Looking for matches…</p>}
      {found && !found.length && (
        <p>No likely matches. Paste the addon's CurseForge page below.</p>
      )}
      {found?.map((s) => (
        <div
          key={s.id}
          className="flex items-center justify-between gap-3 py-1"
        >
          <div className="min-w-0 break-words">
            {s.name}
            <p>
              #{s.id} · {compact.format(s.downloads)} downloads
              {s.folderMatch && " · ships a " + name + " folder"}
            </p>
          </div>
          <button
            className="shrink-0"
            disabled={busy}
            onClick={() => link(String(s.id))}
          >
            <Link2 />
            Link
          </button>
        </div>
      ))}
      <div className="flex gap-2 mt-2">
        <label className="flex-1">
          <Search />
          <input
            className="w-full bg-transparent outline-none"
            aria-label={"CurseForge link for " + name}
            placeholder="CurseForge URL, slug or project ID"
            value={target}
            onChange={(e) => edit(e.target.value)}
            onKeyDown={(e) =>
              e.key === "Enter" && target.trim() && link(target.trim())
            }
          />
        </label>
        <button
          disabled={busy || !target.trim()}
          onClick={() => link(target.trim())}
        >
          <Link2 />
          Link
        </button>
      </div>
    </div>
  );
}
