//! One browser callback per camera in each Dioxus app. A producer RAF
//! must not be able to run between two views of the same pose.
use dioxus::prelude::*;
use gloo_render::{AnimationFrame, request_animation_frame};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

type Report = Box<dyn FnOnce()>;
type Draw = RefCell<dyn FnMut() -> Option<Report>>;

struct Batch {
    camera: Signal<crate::Pose>,
    frame: Weak<AnimationFrame>,
    draws: Vec<Weak<Draw>>,
}

#[derive(Default)]
pub(super) struct Frames(Vec<Batch>);

/// A view owns its job. Dropping the last job cancels the browser callback.
pub(super) struct Pending {
    pub camera: Signal<crate::Pose>,
    _frame: Rc<AnimationFrame>,
    _draw: Rc<Draw>,
}

impl Pending {
    pub fn new(
        mut frames: Signal<Frames>,
        camera: Signal<crate::Pose>,
        draw: impl FnMut() -> Option<Report> + 'static,
    ) -> Self {
        let draw: Rc<Draw> = Rc::new(RefCell::new(draw));
        let mut callback_frames = frames;
        let mut queues = frames.write();
        queues.0.retain(|b| b.frame.strong_count() > 0);
        let frame = if let Some(batch) = queues.0.iter_mut().find(|b| b.camera == camera) {
            batch.draws.retain(|d| d.strong_count() > 0);
            batch.draws.push(Rc::downgrade(&draw));
            batch.frame.upgrade().unwrap()
        } else {
            let frame = Rc::new(request_animation_frame(move |_| {
                // Release the queue before invoking any host callback. A new
                // reservation from onframe belongs to the following refresh.
                let batch = {
                    let mut queues = callback_frames.write();
                    let i = queues.0.iter().position(|b| b.camera == camera).unwrap();
                    queues.0.swap_remove(i)
                };
                // Finish every live submission before a host can synchronously
                // send new input to a sibling. All pending slots must be free
                // for the next refresh by the time the first report runs.
                let reports: Vec<_> = batch
                    .draws
                    .into_iter()
                    .filter_map(|weak| weak.upgrade()?.borrow_mut()())
                    .collect();
                for report in reports {
                    report();
                }
            }));
            queues.0.push(Batch {
                camera,
                frame: Rc::downgrade(&frame),
                draws: vec![Rc::downgrade(&draw)],
            });
            frame
        };
        Self {
            camera,
            _frame: frame,
            _draw: draw,
        }
    }
}
