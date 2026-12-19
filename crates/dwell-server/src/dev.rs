//! The dev control port (owner, 2026-12-18: "you should be able to talk directly to the server and
//! review its logs in order to help with debugging"; docs/DEV_TOOLS.md "The server's dev control").
//!
//! `--dev-control PORT` listens on 127.0.0.1 only (never another interface): each line a client
//! sends is a command, run on the server's own thread between ticks ([`DevControl::serve`]), and
//! its reply comes back as text ending in a blank line. `nc 127.0.0.1 PORT` or
//! `tools/dev/server.mjs PORT <command>` talk to it. Everything the server prints is also kept in a
//! ring ([`say`]) that `log` reads back.

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};

use dwell_sim::scene::Scene;
use dwell_sim::server::Server;

/// The log's ring: the last lines the server printed.
const LOG_LINES: usize = 2000;

fn ring() -> &'static Mutex<VecDeque<String>> {
    static RING: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(LOG_LINES)))
}

/// Prints a line (stderr when `err`) and keeps it in the ring, timestamped by the server's
/// uptime.
pub fn say(line: &str, err: bool) {
    if err {
        eprintln!("{line}");
    } else {
        println!("{line}");
    }
    let t = uptime_s();
    if let Ok(mut r) = ring().lock() {
        for l in line.lines() {
            if r.len() == LOG_LINES {
                r.pop_front();
            }
            r.push_back(format!("[{t:9.2}] {}{l}", if err { "! " } else { "" }));
        }
    }
}

fn uptime_s() -> f64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

/// The last `n` lines of the log.
pub fn log_tail(n: usize) -> Vec<String> {
    ring().lock().map_or_else(
        |_| Vec::new(),
        |r| r.iter().skip(r.len().saturating_sub(n)).cloned().collect(),
    )
}

/// A command and where its reply goes.
type Ask = (String, Sender<String>);

/// The listener's commands waiting for the server's thread, and what the commands remember.
pub struct DevControl {
    asks: Receiver<Ask>,
    state: DevState,
}

/// What commands remember between them: the scenes built, by name.
#[derive(Default)]
pub struct DevState {
    pub scenes: BTreeMap<String, Scene>,
}

impl DevControl {
    /// Listens on 127.0.0.1:`port`; each connection's lines are sent to the server's thread.
    pub fn listen(port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let (tx, asks) = channel::<Ask>();
        std::thread::Builder::new()
            .name("dev-control".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let Ok(read) = stream.try_clone() else { return };
                        let mut write = stream;
                        for line in BufReader::new(read).lines() {
                            let Ok(line) = line else { break };
                            if line.trim().is_empty() {
                                continue;
                            }
                            let (rtx, rrx) = channel();
                            if tx.send((line, rtx)).is_err() {
                                return;
                            }
                            let reply = rrx.recv().unwrap_or_else(|_| "server gone".into());
                            if write
                                .write_all(format!("{}\n\n", reply.trim_end()).as_bytes())
                                .is_err()
                            {
                                return;
                            }
                        }
                    });
                }
            })?;
        Ok(Self {
            asks,
            state: DevState::default(),
        })
    }

    /// Runs the commands waiting (on the server's thread, between ticks).
    pub fn serve(&mut self, server: &mut Server) {
        while let Ok((line, reply)) = self.asks.try_recv() {
            say(&format!("dev> {line}"), false);
            let _ = reply.send(command(server, &mut self.state, &line));
        }
    }
}

pub const HELP: &str = "commands:
  help                       this list
  status                     tick, players, water thread and save figures
  players                    each joined player: id, name, feet (m)
  log [N]                    the last N lines the server printed (default 50)
  edits                      the last block changes that weren't the water's (JSON)
  water X Y Z [R]            the water round a cell, within R columns (default 8)
  scene build FILE           builds a scene file (a theater scene or a water scenario)
  scene event NAME I         runs event I of a built scene
  scene away NAME|clear      tells the water a built scene's chunks are unloaded (the walk-away), or brings them back";

