use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    LLMHF_INJECTED, LLMHF_LOWER_IL_INJECTED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_XBUTTONDOWN, WM_XBUTTONUP,
};

const TRIPLE_CLICK_WINDOW_MS: u64 = 420;
const TRIPLE_CLICK_MAX_DISTANCE_PX: i32 = 12;
const HANDOFF_EXPIRY_MS: u64 = 500;
const ORPHAN_UP_EXPIRY_MS: u64 = 2_000;
pub(super) const INJECTED_EVENT_MASK: u32 = LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum MouseTriggerMode {
    Off = 0,
    TripleLeft = 1,
    MiddleClick = 2,
    SideButton = 3,
}

impl MouseTriggerMode {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "off" => Ok(Self::Off),
            "tripleLeft" => Ok(Self::TripleLeft),
            "middleClick" => Ok(Self::MiddleClick),
            "sideButton" => Ok(Self::SideButton),
            _ => Err("Unknown mouse trigger mode.".into()),
        }
    }

    pub(super) fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::TripleLeft,
            2 => Self::MiddleClick,
            3 => Self::SideButton,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TriggerButton {
    Left,
    Middle,
    XButton(u16),
}

impl TriggerButton {
    pub(super) fn matches_down(self, message: u32, mouse_data: u32) -> bool {
        match self {
            Self::Left => message == WM_LBUTTONDOWN,
            Self::Middle => message == WM_MBUTTONDOWN,
            Self::XButton(id) => message == WM_XBUTTONDOWN && xbutton_id(mouse_data) == Some(id),
        }
    }

    pub(super) fn matches_up(self, message: u32, mouse_data: u32) -> bool {
        match self {
            Self::Left => message == WM_LBUTTONUP,
            Self::Middle => message == WM_MBUTTONUP,
            Self::XButton(id) => message == WM_XBUTTONUP && xbutton_id(mouse_data) == Some(id),
        }
    }
}

