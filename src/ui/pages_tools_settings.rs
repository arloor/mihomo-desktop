use crate::config;
use crate::system::desktop_update::{self, UpdateState};
use crate::ui::app::UiEvent;
use gpui_kit::component::Disableable as _;
use crate::ui::app::MihomoApp;
use crate::ui::{
    AppPage, ToolsTab, a11y_card, a11y_pill_badge, a11y_status_badge, section_header, section_title,
};

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use std::ops::Range;
use std::rc::Rc;

impl MihomoApp {
    pub fn render_tools_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_tab = self.tools_tab;

        div()
            .v_flex()
            .size_full()
            .gap_3()
            // Sub-tab switcher
            .child(
                div()
                    .id("tools-tablist")
                    .accessibility_id("tools-tablist")
                    .role(Role::Group)
                    .aria_label("工具功能切换")
                    .h_flex()
                    .gap_1p5()
                    .children(
                        [
                            (ToolsTab::Logs, "实时日志 (WS /logs)"),
                            (ToolsTab::ApiActions, "核心管理接口"),
                            (ToolsTab::DnsQuery, "DNS 查询 (/dns/query)"),
                        ]
                        .into_iter()
                        .map(|(tab, label)| {
                            let is_active = active_tab == tab;
                            let tid = SharedString::from(format!("ttab-{tab:?}"));
                            let mut b = Button::new(tid.clone())
                                .accessibility_id(tid)
                                .toggled(is_active)
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.tools_tab = tab;
                                    cx.notify();
                                }));
                            if is_active {
                                b = b.primary();
                            }
                            b
                        }),
                    ),
            )
            .child(match active_tab {
                ToolsTab::Logs => self.render_logs_tab(cx).into_any_element(),
                ToolsTab::ApiActions => self.render_api_actions_tab(cx).into_any_element(),
                ToolsTab::DnsQuery => self.render_dns_query_tab(cx).into_any_element(),
            })
    }

    fn render_logs_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let kw = self.log_search_input.read(cx).value().to_lowercase();
        let (paused, current_level, logs_revision, total_buffered) = {
            let t = self.telemetry.lock().unwrap();
            (
                t.logs_paused,
                t.log_level.clone(),
                t.logs_revision,
                t.logs.len(),
            )
        };

        let logs = {
            let mut cache = self.log_view_cache.borrow_mut();
            if cache.revision != logs_revision
                || cache.filter_kw != kw
                || cache.total_buffered != total_buffered
            {
                let new_items: Vec<_> = {
                    let t = self.telemetry.lock().unwrap();
                    t.logs
                        .iter()
                        .rev()
                        .filter(|l| {
                            kw.is_empty()
                                || l.time.to_lowercase().contains(&kw)
                                || l.payload.to_lowercase().contains(&kw)
                                || l.level.to_lowercase().contains(&kw)
                        })
                        .cloned()
                        .collect()
                };

                let filter_changed = cache.filter_kw != kw;
                sync_log_list_state(&self.log_list_state, &cache.items, &new_items, filter_changed);

                cache.revision = logs_revision;
                cache.filter_kw = kw.clone();
                cache.total_buffered = total_buffered;
                cache.items = Rc::new(new_items);
            }
            Rc::clone(&cache.items)
        };

        let shown_count = logs.len();
        let is_at_top = is_log_list_at_top(&self.log_list_state);
        let show_back_to_latest = !logs.is_empty() && !is_at_top;
        let copy_logs = Rc::clone(&logs);
        let list_logs = Rc::clone(&logs);
        let mono_font = theme.mono_font_family.clone();
        let foreground = theme.foreground;
        let palette =
            LogHighlightPalette::for_mode(self.settings.dark_mode, theme.muted_foreground);

        let count_text = if kw.is_empty() {
            format!("共 {total_buffered} / {} 条", crate::runtime::MAX_LOGS)
        } else {
            format!("匹配 {shown_count} / {total_buffered} 条")
        };

        div()
            .v_flex()
            .flex_1()
            .min_h_0()
            .gap_2p5()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div().w(px(280.)).child(
                                    Input::new(&self.log_search_input)
                                        .accessibility_id("log-search-input")
                                        .aria_label("筛选日志关键字")
                                        .cleanable(true)
                                        .small(),
                                ),
                            )
                            .child(
                                div()
                                    .id("log-count-status")
                                    .accessibility_id("log-count-status")
                                    .role(Role::Status)
                                    .aria_label(count_text.clone())
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(count_text),
                            )
                            .when(!logs.is_empty(), |el| {
                                let (status_text, status_color) = if paused {
                                    ("· 已暂停", theme.muted_foreground)
                                } else if is_at_top {
                                    ("· 实时跟随", theme.success)
                                } else {
                                    ("· 浏览历史", theme.muted_foreground)
                                };
                                el.child(
                                    div()
                                        .id("log-follow-status")
                                        .accessibility_id("log-follow-status")
                                        .role(Role::Status)
                                        .aria_label(status_text.trim_start_matches("· ").to_string())
                                        .text_xs()
                                        .text_color(status_color)
                                        .child(status_text),
                                )
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(["debug", "info", "warning", "error"].into_iter().map(
                                |lvl| {
                                    let active = current_level == lvl;
                                    let lid = SharedString::from(format!("loglvl-{lvl}"));
                                    let mut b = Button::new(lid.clone())
                                        .accessibility_id(lid)
                                        .accessibility_label(format!("日志级别 {lvl}"))
                                        .toggled(active)
                                        .xsmall()
                                        .label(lvl)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut t = this.telemetry.lock().unwrap();
                                            let addr = t.controller_addr.clone();
                                            let sec = t.controller_secret.clone();
                                            t.reconfigure(addr, sec, lvl.to_string());
                                            cx.notify();
                                        }));
                                    if active {
                                        b = b.primary();
                                    }
                                    b
                                },
                            ))
                            .child(
                                Button::new("log-copy")
                                    .accessibility_id("log-copy")
                                    .accessibility_label("复制当前日志")
                                    .xsmall()
                                    .disabled(shown_count == 0)
                                    .icon(IconName::Copy)
                                    .label("复制")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let text = copy_logs
                                            .iter()
                                            .map(|entry| {
                                                if entry.time.is_empty() {
                                                    format!(
                                                        "[{}] {}",
                                                        entry.level.to_uppercase(),
                                                        entry.payload
                                                    )
                                                } else {
                                                    format!(
                                                        "{} [{}] {}",
                                                        entry.time,
                                                        entry.level.to_uppercase(),
                                                        entry.payload
                                                    )
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                                        this.set_notice(
                                            false,
                                            format!("已复制 {} 条日志到剪贴板", copy_logs.len()),
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("log-pause")
                                    .accessibility_id("log-pause")
                                    .toggled(paused)
                                    .xsmall()
                                    .icon(if paused {
                                        IconName::Play
                                    } else {
                                        IconName::Pause
                                    })
                                    .label(if paused { "继续" } else { "暂停" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut t = this.telemetry.lock().unwrap();
                                        t.logs_paused = !t.logs_paused;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("log-clear")
                                    .accessibility_id("log-clear")
                                    .accessibility_label("清空日志")
                                    .xsmall()
                                    .icon(IconName::Trash)
                                    .label("清空")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.telemetry.lock().unwrap().clear_logs();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("logs-output-region")
                    .accessibility_id("logs-output-region")
                    .role(Role::Log)
                    .aria_label("实时日志输出")
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .py_3()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .when(logs.is_empty(), |el| {
                        let empty_msg = if total_buffered == 0 {
                            "等待 Mihomo /logs WebSocket 日志流..."
                        } else {
                            "当前过滤条件下无匹配日志"
                        };
                        el.child(
                            div()
                                .id("logs-empty-status")
                                .role(Role::Status)
                                .aria_label(empty_msg)
                                .px_3()
                                .font_family(theme.mono_font_family.clone())
                                .text_sm()
                                .line_height(px(20.))
                                .text_color(theme.muted_foreground)
                                .child(empty_msg),
                        )
                    })
                    .when(!logs.is_empty(), |el| {
                        el.child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .child(
                                    list(self.log_list_state.clone(), move |ix, _window, _cx| {
                                        let Some(entry) = list_logs.get(ix) else {
                                            return div().into_any_element();
                                        };
                                        let formatted = format_log_line(
                                            &entry.time,
                                            &entry.level,
                                            &entry.payload,
                                        );
                                        let highlights =
                                            highlight_log_line(&formatted, &entry.level, &palette);
                                        let line_text = formatted.text;
                                        div()
                                            .id(("log-item", entry.seq))
                                            .role(Role::ListItem)
                                            .aria_label(line_text.clone())
                                            .w_full()
                                            .pb_1()
                                            .pr_3()
                                            .font_family(mono_font.clone())
                                            .text_sm()
                                            .line_height(px(20.))
                                            .whitespace_normal()
                                            .text_color(foreground)
                                            .child(
                                                SelectableText::new(
                                                    ("log-line", entry.seq),
                                                    line_text,
                                                )
                                                .document_order(ix as u64)
                                                .highlights(highlights),
                                            )
                                            .into_any_element()
                                    })
                                    .size_full()
                                    .px_3(),
                                )
                                .vertical_scrollbar(&self.log_list_state)
                                .when(show_back_to_latest, |el| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .right_5()
                                            .bottom_2()
                                            .rounded_full()
                                            .shadow_md()
                                            .child(
                                                Button::new("log-back-to-latest")
                                                    .accessibility_id("log-back-to-latest")
                                                    .primary()
                                                    .small()
                                                    .rounded(px(999.))
                                                    .icon(IconName::ArrowUpToLine)
                                                    .label("回到最新")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        scroll_log_list_to_latest(
                                                            &this.log_list_state,
                                                        );
                                                        cx.notify();
                                                    })),
                                            ),
                                    )
                                }),
                        )
                    }),
            )
    }

    fn render_api_actions_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = self.mihomo_config.clone().unwrap_or_default();

        div()
            .id("api-actions-scroll")
            .v_flex()
            .flex_1()
            .min_h_0()
            .gap_4()
            .pr_2()
            .overflow_y_scrollbar()
            // Management Actions Grid
            .child(
                a11y_card("tools-core-actions-card", "核心操作", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_title("核心操作", cx))
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .gap_2()
                            .children(
                                [
                                    ("reload", "热重载配置 (PUT /configs)", IconName::RefreshCw),
                                    ("geo", "更新 GEO 数据库 (POST /configs/geo)", IconName::Database),
                                    ("fakeip", "清空 FakeIP 缓存", IconName::Eraser),
                                    ("dns", "清空 DNS 缓存", IconName::Trash),
                                    ("restart", "API 重启内核 (POST /restart)", IconName::RotateCw),
                                    ("upgrade", "API 升级内核 (POST /upgrade)", IconName::CloudDownload),
                                    ("upgrade_ui", "升级外部 UI (POST /upgrade/ui)", IconName::LayoutGrid),
                                ]
                                .into_iter()
                                .map(|(key, label, icon)| {
                                    let aid = SharedString::from(format!("api-act-{key}"));
                                    Button::new(aid.clone())
                                        .accessibility_id(aid)
                                        .small()
                                        .icon(icon)
                                        .label(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.run_core_management_action(key);
                                            cx.notify();
                                        }))
                                }),
                            ),
                    ),
            )
            // Runtime PATCH /configs switches
            .child(
                a11y_card("tools-runtime-params-card", "运行参数", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_header("运行参数", "修改后立即生效。", cx))
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .gap_6()
                            .child(
                                Switch::new("patch-allow-lan")
                                    .checked(cfg.allow_lan)
                                    .label("允许局域网 (allow-lan)")
                                    .on_change(cx.listener(|this, v, _, cx| {
                                        this.patch_runtime_config(
                                            "允许局域网",
                                            json!({ "allow-lan": *v }),
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Switch::new("patch-ipv6")
                                    .checked(cfg.ipv6)
                                    .label("IPv6 支持")
                                    .on_change(cx.listener(|this, v, _, cx| {
                                        this.patch_runtime_config("IPv6", json!({ "ipv6": *v }));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Switch::new("patch-tcp-concurrent")
                                    .checked(cfg.tcp_concurrent)
                                    .label("TCP 并发 (tcp-concurrent)")
                                    .on_change(cx.listener(|this, v, _, cx| {
                                        this.patch_runtime_config(
                                            "TCP 并发",
                                            json!({ "tcp-concurrent": *v }),
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Switch::new("patch-unified-delay")
                                    .checked(cfg.unified_delay)
                                    .label("统一延迟 (unified-delay)")
                                    .on_change(cx.listener(|this, v, _, cx| {
                                        this.patch_runtime_config(
                                            "统一延迟",
                                            json!({ "unified-delay": *v }),
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Switch::new("patch-sniffing")
                                    .checked(cfg.sniffing)
                                    .label("域名嗅探 (sniffing)")
                                    .on_change(cx.listener(|this, v, _, cx| {
                                        this.patch_runtime_config(
                                            "域名嗅探",
                                            json!({ "sniffing": *v }),
                                        );
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("find-process-mode-group")
                            .role(Role::Group)
                            .aria_label("进程匹配模式")
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .pt_2()
                            .child(
                                div()
                                    .id("find-process-mode-label")
                                    .role(Role::Label)
                                    .aria_value("进程匹配模式 (find-process-mode):")
                                    .text_size(px(13.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("进程匹配模式 (find-process-mode):"),
                            )
                            .children(["strict", "always", "off"].into_iter().map(|m| {
                                let active = cfg.find_process_mode.eq_ignore_ascii_case(m);
                                let bid = SharedString::from(format!("fpm-{m}"));
                                let mut b = Button::new(bid.clone())
                                    .accessibility_id(bid)
                                    .accessibility_label(format!("进程匹配模式 {m}"))
                                    .toggled(active)
                                    .xsmall()
                                    .label(m)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.patch_runtime_config(
                                            "进程匹配模式",
                                            json!({ "find-process-mode": m }),
                                        );
                                        cx.notify();
                                    }));
                                if active {
                                    b = b.primary();
                                }
                                b
                            })),
                    )
                    .child(
                        div()
                            .id("cfg-log-level-group")
                            .role(Role::Group)
                            .aria_label("内核日志级别")
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("cfg-log-level-label")
                                    .role(Role::Label)
                                    .aria_value("内核日志级别 (log-level):")
                                    .text_size(px(13.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("内核日志级别 (log-level):"),
                            )
                            .children(["debug", "info", "warning", "error", "silent"].into_iter().map(
                                |lvl| {
                                    let active = cfg.log_level.eq_ignore_ascii_case(lvl);
                                    let bid = SharedString::from(format!("cfg-lvl-{lvl}"));
                                    let mut b = Button::new(bid.clone())
                                        .accessibility_id(bid)
                                        .accessibility_label(format!("内核日志级别 {lvl}"))
                                        .toggled(active)
                                        .xsmall()
                                        .label(lvl)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.patch_runtime_config(
                                                "内核日志级别",
                                                json!({ "log-level": lvl }),
                                            );
                                            cx.notify();
                                        }));
                                    if active {
                                        b = b.primary();
                                    }
                                    b
                                },
                            )),
                    ),
            )
    }

    fn render_dns_query_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                a11y_card("tools-dns-query-card", "DNS 查询", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_title("DNS 查询", cx))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                div().flex_1().min_w(px(260.)).child(
                                    Input::new(&self.dns_domain_input)
                                        .accessibility_id("dns-domain-input")
                                        .aria_label("DNS 查询域名")
                                        .cleanable(true)
                                        .small(),
                                ),
                            )
                            .children(["A", "AAAA", "CNAME", "TXT", "MX", "HTTPS"].into_iter().map(
                                |rt| {
                                    let active = self.dns_record_type == rt;
                                    let rid = SharedString::from(format!("dnst-{rt}"));
                                    let mut b = Button::new(rid.clone())
                                        .accessibility_id(rid)
                                        .accessibility_label(format!("记录类型 {rt}"))
                                        .toggled(active)
                                        .xsmall()
                                        .label(rt)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.dns_record_type = rt.to_string();
                                            cx.notify();
                                        }));
                                    if active {
                                        b = b.primary();
                                    }
                                    b
                                },
                            ))
                            .child(
                                Button::new("dns-query-go")
                                    .accessibility_id("dns-query-go")
                                    .primary()
                                    .small()
                                    .icon(IconName::Search)
                                    .label("查询")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.query_dns(cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when_some(self.dns_result.clone(), |el, resp| {
                let answers = resp.answer.unwrap_or_default();
                let answer_count = answers.len();
                el.child(
                    a11y_card("tools-dns-result-card", "DNS 查询结果", cx)
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id("dns-result-title")
                                        .role(Role::Heading)
                                        .aria_level(3)
                                        .aria_label("查询结果")
                                        .text_sm()
                                        .font_semibold()
                                        .child("查询结果"),
                                )
                                .child(a11y_status_badge(
                                    "dns-result-status",
                                    format!("Status: {}", resp.status),
                                    if resp.status == 0 {
                                        theme.success
                                    } else {
                                        theme.warning
                                    },
                                ))
                                .child(a11y_pill_badge(
                                    "dns-result-count",
                                    format!("{answer_count} 条记录"),
                                    theme.info,
                                )),
                        )
                        .when(answers.is_empty(), |el| {
                            el.child(
                                div()
                                    .id("dns-result-empty")
                                    .role(Role::Status)
                                    .aria_label("无 Answer 记录返回")
                                    .text_size(px(13.))
                                    .text_color(theme.muted_foreground)
                                    .child("无 Answer 记录返回"),
                            )
                        })
                        .when(!answers.is_empty(), |el| {
                            el.child(
                                div()
                                    .id("dns-answers-list")
                                    .accessibility_id("dns-answers-list")
                                    .role(Role::List)
                                    .aria_label(format!("DNS 响应记录，共 {answer_count} 条"))
                                    .v_flex()
                                    .gap_2()
                                    .children(answers.into_iter().enumerate().map(|(index, a)| {
                                        let row_label = format!(
                                            "{}，类型 {}，TTL {} 秒，结果 {}",
                                            a.name, a.record_type, a.ttl, a.data
                                        );
                                        div()
                                            .id(("dns-answer-row", index))
                                            .role(Role::ListItem)
                                            .aria_label(row_label)
                                            .aria_position_in_set(index + 1)
                                            .aria_size_of_set(answer_count)
                                            .h_flex()
                                            .items_center()
                                            .justify_between()
                                            .px_3()
                                            .py_1p5()
                                            .rounded_md()
                                            .bg(theme.background.opacity(0.6))
                                            .border_1()
                                            .border_color(theme.border)
                                            .font_family(theme.mono_font_family.clone())
                                            .text_size(theme.mono_font_size)
                                            .line_height(px(20.))
                                            .child(SelectableText::new(
                                                ("dns-answer-name", index),
                                                format!(
                                                    "{}  (type={}, TTL={}s)",
                                                    a.name, a.record_type, a.ttl
                                                ),
                                            ))
                                            .child(
                                                div()
                                                    .font_semibold()
                                                    .text_color(theme.primary)
                                                    .child(SelectableText::new(
                                                        ("dns-answer-data", index),
                                                        a.data,
                                                    )),
                                            )
                                    })),
                            )
                        }),
                )
            })
    }

    pub fn render_settings_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let data_dir_text = format!("应用数据目录: {}", config::app_data_dir().display());

        div()
            .id("settings-scroll")
            .v_flex()
            .size_full()
            .gap_4()
            .pr_2()
            .overflow_y_scrollbar()
            .child({
                let status = match &self.desktop_update {
                    UpdateState::Idle => format!("当前版本 v{}", desktop_update::VERSION),
                    UpdateState::Checking => "正在检查 GitHub Releases…".into(),
                    UpdateState::Downloading(version) => format!("正在下载 v{version} 安装包…"),
                    UpdateState::Ready { version, .. } => format!("v{version} 已下载，可以开始更新。"),
                    UpdateState::Current => format!("当前已是最新版本（v{}）", desktop_update::VERSION),
                    UpdateState::Failed(error) => error.clone(),
                };
                let action = match &self.desktop_update {
                    UpdateState::Ready { .. } => Button::new("start-desktop-update")
                        .accessibility_id("start-desktop-update")
                        .primary().small().label("开始更新")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let UpdateState::Ready { installer, .. } = &this.desktop_update {
                                if let Err(error) = desktop_update::launch(installer) {
                                    this.set_notice(true, format!("安装程序未启动：{error}"));
                                    cx.notify();
                                }
                            }
                        })),
                    _ => Button::new("check-desktop-update")
                        .accessibility_id("check-desktop-update")
                        .small().label("检查更新")
                        .disabled(matches!(self.desktop_update, UpdateState::Checking | UpdateState::Downloading(_)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.desktop_update = UpdateState::Checking;
                            let tx = this.tx.clone();
                            crate::runtime::tokio_rt().spawn(async move {
                                let result = desktop_update::check(desktop_update::BASE_VERSION, |version| {
                                    let _ = tx.send(UiEvent::DesktopUpdate(UpdateState::Downloading(version)));
                                }).await;
                                let state = result.unwrap_or_else(|e| UpdateState::Failed(format!("检查更新失败：{e:#}")));
                                let _ = tx.send(UiEvent::DesktopUpdate(state));
                            });
                            cx.notify();
                        })),
                };
                a11y_card("settings-update-card", "应用更新", cx)
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(section_header("应用更新", status, cx))
                    .child(action)
            })
            // Windows Service Settings
            .child(
                a11y_card("settings-service-card", "Windows 服务", cx)
                    .v_flex()
                    .gap_3()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(section_title("Windows 服务", cx))
                            .child(
                                div()
                                    .h_flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new("settings-install-svc")
                                            .accessibility_id("settings-install-svc")
                                            .primary()
                                            .small()
                                            .icon(IconName::Wrench)
                                            .label("安装 / 修复服务")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.install_windows_service();
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("settings-uninstall-svc")
                                            .accessibility_id("settings-uninstall-svc")
                                            .danger()
                                            .small()
                                            .icon(IconName::Trash)
                                            .label("卸载服务")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.uninstall_windows_service();
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
            // Appearance & Theme Card
            .child(
                a11y_card("settings-theme-card", "主题", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_title("主题", cx))
                    .child(
                        Switch::new("setting-dark-mode")
                            .checked(self.settings.dark_mode)
                            .label(if self.settings.dark_mode {
                                "暗黑模式（当前：暗黑）"
                            } else {
                                "暗黑模式（当前：明亮）"
                            })
                            .on_change(cx.listener(|this, v, window, cx| {
                                this.set_dark_mode(*v, window, cx);
                                cx.notify();
                            })),
                    ),
            )
            // Resident Mode Card (controls close-to-tray + auto-start)
            .child(
                a11y_card("settings-resident-card", "常驻模式", cx)
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(section_header("常驻模式", "登录 Windows 时启动，关闭窗口时收至托盘。", cx))
                    .child(
                        Switch::new("setting-resident-mode")
                            .accessibility_label("常驻模式开关")
                            .checked(self.settings.resident_mode)
                            .on_change(cx.listener(|this, v, _, cx| {
                                this.toggle_resident_mode(*v);
                                cx.notify();
                            })),
                    ),
            )
            // Default Page Card (controls initial & tray-restored tab)
            .child(
                a11y_card("settings-default-page-card", "默认打开页面", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_header(
                        "默认打开页面",
                        "启动应用或从托盘展示窗口时默认进入的标签页。",
                        cx,
                    ))
                    .child(
                        div()
                            .id("setting-default-page-group")
                            .accessibility_id("setting-default-page-group")
                            .role(Role::Group)
                            .aria_label("默认打开页面")
                            .h_flex()
                            .flex_wrap()
                            .gap_1p5()
                            .children(AppPage::ALL.into_iter().map(|p| {
                                let active = self.settings.default_page == p;
                                let bid = SharedString::from(format!(
                                    "setting-default-page-{}",
                                    p.config_key()
                                ));
                                let mut b = Button::new(bid.clone())
                                    .accessibility_id(bid)
                                    .accessibility_label(format!("默认打开页面：{}", p.title()))
                                    .toggled(active)
                                    .small()
                                    .icon(p.icon())
                                    .label(p.title())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_default_page(p);
                                        cx.notify();
                                    }));
                                if active {
                                    b = b.primary();
                                }
                                b
                            })),
                    ),
            )
            // Controller & Proxy Settings
            .child(
                a11y_card("settings-controller-card", "控制器与系统代理", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_title("控制器与系统代理", cx))
                    .child(labeled_input(
                        "setting-controller-addr",
                        "外部控制器地址 (external-controller)",
                        &self.setting_controller_addr,
                        cx,
                    ))
                    .child(labeled_input(
                        "setting-controller-secret",
                        "访问密钥 (secret)",
                        &self.setting_controller_secret,
                        cx,
                    ))
                    .child(labeled_input(
                        "setting-mixed-port",
                        "混合代理端口 (mixed-port)",
                        &self.setting_mixed_port,
                        cx,
                    ))
                    .child(labeled_input(
                        "setting-proxy-bypass",
                        "系统代理绕过列表 (ProxyOverride)",
                        &self.setting_proxy_bypass,
                        cx,
                    ))
                    .child(labeled_input(
                        "setting-test-url",
                        "节点测速 URL",
                        &self.setting_test_url,
                        cx,
                    )),
            )
            // Action Bar
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("settings-app-data-dir")
                            .accessibility_id("settings-app-data-dir")
                            .role(Role::Label)
                            .aria_value(data_dir_text.clone())
                            .text_size(px(13.))
                            .text_color(cx.theme().muted_foreground)
                            .child(SelectableText::new("app-data-dir", data_dir_text)),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("open-data-dir")
                                    .accessibility_id("open-data-dir")
                                    .small()
                                    .icon(IconName::FolderOpen)
                                    .label("打开数据目录")
                                    .on_click(cx.listener(|_, _, _, _| {
                                        let dir = config::app_data_dir();
                                        let _ = std::process::Command::new("explorer")
                                            .arg(dir)
                                            .spawn();
                                    })),
                            )
                            .child(
                                Button::new("save-settings")
                                    .accessibility_id("save-settings")
                                    .primary()
                                    .small()
                                    .icon(IconName::Save)
                                    .label("保存设置")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_all_settings(cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}

fn labeled_input(
    id: &'static str,
    label: &str,
    state: &Entity<gpui_kit::component::input::InputState>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .gap_1()
        .child(
            div()
                .id(SharedString::from(format!("label-{id}")))
                .role(Role::Label)
                .aria_value(label.to_string())
                .text_sm()
                .font_medium()
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
        .child(
            Input::new(state)
                .accessibility_id(id)
                .aria_label(label.to_string())
                .small(),
        )
}

#[derive(Clone, Copy)]
struct LogHighlightPalette {
    level_info: Hsla,
    level_warning: Hsla,
    level_error: Hsla,
    protocol: Hsla,
    target: Hsla,
    rule: Hsla,
    proxy: Hsla,
    direct: Hsla,
    muted: Hsla,
}

impl LogHighlightPalette {
    fn for_mode(is_dark: bool, muted: Hsla) -> Self {
        if is_dark {
            Self {
                level_info: rgb(0x38bdf8).into(),    // Sky 400
                level_warning: rgb(0xfbbf24).into(), // Amber 400
                level_error: rgb(0xf87171).into(),   // Red 400
                protocol: rgb(0xa78bfa).into(),      // Violet 400
                target: rgb(0x60a5fa).into(),        // Blue 400
                rule: rgb(0xfb923c).into(),          // Orange 400
                proxy: rgb(0x4ade80).into(),         // Green 400
                direct: rgb(0x2dd4bf).into(),        // Teal 400
                muted,
            }
        } else {
            Self {
                level_info: rgb(0x0284c7).into(),    // Sky 600
                level_warning: rgb(0xb45309).into(), // Amber 700
                level_error: rgb(0xdc2626).into(),   // Red 600
                protocol: rgb(0x7c3aed).into(),      // Violet 600
                target: rgb(0x1d4ed8).into(),        // Blue 700
                rule: rgb(0xc2410c).into(),          // Orange 700
                proxy: rgb(0x15803d).into(),         // Green 700
                direct: rgb(0x0f766e).into(),        // Teal 700
                muted,
            }
        }
    }
}

fn is_log_list_at_top(state: &ListState) -> bool {
    let scroll_top = state.logical_scroll_top();
    scroll_top.item_ix == 0 && scroll_top.offset_in_item <= px(1.)
}

fn scroll_log_list_to_latest(state: &ListState) {
    state.scroll_to(ListOffset {
        item_ix: 0,
        offset_in_item: px(0.),
    });
}

fn sync_log_list_state(
    state: &ListState,
    old_items: &[crate::mihomo::LogEntry],
    new_items: &[crate::mihomo::LogEntry],
    filter_changed: bool,
) {
    let old_len = old_items.len();
    let new_len = new_items.len();
    let was_at_top = is_log_list_at_top(state);

    if filter_changed || old_len == 0 || new_len == 0 {
        state.reset_with_uniform_height(new_len, px(24.));
        return;
    }

    let old_head_seq = old_items[0].seq;
    if let Some(prepended) = new_items.iter().position(|e| e.seq == old_head_seq) {
        if prepended > 0 {
            state.splice(0..0, prepended);
        }
        let after_prepend = old_len + prepended;
        if after_prepend > new_len {
            state.splice(new_len..after_prepend, 0);
        } else if after_prepend < new_len {
            state.reset_with_uniform_height(new_len, px(24.));
            return;
        }
        // Keep the viewport pinned to index 0 whenever the user is already at the top,
        // even if a previous scroll left `ListState`'s scroll_anchor set to `Some((0, 0))`
        // (which `splice(0..0, prepended)` would otherwise shift down by `prepended`).
        if prepended > 0 && was_at_top {
            scroll_log_list_to_latest(state);
        }
    } else {
        state.reset_with_uniform_height(new_len, px(24.));
    }
}

struct FormattedLogLine {
    text: String,
    time_range: Range<usize>,
    level_range: Range<usize>,
    payload_start: usize,
}

fn format_log_line(time: &str, level: &str, payload: &str) -> FormattedLogLine {
    let tag = format!("[{}]", level.to_uppercase());
    if time.is_empty() {
        let level_range = 0..tag.len();
        let text = format!("{tag:<9} {payload}");
        let payload_start = text.len() - payload.len();
        FormattedLogLine {
            text,
            time_range: 0..0,
            level_range,
            payload_start,
        }
    } else {
        let time_range = 0..time.len();
        let level_start = time.len() + 1;
        let level_range = level_start..(level_start + tag.len());
        let text = format!("{time} {tag:<9} {payload}");
        let payload_start = text.len() - payload.len();
        FormattedLogLine {
            text,
            time_range,
            level_range,
            payload_start,
        }
    }
}

fn push_non_overlapping(
    spans: &mut Vec<(Range<usize>, HighlightStyle)>,
    line: &str,
    range: Range<usize>,
    style: HighlightStyle,
) {
    if range.start >= range.end
        || range.end > line.len()
        || !line.is_char_boundary(range.start)
        || !line.is_char_boundary(range.end)
    {
        return;
    }
    if spans
        .iter()
        .any(|(existing, _)| existing.start < range.end && range.start < existing.end)
    {
        return;
    }
    spans.push((range, style));
}

fn is_protocol_tag(inner: &str) -> bool {
    matches!(
        inner.to_ascii_uppercase().as_str(),
        "TCP"
            | "UDP"
            | "DNS"
            | "TUN"
            | "HTTP"
            | "HTTPS"
            | "SOCKS"
            | "SOCKS5"
            | "MIXED"
            | "MITM"
            | "SNIFF"
            | "API"
            | "REDIR"
            | "TPROXY"
            | "WG"
            | "DOH"
            | "DOT"
            | "DOQ"
            | "DHCP"
    )
}

fn highlight_log_line(
    formatted: &FormattedLogLine,
    level: &str,
    palette: &LogHighlightPalette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let line = formatted.text.as_str();
    let mut spans: Vec<(Range<usize>, HighlightStyle)> = Vec::new();

    // 0. Timestamp prefix (e.g. 23:19:55)
    if !formatted.time_range.is_empty() {
        push_non_overlapping(
            &mut spans,
            line,
            formatted.time_range.clone(),
            HighlightStyle {
                color: Some(palette.muted),
                ..Default::default()
            },
        );
    }

    // 1. Level prefix ([INFO], [WARNING], [ERROR], [DEBUG])
    let lvl_color = match level {
        "error" => palette.level_error,
        "warning" => palette.level_warning,
        "debug" => palette.muted,
        _ => palette.level_info,
    };
    push_non_overlapping(
        &mut spans,
        line,
        formatted.level_range.clone(),
        HighlightStyle {
            color: Some(lvl_color),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        },
    );

    let payload_start = formatted.payload_start;
    let payload = &line[payload_start..];
    if payload.is_empty() {
        return spans;
    }

    // 2. Trailing error clause (" error: ..." or " err: ...")
    let err_pos = payload
        .find(" error:")
        .map(|i| i + 1)
        .or_else(|| payload.find(" err:").map(|i| i + 1))
        .or_else(|| {
            if payload.starts_with("error:") || payload.starts_with("err:") {
                Some(0)
            } else {
                None
            }
        });
    let payload_active_end = if let Some(rel) = err_pos {
        push_non_overlapping(
            &mut spans,
            line,
            (payload_start + rel)..line.len(),
            HighlightStyle {
                color: Some(palette.level_error),
                ..Default::default()
            },
        );
        rel
    } else {
        payload.len()
    };
    let active = &payload[..payload_active_end];

    // 3. Protocol tags like [TCP], [UDP], [DNS], [TUN]
    let mut scan = 0;
    while let Some(open_off) = active[scan..].find('[') {
        let open = scan + open_off;
        if let Some(close_off) = active[open + 1..].find(']') {
            let close = open + 1 + close_off;
            let inner = &active[open + 1..close];
            if is_protocol_tag(inner) {
                push_non_overlapping(
                    &mut spans,
                    line,
                    (payload_start + open)..(payload_start + close + 1),
                    HighlightStyle {
                        color: Some(palette.protocol),
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..Default::default()
                    },
                );
            }
            scan = close + 1;
        } else {
            break;
        }
    }

    // 4. Mihomo routing segments: "match <RULE>" and "using <OUTBOUND>"
    let match_kw = active
        .find(" match ")
        .map(|i| i + 1)
        .or_else(|| active.find("(match ").map(|i| i + 1));
    if let Some(m_start) = match_kw {
        let m_kw_end = m_start + "match".len();
        push_non_overlapping(
            &mut spans,
            line,
            (payload_start + m_start)..(payload_start + m_kw_end),
            HighlightStyle {
                color: Some(palette.muted),
                ..Default::default()
            },
        );
        let rule_area_start = m_kw_end + 1;
        if rule_area_start < active.len() {
            let rest = &active[rule_area_start..];
            let rule_len = rest
                .find(" using ")
                .or_else(|| rest.find(')'))
                .unwrap_or(rest.len());
            let trimmed_len = rest[..rule_len].trim_end().len();
            if trimmed_len > 0 {
                push_non_overlapping(
                    &mut spans,
                    line,
                    (payload_start + rule_area_start)
                        ..(payload_start + rule_area_start + trimmed_len),
                    HighlightStyle {
                        color: Some(palette.rule),
                        ..Default::default()
                    },
                );
            }
        }
    }

    if let Some(u_off) = active.find(" using ") {
        let u_start = u_off + 1;
        let u_kw_end = u_start + "using".len();
        push_non_overlapping(
            &mut spans,
            line,
            (payload_start + u_start)..(payload_start + u_kw_end),
            HighlightStyle {
                color: Some(palette.muted),
                ..Default::default()
            },
        );
        let proxy_start = u_kw_end + 1;
        if proxy_start < active.len() {
            let rest = &active[proxy_start..];
            let proxy_end = rest.find(')').unwrap_or(rest.len());
            let outbound = rest[..proxy_end].trim_end();
            if !outbound.is_empty() {
                let outbound_upper = outbound.to_ascii_uppercase();
                let color = if outbound_upper.starts_with("REJECT") {
                    palette.level_error
                } else if outbound_upper == "DIRECT" {
                    palette.direct
                } else {
                    palette.proxy
                };
                push_non_overlapping(
                    &mut spans,
                    line,
                    (payload_start + proxy_start)..(payload_start + proxy_start + outbound.len()),
                    HighlightStyle {
                        color: Some(color),
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..Default::default()
                    },
                );
            }
        }
    }

    // 5. Connection arrow "src --> dst"
    if let Some(arrow_rel) = active.find(" --> ") {
        let arrow_start = arrow_rel + 1;
        let arrow_end = arrow_start + 3;
        let before = active[..arrow_rel].trim_end();
        let src_start = before
            .rfind(char::is_whitespace)
            .map(|i| i + 1)
            .unwrap_or(0);
        if src_start < before.len() {
            push_non_overlapping(
                &mut spans,
                line,
                (payload_start + src_start)..(payload_start + before.len()),
                HighlightStyle {
                    color: Some(palette.muted),
                    ..Default::default()
                },
            );
        }
        push_non_overlapping(
            &mut spans,
            line,
            (payload_start + arrow_start)..(payload_start + arrow_end),
            HighlightStyle {
                color: Some(palette.muted),
                ..Default::default()
            },
        );
        let dst_start = arrow_rel + " --> ".len();
        if dst_start < active.len() {
            let rest = &active[dst_start..];
            let dst_len = rest
                .find(|c: char| c.is_whitespace() || c == ')')
                .unwrap_or(rest.len());
            if dst_len > 0 {
                push_non_overlapping(
                    &mut spans,
                    line,
                    (payload_start + dst_start)..(payload_start + dst_start + dst_len),
                    HighlightStyle {
                        color: Some(palette.target),
                        ..Default::default()
                    },
                );
            }
        }
    }

    // 6. Scheme URLs (http://, https://, udp://, tcp://, tls://, quic://)
    for scheme in ["https://", "http://", "udp://", "tcp://", "tls://", "quic://"] {
        let mut cursor = 0;
        while let Some(off) = active[cursor..].find(scheme) {
            let start = cursor + off;
            let rest = &active[start..];
            let len = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ',' | '"' | '\''))
                .unwrap_or(rest.len());
            push_non_overlapping(
                &mut spans,
                line,
                (payload_start + start)..(payload_start + start + len),
                HighlightStyle {
                    color: Some(palette.target),
                    ..Default::default()
                },
            );
            cursor = start + len.max(1);
        }
    }

    spans.sort_by_key(|(range, _)| range.start);
    spans
}

#[cfg(test)]
mod tests {
    use super::{
        LogHighlightPalette, format_log_line, highlight_log_line, is_log_list_at_top,
        scroll_log_list_to_latest, sync_log_list_state,
    };
    use crate::mihomo::LogEntry;
    use gpui_kit::{HighlightStyle, ListAlignment, ListOffset, ListState, px, rgb};
    use std::ops::Range;

    fn test_palette() -> LogHighlightPalette {
        LogHighlightPalette::for_mode(false, rgb(0x737373).into())
    }

    fn make_entry(seq: u64) -> LogEntry {
        LogEntry {
            seq,
            time: "23:19:55".to_string(),
            level: "info".to_string(),
            payload: format!("log #{seq}"),
        }
    }

    fn assert_valid_highlights(line: &str, spans: &[(Range<usize>, HighlightStyle)]) {
        let mut prev_end = 0;
        for (range, _) in spans {
            assert!(range.start < range.end, "empty range: {range:?}");
            assert!(range.end <= line.len(), "out of bounds: {range:?}");
            assert!(line.is_char_boundary(range.start), "bad start: {range:?}");
            assert!(line.is_char_boundary(range.end), "bad end: {range:?}");
            assert!(
                range.start >= prev_end,
                "overlapping or unsorted ranges: prev_end={prev_end}, range={range:?}"
            );
            prev_end = range.end;
        }
    }

    #[test]
    fn highlights_standard_mihomo_tcp_route_with_unicode_proxy() {
        let payload = "[TCP] 127.0.0.1:54321 --> api.github.com:443 match DomainSuffix(github.com) using 🚀 节点选择[🇭🇰 香港 01]";
        let formatted = format_log_line("23:19:55", "info", payload);
        let spans = highlight_log_line(&formatted, "info", &test_palette());
        assert_valid_highlights(&formatted.text, &spans);

        let texts: Vec<&str> = spans
            .iter()
            .map(|(r, _)| &formatted.text[r.clone()])
            .collect();
        assert!(texts.contains(&"23:19:55"));
        assert!(texts.contains(&"[INFO]"));
        assert!(texts.contains(&"[TCP]"));
        assert!(texts.contains(&"127.0.0.1:54321"));
        assert!(texts.contains(&"-->"));
        assert!(texts.contains(&"api.github.com:443"));
        assert!(texts.contains(&"DomainSuffix(github.com)"));
        assert!(texts.contains(&"🚀 节点选择[🇭🇰 香港 01]"));
    }

    #[test]
    fn highlights_dial_error_and_dns_url_without_overlap() {
        let payload = "[TCP] dial Proxy (match Match using REJECT) 198.18.0.1:1234 --> example.com:443 error: i/o timeout";
        let formatted = format_log_line("08:05:09", "warning", payload);
        let spans = highlight_log_line(&formatted, "warning", &test_palette());
        assert_valid_highlights(&formatted.text, &spans);
        assert!(
            spans
                .iter()
                .any(|(r, _)| &formatted.text[r.clone()] == "08:05:09")
        );
        assert!(
            spans
                .iter()
                .any(|(r, _)| &formatted.text[r.clone()] == "error: i/o timeout")
        );

        let dns_payload = "[DNS] resolve example.com A from https://dns.google/dns-query";
        let dns_formatted = format_log_line("", "debug", dns_payload);
        let dns_spans = highlight_log_line(&dns_formatted, "debug", &test_palette());
        assert_valid_highlights(&dns_formatted.text, &dns_spans);
        assert!(
            dns_spans
                .iter()
                .any(|(r, _)| &dns_formatted.text[r.clone()] == "https://dns.google/dns-query")
        );
    }

    #[test]
    fn keeps_following_latest_when_at_top_and_preserves_position_when_scrolled() {
        let state = ListState::new(0, ListAlignment::Top, px(240.));
        let initial: Vec<_> = (1..=5).rev().map(make_entry).collect();
        sync_log_list_state(&state, &[], &initial, false);
        assert!(is_log_list_at_top(&state));

        // Simulate user scrolling down to item 2.
        state.scroll_to(ListOffset {
            item_ix: 2,
            offset_in_item: px(0.),
        });
        assert!(!is_log_list_at_top(&state));

        // New logs arrive while scrolled down -> keep reading position anchored.
        let batch2: Vec<_> = (1..=7).rev().map(make_entry).collect();
        sync_log_list_state(&state, &initial, &batch2, false);
        assert_eq!(state.logical_scroll_top().item_ix, 4);
        assert!(!is_log_list_at_top(&state));

        // User clicks "回到最新" (or scrolls back to top) -> returns to index 0.
        scroll_log_list_to_latest(&state);
        assert!(is_log_list_at_top(&state));

        // More new logs arrive while back at top -> stays pinned at index 0.
        let batch3: Vec<_> = (1..=10).rev().map(make_entry).collect();
        sync_log_list_state(&state, &batch2, &batch3, false);
        assert!(is_log_list_at_top(&state));
        assert_eq!(state.logical_scroll_top().item_ix, 0);
    }
}
