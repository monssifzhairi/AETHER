"use client";

// Small dependency-free SVG charts.

export interface Series {
  label: string;
  color: string;
  values: number[]; // aligned to `xValues`
}

export function LineChart({
  xValues,
  series,
  height = 120,
  yMin,
  yMax,
  formatX = (v: number) => String(Math.round(v)),
}: {
  xValues: number[];
  series: Series[];
  height?: number;
  yMin?: number;
  yMax?: number;
  formatX?: (v: number) => string;
}) {
  const W = 360;
  const H = height;
  const padL = 34;
  const padR = 6;
  const padT = 8;
  const padB = 16;

  if (xValues.length < 2 || series.length === 0) {
    return <div className="faint">collecting data…</div>;
  }

  let lo = yMin ?? Infinity;
  let hi = yMax ?? -Infinity;
  if (yMin === undefined || yMax === undefined) {
    for (const s of series) {
      for (const v of s.values) {
        if (v < lo) lo = v;
        if (v > hi) hi = v;
      }
    }
  }
  if (!isFinite(lo) || !isFinite(hi)) {
    lo = 0;
    hi = 1;
  }
  if (hi - lo < 1e-9) {
    hi = lo + 1;
  }
  const x0 = xValues[0];
  const x1 = xValues[xValues.length - 1];

  const px = (x: number) => padL + ((x - x0) / (x1 - x0 || 1)) * (W - padL - padR);
  const py = (y: number) => padT + (1 - (y - lo) / (hi - lo)) * (H - padT - padB);

  const ticksY = [lo, (lo + hi) / 2, hi];

  return (
    <svg className="chart" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" style={{ height }}>
      {/* gridlines + y labels */}
      {ticksY.map((tv, i) => (
        <g key={i}>
          <line
            x1={padL}
            x2={W - padR}
            y1={py(tv)}
            y2={py(tv)}
            stroke="rgba(90,110,150,0.18)"
            strokeDasharray="3 4"
          />
          <text x={padL - 4} y={py(tv) + 3} fontSize="8" fill="#5b6a82" textAnchor="end">
            {Math.abs(tv) >= 100 ? tv.toFixed(0) : tv.toFixed(2)}
          </text>
        </g>
      ))}
      {/* x labels */}
      <text x={padL} y={H - 4} fontSize="8" fill="#5b6a82">
        {formatX(x0)}
      </text>
      <text x={W - padR} y={H - 4} fontSize="8" fill="#5b6a82" textAnchor="end">
        {formatX(x1)}
      </text>
      {/* series */}
      {series.map((s) => {
        const pts = s.values
          .map((v, i) => `${px(xValues[i]).toFixed(1)},${py(v).toFixed(1)}`)
          .join(" ");
        return (
          <polyline
            key={s.label}
            points={pts}
            fill="none"
            stroke={s.color}
            strokeWidth="1.6"
            vectorEffect="non-scaling-stroke"
          />
        );
      })}
    </svg>
  );
}

export function Legend({ series }: { series: { label: string; color: string }[] }) {
  return (
    <div className="legend">
      {series.map((s) => (
        <span key={s.label}>
          <i style={{ background: s.color }} />
          {s.label}
        </span>
      ))}
    </div>
  );
}

export function BarChart({
  labels,
  values,
  colors,
  height = 110,
}: {
  labels: string[];
  values: number[];
  colors?: string[];
  height?: number;
}) {
  const W = 360;
  const H = height;
  const n = values.length;
  if (n === 0) return <div className="faint">no data</div>;
  const max = Math.max(1, ...values);
  const gap = 4;
  const bw = (W - gap * (n + 1)) / n;
  const baseH = H - 18;

  return (
    <svg className="chart" viewBox={`0 0 ${W} ${H}`} style={{ height }}>
      {values.map((v, i) => {
        const h = (v / max) * baseH;
        const x = gap + i * (bw + gap);
        const color = colors?.[i] ?? "#4fd1c5";
        return (
          <g key={i}>
            <rect x={x} y={baseH - h} width={bw} height={h} rx="2" fill={color} opacity={0.85} />
            <text
              x={x + bw / 2}
              y={H - 6}
              fontSize="7.5"
              fill="#8494ad"
              textAnchor="middle"
            >
              {labels[i]}
            </text>
            {v > 0 && (
              <text
                x={x + bw / 2}
                y={baseH - h - 3}
                fontSize="7.5"
                fill="#d7e1f0"
                textAnchor="middle"
              >
                {v >= 1000 ? `${(v / 1000).toFixed(1)}k` : v}
              </text>
            )}
          </g>
        );
      })}
    </svg>
  );
}
