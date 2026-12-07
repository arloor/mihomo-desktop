use crate::config::{self, format_bytes};
use crate::ui::app::MihomoApp;
use crate::ui::{
    ProvidersTab, a11y_card, card, delay_color, delay_text, pill_badge, section_header,
    section_title,
};

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, Input};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl MihomoApp {
    pub fn render_profiles_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();

        // Full-height YAML preview mode: eliminates nested dual scrollbars and gives maximum reading space.
        if let (Some((title, line_count)), Some(editor_state)) = (
            self.preview_yaml.clone(),
            self.preview_yaml_editor.as_ref(),
        ) {
            let meta_text = format!("{line_count} 行 · Ctrl+F 搜索 · Esc 返回");
            return div()
                .id("yaml-preview-view")
                .accessibility_id("yaml-preview-view")
                .role(Role::Region)
                .aria_label(format!("配置预览：{title}"))
                .v_flex()
                .size_full()
                .min_h_0()
                .gap_3()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_yaml_preview(window, cx);
                        cx.notify();
                    }
                }))
                .child(
                    a11y_card("yaml-preview-toolbar", "配置预览工具栏", cx)
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_3()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2p5()
                                .child(
                                    Button::new("back-from-yaml-preview")
                                        .accessibility_id("back-from-yaml-preview")
                                        .small()
                                        .icon(IconName::ArrowLeft)
                                        .label("返回")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_yaml_preview(window, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .id("yaml-preview-title")
                                        .role(Role::Heading)
                                        .aria_level(2)
                                        .aria_label(title.clone())
                                        .text_sm()
                                        .font_semibold()
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .id("yaml-preview-meta")
                                        .role(Role::Label)
                                        .aria_value(meta_text.clone())
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(meta_text),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    Switch::new("yaml-preview-soft-wrap")
                                        .small()
                                        .checked(self.preview_yaml_soft_wrap)
                                        .label("自动换行")
                                        .on_change(cx.listener(|this, checked, window, cx| {
                                            this.preview_yaml_soft_wrap = *checked;
                                            if let Some(editor) = &this.preview_yaml_editor {
                                                editor.update(cx, |state, cx| {
                                                    state.set_soft_wrap(*checked, window, cx);
                                                });
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("copy-yaml-preview")
                                        .accessibility_id("copy-yaml-preview")
                                        .small()
                                        .icon(IconName::Copy)
                                        .label("复制全部")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let Some(editor) = &this.preview_yaml_editor else {
                                                return;
                                            };
                                            let content = editor.read(cx).value().to_string();
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                content,
                                            ));
                                            this.set_notice(false, "已复制完整配置内容到剪贴板");
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(
                            Editor::new(editor_state)
                                .aria_label(format!("YAML 预览：{title}"))
                                .readonly(true)
                                .h(relative(1.))
                                .w_full(),
                        ),
                )
                .into_any_element();
        }

        let active_id = self.settings.active_profile_id.clone();
        let profile_count = self.profiles.profiles.len();

        div()
            .id("profiles-scroll")
            .v_flex()
            .size_full()
            .gap_4()
            .pr_2()
            .overflow_y_scrollbar()
            // Import from URL card
            .child(
                a11y_card("profiles-import-card", "导入配置", cx)
                    .v_flex()
                    .gap_3()
                    .child(section_title("导入配置", cx))
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .items_center()
                            .flex_wrap()
                            .child(
                                div().w(px(220.)).child(
                                    Input::new(&self.profile_name_input)
                                        .accessibility_id("profile-name-input")
                                        .aria_label("配置名称")
                                        .cleanable(true)
                                        .small(),
                                ),
                            )
                            .child(
                                div().flex_1().min_w(px(280.)).child(
                                    Input::new(&self.profile_url_input)
                                        .accessibility_id("profile-url-input")
                                        .aria_label("订阅配置 URL")
                                        .cleanable(true)
                                        .small(),
                                ),
                            )
                            .child(
                                Button::new("import-url-btn")
                                    .accessibility_id("import-url-btn")
                                    .disabled(self.profile_url_input.read(cx).value().trim().is_empty())
                                    .primary()
                                    .small()
                                    .icon(IconName::Download)
                                    .label("从 URL 导入")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.import_profile_from_url(cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .items_center()
                            .flex_wrap()
                            .child(
                                div().flex_1().min_w(px(300.)).child(
                                    Input::new(&self.local_import_input)
                                        .accessibility_id("profile-local-path-input")
                                        .aria_label("本地 YAML 文件路径")
                                        .cleanable(true)
                                        .small(),
                                ),
                            )
                            .child(
                                Button::new("import-local-btn")
                                    .accessibility_id("import-local-btn")
                                    .disabled(self.local_import_input.read(cx).value().trim().is_empty())
                                    .small()
                                    .icon(IconName::FolderOpen)
                                    .label("导入本地 YAML")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.import_profile_from_local_path(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("sync-svc-cfg-btn")
                                    .accessibility_id("sync-svc-cfg-btn")
                                    .small()
                                    .icon(IconName::Copy)
                                    .label("同步当前服务配置")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sync_current_service_config_as_profile();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // Default Merge Policy Card
            .child(
                a11y_card("profiles-default-merge-card", "默认配置", cx)
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_3()
                    .child(section_header("默认配置", "导入时自动补全缺失项。", cx))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                Switch::new("force-default-tun-dns")
                                    .checked(self.settings.force_default_tun_dns)
                                    .label("强制覆盖原配置 TUN/DNS")
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.settings.force_default_tun_dns = *checked;
                                        let _ = config::save_settings(&this.settings);
                                        this.set_notice(
                                            false,
                                            if *checked {
                                                "已开启：切换配置或开启 TUN 时将强制使用内置默认 TUN/DNS"
                                            } else {
                                                "已恢复默认：仅当配置缺失对应字段时自动补全"
                                            },
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("view-default-tun-dns")
                                    .accessibility_id("view-default-tun-dns")
                                    .small()
                                    .icon(IconName::Eye)
                                    .label("查看内置默认配置")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_yaml_preview(
                                            "内置默认合并配置（用户未覆盖时生效）".to_string(),
                                            config::default_merge_config_preview(),
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // Profiles List
            .child(
                div()
                    .id("profiles-list")
                    .accessibility_id("profiles-list")
                    .role(Role::List)
                    .aria_label(format!("配置列表，共 {profile_count} 项"))
                    .v_flex()
                    .gap_2p5()
                    .children(self.profiles.profiles.iter().enumerate().map(|(pidx, profile)| {
                        let is_active = active_id.as_deref() == Some(profile.id.as_str());
                        let pid = profile.id.clone();
                        let pid_upd = profile.id.clone();
                        let pid_prev = profile.id.clone();
                        let pid_del = profile.id.clone();
                        let updated_str = profile
                            .updated_at
                            .with_timezone(&chrono::Local)
                            .format("%Y-%m-%d %H:%M")
                            .to_string();
                        let source_text = format!(
                            "{}  ·  更新于 {}",
                            profile.url.as_deref().unwrap_or("本地配置文件"),
                            updated_str
                        );
                        let item_label = format!(
                            "{}{}，{} 节点",
                            profile.name,
                            if is_active { "（当前生效）" } else { "" },
                            profile.node_count
                        );

                        card(cx)
                            .id(SharedString::from(format!("profile-card-{}", profile.id)))
                            .role(Role::ListItem)
                            .aria_label(item_label)
                            .aria_selected(is_active)
                            .aria_position_in_set(pidx + 1)
                            .aria_size_of_set(profile_count)
                            .when(is_active, |el| {
                                el.border_color(theme.primary)
                                    .bg(theme.primary.opacity(0.08))
                            })
                            .v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .id("profile-title")
                                                    .role(Role::Heading)
                                                    .aria_level(3)
                                                    .aria_label(profile.name.clone())
                                                    .text_base()
                                                    .font_semibold()
                                                    .child(profile.name.clone()),
                                            )
                                            .when(is_active, |el| {
                                                el.child(pill_badge("当前生效", theme.primary))
                                            })
                                            .child(pill_badge(
                                                format!("{} 节点", profile.node_count),
                                                theme.info,
                                            ))
                                            .child(pill_badge(
                                                if profile.has_custom_dns {
                                                    "含自定义 DNS"
                                                } else {
                                                    "自动补全默认 DNS"
                                                },
                                                if profile.has_custom_dns {
                                                    theme.muted_foreground
                                                } else {
                                                    theme.success
                                                },
                                            ))
                                            .child(pill_badge(
                                                if profile.has_custom_tun {
                                                    "含自定义 TUN"
                                                } else {
                                                    "自动补全默认 TUN"
                                                },
                                                if profile.has_custom_tun {
                                                    theme.muted_foreground
                                                } else {
                                                    theme.success
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .h_flex()
                                            .gap_1p5()
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "act-{pid}"
                                                )))
                                                .accessibility_label(format!(
                                                    "{} {}",
                                                    if is_active { "重新应用" } else { "启用" },
                                                    profile.name
                                                ))
                                                .primary()
                                                .small()
                                                .icon(IconName::Check)
                                                .label(if is_active { "重新应用" } else { "启用" })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.activate_profile(&pid);
                                                    cx.notify();
                                                })),
                                            )
                                            .when(profile.url.is_some(), |el| {
                                                el.child(
                                                    Button::new(SharedString::from(format!(
                                                        "upd-{pid_upd}"
                                                    )))
                                                    .accessibility_label(format!(
                                                        "更新订阅 {}",
                                                        profile.name
                                                    ))
                                                    .small()
                                                    .icon(IconName::RefreshCw)
                                                    .label("更新")
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            this.update_profile(&pid_upd);
                                                            cx.notify();
                                                        },
                                                    )),
                                                )
                                            })
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "prev-{pid_prev}"
                                                )))
                                                .accessibility_label(format!(
                                                    "预览合并配置 {}",
                                                    profile.name
                                                ))
                                                .small()
                                                .icon(IconName::Eye)
                                                .label("预览合并")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.preview_merged_profile(
                                                        &pid_prev, window, cx,
                                                    );
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                Button::new(SharedString::from(format!(
                                                    "del-{pid_del}"
                                                )))
                                                .accessibility_label(format!(
                                                    "删除配置 {}",
                                                    profile.name
                                                ))
                                                .tooltip("删除配置")
                                                .danger()
                                                .small()
                                                .icon(IconName::Trash)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.delete_profile(&pid_del);
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("profile-source-label")
                                    .role(Role::Label)
                                    .aria_value(source_text.clone())
                                    .text_size(px(13.))
                                    .text_color(theme.muted_foreground)
                                    .child(SelectableText::new(
                                        SharedString::from(format!("profile-source-{}", profile.id)),
                                        source_text,
                                    )),
                            )
                            .when_some(profile.subscription_info.as_ref(), |el, sub| {
                                let ratio = sub.usage_ratio();
                                let pct = (ratio as f64) * 100.0;
                                let expire_txt = sub
                                    .expire
                                    .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                                    .map(|dt| {
                                        format!(
                                            "  ·  到期 {}",
                                            dt.with_timezone(&chrono::Local).format("%Y-%m-%d")
                                        )
                                    })
                                    .unwrap_or_default();
                                let usage_line = format!(
                                    "已用 {} / {}{}",
                                    format_bytes(sub.used()),
                                    format_bytes(sub.total),
                                    expire_txt
                                );
                                el.child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .pt_1()
                                        .child(
                                            div()
                                                .id("profile-usage-text")
                                                .role(Role::Label)
                                                .aria_value(format!("{usage_line} ({pct:.1}%)"))
                                                .h_flex()
                                                .justify_between()
                                                .text_size(px(13.))
                                                .text_color(theme.muted_foreground)
                                                .child(usage_line.clone())
                                                .child(format!("{pct:.1}%")),
                                        )
                                        .child(
                                            div()
                                                .id("profile-usage-progress")
                                                .role(Role::ProgressIndicator)
                                                .aria_label(format!(
                                                    "{} 流量使用进度",
                                                    profile.name
                                                ))
                                                .aria_numeric_value(pct)
                                                .aria_min_numeric_value(0.0)
                                                .aria_max_numeric_value(100.0)
                                                .w_full()
                                                .h(px(6.))
                                                .rounded_full()
                                                .bg(theme.muted)
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(relative(ratio))
                                                        .rounded_full()
                                                        .bg(if ratio > 0.85 {
                                                            theme.danger
                                                        } else {
                                                            theme.primary
                                                        }),
                                                ),
                                        ),
                                )
                            })
                    })),
            )
            .into_any_element()
    }

    pub fn render_providers_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let active_tab = self.providers_tab;
        let rule_prov_count = self.rule_providers.len();
        let proxy_prov_count = self.proxy_providers.len();

        div()
            .v_flex()
            .size_full()
            .gap_3()
            // Sub-tab Header
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id("providers-tablist")
                            .accessibility_id("providers-tablist")
                            .role(Role::Group)
                            .aria_label("外部资源分类")
                            .h_flex()
                            .gap_1p5()
                            .children(
                                [
                                    (
                                        ProvidersTab::RuleProviders,
                                        format!("规则集合 ({rule_prov_count})"),
                                    ),
                                    (
                                        ProvidersTab::ProxyProviders,
                                        format!("代理集合 ({proxy_prov_count})"),
                                    ),
                                    (
                                        ProvidersTab::Rules,
                                        format!("分流规则 ({})", self.rules.len()),
                                    ),
                                ]
                                .into_iter()
                                .map(|(tab, label)| {
                                    let is_active = active_tab == tab;
                                    let tid = SharedString::from(format!("ptab-{tab:?}"));
                                    let mut b = Button::new(tid.clone())
                                        .accessibility_id(tid)
                                        .toggled(is_active)
                                        .small()
                                        .label(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.providers_tab = tab;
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
                        ProvidersTab::ProxyProviders => Button::new("upd-all-pp")
                            .accessibility_id("upd-all-pp")
                            .primary()
                            .small()
                            .icon(IconName::RefreshCw)
                            .label("更新全部代理集合")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update_all_proxy_providers();
                                cx.notify();
                            }))
                            .into_any_element(),
                        ProvidersTab::RuleProviders => Button::new("upd-all-rp")
                            .accessibility_id("upd-all-rp")
                            .primary()
                            .small()
                            .icon(IconName::RefreshCw)
                            .label("更新全部规则集合")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update_all_rule_providers();
                                cx.notify();
                            }))
                            .into_any_element(),
                        ProvidersTab::Rules => div()
                            .w(px(300.))
                            .child(
                                Input::new(&self.rule_search_input)
                                    .accessibility_id("rule-search-input")
                                    .aria_label("搜索分流规则")
                                    .cleanable(true)
                                    .small(),
                            )
                            .into_any_element(),
                    }),
            )
            // Content
            .child(
                div()
                    .id("providers-scroll")
                    .flex_1()
                    .min_h_0()
                    .pr_2()
                    .overflow_y_scrollbar()
                    .child(match active_tab {
                        ProvidersTab::ProxyProviders => {
                            let mut proxy_provs: Vec<_> = self.proxy_providers.values().collect();
                            proxy_provs.sort_by(|a, b| a.name.cmp(&b.name));
                            let pp_count = proxy_provs.len();
                            div()
                                .id("proxy-providers-list")
                                .accessibility_id("proxy-providers-list")
                                .role(Role::List)
                                .aria_label(format!("代理集合列表，共 {pp_count} 项"))
                                .v_flex()
                                .gap_3()
                                .when(proxy_provs.is_empty(), |el| {
                                    let msg = "当前配置未定义外部代理集合 (proxy-providers)";
                                    el.child(
                                        card(cx)
                                            .id("proxy-providers-empty")
                                            .role(Role::Status)
                                            .aria_label(msg)
                                            .text_sm()
                                            .text_color(theme.muted_foreground)
                                            .child(msg),
                                    )
                                })
                                .children(proxy_provs.into_iter().enumerate().map(|(idx, pp)| {
                                    let pname = pp.name.clone();
                                    let pname_hc = pp.name.clone();
                                    let can_update = pp.vehicle_type != "Compatible";
                                    let meta = format!(
                                        "更新时间: {}{}",
                                        pp.updated_at.as_deref().unwrap_or("-"),
                                        pp.subscription_info
                                            .as_ref()
                                            .map(|s| format!(
                                                "  ·  流量: {} / {}",
                                                format_bytes(s.upload + s.download),
                                                format_bytes(s.total)
                                            ))
                                            .unwrap_or_default()
                                    );
                                    let item_label = format!(
                                        "{}，{}，{} 个节点",
                                        pp.name,
                                        pp.vehicle_type,
                                        pp.proxies.len()
                                    );
                                    card(cx)
                                        .id(SharedString::from(format!("pp-card-{}", pp.name)))
                                        .role(Role::ListItem)
                                        .aria_label(item_label)
                                        .aria_position_in_set(idx + 1)
                                        .aria_size_of_set(pp_count)
                                        .v_flex()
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
                                                            div()
                                                                .id("pp-title")
                                                                .role(Role::Heading)
                                                                .aria_level(3)
                                                                .aria_label(pp.name.clone())
                                                                .text_base()
                                                                .font_semibold()
                                                                .child(SelectableText::new(
                                                                    SharedString::from(format!("pp-name-{}", pp.name)),
                                                                    pp.name.clone(),
                                                                )),
                                                        )
                                                        .child(pill_badge(
                                                            pp.vehicle_type.clone(),
                                                            theme.info,
                                                        ))
                                                        .child(pill_badge(
                                                            format!("{} 节点", pp.proxies.len()),
                                                            theme.primary,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .h_flex()
                                                        .gap_1p5()
                                                        .child(
                                                            Button::new(SharedString::from(format!(
                                                                "hc-{pname_hc}"
                                                            )))
                                                            .accessibility_label(format!(
                                                                "健康检查 {}",
                                                                pp.name
                                                            ))
                                                            .xsmall()
                                                            .icon(IconName::Activity)
                                                            .label("健康检查")
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.healthcheck_proxy_provider(
                                                                        pname_hc.clone(),
                                                                    );
                                                                    cx.notify();
                                                                },
                                                            )),
                                                        )
                                                        .when(can_update, |el| {
                                                            el.child(
                                                                Button::new(SharedString::from(
                                                                    format!("upp-{pname}"),
                                                                ))
                                                                .accessibility_label(format!(
                                                                    "刷新代理集合 {}",
                                                                    pp.name
                                                                ))
                                                                .primary()
                                                                .xsmall()
                                                                .icon(IconName::RefreshCw)
                                                                .label("刷新资源")
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.update_proxy_provider(
                                                                            pname.clone(),
                                                                        );
                                                                        cx.notify();
                                                                    },
                                                                )),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("pp-meta")
                                                .role(Role::Label)
                                                .aria_value(meta.clone())
                                                .text_size(px(13.))
                                                .text_color(theme.muted_foreground)
                                                .child(meta),
                                        )
                                        .child(
                                            div()
                                                .h_flex()
                                                .flex_wrap()
                                                .gap_1p5()
                                                .children(pp.proxies.iter().take(40).map(|n| {
                                                    let d = n.latest_delay();
                                                    let dc = delay_color(d, cx);
                                                    let d_txt = delay_text(d);
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "pp-chip-{}",
                                                            n.name
                                                        )))
                                                        .role(Role::Label)
                                                        .aria_value(format!(
                                                            "{} ({d_txt})",
                                                            n.name
                                                        ))
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .px_2()
                                                        .py(px(2.))
                                                        .rounded_sm()
                                                        .bg(theme.background.opacity(0.6))
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .text_xs()
                                                        .child(SelectableText::new(
                                                            SharedString::from(format!("pp-node-{}-{}", pp.name, n.name)),
                                                            n.name.clone(),
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_color(dc)
                                                                .child(d_txt),
                                                        )
                                                })),
                                        )
                                }))
                                .into_any_element()
                        }
                        ProvidersTab::RuleProviders => {
                            let mut rule_provs: Vec<_> = self.rule_providers.values().collect();
                            rule_provs.sort_by(|a, b| a.name.cmp(&b.name));
                            let rp_count = rule_provs.len();
                            div()
                                .id("rule-providers-list")
                                .accessibility_id("rule-providers-list")
                                .role(Role::List)
                                .aria_label(format!("规则集合列表，共 {rp_count} 项"))
                                .v_flex()
                                .gap_2()
                                .when(rule_provs.is_empty(), |el| {
                                    let msg = "当前配置未定义外部规则集合 (rule-providers)";
                                    el.child(
                                        card(cx)
                                            .id("rule-providers-empty")
                                            .role(Role::Status)
                                            .aria_label(msg)
                                            .text_sm()
                                            .text_color(theme.muted_foreground)
                                            .child(msg),
                                    )
                                })
                                .children(rule_provs.into_iter().enumerate().map(|(idx, rp)| {
                                    let rname = rp.name.clone();
                                    let meta = format!(
                                        "格式: {}  ·  更新时间: {}",
                                        if rp.format.is_empty() {
                                            "yaml"
                                        } else {
                                            &rp.format
                                        },
                                        rp.updated_at.as_deref().unwrap_or("-")
                                    );
                                    let item_label = format!(
                                        "{}，{}，{}，{} 条规则",
                                        rp.name, rp.behavior, rp.vehicle_type, rp.rule_count
                                    );
                                    card(cx)
                                        .id(SharedString::from(format!("rp-card-{}", rp.name)))
                                        .role(Role::ListItem)
                                        .aria_label(item_label)
                                        .aria_position_in_set(idx + 1)
                                        .aria_size_of_set(rp_count)
                                        .py_3()
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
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
                                                            div()
                                                                .id("rp-title")
                                                                .role(Role::Heading)
                                                                .aria_level(3)
                                                                .aria_label(rp.name.clone())
                                                                .text_sm()
                                                                .font_semibold()
                                                                .child(SelectableText::new(
                                                                    SharedString::from(format!("rp-name-{}", rp.name)),
                                                                    rp.name.clone(),
                                                                )),
                                                        )
                                                        .child(pill_badge(
                                                            rp.behavior.clone(),
                                                            theme.info,
                                                        ))
                                                        .child(pill_badge(
                                                            rp.vehicle_type.clone(),
                                                            theme.muted_foreground,
                                                        ))
                                                        .child(pill_badge(
                                                            format!("{} 条规则", rp.rule_count),
                                                            theme.primary,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .id("rp-meta")
                                                        .role(Role::Label)
                                                        .aria_value(meta.clone())
                                                        .text_size(px(13.))
                                                        .text_color(theme.muted_foreground)
                                                        .child(meta),
                                                ),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!("urp-{rname}")))
                                                .accessibility_label(format!(
                                                    "更新规则集合 {}",
                                                    rp.name
                                                ))
                                                .xsmall()
                                                .icon(IconName::RefreshCw)
                                                .label("更新")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.update_rule_provider(rname.clone());
                                                    cx.notify();
                                                })),
                                        )
                                }))
                                .into_any_element()
                        }
                        ProvidersTab::Rules => {
                            let rule_kw = self.rule_search_input.read(cx).value().to_lowercase();
                            let filtered_rules: Vec<_> = self
                                .rules
                                .iter()
                                .enumerate()
                                .filter(|(_, r)| {
                                    rule_kw.is_empty()
                                        || r.rule_type.to_lowercase().contains(&rule_kw)
                                        || r.payload.to_lowercase().contains(&rule_kw)
                                        || r.proxy.to_lowercase().contains(&rule_kw)
                                })
                                .take(250)
                                .collect();
                            let shown_rules = filtered_rules.len();
                            let summary = format!(
                                "共 {} 条规则，当前显示前 {shown_rules} 条匹配结果",
                                self.rules.len()
                            );
                            div()
                                .v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("rules-summary-status")
                                        .accessibility_id("rules-summary-status")
                                        .role(Role::Status)
                                        .aria_label(summary.clone())
                                        .text_size(px(13.))
                                        .text_color(theme.muted_foreground)
                                        .child(summary),
                                )
                                .child(
                                    div()
                                        .id("rules-list")
                                        .accessibility_id("rules-list")
                                        .role(Role::List)
                                        .aria_label(format!("分流规则列表，共 {shown_rules} 条"))
                                        .v_flex()
                                        .gap_1p5()
                                        .children(filtered_rules.into_iter().enumerate().map(
                                            |(pos, (idx, rule))| {
                                                let payload = if rule.payload.is_empty() {
                                                    "-".to_string()
                                                } else {
                                                    rule.payload.clone()
                                                };
                                                let row_label = format!(
                                                    "第 {} 条，{}，{}，目标 {}",
                                                    idx + 1,
                                                    rule.rule_type,
                                                    payload,
                                                    rule.proxy
                                                );
                                                div()
                                                    .id(("rule-row", idx))
                                                    .role(Role::ListItem)
                                                    .aria_label(row_label)
                                                    .aria_position_in_set(pos + 1)
                                                    .aria_size_of_set(shown_rules)
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_3()
                                                    .px_3()
                                                    .py_2()
                                                    .rounded_md()
                                                    .bg(theme.secondary.opacity(0.35))
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_xs()
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .min_w_0()
                                                            .flex_1()
                                                            .child(
                                                                div()
                                                                    .w(px(36.))
                                                                    .text_color(
                                                                        theme.muted_foreground,
                                                                    )
                                                                    .child(format!("#{}", idx + 1)),
                                                            )
                                                            .child(pill_badge(
                                                                rule.rule_type.clone(),
                                                                theme.info,
                                                            ))
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .overflow_hidden()
                                                                    .whitespace_nowrap()
                                                                    .text_color(theme.foreground)
                                                                    .child(SelectableText::new(
                                                                        ("rule-payload", idx),
                                                                        payload,
                                                                    )),
                                                            ),
                                                    )
                                                    .child(pill_badge(
                                                        rule.proxy.clone(),
                                                        theme.primary,
                                                    ))
                                            },
                                        )),
                                )
                                .into_any_element()
                        }
                    }),
            )
    }
}
