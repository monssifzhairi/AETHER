"use client";

import { useEffect, useRef } from "react";
import type { HelloMsg, OrgRender, ResRender } from "@/lib/protocol";

interface Props {
  worldRef: React.RefObject<{
    orgs: OrgRender[];
    res: ResRender[];
    tick: number;
    light: number;
  }>;
  hello: HelloMsg | null;
  selectedId: number | null;
  onSelect: (id: number | null) => void;
}

interface RenderState {
  x: number;
  y: number;
  h: number;
  g: number;
}

function angleLerp(a: number, b: number, t: number): number {
  let d = b - a;
  while (d > Math.PI) d -= Math.PI * 2;
  while (d < -Math.PI) d += Math.PI * 2;
  return a + d * t;
}

function pigColor(pg: number): { main: string; dark: string; skin: string } {
  // pigmentation gene → hue for the "outfit"; skin tones stay warm.
  const hue = Math.round(pg * 330 + 10) % 360;
  const skinHue = 18 + pg * 22;
  return {
    main: `hsl(${hue} 55% 52%)`,
    dark: `hsl(${hue} 55% 36%)`,
    skin: `hsl(${skinHue} 48% ${58 + pg * 14}%)`,
  };
}

export default function WorldCanvas({ worldRef, hello, selectedId, onSelect }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const selectedRef = useRef<number | null>(selectedId);
  const hoverRef = useRef<number | null>(null);
  const panRef = useRef({ x: 0, y: 0, scale: 1, init: false, drag: false, lx: 0, ly: 0, moved: 0 });
  const renderMapRef = useRef<Map<number, RenderState>>(new Map());

  selectedRef.current = selectedId;

  // world size from hello (defaults until first hello arrives)
  const worldW = hello?.width ?? 1000;
  const worldH = hello?.height ?? 650;

  // fit view when hello first arrives
  useEffect(() => {
    if (!hello) return;
    const pan = panRef.current;
    if (!pan.init) {
      pan.init = true;
      // fitted by draw loop using canvas size; store flag only
    }
  }, [hello]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let raf = 0;
    const dpr = window.devicePixelRatio || 1;

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      canvas.width = Math.max(1, Math.floor(rect.width * dpr));
      canvas.height = Math.max(1, Math.floor(rect.height * dpr));
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);

    // ---- initial fit ----
    let fitted = false;

    const fitView = () => {
      const rect = canvas.getBoundingClientRect();
      const s = Math.min(rect.width / worldW, rect.height / worldH) * 0.96;
      panRef.current.scale = s;
      panRef.current.x = (rect.width - worldW * s) / 2;
      panRef.current.y = (rect.height - worldH * s) / 2;
    };

    const toWorld = (sx: number, sy: number): [number, number] => {
      const pan = panRef.current;
      return [(sx - pan.x) / pan.scale, (sy - pan.y) / pan.scale];
    };

    const findOrgAt = (wx: number, wy: number): number | null => {
      const orgs = worldRef.current.orgs;
      let best: number | null = null;
      let bestD = 16 / panRef.current.scale + 8;
      for (const o of orgs) {
        const d = Math.hypot(o.x - wx, o.y - wy);
        if (d < bestD) {
          bestD = d;
          best = o.i;
        }
      }
      return best;
    };

    const onWheel = (ev: WheelEvent) => {
      ev.preventDefault();
      const rect = canvas.getBoundingClientRect();
      const sx = ev.clientX - rect.left;
      const sy = ev.clientY - rect.top;
      const pan = panRef.current;
      const [wx, wy] = toWorld(sx, sy);
      const factor = ev.deltaY < 0 ? 1.12 : 1 / 1.12;
      pan.scale = Math.min(6, Math.max(0.2, pan.scale * factor));
      pan.x = sx - wx * pan.scale;
      pan.y = sy - wy * pan.scale;
    };

    const onDown = (ev: MouseEvent) => {
      const rect = canvas.getBoundingClientRect();
      panRef.current.drag = true;
      panRef.current.lx = ev.clientX - rect.left;
      panRef.current.ly = ev.clientY - rect.top;
      panRef.current.moved = 0;
    };

    const onMove = (ev: MouseEvent) => {
      const rect = canvas.getBoundingClientRect();
      const sx = ev.clientX - rect.left;
      const sy = ev.clientY - rect.top;
      const pan = panRef.current;
      if (pan.drag) {
        const dx = sx - pan.lx;
        const dy = sy - pan.ly;
        pan.moved += Math.abs(dx) + Math.abs(dy);
        pan.x += dx;
        pan.y += dy;
        pan.lx = sx;
        pan.ly = sy;
      } else {
        const [wx, wy] = toWorld(sx, sy);
        hoverRef.current = findOrgAt(wx, wy);
        canvas.style.cursor = hoverRef.current != null ? "pointer" : "grab";
      }
    };

    const onUp = (ev: MouseEvent) => {
      const pan = panRef.current;
      const wasDrag = pan.moved > 5;
      pan.drag = false;
      if (!wasDrag) {
        const rect = canvas.getBoundingClientRect();
        const [wx, wy] = toWorld(ev.clientX - rect.left, ev.clientY - rect.top);
        const id = findOrgAt(wx, wy);
        onSelect(id);
      }
    };

    const onLeave = () => {
      hoverRef.current = null;
      panRef.current.drag = false;
    };

    canvas.addEventListener("wheel", onWheel, { passive: false });
    canvas.addEventListener("mousedown", onDown);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    canvas.addEventListener("mouseleave", onLeave);

    const draw = (now: number) => {
      raf = requestAnimationFrame(draw);
      const rect = canvas.getBoundingClientRect();
      const W = rect.width;
      const H = rect.height;
      const pan = panRef.current;
      if (!fitted && pan.init === false && W > 10) {
        fitView();
        fitted = true;
      }
      if (!fitted && W > 10 && !pan.init) {
        fitView();
        fitted = true;
      }

      const world = worldRef.current;
      const light = world.light;

      // background
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.fillStyle = "#070a10";
      ctx.fillRect(0, 0, W, H);

      ctx.save();
      ctx.translate(pan.x, pan.y);
      ctx.scale(pan.scale, pan.scale);

      // world ground
      ctx.fillStyle = "#0d1420";
      ctx.fillRect(0, 0, worldW, worldH);
      ctx.strokeStyle = "#1c2942";
      ctx.lineWidth = 2 / pan.scale;
      ctx.strokeRect(0, 0, worldW, worldH);

      // grid
      ctx.strokeStyle = "rgba(40, 58, 90, 0.35)";
      ctx.lineWidth = 1 / pan.scale;
      ctx.beginPath();
      for (let gx = 0; gx <= worldW; gx += 100) {
        ctx.moveTo(gx, 0);
        ctx.lineTo(gx, worldH);
      }
      for (let gy = 0; gy <= worldH; gy += 100) {
        ctx.moveTo(0, gy);
        ctx.lineTo(worldW, gy);
      }
      ctx.stroke();

      // resources
      for (const r of world.res) {
        if (r.k === "food") {
          const a = 0.35 + r.a * 0.65;
          const rad = 9 + r.a * 7;
          ctx.fillStyle = `rgba(58, 120, 46, ${a * 0.55})`;
          ctx.beginPath();
          ctx.arc(r.x, r.y, rad + 4, 0, Math.PI * 2);
          ctx.fill();
          ctx.fillStyle = `rgba(98, 197, 84, ${a})`;
          ctx.beginPath();
          ctx.arc(r.x - 4, r.y + 2, rad * 0.6, 0, Math.PI * 2);
          ctx.arc(r.x + 4, r.y + 1, rad * 0.55, 0, Math.PI * 2);
          ctx.arc(r.x, r.y - 4, rad * 0.65, 0, Math.PI * 2);
          ctx.fill();
          ctx.fillStyle = `rgba(226, 255, 190, ${a * 0.5})`;
          ctx.beginPath();
          ctx.arc(r.x + 2, r.y - 4, 1.6, 0, Math.PI * 2);
          ctx.fill();
        } else {
          const a = 0.3 + r.a * 0.7;
          const rad = 12 + r.a * 6;
          ctx.fillStyle = `rgba(38, 96, 160, ${a * 0.7})`;
          ctx.beginPath();
          ctx.ellipse(r.x, r.y, rad, rad * 0.75, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.strokeStyle = `rgba(120, 190, 255, ${a * 0.8})`;
          ctx.lineWidth = 1.4 / pan.scale;
          ctx.beginPath();
          ctx.ellipse(r.x, r.y, rad * 0.7, rad * 0.5, 0, 0, Math.PI * 2);
          ctx.stroke();
          // shimmer
          const sh = Math.sin(now / 600 + r.i) * 0.5 + 0.5;
          ctx.fillStyle = `rgba(200, 230, 255, ${0.12 + sh * 0.2})`;
          ctx.beginPath();
          ctx.arc(r.x - rad * 0.3, r.y - rad * 0.2, 2, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      // organisms (smoothed)
      const rmap = renderMapRef.current;
      const seen = new Set<number>();
      const t = now / 1000;

      for (const o of world.orgs) {
        seen.add(o.i);
        let s = rmap.get(o.i);
        if (!s) {
          s = { x: o.x, y: o.y, h: o.h, g: o.g };
          rmap.set(o.i, s);
        }
        s.x += (o.x - s.x) * 0.3;
        s.y += (o.y - s.y) * 0.3;
        s.h = angleLerp(s.h, o.h, 0.3);
        s.g += (o.g - s.g) * 0.35;
        drawOrganism(ctx, o, s, now, t, pan.scale, o.i === selectedId, o.i === hoverRef.current);
      }
      // prune dead
      for (const id of Array.from(rmap.keys())) {
        if (!seen.has(id)) rmap.delete(id);
      }

      ctx.restore();

      // night vignette overlay (screen space)
      const night = 1 - light;
      if (night > 0.02) {
        ctx.fillStyle = `rgba(8, 12, 34, ${night * 0.55})`;
        ctx.fillRect(0, 0, W, H);
      }

      // hover tooltip
      const hoverId = hoverRef.current;
      if (hoverId != null) {
        const o = world.orgs.find((x) => x.i === hoverId);
        const s = rmap.get(hoverId);
        if (o && s) {
          const sx = s.x * pan.scale + pan.x;
          const sy = s.y * pan.scale + pan.y;
          ctx.font = "11px ui-monospace, monospace";
          const label = `${o.n} · gen ${o.ge}`;
          const tw = ctx.measureText(label).width + 10;
          ctx.fillStyle = "rgba(10, 16, 26, 0.92)";
          ctx.strokeStyle = "#33456a";
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.roundRect(sx - tw / 2, sy - 46, tw, 18, 5);
          ctx.fill();
          ctx.stroke();
          ctx.fillStyle = "#d7e1f0";
          ctx.textAlign = "center";
          ctx.fillText(label, sx, sy - 33);
          ctx.textAlign = "left";
        }
      }
    };

    raf = requestAnimationFrame(draw);

    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      canvas.removeEventListener("wheel", onWheel);
      canvas.removeEventListener("mousedown", onDown);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      canvas.removeEventListener("mouseleave", onLeave);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hello?.width, hello?.height, selectedId, onSelect]);

  return <canvas ref={canvasRef} />;
}

function drawOrganism(
  ctx: CanvasRenderingContext2D,
  o: OrgRender,
  s: RenderState,
  now: number,
  t: number,
  scale: number,
  selected: boolean,
  hovered: boolean
) {
  const { main, dark, skin } = pigColor(o.pg);
  const size = 0.85 + (o.sz - 0.9) * 0.8; // ~0.85..1.25
  const buildW = 0.85 + (o.bd - 0.8) * 0.55;
  const limb = o.lm;

  // walk cycle
  const phase = o.mv ? s.g * 2.4 : t * 0.8;
  const swing = o.mv ? Math.sin(phase) * 0.75 : 0;
  const bob = o.mv ? Math.abs(Math.cos(phase)) * 0.8 : 0;

  ctx.save();
  ctx.translate(s.x, s.y - bob);

  // shadow
  ctx.fillStyle = "rgba(0,0,0,0.35)";
  ctx.beginPath();
  ctx.ellipse(0, 10 * size, 7 * size * buildW, 2.6 * size, 0, 0, Math.PI * 2);
  ctx.fill();

  // direction indicator (heading: 0 = +x east)
  ctx.save();
  ctx.rotate(s.h);
  ctx.fillStyle = selected ? "#fff" : "rgba(215, 225, 240, 0.75)";
  ctx.beginPath();
  ctx.moveTo(11 * size, 0);
  ctx.lineTo(7.5 * size, -2.6 * size);
  ctx.lineTo(7.5 * size, 2.6 * size);
  ctx.closePath();
  ctx.fill();
  ctx.restore();

  const legLen = 7.5 * size * limb;
  const torsoH = 10 * size;
  const torsoW = 7.5 * size * buildW;
  const shoulderY = -torsoH * 0.42;
  const hipY = torsoH * 0.46;

  // legs
  ctx.strokeStyle = dark;
  ctx.lineWidth = 2.6 * size * buildW;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(-2.2 * size * buildW, hipY);
  ctx.lineTo(-2.2 * size * buildW + swing * 3.4 * size, hipY + legLen * 0.55);
  ctx.moveTo(2.2 * size * buildW, hipY);
  ctx.lineTo(2.2 * size * buildW - swing * 3.4 * size, hipY + legLen * 0.55);
  ctx.stroke();

  // feet
  ctx.fillStyle = "#1a2130";
  ctx.beginPath();
  ctx.arc(-2.2 * size * buildW + swing * 3.4 * size, hipY + legLen * 0.58, 1.7 * size, 0, Math.PI * 2);
  ctx.arc(2.2 * size * buildW - swing * 3.4 * size, hipY + legLen * 0.58, 1.7 * size, 0, Math.PI * 2);
  ctx.fill();

  // arms (swing opposite to legs)
  ctx.strokeStyle = main;
  ctx.lineWidth = 2.2 * size * buildW;
  ctx.beginPath();
  ctx.moveTo(-torsoW * 0.5, shoulderY);
  ctx.lineTo(-torsoW * 0.5 - swing * 3 * size, shoulderY + torsoH * 0.72);
  ctx.moveTo(torsoW * 0.5, shoulderY);
  ctx.lineTo(torsoW * 0.5 + swing * 3 * size, shoulderY + torsoH * 0.72);
  ctx.stroke();

  // hands
  ctx.fillStyle = skin;
  ctx.beginPath();
  ctx.arc(-torsoW * 0.5 - swing * 3 * size, shoulderY + torsoH * 0.75, 1.5 * size, 0, Math.PI * 2);
  ctx.arc(torsoW * 0.5 + swing * 3 * size, shoulderY + torsoH * 0.75, 1.5 * size, 0, Math.PI * 2);
  ctx.fill();

  // torso
  const grad = ctx.createLinearGradient(0, -torsoH * 0.5, 0, torsoH * 0.5);
  grad.addColorStop(0, main);
  grad.addColorStop(1, dark);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.roundRect(-torsoW / 2, -torsoH * 0.5, torsoW, torsoH, 3 * size);
  ctx.fill();
  if (o.rs) {
    // resting badge
    ctx.fillStyle = "rgba(255,255,255,0.85)";
    ctx.font = `${7 * size}px sans-serif`;
    ctx.textAlign = "center";
    ctx.fillText("z", torsoW * 0.75, -torsoH * 0.55);
    ctx.textAlign = "left";
  }

  // head
  const headR = 4.4 * size;
  ctx.fillStyle = skin;
  ctx.beginPath();
  ctx.arc(0, -torsoH * 0.5 - headR * 0.9, headR, 0, Math.PI * 2);
  ctx.fill();
  // hair/cap using pigmentation
  ctx.fillStyle = dark;
  ctx.beginPath();
  ctx.arc(0, -torsoH * 0.5 - headR * 1.05, headR * 0.96, Math.PI * 1.05, Math.PI * 1.95);
  ctx.fill();
  // eyes
  ctx.fillStyle = "#10151f";
  ctx.beginPath();
  ctx.arc(-headR * 0.34, -torsoH * 0.5 - headR * 0.85, 0.9 * size, 0, Math.PI * 2);
  ctx.arc(headR * 0.34, -torsoH * 0.5 - headR * 0.85, 0.9 * size, 0, Math.PI * 2);
  ctx.fill();

  // status ring under feet: energy arc
  const ringY = hipY + legLen * 0.62 + 3.4 * size;
  ctx.lineWidth = 2.2;
  ctx.strokeStyle = "rgba(10, 14, 22, 0.85)";
  ctx.beginPath();
  ctx.arc(0, ringY, 6.5 * size, 0, Math.PI * 2);
  ctx.stroke();
  const eFrac = Math.max(0, Math.min(1, o.e / 100));
  ctx.strokeStyle = eFrac > 0.5 ? "#4ade80" : eFrac > 0.25 ? "#fbbf24" : "#ef4444";
  ctx.beginPath();
  ctx.arc(0, ringY, 6.5 * size, -Math.PI / 2, -Math.PI / 2 + eFrac * Math.PI * 2);
  ctx.stroke();

  // health pip above head
  const hpY = -torsoH * 0.5 - headR * 2.1;
  const hFrac = Math.max(0, Math.min(1, o.he / 100));
  ctx.fillStyle = "rgba(10, 14, 22, 0.8)";
  ctx.fillRect(-7, hpY, 14, 2.6);
  ctx.fillStyle = hFrac > 0.5 ? "#4ade80" : hFrac > 0.25 ? "#fbbf24" : "#ef4444";
  ctx.fillRect(-7, hpY, 14 * hFrac, 2.6);

  // selection / hover outline
  if (selected || hovered) {
    ctx.strokeStyle = selected ? "#ffffff" : "rgba(79, 209, 197, 0.9)";
    ctx.lineWidth = selected ? 1.8 : 1.3;
    ctx.setLineDash(selected ? [] : [3, 3]);
    ctx.beginPath();
    ctx.ellipse(0, 2, 13 * size, 15 * size, 0, 0, Math.PI * 2);
    ctx.stroke();
    ctx.setLineDash([]);
  }

  // selected: name label
  if (selected) {
    ctx.font = "bold 10px ui-monospace, monospace";
    ctx.textAlign = "center";
    const label = o.n;
    const tw = ctx.measureText(label).width + 8;
    ctx.fillStyle = "rgba(10, 16, 26, 0.9)";
    ctx.beginPath();
    ctx.roundRect(-tw / 2, -torsoH * 0.5 - headR * 2.1 - 16, tw, 13, 4);
    ctx.fill();
    ctx.fillStyle = "#4fd1c5";
    ctx.fillText(label, 0, -torsoH * 0.5 - headR * 2.1 - 6);
    ctx.textAlign = "left";
  }

  ctx.restore();
}
