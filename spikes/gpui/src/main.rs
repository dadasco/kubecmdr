#![cfg_attr(target_family = "wasm", no_main)]
mod inventory;
use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, QuitMode, ScrollStrategy,
    UniformListScrollHandle, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
    uniform_list,
};
use inventory::Inventory;
use std::time::Duration;
use web_time::Instant;

const SIZES: [usize; 4] = [1000, 10000, 50000, 100000];
const BG: u32 = 0x10151d;
const PANEL: u32 = 0x171e29;
const EDGE: u32 = 0x2a3442;
const MUTED: u32 = 0x9caec5;
const MINT: u32 = 0x61dfb2;
const INK: u32 = 0xe7eef7;

fn report(s: String) {
    #[cfg(target_family = "wasm")]
    web_sys::console::log_1(&s.into());
    #[cfg(not(target_family = "wasm"))]
    println!("{s}");
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}

fn streaming() -> bool {
    #[cfg(target_family = "wasm")]
    {
        web_sys::window().unwrap().location().hash().unwrap() == "#stream"
    }
    #[cfg(not(target_family = "wasm"))]
    {
        std::env::var_os("POD_STREAM").is_some()
    }
}

struct Explorer {
    inv: Inventory,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    selected: usize,
    live: bool,
    measuring: bool,
    visible_rows: usize,
    first_index: usize,
    timings: serde_json::Value,
    mark: Instant,
}
impl Explorer {
    fn new(n: usize, measuring: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        if measuring {
            cx.on_next_frame(window, |this, window, cx| this.step(0, window, cx));
        }
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if entity
                    .update(cx, |this: &mut Self, cx| {
                        if this.live {
                            this.inv.update();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            inv: Inventory::new(n),
            focus,
            scroll: UniformListScrollHandle::new(),
            selected: 0,
            live: !measuring,
            measuring,
            visible_rows: 0,
            first_index: 0,
            timings: serde_json::json!({"n":n}),
            mark: Instant::now(),
        }
    }
    fn filter(&mut self) {
        self.inv.filter();
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        self.selected = self.inv.visible.first().copied().unwrap_or(0);
    }
    fn stream(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inv.updates == 120 {
            self.timings["streamMs"] = ms(self.mark).into();
            self.timings["updates"] = self.inv.updates.into();
            self.measuring = false;
            report(format!("DONE {}", self.timings));
            #[cfg(not(target_family = "wasm"))]
            cx.quit();
            cx.notify();
            return;
        }
        if ms(self.mark) >= 100. * self.inv.updates as f64 {
            self.inv.update();
            cx.notify();
            cx.on_next_frame(window, |_, window, cx| {
                cx.on_next_frame(window, Self::stream)
            });
        } else {
            cx.on_next_frame(window, Self::stream);
        }
    }

    // Drive the same query, scroll distance and update sequence on both targets.
    fn step(&mut self, k: usize, window: &mut Window, cx: &mut Context<Self>) {
        if k == 0 && self.visible_rows < 2 {
            cx.notify();
            cx.on_next_frame(window, |this, window, cx| this.step(0, window, cx));
            return;
        }
        match k {
            1 => {
                self.timings["first"] = ms(self.inv.start).into();
                self.timings["loadModel"] = self.inv.load_ms.into();
                self.timings["rendered"] = self.visible_rows.into();
                report(format!("LOAD {}", self.timings));
                self.mark = Instant::now();
                if streaming() {
                    self.stream(window, cx);
                    return;
                }
                self.inv.query = "000007".into();
                self.filter();
                self.timings["searchModel"] = self.inv.search_ms.into();
                assert_eq!(self.inv.visible, [7]);
            }
            3 => {
                self.timings["search"] = ms(self.mark).into();
                self.mark = Instant::now();
                self.inv.query.clear();
                self.filter();
            }
            5..=64 => {
                if k == 5 {
                    self.timings["clear"] = ms(self.mark).into();
                    self.mark = Instant::now();
                }
                self.scroll
                    .scroll_to_item_strict(3 * (k - 4), ScrollStrategy::Top);
            }
            65..=84 => {
                if k == 65 {
                    self.timings["scrollIndex"] = self.first_index.into();
                    self.timings["scroll"] = ms(self.mark).into();
                    self.mark = Instant::now();
                }
                if k % 2 == 1 {
                    self.inv.update();
                }
            }
            85 => {
                self.timings["watch"] = ms(self.mark).into();
                let t = Instant::now();
                for _ in 0..1000 {
                    self.inv.update();
                }
                self.timings["burst1000"] = ms(t).into();
                self.measuring = false;
                self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                report(format!("DONE {}", self.timings));
                #[cfg(not(target_family = "wasm"))]
                cx.quit();
                cx.notify();
                return;
            }
            _ => {}
        }
        cx.notify();
        cx.on_next_frame(window, move |this, window, cx| this.step(k + 1, window, cx));
    }
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.measuring || event.keystroke.modifiers.platform || event.keystroke.modifiers.control
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "backspace" => {
                self.inv.query.pop();
            }
            "escape" => self.inv.query.clear(),
            key if key.len() == 1 && (key == "-" || key.as_bytes()[0].is_ascii_alphanumeric()) => {
                self.inv.query.push_str(&key.to_ascii_lowercase())
            }
            _ => return,
        }
        self.filter();
        cx.notify();
    }
}

