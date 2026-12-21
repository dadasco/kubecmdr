use crate::{input::Field, style::*};
use gpui::{prelude::*, *};
#[cfg(not(feature = "live"))]
use gpui_pods::fixture::{Feed, namespace};
use gpui_pods::{inventory::Inventory, layout::Layout};
use std::{sync::Arc, time::Duration};
#[cfg(feature = "live")]
#[path = "live/connected.rs"]
mod connected;

#[derive(PartialEq, Clone, Copy)]
enum Menu {
    Cluster,
    Resource,
    Namespace,
}
pub struct Explorer {
    #[cfg(feature = "live")]
    state: connected::Live,
    pub inv: Inventory,
    pub scroll: UniformListScrollHandle,
    pub table_horizontal: ScrollHandle,
    pub focus: FocusHandle,
    #[cfg(feature = "live")]
    pub viewport: gpui_pods::inventory::Viewport,
    #[cfg(feature = "live")]
    pub ages: gpui_pods::inventory::AgeClock,
    #[cfg(not(feature = "live"))]
    pub tick: u64,
    #[cfg(not(feature = "live"))]
    pub first: usize,
    pub layout: Layout,
    pub test: bool,
    #[cfg(not(feature = "live"))]
    pub gke: bool,
    #[cfg(not(feature = "live"))]
    pub scenario: String,
    pub search: Entity<Field>,
    nav: Entity<Field>,
    picker: Entity<Field>,
    #[cfg(not(feature = "live"))]
    pub feed: Feed,
    #[cfg(not(feature = "live"))]
    pub trial: crate::bench::Trial,
    logo: Arc<Image>,
    #[cfg(feature = "live")]
    brand_focus: FocusHandle,
    #[cfg(all(feature = "live", target_family = "wasm"))]
    about: Option<Entity<crate::about::About>>,
    #[cfg(all(feature = "live", target_family = "wasm"))]
    pub(crate) web_table: Option<crate::table::web::Table>,
    #[cfg(all(feature = "live", not(target_family = "wasm")))]
    pub(crate) opening_about: Option<Task<()>>,
    menu: Option<Menu>,
    menu_on_press: Option<Menu>,
    overlay: bool,
    overlay_on_press: bool,
    narrow: bool,
    drag: Option<(bool, f32)>,
    width: f32,
    pub height: f32,
    #[cfg(not(feature = "live"))]
    pub panel: Option<gpui_pods::inspector::Inspector>,
    #[cfg(not(feature = "live"))]
    pub find: Entity<Field>,
}
#[cfg(not(feature = "live"))]
const SECTIONS: &[(&str, &str, &[&str])] = &[
    ("Server", "CLUSTER", &["Info", "Nodes", "Events", "FluxCD"]),
    (
        "Box",
        "WORKLOADS",
        &[
            "Pods",
            "CronJobs",
            "DaemonSets",
            "Deployments",
            "Jobs",
            "ReplicaSets",
            "StatefulSets",
        ],
    ),
    (
        "Cable",
        "NETWORK",
        &[
            "Services",
            "Endpoints",
            "Ingresses",
            "NetworkPolicies",
            "Routes",
        ],
    ),
    (
        "FileSliders",
        "CONFIGURATION",
        &["ConfigMaps", "Secrets", "ResourceQuotas"],
    ),
    (
        "Database",
        "STORAGE",
        &[
            "PersistentVolumeClaims",
            "PersistentVolumes",
            "StorageClasses",
        ],
    ),
    ("Layers", "DISCOVERED", &["CustomResourceDefinitions"]),
];
impl Explorer {
    fn root_focus(w: &mut Window, cx: &mut Context<Self>) -> FocusHandle {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        // Scrolling or a watch event can unmount a focused virtual row.
        cx.on_focus_lost(w, |this, w, cx| {
            let target = w.focus_lost_restore_target(cx);
            w.focus(target.as_ref().unwrap_or(&this.focus), cx);
        })
        .detach();
        focus
    }

