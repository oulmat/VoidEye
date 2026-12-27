use super::*;

fn output(id: &str, x: i32, refresh_hz: u32) -> MonitorInfo {
    MonitorInfo {
        id: id.into(),
        left: x,
        top: 0,
        width: 1920,
        height: 1080,
        refresh_hz,
        dpi: 96,
        primary: x == 0,
    }
}
fn controller() -> (PerformanceController, MonitorInfo, MonitorInfo, Instant) {
    let a = output("left", -1920, 60);
    let b = output("right", 0, 144);
    let mut p = PerformanceController::new();
    p.sync_monitors(&[a.clone(), b.clone()]);
    let t = Instant::now();
    p.poll(t, true, false);
    (p, a, b, t)
}

#[test]
fn signed_half_open_rect_and_one_pixel_holes() {
    let m = Rect::new(-200, -20, 0, 180);
    let l = Rect::new(-250, -20, -100, 180);
    let mut scratch = Default::default();
    assert!(union_covers(
        m,
        &[l, Rect::new(-100, -20, 20, 180)],
        &mut scratch
    ));
    assert!(!union_covers(
        m,
        &[l, l, Rect::new(-99, -20, 20, 180)],
        &mut scratch
    ));
    assert!(!union_covers(
        m,
        &[Rect::new(-200, -20, 0, 179)],
        &mut scratch
    ));
    assert!(!union_covers(Rect::default(), &[l], &mut scratch));
}

#[test]
fn rectangle_union_matches_a_pixel_oracle() {
    // Includes overlaps, offscreen fragments, uncovered L-shapes and empty rectangles.
    let m = Rect::new(-3, -2, 7, 5);
    let mut seed = 0x9E37_79B9u32;
    let mut n = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 20) % 21) as i32 - 6
    };
    let mut scratch = Default::default();
    for _ in 0..400 {
        let tiles = (0..12)
            .map(|_| {
                let x = n();
                let y = n();
                Rect::new(x, y, x + n().max(0), y + n().max(0))
            })
            .collect::<Vec<_>>();
        let oracle = (m.top..m.bottom).all(|y| {
            (m.left..m.right).all(|x| {
                tiles
                    .iter()
                    .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            })
        });
        assert_eq!(union_covers(m, &tiles, &mut scratch), oracle);
    }
}

#[test]
fn mode_caps_lower_refresh_limit_and_adaptive_idle() {
    let mut c = Config::default();
    c.fps_limit = 144;
    let idle = Duration::ZERO;
    c.performance_mode = PerformanceMode::High;
    assert_eq!(mode(&c, 144, idle), (144, 1.));
    assert_eq!(mode(&c, 120, idle).0, 120);
    assert_eq!(mode(&c, 59, idle).0, 59);
    assert_eq!(mode(&c, 0, idle).0, 60);
    c.fps_limit = 24;
    assert_eq!(mode(&c, 144, idle).0, 24);
    c.fps_limit = 144;
    c.performance_mode = PerformanceMode::Balanced;
    assert_eq!(mode(&c, 144, idle).0, 60);
    c.performance_mode = PerformanceMode::Eco;
    assert_eq!(mode(&c, 144, idle), (30, 0.55));
    assert_eq!(mode(&c, 144, Duration::from_secs(3)).0, 15);
    c.performance_mode = PerformanceMode::Adaptive;
    for (s, hz) in [(0, 120), (2, 60), (8, 30), (20, 15), (60, 15)] {
        assert_eq!(mode(&c, 144, Duration::from_secs(s)).0, hz);
    }
    c.quality = 0.1;
    assert_eq!(mode(&c, 144, idle).1, 0.1);
}

