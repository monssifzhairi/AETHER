// WebSocket protocol types mirroring core/src/protocol.rs.

export interface OrgRender {
  i: number;
  n: string;
  x: number;
  y: number;
  h: number; // heading (rad)
  g: number; // gait phase
  mv: boolean;
  rs: boolean;
  e: number; // energy
  hu: number;
  th: number;
  fa: number;
  he: number; // health
  go: string; // goal
  ag: string; // last action
  ge: number; // generation
  age: number;
  pg: number; // pigmentation
  sz: number; // height scale
  bd: number; // build
  lm: number; // limb proportion
  rw: number; // cumulative reward
}

export interface ResRender {
  i: number;
  k: "food" | "water";
  x: number;
  y: number;
  a: number; // amount fraction 0..1
}

export interface TickStats {
  tick: number;
  population: number;
  births: number;
  deaths: number;
  mean_age: number;
  mean_generation: number;
  max_generation: number;
  diversity: number;
  mean_energy: number;
  mean_hunger: number;
  mean_thirst: number;
  mean_fatigue: number;
  mean_health: number;
  mean_reward: number;
  light: number;
}

export interface HelloMsg {
  t: "hello";
  version: string;
  tick0: number;
  width: number;
  height: number;
  config: Record<string, number | string | boolean | unknown[]>;
}

export interface StateMsg {
  t: "state";
  tick: number;
  running: boolean;
  speed: number;
  light: number;
  stats: TickStats;
  total_births: number;
  total_deaths: number;
  gene_variance: number[];
  actions: number[];
  goals: number[];
  orgs: OrgRender[];
  res: ResRender[];
}

export interface SimEvent {
  seq: number;
  tick: number;
  kind: string;
  subject: number;
  target?: number;
  x: number;
  y: number;
  text: string;
}

export interface EventsMsg {
  t: "events";
  latest: number;
  events: SimEvent[];
}

export interface InspectMsg {
  t: "inspect";
  tick: number;
  basic: {
    id: number;
    name: string;
    x: number;
    y: number;
    heading: number;
    generation: number;
    parents: [number, number];
    birth_tick: number;
    age: number;
    goal: string;
    last_action: string;
  };
  vitals: { energy: number; hunger: number; thirst: number; fatigue: number; health: number };
  body: { height: number; build: number; limbs: number; pigmentation: number; radius: number };
  genome: { genes: Record<string, number>; distance_to_parents: number };
  memory: {
    episodes: number;
    food_fresh: number;
    water_fresh: number;
    hostility: number;
    friendly: number;
    food_found: number;
    attacks: number;
    signals: number;
    recent: { tick: number; kind: string; salience: number }[];
    social: { id: number; value: number }[];
  };
  learning: {
    baseline: number;
    cum_reward: number;
    updates: number;
    steps: number;
    buffered: number;
    last_mean_return: number;
  };
  brain: { params: number; norm: number };
}

export interface TimelinePoint {
  tick: number;
  population: number;
  births: number;
  deaths: number;
  diversity: number;
  mean_energy: number;
  mean_reward: number;
  mean_generation: number;
  max_generation: number;
}

export interface TimelineMsg {
  t: "timeline";
  points: TimelinePoint[];
  action_counts: number[];
  goal_counts: number[];
}

export interface ConfigMsg {
  t: "config";
  config: Record<string, unknown>;
}

export interface ErrorMsg {
  t: "error";
  message: string;
}

export interface OkMsg {
  t: "ok";
  what: string;
}

export interface ShutdownMsg {
  t: "shutdown";
}

export type ServerMsg =
  | HelloMsg
  | StateMsg
  | EventsMsg
  | InspectMsg
  | TimelineMsg
  | ConfigMsg
  | ErrorMsg
  | OkMsg
  | ShutdownMsg;

export const ACTION_LABELS = [
  "forward",
  "turn_left",
  "turn_right",
  "gather",
  "drink",
  "rest",
  "approach",
  "flee",
  "signal",
  "idle",
];

export const GOAL_LABELS = [
  "eat",
  "drink",
  "rest",
  "explore",
  "approach",
  "flee",
  "court",
  "idle",
];
