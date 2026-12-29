//! Ukur presentasi GPUI tanpa memaksa render di dalam interval sampel.
use super::{
    Action, Duration, Flow, ReduceMotionPreference, Repos, check, set_reduce_motion_preference,
    shortcuts,
};

pub(super) async fn run(flow: &mut Flow<'_>, repos: &Repos) {
    let size = flow.with_window(|window, _| {
        window.activate_window();
        window.viewport_size()
    });
    let mut palette_ns = Vec::new();
    let settle = Duration::from_millis(350);
    flow.pause(settle).await;
    // Siapkan fokus dan pintasan sebelum mengambil selisih histogram.
    flow.press(shortcuts::PALETTE);
    flow.pause(settle).await;
    if !flow.palette_state().0 {
        check::fail("palette did not receive focus during warmup");
    }
    flow.press("escape");
    flow.pause(settle).await;
    for n in 1..=10 {
        flow.draw();
        if !flow.with_window(|w, _| w.is_window_active()) {
            check::fail("Gitok must remain in front during the palette benchmark");
        }
        let before = flow.with_window(|w, _| w.input_latency_snapshot());
        flow.dispatch_key(shortcuts::PALETTE);
        flow.pause(settle).await;
        let after = flow.with_window(|w, _| w.input_latency_snapshot());
        let mut sample = after.latency_histogram;
        sample.subtract(before.latency_histogram).unwrap();
        if sample.len() != 1 || before.mid_draw_events_dropped != after.mid_draw_events_dropped {
            check::fail(format_args!(
                "shortcut {n}: expected one frame, got {} ({} dropped inputs). Avoid other input",
                sample.len(),
                after.mid_draw_events_dropped - before.mid_draw_events_dropped
            ));
        }
        if !flow.palette_state().0 {
            check::fail("palette did not receive focus");
        }
        palette_ns.push(sample.value_at_quantile(0.5));
        flow.dispatch_key("escape");
        flow.pause(settle).await;
        if flow.palette_state().0 {
            check::fail("palette still focused");
        }
    }

    flow.with(|_, _, cx| set_reduce_motion_preference(ReduceMotionPreference::Allow, cx));
    flow.slow_down(&["project ", " fetch "]);
    flow.select(&repos.root);
    flow.with(|this, window, cx| this.act_here(Some(Action::Fetch), window, cx));
    flow.progress(&repos.root).await;
    flow.pause(Duration::from_millis(200)).await;
    let refresh = flow.with_window(|w, cx| w.refresh_interval(cx));
    let before = flow.with_window(|w, _| w.frame_duration_snapshot());
    let start = std::time::Instant::now();
    flow.pause(Duration::from_secs(1)).await;
    let elapsed = start.elapsed();
    let after = flow.with_window(|w, cx| {
        if !w.is_window_active() {
            check::fail("Gitok lost focus while fetching");
        }
        if w.refresh_interval(cx) != refresh {
            check::fail("keep Gitok active on the same display");
        }
        w.frame_duration_snapshot()
    });
    let mut draws = after.draw_duration_histogram;
    draws.subtract(before.draw_duration_histogram).unwrap();
    let mut intervals = after.present_interval_histogram;
    intervals
        .subtract(before.present_interval_histogram)
        .unwrap();
    if intervals.is_empty() || !flow.with(|this, _, _| this.operations.shown(&repos.root).is_some())
    {
        check::fail("no active animation sample; keep the Gitok window in front");
    }
    flow.idle().await;
    flow.slow_finished().await;
    let buckets: Vec<_> = intervals
        .iter_recorded()
        .map(|entry| {
            (
                entry.value_iterated_to(),
                entry.count_since_last_iteration(),
            )
        })
        .collect();
    println!(
        "GITOK_RESULT {}",
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "viewport": format!("{size:?}"),
            "refresh_ns": refresh.map(|d| d.as_nanos()), "sample_ns": elapsed.as_nanos(),
            "draws": draws.len(), "draw_p95_ns": (!draws.is_empty()).then(|| draws.value_at_quantile(0.95)),
            "palette_ns": palette_ns, "fetch_intervals_ns": buckets,
        })
    );
}
