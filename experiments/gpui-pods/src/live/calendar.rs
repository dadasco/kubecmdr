//! Weekly CronJob projection of the current list, with one on-demand hour.
use super::*;
use chrono::{Days, NaiveDate};
use gpui_pods::inventory::calendar::{Details, GridRow, Revision, Warning, Week, monday};

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub(super) struct Calendar {
    zone: String,
    monday: NaiveDate,
    revision: Option<Revision>,
    week: Option<Week>,
    rows: Vec<GridRow>,
    selected: Option<Selected>,
    cursor: (usize, usize),
    focus: FocusHandle,
    scroll: ScrollHandle,
    notes: ListState,
    frequent: ListState,
}
struct Selected {
    hour: usize,
    details: Details,
    scroll: ListState,
}
fn list_state(n: usize) -> ListState {
    ListState::new(n, ListAlignment::Top, px(44.))
}
fn preserve(state: &ListState, count: usize) -> ListState {
    let next = list_state(count);
    let offset = state.logical_scroll_top();
    if offset.item_ix < count {
        next.scroll_to(offset);
    }
    next
}
impl Calendar {
    pub(super) fn new(cx: &mut Context<Explorer>) -> Self {
        let now = usage::now().div_euclid(1000);
        let zone = iana_time_zone::get_timezone()
            .ok()
            .filter(|z| monday(now, z).is_some())
            .unwrap_or_else(|| "UTC".into());
        Self {
            monday: monday(now, &zone).unwrap_or_default(),
            zone,
            revision: None,
            week: None,
            rows: vec![],
            selected: None,
            cursor: (0, 0),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: ScrollHandle::new(),
            notes: list_state(0),
            frequent: list_state(0),
        }
    }
    fn sync(&mut self, inv: &Inventory) {
        let key = inv.calendar_revision();
        if self.revision.as_ref() == Some(&key) {
            return;
        }
        self.revision = Some(key);
        self.week = Week::project(inv, self.monday, &self.zone);
        self.rows = self.week.as_ref().map(Week::grid).unwrap_or_default();
        let Some(week) = self.week.as_ref() else {
            self.selected = None;
            return;
        };
        self.notes = preserve(&self.notes, week.warnings.len());
        self.frequent = preserve(&self.frequent, week.frequent.len());
        if let Some(selected) = self.selected.take()
            && !inv.visible.is_empty()
        {
            self.select(selected.hour);
            if let Some(new) = self.selected.as_mut() {
                new.scroll = preserve(&selected.scroll, new.scroll.item_count());
            }
        }
    }
    fn select(&mut self, hour: usize) {
        let Some(week) = &self.week else { return };
        if hour >= week.hours.len() {
            return;
        }
        let details = week.details(hour);
        let n = 2 + details.starts.len().max(1) + details.frequent.len().max(1);
        self.selected = Some(Selected {
            hour,
            details,
            scroll: list_state(n),
        });
    }
    fn shift(&mut self, delta: i8) {
        let date = match delta {
            -1 => self.monday.checked_sub_days(Days::new(7)),
            1 => self.monday.checked_add_days(Days::new(7)),
            _ => monday(usage::now().div_euclid(1000), &self.zone),
        };
        if let Some(date) = date {
            self.monday = date;
            self.selected = None;
            self.cursor = (0, 0);
            self.revision = None;
            self.scroll = ScrollHandle::new();
        }
    }
    fn reveal(&self, r: usize, d: usize) {
        let Some(row) = self.scroll.bounds_for_item(r + 1) else {
            return;
        };
        let viewport = self.scroll.bounds();
        let mut position = self.scroll.offset();
        let cell = (row.size.width - px(42.)) / 7.;
        let left = row.left() + px(42.) + cell * (d as f32);
        let right = left + cell;
        if left + position.x < viewport.left() {
            position.x = viewport.left() - left;
        } else if right + position.x > viewport.right() {
            position.x = viewport.right() - right;
        }
        if row.top() + position.y < viewport.top() {
            position.y = viewport.top() - row.top();
        } else if row.bottom() + position.y > viewport.bottom() {
            position.y = viewport.bottom() - row.bottom();
        }
        self.scroll.set_offset(position);
    }
    fn move_by(&mut self, dx: isize, dy: isize) {
        let (mut row, mut day) = self.cursor;
        while let (Some(r), Some(d)) = (row.checked_add_signed(dy), day.checked_add_signed(dx)) {
            if r >= self.rows.len() || d >= 7 {
                break;
            }
            (row, day) = (r, d);
            if self.rows[r].cells[d].is_some() {
                self.cursor = (r, d);
                self.reveal(r, d);
                break;
            }
        }
    }
}
impl Explorer {
    pub(in crate::workspace) fn cron_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.menu.is_some() || self.overlay {
            return false;
        }
        let Some(view) = &mut self.state.calendar else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        if key == "escape" && view.selected.take().is_some() {
            w.focus(&view.focus, cx);
            return true;
        }
        if !view.focus.is_focused(w) {
            // The workspace's list shortcuts must not select hidden rows.
            return self.focus.is_focused(w) && matches!(key, "up" | "down");
        }
        match key {
            "up" => view.move_by(0, -1),
            "down" => view.move_by(0, 1),
            "left" => view.move_by(-1, 0),
            "right" => view.move_by(1, 0),
            "enter" | "space" => {
                let (r, d) = view.cursor;
                if let Some(hour) = view.rows.get(r).and_then(|row| row.cells[d]) {
                    view.select(hour);
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn cron_toggle(&self, cx: &mut Context<Self>) -> Div {
        let calendar = self.state.calendar.is_some();
        let mut buttons = line().px_3().py_2();
        for (name, enabled) in [("List", false), ("Calendar", true)] {
            buttons = buttons.child(
                control(("cron-mode", usize::from(enabled)), name)
                    .child(name)
                    .when(calendar == enabled, |el| {
                        el.bg(rgb(TINT))
                            .text_color(rgb(ACCENT))
                            .border_color(rgb(0xfab385))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.state.calendar.is_some() != enabled {
                            this.close();
                            this.state.calendar = enabled.then(|| Calendar::new(cx));
                            cx.notify()
                        }
                    })),
            );
        }
        buttons
    }
    pub(super) fn cron_calendar(
        &mut self,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let calendar = self.state.calendar.as_mut().unwrap();
        let mut root = column().flex_1().border_t_1().border_color(rgb(LINE));
        if !self.inv.has_snapshot() {
            return root;
        }
        calendar.sync(&self.inv);
        let Some(week) = calendar.week.as_ref() else {
            return root.child("Calendar unavailable.");
        };
        let stale = matches!(
            self.state.watch.health,
            Health::Failed | Health::Stale | Health::Loading
        );
        let uncertain = week.incomplete || stale;
        let mut area = column()
            .id("cron")
            .flex_1()
            .p_3()
            .gap_1()
            .overflow_y_scroll();
        let mut controls = line().flex_wrap();
        for (delta, label, glyph) in [
            (-1, "Previous week", "ChevronLeft"),
            (1, "Next week", "ChevronRight"),
            (0, "This week", ""),
        ] {
            controls = controls.child(
                control(label, label)
                    .when(!glyph.is_empty(), |el| el.child(icon(glyph)))
                    .when(glyph.is_empty(), |el| el.child(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(view) = &mut this.state.calendar {
                            view.shift(delta);
                            cx.notify()
                        }
                    })),
            );
            if delta < 0 {
                controls = controls.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} – {}", calendar.monday, week.days[6].date)),
                )
            }
        }
        area = area
            .child(controls.child(div().flex_1()).child(muted(&calendar.zone)))
            .child(muted(
                "Planned starts only. Earlier jobs may still be running.",
            ));
        if stale {
            area = area.child(alert("Schedule data may be stale."))
        }
        if week.incomplete {
            area = area.child(alert("Incomplete schedule. Counts may be low."))
        }
        if !week.warnings.is_empty() {
            area = area.child(calendar.summary(false, cx))
        }
        if self.inv.visible.is_empty() {
            return root.child(area.child("No matching CronJobs in this scope."));
        }
        if !week.frequent.is_empty() {
            area = area.child(calendar.summary(true, cx))
        }
        let mut legend = line().flex_wrap().text_size(px(12.)).text_color(rgb(MUTED));
        for (i, s) in ["No additional starts", "1", "2", "3+"]
            .into_iter()
            .enumerate()
        {
            if i == 0 && uncertain {
                continue;
            }
            let (bg, ink) = colors(i, false);
            legend = legend.child(
                div()
                    .px_1()
                    .rounded(px(3.))
                    .bg(rgb(bg))
                    .text_color(rgb(ink))
                    .child(s),
            )
        }
        area = area.child(legend.child("individual starts · Select an hour for all jobs"));
        let stack = width <= 774.;
        let mut content = div()
            .flex()
            .flex_1()
            .min_h(px(if stack && calendar.selected.is_some() {
                320.
            } else {
                125.
            }))
            .gap_3()
            .when(stack, |el| el.flex_col());
        let grid_width = (width
            - 24.
            - if !stack && calendar.selected.is_some() {
                277.
            } else {
                0.
            })
        .max(434.);
        content = content.child(calendar.grid(week, grid_width, uncertain, w, cx));
        if let Some(selected) = &calendar.selected {
            content = content.child(selected.panel(week, uncertain, stack, self.height, cx))
        }
        root = root.child(area.child(content));
        root
    }
}
fn muted(s: &str) -> Div {
    div()
        .flex_shrink_0()
        .text_color(rgb(MUTED))
        .child(s.to_owned())
}
fn alert(s: &str) -> Div {
    div()
        .flex_shrink_0()
        .rounded_md()
        .bg(rgb(0xfff3dc))
        .text_color(rgb(0x784108))
        .px_2()
        .py_1()
        .child(s.to_owned())
}
fn colors(n: usize, uncertain: bool) -> (u32, u32) {
    match n {
        0 if uncertain => (BG, MUTED),
        0 => (0xd7f4e9, 0x125a49),
        1 => (TINT, ACCENT),
        2 => (0xffc293, 0x55240f),
        _ => (ACCENT, WHITE),
    }
}
fn cadence(n: u8) -> String {
    if n == 1 {
        "Every minute".into()
    } else {
        format!("Every {n} minutes")
    }
}

