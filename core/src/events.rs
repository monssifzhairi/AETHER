//! World event log: bounded ring with a global sequence number so clients
//! can fetch incremental events (`events since seq`).

use crate::json::Value;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Birth,
    Death,
    Discovery,
    Mate,
    Signal,
    Attack,
    Maturity,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventKind::Birth => "birth",
            EventKind::Death => "death",
            EventKind::Discovery => "discovery",
            EventKind::Mate => "mate",
            EventKind::Signal => "signal",
            EventKind::Attack => "attack",
            EventKind::Maturity => "maturity",
        }
    }

    pub fn from_str(s: &str) -> Option<EventKind> {
        Some(match s {
            "birth" => EventKind::Birth,
            "death" => EventKind::Death,
            "discovery" => EventKind::Discovery,
            "mate" => EventKind::Mate,
            "signal" => EventKind::Signal,
            "attack" => EventKind::Attack,
            "maturity" => EventKind::Maturity,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Event {
    pub seq: u64,
    pub tick: u64,
    pub kind: EventKind,
    pub subject: u64,
    pub target: Option<u64>,
    pub x: f32,
    pub y: f32,
    pub text: String,
}

impl Event {
    pub fn to_json(&self) -> Value {
        let mut o = Value::obj();
        o.push("seq", Value::num(self.seq as f64));
        o.push("tick", Value::num(self.tick as f64));
        o.push("kind", Value::str(self.kind.as_str()));
        o.push("subject", Value::num(self.subject as f64));
        if let Some(t) = self.target {
            o.push("target", Value::num(t as f64));
        }
        o.push("x", Value::num(self.x as f64));
        o.push("y", Value::num(self.y as f64));
        o.push("text", Value::str(self.text.clone()));
        o
    }
}

#[derive(Clone, Debug)]
pub struct EventLog {
    pub ring: VecDeque<Event>,
    pub cap: usize,
    pub next_seq: u64,
    /// Total events ever recorded (may exceed ring length).
    pub total: u64,
}

impl EventLog {
    pub fn new(cap: usize) -> EventLog {
        EventLog {
            ring: VecDeque::with_capacity(cap.min(1024)),
            cap: cap.max(4),
            next_seq: 1,
            total: 0,
        }
    }

    pub fn push(
        &mut self,
        tick: u64,
        kind: EventKind,
        subject: u64,
        target: Option<u64>,
        x: f32,
        y: f32,
        text: impl Into<String>,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.total += 1;
        if self.ring.len() >= self.cap {
            self.ring.pop_front();
        }
        self.ring.push_back(Event {
            seq,
            tick,
            kind,
            subject,
            target,
            x,
            y,
            text: text.into(),
        });
        seq
    }

    /// Events with `seq > since` (oldest first).
    pub fn since(&self, since: u64) -> Vec<&Event> {
        self.ring.iter().filter(|e| e.seq > since).collect()
    }

    pub fn last(&self, n: usize) -> Vec<&Event> {
        self.ring.iter().rev().take(n).rev().collect()
    }

    pub fn latest_seq(&self) -> u64 {
        self.next_seq.saturating_sub(1)
    }

    pub fn to_json_list(events: &[&Event]) -> Value {
        Value::Arr(events.iter().map(|e| e.to_json()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seq_monotonic_and_bounded() {
        let mut log = EventLog::new(10);
        for i in 0..25 {
            let seq = log.push(i, EventKind::Birth, i, None, 0.0, 0.0, format!("b{i}"));
            assert_eq!(seq, i + 1);
        }
        assert_eq!(log.ring.len(), 10);
        assert_eq!(log.total, 25);
        assert_eq!(log.latest_seq(), 25);
        let since = log.since(20);
        assert_eq!(since.len(), 5);
        assert_eq!(since[0].seq, 21);
    }

    #[test]
    fn json_contains_fields() {
        let mut log = EventLog::new(4);
        log.push(7, EventKind::Death, 3, Some(4), 1.0, 2.0, "gone");
        let j = log.last(1)[0].to_json();
        assert_eq!(j.get("kind").unwrap().as_str(), Some("death"));
        assert_eq!(j.get("tick").unwrap().as_i64(), Some(7));
        assert_eq!(j.get("target").unwrap().as_i64(), Some(4));
    }
}
