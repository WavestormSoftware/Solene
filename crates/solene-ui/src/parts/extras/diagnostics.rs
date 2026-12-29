//! `solene://diagnostics`: how pages reach the screen, for bug reports.

use rune::{ClipboardContent, El, ScrollSpec, Tx, col, row};

use crate::icons;
use crate::state::{GpuDiagnostics, Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, STRONG, Tone, size, sp};

pub(super) fn mode(gpu: &GpuDiagnostics, dmabuf_supported: bool) -> &'static str {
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

/// Key, name and value.
type Fact = (&'static str, &'static str, String);

fn facts(s: &State) -> Vec<(&'static str, Vec<Fact>)> {
    let yes = |on: bool| if on { "yes" } else { "no" }.to_string();
    let gpu = &s.gpu;
    let can = s.engine.capabilities();
    let node = gpu
        .render_node
        .map(|(major, minor)| format!("{major}:{minor}"));
    let mut frames = vec![
        (
            "diagnostics-gpu-enabled",
            "GPU frames active",
            yes(gpu.enabled),
        ),
        (
            "diagnostics-gpu-configured",
            "GPU configured",
            yes(gpu.configured),
        ),
        (
            "diagnostics-render-node",
            "Render node",
            node.unwrap_or_else(|| "not reported".into()),
        ),
        (
            "diagnostics-modifiers",
            "Format modifiers",
            gpu.modifiers.len().to_string(),
        ),
        (
            "diagnostics-frames-dmabuf",
            "GPU frames shown",
            gpu.frames_dmabuf.to_string(),
        ),
        (
            "diagnostics-frames-cpu",
            "CPU frames shown",
            gpu.frames_cpu.to_string(),
        ),
    ];
    if let Some(error) = &gpu.last_error {
        frames.push(("diagnostics-last-error", "Last import error", error.clone()));
    }
    if !gpu.fallback_views.is_empty() {
        let views = gpu.fallback_views.iter();
        let views: Vec<_> = views.map(|view| format!("view {}", view.get())).collect();
        frames.push(("diagnostics-fallbacks", "CPU fallback", views.join(", ")));
    }
    let engine = vec![
        ("diagnostics-cap-cpu", "CPU frames", yes(can.cpu_frames)),
        (
            "diagnostics-cap-dmabuf",
            "GPU frames",
            yes(can.dmabuf_frames),
        ),
        ("diagnostics-cap-popups", "Popups", yes(can.popups)),
        (
            "diagnostics-cap-crashes",
            "Crash events",
            yes(can.crash_events),
        ),
    ];
    let desktop = if crate::state::is_x11() {
        "X11"
    } else {
        "Wayland"
    };
    let browser = vec![
        (
            "diagnostics-version",
            "Solene",
            env!("CARGO_PKG_VERSION").to_string(),
        ),
        ("diagnostics-desktop", "Window system", desktop.to_string()),
        (
            "diagnostics-viewport",
            "Viewport",
            format!(
                "{} × {} @ {:.2}x",
                s.viewport.width, s.viewport.height, s.viewport.scale
            ),
        ),
        (
            "diagnostics-private",
            "Private window",
            yes(s.private_window),
        ),
    ];
    vec![
        ("Presentation", frames),
        ("What the engine can do", engine),
        ("Browser", browser),
    ]
}

fn copy(s: &mut State, tx: &mut Tx) {
    let mut text = format!("{}\n", mode(&s.gpu, s.engine.capabilities().dmabuf_frames));
    for (group, facts) in facts(s) {
        text.push_str(&format!("\n{group}\n"));
        for (_, name, value) in facts {
            text.push_str(&format!("{name}: {value}\n"));
        }
    }
    tx.copy_rich(ClipboardContent::new(text));
    s.notify(Notice::new("Copied").icon(&icons::COPY));
}

fn line(t: &ThemeTokens, (key, name, value): Fact) -> El {
    row()
        .key(key)
        .role("group")
        .label(format!("{name}: {value}"))
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 10.0))
        .gap(sp(t, 16.0))
        .child(
            ui::words(t, name, size::BODY, MEDIUM, t.text)
                .grow(1.0)
                .a11y_hidden(),
        )
        .child(
            ui::plain(t, value, size::BODY, REGULAR, t.text_secondary)
                .wrap()
                .max_w(420.0)
                .a11y_hidden(),
        )
}

pub(super) fn page(s: &State, t: &ThemeTokens) -> El {
    let can = s.engine.capabilities().dmabuf_frames;
    let mode = mode(&s.gpu, can);
    let good = can && s.gpu.enabled && s.gpu.fallback_views.is_empty();
    let head = row()
        .w_full()
        .gap(sp(t, 8.0))
        .center_y()
        .child(
            col()
                .grow(1.0)
                .gap(4.0)
                .child(
                    ui::words(t, "Diagnostics", size::TITLE, STRONG, t.text)
                        .key("diagnostics-heading")
                        .role("heading"),
                )
                .child(
                    ui::plain(
                        t,
                        mode,
                        size::BODY,
                        REGULAR,
                        if good { t.accent } else { t.text_secondary },
                    )
                    .key("diagnostics-mode")
                    .role("status")
                    .label(mode),
                ),
        )
        .child(ui::button(
            t,
            "diagnostics-copy",
            "Copy all",
            Tone::Normal,
            copy,
        ));
    let mut body = col()
        .w_full()
        .max_w(sp(t, 760.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 24.0))
        .child(head);
    for (at, (group, facts)) in facts(s).into_iter().enumerate() {
        let mut part = col()
            .w_full()
            .gap(sp(t, 8.0))
            .child(ui::section_title(t, group))
            .child(ui::group(t, facts.into_iter().map(|fact| line(t, fact))));
        if at == 0 && can && (s.gpu.enabled || s.gpu.configured) {
            let again = |s: &mut State, tx: &mut Tx| {
                if s.retry_gpu_all_views() {
                    tx.wake_after(std::time::Duration::ZERO);
                }
            };
            let slow = |s: &mut State, tx: &mut Tx| {
                if s.force_cpu_for_all_views() {
                    tx.wake_after(std::time::Duration::ZERO);
                }
            };
            part = part.child(
                row()
                    .gap(sp(t, 8.0))
                    .child(ui::button(
                        t,
                        "diagnostics-retry-gpu",
                        "Try the GPU again",
                        Tone::Normal,
                        again,
                    ))
                    .child(ui::button(
                        t,
                        "diagnostics-use-cpu",
                        "Use the CPU",
                        Tone::Quiet,
                        slow,
                    )),
            );
        }
        body = body.child(part);
    }
    col()
        .key("diagnostics-page")
        .role("main")
        .label("Diagnostics")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}