#[test]
fn only_fully_covered_monitor_stops_and_recovers() {
    let (mut p, a, b, t) = controller();
    let c = Config::default();
    p.outputs[0].vis.opaque = true;
    let left = p.frame_plan(&a, t, &c, Duration::ZERO, false);
    let right = p.frame_plan(&b, t, &c, Duration::ZERO, false);
    assert!(!left.draw && left.fps == 0 && right.draw);
    let s = p.snapshot(t);
    assert_eq!((s.active_monitors, s.paused_monitors), (1, 1));
    p.outputs[0].vis.opaque = false;
    assert!(p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
}

#[test]
fn gaming_accepts_borderless_without_ordinary_opaque_evidence() {
    let (mut p, a, b, t) = controller();
    let mut c = Config::default();
    p.outputs[0].vis.foreground_fullscreen = true;
    assert!(!p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
    assert!(p.frame_plan(&b, t, &c, Duration::ZERO, false).draw);
    c.gaming_mode = false;
    assert!(p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
    p.outputs[0].vis.opaque = true;
    assert!(!p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
}

#[test]
fn session_display_and_suspend_gates_are_independent() {
    let (mut p, a, _, t) = controller();
    let c = Config::default();
    let draw = |p: &mut PerformanceController| p.frame_plan(&a, t, &c, Duration::ZERO, false).draw;
    for evt in [
        DesktopEvent::PowerSuspend,
        DesktopEvent::SessionLock(true),
        DesktopEvent::MonitorPower(false),
        DesktopEvent::PowerResume,
        DesktopEvent::ShellRestarted,
        DesktopEvent::DisplayChanged,
        DesktopEvent::SessionLock(false),
    ] {
        p.handle_event(&evt);
        assert!(!draw(&mut p));
    }
    p.handle_event(&DesktopEvent::MonitorPower(true));
    assert!(draw(&mut p));
    assert!(!p.frame_plan(&a, t, &c, Duration::ZERO, true).draw);
    assert!(draw(&mut p));
    p.handle_event(&DesktopEvent::Quit);
    assert!(!draw(&mut p));
}

#[test]
fn fractional_deadlines_limits_and_no_catchup_burst() {
    let (mut p, _, a, t) = controller();
    let mut c = Config::default();
    c.fps_limit = 144;
    c.performance_mode = PerformanceMode::High;
    let mut count = 0;
    let mut now = t;
    while now < t + Duration::from_secs(1) {
        p.poll(now, true, false);
        let x = p.frame_plan(&a, now, &c, Duration::ZERO, false);
        if x.draw {
            count += 1;
        }
        let ms = p.next_wait_ms(now);
        assert!((1..=7).contains(&ms));
        now += Duration::from_millis(ms as u64);
    }
    assert_eq!(count, 144);
    let late = t + Duration::from_secs(2);
    assert!(p.frame_plan(&a, late, &c, Duration::ZERO, false).draw);
    assert!(!p.frame_plan(&a, late, &c, Duration::ZERO, false).draw);
    assert!(
        !p.frame_plan(
            &a,
            late + Duration::from_millis(6),
            &c,
            Duration::ZERO,
            false
        )
        .draw
    );
    assert!(
        p.frame_plan(
            &a,
            late + Duration::from_millis(7),
            &c,
            Duration::ZERO,
            false
        )
        .draw
    );
}

#[test]
fn no_stale_wake_when_paused_and_revived_output_is_immediately_due() {
    let (mut p, a, _, t) = controller();
    let c = Config::default();
    assert!(p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
    p.handle_event(&DesktopEvent::SessionLock(true));
    p.poll(t, false, false);
    assert!(!p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
    assert_eq!(p.next_wait_ms(t), 1000);
    p.handle_event(&DesktopEvent::SessionLock(false));
    p.poll(t, true, false);
    assert!(p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
    p.sync_monitors(&[]);
    assert!(!p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
}

/// Read-only diagnostic. No external process/title data is logged.
#[test]
#[cfg(windows)]
#[ignore = "opt-in real desktop visibility probe, never changes windows"]
fn benchmark_visibility_probe() {
    let mut v = Vec::with_capacity(MAX_TILES);
    let mut us = Vec::with_capacity(30);
    let cpu_before = native::usage().0;
    for _ in 0..30 {
        v.clear();
        let start = Instant::now();
        std::hint::black_box(native::windows(&mut v));
        us.push(start.elapsed().as_micros());
        std::thread::sleep(Duration::from_millis(100));
    }
    let cpu_after = native::usage().0;
    us.sort_unstable();
    println!("Enumeration only (30 samples): median {} us, p95 {} us; process CPU over full sampler {:.2} ms",
        us[15],us[28],cpu_after.unwrap_or_default().saturating_sub(cpu_before.unwrap_or_default()) as f64/10000.);
}

#[test]
fn stats_are_windowed_not_per_frame_and_are_zero_after_pause() {
    let (mut p, a, _, t) = controller();
    let c = Config::default();
    p.stats.since = t;
    for _ in 0..60 {
        p.record_frame(Duration::from_micros(500));
    }
    p.frame_plan(&a, t, &c, Duration::ZERO, false);
    assert_eq!(p.snapshot(t + Duration::from_millis(500)).fps, 0.);
    let s = p.snapshot(t + Duration::from_secs(1));
    assert_eq!(s.fps, 60.);
    assert!((s.frame_ms - 0.5).abs() < 0.0001);
    let s = p.snapshot(t + Duration::from_secs(2));
    assert_eq!((s.fps, s.frame_ms), (0., 0.));
    #[cfg(windows)]
    {
        assert!(s.memory_mb > 0.);
        assert!((0.0..=100.0).contains(&s.cpu_percent));
    }
}

#[test]
fn refresh_is_immediate_per_monitor_but_respects_hard_stops() {
    let (mut p, a, b, t) = controller();
    let c = Config {
        fps_limit: 1,
        ..Default::default()
    };
    let plan = |p: &mut PerformanceController, m: &MonitorInfo, pause| {
        p.frame_plan(m, t, &c, Duration::ZERO, pause).draw
    };
    for m in [&a, &b] {
        assert!(plan(&mut p, m, false));
        assert!(!plan(&mut p, m, false));
    }
    p.request_refresh();
    p.outputs[0].vis.opaque = true;
    for m in [&a, &b] {
        assert!(plan(&mut p, m, false));
        assert!(!plan(&mut p, m, false));
    }
    p.request_refresh();
    p.outputs[0].vis.foreground_fullscreen = true;
    assert!(!plan(&mut p, &a, false));
    assert!(plan(&mut p, &b, false));
    p.request_refresh();
    assert!(!plan(&mut p, &b, true));
    for e in [
        DesktopEvent::MonitorPower(false),
        DesktopEvent::SessionLock(true),
        DesktopEvent::PowerSuspend,
    ] {
        let (mut p, a, b, t) = controller();
        p.handle_event(&e);
        p.request_refresh();
        for m in [&a, &b] {
            assert!(!p.frame_plan(m, t, &c, Duration::ZERO, false).draw);
        }
        assert!(!p.needs_input(&c));
    }
}

#[test]
fn busy_swapchain_retries_only_the_edited_monitor() {
    let (mut p, a, b, t) = controller();
    let c = Config {
        fps_limit: 1,
        ..Default::default()
    };
    p.request_refresh();
    for m in [&a, &b] {
        assert!(p.frame_plan(m, t, &c, Duration::ZERO, false).draw);
    }
    p.retry_present(&a, t);
    assert!(!p.frame_plan(&a, t, &c, Duration::ZERO, false).draw);
    let next = t + Duration::from_millis(8);
    assert!(p.frame_plan(&a, next, &c, Duration::ZERO, false).draw);
    assert!(!p.frame_plan(&b, next, &c, Duration::ZERO, false).draw);
}
