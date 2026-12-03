use super::{
    image::{MAX_EDGE, MAX_PIXELS, capture_monitor_bgra, monitor_bounds_at},
    region_scroll::{RegionScrollCanvas, ScrollSampleContext},
    region_state::{RegionRect, SelectionState},
};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

const ACTIVE_SAMPLE_MS: u64 = 45;
const PASSIVE_SAMPLE_MS: u64 = 65;
const MIN_SAMPLE_GAP_MS: u64 = 25;
const EXPLICIT_INERTIA_MS: u64 = 550;

#[derive(Clone, Copy)]
pub(super) struct ScrollVisualUpdate {
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) visual_start_y: i32,
    pub(super) scrolled: bool,
}

struct WorkerState {
    active: bool,
    stop: bool,
    session_gen: u64,
    start_x: i32,
    start_y: i32,
    current_x: i32,
    current_y: i32,
    pending_wheel_delta: i32,
    last_wheel_delta: i16,
    wheel_ticks: u32,
    last_explicit_at: Option<Instant>,
    visual_update: Option<ScrollVisualUpdate>,
    detected_scroll: bool,
}

impl WorkerState {
    const fn new() -> Self {
        Self {
            active: false,
            stop: false,
            session_gen: 0,
            start_x: 0,
            start_y: 0,
            current_x: 0,
            current_y: 0,
            pending_wheel_delta: 0,
            last_wheel_delta: 0,
            wheel_ticks: 0,
            last_explicit_at: None,
            visual_update: None,
            detected_scroll: false,
        }
    }

    fn reset_drag_session(&mut self) {
        self.session_gen = self.session_gen.wrapping_add(1);
        self.pending_wheel_delta = 0;
        self.last_wheel_delta = 0;
        self.wheel_ticks = 0;
        self.last_explicit_at = None;
        self.visual_update = None;
        self.detected_scroll = false;
    }
}

struct WorkerShared {
    state: Mutex<WorkerState>,
    wake: Condvar,
}

pub(super) struct RegionScrollWorker {
    shared: Arc<WorkerShared>,
    handle: Option<JoinHandle<Option<RegionScrollCanvas>>>,
}

impl RegionScrollWorker {
    pub(super) fn start(hwnd: HWND, notify_message: u32) -> Self {
        let shared = Arc::new(WorkerShared {
            state: Mutex::new(WorkerState::new()),
            wake: Condvar::new(),
        });
        let worker_shared = Arc::clone(&shared);
        let raw_hwnd = hwnd as isize;
        let handle = thread::spawn(move || run_worker(worker_shared, raw_hwnd, notify_message));
        Self {
            shared,
            handle: Some(handle),
        }
    }

    pub(super) fn sync_selection(&self, selection: SelectionState, wheel_delta: i32) {
        let Ok(mut guard) = self.shared.state.lock() else {
            return;
        };
        let mut should_wake = false;
        if !guard.active || guard.start_x != selection.start_x || guard.start_y != selection.start_y
        {
            guard.reset_drag_session();
            guard.active = true;
            guard.start_x = selection.start_x;
            guard.start_y = selection.start_y;
            should_wake = true;
        }
        guard.current_x = selection.current_x;
        guard.current_y = selection.current_y;
        if wheel_delta != 0 {
            if guard.pending_wheel_delta != 0
                && guard.pending_wheel_delta.signum() != wheel_delta.signum()
            {
                guard.pending_wheel_delta = wheel_delta;
            } else {
                guard.pending_wheel_delta = guard.pending_wheel_delta.saturating_add(wheel_delta);
            }
            should_wake = true;
        }
        if selection.wheel_ticks != guard.wheel_ticks {
            guard.wheel_ticks = selection.wheel_ticks;
            if selection.last_wheel_delta != 0 {
                guard.last_wheel_delta = selection.last_wheel_delta;
            }
            guard.last_explicit_at = Some(Instant::now());
            should_wake = true;
        } else if selection.last_wheel_delta != 0 && guard.last_wheel_delta == 0 {
            guard.last_wheel_delta = selection.last_wheel_delta;
        }
        drop(guard);
        if should_wake {
            self.shared.wake.notify_one();
        }
    }

    pub(super) fn pause(&self) {
        if let Ok(mut guard) = self.shared.state.lock()
            && guard.active
        {
            guard.active = false;
            guard.reset_drag_session();
        }
    }

    pub(super) fn latest_visual_update(&self) -> Option<ScrollVisualUpdate> {
        self.shared
            .state
            .lock()
            .ok()
            .and_then(|guard| guard.visual_update)
    }

    pub(super) fn finish(mut self) -> (Option<RegionScrollCanvas>, bool) {
        let detected = if let Ok(mut guard) = self.shared.state.lock() {
            guard.stop = true;
            guard.detected_scroll
        } else {
            false
        };
        self.shared.wake.notify_all();
        let canvas = self
            .handle
            .take()
            .and_then(|handle| handle.join().ok())
            .flatten();
        let scrolled = detected
            || canvas
                .as_ref()
                .is_some_and(RegionScrollCanvas::has_scrolled);
        (canvas, scrolled)
    }
}