fn bar() -> gpui::Div {
    div().flex().items_center().gap_3().px_4().flex_shrink_0()
}
fn chip(label: String, active: bool) -> gpui::Div {
    div()
        .rounded_md()
        .px_3()
        .py_1()
        .cursor_pointer()
        .bg(rgb(if active { 0x21443f } else { EDGE }))
        .text_color(rgb(if active { MINT } else { INK }))
        .child(label)
}
fn cell(s: String, w: f32) -> gpui::Div {
    div().w(px(w)).flex_grow(1.).child(s)
}

impl Render for Explorer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inv = &self.inv;
        let row = &inv.data[self.selected];
        let details = div()
            .w(px(250.))
            .flex_shrink_0()
            .bg(rgb(PANEL))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_color(rgb(MUTED)).child("POD DETAILS"))
            .when(inv.visible.is_empty(), |el| el.child("No match"))
            .when(!inv.visible.is_empty(), |el| {
                el.child(div().text_lg().child(row.name.clone())).children(
                    [
                        ("Namespace", row.namespace.clone().unwrap()),
                        ("Phase", row.status.clone()),
                        ("Ready", row.ready.clone().unwrap_or_default()),
                        ("Restarts", row.restarts.unwrap_or_default().to_string()),
                        ("UID", row.uid.clone()),
                    ]
                    .map(|(key, value)| {
                        div()
                            .flex()
                            .justify_between()
                            .child(div().text_color(rgb(MUTED)).child(key))
                            .child(value)
                    }),
                )
            });
        let controls = bar()
            .h(px(58.))
            .bg(rgb(PANEL))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("kubecmdr"),
            )
            .child(
                div()
                    .text_color(rgb(MUTED))
                    .child("Pod lab  /  Synthetic data"),
            )
            .child(div().flex_1())
            .children(SIZES.map(|n| {
                chip(format!("{}k", n / 1000), n == inv.data.len())
                    .id(n)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.measuring && n != this.inv.data.len() {
                            this.inv = Inventory::new(n);
                            this.filter();
                            cx.notify();
                        }
                    }))
            }))
            .child(
                chip(
                    if self.measuring {
                        "Measuring"
                    } else if self.live {
                        "Pause feed"
                    } else {
                        "Run feed"
                    }
                    .into(),
                    self.live,
                )
                .id("toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.measuring {
                        this.live = !this.live;
                        cx.notify();
                    }
                })),
            );
        let query = bar()
            .h(px(65.))
            .child(
                div()
                    .text_lg()
                    .child(format!("Pods  /  {}", inv.visible.len())),
            )
            .child(
                div()
                    .flex_1()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(EDGE))
                    .text_color(rgb(if inv.query.is_empty() { MUTED } else { INK }))
                    .child(if inv.query.is_empty() {
                        "Type to filter by name      Esc to clear".to_string()
                    } else {
                        format!("Search    {}|", inv.query)
                    }),
            );
        let header = bar()
            .h(px(34.))
            .text_color(rgb(MUTED))
            .bg(rgb(PANEL))
            .child(
                cell(
                    if inv.descending { "NAME  v" } else { "NAME  ^" }.into(),
                    180.,
                )
                .id("sort")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.measuring {
                        this.inv.descending = !this.inv.descending;
                        this.filter();
                        cx.notify();
                    }
                })),
            )
            .child(cell("NAMESPACE".into(), 125.))
            .child(cell("PHASE".into(), 120.))
            .child(cell("READY".into(), 65.))
            .child(cell("RESTARTS".into(), 80.));
        let list = uniform_list(
            "pods",
            inv.visible.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                this.visible_rows = range.len();
                this.first_index = range.start;
                range
                    .map(|pos| {
                        let i = this.inv.visible[pos];
                        let r = &this.inv.data[i];
                        let running = r.status == "Running";
                        bar()
                            .w_full()
                            .id(("pod", i))
                            .h(px(32.))
                            .border_b_1()
                            .border_color(rgb(EDGE))
                            .cursor_pointer()
                            .when(this.selected == i, |el| el.bg(rgb(0x1e3547)))
                            .hover(|el| el.bg(rgb(0x253345)))
                            .child(cell(r.name.clone(), 180.))
                            .child(cell(r.namespace.clone().unwrap(), 125.).text_color(rgb(MUTED)))
                            .child(cell(r.status.clone(), 120.).text_color(rgb(if running {
                                MINT
                            } else {
                                0xffc270
                            })))
                            .child(cell(r.ready.clone().unwrap_or_default(), 65.))
                            .child(cell(r.restarts.unwrap_or_default().to_string(), 80.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected = i;
                                cx.notify();
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .w_full()
        .flex_1()
        .min_h_0();
        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .text_sm()
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(controls)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .h_0()
                    .overflow_hidden()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(query)
                            .child(header)
                            .when(inv.visible.is_empty(), |el| {
                                el.child(div().p_4().child("No matching Pods"))
                            })
                            .child(list),
                    )
                    .child(details),
            )
            .child(
                bar()
                    .h(px(34.))
                    .bg(rgb(EDGE))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "Model load   {:.1} ms       Filter   {:.2} ms       Updates   {}",
                        inv.load_ms, inv.search_ms, inv.updates
                    ))
                    .child(div().flex_1())
                    .child("GPUI   /   Throwaway prototype"),
            )
    }
}

fn run(app: gpui::Application, n: usize, bench: bool) {
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            #[cfg(target_family = "wasm")]
            cx.text_system()
                .add_fonts(vec![std::borrow::Cow::Borrowed(
                    include_bytes!(env!("LAB_FONT")).as_slice(),
                )])
                .unwrap();
            let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| Explorer::new(n, bench, window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
#[cfg(not(target_family = "wasm"))]
fn main() {
    let n = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .filter(|n| SIZES.contains(n))
        .unwrap_or(10000);
    run(
        gpui_platform::application(),
        n,
        std::env::args().any(|arg| arg == "--bench"),
    );
}
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    let query = web_sys::window().unwrap().location().search().unwrap();
    let n = query
        .trim_start_matches('?')
        .parse()
        .ok()
        .filter(|n| SIZES.contains(n));
    run(
        gpui_platform::single_threaded_web(),
        n.unwrap_or(10000),
        n.is_some(),
    );
}
