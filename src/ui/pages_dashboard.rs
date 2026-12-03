use crate::config::{format_bytes, format_speed};
use crate::geo::{GeoRegion, NodeGeoInfo};
use crate::mihomo::TrafficPoint;
use crate::runtime::MAX_TRAFFIC_HISTORY;
use crate::system::proxy::SystemProxyTakeoverState;
use crate::system::service::ServiceState;
use crate::ui::app::MihomoApp;
use crate::ui::flags;
use crate::ui::{
    AppPage, ProxySort, a11y_card, a11y_pill_badge, a11y_status_badge, card, delay_color,
    delay_text, section_header, section_title,
};

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl MihomoApp {
    pub fn render_dashboard_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let svc_running = self.service_status.state.is_running();
        let svc_not_installed = self.service_status.state == ServiceState::NotInstalled;
        let core_missing = !std::path::Path::new(&self.settings.core_binary_path).exists();
        let svc_color = if svc_running {
            theme.success
        } else {
            theme.danger
        };

        let current_mode = self
            .mihomo_config
            .as_ref()
            .map(|c| c.mode.to_ascii_lowercase())
            .unwrap_or_default();

        let (up, down, mem_inuse, history) = {
            let t = self.telemetry.lock().unwrap();
            (
                t.current_traffic.up,
                t.current_traffic.down,
                t.memory.inuse,
                t.traffic_history.iter().copied().collect::<Vec<_>>(),
            )
        };

        let active_conns = self
            .connections
            .connections
            .as_ref()
            .map(|c| c.len())
            .unwrap_or(0);
        let total_down = self.connections.download_total;
        let total_up = self.connections.upload_total;

        let active_profile = self
            .settings
            .active_profile_id
            .as_ref()
            .and_then(|id| self.profiles.profiles.iter().find(|p| &p.id == id));

        let (proxy_takeover_state, proxy_takeover_reason) = self.system_proxy_takeover_state();
        let proxy_state_color = match proxy_takeover_state {
            SystemProxyTakeoverState::ManagedEffective => theme.success,
            SystemProxyTakeoverState::ManagedIneffective => theme.warning,
            SystemProxyTakeoverState::Unmanaged => theme.muted_foreground,
        };
        let proxy_badge_label = match proxy_takeover_state {
            SystemProxyTakeoverState::ManagedEffective => "已生效",
            SystemProxyTakeoverState::ManagedIneffective => "未生效",
            SystemProxyTakeoverState::Unmanaged => "未接管",
        };
        let proxy_sub = match proxy_takeover_state {
            SystemProxyTakeoverState::ManagedEffective => {
                format!("127.0.0.1:{}", self.settings.mixed_port)
            }
            SystemProxyTakeoverState::ManagedIneffective => proxy_takeover_reason
                .unwrap_or("请检查代理设置或服务状态")
                .to_string(),
            SystemProxyTakeoverState::Unmanaged => {
                let active_sys = self.system_proxy.server.trim();
                if self.system_proxy.enabled && !active_sys.is_empty() {
                    format!("当前系统: {active_sys}")
                } else {
                    format!("端口 127.0.0.1:{}", self.settings.mixed_port)
                }
            }
        };

        let tun_info = self.mihomo_config.as_ref().and_then(|c| c.tun.as_ref());
        let tun_active = tun_info.is_some_and(|t| t.enable);
        let tun_sub = tun_info.filter(|t| t.enable).map(|t| format!(
                "{} · {}",
                if t.device.is_empty() { "Mihomo" } else { &t.device },
                if t.stack.is_empty() { "system" } else { &t.stack }
            ));

        let chart_samples = build_traffic_chart_samples(
            &history,
            MAX_TRAFFIC_HISTORY,
            chrono::Local::now().timestamp(),
        );
        let max_speed = chart_samples
            .iter()
            .map(|p| p.down.max(p.up))
            .max()
            .unwrap_or(0);
        let y_max = nice_speed_ceiling(max_speed);
        let down_color = theme.success;
        let up_color = theme.info;
        let down_fill = linear_gradient(
            180.,
            linear_color_stop(down_color.opacity(0.24), 0.),
            linear_color_stop(down_color.opacity(0.02), 1.),
        );
        let up_fill = linear_gradient(
            180.,
            linear_color_stop(up_color.opacity(0.24), 0.),
            linear_color_stop(up_color.opacity(0.02), 1.),
        );

        div()
            .id("dashboard-scroll")
            .v_flex()
            .size_full()
            .gap_4()
            .pr_2()
            .overflow_y_scrollbar()
            // 1. Windows Service Lifecycle Hero Card
            .child({
                let svc_title = format!("Windows 服务: {}", self.service_status.service_name);
                let svc_meta = format!(
                    "启动类型：{}　控制器：http://{}",
                    self.service_status.start_type, self.settings.controller_addr
                );
                a11y_card("dash-service-card", "Windows 服务状态", cx)
                    .v_flex()
                    .gap_3()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_3()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                Icon::new(IconName::Server)
                                                    .size_5()
                                                    .text_color(theme.primary),
                                            )
                                            .child(
                                                div()
                                                    .id("dash-service-title")
                                                    .accessibility_id("dash-service-title")
                                                    .role(Role::Heading)
                                                    .aria_level(1)
                                                    .aria_label(svc_title.clone())
                                                    .text_lg()
                                                    .font_bold()
                                                    .child(svc_title),
                                            )
                                            .child(a11y_status_badge(
                                                "dash-service-state",
                                                self.service_status.state.label(),
                                                svc_color,
                                            ))
                                            .when_some(self.service_status.pid, |el, pid| {
                                                el.child(a11y_pill_badge(
                                                    "dash-service-pid",
                                                    format!("PID {pid}"),
                                                    theme.muted_foreground,
                                                ))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("dash-service-meta")
                                            .accessibility_id("dash-service-meta")
                                            .role(Role::Label)
                                            .aria_value(svc_meta.clone())
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(svc_meta),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .when(svc_not_installed && !core_missing, |el| {
                                        el.child(
                                            Button::new("svc-install-now")
                                                .accessibility_id("svc-install-now")
                                                .primary()
                                                .small()
                                                .icon(IconName::Wrench)
                                                .label("安装并启动")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.install_windows_service();
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .when(self.service_status.state == ServiceState::Stopped && !core_missing, |el| {
                                        el.child(
                                            Button::new("svc-start")
                                                .accessibility_id("svc-start")
                                                .primary()
                                                .small()
                                                .icon(IconName::Play)
                                                .label("启动服务")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.start_windows_service();
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .when(svc_running || self.service_status.state == ServiceState::Paused, |el| {
                                        el.child(
                                            Button::new("svc-restart")
                                                .accessibility_id("svc-restart")
                                                .small()
                                                .icon(IconName::RotateCw)
                                                .label("重启服务")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.restart_windows_service();
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("svc-stop")
                                                .accessibility_id("svc-stop")
                                                .danger()
                                                .small()
                                                .icon(IconName::Square)
                                                .label("停止服务")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.stop_windows_service();
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .when(svc_not_installed || core_missing, |el| {
                        let notice_text = if svc_not_installed && core_missing {
                            "请先下载核心，再安装服务。"
                        } else if svc_not_installed {
                            "安装服务需要管理员权限。"
                        } else {
                            "找不到核心文件 mihomo.exe。"
                        };
                        el.child(
                            div()
                                .id("dash-service-info-banner")
                                .accessibility_id("dash-service-info-banner")
                                .role(Role::Status)
                                .aria_label(notice_text)
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(theme.info.opacity(0.14))
                                .border_1()
                                .border_color(theme.info.opacity(0.35))
                                .text_xs()
                                .text_color(theme.info)
                                .child(notice_text)
                                .when(core_missing, |inner| {
                                    inner.child(
                                        Button::new("goto-cores-fix")
                                            .accessibility_id("goto-cores-fix")
                                            .xsmall()
                                            .primary()
                                            .label("前往核心管理")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.page = AppPage::Cores;
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                    })
                    .when(!self.api_online && !svc_not_installed, |el| {
                        let err = self
                            .api_error
                            .as_deref()
                            .unwrap_or("无法连接到 Mihomo 外部控制接口");
                        let warn_text = format!(
                            "提示：控制器 http://{} 暂未响应（{err}）。请确认服务已启动或在「应用设置」核对地址与密钥。",
                            self.settings.controller_addr
                        );
                        el.child(
                            div()
                                .id("dash-controller-warning")
                                .accessibility_id("dash-controller-warning")
                                .role(Role::Status)
                                .aria_label(warn_text.clone())
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(theme.warning.opacity(0.14))
                                .border_1()
                                .border_color(theme.warning.opacity(0.35))
                                .text_xs()
                                .text_color(theme.warning)
                                .child(SelectableText::new("controller-error", warn_text)),
                        )
                    })
            })
            // 2. Quick Toggles Row (3 uniform 2-row cards: System Proxy / TUN Mode / Resident Mode)
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .items_stretch()
                    .flex_wrap()
                    .gap_3()
                    // System Proxy Card (uniform 2-row layout)
                    .child(
                        a11y_card("dash-sys-proxy-card", "系统代理", cx)
                            .flex_1()
                            .min_w(px(240.))
                            .v_flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .h(px(24.))
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .child(
                                                Icon::new(IconName::Globe)
                                                    .size_4()
                                                    .text_color(theme.primary),
                                            )
                                            .child(
                                                div()
                                                    .id("dash-sys-proxy-title")
                                                    .role(Role::Heading)
                                                    .aria_level(2)
                                                    .aria_label("系统代理")
                                                    .text_sm()
                                                    .font_semibold()
                                                    .whitespace_nowrap()
                                                    .child("系统代理"),
                                            )
                                            .child(a11y_pill_badge(
                                                "dash-sys-proxy-state",
                                                proxy_badge_label,
                                                proxy_state_color,
                                            )),
                                    )
                                    .child(
                                        Switch::new("dash-sys-proxy")
                                            .accessibility_label("系统代理开关")
                                            .checked(self.settings.system_proxy_managed)
                                            .on_change(cx.listener(|this, checked, _, cx| {
                                                this.toggle_system_proxy(*checked);
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .h(px(22.))
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("dash-sys-proxy-detail")
                                            .role(Role::Label)
                                            .aria_value(proxy_sub.clone())
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_xs()
                                            .text_color(
                                                if proxy_takeover_state
                                                    == SystemProxyTakeoverState::ManagedIneffective
                                                {
                                                    theme.warning
                                                } else {
                                                    theme.muted_foreground
                                                },
                                            )
                                            .child(proxy_sub),
                                    )
                                    .when(
                                        proxy_takeover_state
                                            == SystemProxyTakeoverState::ManagedIneffective,
                                        |el| {
                                            el.child(
                                                Button::new("dash-proxy-reapply")
                                                    .accessibility_id("dash-proxy-reapply")
                                                    .xsmall()
                                                    .primary()
                                                    .label("重新生效")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.reapply_system_proxy();
                                                        cx.notify();
                                                    })),
                                            )
                                        },
                                    ),
                            ),
                    )
                    // TUN Mode Card (uniform 2-row layout)
                    .child(
                        a11y_card("dash-tun-card", "TUN 模式", cx)
                            .flex_1()
                            .min_w(px(240.))
                            .v_flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .h(px(24.))
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .child(
                                                Icon::new(IconName::ShieldCheck)
                                                    .size_4()
                                                    .text_color(theme.success),
                                            )
                                            .child(
                                                div()
                                                    .id("dash-tun-title")
                                                    .role(Role::Heading)
                                                    .aria_level(2)
                                                    .aria_label("TUN 模式")
                                                    .text_sm()
                                                    .font_semibold()
                                                    .whitespace_nowrap()
                                                    .child("TUN 模式"),
                                            )
                                            .child(a11y_pill_badge(
                                                "dash-tun-state",
                                                if tun_active { "已启用" } else { "未启用" },
                                                if tun_active {
                                                    theme.success
                                                } else {
                                                    theme.muted_foreground
                                                },
                                            )),
                                    )
                                    .child(
                                        Switch::new("dash-tun-mode")
                                            .accessibility_label("TUN 模式开关")
                                            .checked(self.settings.tun_enabled)
                                            .on_change(cx.listener(|this, checked, _, cx| {
                                                this.toggle_tun_mode(*checked);
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .when_some(tun_sub, |el, detail| {
                                el.child(
                                    div()
                                        .id("dash-tun-detail")
                                        .role(Role::Label)
                                        .aria_value(detail.clone())
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(detail),
                                )
                            }),
                    )
                    // Resident Mode Card (uniform 2-row layout; controls close-to-tray + auto-start)
                    .child(
                        a11y_card("dash-resident-card", "常驻模式", cx)
                            .flex_1()
                            .min_w(px(240.))
                            .v_flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .h(px(24.))
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .child(
                                                Icon::new(IconName::Pin)
                                                    .size_4()
                                                    .text_color(theme.info),
                                            )
                                            .child(
                                                div()
                                                    .id("dash-resident-title")
                                                    .role(Role::Heading)
                                                    .aria_level(2)
                                                    .aria_label("常驻模式")
                                                    .text_sm()
                                                    .font_semibold()
                                                    .whitespace_nowrap()
                                                    .child("常驻模式"),
                                            ),
                                    )
                                    .child(
                                        Switch::new("dash-resident-mode")
                                            .accessibility_label("常驻模式开关")
                                            .checked(self.settings.resident_mode)
                                            .on_change(cx.listener(|this, checked, _, cx| {
                                                this.toggle_resident_mode(*checked);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
            // 3. Proxy Mode & Live Stats Row
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        a11y_card("dash-proxy-mode-card", "代理模式", cx)
                            .flex_1()
                            .min_w(px(300.))
                            .v_flex()
                            .gap_3()
                            .child(section_title("代理模式", cx))
                            .child(
                                div()
                                    .id("dash-proxy-mode-group")
                                    .accessibility_id("dash-proxy-mode-group")
                                    .role(Role::Group)
                                    .aria_label("代理模式选择")
                                    .h_flex()
                                    .gap_2()
                                    .children(
                                        [
                                            ("rule", "规则", IconName::GitBranch),
                                            ("global", "全局", IconName::Globe),
                                            ("direct", "直连", IconName::ArrowRight),
                                        ]
                                        .into_iter()
                                        .map(|(mode_key, label, icon)| {
                                            let active = current_mode == mode_key;
                                            let id = SharedString::from(format!("mode-{mode_key}"));
                                            let mut btn = Button::new(id.clone())
                                                .accessibility_id(id)
                                                .toggled(active)
                                                .small()
                                                .icon(icon)
                                                .disabled(!self.api_online)
                                                .label(label)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.set_proxy_mode(mode_key);
                                                    cx.notify();
                                                }));
                                            if active {
                                                btn = btn.primary();
                                            }
                                            btn
                                        }),
                                    ),
                            ),
                    )
                    .child(
                        a11y_card("dash-stats-card", "运行统计", cx)
                            .flex_1()
                            .min_w(px(400.))
                            .v_flex()
                            .gap_2()
                            .child(section_title("运行统计", cx))
                            .child(
                                div()
                                    .h_flex()
                                    .justify_between()
                                    .pt_1()
                                    .child(stat_cell("stat-active-conns", "活跃连接", format!("{active_conns}"), theme.primary, cx))
                                    .child(stat_cell("stat-total-down", "累计下载", format_bytes(total_down), theme.success, cx))
                                    .child(stat_cell("stat-total-up", "累计上传", format_bytes(total_up), theme.info, cx))
                                    .child(stat_cell("stat-core-mem", "核心内存", format_bytes(mem_inuse), theme.warning, cx)),
                            ),
                    ),
            )
            // 4. Live Traffic Sparkline Card
            .child({
                let down_speed = format_speed(down);
                let up_speed = format_speed(up);
                a11y_card("dash-traffic-card", "实时速率", cx)
                    .v_flex()
                    .gap_3()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(section_title("实时速率", cx))
                            .child(
                                div()
                                    .h_flex()
                                    .gap_4()
                                    .text_sm()
                                    .child(
                                        div()
                                            .id("dash-speed-down")
                                            .accessibility_id("dash-speed-down")
                                            .role(Role::Label)
                                            .aria_value(format!("下载速率: {down_speed}"))
                                            .h_flex()
                                            .items_center()
                                            .gap_1()
                                            .text_color(theme.success)
                                            .font_semibold()
                                            .child(format!("↓ {down_speed}")),
                                    )
                                    .child(
                                        div()
                                            .id("dash-speed-up")
                                            .accessibility_id("dash-speed-up")
                                            .role(Role::Label)
                                            .aria_value(format!("上传速率: {up_speed}"))
                                            .h_flex()
                                            .items_center()
                                            .gap_1()
                                            .text_color(theme.info)
                                            .font_semibold()
                                            .child(format!("↑ {up_speed}")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("dash-traffic-chart-region")
                            .accessibility_id("dash-traffic-chart-region")
                            .role(Role::Image)
                            .aria_label(format!(
                                "实时速率折线图，当前下载 {down_speed}，上传 {up_speed}"
                            ))
                            .h(px(164.))
                            .w_full()
                            .px_3()
                            .pt_3()
                            .pb_2()
                            .rounded_md()
                            .bg(theme.background.opacity(0.6))
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                AreaChart::new(chart_samples)
                                    .id("dashboard-traffic-chart")
                                    .appear(false)
                                    .x(|p| p.time_label.clone())
                                    .y(|p| p.down as f64)
                                    .stroke(down_color)
                                    .fill(down_fill)
                                    .linear()
                                    .name("下载")
                                    .y(|p| p.up as f64)
                                    .stroke(up_color)
                                    .fill(up_fill)
                                    .linear()
                                    .name("上传")
                                    .y_domain(0.0, y_max as f64)
                                    .y_padding(0.0, 0.0)
                                    .y_axis(true)
                                    .y_tick_count(3)
                                    .y_tick_format(|v| {
                                        format_speed_axis(v.max(0.0).round() as u64)
                                    })
                                    .x_axis(true)
                                    .x_tick_count(5)
                                    .grid(true)
                                    .grid_dashed(true)
                                    .tooltip_title(|p| p.time_label.clone())
                                    .tooltip_value(|_p, _idx, v| {
                                        format_speed(v.max(0.0).round() as u64).into()
                                    })
                                    .tooltip_value_color(move |_p, idx, _| {
                                        if idx == 0 { down_color } else { up_color }
                                    }),
                            ),
                    )
            })
            // 5. Active Profile Summary Card
            .child(
                a11y_card("dash-active-profile-card", "当前配置", cx)
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(section_header(
                                format!(
                                    "当前配置: {}",
                                    active_profile
                                        .map(|p| p.name.as_str())
                                        .unwrap_or("直接读取服务配置文件")
                                ),
                                self.settings.active_config_path.clone(),
                                cx,
                            ))
                            .when_some(
                                active_profile.and_then(|p| p.subscription_info.as_ref()),
                                |el, sub| {
                                    let usage = format!(
                                        "已用流量: {} / {} ({:.1}%)",
                                        format_bytes(sub.used()),
                                        format_bytes(sub.total),
                                        sub.usage_ratio() * 100.0
                                    );
                                    el.child(
                                        div()
                                            .id("dash-profile-usage")
                                            .role(Role::Label)
                                            .aria_value(usage.clone())
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(usage),
                                    )
                                },
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("goto-proxies")
                                    .accessibility_id("goto-proxies")
                                    .small()
                                    .icon(IconName::Globe)
                                    .label("切换节点")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.page = AppPage::Proxies;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("goto-profiles")
                                    .accessibility_id("goto-profiles")
                                    .small()
                                    .icon(IconName::FileCode)
                                    .label("管理配置")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.page = AppPage::Profiles;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }

    pub fn render_proxies_page(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let is_dark = self.settings.dark_mode;

        // Refined palette for proxy cards & controls (avoids dull gray and harsh black fills in Light mode)
        let accent: Hsla = if is_dark {
            rgb(0x60a5fa).into()
        } else {
            rgb(0x2563eb).into()
        };
        let accent_hover: Hsla = if is_dark {
            rgb(0x3b82f6).into()
        } else {
            rgb(0x1d4ed8).into()
        };
        let card_bg: Hsla = if is_dark {
            rgb(0x16161a).into()
        } else {
            rgb(0xffffff).into()
        };
        let card_hover_bg: Hsla = if is_dark {
            rgb(0x1d1d23).into()
        } else {
            rgb(0xf8fafc).into()
        };
        let card_selected_bg: Hsla = if is_dark {
            hsla(217.0 / 360.0, 0.85, 0.56, 0.14)
        } else {
            rgb(0xeff6ff).into()
        };
        let card_border: Hsla = if is_dark {
            rgb(0x27272c).into()
        } else {
            rgb(0xe5e7eb).into()
        };
        let subtle_surface: Hsla = if is_dark {
            rgb(0x141418).into()
        } else {
            rgb(0xf4f6f9).into()
        };
        let chip_bg: Hsla = if is_dark {
            rgb(0x232329).into()
        } else {
            rgb(0xf1f5f9).into()
        };
        let white: Hsla = rgb(0xffffff).into();

        // Responsive column count based on viewport width so cards fill 100% width with no dead margin
        let avail_w = (f32::from(window.viewport_size().width) - 260.0).max(400.0);
        let group_cols = ((avail_w + 8.0) / 180.0).floor().max(1.0) as u16;
        let grid_cols = ((avail_w + 12.0) / 288.0).floor().clamp(2.0, 5.0) as u16;

        let groups = self.sorted_proxy_groups();
        let active_group_name = self
            .selected_group
            .clone()
            .filter(|g| groups.contains(g))
            .or_else(|| groups.first().cloned());

        let search_kw = self.proxy_search_input.read(cx).value().to_lowercase();

        let active_group = active_group_name
            .as_ref()
            .and_then(|name| self.proxies.get(name));

        let mut node_names: Vec<String> = active_group
            .and_then(|g| g.all.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|n| {
                if search_kw.is_empty() {
                    return true;
                }
                if n.to_lowercase().contains(&search_kw) {
                    return true;
                }
                // Also allow searching by resolved country code or Chinese country name
                if let Some(geo) = self.resolve_node_geo(n) {
                    match &geo.region {
                        GeoRegion::Country(cc) => {
                            if cc.to_lowercase().contains(&search_kw) {
                                return true;
                            }
                            if let Some(zh) = flags::country_name_zh(cc) {
                                if zh.to_lowercase().contains(&search_kw) {
                                    return true;
                                }
                            }
                        }
                        GeoRegion::Private => {
                            if "局域网".contains(&search_kw) || "lan".contains(&search_kw) {
                                return true;
                            }
                        }
                    }
                }
                false
            })
            .collect();

        match self.proxy_sort {
            ProxySort::Default => {}
            ProxySort::NameAsc => node_names.sort(),
            ProxySort::LatencyAsc => {
                node_names.sort_by_key(|n| {
                    let d = self
                        .proxy_delays
                        .get(n)
                        .copied()
                        .or_else(|| self.proxies.get(n).and_then(|p| p.latest_delay()));
                    match d {
                        Some(0) | None => u32::MAX,
                        Some(ms) => ms,
                    }
                });
            }
        }

        div()
            .v_flex()
            .size_full()
            .gap_3()
            // 1. Top Search & Segmented Sort Controls
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2p5()
                    .flex_wrap()
                    .child(
                        div().w(px(270.)).child(
                            Input::new(&self.proxy_search_input)
                                .accessibility_id("proxy-search-input")
                                .aria_label("搜索代理节点")
                                .cleanable(true)
                                .small(),
                        ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                // Segmented control track
                                div()
                                    .id("proxy-sort-group")
                                    .accessibility_id("proxy-sort-group")
                                    .role(Role::TabList)
                                    .aria_orientation(Orientation::Horizontal)
                                    .aria_label("节点排序方式")
                                    .h_flex()
                                    .items_center()
                                    .gap(px(2.))
                                    .p(px(3.))
                                    .rounded_lg()
                                    .bg(subtle_surface)
                                    .border_1()
                                    .border_color(card_border)
                                    .children(
                                        [
                                            (ProxySort::Default, "默认顺序"),
                                            (ProxySort::LatencyAsc, "延迟升序"),
                                            (ProxySort::NameAsc, "名称排序"),
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(idx, (sort, lbl))| {
                                            let active = self.proxy_sort == sort;
                                            let sid = SharedString::from(format!("sort-{sort:?}"));
                                            div()
                                                .id(sid.clone())
                                                .accessibility_id(sid)
                                                .role(Role::Tab)
                                                .aria_label(lbl)
                                                .aria_selected(active)
                                                .aria_position_in_set(idx + 1)
                                                .aria_size_of_set(3)
                                                .px_2p5()
                                                .py(px(4.))
                                                .rounded_md()
                                                .cursor_pointer()
                                                .text_xs()
                                                .when(active, |el| {
                                                    el.bg(card_bg)
                                                        .border_1()
                                                        .border_color(card_border)
                                                        .text_color(theme.foreground)
                                                        .font_semibold()
                                                })
                                                .when(!active, |el| {
                                                    el.border_1()
                                                        .border_color(transparent_black())
                                                        .text_color(theme.muted_foreground)
                                                        .hover(|s| s.text_color(theme.foreground))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.proxy_sort = sort;
                                                    cx.notify();
                                                }))
                                                .child(lbl)
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("proxies-refresh")
                                    .accessibility_id("proxies-refresh")
                                    .role(Role::Button)
                                    .aria_label("刷新代理列表")
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2p5()
                                    .py(px(6.))
                                    .rounded_lg()
                                    .bg(card_bg)
                                    .border_1()
                                    .border_color(card_border)
                                    .text_xs()
                                    .font_medium()
                                    .text_color(theme.foreground)
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(card_hover_bg)
                                            .border_color(accent.opacity(0.45))
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_full_refresh();
                                        this.maybe_trigger_geo_resolve(true);
                                        cx.notify();
                                    }))
                                    .child(Icon::new(IconName::RefreshCw).size_3p5())
                                    .child("刷新"),
                            ),
                    ),
            )
            // 2. Group Tabs Strip (polished pills with mini flags for active nodes)
            .child({
                let group_count = groups.len();
                div()
                    .id("proxy-group-grid")
                    .accessibility_id("proxy-group-grid")
                    .role(Role::TabList)
                    .aria_label("策略组列表")
                    .grid()
                    .grid_cols(group_cols)
                    .w_full()
                    .max_h(window.viewport_size().height * 0.34)
                    .overflow_y_scroll()
                    .gap_2()
                    .children(groups.iter().enumerate().map(|(gidx, gname)| {
                        let is_sel = active_group_name.as_deref() == Some(gname.as_str());
                        let now_label = self
                            .proxies
                            .get(gname)
                            .and_then(|g| g.now.clone())
                            .unwrap_or_default();
                        let now_item = self.proxies.get(&now_label);
                        let now_proto = now_item
                            .map(|p| p.proxy_type.as_str())
                            .unwrap_or("");
                        let now_is_group = now_item.is_some_and(|p| p.is_group());
                        let now_geo = self.resolve_node_geo(&now_label);
                        let gname_owned = gname.clone();
                        let tab_label = if now_label.is_empty() {
                            gname.clone()
                        } else {
                            format!("{gname}，当前：{now_label}")
                        };

                        div()
                            .id(SharedString::from(format!("grp-tab-{gname}")))
                            .role(Role::Tab)
                            .aria_label(tab_label)
                            .aria_selected(is_sel)
                            .aria_position_in_set(gidx + 1)
                            .aria_size_of_set(group_count)
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .h(px(46.))
                            .min_w_0()
                            .rounded_lg()
                            .cursor_pointer()
                            .border_1()
                            .text_sm()
                            .when(is_sel, |el| {
                                el.bg(accent)
                                    .border_color(accent)
                                    .text_color(white)
                                    .font_semibold()
                            })
                            .when(!is_sel, |el| {
                                el.bg(card_bg)
                                    .border_color(card_border)
                                    .text_color(theme.foreground)
                                    .font_medium()
                                    .hover(|s| {
                                        s.bg(card_hover_bg)
                                            .border_color(accent.opacity(0.4))
                                    })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_group = Some(gname_owned.clone());
                                cx.notify();
                            }))
                            .child(div().min_w_0().truncate().child(gname.clone()))
                            .when(!now_label.is_empty(), |el| {
                                el.child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .min_w_0()
                                        .gap_1()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_md()
                                        .bg(if is_sel {
                                            white.opacity(0.18)
                                        } else {
                                            chip_bg
                                        })
                                        .child(render_node_flag_badge(
                                            &now_label,
                                            now_proto,
                                            now_is_group,
                                            now_geo,
                                            is_dark,
                                            cx,
                                            true,
                                        ))
                                        .child(
                                            div()
                                                .text_color(if is_sel {
                                                    white.opacity(0.95)
                                                } else {
                                                    theme.muted_foreground
                                                })
                                                .font_normal()
                                                .min_w_0()
                                                .truncate()
                                                .child(now_label),
                                        ),
                                )
                            })
                    }))
            })
            // 3. Active Group Header & Responsive Node Card Grid
            .child(if let Some(group) = active_group {
                let gname = group.name.clone();
                let gtype = group.proxy_type.clone();
                let current_now = group.now.clone().unwrap_or_default();
                let current_now_item = self.proxies.get(&current_now);
                let current_now_proto = current_now_item
                    .map(|p| p.proxy_type.as_str())
                    .unwrap_or("");
                let current_now_is_group = current_now_item.is_some_and(|p| p.is_group());
                let current_now_geo = self.resolve_node_geo(&current_now);
                let can_select = gtype == "Selector" || gtype == "URLTest" || gtype == "Fallback";
                let can_unfix = gtype == "URLTest" || gtype == "Fallback";
                let node_count = node_names.len();
                let current_now_display = if current_now.is_empty() {
                    "-".to_string()
                } else {
                    current_now.clone()
                };
                let group_summary_text = format!(
                    "类型：{gtype}，当前节点：{current_now_display}，共 {node_count} 个节点"
                );

                div()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    // Active Group Summary Bar
                    .child(
                        div()
                            .id("active-group-summary")
                            .accessibility_id("active-group-summary")
                            .role(Role::Region)
                            .aria_label(format!("当前策略组：{gname}"))
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .px_4()
                            .py_3()
                            .rounded_xl()
                            .bg(subtle_surface)
                            .border_1()
                            .border_color(card_border)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .id("active-group-title")
                                            .role(Role::Heading)
                                            .aria_level(2)
                                            .aria_label(gname.clone())
                                            .text_base()
                                            .font_bold()
                                            .text_color(theme.foreground)
                                            .child(gname.clone()),
                                    )
                                    .child(
                                        div()
                                            .id("active-group-meta")
                                            .role(Role::Label)
                                            .aria_value(group_summary_text)
                                            .h_flex()
                                            .items_center()
                                            .flex_wrap()
                                            .gap_2p5()
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(2.))
                                                    .rounded_full()
                                                    .bg(accent.opacity(0.12))
                                                    .border_1()
                                                    .border_color(accent.opacity(0.28))
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(accent)
                                                    .child(gtype.clone()),
                                            )
                                            .child(
                                                div()
                                                    .w(px(1.))
                                                    .h(px(14.))
                                                    .bg(card_border),
                                            )
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .text_sm()
                                                    .child(
                                                        div()
                                                            .text_color(theme.muted_foreground)
                                                            .child("当前"),
                                                    )
                                                    .when(!current_now.is_empty(), |el| {
                                                        el.child(render_node_flag_badge(
                                                            &current_now,
                                                            current_now_proto,
                                                            current_now_is_group,
                                                            current_now_geo,
                                                            is_dark,
                                                            cx,
                                                            true,
                                                        ))
                                                    })
                                                    .child(
                                                        div()
                                                            .font_semibold()
                                                            .text_color(theme.foreground)
                                                            .child(current_now_display),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(theme.muted_foreground)
                                                    .child(format!("·  {node_count} 个节点")),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .when(can_unfix, |el| {
                                        let g_unfix = gname.clone();
                                        el.child(
                                            div()
                                                .id("unfix-group")
                                                .accessibility_id("unfix-group")
                                                .role(Role::Button)
                                                .aria_label("恢复自动选择")
                                                .px_2p5()
                                                .py_1()
                                                .rounded_lg()
                                                .bg(card_bg)
                                                .border_1()
                                                .border_color(card_border)
                                                .text_sm()
                                                .font_medium()
                                                .text_color(theme.foreground)
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(card_hover_bg)
                                                        .border_color(accent.opacity(0.45))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.unfix_proxy_group(g_unfix.clone());
                                                    cx.notify();
                                                }))
                                                .child("恢复自动"),
                                        )
                                    })
                                    .child({
                                        let g_test = gname.clone();
                                        div()
                                            .id("test-group-delay")
                                            .accessibility_id("test-group-delay")
                                            .role(Role::Button)
                                            .aria_label(format!("全组测速：{gname}"))
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .px_3()
                                            .py_1()
                                            .rounded_lg()
                                            .bg(accent)
                                            .text_color(white)
                                            .text_sm()
                                            .font_semibold()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(accent_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.test_group_delay(g_test.clone());
                                                cx.notify();
                                            }))
                                            .child(Icon::new(IconName::Zap).size_3p5())
                                            .child("全组测速")
                                    }),
                            ),
                    )
                    // Responsive Full-Width Node Cards Grid
                    .child(
                        div()
                            .id("proxies-grid-scroll")
                            .flex_1()
                            .min_h_0()
                            .pr_2()
                            .overflow_y_scrollbar()
                            .child(
                                div()
                                    .id("proxy-nodes-list")
                                    .accessibility_id("proxy-nodes-list")
                                    .role(Role::List)
                                    .aria_label(format!("{gname} 节点列表，共 {node_count} 个"))
                                    .grid()
                                    .grid_cols(grid_cols)
                                    .gap_3()
                                    .w_full()
                                    .pb_2()
                                    .children(node_names.into_iter().enumerate().map(|(i, node)| {
                                        let is_current = node == current_now;
                                        let item = self.proxies.get(&node);
                                        let raw_proto = item
                                            .map(|p| p.proxy_type.as_str())
                                            .unwrap_or("Proxy");
                                        let proto_label = short_protocol_label(raw_proto);
                                        let is_group = item.is_some_and(|p| p.is_group());
                                        let udp = item.is_some_and(|p| p.udp);
                                        let geo = self.resolve_node_geo(&node);
                                        let region_label =
                                            region_short_label(&node, raw_proto, geo);
                                        let delay = self
                                            .proxy_delays
                                            .get(&node)
                                            .copied()
                                            .or_else(|| item.and_then(|p| p.latest_delay()));
                                        let d_color = delay_color(delay, cx);
                                        let d_text = delay_text(delay);
                                        let has_delay = delay.is_some();
                                        let g_click = gname.clone();
                                        let n_click = node.clone();
                                        let n_test = node.clone();
                                        let mut node_desc_parts = vec![proto_label.clone()];
                                        if udp {
                                            node_desc_parts.push("UDP".to_string());
                                        }
                                        if let Some(ref reg) = region_label {
                                            node_desc_parts.push(reg.clone());
                                        }
                                        node_desc_parts.push(d_text.clone());
                                        if is_current {
                                            node_desc_parts.push("当前已选".to_string());
                                        }
                                        let node_a11y_label =
                                            format!("{node}，{}", node_desc_parts.join("，"));

                                        div()
                                            .id(SharedString::from(format!("node-{i}-{node}")))
                                            .role(if can_select {
                                                Role::ListItem
                                            } else {
                                                Role::Group
                                            })
                                            .aria_label(node_a11y_label)
                                            .aria_position_in_set(i + 1)
                                            .aria_size_of_set(node_count)
                                            .when(can_select, |el| el.aria_selected(is_current))
                                            .relative()
                                            .v_flex()
                                            .justify_between()
                                            .gap_3()
                                            .min_w_0()
                                            .min_h(px(106.))
                                            .px_4()
                                            .py_4()
                                            .rounded_xl()
                                            .border_1()
                                            .overflow_hidden()
                                            .cursor_pointer()
                                            .when(is_current, |el| {
                                                el.bg(card_selected_bg)
                                                    .border_color(accent.opacity(0.75))
                                            })
                                            .when(!is_current, |el| {
                                                el.bg(card_bg)
                                                    .border_color(card_border)
                                                    .hover(|s| {
                                                        s.bg(card_hover_bg)
                                                            .border_color(accent.opacity(0.45))
                                                    })
                                            })
                                            .when(can_select, |el| {
                                                el.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.select_proxy(
                                                        g_click.clone(),
                                                        n_click.clone(),
                                                    );
                                                    cx.notify();
                                                }))
                                            })
                                            // Sleek left accent bar for the active node
                                            .when(is_current, |el| {
                                                el.child(
                                                    div()
                                                        .absolute()
                                                        .left_0()
                                                        .top_2p5()
                                                        .bottom_2p5()
                                                        .w(px(3.))
                                                        .rounded_r_full()
                                                        .bg(accent),
                                                )
                                            })
                                            // Card Top Row: Flag + Node Name + Selected Check Circle
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(render_node_flag_badge(
                                                                &node,
                                                                raw_proto,
                                                                is_group,
                                                                geo,
                                                                is_dark,
                                                                cx,
                                                                false,
                                                            ))
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .text_size(px(17.))
                                                                    .font_semibold()
                                                                    .truncate()
                                                                    .text_color(if is_current {
                                                                        accent
                                                                    } else {
                                                                        theme.foreground
                                                                    })
                                                                    .child(node.clone()),
                                                            ),
                                                    )
                                                    .when(is_current, |el| {
                                                        el.child(
                                                            div()
                                                                .h_flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .flex_shrink_0()
                                                                .size(px(18.))
                                                                .rounded_full()
                                                                .bg(accent)
                                                                .child(
                                                                    Icon::new(IconName::Check)
                                                                        .size(px(11.))
                                                                        .text_color(white),
                                                                ),
                                                        )
                                                    }),
                                            )
                                            // Card Bottom Row: Protocol / UDP / Region | Latency Pill
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .overflow_hidden()
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .px_1p5()
                                                                    .py(px(1.5))
                                                                    .rounded(px(5.))
                                                                    .bg(if is_current {
                                                                        accent.opacity(0.12)
                                                                    } else {
                                                                        chip_bg
                                                                    })
                                                                    .text_sm()
                                                                    .font_medium()
                                                                    .text_color(if is_current {
                                                                        accent.opacity(0.9)
                                                                    } else {
                                                                        theme.muted_foreground
                                                                    })
                                                                    .child(proto_label),
                                                            )
                                                            .when(udp, |el| {
                                                                el.child(
                                                                    div()
                                                                        .flex_shrink_0()
                                                                        .px_1()
                                                                        .py(px(1.5))
                                                                        .rounded(px(5.))
                                                                        .bg(theme.info.opacity(0.12))
                                                                        .text_sm()
                                                                        .font_semibold()
                                                                        .text_color(theme.info)
                                                                        .child("UDP"),
                                                                )
                                                            })
                                                            .when_some(region_label, |el, lbl| {
                                                                el.child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .truncate()
                                                                        .text_sm()
                                                                        .text_color(
                                                                            theme.muted_foreground,
                                                                        )
                                                                        .child(lbl),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "delay-{i}-{node}"
                                                            )))
                                                            .role(Role::Button)
                                                            .aria_label(format!(
                                                                "测速 {node}，当前 {d_text}"
                                                            ))
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_1()
                                                            .flex_shrink_0()
                                                            .px_2()
                                                            .py(px(2.))
                                                            .rounded_full()
                                                            .bg(d_color.opacity(0.12))
                                                            .border_1()
                                                            .border_color(d_color.opacity(0.24))
                                                            .text_sm()
                                                            .font_semibold()
                                                            .text_color(d_color)
                                                            .cursor_pointer()
                                                            .hover(|s| {
                                                                s.bg(d_color.opacity(0.22))
                                                                    .border_color(
                                                                        d_color.opacity(0.45),
                                                                    )
                                                            })
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.test_single_proxy_delay(
                                                                        n_test.clone(),
                                                                    );
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .when(has_delay, |el| {
                                                                el.child(
                                                                    div()
                                                                        .size(px(5.5))
                                                                        .rounded_full()
                                                                        .bg(d_color),
                                                                )
                                                            })
                                                            .child(d_text),
                                                    ),
                                            )
                                    })),
                            ),
                    )
                    .into_any_element()
            } else {
                let empty_msg = "暂无策略组数据，请确认 Mihomo 服务已运行且外部控制器连接正常。";
                card(cx)
                    .id("proxies-empty")
                    .accessibility_id("proxies-empty")
                    .role(Role::Status)
                    .aria_label(empty_msg)
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .h(px(180.))
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(empty_msg)
                    .into_any_element()
            })
    }
}

