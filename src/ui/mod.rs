pub mod app;
pub mod flags;
pub mod pages_connections_cores;
pub mod pages_dashboard;
pub mod pages_profiles_providers;
pub mod pages_tools_settings;

pub use app::MihomoApp;

use crate::mihomo::ConnectionItem;
use chrono::{DateTime, Utc};
use gpui_kit::base::SelectableText;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppPage {
    #[default]
    Dashboard,
    Proxies,
    Profiles,
    Providers,
    Connections,
    Cores,
    Tools,
    Settings,
}

impl AppPage {
    pub fn config_key(self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard",
            Self::Proxies => "proxies",
            Self::Profiles => "profiles",
            Self::Providers => "providers",
            Self::Connections => "connections",
            Self::Cores => "cores",
            Self::Tools => "tools",
            Self::Settings => "settings",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "概览",
            Self::Proxies => "代理切换",
            Self::Profiles => "配置管理",
            Self::Providers => "外部资源",
            Self::Connections => "连接管理",
            Self::Cores => "核心管理",
            Self::Tools => "接口与日志",
            Self::Settings => "应用设置",
        }
    }

    pub fn a11y_id(self) -> &'static str {
        match self {
            Self::Dashboard => "nav-dashboard",
            Self::Proxies => "nav-proxies",
            Self::Profiles => "nav-profiles",
            Self::Providers => "nav-providers",
            Self::Connections => "nav-connections",
            Self::Cores => "nav-cores",
            Self::Tools => "nav-tools",
            Self::Settings => "nav-settings",
        }
    }

    pub fn icon(self) -> gpui_kit::assets::IconName {
        use gpui_kit::assets::IconName;
        match self {
            Self::Dashboard => IconName::LayoutDashboard,
            Self::Proxies => IconName::Globe,
            Self::Profiles => IconName::FileCode,
            Self::Providers => IconName::Database,
            Self::Connections => IconName::Network,
            Self::Cores => IconName::Cpu,
            Self::Tools => IconName::Terminal,
            Self::Settings => IconName::Settings,
        }
    }

    pub const ALL: [Self; 8] = [
        Self::Dashboard,
        Self::Proxies,
        Self::Connections,
        Self::Profiles,
        Self::Providers,
        Self::Cores,
        Self::Tools,
        Self::Settings,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxySort {
    Default,
    LatencyAsc,
    NameAsc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvidersTab {
    ProxyProviders,
    RuleProviders,
    Rules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnSort {
    Newest,
    DownloadSpeedDesc,
    UploadSpeedDesc,
    DownloadDesc,
    UploadDesc,
}

const MIN_SPEED_SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
const MAX_SPEED_SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
const NEW_CONN_CLOCK_SKEW_SECS: i64 = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConnectionSpeed {
    pub download: u64,
    pub upload: u64,
}

/// Computes per-connection upload/download speed (bytes/sec) from consecutive `/connections` snapshots.
/// Guards against out-of-order responses, short overlapping refreshes (e.g. 1s poll + 5s full snapshot),
/// long pauses, and reconnect spikes.
#[derive(Debug, Default)]
pub struct ConnectionSpeedTracker {
    last_applied_at: Option<Instant>,
    last_speed_sample_at: Option<Instant>,
    prev_totals: HashMap<String, (u64, u64)>,
    speeds: HashMap<String, ConnectionSpeed>,
}

impl ConnectionSpeedTracker {
    pub fn reset(&mut self) {
        self.last_applied_at = None;
        self.last_speed_sample_at = None;
        self.prev_totals.clear();
        self.prev_totals.shrink_to_fit();
        self.speeds.clear();
        self.speeds.shrink_to_fit();
    }

    pub fn speed(&self, conn_id: &str) -> ConnectionSpeed {
        self.speeds.get(conn_id).copied().unwrap_or_default()
    }

    /// Records a newly fetched connections snapshot.
    /// Returns `true` if the snapshot is newer than the last applied snapshot and should be applied,
    /// or `false` if it arrived out of order and should be ignored.
    pub fn record_sample(&mut self, conns: &[ConnectionItem], fetched_at: Instant) -> bool {
        self.record_sample_at(conns, fetched_at, Utc::now())
    }

    pub(crate) fn record_sample_at(
        &mut self,
        conns: &[ConnectionItem],
        fetched_at: Instant,
        now_utc: DateTime<Utc>,
    ) -> bool {
        if self.last_applied_at.is_some_and(|prev| fetched_at <= prev) {
            return false;
        }
        self.last_applied_at = Some(fetched_at);

        let Some(prev_at) = self.last_speed_sample_at else {
            self.set_baseline(conns, fetched_at);
            return true;
        };

        let elapsed = fetched_at.saturating_duration_since(prev_at);
        if elapsed < MIN_SPEED_SAMPLE_INTERVAL {
            // Keep existing speed baseline so overlapping refreshes don't cause jitter or zeroing;
            // drop speeds for connections that already closed.
            let active_ids: HashSet<&str> = conns.iter().map(|c| c.id.as_str()).collect();
            self.speeds.retain(|id, _| active_ids.contains(id.as_str()));
            return true;
        }

        if elapsed > MAX_SPEED_SAMPLE_INTERVAL {
            self.set_baseline(conns, fetched_at);
            return true;
        }

        let dt_secs = elapsed.as_secs_f64();
        let max_new_conn_age_ms =
            (elapsed.as_millis() as i64).saturating_add(NEW_CONN_CLOCK_SKEW_SECS * 1000);
        let min_new_conn_age_ms = -(NEW_CONN_CLOCK_SKEW_SECS * 1000);

        let mut next_totals = HashMap::with_capacity(conns.len());
        let mut next_speeds = HashMap::new();

        for conn in conns {
            let (down_delta, up_delta) =
                if let Some(&(prev_down, prev_up)) = self.prev_totals.get(&conn.id) {
                    (
                        conn.download.saturating_sub(prev_down),
                        conn.upload.saturating_sub(prev_up),
                    )
                } else if Self::is_recently_started(
                    &conn.start,
                    now_utc,
                    min_new_conn_age_ms,
                    max_new_conn_age_ms,
                ) {
                    (conn.download, conn.upload)
                } else {
                    (0, 0)
                };

            let speed = ConnectionSpeed {
                download: bytes_per_sec(down_delta, dt_secs),
                upload: bytes_per_sec(up_delta, dt_secs),
            };
            if speed.download > 0 || speed.upload > 0 {
                next_speeds.insert(conn.id.clone(), speed);
            }
            next_totals.insert(conn.id.clone(), (conn.download, conn.upload));
        }

        self.prev_totals = next_totals;
        self.speeds = next_speeds;
        self.last_speed_sample_at = Some(fetched_at);
        true
    }

    fn set_baseline(&mut self, conns: &[ConnectionItem], fetched_at: Instant) {
        self.prev_totals = conns
            .iter()
            .map(|c| (c.id.clone(), (c.download, c.upload)))
            .collect();
        self.speeds.clear();
        self.last_speed_sample_at = Some(fetched_at);
    }

    fn is_recently_started(
        start: &str,
        now_utc: DateTime<Utc>,
        min_age_ms: i64,
        max_age_ms: i64,
    ) -> bool {
        let Ok(started) = DateTime::parse_from_rfc3339(start) else {
            return false;
        };
        let age_ms = (now_utc - started.with_timezone(&Utc)).num_milliseconds();
        (min_age_ms..=max_age_ms).contains(&age_ms)
    }
}

fn bytes_per_sec(delta: u64, dt_secs: f64) -> u64 {
    if delta == 0 || dt_secs <= 0.0 {
        return 0;
    }
    ((delta as f64) / dt_secs).round() as u64
}

pub fn sort_connections<'a>(
    list: &mut [(&'a ConnectionItem, Option<DateTime<chrono::FixedOffset>>, ConnectionSpeed)],
    sort: ConnSort,
) {
    match sort {
        ConnSort::Newest => {
            list.sort_by_key(|(conn, start, _)| (std::cmp::Reverse(*start), &conn.id))
        }
        ConnSort::DownloadSpeedDesc => list.sort_by_key(|(conn, start, speed)| {
            (
                std::cmp::Reverse(speed.download),
                std::cmp::Reverse(conn.download),
                std::cmp::Reverse(*start),
                &conn.id,
            )
        }),
        ConnSort::UploadSpeedDesc => list.sort_by_key(|(conn, start, speed)| {
            (
                std::cmp::Reverse(speed.upload),
                std::cmp::Reverse(conn.upload),
                std::cmp::Reverse(*start),
                &conn.id,
            )
        }),
        ConnSort::DownloadDesc => list.sort_by_key(|(conn, start, _)| {
            (
                std::cmp::Reverse(conn.download),
                std::cmp::Reverse(*start),
                &conn.id,
            )
        }),
        ConnSort::UploadDesc => list.sort_by_key(|(conn, start, _)| {
            (
                std::cmp::Reverse(conn.upload),
                std::cmp::Reverse(*start),
                &conn.id,
            )
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolsTab {
    Logs,
    ApiActions,
    DnsQuery,
}

/// Reusable elevated card container matching active theme.
pub fn card(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .bg(theme.secondary.opacity(0.45))
        .border_1()
        .border_color(theme.border)
        .rounded_lg()
        .p_4()
}

/// Accessible card landmark region with stable element & automation ID.
pub fn a11y_card(
    id: &'static str,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    card(cx)
        .id(id)
        .accessibility_id(id)
        .role(Role::Region)
        .aria_label(label)
}

/// Reusable compact pill badge.
pub fn pill_badge(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .px_2()
        .py(px(2.))
        .rounded_full()
        .bg(color.opacity(0.16))
        .border_1()
        .border_color(color.opacity(0.35))
        .text_xs()
        .font_semibold()
        .text_color(color)
        .child(text.into())
}

/// Accessible pill badge exposed as a static text label in the accessibility tree.
pub fn a11y_pill_badge(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    color: Hsla,
) -> Stateful<Div> {
    let text = text.into();
    pill_badge(text.clone(), color)
        .id(id)
        .role(Role::Label)
        .aria_value(text)
}

/// Accessible status pill badge exposed as `Role::Status` with an automation ID.
pub fn a11y_status_badge(
    id: &'static str,
    text: impl Into<SharedString>,
    color: Hsla,
) -> Stateful<Div> {
    let text = text.into();
    pill_badge(text.clone(), color)
        .id(id)
        .accessibility_id(id)
        .role(Role::Status)
        .aria_label(text)
}

/// Color-coded latency badge helper.
pub fn delay_color(delay: Option<u32>, cx: &App) -> Hsla {
    let theme = cx.theme();
    match delay {
        None => theme.muted_foreground,
        Some(0) => theme.danger,
        Some(1..=180) => theme.success,
        Some(181..=450) => theme.warning,
        Some(_) => theme.danger,
    }
}

pub fn delay_text(delay: Option<u32>) -> String {
    match delay {
        None => "测速".to_string(),
        Some(0) => "超时".to_string(),
        Some(ms) => format!("{ms} ms"),
    }
}

pub fn section_title(title: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let title = title.into();
    div()
        .id(SharedString::from(format!("heading-{title}")))
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(title.clone())
        .text_base()
        .font_semibold()
        .text_color(cx.theme().foreground)
        .child(title)
}

/// Section header with title and optional subtitle.
pub fn section_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let title = title.into();
    let subtitle = subtitle.into();
    div()
        .v_flex()
        .gap_1()
        .child(section_title(title.clone(), cx))
        .child(
            div()
                .id(SharedString::from(format!("subtitle-{title}")))
                .role(Role::Label)
                .aria_value(subtitle.clone())
                .text_sm()
                .line_height(px(21.))
                .text_color(theme.muted_foreground)
                .child(SelectableText::new(title, subtitle)),
        )
}

#[cfg(test)]
mod tests {
    use super::{ConnSort, ConnectionSpeed, ConnectionSpeedTracker, sort_connections};
    use crate::mihomo::ConnectionItem;
    use chrono::{DateTime, Utc};
    use std::time::{Duration, Instant};

    fn make_conn(id: &str, download: u64, upload: u64, start: &str) -> ConnectionItem {
        ConnectionItem {
            id: id.to_string(),
            download,
            upload,
            start: start.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn tracker_computes_speeds_and_ignores_overlap_and_stale_samples() {
        let mut tracker = ConnectionSpeedTracker::default();
        let t0 = Instant::now();
        let now = DateTime::parse_from_rfc3339("2026-12-06T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        // Initial baseline -> speeds start at 0
        let s0 = vec![make_conn("a", 1000, 500, "2026-12-06T11:55:00Z")];
        assert!(tracker.record_sample_at(&s0, t0, now));
        assert_eq!(tracker.speed("a"), ConnectionSpeed::default());

        // 1s later -> +2048 down, +512 up
        let t1 = t0 + Duration::from_secs(1);
        let s1 = vec![make_conn("a", 3048, 1012, "2026-12-06T11:55:00Z")];
        assert!(tracker.record_sample_at(&s1, t1, now + chrono::Duration::seconds(1)));
        assert_eq!(
            tracker.speed("a"),
            ConnectionSpeed {
                download: 2048,
                upload: 512,
            }
        );

        // Out-of-order stale sample -> rejected, speed unchanged
        assert!(!tracker.record_sample_at(&s0, t0 + Duration::from_millis(500), now));
        assert_eq!(
            tracker.speed("a"),
            ConnectionSpeed {
                download: 2048,
                upload: 512,
            }
        );

        // Overlapping refresh 50ms later -> accepted for list, but keeps baseline & speed stable
        let t_overlap = t1 + Duration::from_millis(50);
        assert!(tracker.record_sample_at(
            &s1,
            t_overlap,
            now + chrono::Duration::milliseconds(1050)
        ));
        assert_eq!(
            tracker.speed("a"),
            ConnectionSpeed {
                download: 2048,
                upload: 512,
            }
        );

        // Next 1s tick measures cleanly from t1 -> +1000 down, +200 up
        let t2 = t1 + Duration::from_secs(1);
        let s2 = vec![make_conn("a", 4048, 1212, "2026-12-06T11:55:00Z")];
        assert!(tracker.record_sample_at(&s2, t2, now + chrono::Duration::seconds(2)));
        assert_eq!(
            tracker.speed("a"),
            ConnectionSpeed {
                download: 1000,
                upload: 200,
            }
        );
    }

    #[test]
    fn tracker_handles_new_vs_preexisting_connections_and_long_gap() {
        let mut tracker = ConnectionSpeedTracker::default();
        let t0 = Instant::now();
        let now = DateTime::parse_from_rfc3339("2026-12-06T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        assert!(tracker.record_sample_at(&[], t0, now));

        // 1s later: one freshly started connection + one unexpectedly appearing 1h-old connection
        let t1 = t0 + Duration::from_secs(1);
        let now1 = now + chrono::Duration::seconds(1);
        let s1 = vec![
            make_conn("fresh", 4096, 1024, "2026-12-06T12:00:00.400Z"),
            make_conn("old", 9_000_000, 1_000_000, "2026-12-06T11:00:00Z"),
        ];
        assert!(tracker.record_sample_at(&s1, t1, now1));
        assert_eq!(
            tracker.speed("fresh"),
            ConnectionSpeed {
                download: 4096,
                upload: 1024,
            }
        );
        assert_eq!(tracker.speed("old"), ConnectionSpeed::default());

        // Gap > 10s resets baseline instead of reporting stale pause average
        let t_late = t1 + Duration::from_secs(15);
        let s2 = vec![make_conn("fresh", 50_000, 20_000, "2026-12-06T12:00:00.400Z")];
        assert!(tracker.record_sample_at(&s2, t_late, now1 + chrono::Duration::seconds(15)));
        assert_eq!(tracker.speed("fresh"), ConnectionSpeed::default());
    }

    #[test]
    fn sort_connections_orders_by_download_and_upload_speed_with_tie_breakers() {
        let c1 = make_conn("c1", 500, 5000, "2026-12-06T12:00:01Z");
        let c2 = make_conn("c2", 5000, 100, "2026-12-06T12:00:02Z");
        let c3 = make_conn("c3", 2000, 2000, "2026-12-06T12:00:03Z");

        let make_list = || {
            vec![
                (
                    &c1,
                    DateTime::parse_from_rfc3339(&c1.start).ok(),
                    ConnectionSpeed {
                        download: 100,
                        upload: 900,
                    },
                ),
                (
                    &c2,
                    DateTime::parse_from_rfc3339(&c2.start).ok(),
                    ConnectionSpeed {
                        download: 0,
                        upload: 0,
                    },
                ),
                (
                    &c3,
                    DateTime::parse_from_rfc3339(&c3.start).ok(),
                    ConnectionSpeed {
                        download: 800,
                        upload: 0,
                    },
                ),
            ]
        };

        let mut by_down_speed = make_list();
        sort_connections(&mut by_down_speed, ConnSort::DownloadSpeedDesc);
        let ids: Vec<&str> = by_down_speed.iter().map(|(c, _, _)| c.id.as_str()).collect();
        assert_eq!(ids, vec!["c3", "c1", "c2"]);

        let mut by_up_speed = make_list();
        sort_connections(&mut by_up_speed, ConnSort::UploadSpeedDesc);
        // c1 has highest upload speed (900); c3 and c2 both have 0 upload speed,
        // so tie-breaker uses cumulative upload (c3=2000 > c2=100).
        let ids: Vec<&str> = by_up_speed.iter().map(|(c, _, _)| c.id.as_str()).collect();
        assert_eq!(ids, vec!["c1", "c3", "c2"]);
    }
}
