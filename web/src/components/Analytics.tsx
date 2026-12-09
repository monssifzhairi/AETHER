"use client";

import { GOAL_LABELS, ACTION_LABELS, type TimelinePoint } from "@/lib/protocol";
import type { UiState } from "@/lib/useSim";
import { BarChart, Legend, LineChart, type Series } from "./Charts";

interface Props {
  ui: UiState;
  timeline: TimelinePoint[];
  actionCounts: number[];
  goalCounts: number[];
  totalBirths: number;
  totalDeaths: number;
}

const GEN_COLORS = ["#4fd1c5", "#7c8cf8"];

export default function Analytics({
  ui,
  timeline,
  actionCounts,
  goalCounts,
  totalBirths,
  totalDeaths,
}: Props) {
  const stats = ui.stats;
  const xPop = timeline.map((p) => p.tick);

  const popSeries: Series[] = [
    { label: "population", color: "#4fd1c5", values: timeline.map((p) => p.population) },
    { label: "births (cum)", color: "#4ade80", values: timeline.map((p) => p.births) },
    { label: "deaths (cum)", color: "#f87171", values: timeline.map((p) => p.deaths) },
  ];

  const divSeries: Series[] = [
    { label: "genetic diversity", color: "#7c8cf8", values: timeline.map((p) => p.diversity) },
  ];

  const needSeries: Series[] = [
    { label: "mean energy", color: "#4ade80", values: timeline.map((p) => p.mean_energy) },
    { label: "mean reward", color: "#fbbf24", values: timeline.map((p) => p.mean_reward) },
  ];

  const genSeries: Series[] = [
    { label: "mean generation", color: "#4fd1c5", values: timeline.map((p) => p.mean_generation) },
    { label: "max generation", color: "#f472b6", values: timeline.map((p) => p.max_generation) },
  ];

  const goalColors = [
    "#62c554",
    "#4aa8ff",
    "#a78bfa",
    "#fbbf24",
    "#7c8cf8",
    "#f87171",
    "#f472b6",
    "#8494ad",
  ];
  const actionColors = [
    "#4fd1c5",
    "#5eead4",
    "#99f6e4",
    "#62c554",
    "#4aa8ff",
    "#a78bfa",
    "#7c8cf8",
    "#f87171",
    "#f472b6",
    "#8494ad",
  ];

  return (
    <div>
      <div className="section">
        <h3>Population</h3>
        <div className="grid2">
          <div className="row">
            <span className="label">Alive</span>
            <span className="value">{stats?.population ?? "—"}</span>
          </div>
          <div className="row">
            <span className="label">Tick</span>
            <span className="value">{ui.tick.toLocaleString()}</span>
          </div>
          <div className="row">
            <span className="label">Births</span>
            <span className="value" style={{ color: "#4ade80" }}>
              {totalBirths}
            </span>
          </div>
          <div className="row">
            <span className="label">Deaths</span>
            <span className="value" style={{ color: "#f87171" }}>
              {totalDeaths}
            </span>
          </div>
          <div className="row">
            <span className="label">Mean age</span>
            <span className="value">{stats?.mean_age.toFixed(0) ?? "—"}</span>
          </div>
          <div className="row">
            <span className="label">Mean gen</span>
            <span className="value">{stats?.mean_generation.toFixed(1) ?? "—"}</span>
          </div>
          <div className="row">
            <span className="label">Max gen</span>
            <span className="value">{stats?.max_generation ?? "—"}</span>
          </div>
          <div className="row">
            <span className="label">Diversity</span>
            <span className="value">{stats?.diversity.toFixed(3) ?? "—"}</span>
          </div>
        </div>
      </div>

      <div className="section">
        <h3>Population timeline</h3>
        <LineChart xValues={xPop} series={popSeries} height={120} yMin={0} />
        <Legend series={popSeries} />
      </div>

      <div className="section">
        <h3>Genetic diversity (mean pairwise distance)</h3>
        <LineChart xValues={xPop} series={divSeries} height={90} yMin={0} yMax={1} />
      </div>

      <div className="section">
        <h3>Mean energy &amp; per-capita reward</h3>
        <LineChart xValues={xPop} series={needSeries} height={100} />
        <Legend series={needSeries} />
      </div>

      <div className="section">
        <h3>Generations</h3>
        <LineChart xValues={xPop} series={genSeries} height={90} yMin={0} />
        <Legend series={genSeries} />
      </div>

      <div className="section">
        <h3>Goal occupancy (all time)</h3>
        <BarChart labels={GOAL_LABELS} values={goalCounts} colors={goalColors} />
      </div>

      <div className="section">
        <h3>Action distribution (all time)</h3>
        <BarChart labels={ACTION_LABELS} values={actionCounts} colors={actionColors} />
      </div>

      <div className="section">
        <h3>Gene variance (selection / drift signal)</h3>
        {ui.geneVariance.length > 0 ? (
          <BarChart
            labels={Object.keys(GOAL_LABELS).length ? shortGeneLabels() : []}
            values={ui.geneVariance}
            colors={ui.geneVariance.map((_, i) =>
              i % 2 === 0 ? "#7c8cf8" : "#4fd1c5"
            )}
            height={90}
          />
        ) : (
          <div className="faint">waiting for state…</div>
        )}
        <div className="faint" style={{ marginTop: 4 }}>
          Per-gene population variance ∈ [0, 0.25]; high = diverse, near 0 = fixed allele.
        </div>
      </div>
    </div>
  );
}

const GENE_SHORT = [
  "met",
  "starv",
  "visR",
  "visA",
  "mem",
  "spd",
  "size",
  "hun",
  "thi",
  "fat",
  "limb",
  "pig",
  "build",
  "cur",
  "agg",
  "soc",
  "caut",
  "pers",
  "inv",
  "mat",
  "pla",
  "exp",
  "mut",
  "sig",
];

function shortGeneLabels(): string[] {
  return GENE_SHORT;
}
