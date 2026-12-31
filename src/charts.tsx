import { useEffect, useRef, useState, type ReactNode } from "react";

/** The one series color, checked against the panel background. */
export const SERIES = "#e97c3f";
const GRID = "#2b2c35";
const AXIS_TEXT = "#a1a1aa";
const SURFACE = "#191a21";

/** The rendered width of an element, kept up to date. */
function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(600);
  useEffect(() => {
    if (!ref.current) return;
    const o = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    o.observe(ref.current);
    return () => o.disconnect();
  }, []);
  return [ref, width] as const;
}

/** About `count` round tick values covering lo..hi; whole numbers only
 * with `integer`, as for levels. */
export function ticks(lo: number, hi: number, count = 4, integer = false) {
  if (hi <= lo) hi = lo + 1;
  const raw = (hi - lo) / count;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step =
    [1, 2, 2.5, 5, 10]
      .map((m) => m * mag)
      .find((s) => s >= raw && (!integer || Number.isInteger(s))) ??
    Math.max(integer ? 1 : 0, mag * 10);
  const out = [];
  for (let v = Math.floor(lo / step) * step; v <= hi + step * 1e-9; v += step)
    out.push(Number(v.toFixed(10)));
  if (out[out.length - 1] < hi) out.push(out[out.length - 1] + step);
  return out;
}

/** 1,234 in full under 10,000, else 12K, 1.2M. */
export function compact(n: number) {
  const a = Math.abs(n);
  if (a < 10000) return Math.round(n).toLocaleString();
  if (a < 1e6) return Math.round(n / 1000) + "K";
  return (n / 1e6).toFixed(1).replace(/\.0$/, "") + "M";
}

const PAD = { top: 12, right: 16, bottom: 26, left: 52 };

type Point = { x: number; y: number; tip: ReactNode };

/** A single-series line chart with a crosshair and a tooltip on hover.
 * `step` holds each value until the next point, as for levels. */
export function LineChart({
  points,
  xLabel,
  yLabel,
  label,
  step = false,
  height = 200,
  xTicks,
  integer = false,
}: {
  points: Point[];
  xLabel: (x: number) => string;
  yLabel: (y: number) => string;
  label: string;
  step?: boolean;
  height?: number;
  xTicks?: number[];
  integer?: boolean;
}) {
  const [ref, width] = useWidth();
  const [hover, setHover] = useState<number>();
  if (points.length < 2) return null;
  const xs = points.map((p) => p.x),
    ys = points.map((p) => p.y);
  const x0 = Math.min(...xs),
    x1 = Math.max(...xs);
  const yt = ticks(Math.min(...ys), Math.max(...ys), 4, integer);
  const y0 = yt[0],
    y1 = yt[yt.length - 1];
  const w = Math.max(200, width),
    plotW = w - PAD.left - PAD.right,
    plotH = height - PAD.top - PAD.bottom;
  const sx = (x: number) => PAD.left + ((x - x0) / (x1 - x0 || 1)) * plotW;
  const sy = (y: number) =>
    PAD.top + plotH - ((y - y0) / (y1 - y0 || 1)) * plotH;
  let d = "";
  points.forEach((p, i) => {
    if (!i) d += `M${sx(p.x)},${sy(p.y)}`;
    else if (step) d += `H${sx(p.x)}V${sy(p.y)}`;
    else d += `L${sx(p.x)},${sy(p.y)}`;
  });
  const xt = xTicks ?? ticks(x0, x1, Math.max(2, Math.floor(plotW / 110)));
  const shownX = xt.filter((t) => t >= x0 && t <= x1);
  function move(e: React.MouseEvent<SVGRectElement>) {
    const r = e.currentTarget.getBoundingClientRect();
    const x = x0 + ((e.clientX - r.left) / r.width) * (x1 - x0);
    let best = 0;
    points.forEach((p, i) => {
      if (Math.abs(p.x - x) < Math.abs(points[best].x - x)) best = i;
    });
    setHover(best);
  }
  const h = hover !== undefined ? points[hover] : undefined;
  return (
    <div ref={ref} className="chart" style={{ height }}>
      <svg width={w} height={height} role="img" aria-label={label}>
        {yt.map((t) => (
          <g key={t}>
            <line
              x1={PAD.left}
              x2={w - PAD.right}
              y1={sy(t)}
              y2={sy(t)}
              stroke={GRID}
            />
            <text
              x={PAD.left - 8}
              y={sy(t) + 4}
              textAnchor="end"
              fill={AXIS_TEXT}
              fontSize={11}
            >
              {yLabel(t)}
            </text>
          </g>
        ))}
        {shownX.map((t) => (
          <text
            key={t}
            x={sx(t)}
            y={height - 8}
            textAnchor="middle"
            fill={AXIS_TEXT}
            fontSize={11}
          >
            {xLabel(t)}
          </text>
        ))}
        <path
          d={d}
          fill="none"
          stroke={SERIES}
          strokeWidth={2}
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        {h && (
          <>
            <line
              x1={sx(h.x)}
              x2={sx(h.x)}
              y1={PAD.top}
              y2={PAD.top + plotH}
              stroke={AXIS_TEXT}
              strokeOpacity={0.4}
            />
            <circle
              cx={sx(h.x)}
              cy={sy(h.y)}
              r={5}
              fill={SERIES}
              stroke={SURFACE}
              strokeWidth={2}
            />
          </>
        )}
        <rect
          x={PAD.left}
          y={0}
          width={plotW}
          height={height}
          fill="transparent"
          onMouseMove={move}
          onMouseLeave={() => setHover(undefined)}
        />
      </svg>
      {h && (
        <ChartTip x={sx(h.x)} width={w}>
          {h.tip}
        </ChartTip>
      )}
    </div>
  );
}

