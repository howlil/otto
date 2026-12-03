mod hotkey;
mod hotkey_config;
mod image;
mod insert;
mod mouse_trigger;
mod mouse_trigger_state;
mod quick_input;
mod quick_input_window;
mod quick_preview;
mod quick_preview_commands;
mod quick_preview_hotkeys;
mod quick_preview_layout;
mod quick_preview_measure;
mod quick_preview_paint;
mod quick_preview_state;
mod quick_preview_window;
mod region;
mod region_overlay;
mod region_scroll;
mod region_scroll_band;
mod region_scroll_match;
mod region_scroll_worker;
mod region_state;
mod scroll;
mod selection;
mod target;

pub use hotkey::{CaptureHotkeys, start_hotkey};
#[cfg(test)]
use hotkey_config::{
    CaptureIntent, CaptureSource, capture_intent, parse_shortcut, update_hotkey_slot,
};
#[cfg(test)]
use image::{CAPTURE_FILE_PREFIX, capture_file_owner, cleanup_orphan_captures};
pub(crate) use insert::{InsertFormat, insert_text_at_caret, insert_text_at_caret_with_format};
#[cfg(test)]
use insert::{build_input_chunks, prepare_text_for_insertion};
#[cfg(test)]
use mouse_trigger::MouseTriggerMode;
pub use quick_preview::QuickPreviewOverlay;
pub use quick_preview_hotkeys::QuickPreviewAction;
pub use quick_preview_layout::format_preview_body;
pub use quick_preview_state::{QuickPreviewSnapshot, QuickPreviewTone, QuickPreviewTurn};
pub use region::cancel_active_region_session;
#[cfg(test)]
use selection::normalize_selected_text;
pub use target::capture_target_title;
#[cfg(test)]
use target::{WindowTarget, choose_capture_target};
#[cfg(test)]
mod tests;

static AUTOMATION_SUSPENDED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn set_automation_suspended(suspended: bool) {
    AUTOMATION_SUSPENDED.store(suspended, std::sync::atomic::Ordering::SeqCst);
}

pub fn automation_suspended() -> bool {
    AUTOMATION_SUSPENDED.load(std::sync::atomic::Ordering::SeqCst)
}
