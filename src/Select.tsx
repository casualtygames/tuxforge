import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ChevronDown } from "lucide-react";

// A dropdown drawn in the page. WebKitGTK's native <select> popup leaves
// stray empty rows behind, so every dropdown in the app uses this instead.
export function Select(props: {
  value: string | number;
  options: [string | number, string][];
  onChange: (value: string) => void;
  label?: string;
  disabled?: boolean;
  className?: string;
}) {
  const { options, disabled } = props;
  const value = String(props.value);
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [place, setPlace] = useState<React.CSSProperties>({});
  const typed = useRef({ text: "", at: 0 });
  const current = options.findIndex(([v]) => String(v) === value);

  function show() {
    if (disabled) return;
    setActive(Math.max(0, current));
    setOpen(true);
  }
  function choose(i: number) {
    setOpen(false);
    button.current?.focus();
    const v = String(options[i][0]);
    if (v !== value) props.onChange(v);
  }

  // Fixed position, so panels with hidden overflow don't clip the list.
  useLayoutEffect(() => {
    if (!open || !button.current || !list.current) return;
    const r = button.current.getBoundingClientRect();
    const h = list.current.offsetHeight;
    const below = window.innerHeight - r.bottom - 8;
    const up = below < h && r.top - 8 > below;
    setPlace({
      left: r.left,
      minWidth: r.width,
      ...(up
        ? { bottom: window.innerHeight - r.top + 4 }
        : { top: r.bottom + 4 }),
      maxHeight: Math.max(
        120,
        (up ? r.top : window.innerHeight - r.bottom) - 12,
      ),
    });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      const t = e.target as Node;
      if (list.current?.contains(t) || button.current?.contains(t)) return;
      setOpen(false);
    };
    const away = () => setOpen(false);
    document.addEventListener("mousedown", close);
    window.addEventListener("resize", away);
    window.addEventListener("blur", away);
    document.addEventListener("scroll", close, true);
    return () => {
      document.removeEventListener("mousedown", close);
      window.removeEventListener("resize", away);
      window.removeEventListener("blur", away);
      document.removeEventListener("scroll", close, true);
    };
  }, [open]);

  useEffect(() => {
    if (open)
      list.current
        ?.querySelector(`[data-i="${active}"]`)
        ?.scrollIntoView({ block: "nearest" });
  }, [open, active]);

  function key(e: React.KeyboardEvent) {
    const last = options.length - 1;
    const move = (i: number) => {
      e.preventDefault();
      if (open) setActive(Math.min(last, Math.max(0, i)));
      else show();
    };
    switch (e.key) {
      case "ArrowDown":
        return move(active + 1);
      case "ArrowUp":
        return move(active - 1);
      case "Home":
        return move(0);
      case "End":
        return move(last);
      case "Enter":
      case " ":
        e.preventDefault();
        return open ? choose(active) : show();
      case "Escape":
        if (open) {
          e.preventDefault();
          setOpen(false);
        }
        return;
      case "Tab":
        return setOpen(false);
    }
    // Typing jumps to the first option starting with the typed letters.
    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const now = Date.now();
      const t = typed.current;
      t.text = (now - t.at > 700 ? "" : t.text) + e.key.toLowerCase();
      t.at = now;
      const i = options.findIndex(([, l]) =>
        l.toLowerCase().startsWith(t.text),
      );
      if (i < 0) return;
      if (open) setActive(i);
      else if (String(options[i][0]) !== value)
        props.onChange(String(options[i][0]));
    }
  }

  return (
    <>
      <button
        ref={button}
        type="button"
        className={"select " + (props.className ?? "")}
        aria-label={props.label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-activedescendant={open ? `${id}-${active}` : undefined}
        disabled={disabled}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={key}
      >
        {/* Every label sits in one grid cell, so the button is as wide as
            the longest one and doesn't resize when the choice changes. */}
        <span className="select-labels">
          {options.map(([v, l], i) => (
            <span key={String(v)} aria-hidden={i !== current}>
              {l}
            </span>
          ))}
        </span>
        <ChevronDown size={15} aria-hidden />
      </button>
      {/* In <body>, not inside a surrounding <label>: a click inside a label
          also clicks its button, which would reopen the list. */}
      {open &&
        createPortal(
          <ul
            ref={list}
            id={id}
            role="listbox"
            aria-label={props.label}
            className="select-list"
            style={place}
          >
            {options.map(([v, l], i) => (
              <li
                key={String(v)}
                id={`${id}-${i}`}
                data-i={i}
                role="option"
                aria-selected={i === current}
                className={i === active ? "active" : undefined}
                onMouseEnter={() => setActive(i)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => choose(i)}
              >
                {l}
              </li>
            ))}
          </ul>,
          document.body,
        )}
    </>
  );
}