/// Runs one command line; its reply.
pub fn command(server: &mut Server, state: &mut DevState, line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let num = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok());
    match words.as_slice() {
        ["help"] => HELP.into(),
        ["status"] => {
            let (water, writes) = server.water_stats();
            format!(
                "tick {} ({:.1} s)\nplayers {}\nwater {water:?}, writes {writes}\nsave {:?}",
                server.tick(),
                f64::from(server.tick()) / f64::from(dwell_protocol::SIM_HZ),
                server.joined_players(),
                server.save_stats()
            )
        }
        ["players"] => {
            let rows: Vec<String> = server
                .joined_ids()
                .into_iter()
                .map(|(id, name)| {
                    let feet = server.feet_of(id).map_or_else(
                        || "none".into(),
                        |f| format!("{:.2} {:.2} {:.2}", f[0], f[1], f[2]),
                    );
                    format!("{id} {name:?} feet {feet}")
                })
                .collect();
            if rows.is_empty() {
                "no players".into()
            } else {
                rows.join("\n")
            }
        }
        ["log"] | ["log", _] => {
            let n = num(1).map_or(50, |n| n.max(1.0) as usize);
            log_tail(n).join("\n")
        }
        ["edits"] => server.edit_log_json(),
        ["water", ..] if words.len() >= 4 => match (num(1), num(2), num(3)) {
            (Some(x), Some(y), Some(z)) => {
                let r = num(4).map_or(8, |r| r as i32);
                let at = [x.floor() as i32, y.floor() as i32, z.floor() as i32];
                server
                    .water_report(at, r)
                    .unwrap_or_else(|| "the water didn't answer".into())
            }
            _ => "water X Y Z [R]: numbers".into(),
        },
        ["scene", "build", path] => match std::fs::read_to_string(path) {
            Err(e) => format!("{path}: {e}"),
            Ok(text) => match Scene::parse(&text) {
                Err(e) => e,
                Ok(s) => {
                    let report = server.build_scene(&s);
                    state.scenes.insert(s.name.clone(), s);
                    report
                }
            },
        },
        ["scene", "event", name, i] => match (state.scenes.get(*name), i.parse::<usize>()) {
            (Some(s), Ok(i)) => server.scene_event(s, i).unwrap_or_else(|e| e),
            (None, _) => format!("no scene {name:?} built (scene build FILE first)"),
            _ => "scene event NAME I: I a number".into(),
        },
        ["scene", "away", "clear"] => {
            server.set_water_away(Default::default());
            "the water has every chunk again".into()
        }
        ["scene", "away", name] => match state.scenes.get(*name) {
            None => format!("no scene {name:?} built"),
            Some(s) => {
                let chunks = server.chunks_under(s.columns());
                let n = chunks.len();
                server.set_water_away(chunks);
                format!("the water told {n} chunks are unloaded")
            }
        },
        _ => format!("unknown command {line:?}\n{HELP}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwell_sim::server::ServerConfig;

    fn server() -> Server {
        Server::new(
            ServerConfig {
                generator_version: dwell_world::GENERATOR_FLAT,
                ..ServerConfig::default()
            },
            Box::new(dwell_sim::entropy::SystemEntropy),
        )
    }

    #[test]
    fn commands_answer_and_the_log_keeps_what_was_said() {
        let mut s = server();
        let mut st = DevState::default();
        assert!(command(&mut s, &mut st, "help").contains("scene build"));
        assert!(command(&mut s, &mut st, "status").starts_with("tick "));
        assert_eq!(command(&mut s, &mut st, "players"), "no players");
        say("a line to find", false);
        assert!(command(&mut s, &mut st, "log 5").contains("a line to find"));
        assert!(command(&mut s, &mut st, "nonsense").starts_with("unknown command"));
        assert!(command(&mut s, &mut st, "scene event x 0").contains("no scene"));
    }

    #[test]
    fn a_scenario_builds_and_pours_through_the_port_commands() {
        let mut s = server();
        let mut st = DevState::default();
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../shared/water/scenarios/dump_pit.json"
        );
        let built = command(&mut s, &mut st, &format!("scene build {path}"));
        assert!(built.contains("\"scene\":\"dump_pit\""), "{built}");
        let poured = command(&mut s, &mut st, "scene event dump_pit 0");
        assert!(poured.contains("\"pour\""), "{poured}");
        assert!(command(&mut s, &mut st, "scene away dump_pit").contains("chunks are unloaded"));
        assert!(command(&mut s, &mut st, "scene away clear").contains("every chunk"));
    }

    #[test]
    fn the_port_answers_over_tcp_on_localhost() {
        let mut s = server();
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|l| l.local_addr())
            .expect("a free port")
            .port();
        let mut dev = DevControl::listen(free).expect("listen");
        let client = std::thread::spawn(move || {
            let mut c = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, free)).unwrap();
            c.write_all(b"players\n").unwrap();
            let mut r = BufReader::new(c);
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            line
        });
        let t0 = std::time::Instant::now();
        while !client.is_finished() && t0.elapsed().as_secs() < 5 {
            dev.serve(&mut s);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(client.join().unwrap().trim(), "no players");
    }
}
