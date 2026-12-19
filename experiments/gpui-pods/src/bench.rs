//! Frame-driven fixture replay. Enabled only by an explicit bench argument.
use crate::workspace::Explorer;
use gpui::{Context, ScrollStrategy, Window};
use serde_json::{Value, json};
use web_time::Instant;

fn report(s: String) {
    #[cfg(target_family = "wasm")]
    web_sys::console::log_1(&s.into());
    #[cfg(not(target_family = "wasm"))]
    println!("{s}");
}
pub struct Trial {
    pub rendered: usize,
    pub visible_change: bool,
    pub start: Instant,
    mark: Instant,
    last: Instant,
    max_frame: f64,
    backlog: u64,
    data: Value,
}
impl Trial {
    pub fn new(count: usize) -> Self {
        let start = Instant::now();
        Self {
            start,
            mark: start,
            last: start,
            max_frame: 0.,
            backlog: 0,
            rendered: 0,
            visible_change: false,
            data: json!({"n":count}),
        }
    }
    fn elapsed(&self) -> f64 {
        self.mark.elapsed().as_secs_f64() * 1000.
    }
}
impl Explorer {
    pub fn replay(&mut self, step: usize, w: &mut Window, cx: &mut Context<Self>) {
        let trial = &mut self.trial;
        let elapsed = trial.elapsed();
        match step {
            0 if trial.rendered < 2 => {
                cx.notify();
                cx.on_next_frame(w, |this, w, cx| this.replay(0, w, cx));
                return;
            }
            1 => {
                trial.data["firstMs"] = (trial.start.elapsed().as_secs_f64() * 1000.).into();
                trial.data["rendered"] = trial.rendered.into();
                report(format!("LOAD {}", trial.data));
                trial.mark = Instant::now();
                self.search.update(cx, |field, cx| field.set("000007", cx))
            }
            3 => {
                assert_eq!(self.inv.visible.len(), 1);
                trial.data["searchMs"] = elapsed.into();
                trial.mark = Instant::now();
                self.search.update(cx, |field, cx| field.clear(cx))
            }
            5..=64 => {
                if step == 5 {
                    assert_eq!(self.inv.visible.len(), self.feed.count);
                    trial.data["clearMs"] = elapsed.into();
                    trial.mark = Instant::now();
                }
                self.scroll
                    .scroll_to_item_strict(3 * (step - 4), ScrollStrategy::Top)
            }
            65 => {
                trial.data["scrollMs"] = elapsed.into();
                trial.data["offset"] = self.first.into();
                trial.mark = Instant::now();
                trial.last = trial.mark;
            }
            66.. => {
                let updates = self.feed.sequence - 1;
                trial.max_frame = trial
                    .max_frame
                    .max(trial.last.elapsed().as_secs_f64() * 1000.);
                trial.last = Instant::now();
                if updates == 120 {
                    assert!(
                        trial.visible_change,
                        "final change missed the rendered range"
                    );
                    trial.data["visibleChange"] = true.into();
                    trial.data["streamMs"] = elapsed.into();
                    trial.data["updates"] = updates.into();
                    trial.data["maxFrameMs"] = trial.max_frame.into();
                    trial.data["maxBacklog"] = trial.backlog.into();
                    report(format!("DONE {}", trial.data));
                    #[cfg(not(target_family = "wasm"))]
                    cx.quit();
                    return;
                }
                if elapsed >= updates as f64 * 100. {
                    trial.backlog = trial.backlog.max((elapsed as u64 / 100).min(119) - updates);
                    let change = self.feed.replay_change();
                    assert!(self.inv.apply(self.feed.sequence, change));
                    cx.notify();
                    cx.on_next_frame(w, move |_, w, cx| {
                        cx.on_next_frame(w, move |this, w, cx| this.replay(step + 1, w, cx))
                    });
                    return;
                }
            }
            _ => {}
        }
        cx.notify();
        cx.on_next_frame(w, move |this, w, cx| this.replay(step + 1, w, cx))
    }
}
