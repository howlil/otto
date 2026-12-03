use super::{
    quick_input::InputEffects, quick_preview::WindowRuntime,
    quick_preview_state::QuickPreviewSnapshot, quick_preview_window::current_cursor,
};
use std::sync::mpsc::SyncSender;

pub(super) enum PreviewCommand {
    Snapshot(Option<QuickPreviewSnapshot>),
    Toggle,
    SetAutoShow(bool),
    SetFollowCursor(bool),
    SetNotchExpanded(bool),
    SetCaptureProtectionVerified(bool, SyncSender<bool>),
    SetShortcutLabels(Option<String>, Option<String>),
    InsertSucceeded,
    InsertFailed(String),
    Notice(String, bool),
    OpenFollowUpInput,
    SetRestricted(bool, SyncSender<()>),
    SetUiHidden(bool, SyncSender<()>),
}

pub(super) fn apply_command(
    command: PreviewCommand,
    runtime: &mut WindowRuntime,
    effects: &mut InputEffects,
    acks: &mut Vec<SyncSender<()>>,
    protection_acks: &mut Vec<SyncSender<bool>>,
) -> bool {
    let ctrl = &mut runtime.controller;
    let transition = match command {
        PreviewCommand::Snapshot(snapshot) => ctrl.on_snapshot(snapshot, current_cursor()),
        PreviewCommand::Toggle => ctrl.on_toggle(current_cursor()),
        PreviewCommand::SetAutoShow(enabled) => ctrl.on_set_auto_show(enabled),
        PreviewCommand::SetFollowCursor(enabled) => {
            ctrl.on_set_follow_cursor(enabled, current_cursor())
        }
        PreviewCommand::SetNotchExpanded(expanded) => {
            if expanded {
                effects.close = true;
            }
            ctrl.on_notch_expanded(expanded)
        }
        PreviewCommand::SetCaptureProtectionVerified(enabled, ack) => {
            protection_acks.push(ack);
            effects.capture_protection = Some(enabled);
            let _ = ctrl.on_set_capture_protection(enabled);
            return true;
        }
        PreviewCommand::SetShortcutLabels(toggle, insert) => ctrl.on_set_shortcuts(toggle, insert),
        PreviewCommand::InsertSucceeded => ctrl.on_insert_succeeded(),
        PreviewCommand::InsertFailed(reason) => ctrl.on_insert_failed(reason, current_cursor()),
        PreviewCommand::Notice(text, is_error) => ctrl.on_notice(text, is_error),
        PreviewCommand::OpenFollowUpInput => {
            if !ctrl.is_suppressed() {
                effects.open = true;
            }
            return false;
        }
        PreviewCommand::SetRestricted(restricted, ack) => {
            acks.push(ack);
            if restricted {
                effects.close = true;
                runtime.fonts = None;
            }
            let _ = ctrl.on_set_restricted(restricted);
            return true;
        }
        PreviewCommand::SetUiHidden(hidden, ack) => {
            acks.push(ack);
            if hidden {
                effects.close = true;
            }
            let _ = ctrl.on_set_ui_hidden(hidden);
            return true;
        }
    };
    transition.changed || transition.became_visible || transition.became_hidden
}
