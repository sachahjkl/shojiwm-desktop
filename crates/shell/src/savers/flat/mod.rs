//! The flat savers drawn on the GPU: a saver puts triangles into a [`Sketch`] after each step,
//! and one painter draws them in a `gpu_canvas`. See "The flat savers draw on the GPU" in
//! `src/md/features/screen-savers.md`.

mod painter;
mod sketch;

use super::gpu::Shot;
use super::{Options, Saver, steps};
use anti_webui::gpu::gpu_canvas;
use anti_webui::prelude::*;
use painter::Painter;
pub use sketch::{Ends, Sketch};
use std::cell::RefCell;
use std::rc::Rc;

/// Makes a flat saver for a box of a width and a height.
pub type Make = fn(f32, f32, &Options) -> Box<dyn Saver>;

/// What `saver` shows now.
pub fn sketch_of(saver: &dyn Saver) -> Sketch {
    let mut sketch = Sketch::new();
    saver.draw(&mut sketch);
    sketch
}

/// The saver running in a box `width` by `height`, drawn on the GPU over its backdrop.
pub fn view(make: Make, width: f32, height: f32, options: &Options) -> Div {
    let saver = make(width, height, options);
    let backdrop = saver.backdrop();
    let step = saver.step_time();
    let saver = Rc::new(RefCell::new(saver));
    let shot = signal(Shot::new(0, sketch_of(&**saver.borrow())));
    steps(step, move |serial| {
        let mut s = saver.borrow_mut();
        s.step(step);
        // Only the last of the steps run to catch up is drawn.
        if let Some(serial) = serial {
            shot.set(Shot::new(serial, sketch_of(&**s)));
        }
    });
    div().w(width).h(height).overflow_clip().bg(backdrop).child(
        // The whole picture fades as one, as a group's opacity does.
        div()
            .w(width)
            .h(height)
            .dyn_style(move |s| s.opacity(shot.with(|s| s.picture.opacity())))
            .child(gpu_canvas::<Painter>(move || shot.get()).w(width).h(height)),
    )
}

#[cfg(test)]
mod tests {
    use super::super::{KINDS, Make};
    use super::sketch::VERTEX_FLOATS;
    use super::*;

    /// Each flat saver runs a minute of steps in a big and a small box: it always draws
    /// something, with finite vertices, indices that exist, and a few tens of thousands of
    /// vertices at most.
    #[test]
    fn every_flat_saver_sketches_something_small() {
        let options = Options {
            bubbles: 36,
            star_speed: 4,
        };
        for kind in KINDS {
            let Some(Make::Flat(make)) = kind.make else {
                continue;
            };
            for (w, h) in [(1920.0, 1080.0), (200.0, 125.0)] {
                let mut saver = make(w, h, &options);
                let dt = saver.step_time();
                for step in 0..(60.0 / dt) as usize {
                    saver.step(dt);
                    if step % 60 != 59 {
                        continue;
                    }
                    let s = sketch_of(&*saver);
                    let count = s.vertices().len() / VERTEX_FLOATS;
                    assert!(!s.indices().is_empty(), "{} draws nothing", kind.id);
                    assert!(count < 60_000, "{}: {count} vertices", kind.id);
                    assert!(s.vertices().iter().all(|v| v.is_finite()), "{}", kind.id);
                    assert!(
                        s.indices().iter().all(|&i| (i as usize) < count),
                        "{}",
                        kind.id
                    );
                }
            }
        }
    }
}