fn short_protocol_label(proto: &str) -> String {
    match proto {
        "Shadowsocks" => "SS".to_string(),
        "ShadowsocksR" => "SSR".to_string(),
        "Http" => "HTTP".to_string(),
        "Socks5" => "SOCKS5".to_string(),
        "WireGuard" => "WG".to_string(),
        "Direct" => "Direct".to_string(),
        "Reject" => "Reject".to_string(),
        other => other.to_string(),
    }
}

fn region_short_label(node_name: &str, proto: &str, geo: Option<&NodeGeoInfo>) -> Option<String> {
    if proto.eq_ignore_ascii_case("Direct") || node_name.eq_ignore_ascii_case("DIRECT") {
        return Some("直连".to_string());
    }
    if proto.eq_ignore_ascii_case("Reject")
        || node_name.eq_ignore_ascii_case("REJECT")
        || node_name.eq_ignore_ascii_case("REJECT-DROP")
    {
        return Some("拦截".to_string());
    }
    match geo.map(|g| &g.region) {
        Some(GeoRegion::Country(cc)) => {
            Some(flags::country_name_zh(cc).unwrap_or(cc.as_str()).to_string())
        }
        Some(GeoRegion::Private) => Some("局域网".to_string()),
        None => None,
    }
}

fn render_node_flag_badge(
    node_name: &str,
    proto: &str,
    is_group: bool,
    geo: Option<&NodeGeoInfo>,
    is_dark: bool,
    cx: &App,
    compact: bool,
) -> AnyElement {
    let theme = cx.theme();
    let (w, h, rad) = if compact {
        (px(16.), px(12.), px(2.5))
    } else {
        (px(24.), px(17.), px(3.5))
    };
    let flag_border: Hsla = if is_dark {
        hsla(0.0, 0.0, 1.0, 0.16)
    } else {
        hsla(0.0, 0.0, 0.0, 0.12)
    };

    // 1. Built-in DIRECT / REJECT special nodes
    if proto.eq_ignore_ascii_case("Direct") || node_name.eq_ignore_ascii_case("DIRECT") {
        return div()
            .h_flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(w)
            .h(h)
            .rounded(rad)
            .bg(theme.success.opacity(0.16))
            .border_1()
            .border_color(theme.success.opacity(0.32))
            .child(
                Icon::new(IconName::ArrowRight)
                    .size(if compact { px(9.) } else { px(12.) })
                    .text_color(theme.success),
            )
            .into_any_element();
    }
    if proto.eq_ignore_ascii_case("Reject")
        || node_name.eq_ignore_ascii_case("REJECT")
        || node_name.eq_ignore_ascii_case("REJECT-DROP")
    {
        return div()
            .h_flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(w)
            .h(h)
            .rounded(rad)
            .bg(theme.danger.opacity(0.16))
            .border_1()
            .border_color(theme.danger.opacity(0.32))
            .child(
                Icon::new(IconName::X)
                    .size(if compact { px(9.) } else { px(12.) })
                    .text_color(theme.danger),
            )
            .into_any_element();
    }

    // 2. GeoIP-resolved Country Flag or Private LAN badge
    if let Some(info) = geo {
        match &info.region {
            GeoRegion::Country(cc) => {
                if let Some(flag_img) = flags::flag_image(cc) {
                    return div()
                        .flex_shrink_0()
                        .w(w)
                        .h(h)
                        .rounded(rad)
                        .overflow_hidden()
                        .border_1()
                        .border_color(flag_border)
                        .child(img(flag_img).size_full().object_fit(ObjectFit::Cover))
                        .into_any_element();
                }
                return div()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .w(w)
                    .h(h)
                    .rounded(rad)
                    .bg(theme.info.opacity(0.15))
                    .border_1()
                    .border_color(theme.info.opacity(0.35))
                    .text_size(if compact { px(8.) } else { px(9.5) })
                    .font_bold()
                    .text_color(theme.info)
                    .child(cc.clone())
                    .into_any_element();
            }
            GeoRegion::Private => {
                return div()
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .w(w)
                    .h(h)
                    .rounded(rad)
                    .bg(theme.info.opacity(0.14))
                    .border_1()
                    .border_color(theme.info.opacity(0.3))
                    .child(
                        Icon::new(IconName::Network)
                            .size(if compact { px(9.) } else { px(12.) })
                            .text_color(theme.info),
                    )
                    .into_any_element();
            }
        }
    }

    // 3. Nested strategy group or unresolved fallback
    let icon = if is_group {
        IconName::GitBranch
    } else {
        IconName::Globe
    };
    div()
        .h_flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .w(w)
        .h(h)
        .rounded(rad)
        .bg(theme.muted)
        .border_1()
        .border_color(flag_border)
        .child(
            Icon::new(icon)
                .size(if compact { px(9.) } else { px(12.) })
                .text_color(theme.muted_foreground),
        )
        .into_any_element()
}

