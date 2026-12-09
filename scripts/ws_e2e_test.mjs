#!/usr/bin/env node
// AETHER end-to-end WebSocket protocol test.
// Starts nothing itself: expects a core at ws://127.0.0.1:$PORT/ws
//   node scripts/ws_e2e_test.mjs [--port 9101]
// Exercises: hello → state → pause/resume/step/speed → inspect → timeline
// → events → set_config → reset → quit. Exits 0 on success.

const args = process.argv.slice(2);
let port = 9101;
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--port") port = Number(args[++i]);
}

const url = `ws://127.0.0.1:${port}/ws`;
const failures = [];
let step = 0;

function ok(name) {
  step++;
  console.log(`  ✓ ${name}`);
}
function fail(name, detail) {
  step++;
  failures.push(`${name}: ${detail}`);
  console.log(`  ✗ ${name}: ${detail}`);
}

function connect() {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    const timer = setTimeout(() => reject(new Error("connect timeout")), 8000);
    ws.addEventListener("open", () => {
      clearTimeout(timer);
      resolve(ws);
    });
    ws.addEventListener("error", (e) => {
      clearTimeout(timer);
      reject(new Error("socket error"));
    });
  });
}

function waitFor(ws, type, timeoutMs = 6000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error(`timeout waiting for '${type}'`)),
      timeoutMs
    );
    const onMsg = (ev) => {
      let msg;
      try {
        msg = JSON.parse(ev.data);
      } catch {
        return;
      }
      if (msg.t === type) {
        clearTimeout(timer);
        ws.removeEventListener("message", onMsg);
        resolve(msg);
      }
    };
    ws.addEventListener("message", onMsg);
  });
}

function send(ws, obj) {
  ws.send(JSON.stringify(obj));
}

// Collect every message until `pred` is satisfied or timeout.
function until(ws, pred, timeoutMs = 6000) {
  return new Promise((resolve, reject) => {
    const seen = [];
    const timer = setTimeout(() => {
      ws.removeEventListener("message", onMsg);
      reject(new Error(`timeout; saw: ${seen.join(",")}`));
    }, timeoutMs);
    const onMsg = (ev) => {
      let msg;
      try {
        msg = JSON.parse(ev.data);
      } catch {
        return;
      }
      seen.push(msg.t);
      if (pred(msg)) {
        clearTimeout(timer);
        ws.removeEventListener("message", onMsg);
        resolve(msg);
      }
    };
    ws.addEventListener("message", onMsg);
  });
}

