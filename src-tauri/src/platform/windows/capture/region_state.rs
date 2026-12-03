use super::mouse_trigger::{PendingTriggerHandoff, TriggerButton};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_SPACE, VK_UP},
    WindowsAndMessaging::{
        WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
        WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    },
};

const MIN_REGION_EDGE: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegionRect {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) right: i32,
    pub(super) bottom: i32,
}

impl RegionRect {
    pub(super) const fn from_points(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        let (left, right) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
        let (top, bottom) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub(super) const fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    pub(super) const fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    pub(super) fn clamp_to(self, bounds: Self) -> Self {
        Self {
            left: self.left.clamp(bounds.left, bounds.right),
            top: self.top.clamp(bounds.top, bounds.bottom),
            right: self.right.clamp(bounds.left, bounds.right),
            bottom: self.bottom.clamp(bounds.top, bounds.bottom),
        }
    }

    pub(super) const fn meets_minimum(self) -> bool {
        self.width() >= MIN_REGION_EDGE && self.height() >= MIN_REGION_EDGE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelectionPhase {
    Armed,
    HoldingTrigger,
    Dragging,
    Cancelling,
    Selected,
    Cancelled,
    TimedOut,
    ProtectionFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SelectionAction {
    pub(super) swallow: bool,
    pub(super) sync: bool,
    pub(super) finish: bool,
}

impl SelectionAction {
    pub(super) const PASS: Self = Self::new(false, false, false);
    const SYNC: Self = Self::new(false, true, false);
    const SWALLOW: Self = Self::new(true, false, false);
    const SWALLOW_SYNC: Self = Self::new(true, true, false);
    const SWALLOW_FINISH: Self = Self::new(true, true, true);

    const fn new(swallow: bool, sync: bool, finish: bool) -> Self {
        Self {
            swallow,
            sync,
            finish,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SelectionState {
    pub(super) phase: SelectionPhase,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) visual_start_y: i32,
    pub(super) current_x: i32,
    pub(super) current_y: i32,
    pub(super) scrolled: bool,
    pub(super) wheel_ticks: u32,
    pub(super) last_wheel_delta: i16,
    pub(super) trigger_button: Option<TriggerButton>,
    pub(super) hold_trigger: bool,
    pub(super) hold_left: bool,
    pub(super) hold_right: bool,
    pub(super) hold_escape: bool,
}

impl SelectionState {
    pub(super) const fn new() -> Self {
        Self::armed_at(0, 0)
    }

    pub(super) const fn armed_at(x: i32, y: i32) -> Self {
        Self {
            phase: SelectionPhase::Armed,
            start_x: x,
            start_y: y,
            visual_start_y: y,
            current_x: x,
            current_y: y,
            scrolled: false,
            wheel_ticks: 0,
            last_wheel_delta: 0,
            trigger_button: None,
            hold_trigger: false,
            hold_left: false,
            hold_right: false,
            hold_escape: false,
        }
    }

    pub(super) fn from_mouse_trigger(handoff: PendingTriggerHandoff) -> Self {
        let base = Self {
            start_x: handoff.start_x,
            start_y: handoff.start_y,
            visual_start_y: handoff.start_y,
            current_x: handoff.current_x,
            current_y: handoff.current_y,
            ..Self::new()
        };
        if handoff.cancelled_early {
            let hold_trigger = !handoff.released_early;
            let hold_right = handoff.right_held_early;
            return Self {
                phase: if hold_trigger || hold_right {
                    SelectionPhase::Cancelling
                } else {
                    SelectionPhase::Cancelled
                },
                trigger_button: hold_trigger.then_some(handoff.button),
                hold_trigger,
                hold_right,
                ..base
            };
        }
        if handoff.released_early {
            let rect = RegionRect::from_points(
                handoff.start_x,
                handoff.start_y,
                handoff.current_x,
                handoff.current_y,
            );
            return if handoff.moved_before_release && rect.meets_minimum() {
                Self {
                    phase: SelectionPhase::Selected,
                    ..base
                }
            } else {
                Self::armed_at(handoff.current_x, handoff.current_y)
            };
        }
        Self {
            phase: SelectionPhase::HoldingTrigger,
            scrolled: handoff.scrolled_early,
            wheel_ticks: handoff.wheel_ticks_early,
            last_wheel_delta: handoff.last_wheel_delta_early,
            trigger_button: Some(handoff.button),
            hold_trigger: true,
            ..base
        }
    }

    pub(super) const fn current_rect(self) -> RegionRect {
        RegionRect::from_points(self.start_x, self.start_y, self.current_x, self.current_y)
    }

    pub(super) const fn visual_rect(self) -> RegionRect {
        RegionRect::from_points(
            self.start_x,
            self.visual_start_y,
            self.current_x,
            self.current_y,
        )
    }

    pub(super) const fn meets_selection_minimum(self) -> bool {
        self.current_rect().meets_minimum()
            || self.visual_rect().meets_minimum()
            || (self.scrolled && self.current_rect().width() >= MIN_REGION_EDGE)
    }

    pub(super) fn update_scroll_anchor(&mut self, visual_start_y: i32) -> bool {
        if self.visual_start_y != visual_start_y {
            self.visual_start_y = visual_start_y;
            true
        } else {
            false
        }
    }

    const fn has_held_inputs(self) -> bool {
        self.hold_trigger || self.hold_left || self.hold_right || self.hold_escape
    }

    fn finish_cancel_if_released(&mut self) -> SelectionAction {
        let finish = !self.has_held_inputs();
        if finish {
            self.phase = SelectionPhase::Cancelled;
        }
        SelectionAction::new(true, false, finish)
    }

    fn enter_cancelling(&mut self) -> SelectionAction {
        self.phase = SelectionPhase::Cancelling;
        SelectionAction::SWALLOW_SYNC
    }

    #[cfg(test)]
    pub(super) fn on_mouse(&mut self, message: u32, x: i32, y: i32) -> SelectionAction {
        self.on_mouse_input(message, x, y, 0)
    }

    pub(super) fn on_mouse_input(
        &mut self,
        message: u32,
        x: i32,
        y: i32,
        mouse_data: u32,
    ) -> SelectionAction {
        if self
            .trigger_button
            .is_some_and(|button| button.matches_up(message, mouse_data))
        {
            match self.phase {
                SelectionPhase::HoldingTrigger if self.hold_trigger => {
                    self.hold_trigger = false;
                    self.trigger_button = None;
                    self.current_x = x;
                    self.current_y = y;
                    if self.meets_selection_minimum() || self.scrolled {
                        self.phase = SelectionPhase::Selected;
                        return SelectionAction::SWALLOW_FINISH;
                    }
                    *self = Self::armed_at(x, y);
                    return SelectionAction::SWALLOW_SYNC;
                }
                SelectionPhase::Cancelling if self.hold_trigger => {
                    self.hold_trigger = false;
                    self.trigger_button = None;
                    return self.finish_cancel_if_released();
                }
                _ => {}
            }
        }
        if self
            .trigger_button
            .is_some_and(|button| button.matches_down(message, mouse_data))
            && matches!(
                self.phase,
                SelectionPhase::HoldingTrigger | SelectionPhase::Cancelling
            )
        {
            self.hold_trigger = true;
            return SelectionAction::SWALLOW;
        }
        match message {
            WM_LBUTTONDOWN => match self.phase {
                SelectionPhase::Armed => {
                    *self = Self {
                        phase: SelectionPhase::Dragging,
                        hold_left: true,
                        ..Self::armed_at(x, y)
                    };
                    SelectionAction::SWALLOW_SYNC
                }
                SelectionPhase::HoldingTrigger
                | SelectionPhase::Dragging
                | SelectionPhase::Cancelling => {
                    self.hold_left = true;
                    SelectionAction::SWALLOW
                }
                _ => SelectionAction::PASS,
            },
            WM_MOUSEMOVE => {
                if matches!(
                    self.phase,
                    SelectionPhase::Armed
                        | SelectionPhase::HoldingTrigger
                        | SelectionPhase::Dragging
                ) {
                    self.current_x = x;
                    self.current_y = y;
                    SelectionAction::SYNC
                } else {
                    SelectionAction::PASS
                }
            }
            WM_MOUSEWHEEL => {
                if matches!(
                    self.phase,
                    SelectionPhase::HoldingTrigger | SelectionPhase::Dragging
                ) {
                    self.current_x = x;
                    self.current_y = y;
                    self.scrolled = true;
                    self.wheel_ticks = self.wheel_ticks.wrapping_add(1);
                    let delta = ((mouse_data >> 16) as u16) as i16;
                    if delta != 0 {
                        self.last_wheel_delta = delta;
                    }
                    SelectionAction::SYNC
                } else {
                    SelectionAction::PASS
                }
            }
            WM_LBUTTONUP => match self.phase {
                SelectionPhase::HoldingTrigger if self.hold_left => {
                    self.hold_left = false;
                    SelectionAction::SWALLOW
                }
                SelectionPhase::Dragging if self.hold_left => {
                    self.hold_left = false;
                    self.current_x = x;
                    self.current_y = y;
                    self.phase = if self.meets_selection_minimum() {
                        SelectionPhase::Selected
                    } else {
                        SelectionPhase::Cancelled
                    };
                    SelectionAction::SWALLOW_FINISH
                }
                SelectionPhase::Cancelling if self.hold_left => {
                    self.hold_left = false;
                    self.finish_cancel_if_released()
                }
                _ => SelectionAction::PASS,
            },
            WM_RBUTTONDOWN => match self.phase {
                SelectionPhase::Armed
                | SelectionPhase::HoldingTrigger
                | SelectionPhase::Dragging => {
                    self.hold_right = true;
                    self.enter_cancelling()
                }
                SelectionPhase::Cancelling => {
                    self.hold_right = true;
                    SelectionAction::SWALLOW
                }
                _ => SelectionAction::PASS,
            },
            WM_RBUTTONUP if self.phase == SelectionPhase::Cancelling && self.hold_right => {
                self.hold_right = false;
                self.finish_cancel_if_released()
            }
            _ => SelectionAction::PASS,
        }
    }

    pub(super) fn on_key(&mut self, message: u32, vk_code: u32) -> SelectionAction {
        if matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN)
            && matches!(
                self.phase,
                SelectionPhase::HoldingTrigger | SelectionPhase::Dragging
            )
            && let Some(delta) = scroll_key_delta(vk_code)
        {
            self.scrolled = true;
            self.wheel_ticks = self.wheel_ticks.wrapping_add(1);
            self.last_wheel_delta = delta;
            return SelectionAction::SYNC;
        }
        if vk_code != VK_ESCAPE as u32 {
            return SelectionAction::PASS;
        }
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN => match self.phase {
                SelectionPhase::Armed
                | SelectionPhase::HoldingTrigger
                | SelectionPhase::Dragging => {
                    self.hold_escape = true;
                    self.enter_cancelling()
                }
                SelectionPhase::Cancelling => {
                    self.hold_escape = true;
                    SelectionAction::SWALLOW
                }
                _ => SelectionAction::PASS,
            },
            WM_KEYUP | WM_SYSKEYUP
                if self.phase == SelectionPhase::Cancelling && self.hold_escape =>
            {
                self.hold_escape = false;
                self.finish_cancel_if_released()
            }
            _ => SelectionAction::PASS,
        }
    }

    pub(super) fn on_cancel_release_timeout(&mut self) -> bool {
        if self.phase == SelectionPhase::Cancelling {
            self.phase = SelectionPhase::Cancelled;
            true
        } else {
            false
        }
    }

    pub(super) fn on_deadline_timeout(&mut self) -> bool {
        if matches!(
            self.phase,
            SelectionPhase::Armed
                | SelectionPhase::HoldingTrigger
                | SelectionPhase::Dragging
                | SelectionPhase::Cancelling
        ) {
            self.phase = SelectionPhase::TimedOut;
            true
        } else {
            false
        }
    }
}

fn scroll_key_delta(vk_code: u32) -> Option<i16> {
    if vk_code == VK_DOWN as u32 || vk_code == VK_NEXT as u32 || vk_code == VK_SPACE as u32 {
        Some(-120)
    } else if vk_code == VK_UP as u32 || vk_code == VK_PRIOR as u32 {
        Some(120)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_rect_normalizes_all_drag_directions_and_clamps_virtual_screen() {
        let bounds = RegionRect {
            left: -1920,
            top: -1080,
            right: 2560,
            bottom: 1440,
        };
        let reverse = RegionRect::from_points(120, 480, -340, -60).clamp_to(bounds);
        assert_eq!(
            reverse,
            RegionRect {
                left: -340,
                top: -60,
                right: 120,
                bottom: 480,
            }
        );
        assert_eq!(reverse.width(), 460);
        assert_eq!(reverse.height(), 540);
        assert!(reverse.meets_minimum());

        let clipped = RegionRect::from_points(-2500, 100, -1800, 1600).clamp_to(bounds);
        assert_eq!(clipped.left, -1920);
        assert_eq!(clipped.right, -1800);
        assert_eq!(clipped.bottom, 1440);

        let tiny = RegionRect::from_points(10, 10, 13, 13);
        assert!(!tiny.meets_minimum());
    }

    #[test]
    fn selection_state_swallows_drag_clicks_without_blocking_cursor_motion() {
        let mut state = SelectionState::new();
        assert_eq!(state.on_mouse(WM_LBUTTONUP, 10, 10), SelectionAction::PASS);
        assert_eq!(state.phase, SelectionPhase::Armed);

        let down = state.on_mouse(WM_LBUTTONDOWN, 50, 60);
        assert!(down.swallow && down.sync && !down.finish);
        assert_eq!(state.phase, SelectionPhase::Dragging);

        let moved = state.on_mouse(WM_MOUSEMOVE, 250, 210);
        assert!(!moved.swallow && moved.sync && !moved.finish);
        assert_eq!(
            state.current_rect(),
            RegionRect {
                left: 50,
                top: 60,
                right: 250,
                bottom: 210,
            }
        );

        let up = state.on_mouse(WM_LBUTTONUP, 260, 220);
        assert!(up.swallow && up.finish);
        assert_eq!(state.phase, SelectionPhase::Selected);
    }

    #[test]
    fn tiny_drag_cancels_cleanly_without_leaking_click() {
        let mut state = SelectionState::new();
        assert!(state.on_mouse(WM_LBUTTONDOWN, 100, 100).swallow);
        let up = state.on_mouse(WM_LBUTTONUP, 102, 101);
        assert!(up.swallow && up.finish);
        assert_eq!(state.phase, SelectionPhase::Cancelled);
    }

    #[test]
    fn mouse_wheel_during_drag_passes_through_and_signals_scroll_sync() {
        let mut state = SelectionState::new();
        assert!(state.on_mouse(WM_LBUTTONDOWN, 100, 300).swallow);
        let wheel = state.on_mouse_input(WM_MOUSEWHEEL, 400, 301, ((-120i16 as u16) as u32) << 16);
        assert!(!wheel.swallow);
        assert!(wheel.sync);
        assert!(!wheel.finish);
        assert!(state.scrolled);
        assert_eq!(state.wheel_ticks, 1);
        assert_eq!(state.last_wheel_delta, -120);
        assert_eq!(state.phase, SelectionPhase::Dragging);
        assert_eq!(state.start_x, 100);
        assert_eq!(state.start_y, 300);

        assert!(state.update_scroll_anchor(120));
        assert_eq!(
            state.visual_rect(),
            RegionRect {
                left: 100,
                top: 120,
                right: 400,
                bottom: 301,
            }
        );
        let up = state.on_mouse(WM_LBUTTONUP, 400, 301);
        assert!(up.swallow && up.finish);
        assert_eq!(state.phase, SelectionPhase::Selected);
    }

    #[test]
    fn scroll_keys_during_drag_pass_through_and_record_scroll_direction() {
        let mut state = SelectionState::armed_at(100, 200);
        assert_eq!(
            state.on_key(WM_KEYDOWN, VK_DOWN as u32),
            SelectionAction::PASS
        );
        assert!(!state.scrolled);

        assert!(state.on_mouse(WM_LBUTTONDOWN, 100, 200).swallow);
        let down = state.on_key(WM_KEYDOWN, VK_NEXT as u32);
        assert!(!down.swallow && down.sync && !down.finish);
        assert!(state.scrolled);
        assert_eq!(state.wheel_ticks, 1);
        assert_eq!(state.last_wheel_delta, -120);

        let up = state.on_key(WM_KEYDOWN, VK_UP as u32);
        assert!(!up.swallow && up.sync && !up.finish);
        assert_eq!(state.wheel_ticks, 2);
        assert_eq!(state.last_wheel_delta, 120);
    }

    #[test]
    fn right_click_and_escape_swallow_both_down_and_up_including_held_drag() {
        let mut right = SelectionState::new();
        assert!(right.on_mouse(WM_LBUTTONDOWN, 20, 20).swallow);
        let rdown = right.on_mouse(WM_RBUTTONDOWN, 80, 80);
        assert!(rdown.swallow && rdown.sync && !rdown.finish);
        assert_eq!(right.phase, SelectionPhase::Cancelling);
        let rup = right.on_mouse(WM_RBUTTONUP, 80, 80);
        assert!(rup.swallow && !rup.finish);
        let lup = right.on_mouse(WM_LBUTTONUP, 80, 80);
        assert!(lup.swallow && lup.finish);
        assert_eq!(right.phase, SelectionPhase::Cancelled);

        let mut esc = SelectionState::new();
        assert_eq!(esc.on_key(WM_KEYDOWN, b'A' as u32), SelectionAction::PASS);
        let edown = esc.on_key(WM_KEYDOWN, VK_ESCAPE as u32);
        assert!(edown.swallow && edown.sync && !edown.finish);
        assert_eq!(esc.phase, SelectionPhase::Cancelling);
        let eup = esc.on_key(WM_KEYUP, VK_ESCAPE as u32);
        assert!(eup.swallow && eup.finish);
        assert_eq!(esc.phase, SelectionPhase::Cancelled);
    }

    #[test]
    fn armed_tracks_cursor_movement_for_crosshair_without_swallowing() {
        let mut state = SelectionState::armed_at(10, 20);
        let moved = state.on_mouse(WM_MOUSEMOVE, 140, 260);
        assert!(!moved.swallow && moved.sync && !moved.finish);
        assert_eq!(state.phase, SelectionPhase::Armed);
        assert_eq!((state.current_x, state.current_y), (140, 260));
    }

    #[test]
    fn holding_trigger_drag_selects_on_release_and_quick_tap_transitions_to_armed() {
        use std::time::Instant;
        use windows_sys::Win32::UI::WindowsAndMessaging::{WM_MBUTTONUP, WM_XBUTTONUP};

        let held_handoff = PendingTriggerHandoff {
            id: 1,
            button: TriggerButton::Middle,
            start_x: 100,
            start_y: 120,
            current_x: 100,
            current_y: 120,
            released_early: false,
            moved_before_release: false,
            cancelled_early: false,
            right_held_early: false,
            scrolled_early: false,
            wheel_ticks_early: 0,
            last_wheel_delta_early: 0,
            started_at: Instant::now(),
        };
        let mut drag = SelectionState::from_mouse_trigger(held_handoff);
        assert_eq!(drag.phase, SelectionPhase::HoldingTrigger);
        let moved = drag.on_mouse(WM_MOUSEMOVE, 260, 280);
        assert!(!moved.swallow && moved.sync && !moved.finish);
        let up = drag.on_mouse(WM_MBUTTONUP, 260, 280);
        assert!(up.swallow && up.sync && up.finish);
        assert_eq!(drag.phase, SelectionPhase::Selected);
        assert_eq!(
            drag.current_rect(),
            RegionRect {
                left: 100,
                top: 120,
                right: 260,
                bottom: 280,
            }
        );

        let mut tap = SelectionState::from_mouse_trigger(PendingTriggerHandoff {
            button: TriggerButton::XButton(1),
            ..held_handoff
        });
        assert_eq!(tap.phase, SelectionPhase::HoldingTrigger);
        let tap_up = tap.on_mouse_input(WM_XBUTTONUP, 102, 121, 1 << 16);
        assert!(tap_up.swallow && tap_up.sync && !tap_up.finish);
        assert_eq!(tap.phase, SelectionPhase::Armed);
        assert_eq!((tap.current_x, tap.current_y), (102, 121));

        assert!(tap.on_mouse(WM_LBUTTONDOWN, 300, 300).swallow);
        assert_eq!(tap.phase, SelectionPhase::Dragging);
        let finished = tap.on_mouse(WM_LBUTTONUP, 420, 440);
        assert!(finished.swallow && finished.finish);
        assert_eq!(tap.phase, SelectionPhase::Selected);
    }

    #[test]
    fn holding_trigger_supports_scroll_drag_and_clean_cancel() {
        use std::time::Instant;
        use windows_sys::Win32::UI::WindowsAndMessaging::WM_MBUTTONUP;

        let handoff = PendingTriggerHandoff {
            id: 2,
            button: TriggerButton::Middle,
            start_x: 100,
            start_y: 300,
            current_x: 320,
            current_y: 301,
            released_early: false,
            moved_before_release: true,
            cancelled_early: false,
            right_held_early: false,
            scrolled_early: false,
            wheel_ticks_early: 0,
            last_wheel_delta_early: 0,
            started_at: Instant::now(),
        };
        let mut scroll_state = SelectionState::from_mouse_trigger(handoff);
        let wheel =
            scroll_state.on_mouse_input(WM_MOUSEWHEEL, 320, 301, ((-120i16 as u16) as u32) << 16);
        assert!(!wheel.swallow && wheel.sync && !wheel.finish);
        assert!(scroll_state.scrolled);
        let up = scroll_state.on_mouse(WM_MBUTTONUP, 320, 301);
        assert!(up.swallow && up.finish);
        assert_eq!(scroll_state.phase, SelectionPhase::Selected);

        let mut cancel_state = SelectionState::from_mouse_trigger(handoff);
        let rdown = cancel_state.on_mouse(WM_RBUTTONDOWN, 200, 200);
        assert!(rdown.swallow && rdown.sync && !rdown.finish);
        assert_eq!(cancel_state.phase, SelectionPhase::Cancelling);
        let rup = cancel_state.on_mouse(WM_RBUTTONUP, 200, 200);
        assert!(rup.swallow && !rup.finish);
        let mup = cancel_state.on_mouse(WM_MBUTTONUP, 200, 200);
        assert!(mup.swallow && mup.finish);
        assert_eq!(cancel_state.phase, SelectionPhase::Cancelled);
    }

    #[test]
    fn from_mouse_trigger_handles_early_release_drag_tap_and_cancel() {
        use std::time::Instant;

        let base = PendingTriggerHandoff {
            id: 3,
            button: TriggerButton::Left,
            start_x: 50,
            start_y: 50,
            current_x: 50,
            current_y: 50,
            released_early: true,
            moved_before_release: false,
            cancelled_early: false,
            right_held_early: false,
            scrolled_early: false,
            wheel_ticks_early: 0,
            last_wheel_delta_early: 0,
            started_at: Instant::now(),
        };
        let early_tap = SelectionState::from_mouse_trigger(base);
        assert_eq!(early_tap.phase, SelectionPhase::Armed);

        let early_drag = SelectionState::from_mouse_trigger(PendingTriggerHandoff {
            current_x: 150,
            current_y: 160,
            moved_before_release: true,
            ..base
        });
        assert_eq!(early_drag.phase, SelectionPhase::Selected);

        let early_cancel_done = SelectionState::from_mouse_trigger(PendingTriggerHandoff {
            cancelled_early: true,
            ..base
        });
        assert_eq!(early_cancel_done.phase, SelectionPhase::Cancelled);

        let early_cancel_holding = SelectionState::from_mouse_trigger(PendingTriggerHandoff {
            released_early: false,
            cancelled_early: true,
            right_held_early: true,
            ..base
        });
        assert_eq!(early_cancel_holding.phase, SelectionPhase::Cancelling);
        assert!(early_cancel_holding.hold_trigger);
        assert!(early_cancel_holding.hold_right);
    }
}
