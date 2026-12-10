//! The screen saver's layer: after some minutes without input, over everything, on each screen,
//! until a key or the mouse moves. What it shows is one of `crate::savers`.

use super::saver_preview;
use crate::settings::settings;
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::time::{Duration, Instant};

/// After the preview starts, how long the mouse can move before it ends it: time to let go of
/// the button that started it.
const PREVIEW_GRACE: Duration = Duration::from_millis(800);

/// The chosen screen saver on `output`, as big as the screen. Moving the mouse ends a preview.
pub(super) fn view(output: Output) -> Div {
    let size = untrack(|| {
        output
            .current()
            .map_or(output.logical_size, |o| o.logical_size)
    });
    let id = untrack(|| settings().with(|s| s.screensaver.clone()));
    let shown_at = Instant::now();
    div()
        .size_full()
        .on_pointer_move(move |_| {
            let preview = saver_preview();
            if preview.get_untracked() && shown_at.elapsed() > PREVIEW_GRACE {
                preview.set(false);
            }
        })
        .child(crate::savers::view(
            &id,
            size.width as f32,
            size.height as f32,
        ))
}
