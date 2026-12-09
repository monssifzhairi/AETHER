"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import type {
  EventsMsg,
  HelloMsg,
  InspectMsg,
  ServerMsg,
  SimEvent,
  StateMsg,
  TimelineMsg,
  TimelinePoint,
} from "./protocol";

export type ConnStatus = "connecting" | "open" | "offline";

export interface UiState {
  tick: number;
  running: boolean;
  speed: number;
  light: number;
  stats: StateMsg["stats"] | null;
  totalBirths: number;
  totalDeaths: number;
  geneVariance: number[];
  actions: number[];
  goals: number[];
}

const EMPTY_UI: UiState = {
  tick: 0,
  running: false,
  speed: 1,
  light: 1,
  stats: null,
  totalBirths: 0,
  totalDeaths: 0,
  geneVariance: [],
  actions: [],
  goals: [],
};

const MAX_EVENTS = 500;

export function useSim() {
  const [conn, setConn] = useState<ConnStatus>("connecting");
  const [hello, setHello] = useState<HelloMsg | null>(null);
  const [ui, setUi] = useState<UiState>(EMPTY_UI);
  const [events, setEvents] = useState<SimEvent[]>([]);
  const [timeline, setTimeline] = useState<TimelinePoint[]>([]);
  const [actionCounts, setActionCounts] = useState<number[]>([]);
  const [goalCounts, setGoalCounts] = useState<number[]>([]);
  const [inspect, setInspect] = useState<InspectMsg | null>(null);
  const [config, setConfig] = useState<Record<string, unknown> | null>(null);
  const [lastError, setLastError] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<number | null>(null);

  const wsRef = useRef<WebSocket | null>(null);
  const worldRef = useRef<{
    orgs: StateMsg["orgs"];
    res: StateMsg["res"];
    tick: number;
    light: number;
  }>({ orgs: [], res: [], tick: 0, light: 1 });
  const selectedRef = useRef<number | null>(null);
  const retryRef = useRef(0);

  const send = useCallback((obj: unknown) => {
    const ws = wsRef.current;
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify(obj));
      return true;
    }
    return false;
  }, []);

  const select = useCallback(
    (id: number | null) => {
      setSelectedId(id);
      selectedRef.current = id;
      if (id != null) {
        send({ t: "inspect", id });
      } else {
        setInspect(null);
      }
    },
    [send]
  );

  // --- connection with backoff reconnect ---
  useEffect(() => {
    let disposed = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const connect = () => {
      if (disposed) return;
      const proto = window.location.protocol === "https:" ? "wss" : "ws";
      const url = `${proto}://${window.location.host}/ws`;
      setConn((c) => (c === "open" ? c : "connecting"));
      let ws: WebSocket;
      try {
        ws = new WebSocket(url);
      } catch {
        scheduleRetry();
        return;
      }
      wsRef.current = ws;

      ws.onopen = () => {
        retryRef.current = 0;
        setConn("open");
        setLastError(null);
        // ask for a timeline snapshot right away
        ws.send(JSON.stringify({ t: "timeline", points: 240 }));
        ws.send(JSON.stringify({ t: "events", since: 0 }));
      };

      ws.onmessage = (ev) => {
        let msg: ServerMsg;
        try {
          msg = JSON.parse(ev.data as string) as ServerMsg;
        } catch {
          return;
        }
        handleMessage(msg);
      };

      ws.onclose = () => {
        if (disposed) return;
        setConn("offline");
        wsRef.current = null;
        scheduleRetry();
      };
      ws.onerror = () => {
        ws.close();
      };
    };

    const scheduleRetry = () => {
      if (disposed) return;
      const attempt = retryRef.current++;
      const delay = Math.min(500 * 2 ** Math.min(attempt, 4), 5000);
      timer = setTimeout(connect, delay);
    };

    const handleMessage = (msg: ServerMsg) => {
      switch (msg.t) {
        case "hello":
          setHello(msg);
          setConfig(msg.config);
          break;
        case "state": {
          worldRef.current = {
            orgs: msg.orgs,
            res: msg.res,
            tick: msg.tick,
            light: msg.light,
          };
          setUi({
            tick: msg.tick,
            running: msg.running,
            speed: msg.speed,
            light: msg.light,
            stats: msg.stats,
            totalBirths: msg.total_births,
            totalDeaths: msg.total_deaths,
            geneVariance: msg.gene_variance,
            actions: msg.actions,
            goals: msg.goals,
          });
          break;
        }
        case "events": {
          const incoming = msg.events;
          if (!incoming.length) break;
          setEvents((prev) => {
            const merged = prev.concat(incoming);
            return merged.length > MAX_EVENTS
              ? merged.slice(merged.length - MAX_EVENTS)
              : merged;
          });
          break;
        }
        case "timeline":
          setTimeline(msg.points);
          setActionCounts(msg.action_counts);
          setGoalCounts(msg.goal_counts);
          break;
        case "inspect":
          setInspect(msg);
          break;
        case "config":
          setConfig(msg.config);
          break;
        case "error":
          setLastError(msg.message);
          break;
        case "shutdown":
          setConn("offline");
          break;
        default:
          break;
      }
    };

    connect();
    return () => {
      disposed = true;
      if (timer) clearTimeout(timer);
      wsRef.current?.close();
      wsRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // --- periodic timeline refresh + inspect refresh for selection ---
  useEffect(() => {
    const iv = setInterval(() => {
      send({ t: "timeline", points: 240 });
    }, 3000);
    return () => clearInterval(iv);
  }, [send]);

  useEffect(() => {
    if (selectedId == null) return;
    const iv = setInterval(() => {
      send({ t: "inspect", id: selectedId });
    }, 2000);
    return () => clearInterval(iv);
  }, [selectedId, send]);

  const cmd = useCallback(
    (obj: Record<string, unknown>) => {
      send(obj);
    },
    [send]
  );

  return {
    conn,
    hello,
    ui,
    events,
    timeline,
    actionCounts,
    goalCounts,
    inspect,
    config,
    lastError,
    selectedId,
    worldRef,
    select,
    cmd,
    send,
  };
}

export type Sim = ReturnType<typeof useSim>;
