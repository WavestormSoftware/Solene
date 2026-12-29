//! Internal diagnostics page (presentation mode, viewport and engine capabilities).

use rune::{Color, El, Tx, col, row, text};
use solene_core::{Density, TabState};

use crate::state::{GpuDiagnostics, State};
use crate::theme::ThemeTokens;
use crate::view::widgets::{ui_font, ui_text};

fn page_padding(density: Density, spacing: f32) -> f32 {
    (match density {
        Density::Compact => 18.0,
        Density::Normal => 28.0,
        Density::Roomy => 38.0,
    }) * spacing
}

pub(crate) fn presentation_mode_label(
    gpu: &GpuDiagnostics,
    dmabuf_supported: bool,
) -> &'static str {
    if gpu.enabled && !gpu.fallback_views.is_empty() {
        "CPU fallback for views"
    } else if !dmabuf_supported {
        "CPU presentation (engine has no dma-buf frames)"
    } else if gpu.enabled {
        "GPU presentation (dma-buf frames)"
    } else {
        "CPU presentation"
    }
}

fn row_item(key: impl Into<String>, label: &str, value: impl Into<String>, t: &ThemeTokens) -> El {
    let value = value.into();
    row()
        .key(key.into())
        .role("group")
        .label(format!("{label}: {value}"))
        .w_full()
        .gap(12.0)
        .py(5.0)
        .child(
            ui_text(label, t, 12.5, 500.0, t.text_muted)
                .w(180.0)
                .a11y_hidden(),
        )
        .child(
            text(value)
                .font(ui_font(t, 12.5, 450.0))
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .a11y_hidden(),
        )
}

fn section_card(key: &'static str, title: &'static str, t: &ThemeTokens) -> El {
    col()
        .key(key)
        .role("region")
        .label(title)
        .w_full()
        .padding(14.0)
        .gap(4.0)
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .child(ui_text(title, t, 12.0, 650.0, t.text_secondary))
}

fn render_node_label(node: Option<(u32, u32)>) -> String {
    match node {
        Some((major, minor)) => format!("{major}:{minor}"),
        None => "not reported".to_string(),
    }
}

