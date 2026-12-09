#!/usr/bin/env node
// AETHER audit: dynamic environment perturbation over WebSocket (existing
// set_config command only — no code changes).
//   node scripts/audit_perturb.mjs [--port 9102] [--db-tag perturb_s1]
// Phases: A [0,12000) control → B [12000,18000) stress (hunger_rate
// 0.042→0.075, food_regrowth 0.7→0.35, water_regrowth 1.2→0.6) →
// C [18000,25000] recovery (values restored). Writes tick log JSON.
import { writeFileSync } from "node:fs";

const args = process.argv.slice(2);
let port = 9102;
for (let i = 0; i < args.length; i++) if (args[i] === "--port") port = Number(args[++i]);

const url = `ws://127.0.0.1:${port}/ws`;
const STRESS = { hunger_rate: 0.075, food_regrowth: 0.35, water_regrowth: 0.6 };
const RESTORE = { hunger_rate: 0.042, food_regrowth: 0.7, water_regrowth: 1.2 };
const log = { phases: [], setconfigs: [] };

const ws = await new Promise((res, rej) => {
  const s = new WebSocket(url);
  s.addEventListener("open", () => res(s));
  s.addEventListener("error", () => rej(new Error("connect failed")));
});

let tick = 0;
ws.addEventListener("message", (ev) => {
  const m = JSON.parse(ev.data);
  if (m.t === "state") tick = m.tick;
  if (m.t === "config" || m.t === "ok" || m.t === "error") {
    log.setconfigs.push({ tick, msg: m.t, err: m.message || null });
    console.log(`  [t=${tick}] config reply: ${m.t} ${m.message || ""}`);
  }
});

// simple polling wait (no re-entrant waiters — that deadlocks the handler)
function nextTickAtLeast(n) {
  return new Promise((res) => {
    const check = () => (tick >= n ? res(tick) : setTimeout(check, 100));
    check();
  });
}

console.log(`perturbation run → ${url}`);
ws.send(JSON.stringify({ t: "speed", speed: 16 }));
ws.send(JSON.stringify({ t: "resume" }));

await nextTickAtLeast(12000);
log.phases.push({ phase: "A_end", tick });
ws.send(JSON.stringify({ t: "set_config", config: STRESS }));
console.log(`  [t=${tick}] STRESS applied`);
await nextTickAtLeast(18000);
log.phases.push({ phase: "B_end", tick });
ws.send(JSON.stringify({ t: "set_config", config: RESTORE }));
console.log(`  [t=${tick}] RESTORED`);
await nextTickAtLeast(25000);
log.phases.push({ phase: "C_end", tick });
console.log(`  [t=${tick}] target reached, quitting`);
ws.send(JSON.stringify({ t: "quit" }));
await new Promise((r) => setTimeout(r, 800));
ws.close();
writeFileSync("data/audit/perturb_log.json", JSON.stringify(log, null, 2));
console.log("wrote data/audit/perturb_log.json");
process.exit(0);
