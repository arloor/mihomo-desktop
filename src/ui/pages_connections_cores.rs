use crate::config::{format_bytes, format_speed};
use crate::system::core_manager::short_variant_name;
use crate::ui::app::MihomoApp;
use crate::ui::{
    ConnSort, a11y_card, a11y_pill_badge, a11y_status_badge, card, pill_badge, section_header,
    section_title, sort_connections,
};

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl MihomoApp {
    pub fn render_connections_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let search = self.conn_search_input.read(cx).value().to_lowercase();
        let all_conns = self.connections.connections.as_deref().unwrap_or(&[]);

        let mut list: Vec<_> = all_conns
            .iter()
            .filter(|c| {
                if search.is_empty() {
                    return true;
                }
                c.metadata.display_host().to_lowercase().contains(&search)
                    || c.metadata.process.to_lowercase().contains(&search)
                    || c.rule.to_lowercase().contains(&search)
                    || c.rule_payload.to_lowercase().contains(&search)
                    || c.chains
                        .iter()
                        .any(|ch| ch.to_lowercase().contains(&search))
            })
            .map(|conn| {
                (
                    conn,
                    chrono::DateTime::parse_from_rfc3339(&conn.start).ok(),
                    self.conn_speeds.speed(&conn.id),
                )
            })
            .collect();

        sort_connections(&mut list, self.conn_sort);

        let shown_count = list.len().min(150);

        div()
            .v_flex()
            .size_full()
            .gap_3()
            // Summary & Controls Bar
            .child({
                let down_total = format_bytes(self.connections.download_total);
                let up_total = format_bytes(self.connections.upload_total);
                a11y_card("connections-summary-card", "连接概览", cx)
                    .py_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .child(a11y_status_badge(
                                "conn-active-count",
                                format!("活跃连接 {}", all_conns.len()),
                                theme.primary,
                            ))
                            .child(
                                div()
                                    .id("conn-total-down")
                                    .accessibility_id("conn-total-down")
                                    .role(Role::Label)
                                    .aria_value(format!("累计下载: {down_total}"))
                                    .text_xs()
                                    .text_color(theme.success)
                                    .font_semibold()
                                    .child(format!("↓ {down_total}")),
                            )
                            .child(
                                div()
                                    .id("conn-total-up")
                                    .accessibility_id("conn-total-up")
                                    .role(Role::Label)
                                    .aria_value(format!("累计上传: {up_total}"))
                                    .text_xs()
                                    .text_color(theme.info)
                                    .font_semibold()
                                    .child(format!("↑ {up_total}")),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("conn-pause")
                                    .accessibility_id("conn-pause")
                                    .toggled(self.connections_paused)
                                    .xsmall()
                                    .icon(if self.connections_paused {
                                        IconName::Play
                                    } else {
                                        IconName::Pause
                                    })
                                    .label(if self.connections_paused {
                                        "继续刷新"
                                    } else {
                                        "暂停刷新"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.connections_paused = !this.connections_paused;
                                        if !this.connections_paused {
                                            this.trigger_connections_refresh();
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("conn-close-all")
                                    .accessibility_id("conn-close-all")
                                    .danger()
                                    .xsmall()
                                    .icon(IconName::Trash)
                                    .label("断开全部")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_all_connections();
                                        cx.notify();
                                    })),
                            ),
                    )
            })
            // Search & Sort Bar
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(260.)).child(
                            Input::new(&self.conn_search_input)
                                .accessibility_id("conn-search-input")
                                .aria_label("搜索活跃连接")
                                .cleanable(true)
                                .small(),
                        ),
                    )
                    .child(
                        div()
                            .id("conn-sort-group")
                            .accessibility_id("conn-sort-group")
                            .role(Role::Group)
                            .aria_label("连接排序方式")
                            .h_flex()
                            .flex_wrap()
                            .gap_1p5()
                            .children(
                                [
                                    (ConnSort::Newest, "最新优先"),
                                    (ConnSort::DownloadSpeedDesc, "下载速度"),
                                    (ConnSort::UploadSpeedDesc, "上传速度"),
                                    (ConnSort::DownloadDesc, "下载总量"),
                                    (ConnSort::UploadDesc, "上传总量"),
                                ]
                                .into_iter()
                                .map(|(s, lbl)| {
                                    let active = self.conn_sort == s;
                                    let sid = SharedString::from(format!("csort-{s:?}"));
                                    let mut b = Button::new(sid.clone())
                                        .accessibility_id(sid)
                                        .toggled(active)
                                        .xsmall()
                                        .label(lbl)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.conn_sort = s;
                                            cx.notify();
                                        }));
                                    if active {
                                        b = b.primary();
                                    }
                                    b
                                }),
                            ),
                    ),
            )
            // Connections List
            .child(
                div()
                    .id("connections-scroll")
                    .flex_1()
                    .min_h_0()
                    .pr_2()
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .id("connections-list")
                            .accessibility_id("connections-list")
                            .role(Role::List)
                            .aria_label(format!("活跃连接列表，当前显示 {shown_count} 条"))
                            .v_flex()
                            .gap_1p5()
                            .when(list.is_empty(), |el| {
                                let empty_msg = "当前没有匹配的活跃连接";
                                el.child(
                                    card(cx)
                                        .id("connections-empty")
                                        .role(Role::Status)
                                        .aria_label(empty_msg)
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(empty_msg),
                                )
                            })
                            .children(list.into_iter().take(shown_count).enumerate().map(
                                |(idx, (conn, start, speed))| {
                                    let started = start.map_or_else(
                                        || "时间未知".to_string(),
                                        |time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S 建立").to_string(),
                                    );
                                    let cid = conn.id.clone();
                                    let host = conn.metadata.display_host();
                                    let net = conn.metadata.network.to_uppercase();
                                    let net_color = if net == "UDP" {
                                        theme.warning
                                    } else {
                                        theme.info
                                    };
                                    let chain = conn
                                        .chains
                                        .iter()
                                        .rev()
                                        .cloned()
                                        .collect::<Vec<_>>()
                                        .join(" → ");
                                    let rule_str = if conn.rule_payload.is_empty() {
                                        conn.rule.clone()
                                    } else {
                                        format!("{} ({})", conn.rule, conn.rule_payload)
                                    };
                                    let detail_text = format!(
                                        "{started}  ·  链路: {}  ·  规则: {}  ·  来源: {}:{}",
                                        chain,
                                        rule_str,
                                        conn.metadata.source_ip,
                                        conn.metadata.source_port
                                    );
                                    let down_str = format_bytes(conn.download);
                                    let up_str = format_bytes(conn.upload);
                                    let down_speed_str = format_speed(speed.download);
                                    let up_speed_str = format_speed(speed.upload);
                                    let row_label = format!(
                                        "{net} {host}{}，链路 {chain}，下载速度 {down_speed_str}，上传速度 {up_speed_str}，下载 {down_str}，上传 {up_str}",
                                        if conn.metadata.process.is_empty() {
                                            String::new()
                                        } else {
                                            format!("，进程 {}", conn.metadata.process)
                                        }
                                    );

                                    div()
                                        .id(SharedString::from(format!("conn-row-{cid}")))
                                        .role(Role::ListItem)
                                        .aria_label(row_label)
                                        .aria_position_in_set(idx + 1)
                                        .aria_size_of_set(shown_count)
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .px_3()
                                        .py_2()
                                        .rounded_md()
                                        .bg(theme.secondary.opacity(0.4))
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(
                                            div()
                                                .v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(pill_badge(net, net_color))
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_semibold()
                                                                .overflow_hidden()
                                                                .whitespace_nowrap()
                                                                .child(SelectableText::new(
                                                                    SharedString::from(format!("conn-host-{cid}")),
                                                                    host.clone(),
                                                                )),
                                                        )
                                                        .when(!conn.metadata.process.is_empty(), |el| {
                                                            el.child(pill_badge(
                                                                conn.metadata.process.clone(),
                                                                theme.muted_foreground,
                                                            ))
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .id("conn-detail-label")
                                                        .role(Role::Label)
                                                        .aria_value(detail_text.clone())
                                                        .text_size(px(13.))
                                                        .text_color(theme.muted_foreground)
                                                        .whitespace_normal()
                                                        .child(SelectableText::new(
                                                            SharedString::from(format!("conn-detail-{cid}")),
                                                            detail_text,
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .gap_3()
                                                .flex_shrink_0()
                                                .child(
                                                    div()
                                                        .v_flex()
                                                        .items_end()
                                                        .min_w(px(92.))
                                                        .text_xs()
                                                        .child(
                                                            div()
                                                                .text_color(if speed.download > 0 {
                                                                    theme.success
                                                                } else {
                                                                    theme.muted_foreground
                                                                })
                                                                .when(speed.download > 0, |el| {
                                                                    el.font_semibold()
                                                                })
                                                                .child(format!("↓ {down_speed_str}")),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_color(if speed.upload > 0 {
                                                                    theme.info
                                                                } else {
                                                                    theme.muted_foreground
                                                                })
                                                                .when(speed.upload > 0, |el| {
                                                                    el.font_semibold()
                                                                })
                                                                .child(format!("↑ {up_speed_str}")),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .v_flex()
                                                        .items_end()
                                                        .min_w(px(72.))
                                                        .text_xs()
                                                        .child(
                                                            div()
                                                                .text_color(theme.success)
                                                                .when(
                                                                    self.conn_sort
                                                                        == ConnSort::DownloadDesc,
                                                                    |el| el.font_semibold(),
                                                                )
                                                                .child(format!("↓ {down_str}")),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_color(theme.info)
                                                                .when(
                                                                    self.conn_sort
                                                                        == ConnSort::UploadDesc,
                                                                    |el| el.font_semibold(),
                                                                )
                                                                .child(format!("↑ {up_str}")),
                                                        ),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "close-conn-{cid}"
                                                    )))
                                                    .accessibility_label(format!(
                                                        "断开连接 {host}"
                                                    ))
                                                    .tooltip("断开连接")
                                                    .ghost()
                                                    .xsmall()
                                                    .icon(IconName::X)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.close_connection(cid.clone());
                                                        cx.notify();
                                                    })),
                                                ),
                                        )
                                },
                            )),
                    ),
            )
    }

    pub fn render_cores_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let current_ver = self
            .version
            .as_ref()
            .map(|v| v.version.clone())
            .unwrap_or_else(|| "未知（服务未连接）".to_string());

        div()
            .id("cores-scroll")
            .v_flex()
            .size_full()
            .gap_4()
            .pr_2()
            .overflow_y_scrollbar()
            // Current Service Core Card
            .child({
                let target_info = format!(
                    "目标路径: {}  ·  服务名: {} ({})",
                    self.settings.core_binary_path,
                    self.settings.service_name,
                    self.service_status.state.label()
                );
                a11y_card("cores-current-card", "当前 Windows 服务核心", cx)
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
                                    .child(Icon::new(IconName::Cpu).size_5().text_color(theme.primary))
                                    .child(
                                        div()
                                            .id("cores-current-title")
                                            .role(Role::Heading)
                                            .aria_level(2)
                                            .aria_label("当前 Windows 服务核心")
                                            .text_base()
                                            .font_bold()
                                            .child("当前 Windows 服务核心"),
                                    )
                                    .child(a11y_pill_badge(
                                        "cores-current-ver",
                                        current_ver,
                                        theme.info,
                                    )),
                            )
                            .child(
                                div()
                                    .id("cores-target-info")
                                    .role(Role::Label)
                                    .aria_value(target_info.clone())
                                    .text_size(px(13.))
                                    .text_color(theme.muted_foreground)
                                    .child(SelectableText::new("core-target-path", target_info)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("core-svc-restart")
                                    .accessibility_id("core-svc-restart")
                                    .small()
                                    .icon(IconName::RotateCw)
                                    .label("重启服务")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.restart_windows_service();
                                        cx.notify();
                                    })),
                            ),
                    )
            })
            // Local Downloaded Cores
            .child({
                let local_count = self.local_cores.len();
                a11y_card("cores-local-card", "本地已下载核心", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_header(
                        format!("本地已下载核心 ({local_count})"),
                        "切换核心会重启服务。",
                        cx,
                    ))
                    .when(self.local_cores.is_empty(), |el| {
                        let msg = "尚未下载本地核心，请从下方 GitHub Release 列表中选择版本下载。";
                        el.child(
                            div()
                                .id("cores-local-empty")
                                .role(Role::Status)
                                .aria_label(msg)
                                .text_size(px(13.))
                                .text_color(theme.muted_foreground)
                                .child(msg),
                        )
                    })
                    .when(!self.local_cores.is_empty(), |el| {
                        el.child(
                            div()
                                .id("cores-local-list")
                                .accessibility_id("cores-local-list")
                                .role(Role::List)
                                .aria_label(format!("本地已下载核心列表，共 {local_count} 个"))
                                .v_flex()
                                .gap_2()
                                .children(self.local_cores.iter().enumerate().map(|(idx, core)| {
                                    let c_activate = core.clone();
                                    let tag_del = core.tag.clone();
                                    let detail = format!(
                                        "{}  ·  {}",
                                        format_bytes(core.size_bytes),
                                        core.exe_path.display()
                                    );
                                    div()
                                        .id(SharedString::from(format!("local-core-{}", core.tag)))
                                        .role(Role::ListItem)
                                        .aria_label(format!("{}，{detail}", core.tag))
                                        .aria_position_in_set(idx + 1)
                                        .aria_size_of_set(local_count)
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .px_3()
                                        .py_2()
                                        .rounded_md()
                                        .bg(theme.background.opacity(0.6))
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(
                                            div()
                                                .v_flex()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_semibold()
                                                        .child(core.tag.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(13.))
                                                        .text_color(theme.muted_foreground)
                                                        .child(detail),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .h_flex()
                                                .gap_1p5()
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "use-core-{}",
                                                        core.tag
                                                    )))
                                                    .accessibility_label(format!(
                                                        "切换为核心 {}",
                                                        core.tag
                                                    ))
                                                    .primary()
                                                    .xsmall()
                                                    .icon(IconName::Check)
                                                    .label("切换为此核心")
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.activate_local_core(c_activate.clone());
                                                        cx.notify();
                                                    })),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "del-core-{}",
                                                        core.tag
                                                    )))
                                                    .accessibility_label(format!(
                                                        "删除本地核心 {}",
                                                        core.tag
                                                    ))
                                                    .tooltip("删除本地核心")
                                                    .danger()
                                                    .xsmall()
                                                    .icon(IconName::Trash)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.delete_local_core(&tag_del);
                                                        cx.notify();
                                                    })),
                                                ),
                                        )
                                })),
                        )
                    })
            })
            // GitHub Releases Card
            .child({
                let release_count = self.github_releases.len();
                a11y_card("cores-releases-card", "可下载版本", cx)
                    .v_flex()
                    .gap_3()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(section_title("可下载版本", cx))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        Switch::new("gh-prerelease")
                                            .checked(self.settings.include_prerelease)
                                            .label("包含 Alpha/预发布")
                                            .on_change(cx.listener(|this, checked, _, cx| {
                                                this.settings.include_prerelease = *checked;
                                                let _ = crate::config::save_settings(&this.settings);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Switch::new("gh-use-proxy")
                                            .checked(self.settings.use_proxy_for_github)
                                            .label("走本地代理")
                                            .on_change(cx.listener(|this, checked, _, cx| {
                                                this.settings.use_proxy_for_github = *checked;
                                                let _ = crate::config::save_settings(&this.settings);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("fetch-gh-releases")
                                            .accessibility_id("fetch-gh-releases")
                                            .primary()
                                            .small()
                                            .icon(IconName::CloudDownload)
                                            .label("拉取 Release 列表")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.fetch_github_releases();
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .when(self.github_releases.is_empty(), |el| {
                        el.child(
                            div()
                                .id("cores-releases-empty")
                                .role(Role::Status)
                                .aria_label("暂无版本列表")
                                .py_4()
                                .text_size(px(13.))
                                .text_color(theme.muted_foreground)
                                .child("暂无版本列表"),
                        )
                    })
                    .when(!self.github_releases.is_empty(), |el| {
                        el.child(
                            div()
                                .id("cores-releases-list")
                                .accessibility_id("cores-releases-list")
                                .role(Role::List)
                                .aria_label(format!("可下载版本列表，共 {release_count} 个"))
                                .v_flex()
                                .gap_2()
                                .children(self.github_releases.iter().enumerate().map(|(ridx, rel)| {
                                    let tag = rel.tag_name.clone();
                                    let tag_toggle = rel.tag_name.clone();
                                    let expanded =
                                        self.expanded_release_tag.as_deref() == Some(tag.as_str());
                                    let win_assets = rel.windows_assets();
                                    let pub_date = rel
                                        .published_at
                                        .split('T')
                                        .next()
                                        .unwrap_or(&rel.published_at)
                                        .to_string();
                                    let header_label = format!(
                                        "{}{}，发布于 {pub_date}，{} 个 Windows 构建",
                                        tag,
                                        if rel.prerelease { "（预发布）" } else { "" },
                                        win_assets.len()
                                    );

                                    div()
                                        .id(SharedString::from(format!("rel-item-{tag}")))
                                        .role(Role::ListItem)
                                        .aria_label(tag.clone())
                                        .aria_position_in_set(ridx + 1)
                                        .aria_size_of_set(release_count)
                                        .v_flex()
                                        .gap_2()
                                        .p_3()
                                        .rounded_md()
                                        .bg(theme.background.opacity(0.6))
                                        .border_1()
                                        .border_color(if expanded {
                                            theme.primary
                                        } else {
                                            theme.border
                                        })
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("rel-hdr-{tag}")))
                                                .role(Role::Button)
                                                .aria_expanded(expanded)
                                                .aria_label(header_label)
                                                .h_flex()
                                                .items_center()
                                                .justify_between()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if this.expanded_release_tag.as_deref()
                                                        == Some(tag_toggle.as_str())
                                                    {
                                                        this.expanded_release_tag = None;
                                                    } else {
                                                        this.expanded_release_tag =
                                                            Some(tag_toggle.clone());
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(
                                                    div()
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(Icon::new(if expanded {
                                                            IconName::ChevronDown
                                                        } else {
                                                            IconName::ChevronRight
                                                        }))
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_semibold()
                                                                .child(tag.clone()),
                                                        )
                                                        .when(rel.prerelease, |el| {
                                                            el.child(pill_badge(
                                                                "Pre-release",
                                                                theme.warning,
                                                            ))
                                                        })
                                                        .child(
                                                            div()
                                                                .text_size(px(13.))
                                                                .text_color(theme.muted_foreground)
                                                                .child(format!(
                                                                    "{pub_date} · {} 个 Windows 构建",
                                                                    win_assets.len()
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .when(expanded, |el| {
                                            el.child(
                                                div()
                                                    .h_flex()
                                                    .flex_wrap()
                                                    .gap_2()
                                                    .pt_1()
                                                    .children(win_assets.into_iter().map(|asset| {
                                                        let asset_owned = asset.clone();
                                                        let tag_dl = tag.clone();
                                                        let label = format!(
                                                            "{} ({})",
                                                            short_variant_name(&asset.name),
                                                            format_bytes(asset.size)
                                                        );
                                                        Button::new(SharedString::from(format!(
                                                            "dl-{}-{}",
                                                            tag, asset.name
                                                        )))
                                                        .accessibility_label(format!(
                                                            "下载 {tag} {label}"
                                                        ))
                                                        .xsmall()
                                                        .icon(IconName::Download)
                                                        .label(label)
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.download_core_asset(
                                                                    tag_dl.clone(),
                                                                    asset_owned.clone(),
                                                                );
                                                                cx.notify();
                                                            },
                                                        ))
                                                    })),
                                            )
                                        })
                                })),
                        )
                    })
            })
    }
}