    #[cfg(not(feature = "live"))]
    pub fn new(args: &str, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let param = |name: &str| {
            args.split('&')
                .find_map(|s| s.split_once('=').filter(|(k, _)| *k == name).map(|p| p.1))
        };
        let test = args.split('&').any(|s| s == "test");
        let scenario = param("scenario").unwrap_or("live").to_string();
        let mut feed = Feed::new(if scenario == "empty" {
            0
        } else {
            param("count")
                .and_then(|v| v.parse().ok())
                .unwrap_or(10000usize)
                .clamp(1, 100000)
        });
        let benchmark =
            args.split('&').any(|s| s == "bench") && feed.count >= 1000 && scenario == "live";
        let mut trial = crate::bench::Trial::new(feed.count);
        let mut inv = Inventory::new(feed.generation);
        inv.status_filter =
            (scenario == "pending").then_some(kubecmdr_model::WorkloadStatus::Pending);
        if !matches!(scenario.as_str(), "expired" | "error") {
            let snapshot = feed.snapshot();
            trial.start = web_time::Instant::now();
            inv.apply(feed.sequence, snapshot);
        }
        let focus = Self::root_focus(w, cx);
        let search = cx.new(|cx| Field::new("Search by name", false, cx));
        let nav = cx.new(|cx| Field::new("Filter resources", true, cx));
        let picker = cx.new(|cx| Field::new("Search", false, cx));
        cx.observe(&search, |this, field, cx| {
            let q = field.read(cx).text.trim().to_ascii_lowercase();
            if q != this.inv.query() {
                this.inv.filter(&q);
                this.top();
                cx.notify()
            }
        })
        .detach();
        let find = cx.new(|cx| Field::new("Find", false, cx));
        for field in [&nav, &picker, &find] {
            cx.observe(field, |_, _, cx| cx.notify()).detach()
        }
        if benchmark {
            cx.on_next_frame(w, |this, w, cx| this.replay(0, w, cx));
        } else {
            cx.spawn(async move |weak, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    if weak
                        .update(cx, |this, cx| {
                            this.tick += 1;
                            if this.scenario == "replacement" && this.inv.selected().is_some() {
                                let id = this.inv.selected().unwrap();
                                let uid = &this.inv.entry(id).row.uid;
                                let index = uid.strip_prefix("fixture-").unwrap().parse().unwrap();
                                let change = this.feed.replace(index);
                                this.inv.apply(this.feed.sequence, change);
                                this.close();
                                this.scenario = "live".into();
                                cx.notify();
                            } else if matches!(
                                this.scenario.as_str(),
                                "live"
                                    | "pending"
                                    | "partial"
                                    | "metrics-denied"
                                    | "namespace-denied"
                            ) {
                                if let Some(change) = this.feed.next_change() {
                                    this.inv.apply(this.feed.sequence, change);
                                    cx.notify()
                                }
                            }
                            if this.tick % 150 == 0 {
                                this.inv.resample((this.tick / 150) as u32)
                            }
                            if this.tick % 10 == 0 {
                                cx.notify()
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        Self {
            inv,
            trial,
            scroll: UniformListScrollHandle::new(),
            table_horizontal: ScrollHandle::new(),
            focus,
            tick: 0,
            first: 0,
            layout: if test || benchmark {
                Layout::default()
            } else {
                Layout::load()
            },
            test,
            gke: args.split('&').any(|s| s == "gke"),
            scenario,
            search,
            nav,
            picker,
            feed,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../../../src/port-side.svg").to_vec(),
            )),
            menu: None,
            menu_on_press: None,
            overlay: false,
            overlay_on_press: false,
            narrow: false,
            drag: None,
            width: 1200.,
            height: 800.,
            panel: None,
            find,
        }
    }
    pub fn top(&self) {
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top)
    }
    #[cfg(not(feature = "live"))]
    pub fn select(&mut self, slot: usize, _cx: &mut Context<Self>) {
        if self.inv.selected() != Some(slot) {
            self.panel = Some(gpui_pods::inspector::Inspector::new(
                &self.inv.entry(slot).raw,
                self.tick / 10,
            ));
            self.inv.select(slot)
        }
    }
    #[cfg(not(feature = "live"))]
    fn refresh(&mut self, _cx: &mut Context<Self>) {
        self.feed.generation += 1;
        self.feed.sequence = 0;
        let snapshot = self.feed.snapshot();
        self.inv.relist(self.feed.generation, snapshot);
        if !self.inv.has_selection() {
            self.panel = None;
        }
        self.top();
        if self.scenario != "denied" {
            self.scenario = "live".into()
        }
    }
    fn save(&self) {
        if !self.test {
            self.layout.save()
        }
    }
    fn menu_trigger(
        &self,
        button: Stateful<Div>,
        menu: Menu,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.menu;
        button
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| this.menu_on_press = open),
            )
            .on_click(cx.listener(move |this, event, w, cx| {
                // Outside dismissal occurs on mouse-down before the trigger click.
                if matches!(event, ClickEvent::Mouse(_)) && this.menu_on_press == Some(menu) {
                    this.menu = None;
                    #[cfg(feature = "live")]
                    this.sync_namespaces(cx);
                    #[cfg(feature = "live")]
                    let target = if menu == Menu::Namespace {
                        &this.state.namespace_trigger
                    } else {
                        &this.focus
                    };
                    #[cfg(not(feature = "live"))]
                    let target = &this.focus;
                    w.focus(target, cx);
                    cx.notify();
                } else {
                    this.toggle(menu, w, cx);
                }
            }))
    }
    fn toggle(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = (self.menu != Some(menu)).then_some(menu);
        #[cfg(feature = "live")]
        self.sync_namespaces(cx);
        #[cfg(feature = "live")]
        if self.menu == Some(Menu::Namespace) {
            self.state.namespace_search.update(cx, |f, cx| f.clear(cx));
            w.focus(&self.state.namespace_search.read(cx).focus.clone(), cx);
            cx.notify();
            return;
        }
        self.picker.update(cx, |field, cx| field.clear(cx));
        #[cfg(feature = "live")]
        if self.menu == Some(Menu::Resource) {
            self.reset_picker();
        }
        #[cfg(feature = "live")]
        if self.menu == Some(Menu::Cluster) {
            self.open_cluster_list(cx);
        }
        if self.menu.is_some() && menu != Menu::Cluster {
            w.focus(&self.picker.read(cx).focus.clone(), cx)
        } else {
            w.focus(&self.focus, cx)
        }
        cx.notify()
    }
    fn tab_focus(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "tab" {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return;
        }
        // The web platform checks propagation to prevent the browser
        // moving focus a second time after GPUI handles Tab.
        cx.stop_propagation();
        if modifiers.shift {
            w.focus_prev(cx)
        } else {
            w.focus_next(cx)
        }
    }
    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(all(feature = "live", target_family = "wasm"))]
        if self.about.is_some() {
            return;
        }
        #[cfg(feature = "volume-browser")]
        if self.volume_key(event, w, cx) {
            return;
        }
        #[cfg(feature = "live")]
        if self.cluster_key(event, w, cx) {
            return;
        }
        #[cfg(feature = "pod-shells")]
        if self.terminal_focused(w, cx) {
            return;
        }
        #[cfg(feature = "pod-shells")]
        if self.dock_maximized() {
            self.tab_focus(event, w, cx);
            return;
        }
        #[cfg(feature = "live")]
        if self.menu.is_none() && !self.overlay && self.search_shortcut(event, w, cx) {
            cx.stop_propagation();
            return;
        }
        #[cfg(feature = "live")]
        if self.resource_key(event, w, cx)
            || self.namespace_key(event, w, cx)
            || self.cron_key(event, w, cx)
            || self.flux_key(event, w, cx)
        {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => {
                if self.menu.take().is_none() {
                    if self.overlay {
                        self.overlay = false
                    } else {
                        self.close()
                    }
                }
                #[cfg(feature = "live")]
                self.sync_namespaces(cx);
                #[cfg(feature = "live")]
                if let Some(view) = &self.state.flux {
                    w.focus(&view.focus, cx);
                    cx.notify();
                    return;
                }
                w.focus(&self.focus, cx)
            }
            "tab" => self.tab_focus(event, w, cx),
            #[cfg(not(feature = "live"))]
            "enter"
                if self.menu == Some(Menu::Namespace)
                    && self.picker.read(cx).focus.is_focused(w) =>
            {
                cx.stop_propagation();
                let text = self.picker.read(cx).text.trim().to_ascii_lowercase();
                if !text.is_empty()
                    && let Some(ns) = self.namespaces(&text).into_iter().next()
                {
                    self.choose_ns(ns, cx)
                }
            }
            #[cfg(not(feature = "live"))]
            "enter" if self.menu == Some(Menu::Resource) => {
                self.menu = None;
                w.focus(&self.focus, cx)
            }
            "up" | "down" if self.focus.is_focused(w) && !self.inv.visible.is_empty() => {
                let pos = self
                    .inv
                    .selected()
                    .and_then(|i| self.inv.position(i))
                    .map(|i| {
                        if event.keystroke.key == "up" {
                            i.saturating_sub(1)
                        } else {
                            (i + 1).min(self.inv.visible.len() - 1)
                        }
                    })
                    .unwrap_or(0);
                self.select(self.inv.visible[pos], cx);
                self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest)
            }
            _ => return,
        }
        cx.notify()
    }
    #[cfg(not(feature = "live"))]
    fn namespaces(&self, q: &str) -> Vec<String> {
        let mut names: Vec<_> = (0..50)
            .filter(|_| self.scenario != "namespace-denied")
            .map(namespace)
            .filter(|s| s.contains(q))
            .collect();
        if names.is_empty()
            && !q.is_empty()
            && q.len() <= 63
            && q.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            && !q.starts_with('-')
            && !q.ends_with('-')
        {
            names.push(q.to_owned())
        }
        names
    }
    fn choose_ns(&mut self, name: String, cx: &mut Context<Self>) {
        #[cfg(not(feature = "live"))]
        let mut scopes = self.inv.scope().to_vec();
        #[cfg(feature = "live")]
        let mut scopes = self.resource_scope().to_owned();
        #[cfg(feature = "live")]
        self.state.namespace_search.update(cx, |f, cx| f.clear(cx));
        if name.is_empty() {
            if scopes.is_empty() {
                return;
            }
            scopes.clear()
        } else if scopes.contains(&name) {
            scopes.retain(|s| s != &name)
        } else {
            scopes.push(name)
        }
        #[cfg(not(feature = "live"))]
        {
            self.panel = None;
            self.inv.set_scope(scopes);
        }
        #[cfg(feature = "live")]
        {
            self.select_namespaces(&scopes);
            self.open_scope(scopes, cx);
        }
        self.top();
        #[cfg(not(feature = "live"))]
        self.picker.update(cx, |f, cx| f.clear(cx));
        cx.notify()
    }
    #[cfg(feature = "live")]
    fn about_button(&self, brand: Div, cx: &mut Context<Self>) -> Stateful<Div> {
        let button = brand
            .id("about")
            .track_focus(&self.brand_focus)
            .role(accesskit::Role::Button)
            .focus_label(crate::about::TITLE, "button")
            .cursor_pointer()
            .rounded_md()
            .focus_visible(|el| el.bg(rgb(RAISED)));
        #[cfg(target_family = "wasm")]
        if self.about.is_some() {
            return button;
        }
        button
            .tooltip(|_, cx| cx.new(|_| Tip(crate::about::TITLE.into())).into())
            .on_click(cx.listener(|this, _, w, cx| this.show_about(w, cx)))
    }

    #[cfg(all(feature = "live", target_family = "wasm"))]
    fn show_about(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.about.is_some() {
            return;
        }
        let about = cx.new(|cx| crate::about::About::new(w, cx));
        cx.subscribe_in(&about, w, |this, _, _: &crate::about::Dismiss, w, cx| {
            this.about = None;
            w.focus(&this.brand_focus, cx);
            cx.notify();
        })
        .detach();
        self.about = Some(about);
        cx.notify();
    }

    fn header(&self, header: crate::WindowHeader, cx: &mut Context<Self>) -> Div {
        #[cfg(feature = "live")]
        let cluster = self.cluster_label();
        #[cfg(not(feature = "live"))]
        let cluster = if self.gke {
            "synthetic-gke"
        } else {
            "synthetic-local"
        };
        let web = cfg!(target_family = "wasm");
        let compact = web && self.width <= 500.;
        let brand = line()
            .w(px(if !web {
                header.cluster_left() - header.inset() - 6.
            } else if compact {
                54.
            } else if web && self.width <= 680. {
                174.
            } else {
                202.
            }))
            .when(compact, |el| el.flex_col().gap_0().line_height(px(13.)))
            .child(img(self.logo.clone()).w(px(23.)).h(px(25.)))
            .when(!compact, |el| {
                el.child(
                    div()
                        .text_size(px(if web { 16. } else { 15. }))
                        .font_weight(FontWeight::BOLD)
                        .child("kubecmdr"),
                )
            })
            .when(web, |el| {
                el.child(
                    div()
                        .text_size(px(if compact { 11. } else { 12. }))
                        .text_color(rgb(0xcebfb8))
                        .child({
                            #[cfg(feature = "live")]
                            let mode = self.cluster_mode();
                            #[cfg(not(feature = "live"))]
                            let mode = if cfg!(target_family = "wasm") {
                                "Local web"
                            } else {
                                "Desktop"
                            };
                            mode
                        }),
                )
            });
        #[cfg(feature = "live")]
        let brand = self.about_button(brand, cx);
        line()
            .h(px(crate::HEADER_HEIGHT))
            .bg(rgb(CHROME))
            .text_color(rgb(LIGHT))
            .pl(px(header.inset()))
            .pr(px(12.))
            .child(brand)
            .child(
                line()
                    .id("cluster")
                    .focusable()
                    .tab_index(0)
                    .aria_label("Cluster")
                    .role(accesskit::Role::Button)
                    .h(px(28.))
                    .px(px(8.))
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(0x514853))
                    .rounded(px(6.))
                    .bg(rgb(RAISED))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_shrink_1()
                    .min_w_0()
                    .max_w(px((self.width * 0.45).min(520.)))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(cluster),
                    )
                    .map(|b| {
                        #[cfg(feature = "live")]
                        let b = self.cluster_feedback(b);
                        b.child(
                            icon(if self.menu == Some(Menu::Cluster) {
                                "ChevronUp"
                            } else {
                                "ChevronDown"
                            })
                            .text_color(rgb(LIGHT)),
                        )
                    })
                    .map(|b| self.menu_trigger(b, Menu::Cluster, cx)),
            )
            .child(header.titlebar_space())
            .child({
                #[cfg(feature = "live")]
                let status = if self.state.editable {
                    "YAML editing available"
                } else {
                    "YAML editing disabled"
                };
                #[cfg(not(feature = "live"))]
                let status = "Synthetic data · Read only";
                let guard = line()
                    .text_size(px(12.))
                    .text_color(rgb(0xcebfb8))
                    .child(icon("ShieldCheck").text_color(rgb(0xcebfb8)))
                    .when(self.width > 380., |el| el.child(status));
                #[cfg(feature = "live")]
                let guard = {
                    let description = format!("{status}\n{}", self.permissions_label());
                    guard
                        .id("permissions")
                        .role(accesskit::Role::Label)
                        .aria_label(description.clone())
                        .tooltip(move |_, cx| cx.new(|_| Tip(description.clone())).into())
                };
                guard
            })
            .map(|bar| {
                #[cfg(feature = "live")]
                let bar = bar.children(self.sign_out_button(cx));
                bar.children(header.exit_button())
            })
    }
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let compact = self.width <= 680.;
        let hidden = self.narrow || self.layout.closed;
        let overlay = self.overlay;
        #[cfg(feature = "live")]
        let scope = self.resource_scope();
        #[cfg(not(feature = "live"))]
        let scope = self.inv.scope();
        let ns = match scope.len() {
            0 => "All namespaces".into(),
            1 => scope[0].clone(),
            n => format!("{n} namespaces"),
        };
        let caption = self
            .inv
            .kind
            .as_ref()
            .map(|k| k.title())
            .unwrap_or("Pods".into());
        #[cfg(feature = "live")]
        let caption = if self.state.flux.is_some() {
            "FluxCD".into()
        } else if self.state.routes.is_some() {
            "Routes".into()
        } else if self.state.info.is_some() {
            "Info".to_string()
        } else {
            caption
        };
        #[cfg(feature = "live")]
        let status = self
            .route_count()
            .unwrap_or_else(|| self.state.watch.health.label().into());
        #[cfg(not(feature = "live"))]
        let status = match self.scenario.as_str() {
            "stale" => "Disconnected · stale",
            "denied" => "Manual refresh",
            "expired" => "Session expired",
            "error" => "Load failed",
            _ => "Live",
        };
        let mut bar = line()
            .h(px(41.))
            .px(px(if compact { 6. } else { 12. }))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                control("sidebar", "Toggle sidebar")
                    .w(px(28.))
                    .px_0()
                    .justify_center()
                    .child(
                        icon(if hidden {
                            "PanelLeftOpen"
                        } else {
                            "PanelLeftClose"
                        })
                        .size(px(18.)),
                    )
                    // Outside dismissal and blur can run before the completed click.
                    // Toggle the state the user saw when the press began.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, _| {
                            this.overlay_on_press = overlay;
                        }),
                    )
                    .on_click(cx.listener(|this, event, _w, cx| {
                        if this.narrow {
                            this.overlay = !match event {
                                ClickEvent::Mouse(_) => this.overlay_on_press,
                                _ => this.overlay,
                            };
                            #[cfg(feature = "live")]
                            if this.overlay {
                                _w.focus(&this.nav.read(cx).focus.clone(), cx);
                            }
                        } else {
                            this.layout.closed = !this.layout.closed;
                            this.save()
                        }
                        cx.notify()
                    })),
            );
        bar = if hidden {
            bar.child(
                control("resource", "Resource kind")
                    .max_w(px(if compact { 92. } else { 220. }))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(caption)
                    .child(icon("ChevronDown"))
                    .map(|b| self.menu_trigger(b, Menu::Resource, cx)),
            )
        } else {
            bar.child(
                div()
                    .text_size(px(18.))
                    .mr(px(4.))
                    .font_weight(FontWeight::BOLD)
                    .max_w(px(if compact { 92. } else { 220. }))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(caption),
            )
        };
        #[cfg(feature = "live")]
        if self.state.flux.is_some() {
            return self.flux_toolbar(bar, compact, cx);
        }
        #[cfg(feature = "live")]
        if self.state.info.is_some() {
            return self.info_toolbar(bar, compact, cx);
        }
        bar.when(self.inv.kind.as_ref().is_none_or(|k| k.namespaced), |bar| {
            let button = control("ns", format!("Namespaces {ns}"))
                .aria_expanded(self.menu == Some(Menu::Namespace))
                .when(self.menu == Some(Menu::Namespace), |b| {
                    b.bg(rgb(TINT)).border_color(rgb(0xe4a178))
                });
            #[cfg(feature = "live")]
            let button = {
                let explorer = cx.weak_entity();
                button
                    .track_focus(&self.state.namespace_trigger)
                    .tooltip(move |_, cx| {
                        let title = explorer
                            .read_with(cx, |this, _| {
                                let scope = this.resource_scope();
                                if scope.is_empty() {
                                    "All namespaces".into()
                                } else {
                                    scope.join(", ")
                                }
                            })
                            .unwrap_or_default();
                        cx.new(|_| Tip(title)).into()
                    })
            };
            bar.child(
                button
                    .w(px(if compact { 107. } else { 143. }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(ns),
                    )
                    .child(icon("ChevronDown"))
                    .map(|b| self.menu_trigger(b, Menu::Namespace, cx)),
            )
        })
        .child(
            div()
                .w(px(350.))
                .flex_shrink(1.)
                .min_w_0()
                .child(self.search.clone()),
        )
        .when(!compact, |el| el.child(div().flex_grow(1.).min_w_0()))
        .child(
            line()
                .text_size(px(12.))
                .text_color(rgb(if status == "Live" { GREEN } else { MUTED }))
                .child(
                    div()
                        .rounded_full()
                        .size(px(7.))
                        .bg(rgb(if status == "Live" { 0x169879 } else { 0xa48f86 })),
                )
                .when(!compact, |el| el.child(status)),
        )
        .child(
            control("refresh", "Refresh")
                .child(icon("RefreshCw"))
                .when(!compact, |el| el.child("Refresh"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh(cx);
                    cx.notify()
                })),
        )
    }
    #[cfg(not(feature = "live"))]
    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.nav.read(cx).text.to_ascii_lowercase();
        let mut menu = column()
            .id("nav-list")
            .overflow_y_scroll()
            .flex_1()
            .pt(px(6.));
        for &(icon_name, section, items) in SECTIONS {
            let matching = items
                .iter()
                .filter(|item| item.to_lowercase().contains(&query))
                .collect::<Vec<_>>();
            if matching.is_empty() {
                continue;
            }
            menu = menu.child(
                line()
                    .rounded(px(5.))
                    .bg(rgb(RAISED))
                    .h(px(24.))
                    .mt(px(4.))
                    .mb(px(3.))
                    .px(px(7.))
                    .child(icon(icon_name).text_color(rgb(PEACH)))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.))
                            .child(section),
                    ),
            );
            for &label in matching {
                let active = label == "Pods";
                menu = menu.child(
                    line()
                        .id(label)
                        .w_full()
                        .h(px(26.))
                        .pl(px(15.))
                        .rounded(px(5.))
                        .child(label)
                        .when(active, |el| {
                            el.bg(rgb(0x533629))
                                .text_color(rgb(PEACH))
                                .border_l(px(3.))
                                .border_color(rgb(PEACH))
                                .pl(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.overlay = false;
                                    w.focus(&this.focus, cx);
                                    cx.notify()
                                }))
                        })
                        .when(!active, |el| {
                            el.text_color(rgb(0xcebfb8)).tooltip(|_, cx| {
                                cx.new(|_| Tip("Only Pods is available in this preview".into()))
                                    .into()
                            })
                        }),
                );
            }
        }
        column()
            .relative()
            .flex_shrink_0()
            .h_full()
            .bg(rgb(CHROME))
            .text_color(rgb(LIGHT))
            .w(px(self.layout.sidebar(self.width)))
            .px(px(8.))
            .pt(px(6.))
            .child(self.nav.clone())
            .child(menu)
            .child(self.divider(false, cx))
    }
    fn popup(
        &self,
        menu: Menu,
        header: crate::WindowHeader,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        #[cfg(feature = "live")]
        if menu == Menu::Cluster {
            return self.cluster_menu(header, cx);
        }
        let left = if menu == Menu::Cluster {
            header.cluster_left()
        } else {
            self.sidebar_width() + if menu == Menu::Namespace { 98. } else { 12. }
        };
        let mut panel = column()
            .id("popup")
            .when(menu == Menu::Cluster, |el| {
                el.absolute().top(px(crate::HEADER_HEIGHT - 4.))
            })
            .left(px(left.min((self.width - 265.).max(0.))))
            .w(px(255.))
            .max_h(px((self.height - 100.).clamp(80., 415.)))
            .p_2()
            .bg(rgb(WHITE))
            .border_1()
            .border_color(rgb(BORDER))
            .rounded_md()
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu = None;
                #[cfg(feature = "live")]
                this.sync_namespaces(cx);
                cx.notify()
            }));
        #[cfg(feature = "live")]
        {
            panel = panel.track_focus(&self.state.popup_focus);
        }
        if menu == Menu::Cluster {
            #[cfg(not(feature = "live"))]
            for (flag, name) in [(false, "synthetic-local"), (true, "synthetic-gke")] {
                panel = panel.child(
                    control(name, name)
                        .border_0()
                        .child(name)
                        .when(flag == self.gke, |el| el.child(icon("Check")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.menu = None;
                            this.close();
                            this.feed.switch_context();
                            this.gke = flag;
                            this.scenario = "live".into();
                            this.inv.set_scope(vec![]);
                            this.refresh(cx);
                            cx.notify()
                        })),
                );
            }
            return panel;
        }
        #[cfg(feature = "live")]
        {
            if menu == Menu::Namespace {
                let width = (self.width - 24.).clamp(1., 292.);
                let x = if self.width <= 680. {
                    12.
                } else {
                    left.min(self.width - width - 12.)
                };
                #[cfg(target_family = "wasm")]
                let panel = panel.on_action(cx.listener(
                    |this, query: &crate::web_focus::DescribeFocus, _, _| {
                        this.namespace_focus(query)
                    },
                ));
                return panel
                    .role(accesskit::Role::Dialog)
                    .aria_label("Choose namespaces")
                    .left(px(x))
                    .w(px(width))
                    .max_h(px((self.height - 100.).clamp(80., 440.)))
                    .p_1()
                    .border_color(rgb(LINE))
                    .rounded(px(10.))
                    .child(
                        div()
                            .mx(px(2.))
                            .mt(px(2.))
                            .mb_1()
                            .child(self.state.namespace_search.clone()),
                    )
                    .child(self.namespace_options(cx));
            }
            panel
                .child(self.picker.clone())
                .child(self.resource_options(true, cx))
        }
        #[cfg(not(feature = "live"))]
        {
            let q = self.picker.read(cx).text.trim().to_ascii_lowercase();
            let mut options = column().id("options").overflow_y_scroll().mt_1();
            if menu == Menu::Resource {
                if "pods".contains(&q) {
                    options = options.child(
                        control("pods-option", "Pods")
                            .border_0()
                            .child("Pods")
                            .on_click(
                                cx.listener(|this, _, w, cx| this.toggle(Menu::Resource, w, cx)),
                            ),
                    )
                }
            } else {
                if self.scenario == "namespace-denied" {
                    options = options.child(
                        div()
                            .px_2()
                            .text_color(rgb(MUTED))
                            .child("Discovery denied. Enter a namespace."),
                    );
                }
                let mut names = self.namespaces(&q);
                names.insert(0, String::new());
                for name in names {
                    let label = if name.is_empty() {
                        "All namespaces".into()
                    } else {
                        name.clone()
                    };
                    let active = if name.is_empty() {
                        self.inv.scope().is_empty()
                    } else {
                        self.inv.scope().contains(&name)
                    };
                    options = options.child(
                        control(SharedString::from(label.clone()), label.clone())
                            .border_0()
                            .child(label)
                            .when(active, |el| el.bg(rgb(TINT)).child(icon("Check")))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.choose_ns(name.clone(), cx)),
                            ),
                    );
                }
            }
            panel.child(self.picker.clone()).child(options)
        }
    }
    fn sidebar_width(&self) -> f32 {
        #[cfg(feature = "live")]
        if self.inv.kind.is_none()
            && self.state.info.is_none()
            && self.state.routes.is_none()
            && self.state.flux.is_none()
        {
            return 0.;
        }
        if self.narrow || self.layout.closed {
            0.
        } else {
            self.layout.sidebar(self.width)
        }
    }
    fn move_divider(&mut self, event: &MouseMoveEvent, _w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "pod-shells")]
        self.drag_dock(event, _w, cx);
        if let Some((details, offset)) = self.drag {
            if event.pressed_button != Some(MouseButton::Left) {
                self.drag = None;
                self.save();
                return;
            }
            let position = if details {
                -f32::from(event.position.y)
            } else {
                f32::from(event.position.x)
            };
            self.resize(details, Some(offset + position));
            cx.notify()
        }
    }

    fn release_divider(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        #[cfg(feature = "pod-shells")]
        self.finish_dock_drag();
        if self.drag.take().is_some() {
            self.save();
        }
    }

    fn resize(&mut self, details: bool, value: Option<f32>) {
        if details {
            self.layout.height = value.map(|v| v.clamp(160., (self.height - 204.).max(160.)))
        } else {
            let max = if self.narrow {
                self.width * 0.85
            } else {
                self.width - 660.
            };
            let amount = value.map(|v| v.clamp(160., max.clamp(160., 520.)));
            if self.narrow {
                self.layout.overlay = amount
            } else {
                self.layout.width = amount
            }
        }
    }
    pub fn divider(&self, details: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let size = if details {
            #[cfg(feature = "live")]
            {
                self.panel_height()
            }
            #[cfg(not(feature = "live"))]
            {
                self.layout.details(self.height - crate::HEADER_HEIGHT)
            }
        } else {
            self.layout.sidebar(self.width)
        };
        div()
            .id(if details { "h-divider" } else { "v-divider" })
            .absolute()
            .focusable()
            .tab_index(0)
            .role(accesskit::Role::Splitter)
            .aria_label(if details {
                "Resize details"
            } else {
                "Resize sidebar"
            })
            .when(details, |el| {
                el.top_0().left_0().w_full().h(px(5.)).cursor_row_resize()
            })
            .when(!details, |el| {
                el.right_0().top_0().w(px(5.)).h_full().cursor_col_resize()
            })
            .hover(|el| el.bg(rgb(PEACH)))
            .focus_visible(|el| el.bg(rgb(PEACH)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if e.click_count > 1 {
                        this.resize(details, None);
                        this.save()
                    } else {
                        this.drag = Some((
                            details,
                            size - if details {
                                -f32::from(e.position.y)
                            } else {
                                f32::from(e.position.x)
                            },
                        ))
                    }
                    cx.notify()
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let v = match e.keystroke.key.as_str() {
                    "home" => 0.,
                    "end" => 100000.,
                    "up" if details => size + 16.,
                    "down" if details => size - 16.,
                    "right" if !details => size + 16.,
                    "left" if !details => size - 16.,
                    _ => return,
                };
                this.resize(details, Some(v));
                this.save();
                cx.stop_propagation();
                cx.notify()
            }))
    }
}
impl Render for Explorer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(all(feature = "live", target_family = "wasm"))]
        {
            crate::web_focus::after_render(w, cx);
            self.web_table = None;
            cx.defer_in(w, |this, _, _| {
                if let Some(table) = &mut this.web_table {
                    table.publish(&this.inv);
                } else {
                    crate::table::web::clear();
                }
            });
        }
        self.width = w.viewport_size().width.into();
        self.height = w.viewport_size().height.into();
        let header = crate::WindowHeader::new(
            !cfg!(target_family = "wasm") && (w.is_fullscreen() || w.is_simple_fullscreen()),
        );
        #[cfg(feature = "live")]
        if self.show_connections() {
            self.ages = Default::default();
            let root = self.connections(header, cx);
            #[cfg(target_family = "wasm")]
            let root = root.relative().children(self.about.clone());
            return root.into_any_element();
        }
        #[cfg(feature = "port-forwards")]
        if self.forward_dialog_open() {
            self.ages = Default::default();
            return self.forward_area(cx).into_any_element();
        }
        #[cfg(feature = "live")]
        if self.state.actions.is_some() && !self.show_row_actions() {
            self.ages = Default::default();
            return self.actions_area(w, cx).into_any_element();
        }
        #[cfg(feature = "live")]
        if self.state.editor.is_some() {
            self.ages = Default::default();
            return self.edit_area(w, cx).into_any_element();
        }
        #[cfg(feature = "pod-shells")]
        let dock = self.render_dock(w, cx);
        #[cfg(feature = "pod-shells")]
        let maximized = self.dock_maximized();
        #[cfg(not(feature = "pod-shells"))]
        let maximized = false;
        let narrow = self.width <= 910.;
        // The docked sidebar and overlay have independent resize handles.
        // Finish the old drag before a move can resize the other panel.
        if narrow != self.narrow && matches!(self.drag, Some((false, _))) {
            self.drag = None;
            self.save();
        }
        self.narrow = narrow;
        if !self.narrow {
            self.overlay = false
        }
        let sidebar = self.sidebar_width();
        #[cfg(feature = "live")]
        let area = if maximized {
            self.ages = Default::default();
            column()
        } else {
            self.connected_area(sidebar, w, cx)
        };
        // A pending connection can finish under About. Keep the Save popup
        // and its focus request pending until the top dialog is dismissed.
        #[cfg(all(feature = "live", target_family = "wasm"))]
        let about_open = self.about.is_some();
        #[cfg(not(all(feature = "live", target_family = "wasm")))]
        let about_open = false;
        #[cfg(feature = "live")]
        if !about_open {
            self.focus_cluster_panel(w, cx);
        }
        #[cfg(not(feature = "live"))]
        let area = {
            if self.test {
                let s = format!(
                    "pods:{}",
                    serde_json::json!({"generation":self.feed.generation,"rows":self.inv.visible.len(),"uid":self.inv.selected().map(|i|&self.inv.entry(i).row.uid),"desc":self.inv.descending,"overlay":self.overlay,"first":self.first,"tick":self.tick,"scenario":self.scenario,"gke":self.gke,"tab":self.panel.as_ref().map(|p|p.tab),"stale":self.panel.as_ref().is_some_and(|p|p.error.is_some()),"expanded":self.panel.as_ref().is_some_and(|p|p.expanded)})
                );
                #[cfg(target_family = "wasm")]
                web_sys::console::log_1(&s.into());
                #[cfg(not(target_family = "wasm"))]
                if self.tick % 10 == 0 {
                    println!("{s}")
                }
            }
            let mut area = column()
                .flex_1()
                .h_full()
                .bg(rgb(WHITE))
                .child(self.toolbar(cx));
            if self.inv.status_filter.is_some() {
                area = area.child(
                    control("clear", "Clear Pending filter")
                        .child("Status · Pending")
                        .child(icon("X"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inv.status_filter = None;
                            this.inv.rebuild();
                            cx.notify()
                        })),
                )
            }
            if self.scenario == "stale" {
                area = area.child(
                    line()
                        .text_color(rgb(ACCENT))
                        .px_3()
                        .child("Watch interrupted. Showing stale data. Refresh to retry."),
                )
            }
            if matches!(self.scenario.as_str(), "expired" | "error" | "denied") {
                area = area.child(line().px_3().text_color(rgb(ACCENT)).child(
                    match self.scenario.as_str() {
                        "expired" => "Session expired. Refresh to restart the fixture.",
                        "error" => "Unable to list Pods. Refresh to retry.",
                        _ => "Watch denied. Refresh manually to update the list.",
                    },
                ));
            }
            let slot = self.inv.selected();
            if slot.is_none() || !self.panel.as_ref().is_some_and(|p| p.expanded) {
                area = area.child(self.table(self.width - sidebar, w, cx));
            }
            if let Some(slot) = slot {
                area = area.child(self.details(slot, self.width - sidebar, cx))
            }
            area
        };
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(!maximized && sidebar > 0., |el| el.child(self.nav(cx)))
            .child(area);
        let root = column()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(18.))
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::move_divider))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_divider))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_divider))
            .child(self.header(header, cx));
        #[cfg(feature = "live")]
        let root = root.children(self.identity_notice(cx));
        #[cfg(all(feature = "live", target_family = "wasm"))]
        let root = root.on_action(cx.listener(
            |this, query: &crate::web_focus::DescribeFocus, w, _| {
                if !this.focus.is_focused(w) {
                    return;
                }
                let inv = &this.inv;
                if let Some(id) = inv.selected() {
                    let kind = inv.kind.as_ref().map_or("Pod", |k| k.kind.as_str());
                    if let Some(position) = inv.position(id) {
                        query.label(
                            &format!(
                                "{kind} {}, {} of {}",
                                inv.entry(id).row_label(),
                                position + 1,
                                inv.visible.len()
                            ),
                            "",
                        );
                    }
                }
            },
        ));
        #[cfg(feature = "volume-browser")]
        let root = root.children(self.volume_notices(cx));
        #[cfg(feature = "port-forwards")]
        let root = root.children(self.forward_alerts(w, cx));
        // Anchor the sidebar and toolbar pickers below any connection alerts.
        let workspace = column()
            .relative()
            .flex_1()
            .when(!maximized, |el| el.child(body));
        #[cfg(feature = "pod-shells")]
        let workspace = workspace.when_some(dock, |el, dock| el.child(dock));
        let workspace = workspace
            .when(self.overlay, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(41.))
                        .bottom_0()
                        .left_0()
                        .occlude()
                        // The overlay masks the root when dragging its edge inward.
                        .on_mouse_move(cx.listener(Self::move_divider))
                        .shadow_lg()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.overlay = false;
                            cx.notify()
                        }))
                        .child(self.nav(cx)),
                )
            })
            .when_some(
                self.menu.filter(|m| !about_open && *m != Menu::Cluster),
                |el, m| {
                    // Let the picker list shrink to the space below the toolbar,
                    // including when alerts wrap or appear while it is open.
                    el.child(
                        column()
                            .absolute()
                            .top(px(37.))
                            .bottom(px(10.))
                            .left_0()
                            .right_0()
                            .items_start()
                            .child(self.popup(m, header, cx)),
                    )
                },
            );
        let root = root
            .child(workspace)
            .when(!about_open && self.menu == Some(Menu::Cluster), |el| {
                el.child(self.popup(Menu::Cluster, header, cx))
            });
        #[cfg(feature = "live")]
        let root = root.children(self.row_action_menu(w, cx));
        #[cfg(feature = "live")]
        let cluster_dialog = self.cluster_dialog(cx);
        #[cfg(all(feature = "live", target_family = "wasm"))]
        if cluster_dialog.is_some()
            || self.show_row_actions()
            || self.menu.is_some()
            || self.overlay
            || about_open
        {
            self.web_table = None;
        }
        #[cfg(feature = "live")]
        let root = root.children(cluster_dialog);
        #[cfg(feature = "volume-browser")]
        let root = {
            let overlay = self.volume_overlay(cx);
            #[cfg(target_family = "wasm")]
            if overlay.is_some() {
                self.web_table = None;
            }
            root.children(overlay)
        };
        #[cfg(all(feature = "live", target_family = "wasm"))]
        let root = root.children(self.about.clone());
        root.into_any_element()
    }
}
