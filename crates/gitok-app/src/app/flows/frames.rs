//! Ukur presentasi GPUI tanpa memaksa render di dalam interval sampel.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

use super::{
    Action, Duration, Flow, ReduceMotionPreference, Repos, check, set_reduce_motion_preference,
    shortcuts,
};

pub(super) async fn run(flow: &mut Flow<'_>, repos: &Repos) {
    // Activation is asynchronous. Wait for a stable foreground window without
    // repeatedly taking focus from the user. Reject even a brief loss of
    // focus between samples once measurement has begun.
    let changed = Rc::new(Cell::new(Instant::now()));
    let _watch = flow.with(|_, window, cx| {
        let seen = changed.clone();
        let subscription =
            cx.observe_window_activation(window, move |_, _, _| seen.set(Instant::now()));
        window.activate_window();
        subscription
    });
    let start = Instant::now();
    loop {
        flow.pause(Duration::from_millis(100)).await;
        if flow.with_window(|w, _| w.is_window_active())
            && changed.get().elapsed() >= Duration::from_secs(1)
        {
            break;
        }
        if start.elapsed() >= Duration::from_secs(10) {
            check::fail("Gitok did not stay in front for one second before sampling");
        }
    }
    let began = changed.get();
    let size = flow.with_window(|window, _| window.viewport_size());
    let pacing = std::env::var("GITOK_FRAME_METRICS").as_deref() == Ok("pacing");
    let refresh = flow.with_window(|w, cx| w.refresh_interval(cx));
    let state = |w: &gpui_kit::Window, cx: &gpui_kit::App| {
        if !w.is_window_active() || w.refresh_interval(cx) != refresh {
            check::fail("keep Gitok active on the same display");
        }
        (
            format!("{:?}", cx.power_mode()),
            format!("{:?}", cx.thermal_state()),
        )
    };
    let conditions = flow.with_window(|w, cx| state(w, cx));
    let mut report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"), "viewport": format!("{size:?}"),
        "refresh_ns": refresh.map(|d| d.as_nanos()),
        "power": conditions.0, "thermal": conditions.1,
    });
    if pacing {
        report["callbacks"] = measure_callbacks(flow, false).await;
        report["redraw"] = measure_callbacks(flow, true).await;
    } else {
        report["palette_ns"] = palette(flow).await;
    }
    flow.pause(Duration::from_millis(350)).await;
    fetch(flow, repos, &mut report).await;
    if began != changed.get() {
        check::fail("Gitok focus changed during measurement");
    }
    if flow.with_window(|w, cx| state(w, cx)) != conditions {
        check::fail("power mode or thermal state changed during measurement");
    }
    println!("GITOK_RESULT {report}");
}

async fn palette(flow: &mut Flow<'_>) -> serde_json::Value {
    let mut palette_ns = Vec::new();
    let settle = Duration::from_millis(350);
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

    serde_json::json!(palette_ns)
}

// Satu rantai callback selama satu detik. Jangan memanggil refresh pada fase kontrol.
async fn measure_callbacks(flow: &mut Flow<'_>, redraw: bool) -> serde_json::Value {
    // Simpan referensi lemah agar callback tertunda tidak berpindah ke fase berikutnya.
    fn schedule(
        window: &gpui_kit::Window,
        times: std::rc::Weak<RefCell<Vec<Instant>>>,
        redraw: bool,
    ) {
        window.on_next_frame(move |w, _| {
            let Some(samples) = times.upgrade() else {
                return;
            };
            if !w.is_window_active() {
                check::fail("Gitok lost focus during the callback benchmark");
            }
            samples.borrow_mut().push(Instant::now());
            if redraw {
                w.refresh();
            }
            schedule(w, times, redraw);
        });
    }
    let times = Rc::new(RefCell::new(Vec::with_capacity(256)));
    let start = Instant::now();
    flow.with_window(|w, _| schedule(w, Rc::downgrade(&times), redraw));
    flow.pause(Duration::from_secs(1)).await;
    let elapsed = start.elapsed();
    let offsets: Vec<_> = times
        .borrow()
        .iter()
        .map(|time| (*time - start).as_nanos())
        .collect();
    serde_json::json!({"duration_ns": elapsed.as_nanos(), "offsets_ns": offsets})
}

async fn fetch(flow: &mut Flow<'_>, repos: &Repos, report: &mut serde_json::Value) {
    flow.with(|_, _, cx| set_reduce_motion_preference(ReduceMotionPreference::Allow, cx));
    flow.slow_down(&["project ", " fetch "]);
    flow.select(&repos.root);
    flow.with(|this, window, cx| this.act_here(Some(Action::Fetch), window, cx));
    flow.progress(&repos.root).await;
    flow.pause(Duration::from_millis(200)).await;
    let refresh = flow.with_window(|w, cx| w.refresh_interval(cx));
    let before = flow.with_window(|w, _| w.frame_duration_snapshot());
    let start = Instant::now();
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
    report["sample_ns"] = serde_json::json!(elapsed.as_nanos());
    report["draws"] = draws.len().into();
    report["draw_p95_ns"] = (!draws.is_empty())
        .then(|| draws.value_at_quantile(0.95))
        .into();
    report["fetch_intervals_ns"] = serde_json::json!(buckets);
}
