"use client";

import { useEffect, useState } from "react";

interface Props {
  config: Record<string, unknown> | null;
  cmd: (o: Record<string, unknown>) => void;
  connected: boolean;
}

const PRESETS: { name: string; desc: string; patch: Record<string, unknown> }[] = [
  {
    name: "Resource scarcity",
    desc: "Food regrowth ×0.3 — stronger selection pressure",
    patch: { food_regrowth: 0.21, water_regrowth: 0.5 },
  },
  {
    name: "High mutation",
    desc: "mutation_scale ×5 — faster diversification",
    patch: { mutation_scale: 5 },
  },
  {
    name: "Low mutation",
    desc: "mutation_scale ×0.2 — clonal interference",
    patch: { mutation_scale: 0.2 },
  },
  {
    name: "Plastic founders",
    desc: "Initial plasticity gene = 0.9 (applies on reset)",
    patch: { gene_init: [["plasticity", 0.9]] },
  },
  {
    name: "Sociable founders",
    desc: "Initial sociability gene = 0.9 (applies on reset)",
    patch: { gene_init: [["sociability", 0.9]] },
  },
  {
    name: "Fast learners",
    desc: "learning_rate ×4, interval 8",
    patch: { learning_rate: 0.016, learning_interval: 8 },
  },
];

export default function ConfigPanel({ config, cmd, connected }: Props) {
  const [text, setText] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  const [seedText, setSeedText] = useState("");

  useEffect(() => {
    if (config) setText(JSON.stringify(config, null, 2));
  }, [config]);

  const apply = () => {
    try {
      const parsed = JSON.parse(text) as Record<string, unknown>;
      cmd({ t: "set_config", config: parsed });
      setMsg("✓ config applied (live-tunable keys take effect immediately)");
    } catch (e) {
      setMsg(`✗ invalid JSON: ${(e as Error).message}`);
    }
    setTimeout(() => setMsg(null), 4000);
  };

  const applyPreset = (patch: Record<string, unknown>) => {
    cmd({ t: "set_config", config: patch });
    setMsg(`✓ preset applied — use Reset to re-seed with gene_init changes`);
    setTimeout(() => setMsg(null), 4000);
  };

  const doReset = () => {
    const seed = seedText.trim() === "" ? undefined : Number(seedText);
    cmd({ t: "reset", ...(seed !== undefined && !Number.isNaN(seed) ? { seed } : {}) });
    setMsg("✓ world reset");
    setTimeout(() => setMsg(null), 3000);
  };

  return (
    <div>
      <div className="section">
        <h3>Experiment presets</h3>
        {PRESETS.map((p) => (
          <div key={p.name} style={{ marginBottom: 8 }}>
            <div className="row" style={{ paddingBottom: 2}}>
              <span className="label" style={{ fontWeight: 600 }}>
                {p.name}
              </span>
              <button
                className="btn"
                style={{ padding: "2px 10px", fontSize: 11 }}
                disabled={!connected}
                onClick={() => applyPreset(p.patch)}
              >
                apply
              </button>
            </div>
            <div className="faint">{p.desc}</div>
          </div>
        ))}
      </div>

      <div className="section">
        <h3>Reset world</h3>
        <div className="row">
          <span className="label">Seed (blank = keep current)</span>
          <input
            type="text"
            placeholder="e.g. 42"
            value={seedText}
            onChange={(e) => setSeedText(e.target.value)}
            style={{ width: 120 }}
          />
        </div>
        <button
          className="btn danger"
          style={{ marginTop: 8, width: "100%" }}
          disabled={!connected}
          onClick={doReset}
        >
          ⟲ Reset simulation
        </button>
        <div className="faint" style={{ marginTop: 6 }}>
          Reset rebuilds the world from (seed, config) — fully deterministic.
        </div>
      </div>

      <div className="section">
        <h3>Experiment configuration (JSON)</h3>
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          spellCheck={false}
          style={{ minHeight: 260 }}
        />
        <div className="btn-row" style={{ marginTop: 8 }}>
          <button className="btn primary" disabled={!connected} onClick={apply}>
            Apply config
          </button>
          <button
            className="btn"
            onClick={() => config && setText(JSON.stringify(config, null, 2))}
          >
            Revert
          </button>
        </div>
        {msg && (
          <div className="faint" style={{ marginTop: 8, color: "#4fd1c5" }}>
            {msg}
          </div>
        )}
        <div className="faint" style={{ marginTop: 8 }}>
          Unknown keys are rejected by the core. Keys like{" "}
          <span className="mono">gene_init</span> apply on reset; rates apply live.
        </div>
      </div>
    </div>
  );
}
