use super::quick_preview_layout::compact_prompt_snippet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickPreviewTone {
    Working,
    Streaming,
    Attention,
    Completed,
    Stopped,
    Error,
}

impl QuickPreviewTone {
    const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Stopped | Self::Error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickPreviewTurn {
    pub prompt: String,
    pub answer_raw: String,
    pub answer_body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickPreviewSnapshot {
    pub run_id: u64,
    pub tone: QuickPreviewTone,
    pub status_label: String,
    pub body: String,
    pub has_answer: bool,
    pub turns: Vec<QuickPreviewTurn>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewNotice {
    pub text: String,
    pub is_error: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreviewTransition {
    pub changed: bool,
    pub became_visible: bool,
    pub became_hidden: bool,
}

impl PreviewTransition {
    const fn new(changed: bool, became_visible: bool, became_hidden: bool) -> Self {
        Self {
            changed,
            became_visible,
            became_hidden,
        }
    }
}

const FOLLOW_DEADZONE_PX: i32 = 4;
const HEADER_PROMPT_MAX_CHARS: usize = 36;

#[derive(Default)]
pub struct QuickPreviewController {
    pub restricted: bool,
    pub ui_hidden: bool,
    pub auto_show_enabled: bool,
    pub follow_cursor: bool,
    pub notch_expanded: bool,
    pub capture_protected: bool,
    pub visible: bool,
    pub anchor: Option<(i32, i32)>,
    pub content: Option<QuickPreviewSnapshot>,
    pub notice: Option<PreviewNotice>,
    pub scroll_offset_px: i32,
    pub max_scroll_px: i32,
    pub manual_scroll: bool,
    pub toggle_shortcut: String,
    pub insert_shortcut: String,
    pub viewed_turn_index: Option<usize>,
    last_auto_shown_run_id: u64,
    dismissed_run_id: Option<u64>,
}

impl QuickPreviewController {
    pub fn new() -> Self {
        Self {
            capture_protected: true,
            toggle_shortcut: "Ctrl+Alt+P".into(),
            insert_shortcut: "Ctrl+Alt+I".into(),
            ..Self::default()
        }
    }

    pub fn is_suppressed(&self) -> bool {
        self.restricted || self.ui_hidden
    }

    pub fn on_snapshot(
        &mut self,
        next: Option<QuickPreviewSnapshot>,
        cursor: (i32, i32),
    ) -> PreviewTransition {
        let was_visible = self.visible;
        let Some(item) = next else {
            let changed = self.content.is_some() || self.visible || self.notice.is_some();
            (self.content, self.notice, self.visible, self.anchor) = (None, None, false, None);
            (self.viewed_turn_index, self.dismissed_run_id) = (None, None);
            self.reset_scroll(true);
            return PreviewTransition::new(changed, false, was_visible);
        };

        let prev_run_id = self.content.as_ref().map(|prev| prev.run_id);
        let prev_tone = self.content.as_ref().map(|prev| prev.tone);
        let is_new_run = item.run_id != 0 && prev_run_id != Some(item.run_id);
        if is_new_run {
            self.reset_scroll(true);
            (self.viewed_turn_index, self.notice) = (None, None);
        } else if !self.manual_scroll
            && item.tone == QuickPreviewTone::Completed
            && matches!(
                prev_tone,
                Some(QuickPreviewTone::Working | QuickPreviewTone::Streaming)
            )
        {
            self.scroll_offset_px = 0;
        }
        if self
            .viewed_turn_index
            .is_some_and(|i| i >= item.turns.len())
        {
            self.viewed_turn_index = None;
        }
        if prev_tone != Some(item.tone) {
            self.notice = None;
        }
        if self.notch_expanded && item.run_id != 0 && item.tone.is_terminal() {
            self.last_auto_shown_run_id = item.run_id;
        }

        let should_auto_show = !self.is_suppressed()
            && self.auto_show_enabled
            && !self.notch_expanded
            && item.run_id != 0
            && self.dismissed_run_id != Some(item.run_id)
            && (!item.tone.is_terminal()
                || self.visible
                || item.run_id != self.last_auto_shown_run_id);
        if should_auto_show {
            if !self.visible {
                self.visible = true;
                self.anchor = Some(cursor);
            }
            self.last_auto_shown_run_id = item.run_id;
        }

        let content_changed = self.content.as_ref() != Some(&item);
        self.content = Some(item);
        PreviewTransition::new(
            content_changed || (was_visible != self.visible),
            !was_visible && self.visible,
            was_visible && !self.visible,
        )
    }

    pub fn on_toggle(&mut self, cursor: (i32, i32)) -> PreviewTransition {
        if self.is_suppressed() {
            return self
                .visible
                .then(|| self.hide_and_dismiss())
                .unwrap_or_default();
        }
        if self.visible {
            return self.hide_and_dismiss();
        }
        if self.content.is_none() {
            return PreviewTransition::default();
        }
        (self.visible, self.anchor) = (true, Some(cursor));
        (self.dismissed_run_id, self.notice) = (None, None);
        self.reset_scroll(false);
        PreviewTransition::new(true, true, false)
    }

    pub fn on_notch_expanded(&mut self, expanded: bool) -> PreviewTransition {
        self.notch_expanded = expanded;
        if expanded && self.visible {
            self.hide_and_dismiss()
        } else {
            PreviewTransition::default()
        }
    }

    pub fn on_set_auto_show(&mut self, enabled: bool) -> PreviewTransition {
        self.auto_show_enabled = enabled;
        PreviewTransition::default()
    }

    pub fn on_set_follow_cursor(&mut self, enabled: bool, cursor: (i32, i32)) -> PreviewTransition {
        if self.follow_cursor == enabled {
            return PreviewTransition::default();
        }
        self.follow_cursor = enabled;
        if enabled && self.visible {
            self.anchor = Some(cursor);
        }
        PreviewTransition::new(self.visible, false, false)
    }

    pub fn on_cursor_moved(&mut self, cursor: (i32, i32)) -> bool {
        if !self.visible || !self.follow_cursor {
            return false;
        }
        if self.anchor.is_some_and(|(ax, ay)| {
            (cursor.0 - ax).abs() < FOLLOW_DEADZONE_PX && (cursor.1 - ay).abs() < FOLLOW_DEADZONE_PX
        }) {
            return false;
        }
        self.anchor = Some(cursor);
        true
    }

    pub fn should_track_cursor(&self) -> bool {
        self.visible && self.follow_cursor
    }

    pub fn on_set_capture_protection(&mut self, enabled: bool) -> PreviewTransition {
        let changed = self.capture_protected != enabled;
        self.capture_protected = enabled;
        PreviewTransition::new(changed, false, false)
    }

    pub fn on_set_shortcuts(
        &mut self,
        toggle: Option<String>,
        insert: Option<String>,
    ) -> PreviewTransition {
        let mut changed = false;
        for (slot, next) in [
            (&mut self.toggle_shortcut, toggle),
            (&mut self.insert_shortcut, insert),
        ] {
            if let Some(label) = next.filter(|v| !v.trim().is_empty() && *slot != *v) {
                (*slot, changed) = (label, true);
            }
        }
        PreviewTransition::new(changed, false, false)
    }

    pub fn on_insert_succeeded(&mut self) -> PreviewTransition {
        if self.visible {
            return self.hide_and_dismiss();
        }
        self.notice = None;
        PreviewTransition::default()
    }

    pub fn on_insert_failed(&mut self, reason: String, cursor: (i32, i32)) -> PreviewTransition {
        if self.is_suppressed() {
            return PreviewTransition::default();
        }
        let was_visible = self.visible;
        self.notice = Some(PreviewNotice {
            text: reason,
            is_error: true,
        });
        if !self.visible {
            (self.visible, self.anchor) = (true, Some(cursor));
            self.reset_scroll(false);
        }
        PreviewTransition::new(true, !was_visible, false)
    }

    pub fn on_notice(&mut self, text: String, is_error: bool) -> PreviewTransition {
        self.notice = Some(PreviewNotice { text, is_error });
        PreviewTransition::new(self.visible, false, false)
    }

    pub fn on_open_for_followup(&mut self, cursor: (i32, i32)) -> PreviewTransition {
        if self.is_suppressed() || self.notch_expanded || self.visible {
            return PreviewTransition::default();
        }
        self.dismissed_run_id = None;
        (self.visible, self.anchor) = (true, Some(cursor));
        self.reset_scroll(false);
        PreviewTransition::new(true, true, false)
    }

    pub fn turn_count(&self) -> usize {
        self.content.as_ref().map_or(0, |item| item.turns.len())
    }

    pub fn active_turn_index(&self) -> Option<usize> {
        let count = self.turn_count();
        (count > 0).then(|| self.viewed_turn_index.unwrap_or(count - 1).min(count - 1))
    }

    fn history_turn(&self) -> Option<(usize, &QuickPreviewTurn)> {
        let turns = &self.content.as_ref()?.turns;
        let idx = self
            .viewed_turn_index
            .filter(|&i| turns.len() > 1 && i + 1 < turns.len())?;
        Some((idx, &turns[idx]))
    }

    pub fn is_viewing_history_turn(&self) -> bool {
        self.history_turn().is_some()
    }

    pub fn on_step_turn(&mut self, delta: isize) -> bool {
        let count = self.turn_count();
        if !self.visible || count <= 1 {
            return false;
        }
        let current = self.active_turn_index().unwrap_or(count - 1) as isize;
        let next = (current + delta).clamp(0, (count - 1) as isize) as usize;
        if next == current as usize {
            return false;
        }
        self.viewed_turn_index = (next + 1 < count).then_some(next);
        self.reset_scroll(false);
        self.notice = None;
        true
    }

    pub fn displayed_header(&self) -> String {
        let Some(content) = &self.content else {
            return "Otto".into();
        };
        let count = content.turns.len();
        if let Some((idx, turn)) = self.history_turn() {
            let snippet = compact_prompt_snippet(&turn.prompt, HEADER_PROMPT_MAX_CHARS);
            return if snippet.is_empty() {
                format!("Turn {}/{}", idx + 1, count)
            } else {
                format!("Turn {}/{} · {}", idx + 1, count, snippet)
            };
        }
        if count > 1 {
            return format!("{} · Turn {}/{}", content.status_label, count, count);
        }
        content.status_label.clone()
    }

    pub fn displayed_body(&self) -> &str {
        self.history_turn()
            .map(|(_, turn)| turn.answer_body.as_str())
            .or_else(|| self.content.as_ref().map(|item| item.body.as_str()))
            .unwrap_or("")
    }

    pub fn displayed_raw_answer(&self) -> Option<String> {
        if let Some((_, turn)) = self.history_turn() {
            return Some(turn.answer_raw.clone());
        }
        let c = self.content.as_ref().filter(|item| item.has_answer)?;
        Some(
            c.turns
                .last()
                .map_or_else(|| c.body.clone(), |t| t.answer_raw.clone()),
        )
    }

    pub fn sync_scroll_bounds(&mut self, max_scroll_px: i32) {
        self.max_scroll_px = max_scroll_px.max(0);
        let streaming = self
            .content
            .as_ref()
            .is_some_and(|i| i.tone == QuickPreviewTone::Streaming);
        self.scroll_offset_px =
            if !self.is_viewing_history_turn() && !self.manual_scroll && streaming {
                self.max_scroll_px
            } else {
                self.scroll_offset_px.clamp(0, self.max_scroll_px)
            };
    }

    pub fn on_scroll(&mut self, delta_px: i32) -> bool {
        if !self.visible || self.max_scroll_px <= 0 {
            return false;
        }
        let next = self
            .scroll_offset_px
            .saturating_add(delta_px)
            .clamp(0, self.max_scroll_px);
        if next == self.scroll_offset_px {
            return false;
        }
        (self.scroll_offset_px, self.manual_scroll) = (next, true);
        true
    }

    pub fn footer_text(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.text.clone();
        }
        let scroll = self.max_scroll_px > 0;
        let hide = format!("{} hide", self.toggle_shortcut);
        let insert = format!("{} insert", self.insert_shortcut);
        if self.is_viewing_history_turn() {
            let mut parts = vec![hide, insert, "Ctrl+Shift+←→ turns".into(), "C copy".into()];
            if scroll {
                parts.push("↑↓ scroll".into());
            }
            return parts.join(" · ");
        }
        let content = self.content.as_ref();
        let is_attention = content.is_some_and(|i| i.tone == QuickPreviewTone::Attention);
        let can_insert = content.is_some_and(|i| {
            i.has_answer
                && matches!(
                    i.tone,
                    QuickPreviewTone::Completed | QuickPreviewTone::Stopped
                )
        });
        let mut parts = if is_attention {
            vec!["Ctrl+Alt+O open Otto to decide".into()]
        } else {
            let mut items = vec![hide];
            if can_insert {
                items.push(insert);
            }
            items.push("Ctrl+Alt+O open".into());
            if self.turn_count() > 1 {
                items.push("←→ turns".into());
            }
            if can_insert {
                items.push("F ask · E simpler · R retry · C copy · N new".into());
            }
            items
        };
        if scroll {
            parts.push("Ctrl+Shift+↑↓ scroll".into());
        }
        parts.join(" · ")
    }

    pub fn on_set_restricted(&mut self, restricted: bool) -> PreviewTransition {
        self.restricted = restricted;
        self.hide_if(restricted)
    }
    pub fn on_set_ui_hidden(&mut self, hidden: bool) -> PreviewTransition {
        self.ui_hidden = hidden;
        self.hide_if(hidden)
    }
    fn hide_if(&mut self, active: bool) -> PreviewTransition {
        match active && self.visible {
            true => self.hide_and_dismiss(),
            false => PreviewTransition::default(),
        }
    }
    fn reset_scroll(&mut self, reset_bounds: bool) {
        (self.scroll_offset_px, self.manual_scroll) = (0, false);
        self.max_scroll_px = if reset_bounds { 0 } else { self.max_scroll_px };
    }
    fn hide_and_dismiss(&mut self) -> PreviewTransition {
        (self.visible, self.anchor, self.notice) = (false, None, None);
        let id = self.content.as_ref().map(|i| i.run_id);
        self.dismissed_run_id = id.filter(|&id| id != 0);
        PreviewTransition::new(true, false, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot(run_id: u64, tone: QuickPreviewTone, body: &str) -> QuickPreviewSnapshot {
        QuickPreviewSnapshot {
            run_id,
            tone,
            status_label: match tone {
                QuickPreviewTone::Working => "Thinking…",
                QuickPreviewTone::Streaming => "Answering…",
                QuickPreviewTone::Attention => "Approval needed",
                QuickPreviewTone::Completed => "Answer ready",
                QuickPreviewTone::Stopped => "Stopped",
                QuickPreviewTone::Error => "Error",
            }
            .into(),
            body: body.into(),
            has_answer: !body.is_empty(),
            turns: if body.is_empty() {
                Vec::new()
            } else {
                vec![QuickPreviewTurn {
                    prompt: "Question".into(),
                    answer_raw: body.into(),
                    answer_body: body.into(),
                }]
            },
        }
    }

    fn multi_turn_snapshot(run_id: u64) -> QuickPreviewSnapshot {
        QuickPreviewSnapshot {
            run_id,
            tone: QuickPreviewTone::Completed,
            status_label: "Answer ready".into(),
            body: "Third formatted answer".into(),
            has_answer: true,
            turns: vec![
                QuickPreviewTurn {
                    prompt: "First question about Rust ownership and lifetimes in detail".into(),
                    answer_raw: "```rs\nlet x = 1;\n```".into(),
                    answer_body: "First formatted answer".into(),
                },
                QuickPreviewTurn {
                    prompt: "".into(),
                    answer_raw: "Second raw answer".into(),
                    answer_body: "Second formatted answer".into(),
                },
                QuickPreviewTurn {
                    prompt: "Third question".into(),
                    answer_raw: "Third raw answer".into(),
                    answer_body: "Third formatted answer".into(),
                },
            ],
        }
    }

    #[test]
    fn controller_respects_opt_in_notch_expanded_dismissal_and_stationary_anchor() {
        let mut ctrl = QuickPreviewController::new();
        assert!(!ctrl.auto_show_enabled);

        let t0 = ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Working, "")),
            (400, 500),
        );
        assert!(!ctrl.visible);
        assert!(!t0.became_visible);

        ctrl.on_set_auto_show(true);
        let t1 = ctrl.on_snapshot(
            Some(sample_snapshot(2, QuickPreviewTone::Working, "")),
            (420, 520),
        );
        assert!(t1.became_visible);
        assert!(ctrl.visible);
        assert_eq!(ctrl.anchor, Some((420, 520)));

        let t2 = ctrl.on_snapshot(
            Some(sample_snapshot(2, QuickPreviewTone::Streaming, "Hello")),
            (900, 900),
        );
        assert!(ctrl.visible);
        assert!(!t2.became_visible);
        assert_eq!(ctrl.anchor, Some((420, 520)));

        let hide = ctrl.on_toggle((900, 900));
        assert!(hide.became_hidden);
        assert!(!ctrl.visible);

        ctrl.on_snapshot(
            Some(sample_snapshot(
                2,
                QuickPreviewTone::Streaming,
                "Hello world",
            )),
            (910, 910),
        );
        assert!(!ctrl.visible);

        let re_peek = ctrl.on_toggle((640, 320));
        assert!(re_peek.became_visible);
        assert!(ctrl.visible);
        assert_eq!(ctrl.anchor, Some((640, 320)));

        let expand = ctrl.on_notch_expanded(true);
        assert!(expand.became_hidden);
        assert!(!ctrl.visible);

        ctrl.on_snapshot(
            Some(sample_snapshot(3, QuickPreviewTone::Working, "")),
            (500, 500),
        );
        assert!(!ctrl.visible);

        ctrl.on_notch_expanded(false);
        let new_run = ctrl.on_snapshot(
            Some(sample_snapshot(4, QuickPreviewTone::Streaming, "Fresh")),
            (550, 450),
        );
        assert!(new_run.became_visible);
        assert_eq!(ctrl.anchor, Some((550, 450)));

        let inserted = ctrl.on_insert_succeeded();
        assert!(inserted.became_hidden);
        assert!(!ctrl.visible);
    }

    #[test]
    fn controller_follows_tail_while_streaming_and_resets_to_top_on_complete() {
        let mut ctrl = QuickPreviewController::new();
        ctrl.on_set_auto_show(true);
        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Streaming, "Line 1")),
            (400, 400),
        );
        ctrl.sync_scroll_bounds(120);
        assert_eq!(ctrl.scroll_offset_px, 120);

        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Completed, "Line 1")),
            (400, 400),
        );
        ctrl.sync_scroll_bounds(120);
        assert_eq!(ctrl.scroll_offset_px, 0);

        assert!(ctrl.on_scroll(44));
        assert_eq!(ctrl.scroll_offset_px, 44);
        assert!(ctrl.on_scroll(200));
        assert_eq!(ctrl.scroll_offset_px, 120);
        assert!(!ctrl.on_scroll(44));
        assert!(ctrl.on_scroll(-44));
        assert_eq!(ctrl.scroll_offset_px, 76);
    }

    #[test]
    fn footer_text_includes_open_hint_for_non_attention_states() {
        let mut ctrl = QuickPreviewController::new();
        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Streaming, "Working")),
            (100, 100),
        );
        assert_eq!(ctrl.footer_text(), "Ctrl+Alt+P hide · Ctrl+Alt+O open");

        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Completed, "Answer")),
            (100, 100),
        );
        assert_eq!(
            ctrl.footer_text(),
            "Ctrl+Alt+P hide · Ctrl+Alt+I insert · Ctrl+Alt+O open · F ask · E simpler · R retry · C copy · N new"
        );

        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Stopped, "Partial")),
            (100, 100),
        );
        assert_eq!(
            ctrl.footer_text(),
            "Ctrl+Alt+P hide · Ctrl+Alt+I insert · Ctrl+Alt+O open · F ask · E simpler · R retry · C copy · N new"
        );

        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Stopped, "")),
            (100, 100),
        );
        assert_eq!(ctrl.footer_text(), "Ctrl+Alt+P hide · Ctrl+Alt+O open");

        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Attention, "Allow?")),
            (100, 100),
        );
        assert_eq!(ctrl.footer_text(), "Ctrl+Alt+O open Otto to decide");
    }

    #[test]
    fn follow_cursor_defaults_off_respects_deadzone_and_snaps_when_enabled_visible() {
        let mut ctrl = QuickPreviewController::new();
        assert!(!ctrl.follow_cursor);
        assert!(!ctrl.should_track_cursor());
        assert!(!ctrl.on_cursor_moved((200, 200)));

        ctrl.on_set_auto_show(true);
        ctrl.on_snapshot(
            Some(sample_snapshot(1, QuickPreviewTone::Streaming, "Hello")),
            (300, 300),
        );
        assert!(ctrl.visible);
        assert!(!ctrl.should_track_cursor());
        assert!(!ctrl.on_cursor_moved((500, 500)));
        assert_eq!(ctrl.anchor, Some((300, 300)));

        let snap = ctrl.on_set_follow_cursor(true, (420, 440));
        assert!(snap.changed);
        assert!(ctrl.should_track_cursor());
        assert_eq!(ctrl.anchor, Some((420, 440)));

        let noop = ctrl.on_set_follow_cursor(true, (999, 999));
        assert!(!noop.changed);
        assert_eq!(ctrl.anchor, Some((420, 440)));

        assert!(!ctrl.on_cursor_moved((423, 443)));
        assert_eq!(ctrl.anchor, Some((420, 440)));

        assert!(ctrl.on_cursor_moved((424, 440)));
        assert_eq!(ctrl.anchor, Some((424, 440)));

        assert!(ctrl.on_cursor_moved((424, 444)));
        assert_eq!(ctrl.anchor, Some((424, 444)));

        let disable = ctrl.on_set_follow_cursor(false, (600, 600));
        assert!(disable.changed);
        assert!(!ctrl.should_track_cursor());
        assert!(!ctrl.on_cursor_moved((700, 700)));
        assert_eq!(ctrl.anchor, Some((424, 444)));

        ctrl.on_toggle((700, 700));
        assert!(!ctrl.visible);
        let enable_hidden = ctrl.on_set_follow_cursor(true, (800, 800));
        assert!(!enable_hidden.changed);
        assert!(!ctrl.should_track_cursor());
        assert!(!ctrl.on_cursor_moved((900, 900)));
    }

    #[test]
    fn turn_stepping_clamps_displays_history_and_resets_on_new_run() {
        let mut ctrl = QuickPreviewController::new();
        ctrl.on_set_auto_show(true);
        ctrl.on_snapshot(Some(multi_turn_snapshot(10)), (300, 300));

        assert!(ctrl.visible);
        assert_eq!(ctrl.turn_count(), 3);
        assert_eq!(ctrl.active_turn_index(), Some(2));
        assert!(!ctrl.is_viewing_history_turn());
        assert_eq!(ctrl.displayed_header(), "Answer ready · Turn 3/3");
        assert_eq!(ctrl.displayed_body(), "Third formatted answer");
        assert_eq!(ctrl.displayed_raw_answer(), Some("Third raw answer".into()));
        assert!(!ctrl.on_step_turn(1));

        assert!(ctrl.on_step_turn(-1));
        assert!(ctrl.is_viewing_history_turn());
        assert_eq!(ctrl.active_turn_index(), Some(1));
        assert_eq!(ctrl.displayed_header(), "Turn 2/3");
        assert_eq!(ctrl.displayed_body(), "Second formatted answer");
        assert_eq!(
            ctrl.displayed_raw_answer(),
            Some("Second raw answer".into())
        );
        assert_eq!(
            ctrl.footer_text(),
            "Ctrl+Alt+P hide · Ctrl+Alt+I insert · Ctrl+Shift+←→ turns · C copy"
        );

        assert!(ctrl.on_step_turn(-1));
        assert!(ctrl.is_viewing_history_turn());
        assert_eq!(ctrl.active_turn_index(), Some(0));
        assert!(
            ctrl.displayed_header()
                .starts_with("Turn 1/3 · First question")
        );
        assert!(ctrl.displayed_header().ends_with('…'));
        assert_eq!(ctrl.displayed_body(), "First formatted answer");
        assert_eq!(
            ctrl.displayed_raw_answer(),
            Some("```rs\nlet x = 1;\n```".into())
        );
        assert!(!ctrl.on_step_turn(-1));

        assert!(ctrl.on_step_turn(2));
        assert!(!ctrl.is_viewing_history_turn());
        assert_eq!(ctrl.viewed_turn_index, None);
        assert_eq!(ctrl.displayed_header(), "Answer ready · Turn 3/3");

        assert!(ctrl.on_step_turn(-1));
        assert!(ctrl.is_viewing_history_turn());
        ctrl.on_snapshot(
            Some(sample_snapshot(
                11,
                QuickPreviewTone::Streaming,
                "New reply",
            )),
            (300, 300),
        );
        assert_eq!(ctrl.viewed_turn_index, None);
        assert!(!ctrl.is_viewing_history_turn());
        assert_eq!(ctrl.displayed_body(), "New reply");
    }
}