impl Drop for RegionScrollWorker {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.shared.state.lock() {
            guard.stop = true;
        }
        self.shared.wake.notify_all();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct WorkerSampleInput {
    session_gen: u64,
    start_x: i32,
    start_y: i32,
    current_x: i32,
    current_y: i32,
    pending_wheel_delta: i32,
    last_wheel_delta: i16,
    explicit_scroll: bool,
}

fn run_worker(
    shared: Arc<WorkerShared>,
    raw_hwnd: isize,
    notify_message: u32,
) -> Option<RegionScrollCanvas> {
    let mut canvas: Option<RegionScrollCanvas> = None;
    let mut init_attempted_gen: Option<u64> = None;
    let mut last_sample_at: Option<Instant> = None;
    let mut last_notified_anchor: Option<(u64, i32, bool)> = None;

    loop {
        let task = {
            let Ok(mut guard) = shared.state.lock() else {
                return canvas;
            };
            loop {
                if guard.stop {
                    return canvas;
                }
                if !guard.active {
                    canvas = None;
                    init_attempted_gen = None;
                    last_sample_at = None;
                    let Ok(next_guard) = shared.wake.wait(guard) else {
                        return None;
                    };
                    guard = next_guard;
                    continue;
                }
                let needs_init = init_attempted_gen != Some(guard.session_gen);
                if !needs_init && canvas.is_none() {
                    let Ok(next_guard) = shared.wake.wait(guard) else {
                        return None;
                    };
                    guard = next_guard;
                    continue;
                }
                let now = Instant::now();
                let explicit_active = guard.pending_wheel_delta != 0
                    || guard.last_explicit_at.is_some_and(|at| {
                        now.saturating_duration_since(at)
                            <= Duration::from_millis(EXPLICIT_INERTIA_MS)
                    });
                let wait_duration = if needs_init {
                    Duration::ZERO
                } else {
                    let target_gap = Duration::from_millis(if explicit_active {
                        ACTIVE_SAMPLE_MS
                    } else {
                        PASSIVE_SAMPLE_MS
                    });
                    let min_gap = Duration::from_millis(MIN_SAMPLE_GAP_MS);
                    let desired = if guard.pending_wheel_delta != 0 {
                        min_gap
                    } else {
                        target_gap
                    };
                    match last_sample_at {
                        Some(at) => desired.saturating_sub(now.saturating_duration_since(at)),
                        None => Duration::ZERO,
                    }
                };
                if wait_duration.is_zero() {
                    break WorkerSampleInput {
                        session_gen: guard.session_gen,
                        start_x: guard.start_x,
                        start_y: guard.start_y,
                        current_x: guard.current_x,
                        current_y: guard.current_y,
                        pending_wheel_delta: guard.pending_wheel_delta,
                        last_wheel_delta: guard.last_wheel_delta,
                        explicit_scroll: explicit_active,
                    };
                }
                let Ok((next_guard, _)) = shared.wake.wait_timeout(guard, wait_duration) else {
                    return canvas;
                };
                guard = next_guard;
            }
        };

        if init_attempted_gen != Some(task.session_gen) {
            canvas = None;
            init_attempted_gen = Some(task.session_gen);
            let monitor = monitor_bounds_at(task.start_x, task.start_y);
            if let Ok(initial) = capture_monitor_bgra(monitor) {
                canvas = Some(RegionScrollCanvas::new_bgra(
                    monitor,
                    initial,
                    MAX_EDGE as usize,
                    MAX_PIXELS as usize,
                ));
            }
            last_sample_at = Some(Instant::now());
            continue;
        }

        let Some(active_canvas) = canvas.as_mut() else {
            continue;
        };
        last_sample_at = Some(Instant::now());
        let Ok(frame) = capture_monitor_bgra(active_canvas.monitor()) else {
            continue;
        };
        let selection_rect = Some(RegionRect::from_points(
            task.start_x,
            task.start_y,
            task.current_x,
            task.current_y,
        ));
        if !active_canvas.frame_differs(&frame, selection_rect) {
            continue;
        }
        let wheel_hint = if task.pending_wheel_delta != 0 {
            task.pending_wheel_delta
        } else if task.explicit_scroll {
            i32::from(task.last_wheel_delta)
        } else {
            0
        };
        let advanced = active_canvas.push_frame(
            frame,
            ScrollSampleContext {
                selection: selection_rect,
                start_x: task.start_x,
                start_y: task.start_y,
                wheel_hint,
                explicit_scroll: task.explicit_scroll,
            },
        );
        if !advanced {
            continue;
        }
        let anchor_y = active_canvas.visual_anchor_y(task.start_y);
        let scrolled = active_canvas.has_scrolled();
        let should_post = if let Ok(mut guard) = shared.state.lock() {
            if guard.stop || guard.session_gen != task.session_gen {
                false
            } else {
                if task.pending_wheel_delta != 0 {
                    guard.pending_wheel_delta = guard
                        .pending_wheel_delta
                        .saturating_sub(task.pending_wheel_delta);
                }
                if scrolled {
                    guard.detected_scroll = true;
                }
                guard.visual_update = Some(ScrollVisualUpdate {
                    start_x: task.start_x,
                    start_y: task.start_y,
                    visual_start_y: anchor_y,
                    scrolled,
                });
                let key = (task.session_gen, anchor_y, scrolled);
                if last_notified_anchor != Some(key) {
                    last_notified_anchor = Some(key);
                    true
                } else {
                    false
                }
            }
        } else {
            false
        };
        if should_post && raw_hwnd != 0 {
            unsafe {
                PostMessageW(raw_hwnd as HWND, notify_message, 0, 0);
            }
        }
    }
}
