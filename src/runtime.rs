use crate::mihomo::{self, LogEntry, MemoryInfo, TrafficPoint};
use futures_util::StreamExt;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

static TOKIO_RT: OnceLock<Runtime> = OnceLock::new();

pub fn tokio_rt() -> &'static Runtime {
    TOKIO_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .thread_name("mihomo-bg")
            .build()
            .expect("failed to build Tokio runtime")
    })
}

pub const MAX_TRAFFIC_HISTORY: usize = 60;
pub const MAX_LOGS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
struct TelemetryControl {
    controller_addr: String,
    controller_secret: String,
    log_level: String,
    suspended: bool,
    generation: u64,
}

#[derive(Debug)]
pub struct LiveTelemetry {
    pub current_traffic: TrafficPoint,
    pub traffic_history: VecDeque<TrafficPoint>,
    pub memory: MemoryInfo,
    pub logs: VecDeque<LogEntry>,
    pub next_log_seq: u64,
    pub logs_revision: u64,
    pub logs_paused: bool,
    pub log_level: String,
    pub controller_addr: String,
    pub controller_secret: String,
    pub suspended: bool,
    pub generation: u64,
    control_tx: watch::Sender<TelemetryControl>,
}

impl LiveTelemetry {
    pub fn new(controller_addr: String, controller_secret: String, suspended: bool) -> Self {
        let log_level = "info".to_string();
        let initial_control = TelemetryControl {
            controller_addr: controller_addr.clone(),
            controller_secret: controller_secret.clone(),
            log_level: log_level.clone(),
            suspended,
            generation: 0,
        };
        let (control_tx, _) = watch::channel(initial_control);
        Self {
            current_traffic: TrafficPoint::default(),
            traffic_history: VecDeque::new(),
            memory: MemoryInfo::default(),
            logs: VecDeque::new(),
            next_log_seq: 0,
            logs_revision: 0,
            logs_paused: false,
            log_level,
            controller_addr,
            controller_secret,
            suspended,
            generation: 0,
            control_tx,
        }
    }

    fn broadcast_control(&self) {
        let _ = self.control_tx.send(TelemetryControl {
            controller_addr: self.controller_addr.clone(),
            controller_secret: self.controller_secret.clone(),
            log_level: self.log_level.clone(),
            suspended: self.suspended,
            generation: self.generation,
        });
    }

    fn subscribe_control(&self) -> watch::Receiver<TelemetryControl> {
        self.control_tx.subscribe()
    }

    pub fn push_traffic(&mut self, mut point: TrafficPoint) {
        if point.timestamp == 0 {
            point.timestamp = chrono::Local::now().timestamp();
        }
        self.current_traffic = point;
        if self.traffic_history.len() >= MAX_TRAFFIC_HISTORY {
            self.traffic_history.pop_front();
        }
        self.traffic_history.push_back(point);
    }

    pub fn push_log(&mut self, mut entry: LogEntry) {
        if self.logs_paused {
            return;
        }
        self.next_log_seq = self.next_log_seq.wrapping_add(1);
        entry.seq = self.next_log_seq;
        if entry.time.is_empty() {
            entry.time = chrono::Local::now().format("%H:%M:%S").to_string();
        }
        if self.logs.len() >= MAX_LOGS {
            self.logs.pop_front();
        }
        self.logs.push_back(entry);
        self.logs_revision = self.logs_revision.wrapping_add(1);
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
        self.logs.shrink_to_fit();
        self.logs_revision = self.logs_revision.wrapping_add(1);
    }

    pub fn set_suspended(&mut self, suspended: bool) {
        if self.suspended == suspended {
            return;
        }
        self.suspended = suspended;
        self.generation = self.generation.wrapping_add(1);
        if suspended {
            self.current_traffic = TrafficPoint::default();
        }
        self.broadcast_control();
    }

    pub fn reconfigure(&mut self, addr: String, secret: String, log_level: String) {
        if self.controller_addr != addr
            || self.controller_secret != secret
            || self.log_level != log_level
        {
            self.controller_addr = addr;
            self.controller_secret = secret;
            self.log_level = log_level;
            self.generation = self.generation.wrapping_add(1);
            self.broadcast_control();
        }
    }
}

