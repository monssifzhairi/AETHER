"use client";

interface Props {
  running: boolean;
  speed: number;
  tick: number;
  cmd: (o: Record<string, unknown>) => void;
  connected: boolean;
}

export default function Controls({ running, speed, tick, cmd, connected }: Props) {
  const setSpeed = (s: number) => cmd({ t: "speed", speed: s });

  return (
    <div className="section">
      <h3>Simulation</h3>
      <div className="btn-row" style={{ marginBottom: 10 }}>
        <button
          className="btn primary"
          disabled={!connected}
          onClick={() => cmd({ t: running ? "pause" : "resume" })}
        >
          {running ? "⏸ Pause" : "▶ Resume"}
        </button>
        <button
          className="btn"
          disabled={!connected}
          onClick={() => cmd({ t: "step", n: 1 })}
          title="Advance one tick"
        >
          ⏭ Step
        </button>
        <button
          className="btn"
          disabled={!connected}
          onClick={() => cmd({ t: "step", n: 100 })}
          title="Advance 100 ticks"
        >
          ⏭×100
        </button>
      </div>

      <div className="row">
        <span className="label">Speed</span>
        <span className="value">{speed.toFixed(2)}×</span>
      </div>
      <input
        type="range"
        min={0.25}
        max={16}
        step={0.25}
        value={Math.min(16, speed)}
        onChange={(e) => setSpeed(Number(e.target.value))}
        disabled={!connected}
      />
      <div className="btn-row" style={{ marginTop: 6 }}>
        {[1, 2, 4, 8, 16].map((s) => (
          <button
            key={s}
            className="btn"
            style={{ padding: "3px 8px", fontSize: 11 }}
            onClick={() => setSpeed(s)}
          >
            {s}×
          </button>
        ))}
      </div>

      <div className="row" style={{ marginTop: 8 }}>
        <span className="label">Tick</span>
        <span className="value">{tick.toLocaleString()}</span>
      </div>
    </div>
  );
}
