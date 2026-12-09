"use client";

import { useMemo, useState } from "react";
import type { SimEvent } from "@/lib/protocol";

const KINDS = [
  "all",
  "birth",
  "death",
  "mate",
  "discovery",
  "attack",
  "signal",
];

export default function EventLog({ events }: { events: SimEvent[] }) {
  const [filter, setFilter] = useState<string>("all");
  const [q, setQ] = useState("");

  const filtered = useMemo(() => {
    let list = events;
    if (filter !== "all") list = list.filter((e) => e.kind === filter);
    if (q.trim()) {
      const needle = q.trim().toLowerCase();
      list = list.filter(
        (e) => e.text.toLowerCase().includes(needle) || String(e.tick).includes(needle)
      );
    }
    return list.slice().reverse();
  }, [events, filter, q]);

  return (
    <div>
      <div className="section">
        <h3>Event history</h3>
        <div className="btn-row" style={{ marginBottom: 8 }}>
          {KINDS.map((k) => (
            <button
              key={k}
              className="btn"
              style={{
                padding: "3px 8px",
                fontSize: 10.5,
                borderColor: filter === k ? "#4fd1c5" : undefined,
                color: filter === k ? "#4fd1c5" : undefined,
              }}
              onClick={() => setFilter(k)}
            >
              {k}
            </button>
          ))}
        </div>
        <input
          type="text"
          placeholder="filter text / tick…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
        />
        <div className="faint" style={{ marginTop: 6 }}>
          {filtered.length} of {events.length} buffered events (live stream, newest first)
        </div>
      </div>

      <div className="event-list">
        {filtered.length === 0 && (
          <div className="empty">No events yet — resume the simulation.</div>
        )}
        {filtered.map((e) => (
          <div key={e.seq} className={`event ${e.kind}`}>
            <span className="tick">#{e.seq}</span>
            <span className="kind">
              {e.kind}
              <span className="faint" style={{ marginLeft: 5 }}>
                {e.tick}
              </span>
            </span>
            <span className="text">{e.text}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