pub(crate) fn diagnostics_page(s: &State, t: &ThemeTokens, _tab: &TabState) -> El {
    let capabilities = s.engine.capabilities();
    let mode = presentation_mode_label(&s.gpu, capabilities.dmabuf_frames);
    let mut page = col()
        .key("diagnostics-page")
        .role("region")
        .label("Diagnostics")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(page_padding(s.config.appearance.density, t.spacing))
        .gap(14.0)
        .child(
            ui_text("Diagnostics", t, 24.0, 650.0, t.text)
                .key("diagnostics-heading")
                .role("heading")
                .label("Diagnostics"),
        )
        .child(
            text(mode)
                .key("diagnostics-mode")
                .role("status")
                .label(mode)
                .font(ui_font(t, 13.0, 550.0))
                .color(
                    if capabilities.dmabuf_frames
                        && s.gpu.enabled
                        && s.gpu.fallback_views.is_empty()
                    {
                        t.accent
                    } else {
                        t.text_secondary
                    },
                ),
        );

    let mut presentation = section_card("diagnostics-presentation", "Presentation", t)
        .child(row_item(
            "diagnostics-gpu-enabled",
            "GPU frames",
            if s.gpu.enabled {
                "enabled"
            } else {
                "not active"
            },
            t,
        ))
        .child(row_item(
            "diagnostics-gpu-configured",
            "GPU configured",
            if s.gpu.configured { "yes" } else { "no" },
            t,
        ))
        .child(row_item(
            "diagnostics-render-node",
            "Render node",
            render_node_label(s.gpu.render_node),
            t,
        ))
        .child(row_item(
            "diagnostics-modifiers",
            "Format modifiers",
            if s.gpu.modifiers.is_empty() {
                "none".to_string()
            } else {
                format!("{} modifier(s)", s.gpu.modifiers.len())
            },
            t,
        ))
        .child(row_item(
            "diagnostics-frames-dmabuf",
            "dma-buf frames",
            s.gpu.frames_dmabuf.to_string(),
            t,
        ))
        .child(row_item(
            "diagnostics-frames-cpu",
            "CPU frames",
            s.gpu.frames_cpu.to_string(),
            t,
        ));
    if let Some(error) = &s.gpu.last_error {
        presentation = presentation.child(row_item(
            "diagnostics-last-error",
            "Last import error",
            error.clone(),
            t,
        ));
    }
    if !s.gpu.fallback_views.is_empty() {
        let views: Vec<String> = s
            .gpu
            .fallback_views
            .iter()
            .map(|view| format!("view {}", view.get()))
            .collect();
        presentation = presentation.child(row_item(
            "diagnostics-fallbacks",
            "CPU fallback",
            views.join(", "),
            t,
        ));
    }
    if capabilities.dmabuf_frames && (s.gpu.enabled || s.gpu.configured) {
        presentation = presentation.child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .key("diagnostics-retry-gpu")
                        .role("button")
                        .label("Retry GPU frames")
                        .h(30.0)
                        .px(12.0)
                        .center_y()
                        .radius(t.radius_button)
                        .fill(t.control_hover)
                        .hover(t.control_pressed)
                        .focusable(true)
                        .press_on_return()
                        .on_press(crate::shell::on(move |state: &mut State, tx: &mut Tx| {
                            if state.retry_gpu_all_views() {
                                tx.wake_after(std::time::Duration::ZERO);
                            }
                        }))
                        .child(ui_text("Retry GPU frames", t, 12.5, 550.0, t.text).a11y_hidden()),
                )
                .child(
                    row()
                        .key("diagnostics-use-cpu")
                        .role("button")
                        .label("Use CPU frames")
                        .h(30.0)
                        .px(12.0)
                        .center_y()
                        .radius(t.radius_button)
                        .fill(t.control_hover)
                        .hover(t.control_pressed)
                        .focusable(true)
                        .press_on_return()
                        .on_press(crate::shell::on(move |state: &mut State, tx: &mut Tx| {
                            if state.force_cpu_for_all_views() {
                                tx.wake_after(std::time::Duration::ZERO);
                            }
                        }))
                        .child(ui_text("Use CPU frames", t, 12.5, 550.0, t.text).a11y_hidden()),
                ),
        );
    }
    page = page.child(presentation);

    let engine = section_card("diagnostics-engine", "Engine", t)
        .child(row_item(
            "diagnostics-cap-cpu",
            "CPU frames",
            if capabilities.cpu_frames {
                "supported"
            } else {
                "unavailable"
            },
            t,
        ))
        .child(row_item(
            "diagnostics-cap-dmabuf",
            "dma-buf frames",
            if capabilities.dmabuf_frames {
                "supported"
            } else {
                "unavailable"
            },
            t,
        ))
        .child(row_item(
            "diagnostics-cap-popups",
            "Popups",
            if capabilities.popups {
                "supported"
            } else {
                "unavailable"
            },
            t,
        ))
        .child(row_item(
            "diagnostics-cap-crashes",
            "Crash events",
            if capabilities.crash_events {
                "supported"
            } else {
                "unavailable"
            },
            t,
        ));
    page = page.child(engine);

    let active_view = s
        .browser
        .active_tab()
        .and_then(|tab| tab.view)
        .map(|view| view.get().to_string())
        .unwrap_or_else(|| "none".to_string());
    let viewport = format!(
        "{} × {} @ {:.2}x",
        s.viewport.width, s.viewport.height, s.viewport.scale
    );
    page = page.child(
        section_card("diagnostics-browser", "Browser", t)
            .child(row_item("diagnostics-viewport", "Viewport", viewport, t))
            .child(row_item(
                "diagnostics-active-view",
                "Active view",
                active_view,
                t,
            ))
            .child(row_item(
                "diagnostics-private",
                "Private window",
                if s.private_window { "yes" } else { "no" },
                t,
            )),
    );

    let _ = Color::TRANSPARENT;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;
    use rune::{Env, Runtime};
    use solene_core::ConfigStore;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };
    use std::sync::{Arc, Mutex};

    struct FakeEngine {
        commands: Arc<Mutex<Vec<EngineCommand>>>,
    }

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: true,
                popups: true,
                crash_events: true,
            }
        }
        fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }
        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }
        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}
        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    #[test]
    fn diagnostics_page_reports_gpu_and_cpu_fallback_modes() {
        let path = std::env::temp_dir().join(format!(
            "solene-diagnostics-test-{}-{}.toml",
            std::process::id(),
            crate::state::next_test_id()
        ));
        let commands = Arc::new(Mutex::new(Vec::new()));
        let engine = FakeEngine {
            commands: Arc::clone(&commands),
        };
        let mut state = State::new_with_data_dir(Box::new(engine), ConfigStore::new(&path), None);
        state.gpu.enabled = true;
        state.gpu.configured = true;
        state.gpu.render_node = Some((226, 128));
        state.gpu.modifiers = vec![0];
        state.gpu.frames_dmabuf = 12;
        state.gpu.frames_cpu = 3;
        state.navigate_active("solene://diagnostics");
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 3.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        rt.frame(0.0);
        assert!(rt.find("diagnostics-page").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("diagnostics-mode")
                && node.label() == Some("GPU presentation (dma-buf frames)")
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("diagnostics-render-node")
                && node.label().is_some_and(|label| label.contains("226:128"))
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("diagnostics-viewport")
                && node.label().is_some_and(|label| label.contains("3.00x"))
        }));

        rt.update(|state, _| {
            state.gpu.fallback_views.insert(solene_core::ViewId::new(7));
        });
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("diagnostics-mode")
                && node.label() == Some("CPU fallback for views")
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("diagnostics-fallbacks")
                && node.label().is_some_and(|label| label.contains("view 7"))
        }));
        let _ = commands;
        let _ = path;
    }

    #[test]
    fn presentation_mode_label_covers_missing_dmabuf_support() {
        let gpu = GpuDiagnostics::default();
        assert_eq!(
            presentation_mode_label(&gpu, false),
            "CPU presentation (engine has no dma-buf frames)"
        );
        assert_eq!(presentation_mode_label(&gpu, true), "CPU presentation");
        let mut fallback = GpuDiagnostics {
            enabled: true,
            ..GpuDiagnostics::default()
        };
        fallback.fallback_views.insert(solene_core::ViewId::new(7));
        assert_eq!(
            presentation_mode_label(&fallback, false),
            "CPU fallback for views"
        );
    }
}
