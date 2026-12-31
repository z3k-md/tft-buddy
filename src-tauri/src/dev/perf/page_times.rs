//! What the windows' pages time themselves (src/perf.ts), sent at each `events::PERF_BEAT`.

use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::WebviewWindow;
use ts_rs::TS;

/// One kind of thing a window timed since its last report.
#[derive(Debug, Deserialize, TS)]
pub struct UiSpan {
    kind: UiKind,
    /// Which: a component, a command, an input event, the script behind a slow frame.
    what: String,
    /// How long each took and how long ago it began, ms.
    calls: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum UiKind {
    Render,
    SlowFrame,
    Input,
    Call,
    /// Something Rust sent, from the frame of the game it's for.
    Paint,
}

impl UiKind {
    fn span(self) -> &'static str {
        match self {
            UiKind::Render => "ui.render",
            UiKind::SlowFrame => "ui.slow_frame",
            UiKind::Input => "ui.input",
            UiKind::Call => "ui.call",
            UiKind::Paint => "ui.paint",
        }
    }
}

/// Takes a window's timings.
// Async, so it never runs on the main thread.
#[tauri::command(rename_all = "snake_case")]
pub async fn perf_ui(window: WebviewWindow, spans: Vec<UiSpan>) {
    let now = Instant::now();
    let ms = |v: f64| Duration::try_from_secs_f64(v / 1000.0).unwrap_or_default();
    for span in spans {
        let tag = format!("{} {}", window.label(), span.what);
        for (took, ago) in span.calls {
            let started = now.checked_sub(ms(ago)).unwrap_or(now);
            buddy_perf::took_from(span.kind.span(), tag.clone(), started, ms(took));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_report_reads() {
        let spans: Vec<UiSpan> = serde_json::from_str(
            r#"[{"kind":"slow_frame","what":"onDrag","calls":[[62.5,1200]]}]"#,
        )
        .unwrap();
        assert_eq!(spans[0].kind.span(), "ui.slow_frame");
        assert_eq!(spans[0].calls, [(62.5, 1200.0)]);
    }
}