fn stat_cell(id: &'static str, label: &str, value: String, color: Hsla, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    div()
        .id(id)
        .accessibility_id(id)
        .role(Role::Label)
        .aria_value(format!("{label}: {value}"))
        .v_flex()
        .gap_0p5()
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
        .child(div().text_base().font_bold().text_color(color).child(value))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrafficChartSample {
    time_label: SharedString,
    down: u64,
    up: u64,
}

fn format_timestamp_hms(ts: i64) -> SharedString {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "--:--:--".to_string())
        .into()
}

fn build_traffic_chart_samples(
    history: &[TrafficPoint],
    window_len: usize,
    now_ts: i64,
) -> Vec<TrafficChartSample> {
    let window_len = window_len.max(2);
    let slice = if history.len() > window_len {
        &history[history.len() - window_len..]
    } else {
        history
    };
    let offset = window_len.saturating_sub(slice.len());
    let first_ts = slice
        .first()
        .map(|p| p.timestamp)
        .filter(|&ts| ts > 0)
        .unwrap_or_else(|| now_ts - slice.len().saturating_sub(1) as i64);

    (0..window_len)
        .map(|idx| {
            if idx >= offset {
                let rel = idx - offset;
                let pt = slice[rel];
                let ts = if pt.timestamp > 0 {
                    pt.timestamp
                } else {
                    first_ts + rel as i64
                };
                TrafficChartSample {
                    time_label: format_timestamp_hms(ts),
                    down: pt.down,
                    up: pt.up,
                }
            } else {
                let ts = if slice.is_empty() {
                    now_ts - (window_len - 1 - idx) as i64
                } else {
                    first_ts - (offset - idx) as i64
                };
                TrafficChartSample {
                    time_label: format_timestamp_hms(ts),
                    down: 0,
                    up: 0,
                }
            }
        })
        .collect()
}