/** Columns from one baseline, with an optional dashed average line. */
export function ColumnChart({
  bars,
  yLabel,
  label,
  average,
  height = 200,
}: {
  bars: { label: string; value: number; tip: ReactNode }[];
  yLabel: (y: number) => string;
  label: string;
  average?: { value: number; name: string };
  height?: number;
}) {
  const [ref, width] = useWidth();
  const [hover, setHover] = useState<number>();
  if (!bars.length) return null;
  const yt = ticks(
    0,
    Math.max(...bars.map((b) => b.value), average?.value ?? 0),
  );
  const y1 = yt[yt.length - 1];
  // Room on the right for the average line's name and number.
  const right = average ? 86 : PAD.right;
  const w = Math.max(200, width),
    plotW = w - PAD.left - right,
    plotH = height - PAD.top - PAD.bottom;
  const band = plotW / bars.length;
  const bw = Math.min(24, Math.max(3, band - 2));
  const sy = (y: number) => PAD.top + plotH - (y / (y1 || 1)) * plotH;
  const every = Math.max(1, Math.ceil(bars.length / Math.floor(plotW / 70)));
  const r = Math.min(4, bw / 2);
  return (
    <div ref={ref} className="chart" style={{ height }}>
      <svg width={w} height={height} role="img" aria-label={label}>
        {yt.map((t) => (
          <g key={t}>
            <line
              x1={PAD.left}
              x2={w - right}
              y1={sy(t)}
              y2={sy(t)}
              stroke={GRID}
            />
            <text
              x={PAD.left - 8}
              y={sy(t) + 4}
              textAnchor="end"
              fill={AXIS_TEXT}
              fontSize={11}
            >
              {yLabel(t)}
            </text>
          </g>
        ))}
        {bars.map((b, i) => {
          const cx = PAD.left + band * i + band / 2;
          const top = sy(b.value),
            base = sy(0);
          const hgt = Math.max(0, base - top);
          const rr = Math.min(r, hgt);
          // Rounded at the data end, square at the baseline.
          const path = `M${cx - bw / 2},${base}V${top + rr}Q${cx - bw / 2},${top} ${cx - bw / 2 + rr},${top}H${cx + bw / 2 - rr}Q${cx + bw / 2},${top} ${cx + bw / 2},${top + rr}V${base}Z`;
          return (
            <g key={i}>
              <path
                d={path}
                fill={SERIES}
                opacity={hover === undefined || hover === i ? 1 : 0.55}
              />
              {i % every === 0 && (
                <text
                  x={cx}
                  y={height - 8}
                  textAnchor="middle"
                  fill={AXIS_TEXT}
                  fontSize={11}
                >
                  {b.label}
                </text>
              )}
              <rect
                x={PAD.left + band * i}
                y={PAD.top}
                width={band}
                height={plotH}
                fill="transparent"
                onMouseEnter={() => setHover(i)}
                onMouseLeave={() => setHover(undefined)}
              />
            </g>
          );
        })}
        {average && (
          <g pointerEvents="none">
            <line
              x1={PAD.left}
              x2={w - right}
              y1={sy(average.value)}
              y2={sy(average.value)}
              stroke={AXIS_TEXT}
              strokeWidth={1.5}
              strokeDasharray="6 4"
            />
            <text
              x={w - right + 6}
              y={sy(average.value) + 4}
              textAnchor="start"
              fill={AXIS_TEXT}
              fontSize={11}
            >
              {average.name} {yLabel(average.value)}
            </text>
          </g>
        )}
      </svg>
      {hover !== undefined && (
        <ChartTip x={PAD.left + band * hover + band / 2} width={w}>
          {bars[hover].tip}
        </ChartTip>
      )}
    </div>
  );
}

function ChartTip({
  x,
  width,
  children,
}: {
  x: number;
  width: number;
  children: ReactNode;
}) {
  const left = x > width - 200;
  return (
    <div
      className="chart-tip"
      style={left ? { right: width - x + 12 } : { left: x + 12 }}
    >
      {children}
    </div>
  );
}
