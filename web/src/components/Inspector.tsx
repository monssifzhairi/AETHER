"use client";

import type { InspectMsg } from "@/lib/protocol";

function Bar({ label, value, cls }: { label: string; value: number; cls: string }) {
  return (
    <div style={{ marginBottom: 7 }}>
      <div className="row" style={{ padding: 0 }}>
        <span className="label">{label}</span>
        <span className="value">{value.toFixed(1)}</span>
      </div>
      <div className={`bar ${cls}`}>
        <i style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
      </div>
    </div>
  );
}

const GENE_LABELS: Record<string, string> = {
  metabolism: "Metabolism",
  starvation_tolerance: "Starvation tol.",
  vision_range: "Vision range",
  vision_angle: "Vision angle",
  memory_capacity: "Memory cap.",
  base_speed: "Speed",
  body_size: "Body size",
  hunger_rate: "Hunger rate",
  thirst_rate: "Thirst rate",
  fatigue_rate: "Fatigue rate",
  limb_proportion: "Limbs",
  pigmentation: "Pigmentation",
  build: "Build",
  curiosity: "Curiosity",
  aggression: "Aggression",
  sociability: "Sociability",
  caution: "Caution",
  persistence: "Persistence",
  offspring_investment: "Offspring inv.",
  maturity_age: "Maturity",
  plasticity: "Plasticity",
  exploration: "Exploration",
  mutation_rate: "Mutation rate",
  signal_strength: "Signal strength",
};

function GeneBar({ name, value }: { name: string; value: number }) {
  return (
    <div style={{ marginBottom: 5 }}>
      <div className="row" style={{ padding: 0 }}>
        <span className="label" style={{ fontSize: 11 }}>
          {GENE_LABELS[name] ?? name}
        </span>
        <span className="value" style={{ fontSize: 11 }}>
          {value.toFixed(2)}
        </span>
      </div>
      <div className="bar" style={{ height: 5 }}>
        <i style={{ width: `${value * 100}%`, background: "#7c8cf8" }} />
      </div>
    </div>
  );
}

export default function Inspector({
  inspect,
  selectedId,
  onClear,
}: {
  inspect: InspectMsg | null;
  selectedId: number | null;
  onClear: () => void;
}) {
  if (selectedId == null) {
    return (
      <div className="empty">
        Click an organism in the world to inspect it.
        <br />
        Drag to pan · scroll to zoom.
      </div>
    );
  }
  if (!inspect || inspect.basic.id !== selectedId) {
    return <div className="empty">Loading organism #{selectedId}…</div>;
  }

  const b = inspect.basic;
  const v = inspect.vitals;
  const mem = inspect.memory;
  const lr = inspect.learning;

  return (
    <div>
      <div className="section">
        <div className="row">
          <h3 style={{ margin: 0 }}>Organism</h3>
          <button className="btn" style={{ padding: "2px 8px" }} onClick={onClear}>
            ✕
          </button>
        </div>
        <div style={{ fontSize: 17, fontWeight: 700, margin: "6px 0 2px" }}>
          {b.name} <span className="faint mono">#{b.id}</span>
        </div>
        <div className="grid2" style={{ marginTop: 6 }}>
          <div className="row">
            <span className="label">Generation</span>
            <span className="value">{b.generation}</span>
          </div>
          <div className="row">
            <span className="label">Age</span>
            <span className="value">{b.age} t</span>
          </div>
          <div className="row">
            <span className="label">Position</span>
            <span className="value">
              {b.x.toFixed(0)}, {b.y.toFixed(0)}
            </span>
          </div>
          <div className="row">
            <span className="label">Parents</span>
            <span className="value">
              {b.parents[0] ? `#${b.parents[0]}` : "—"} {b.parents[1] ? `#${b.parents[1]}` : ""}
            </span>
          </div>
        </div>
        <div className="row" style={{ marginTop: 4 }}>
          <span className="label">Goal</span>
          <span className={`pill ${b.goal}`}>{b.goal}</span>
        </div>
        <div className="row">
          <span className="label">Last action</span>
          <span className="value">{b.last_action}</span>
        </div>
      </div>

      <div className="section">
        <h3>Vitals</h3>
        <Bar label="Energy" value={v.energy} cls="energy" />
        <Bar label="Hunger (bad ↑)" value={v.hunger} cls="hunger" />
        <Bar label="Thirst (bad ↑)" value={v.thirst} cls="thirst" />
        <Bar label="Fatigue (bad ↑)" value={v.fatigue} cls="fatigue" />
        <Bar label="Health" value={v.health} cls="health" />
      </div>

      <div className="section">
        <h3>Learning (REINFORCE)</h3>
        <div className="row">
          <span className="label">Cumulative reward</span>
          <span className="value" style={{ color: lr.cum_reward >= 0 ? "#4ade80" : "#f87171" }}>
            {lr.cum_reward.toFixed(2)}
          </span>
        </div>
        <div className="row">
          <span className="label">Baseline</span>
          <span className="value">{lr.baseline.toFixed(3)}</span>
        </div>
        <div className="row">
          <span className="label">Policy updates</span>
          <span className="value">{lr.updates}</span>
        </div>
        <div className="row">
          <span className="label">Decisions</span>
          <span className="value">{lr.steps}</span>
        </div>
        <div className="row">
          <span className="label">Last mean return</span>
          <span className="value">{lr.last_mean_return.toFixed(3)}</span>
        </div>
        <div className="row">
          <span className="label">Brain params</span>
          <span className="value">
            {inspect.brain.params} (‖w‖={inspect.brain.norm.toFixed(2)})
          </span>
        </div>
      </div>

      <div className="section">
        <h3>Memory</h3>
        <div className="grid2">
          <div className="row">
            <span className="label">Episodes</span>
            <span className="value">{mem.episodes}</span>
          </div>
          <div className="row">
            <span className="label">Salience</span>
            <span className="value">{(mem.episodes > 0 ? mem.episodes / 48 : 0).toFixed(2)}</span>
          </div>
          <div className="row">
            <span className="label">Food memory</span>
            <span className="value">{(mem.food_fresh * 100).toFixed(0)}%</span>
          </div>
          <div className="row">
            <span className="label">Water memory</span>
            <span className="value">{(mem.water_fresh * 100).toFixed(0)}%</span>
          </div>
          <div className="row">
            <span className="label">Hostility</span>
            <span className="value">{mem.hostility.toFixed(2)}</span>
          </div>
          <div className="row">
            <span className="label">Friends</span>
            <span className="value">{mem.friendly}</span>
          </div>
          <div className="row">
            <span className="label">Foods found</span>
            <span className="value">{mem.food_found}</span>
          </div>
          <div className="row">
            <span className="label">Signals recv.</span>
            <span className="value">{mem.signals}</span>
          </div>
        </div>
        {mem.recent.length > 0 && (
          <>
            <h3 style={{ marginTop: 10 }}>Recent episodes</h3>
            <div className="event-list">
              {mem.recent.slice(0, 6).map((m, i) => (
                <div key={i} className="event" style={{ gridTemplateColumns: "60px 1fr 46px" }}>
                  <span className="tick">t{m.tick}</span>
                  <span className="text">{m.kind.replace(/_/g, " ")}</span>
                  <span className="value" style={{ fontSize: 10 }}>
                    {m.salience.toFixed(2)}
                  </span>
                </div>
              ))}
            </div>
          </>
        )}
      </div>

      <div className="section">
        <h3>Genome</h3>
        {Object.entries(inspect.genome.genes).map(([name, value]) => (
          <GeneBar key={name} name={name} value={value} />
        ))}
      </div>
    </div>
  );
}