impl Calendar {
    fn summary(&self, frequent: bool, cx: &mut Context<Explorer>) -> Stateful<Div> {
        let (state, title, bg, ink) = if frequent {
            (
                &self.frequent,
                "Frequent jobs · excluded from heatmap",
                TINT,
                ACCENT,
            )
        } else {
            (&self.notes, "Schedule warnings", 0xfff3dc, 0x784108)
        };
        let body = column()
            .id(("cron-summary", usize::from(frequent)))
            .flex_shrink_0()
            .bg(rgb(bg))
            .text_color(rgb(ink))
            .rounded_md()
            .border_1()
            .border_color(rgb(bg))
            .focus_visible(|el| el.border_color(rgb(ACCENT)))
            .aria_label(title)
            .px_2()
            .py_1();
        Scroll::List(state.clone())
            .with_keys(body, cx)
            .when(frequent, |el| {
                el.child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            })
            .child(
                list(
                    state.clone(),
                    cx.processor(move |this, i: usize, _, _| {
                        let Some(week) = this.state.calendar.as_ref().and_then(|v| v.week.as_ref())
                        else {
                            return div().into_any_element();
                        };
                        let label = if frequent {
                            let item = &week.frequent[i];
                            let j = &week.jobs[item.job];
                            format!("{}/{} · {}", j.namespace, j.name, cadence(item.cadence))
                        } else {
                            let (job, warning) = week.warnings[i];
                            let j = &week.jobs[job];
                            match warning {
                                Warning::AssumeUtc => format!(
                                    "{}/{} assumes UTC (controller zone unknown).",
                                    j.namespace, j.name
                                ),
                                Warning::Invalid => format!(
                                    "Cannot project {}/{} — check schedule and time zone.",
                                    j.namespace, j.name
                                ),
                            }
                        };
                        div()
                            .w_full()
                            .py(px(2.))
                            .whitespace_normal()
                            .child(label)
                            .into_any_element()
                    }),
                )
                .w_full()
                .with_sizing_behavior(if state.item_count() > 2 {
                    ListSizingBehavior::Auto
                } else {
                    ListSizingBehavior::Infer
                })
                .when(state.item_count() > 2, |el| el.h(px(66.)))
                .max_h(px(68.))
                .flex_shrink_0(),
            )
    }
    fn grid(
        &self,
        week: &Week,
        width: f32,
        uncertain: bool,
        w: &mut Window,
        cx: &mut Context<Explorer>,
    ) -> Stateful<Div> {
        let focused = self.focus.is_focused(w);
        let mut grid = column()
            .id("cron-grid")
            .track_focus(&self.focus)
            .aria_label("CronJob hours. Use arrows to move and Enter to inspect.")
            .flex_1()
            .gap(px(2.))
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .text_size(px(12.));
        let row = || {
            line()
                .gap(px(2.))
                .w(px(width))
                .items_stretch()
                .min_h(px(22.))
        };
        let cell = || {
            div()
                .flex()
                .flex_1()
                .justify_center()
                .items_center()
                .min_w_0()
        };
        let mut header = row().child(div().w(px(42.)));
        for (d, day) in week.days.iter().enumerate() {
            header = header.child(cell().font_weight(FontWeight::SEMIBOLD).child(format!(
                "{} {}",
                DAYS[d],
                day.date.format("%d")
            )));
        }
        grid = grid.child(header);
        for (r, slots) in self.rows.iter().enumerate() {
            let mut line = row().child(
                div()
                    .w(px(42.))
                    .flex()
                    .items_center()
                    .text_color(rgb(MUTED))
                    .child(format!("{:02}:00", slots.hour)),
            );
            for (day, index) in slots.cells.iter().enumerate() {
                let Some(hour) = *index else {
                    line = line.child(cell().text_color(rgb(MUTED)).child(if slots.repeated {
                        ""
                    } else {
                        "—"
                    }));
                    continue;
                };
                let h = &week.hours[hour];
                let visible = if h.individual > 0 {
                    h.individual.to_string()
                } else if uncertain {
                    "?".into()
                } else {
                    String::new()
                };
                let value = if h.needs_label() {
                    format!("{} · {visible}", h.label)
                } else {
                    visible
                };
                let label = format!(
                    "{} {} {}{}, {} individual starts, {} frequent jobs",
                    DAYS[day],
                    week.days[day].date,
                    h.label,
                    if uncertain {
                        ", incomplete or stale schedule"
                    } else {
                        ""
                    },
                    h.individual,
                    h.frequent
                );
                let (bg, ink) = colors(h.individual, uncertain);
                let selected = self.selected.as_ref().is_some_and(|s| s.hour == hour);
                let active = focused && self.cursor == (r, day);
                line = line.child(
                    cell()
                        .id(("cron-hour", hour))
                        .role(accesskit::Role::Button)
                        .aria_label(label)
                        .cursor_pointer()
                        .border_2()
                        .border_color(rgb(if active {
                            CHROME
                        } else if selected {
                            0x55240f
                        } else {
                            bg
                        }))
                        .rounded(px(3.))
                        .bg(rgb(bg))
                        .text_color(rgb(ink))
                        .hover(|el| el.bg(rgb(0xffd7b6)).text_color(rgb(ACCENT)))
                        .child(div().min_w_0().text_center().child(value))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if let Some(view) = &mut this.state.calendar {
                                view.cursor = (r, day);
                                view.select(hour);
                                w.focus(&view.focus, cx);
                                cx.notify();
                            }
                        })),
                );
            }
            grid = grid.child(line);
        }
        grid
    }
}
impl Selected {
    fn panel(
        &self,
        week: &Week,
        uncertain: bool,
        stack: bool,
        height: f32,
        cx: &mut Context<Explorer>,
    ) -> Div {
        let h = &week.hours[self.hour];
        let count = self.details.total;
        let jobs = self.details.jobs;
        let summary = format!(
            "{count} {}start{} across {jobs} CronJob{}",
            if uncertain { "known " } else { "" },
            if count == 1 { "" } else { "s" },
            if jobs == 1 { "" } else { "s" }
        );
        let mut panel = column()
            .border_1()
            .border_color(rgb(LINE))
            .rounded_lg()
            .p_2()
            .flex_shrink_0()
            .gap_1()
            .when(stack, |el| {
                el.w_full().h(px((height * 0.35).clamp(170., 300.)))
            })
            .when(!stack, |el| el.w(px(265.)).h_full())
            .child(
                line()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(week.timestamp(h.start)),
                    )
                    .child(
                        control("close-hour", "Close list")
                            .border_0()
                            .child(icon("X"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                if let Some(view) = &mut this.state.calendar {
                                    view.selected = None;
                                    w.focus(&view.focus, cx);
                                    cx.notify()
                                }
                            })),
                    ),
            )
            .child(muted(&format!("Until {}", week.timestamp(h.end))));
        if uncertain {
            panel = panel.child(alert(
                "Incomplete or stale schedule. Some starts may be missing.",
            ))
        }
        let block = column()
            .id("hour-details")
            .aria_label("Scheduled jobs")
            .flex_1()
            .border_1()
            .border_color(rgb(WHITE))
            .focus_visible(|el| el.border_color(rgb(ACCENT)));
        panel.child(muted(&summary)).child(
            Scroll::List(self.scroll.clone())
                .with_keys(block, cx)
                .child(
                    list(
                        self.scroll.clone(),
                        cx.processor(move |this, index, _, _| {
                            let Some(view) = this.state.calendar.as_ref() else {
                                return div().into_any_element();
                            };
                            let (Some(week), Some(selected)) = (&view.week, &view.selected) else {
                                return div().into_any_element();
                            };
                            selected.row(week, index, uncertain).into_any_element()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .w_full(),
                ),
        )
    }
    fn row(&self, week: &Week, i: usize, uncertain: bool) -> Div {
        let details = &self.details;
        let split = 1 + details.starts.len().max(1);
        if i == 0 || i == split {
            return div()
                .w_full()
                .py_2()
                .font_weight(FontWeight::SEMIBOLD)
                .child(if i == 0 {
                    "Individual starts"
                } else {
                    "Frequent jobs"
                });
        }
        let (job, time, info) = if i < split {
            let Some(s) = details.starts.get(i - 1) else {
                return muted(if uncertain {
                    "No known individual starts."
                } else {
                    "No individual starts this hour."
                });
            };
            (s.job, week.timestamp(s.at), String::new())
        } else {
            let Some(s) = details.frequent.get(i - split - 1) else {
                return muted(if uncertain {
                    "No known frequent jobs."
                } else {
                    "No frequent jobs this hour."
                });
            };
            (
                s.job,
                format!("{}×", s.count),
                format!(" · {}", cadence(s.cadence)),
            )
        };
        let j = &week.jobs[job];
        column()
            .w_full()
            .flex_shrink_0()
            .py_1()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(div().text_color(rgb(ACCENT)).child(time))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(j.name.clone()),
            )
            .child(muted(&format!("{}{info}", j.namespace)).text_size(px(12.)))
    }
}