pub(super) fn xbutton_id(mouse_data: u32) -> Option<u16> {
    let id = ((mouse_data >> 16) & 0xFFFF) as u16;
    matches!(id, 1 | 2).then_some(id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PendingTriggerHandoff {
    pub(super) id: u32,
    pub(super) button: TriggerButton,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) current_x: i32,
    pub(super) current_y: i32,
    pub(super) released_early: bool,
    pub(super) moved_before_release: bool,
    pub(super) cancelled_early: bool,
    pub(super) right_held_early: bool,
    pub(super) scrolled_early: bool,
    pub(super) wheel_ticks_early: u32,
    pub(super) last_wheel_delta_early: i16,
    pub(super) started_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MouseEvent {
    pub(super) message: u32,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) mouse_data: u32,
    pub(super) flags: u32,
    pub(super) own_window: bool,
    pub(super) now: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TriggerDecision {
    pub(super) swallow: bool,
    pub(super) fired_handoff_id: Option<u32>,
}

impl TriggerDecision {
    pub(super) const PASS: Self = Self {
        swallow: false,
        fired_handoff_id: None,
    };
}

pub(super) struct MouseTriggerDetector {
    mode: MouseTriggerMode,
    click_count: u8,
    last_click: Option<(i32, i32, Instant)>,
    next_handoff_id: u32,
    pending: Option<PendingTriggerHandoff>,
    orphan_up: Option<(TriggerButton, Instant)>,
    orphan_right_up: Option<Instant>,
}

impl MouseTriggerDetector {
    pub(super) const fn new() -> Self {
        Self {
            mode: MouseTriggerMode::Off,
            click_count: 0,
            last_click: None,
            next_handoff_id: 1,
            pending: None,
            orphan_up: None,
            orphan_right_up: None,
        }
    }

    pub(super) fn set_mode(&mut self, mode: MouseTriggerMode) {
        self.mode = mode;
        self.reset_clicks();
        if mode == MouseTriggerMode::Off {
            self.pending = None;
            self.orphan_up = None;
            self.orphan_right_up = None;
        }
    }

    pub(super) fn reset_clicks(&mut self) {
        self.click_count = 0;
        self.last_click = None;
    }

    pub(super) fn has_pending_handoff(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn has_orphan_up(&self) -> bool {
        self.orphan_up.is_some() || self.orphan_right_up.is_some()
    }

    fn allocate_handoff_id(&mut self) -> u32 {
        let id = self.next_handoff_id;
        self.next_handoff_id = id.wrapping_add(1);
        if self.next_handoff_id == 0 {
            self.next_handoff_id = 1;
        }
        id
    }

    fn begin_handoff(&mut self, button: TriggerButton, x: i32, y: i32, now: Instant) -> u32 {
        let id = self.allocate_handoff_id();
        self.pending = Some(PendingTriggerHandoff {
            id,
            button,
            start_x: x,
            start_y: y,
            current_x: x,
            current_y: y,
            released_early: false,
            moved_before_release: false,
            cancelled_early: false,
            right_held_early: false,
            scrolled_early: false,
            wheel_ticks_early: 0,
            last_wheel_delta_early: 0,
            started_at: now,
        });
        id
    }

    pub(super) fn expire_stale(&mut self, now: Instant) {
        if let Some(handoff) = self.pending
            && now.saturating_duration_since(handoff.started_at)
                > Duration::from_millis(HANDOFF_EXPIRY_MS)
        {
            self.pending = None;
            if !handoff.released_early {
                self.orphan_up = Some((handoff.button, now));
            }
            if handoff.right_held_early {
                self.orphan_right_up = Some(now);
            }
        }
        if let Some((_, since)) = self.orphan_up
            && now.saturating_duration_since(since) > Duration::from_millis(ORPHAN_UP_EXPIRY_MS)
        {
            self.orphan_up = None;
        }
        if let Some(since) = self.orphan_right_up
            && now.saturating_duration_since(since) > Duration::from_millis(ORPHAN_UP_EXPIRY_MS)
        {
            self.orphan_right_up = None;
        }
    }

    pub(super) fn take_pending(&mut self, id: u32, now: Instant) -> Option<PendingTriggerHandoff> {
        self.expire_stale(now);
        if self
            .pending
            .as_ref()
            .is_some_and(|handoff| handoff.id == id)
        {
            self.pending.take()
        } else {
            None
        }
    }

    pub(super) fn abandon_pending(&mut self, id: u32, now: Instant) {
        if self
            .pending
            .as_ref()
            .is_some_and(|handoff| handoff.id == id)
            && let Some(handoff) = self.pending.take()
        {
            if !handoff.released_early {
                self.orphan_up = Some((handoff.button, now));
            }
            if handoff.right_held_early {
                self.orphan_right_up = Some(now);
            }
        }
    }

    pub(super) fn on_event(&mut self, event: MouseEvent) -> TriggerDecision {
        let MouseEvent {
            message,
            x,
            y,
            mouse_data,
            flags,
            own_window,
            now,
        } = event;
        if (flags & INJECTED_EVENT_MASK) != 0 {
            return TriggerDecision::PASS;
        }
        self.expire_stale(now);
        if let Some(ref mut handoff) = self.pending {
            return handle_pending_event(handoff, message, x, y, mouse_data);
        }
        if let Some((button, _)) = self.orphan_up
            && button.matches_up(message, mouse_data)
        {
            self.orphan_up = None;
            return TriggerDecision {
                swallow: true,
                fired_handoff_id: None,
            };
        }
        if self.orphan_right_up.is_some() && message == WM_RBUTTONUP {
            self.orphan_right_up = None;
            return TriggerDecision {
                swallow: true,
                fired_handoff_id: None,
            };
        }
        match self.mode {
            MouseTriggerMode::Off => TriggerDecision::PASS,
            MouseTriggerMode::TripleLeft => self.on_triple_left(message, x, y, own_window, now),
            MouseTriggerMode::MiddleClick if message == WM_MBUTTONDOWN && !own_window => {
                let id = self.begin_handoff(TriggerButton::Middle, x, y, now);
                TriggerDecision {
                    swallow: true,
                    fired_handoff_id: Some(id),
                }
            }
            MouseTriggerMode::SideButton if message == WM_XBUTTONDOWN && !own_window => {
                if let Some(button_id) = xbutton_id(mouse_data) {
                    let id = self.begin_handoff(TriggerButton::XButton(button_id), x, y, now);
                    TriggerDecision {
                        swallow: true,
                        fired_handoff_id: Some(id),
                    }
                } else {
                    TriggerDecision::PASS
                }
            }
            _ => TriggerDecision::PASS,
        }
    }

    fn on_triple_left(
        &mut self,
        message: u32,
        x: i32,
        y: i32,
        own_window: bool,
        now: Instant,
    ) -> TriggerDecision {
        match message {
            WM_LBUTTONDOWN => {
                if own_window {
                    self.reset_clicks();
                    return TriggerDecision::PASS;
                }
                let within_chain = self.last_click.is_some_and(|(lx, ly, lt)| {
                    now.saturating_duration_since(lt)
                        <= Duration::from_millis(TRIPLE_CLICK_WINDOW_MS)
                        && within_distance(lx, ly, x, y, TRIPLE_CLICK_MAX_DISTANCE_PX)
                });
                self.click_count = if within_chain {
                    self.click_count.saturating_add(1)
                } else {
                    1
                };
                if self.click_count >= 3 {
                    self.reset_clicks();
                    let id = self.begin_handoff(TriggerButton::Left, x, y, now);
                    TriggerDecision {
                        swallow: true,
                        fired_handoff_id: Some(id),
                    }
                } else {
                    self.last_click = Some((x, y, now));
                    TriggerDecision::PASS
                }
            }
            WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                self.reset_clicks();
                TriggerDecision::PASS
            }
            _ => TriggerDecision::PASS,
        }
    }
}

fn handle_pending_event(
    handoff: &mut PendingTriggerHandoff,
    message: u32,
    x: i32,
    y: i32,
    mouse_data: u32,
) -> TriggerDecision {
    if message == WM_MOUSEMOVE {
        if !handoff.released_early && (handoff.current_x != x || handoff.current_y != y) {
            handoff.moved_before_release = true;
        }
        handoff.current_x = x;
        handoff.current_y = y;
        return TriggerDecision::PASS;
    }
    if message == WM_MOUSEWHEEL {
        if !handoff.released_early {
            handoff.current_x = x;
            handoff.current_y = y;
            handoff.scrolled_early = true;
            handoff.wheel_ticks_early = handoff.wheel_ticks_early.wrapping_add(1);
            let delta = ((mouse_data >> 16) as u16) as i16;
            if delta != 0 {
                handoff.last_wheel_delta_early = delta;
            }
        }
        return TriggerDecision::PASS;
    }
    if handoff.button.matches_up(message, mouse_data) {
        if !handoff.released_early {
            handoff.released_early = true;
            handoff.current_x = x;
            handoff.current_y = y;
            return TriggerDecision {
                swallow: true,
                fired_handoff_id: None,
            };
        }
        return TriggerDecision::PASS;
    }
    if handoff.button.matches_down(message, mouse_data) && !handoff.released_early {
        return TriggerDecision {
            swallow: true,
            fired_handoff_id: None,
        };
    }
    if message == WM_RBUTTONDOWN {
        handoff.cancelled_early = true;
        handoff.right_held_early = true;
        return TriggerDecision {
            swallow: true,
            fired_handoff_id: None,
        };
    }
    if message == WM_RBUTTONUP && handoff.right_held_early {
        handoff.right_held_early = false;
        return TriggerDecision {
            swallow: true,
            fired_handoff_id: None,
        };
    }
    TriggerDecision::PASS
}

fn within_distance(x1: i32, y1: i32, x2: i32, y2: i32, max_px: i32) -> bool {
    let dx = i64::from(x2) - i64::from(x1);
    let dy = i64::from(y2) - i64::from(y1);
    let limit = i64::from(max_px);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= limit.saturating_mul(limit)
}

pub(super) fn should_skip_fast_path(
    message: u32,
    mode: MouseTriggerMode,
    pending: bool,
    orphan: bool,
) -> bool {
    if pending {
        return false;
    }
    if matches!(message, WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        return true;
    }
    if matches!(
        message,
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP
    ) {
        return !orphan;
    }
    if orphan {
        return false;
    }
    match mode {
        MouseTriggerMode::Off => true,
        MouseTriggerMode::TripleLeft => !matches!(
            message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ),
        MouseTriggerMode::MiddleClick => message != WM_MBUTTONDOWN,
        MouseTriggerMode::SideButton => message != WM_XBUTTONDOWN,
    }
}

pub(super) fn needs_own_window_lookup(message: u32, mode: MouseTriggerMode, pending: bool) -> bool {
    if pending {
        return false;
    }
    match mode {
        MouseTriggerMode::Off => false,
        MouseTriggerMode::TripleLeft => message == WM_LBUTTONDOWN,
        MouseTriggerMode::MiddleClick => message == WM_MBUTTONDOWN,
        MouseTriggerMode::SideButton => message == WM_XBUTTONDOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xbutton_data(button: u16) -> u32 {
        u32::from(button) << 16
    }

    fn event(
        message: u32,
        x: i32,
        y: i32,
        mouse_data: u32,
        flags: u32,
        own_window: bool,
        now: Instant,
    ) -> MouseEvent {
        MouseEvent {
            message,
            x,
            y,
            mouse_data,
            flags,
            own_window,
            now,
        }
    }

    #[test]
    fn triple_left_passes_first_two_clicks_and_fires_on_third_within_window_and_distance() {
        let mut detector = MouseTriggerDetector::new();
        detector.set_mode(MouseTriggerMode::TripleLeft);
        let t0 = Instant::now();

        let c1 = detector.on_event(event(WM_LBUTTONDOWN, 100, 100, 0, 0, false, t0));
        assert_eq!(c1, TriggerDecision::PASS);
        let c2 = detector.on_event(event(
            WM_LBUTTONDOWN,
            104,
            103,
            0,
            0,
            false,
            t0 + Duration::from_millis(180),
        ));
        assert_eq!(c2, TriggerDecision::PASS);
        let c3 = detector.on_event(event(
            WM_LBUTTONDOWN,
            106,
            105,
            0,
            0,
            false,
            t0 + Duration::from_millis(340),
        ));
        assert!(c3.swallow);
        let id = c3.fired_handoff_id.expect("third click fires handoff");

        let handoff = detector
            .take_pending(id, t0 + Duration::from_millis(350))
            .expect("handoff is claimable");
        assert_eq!(handoff.button, TriggerButton::Left);
        assert_eq!((handoff.start_x, handoff.start_y), (106, 105));
        assert!(!handoff.released_early);
        assert!(!handoff.moved_before_release);
        assert!(!handoff.cancelled_early);
    }

    #[test]
    fn triple_left_resets_on_timeout_distance_other_button_and_own_window() {
        let mut detector = MouseTriggerDetector::new();
        detector.set_mode(MouseTriggerMode::TripleLeft);
        let t0 = Instant::now();

        assert_eq!(
            detector.on_event(event(WM_LBUTTONDOWN, 100, 100, 0, 0, false, t0)),
            TriggerDecision::PASS
        );
        assert_eq!(
            detector.on_event(event(
                WM_LBUTTONDOWN,
                100,
                100,
                0,
                0,
                false,
                t0 + Duration::from_millis(100),
            )),
            TriggerDecision::PASS
        );
        assert_eq!(
            detector.on_event(event(
                WM_LBUTTONDOWN,
                100,
                100,
                0,
                0,
                false,
                t0 + Duration::from_millis(100 + TRIPLE_CLICK_WINDOW_MS + 1),
            )),
            TriggerDecision::PASS
        );

        let t1 = t0 + Duration::from_secs(2);
        detector.on_event(event(WM_LBUTTONDOWN, 200, 200, 0, 0, false, t1));
        detector.on_event(event(
            WM_LBUTTONDOWN,
            200,
            200,
            0,
            0,
            false,
            t1 + Duration::from_millis(80),
        ));
        assert_eq!(
            detector.on_event(event(
                WM_LBUTTONDOWN,
                213,
                200,
                0,
                0,
                false,
                t1 + Duration::from_millis(160),
            )),
            TriggerDecision::PASS
        );

        let t2 = t0 + Duration::from_secs(4);
        detector.on_event(event(WM_LBUTTONDOWN, 300, 300, 0, 0, false, t2));
        detector.on_event(event(
            WM_LBUTTONDOWN,
            300,
            300,
            0,
            0,
            false,
            t2 + Duration::from_millis(80),
        ));
        detector.on_event(event(
            WM_RBUTTONDOWN,
            300,
            300,
            0,
            0,
            false,
            t2 + Duration::from_millis(120),
        ));
        assert_eq!(
            detector.on_event(event(
                WM_LBUTTONDOWN,
                300,
                300,
                0,
                0,
                false,
                t2 + Duration::from_millis(160),
            )),
            TriggerDecision::PASS
        );

        let t3 = t0 + Duration::from_secs(6);
        detector.on_event(event(WM_LBUTTONDOWN, 400, 400, 0, 0, false, t3));
        detector.on_event(event(
            WM_LBUTTONDOWN,
            400,
            400,
            0,
            0,
            false,
            t3 + Duration::from_millis(80),
        ));
        assert_eq!(
            detector.on_event(event(
                WM_LBUTTONDOWN,
                400,
                400,
                0,
                0,
                true,
                t3 + Duration::from_millis(160),
            )),
            TriggerDecision::PASS
        );
        assert_eq!(
            detector.on_event(event(
                WM_LBUTTONDOWN,
                400,
                400,
                0,
                0,
                false,
                t3 + Duration::from_millis(240),
            )),
            TriggerDecision::PASS
        );
    }

    #[test]
    fn middle_and_side_buttons_fire_immediately_and_ignore_own_window_or_injected() {
        let mut detector = MouseTriggerDetector::new();
        let t0 = Instant::now();

        detector.set_mode(MouseTriggerMode::MiddleClick);
        assert_eq!(
            detector.on_event(event(WM_MBUTTONDOWN, 50, 50, 0, 0, true, t0)),
            TriggerDecision::PASS
        );
        assert_eq!(
            detector.on_event(event(WM_MBUTTONDOWN, 50, 50, 0, LLMHF_INJECTED, false, t0)),
            TriggerDecision::PASS
        );
        assert_eq!(
            detector.on_event(event(
                WM_MBUTTONDOWN,
                50,
                50,
                0,
                LLMHF_LOWER_IL_INJECTED,
                false,
                t0,
            )),
            TriggerDecision::PASS
        );
        let mid = detector.on_event(event(WM_MBUTTONDOWN, 50, 60, 0, 0, false, t0));
        assert!(mid.swallow);
        let mid_id = mid.fired_handoff_id.expect("middle click fires");
        let handoff = detector.take_pending(mid_id, t0).unwrap();
        assert_eq!(handoff.button, TriggerButton::Middle);

        detector.set_mode(MouseTriggerMode::SideButton);
        assert_eq!(
            detector.on_event(event(WM_XBUTTONDOWN, 80, 90, 0, 0, false, t0)),
            TriggerDecision::PASS
        );
        let side = detector.on_event(event(WM_XBUTTONDOWN, 80, 90, xbutton_data(2), 0, false, t0));
        assert!(side.swallow);
        let side_id = side.fired_handoff_id.expect("side button fires");
        let side_handoff = detector.take_pending(side_id, t0).unwrap();
        assert_eq!(side_handoff.button, TriggerButton::XButton(2));
    }

    #[test]
    fn pending_handoff_tracks_early_move_release_cancel_and_expiry() {
        let mut detector = MouseTriggerDetector::new();
        detector.set_mode(MouseTriggerMode::MiddleClick);
        let t0 = Instant::now();

        let id = detector
            .on_event(event(WM_MBUTTONDOWN, 100, 100, 0, 0, false, t0))
            .fired_handoff_id
            .unwrap();
        let moved = detector.on_event(event(
            WM_MOUSEMOVE,
            180,
            160,
            0,
            0,
            false,
            t0 + Duration::from_millis(10),
        ));
        assert!(!moved.swallow);
        let up = detector.on_event(event(
            WM_MBUTTONUP,
            185,
            165,
            0,
            0,
            false,
            t0 + Duration::from_millis(20),
        ));
        assert!(up.swallow);
        let handoff = detector
            .take_pending(id, t0 + Duration::from_millis(25))
            .unwrap();
        assert!(handoff.released_early);
        assert!(handoff.moved_before_release);
        assert_eq!((handoff.current_x, handoff.current_y), (185, 165));

        let t1 = t0 + Duration::from_secs(1);
        let cancel_id = detector
            .on_event(event(WM_MBUTTONDOWN, 200, 200, 0, 0, false, t1))
            .fired_handoff_id
            .unwrap();
        let rdown = detector.on_event(event(
            WM_RBUTTONDOWN,
            200,
            200,
            0,
            0,
            false,
            t1 + Duration::from_millis(5),
        ));
        assert!(rdown.swallow);
        let cancel_handoff = detector
            .take_pending(cancel_id, t1 + Duration::from_millis(10))
            .unwrap();
        assert!(cancel_handoff.cancelled_early);
        assert!(cancel_handoff.right_held_early);

        let t2 = t0 + Duration::from_secs(2);
        let stale_id = detector
            .on_event(event(WM_MBUTTONDOWN, 300, 300, 0, 0, false, t2))
            .fired_handoff_id
            .unwrap();
        assert!(
            detector
                .take_pending(stale_id, t2 + Duration::from_millis(HANDOFF_EXPIRY_MS + 1))
                .is_none()
        );
        let orphan_up = detector.on_event(event(
            WM_MBUTTONUP,
            300,
            300,
            0,
            0,
            false,
            t2 + Duration::from_millis(HANDOFF_EXPIRY_MS + 20),
        ));
        assert!(orphan_up.swallow);
    }

    #[test]
    fn fast_path_skips_idle_motion_and_unrelated_buttons_without_window_lookup() {
        assert!(should_skip_fast_path(
            WM_MOUSEMOVE,
            MouseTriggerMode::TripleLeft,
            false,
            false,
        ));
        assert!(should_skip_fast_path(
            WM_MOUSEWHEEL,
            MouseTriggerMode::MiddleClick,
            false,
            false,
        ));
        assert!(should_skip_fast_path(
            WM_LBUTTONDOWN,
            MouseTriggerMode::MiddleClick,
            false,
            false,
        ));
        assert!(!should_skip_fast_path(
            WM_MOUSEMOVE,
            MouseTriggerMode::MiddleClick,
            true,
            false,
        ));
        assert!(!needs_own_window_lookup(
            WM_MOUSEMOVE,
            MouseTriggerMode::TripleLeft,
            false,
        ));
        assert!(needs_own_window_lookup(
            WM_MBUTTONDOWN,
            MouseTriggerMode::MiddleClick,
            false,
        ));
    }
}