async function main() {
  console.log(`AETHER WS e2e → ${url}`);

  let ws;
  try {
    ws = await connect();
  } catch (e) {
    fail("connect", e.message);
    process.exit(1);
  }

  // 1. hello
  try {
    const hello = await waitFor(ws, "hello");
    if (!hello.width || !hello.height || !hello.config) fail("hello", "missing fields");
    else ok(`hello (world ${hello.width}×${hello.height}, seed ${hello.config.seed})`);
  } catch (e) {
    fail("hello", e.message);
  }

  // 2. state stream
  try {
    const st = await waitFor(ws, "state");
    if (!Array.isArray(st.orgs) || st.orgs.length < 2) fail("state", "no organisms");
    else if (!Array.isArray(st.res) || st.res.length < 1) fail("state", "no resources");
    else ok(`state (tick ${st.tick}, ${st.orgs.length} orgs, running=${st.running})`);
  } catch (e) {
    fail("state", e.message);
  }

  // 3. pause
  try {
    send(ws, { t: "pause" });
    const st = await until(ws, (m) => m.t === "state" && m.running === false);
    ok(`pause (tick ${st.tick} frozen)`);
    const tick1 = st.tick;
    // ensure it stays frozen
    const st2 = await until(ws, (m) => m.t === "state" && m.tick === tick1);
    ok(`frozen at ${st2.tick}`);
  } catch (e) {
    fail("pause", e.message);
  }

  // 4. step
  try {
    send(ws, { t: "step", n: 5 });
    const st = await until(ws, (m) => m.t === "state");
    if (st.tick >= 1 && st.running === false) ok(`step ×5 → tick ${st.tick}`);
    else fail("step", `tick=${st.tick} running=${st.running}`);
  } catch (e) {
    fail("step", e.message);
  }

  // 5. speed + resume
  try {
    send(ws, { t: "speed", speed: 4 });
    send(ws, { t: "resume" });
    const st = await until(ws, (m) => m.t === "state" && m.running === true && m.speed === 4);
    ok(`resume @ ${st.speed}×`);
  } catch (e) {
    fail("resume", e.message);
  }

  // 6. inspect first organism
  try {
    const st = await waitFor(ws, "state");
    const id = st.orgs[0].i;
    send(ws, { t: "inspect", id });
    const insp = await waitFor(ws, "inspect");
    if (insp.basic.id !== id) fail("inspect", "wrong organism");
    else if (!insp.genome || !insp.memory || !insp.learning || !insp.brain)
      fail("inspect", "missing subsystem blocks");
    else
      ok(
        `inspect #${id} ${insp.basic.name} (genes ${Object.keys(insp.genome.genes).length}, updates ${insp.learning.updates})`
      );
  } catch (e) {
    fail("inspect", e.message);
  }

  // 7. timeline
  try {
    send(ws, { t: "timeline", points: 100 });
    const tl = await waitFor(ws, "timeline");
    if (!Array.isArray(tl.points) || tl.points.length < 1) fail("timeline", "no points");
    else ok(`timeline (${tl.points.length} points, goals ${tl.goal_counts.length})`);
  } catch (e) {
    fail("timeline", e.message);
  }

  // 8. events incremental
  try {
    send(ws, { t: "events", since: 0 });
    const ev = await waitFor(ws, "events");
    if (!Array.isArray(ev.events)) fail("events", "missing array");
    else ok(`events (${ev.events.length} since seq 0, latest ${ev.latest})`);
  } catch (e) {
    fail("events", e.message);
  }

  // 9. set_config (valid + invalid)
  try {
    send(ws, { t: "set_config", config: { food_regrowth: 0.55 } });
    const cfg = await waitFor(ws, "config");
    if (Math.abs(cfg.config.food_regrowth - 0.55) > 1e-9)
      fail("set_config", `got ${cfg.config.food_regrowth}`);
    else ok("set_config applied");
  } catch (e) {
    fail("set_config", e.message);
  }
  try {
    send(ws, { t: "set_config", config: { bogus_key: 1 } });
    const err = await waitFor(ws, "error");
    if (err.message.includes("bogus_key")) ok("set_config rejects unknown keys");
    else fail("set_config invalid", `unexpected error: ${err.message}`);
  } catch (e) {
    fail("set_config invalid", e.message);
  }

  // 10. reset
  try {
    send(ws, { t: "reset", seed: 12345 });
    const hello = await waitFor(ws, "hello");
    if (hello.config.seed === 12345) ok("reset with new seed");
    else fail("reset", `seed=${hello.config.seed}`);
  } catch (e) {
    fail("reset", e.message);
  }

  // 11. inspect missing id → error
  try {
    send(ws, { t: "inspect", id: 999999999 });
    const err = await waitFor(ws, "error");
    if (err.message.includes("not found")) ok("inspect missing → error");
    else fail("inspect missing", err.message);
  } catch (e) {
    fail("inspect missing", e.message);
  }

  ws.close();
  console.log(`\n${step} checks, ${failures.length} failures`);
  if (failures.length) {
    failures.forEach((f) => console.log(`  FAIL ${f}`));
    process.exit(1);
  }
  console.log("E2E PASS");
  process.exit(0);
}

main().catch((e) => {
  console.error("unexpected:", e);
  process.exit(1);
});
