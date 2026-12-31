import { useEffect, useState, type ReactNode } from "react";
import { Download, KeyRound, RotateCcw, Trash2 } from "lucide-react";

/** What a dialog is about: sets its icon and the confirm button's look. */
export type Kind = "delete" | "restore" | "update" | "key";

const ICONS = {
  delete: <Trash2 className="text-red-400" />,
  restore: <RotateCcw className="text-orange-300" />,
  update: <Download className="text-orange-300" />,
  key: <KeyRound className="text-red-400" />,
};
const BUTTON_ICONS = {
  delete: <Trash2 />,
  restore: <RotateCcw />,
  update: <Download />,
  key: <Trash2 />,
};

/** A confirmation in the app's own style, over a dimmed page. */
export function Dialog({
  kind,
  title,
  action,
  busy = false,
  onCancel,
  onConfirm,
  children,
}: {
  kind: Kind;
  title: string;
  action: string;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
  children?: ReactNode;
}) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onCancel();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onCancel]);
  const danger = kind === "delete" || kind === "key";
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6 dialog-backdrop"
      onClick={onCancel}
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-labelledby="dialog-title"
        className="panel p-6 w-full max-w-lg shadow-2xl dialog"
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="dialog-title" className="flex items-center gap-2">
          {ICONS[kind]}
          {title}
        </h2>
        {children}
        <div className="flex justify-end gap-2 mt-5">
          {/* Cancel takes focus, so Enter never confirms by accident. */}
          <button autoFocus onClick={onCancel}>
            Cancel
          </button>
          <button
            className={danger ? "danger" : "primary"}
            disabled={busy}
            onClick={onConfirm}
          >
            {BUTTON_ICONS[kind]}
            {action}
          </button>
        </div>
      </section>
    </div>
  );
}

type Question = {
  kind: Kind;
  title: string;
  action: string;
  body?: ReactNode;
};
let show: ((q: Question & { answer: (yes: boolean) => void }) => void) | null =
  null;

/** Asks for a confirmation; resolves true if the user confirms. */
export function ask(q: Question): Promise<boolean> {
  return new Promise((answer) => {
    if (show) show({ ...q, answer });
    else answer(false);
  });
}

/** Shows the dialogs ask() opens. Rendered once, near the top of the app. */
export function AskHost() {
  const [q, setQ] = useState<Question & { answer: (yes: boolean) => void }>();
  useEffect(() => {
    show = setQ;
    return () => {
      show = null;
    };
  }, []);
  if (!q) return null;
  const done = (yes: boolean) => {
    setQ(undefined);
    q.answer(yes);
  };
  return (
    <Dialog
      kind={q.kind}
      title={q.title}
      action={q.action}
      onCancel={() => done(false)}
      onConfirm={() => done(true)}
    >
      {q.body}
    </Dialog>
  );
}
