"use client";

import { useState } from "react";
import WorldCanvas from "@/components/WorldCanvas";
import Controls from "@/components/Controls";
import Inspector from "@/components/Inspector";
import Analytics from "@/components/Analytics";
import EventLog from "@/components/EventLog";
import ConfigPanel from "@/components/ConfigPanel";
import { useSim } from "@/lib/useSim";

type Tab = "inspect" | "analytics" | "events" | "config";

export default function Page() {
  const sim = useSim();
  const [tab, setTab] = useState<Tab>("inspect");
  const { ui, hello, conn } = sim;
  const stats = ui.stats;

  return (
    <div className="shell">
      <header className="topbar">
        <div className="brand">
          <h1>AETHER</h1>
          <span>humanoid artificial life</span>
        </div>

        <span className={`conn-pill ${conn}`}>
          <span className="dot" />
          {conn === "open" ? "core connected" : conn === "connecting" ? "connecting…" : "core offline"}
        </span>

        <div className="top-stat">
          <span className="k">tick</span>
          <span className="v">{ui.tick.toLocaleString()}</span>
        </div>
        <div className="top-stat">
          <span className="k">population</span>
          <span className="v">{stats?.population ?? "—"}</span>
        </div>
        <div className="top-stat">
          <span className="k">births / deaths</span>
          <span className="v">
            <span style={{ color: "#4ade80" }}>{sim.ui.totalBirths}</span>
            {" / "}
            <span style={{ color: "#f87171" }}>{sim.ui.totalDeaths}</span>
          </span>
        </div>
        <div className="top-stat">
          <span className="k">diversity</span>
          <span className="v">{stats ? stats.diversity.toFixed(3) : "—"}</span>
        </div>
        <div className="top-stat">
          <span className="k">generation</span>
          <span className="v">
            μ{stats ? stats.mean_generation.toFixed(1) : "—"} · max {stats?.max_generation ?? "—"}
          </span>
        </div>
        <div style={{ flex: 1 }} />
        <span className={`pill ${ui.running ? "explore" : "flee"}`}>
          {ui.running ? `running ${ui.speed.toFixed(2)}×` : "paused"}
        </span>
      </header>

      <div className="main">
        <div className="canvas-wrap">
          <WorldCanvas
            worldRef={sim.worldRef}
            hello={hello}
            selectedId={sim.selectedId}
            onSelect={sim.select}
          />
          <div className="canvas-overlay">
            <div>
              light {(ui.light * 100).toFixed(0)}% · {sim.worldRef.current.orgs.length} organisms ·{" "}
              {sim.worldRef.current.res.length} resources
            </div>
            <div>
              hunger μ {stats ? stats.mean_hunger.toFixed(1) : "—"} · thirst μ{" "}
              {stats ? stats.mean_thirst.toFixed(1) : "—"} · reward μ{" "}
              {stats ? stats.mean_reward.toFixed(2) : "—"}
            </div>
          </div>
        </div>

        <aside className="sidebar">
          <div className="tabs">
            {(["inspect", "analytics", "events", "config"] as Tab[]).map((t) => (
              <button
                key={t}
                className={tab === t ? "active" : ""}
                onClick={() => setTab(t)}
              >
                {t}
              </button>
            ))}
          </div>
          <div className="tab-body">
            {tab === "inspect" && (
              <>
                <Controls
                  running={ui.running}
                  speed={ui.speed}
                  tick={ui.tick}
                  cmd={sim.cmd}
                  connected={conn === "open"}
                />
                <Inspector
                  inspect={sim.inspect}
                  selectedId={sim.selectedId}
                  onClear={() => sim.select(null)}
                />
              </>
            )}
            {tab === "analytics" && (
              <Analytics
                ui={ui}
                timeline={sim.timeline}
                actionCounts={sim.actionCounts}
                goalCounts={sim.goalCounts}
                totalBirths={sim.ui.totalBirths}
                totalDeaths={sim.ui.totalDeaths}
              />
            )}
            {tab === "events" && <EventLog events={sim.events} />}
            {tab === "config" && (
              <ConfigPanel config={sim.config} cmd={sim.cmd} connected={conn === "open"} />
            )}
          </div>
        </aside>
      </div>

      <footer className="statusbar">
        <span>
          {hello ? `aether-core v${hello.version} · world ${hello.width}×${hello.height}` : "waiting for core…"}
        </span>
        <span>seed {hello ? String(hello.config.seed ?? "—") : "—"}</span>
        <span>
          speed {ui.speed.toFixed(2)}× · {sim.conn === "open" ? "ws ok" : "ws down"}
        </span>
        <span>click organism to inspect · drag pan · wheel zoom</span>
        <span style={{ marginLeft: "auto" }}>
          {sim.lastError ? `core error: ${sim.lastError}` : ""}
        </span>
      </footer>

      {sim.lastError && <div className="error-toast">{sim.lastError}</div>}
    </div>
  );
}
