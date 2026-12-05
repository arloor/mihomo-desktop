pub mod app;
pub mod flags;
pub mod pages_connections_cores;
pub mod pages_dashboard;
pub mod pages_profiles_providers;
pub mod pages_tools_settings;

pub use app::MihomoApp;

use gpui_kit::base::SelectableText;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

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
    DownloadDesc,
    UploadDesc,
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