fn nice_speed_ceiling(raw_max: u64) -> u64 {
    const MIN_CEILING: u64 = 1024;
    if raw_max == 0 {
        return MIN_CEILING;
    }
    let target = ((raw_max as f64) * 1.12).ceil() as u64;
    if target <= MIN_CEILING {
        return MIN_CEILING;
    }
    const STEPS: [u64; 17] = [
        1, 2, 4, 5, 8, 10, 20, 40, 50, 80, 100, 200, 250, 400, 500, 800, 1024,
    ];
    let mut unit: u64 = 1024;
    for _ in 0..5 {
        for &step in &STEPS {
            if let Some(candidate) = unit.checked_mul(step) {
                if candidate >= target {
                    return candidate;
                }
            }
        }
        match unit.checked_mul(1024) {
            Some(next) => unit = next,
            None => break,
        }
    }
    target
}

fn format_speed_axis(bytes_per_sec: u64) -> SharedString {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes_per_sec as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes_per_sec} B/s").into()
    } else if (val - val.round()).abs() < 0.01 {
        format!("{:.0} {}/s", val.round(), UNITS[idx]).into()
    } else if (val * 10.0 - (val * 10.0).round()).abs() < 0.05 {
        format!("{val:.1} {}/s", UNITS[idx]).into()
    } else {
        format!("{val:.2} {}/s", UNITS[idx]).into()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TrafficPoint, build_traffic_chart_samples, format_speed_axis, format_timestamp_hms,
        nice_speed_ceiling,
    };

    #[test]
    fn nice_speed_ceiling_keeps_clean_binary_bounds() {
        assert_eq!(nice_speed_ceiling(0), 1024);
        assert_eq!(nice_speed_ceiling(886), 1024);
        assert_eq!(nice_speed_ceiling(950), 2048);
        assert_eq!(nice_speed_ceiling(450 * 1024), 800 * 1024);
        assert_eq!(nice_speed_ceiling(1024 * 1024), 2 * 1024 * 1024);
    }

    #[test]
    fn format_speed_axis_trims_redundant_zeros() {
        assert_eq!(format_speed_axis(0).as_ref(), "0 B/s");
        assert_eq!(format_speed_axis(512).as_ref(), "512 B/s");
        assert_eq!(format_speed_axis(1024).as_ref(), "1 KB/s");
        assert_eq!(format_speed_axis(2560).as_ref(), "2.5 KB/s");
        assert_eq!(format_speed_axis(2 * 1024 * 1024).as_ref(), "2 MB/s");
    }

    #[test]
    fn build_traffic_chart_samples_right_aligns_history_with_timestamps() {
        let history = vec![
            TrafficPoint {
                up: 100,
                down: 200,
                timestamp: 1_700_000_010,
            },
            TrafficPoint {
                up: 300,
                down: 400,
                timestamp: 1_700_000_011,
            },
        ];
        let samples = build_traffic_chart_samples(&history, 5, 1_700_000_011);
        assert_eq!(samples.len(), 5);
        assert_eq!(samples[0].down, 0);
        assert_eq!(samples[2].down, 0);
        assert_eq!(samples[3].down, 200);
        assert_eq!(samples[3].up, 100);
        assert_eq!(samples[4].down, 400);
        assert_eq!(samples[4].up, 300);
        assert_eq!(samples[0].time_label, format_timestamp_hms(1_700_000_007));
        assert_eq!(samples[4].time_label, format_timestamp_hms(1_700_000_011));
    }

    #[test]
    fn build_traffic_chart_samples_handles_empty_history() {
        let samples = build_traffic_chart_samples(&[], 4, 1_700_000_010);
        assert_eq!(samples.len(), 4);
        assert!(samples.iter().all(|s| s.down == 0 && s.up == 0));
        assert_eq!(samples[0].time_label, format_timestamp_hms(1_700_000_007));
        assert_eq!(samples[3].time_label, format_timestamp_hms(1_700_000_010));
    }
}