async fn run_ws_worker<T, F, D>(
    mut control_rx: watch::Receiver<TelemetryControl>,
    retry_delay: Duration,
    build_url: impl Fn(&TelemetryControl) -> String,
    mut on_item: F,
    mut on_disconnect: D,
) where
    T: serde::de::DeserializeOwned,
    F: FnMut(u64, T) -> bool,
    D: FnMut(u64),
{
    loop {
        let ctrl = control_rx.borrow_and_update().clone();
        if ctrl.suspended {
            if control_rx.changed().await.is_err() {
                break;
            }
            continue;
        }

        let ws_url = build_url(&ctrl);
        if let Ok(req) = ws_url.into_client_request() {
            let connect_res = tokio::select! {
                biased;
                changed = control_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    continue;
                }
                res = tokio_tungstenite::connect_async(req) => res,
            };

            if let Ok((mut ws, _)) = connect_res {
                loop {
                    let msg_opt = tokio::select! {
                        biased;
                        changed = control_rx.changed() => {
                            if changed.is_err() {
                                return;
                            }
                            break;
                        }
                        msg = ws.next() => msg,
                    };

                    let Some(Ok(msg)) = msg_opt else {
                        break;
                    };
                    if msg.is_text() {
                        if let Ok(item) = serde_json::from_str::<T>(&msg.to_string()) {
                            if !on_item(ctrl.generation, item) {
                                break;
                            }
                        }
                    }
                }
            }
        }

        on_disconnect(ctrl.generation);

        tokio::select! {
            biased;
            changed = control_rx.changed() => {
                if changed.is_err() {
                    break;
                }
            }
            _ = tokio::time::sleep(retry_delay) => {}
        }
    }
}

/// Spawns persistent background WebSocket listeners for `/traffic`, `/memory`, and `/logs`.
/// Workers automatically disconnect and sleep while the main window is hidden in the tray.
pub fn spawn_telemetry_workers(telemetry: Arc<Mutex<LiveTelemetry>>) {
    let rt = tokio_rt();
    let (traffic_rx, memory_rx, logs_rx) = {
        let g = telemetry.lock().unwrap();
        (
            g.subscribe_control(),
            g.subscribe_control(),
            g.subscribe_control(),
        )
    };

    // Traffic WS worker
    {
        let telemetry = Arc::clone(&telemetry);
        let telemetry_disc = Arc::clone(&telemetry);
        rt.spawn(run_ws_worker::<TrafficPoint, _, _>(
            traffic_rx,
            Duration::from_secs(2),
            |ctrl| mihomo::build_ws_url(&ctrl.controller_addr, &ctrl.controller_secret, "/traffic", None),
            move |epoch, pt| {
                let mut g = telemetry.lock().unwrap();
                if g.generation != epoch || g.suspended {
                    return false;
                }
                g.push_traffic(pt);
                true
            },
            move |epoch| {
                let mut g = telemetry_disc.lock().unwrap();
                if g.generation == epoch {
                    g.current_traffic = TrafficPoint::default();
                }
            },
        ));
    }

    // Memory WS worker
    {
        let telemetry = Arc::clone(&telemetry);
        rt.spawn(run_ws_worker::<MemoryInfo, _, _>(
            memory_rx,
            Duration::from_secs(3),
            |ctrl| mihomo::build_ws_url(&ctrl.controller_addr, &ctrl.controller_secret, "/memory", None),
            move |epoch, mem| {
                let mut g = telemetry.lock().unwrap();
                if g.generation != epoch || g.suspended {
                    return false;
                }
                g.memory = mem;
                true
            },
            |_| {},
        ));
    }

    // Logs WS worker
    {
        let telemetry = Arc::clone(&telemetry);
        rt.spawn(run_ws_worker::<LogEntry, _, _>(
            logs_rx,
            Duration::from_secs(2),
            |ctrl| {
                let query = format!("level={}", urlencoding::encode(&ctrl.log_level));
                mihomo::build_ws_url(
                    &ctrl.controller_addr,
                    &ctrl.controller_secret,
                    "/logs",
                    Some(&query),
                )
            },
            move |epoch, entry| {
                let mut g = telemetry.lock().unwrap();
                if g.generation != epoch || g.suspended {
                    return false;
                }
                g.push_log(entry);
                true
            },
            |_| {},
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_telemetry_suspend_and_reconfigure_notify_watchers() {
        let mut t = LiveTelemetry::new("127.0.0.1:9090".into(), "sec".into(), false);
        let rx = t.subscribe_control();
        assert!(!rx.borrow().suspended);

        t.push_traffic(TrafficPoint {
            up: 100,
            down: 200,
            timestamp: 1,
        });
        t.set_suspended(true);
        assert!(t.suspended);
        assert_eq!(t.current_traffic.up, 0);
        assert_eq!(t.current_traffic.down, 0);
        assert!(rx.borrow().suspended);
        assert_eq!(rx.borrow().generation, 1);

        t.set_suspended(false);
        assert!(!rx.borrow().suspended);
        assert_eq!(rx.borrow().generation, 2);

        t.reconfigure("127.0.0.1:9091".into(), "sec2".into(), "debug".into());
        assert_eq!(rx.borrow().controller_addr, "127.0.0.1:9091");
        assert_eq!(rx.borrow().log_level, "debug");
        assert_eq!(rx.borrow().generation, 3);
    }
}
