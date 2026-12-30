use crate::engine::{Res, err};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Read,
    net::Ipv4Addr,
    time::{Duration, Instant},
};
pub fn fmt(ms: u64) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}
#[derive(Default)]
pub struct Clock {
    pub laps: Vec<u64>,
    start: Option<Instant>,
}
impl Clock {
    pub fn mark(&mut self, now: Instant) {
        if let Some(before) = self.start {
            let ms = now.saturating_duration_since(before).as_millis() as u64;
            if ms < 1 {
                return;
            }
            self.laps.push(ms)
        }
        self.start = Some(now)
    }
    pub fn running(&self) -> String {
        self.start
            .map(|s| fmt(s.elapsed().as_millis() as u64))
            .unwrap_or_else(|| "—".into())
    }
    pub fn best(&self) -> String {
        self.laps
            .iter()
            .min()
            .map(|n| fmt(*n))
            .unwrap_or_else(|| "—".into())
    }
    pub fn last(&self) -> String {
        self.laps
            .last()
            .map(|n| fmt(*n))
            .unwrap_or_else(|| "—".into())
    }
}
#[derive(Clone)]
pub struct Timer {
    pub track: bool,
    pub host: String,
    pub port: u16,
    pub seats: [u8; 4],
    pub saved: Option<(u32, u32)>,
    pub names: [String; 4],
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            track: false,
            host: "127.0.0.1".into(),
            port: 5000,
            seats: [0, 1, 2, 3],
            saved: None,
            names: Default::default(),
        }
    }
}
pub struct History {
    identity: String,
    stamps: [Vec<u64>; 4],
}
#[derive(Default)]
pub struct Sync {
    previous: Option<History>,
    base: [Option<(u64, Instant)>; 4],
}
impl Sync {
    pub fn apply(&mut self, values: History, clocks: &mut [Clock; 4], now: Instant) -> Res<()> {
        if let Some(old) = &self.previous {
            if old.identity != values.identity
                || old
                    .stamps
                    .iter()
                    .zip(&values.stamps)
                    .any(|(a, b)| !b.starts_with(a))
            {
                return Err("Race / pilotos".into());
            }
            for i in 0..4 {
                let new = &values.stamps[i][old.stamps[i].len()..];
                if let Some(&last) = new.last() {
                    let (origin, at) = *self.base[i].get_or_insert((last, now));
                    for &stamp in new {
                        let instant = if stamp < origin {
                            at.checked_sub(Duration::from_millis(origin - stamp))
                                .unwrap_or(at)
                        } else {
                            at + Duration::from_millis(stamp - origin)
                        };
                        clocks[i].mark(instant);
                    }
                }
            }
        }
        self.previous = Some(values);
        Ok(())
    }
}
fn array(v: &Value) -> Res<&Vec<Value>> {
    v.as_array().ok_or_else(|| "JSON".into())
}
fn text(v: &Value) -> Res<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "JSON".into())
}
fn push(times: &mut Vec<u64>, value: &Value, scale: f64) -> Res<()> {
    let stamp = value.as_f64().ok_or("Time")? * scale;
    if !(0.0..=86_400_000.).contains(&stamp) {
        return Err("Time".into());
    }
    let stamp = stamp.round() as u64;
    if let Some(&last) = times.last() {
        if stamp < last {
            return Err("Time".into());
        }
        if stamp == last {
            return Ok(());
        }
    }
    times.push(stamp);
    Ok(())
}
impl Timer {
    pub fn endpoint(&self) -> Res<String> {
        let ip = self.host.parse::<Ipv4Addr>().map_err(err)?;
        if !(ip.is_private() || ip == Ipv4Addr::LOCALHOST) || self.port == 0 {
            return Err("IPv4 LAN".into());
        }
        let path = if self.track {
            "v1/races/current".into()
        } else if let Some((a, b)) = self.saved {
            if !(1..=99999).contains(&a) || !(1..=99999).contains(&b) {
                return Err("ID".into());
            }
            format!("race/{a}/{b}")
        } else {
            "race/current".into()
        };
        Ok(format!("http://{ip}:{}/api/{path}", self.port))
    }
    pub fn poll(&self) -> Res<History> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(5))
            .build();
        let reply = agent.get(&self.endpoint()?).call().map_err(err)?;
        if reply.status() != 200 {
            return Err(format!("HTTP {}", reply.status()));
        }
        let mut bytes = Vec::new();
        reply
            .into_reader()
            .take(1048577)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() > 1048576 {
            return Err("JSON > 1 MiB".into());
        }
        self.parse(&serde_json::from_slice(&bytes).map_err(err)?)
    }
    fn parse(&self, v: &Value) -> Res<History> {
        let mut stamps: [Vec<u64>; 4] = Default::default();
        let mut identity = String::new();
        if self.track {
            if v.get("isCurrent").is_some_and(|x| x != true) {
                return Err("Race".into());
            }
            let mut ids = BTreeMap::new();
            for p in array(&v["pilots"])? {
                let id = text(&p["pilotId"])?;
                let name = text(&p["name"])?;
                if ids.values().any(|&v| v == id) || ids.insert(name, id).is_some() {
                    return Err("ID".into());
                }
            }
            identity = format!("{} {:?} {:?}", text(&v["id"])?, v["start"], ids);
            for (i, name) in self.names.iter().enumerate() {
                if name.is_empty() {
                    continue;
                }
                if self.names[..i].contains(name) {
                    return Err(name.clone());
                }
                let id = ids.get(name.as_str()).ok_or_else(|| name.clone())?;
                for l in array(&v["laps"])? {
                    if l["valid"] == true && l["pilotId"] == *id {
                        push(&mut stamps[i], &l["raceTimeSeconds"], 1000.)?
                    }
                }
            }
        } else {
            for (i, &seat) in self.seats.iter().enumerate() {
                if self.seats[..i].contains(&seat) {
                    return Err("Seat".into());
                }
                let r = &v["race"];
                let laps = if self.saved.is_some() {
                    array(&r["nodes"])?
                        .iter()
                        .find(|n| n["node_index"] == seat)
                        .map(|n| &n["laps"])
                } else {
                    r["raw_laps"]
                        .as_object()
                        .ok_or("RotorHazard")?
                        .get(&seat.to_string())
                };
                if let Some(laps) = laps {
                    for l in array(laps)? {
                        if ["deleted", "late_lap", "invalid"]
                            .iter()
                            .any(|&k| l[k] == true || l[k] == 1)
                        {
                            continue;
                        }
                        push(&mut stamps[i], &l["lap_time_stamp"], 1.)?
                    }
                }
            }
        }
        Ok(History { identity, stamps })
    }
}
impl History {
    pub fn intervals(&self) -> String {
        self.stamps
            .iter()
            .enumerate()
            .map(|(i, v)| {
                format!(
                    "P{}  {}",
                    i + 1,
                    v.windows(2)
                        .map(|w| fmt(w[1] - w[0]))
                        .collect::<Vec<_>>()
                        .join("  ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
#[test]
fn racing() {
    let mut timer = Timer::default();
    let mut sync = Sync::default();
    let mut clocks = Default::default();
    let t = Instant::now();
    for list in [vec![100], vec![100, 8000, 20125], vec![100, 8000, 20125]] {
        let v = serde_json::json!({"race":{"raw_laps":{"0":list.iter().map(|x|serde_json::json!({"lap_time_stamp":x})).collect::<Vec<_>>()}}});
        sync.apply(timer.parse(&v).unwrap(), &mut clocks, t)
            .unwrap()
    }
    assert_eq!(clocks[0].laps, [12125]);
    timer.host = "8.8.8.8".into();
    assert!(timer.endpoint().is_err());
    timer.track = true;
    timer.names[0] = "Ana".into();
    let v = serde_json::json!({"id":"r","pilots":[{"name":"Ana","pilotId":"p"}],"laps":[{"pilotId":"p","valid":true,"raceTimeSeconds":1.3}]});
    assert_eq!(timer.parse(&v).unwrap().stamps[0], [1300]);
}
