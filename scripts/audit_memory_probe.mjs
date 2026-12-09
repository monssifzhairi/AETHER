#!/usr/bin/env node
// AETHER audit: spatial-memory usage probe over WebSocket (existing
// inspect/events/state commands only — no code changes).
//   node scripts/audit_memory_probe.mjs [--port 9103]
// Records, for every food/water discovery event: the discoverer's position,
// goal, last action and spatial-memory freshness on subsequent ticks, plus a
// population sample of goal+memory state. Raw samples → data/audit/memory_probe.json
import { writeFileSync } from "node:fs";

const args = process.argv.slice(2);
let port = 9103;
let outPath = "data/audit/memory_probe.json";
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--port") port = Number(args[++i]);
  if (args[i] === "--out") outPath = args[++i];
}
const url = `ws://127.0.0.1:${port}/ws`;
const TARGET_TICK = 20000;

const ws = await new Promise((res, rej) => {
  const s = new WebSocket(url);
  s.addEventListener("open", () => res(s));
  s.addEventListener("error", () => rej(new Error("connect failed")));
});

let tick = 0;
let lastSeq = 0;
const discoveries = [];      // {tick, subject, x, y, kind}
const subjectSamples = [];   // {tick, id, x, y, goal, last_action, food_fresh, water_fresh, episodes}
const popSamples = [];       // {tick, id, goal, last_action, food_fresh, water_fresh}
const tracked = new Set();
let helloDone = false;

ws.addEventListener("message", (ev) => {
  const m = JSON.parse(ev.data);
  if (m.t === "hello") {
    helloDone = true;
    ws.send(JSON.stringify({ t: "speed", speed: 8 }));
    ws.send(JSON.stringify({ t: "resume" }));
    ws.send(JSON.stringify({ t: "events", since: 0 }));
  } else if (m.t === "state") {
    tick = m.tick;
    ws.send(JSON.stringify({ t: "events", since: lastSeq }));
  } else if (m.t === "events") {
    lastSeq = Math.max(lastSeq, m.latest || 0);
    for (const e of m.events || []) {
      if (e.kind !== "discovery") continue;
      if (String(e.text).includes("discovers a food source")) {
        discoveries.push({ tick: e.tick, subject: e.subject, x: e.x, y: e.y, kind: "food" });
        tracked.add(e.subject);
      } else if (String(e.text).includes("discovers a water source")) {
        discoveries.push({ tick: e.tick, subject: e.subject, x: e.x, y: e.y, kind: "water" });
        tracked.add(e.subject);
      }
    }
  } else if (m.t === "inspect") {
    const b = m.basic, v = m.vitals;
    const rec = {
      tick: m.tick, id: b.id, x: b.x, y: b.y, goal: b.goal, last_action: b.last_action,
      food_fresh: m.memory.food_fresh, water_fresh: m.memory.water_fresh,
      episodes: m.memory.episodes,
    };
    subjectSamples.push(rec);
    if (rec.goal === "approach") popSamples.push(rec); // cheap: keep approach samples for base rate
  }
});

function sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }

// poll loop: every 500 ms inspect all tracked discoverers (≤3000 ticks after
// their discovery) and a rotating population sample for base rates.
while (!helloDone) await sleep(50);
console.log(`memory probe → ${url}`);
let popRotate = 1;
while (tick < TARGET_TICK) {
  await sleep(500);
  // discoverers
  for (const d of discoveries) {
    if (tick - d.tick <= 3000) {
      ws.send(JSON.stringify({ t: "inspect", id: d.subject }));
    }
  }
  // population base-rate sample: rotate through ids 1..12
  for (let i = 0; i < 12; i++) {
    ws.send(JSON.stringify({ t: "inspect", id: ((popRotate + i) % 12) + 1 }));
  }
  popRotate = (popRotate + 4) % 12;
  if (tick % 1000 < 60) console.log(`  t=${tick} discoveries=${discoveries.length} samples=${subjectSamples.length}`);
}
ws.send(JSON.stringify({ t: "quit" }));
await sleep(600);
ws.close();
writeFileSync(
  outPath,
  JSON.stringify({ discoveries, subjectSamples, popSamples }, null, 1)
);
console.log(
  `wrote ${outPath} (${discoveries.length} discoveries, ${subjectSamples.length} subject samples, ${popSamples.length} approach samples)`
);
process.exit(0);
