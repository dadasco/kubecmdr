//! A single active inventory. GPUI owns both subscriptions and drops them on disconnect.
use super::*;
use crate::adapter::Host;
use gpui_pods::{
    inventory::Column,
    live_protocol::{Choice, Health, Payload, Watch, choices, cloud_choices, subscription},
    resources::{Kind, SECTIONS, discover},
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

pub(super) struct Live {
    host: Option<Host>,
    connection: Option<String>,
    kinds: Vec<Kind>,
    choices: Vec<Choice>,
    pub(super) cluster: String,
    pub(super) namespaces: Vec<String>,
    scope: Vec<String>,
    pub(super) watch: Watch,
    generation: u64,
    task: Option<Task<()>>,
    discovery: Option<Task<()>>,
    identity: Option<Task<()>>,
    busy: bool,
    notice: &'static str,
    expanded: bool,
}
enum Destination {
    Choices(Vec<Choice>),
    Connected {
        connection: String,
        kinds: Vec<Kind>,
        namespace: String,
        identity: Option<Value>,
    },
}

async fn resolve(host: Host, command: Value) -> Result<Destination, ()> {
    let result = host.call(command.clone()).await?;
    match result["type"].as_str() {
        Some("sources") => {
            let mut list = choices(&result);
            if let Ok(saved) = host.call(json!({"type":"localChoices"})).await {
                list.extend(choices(&saved));
            }
            Ok(Destination::Choices(list))
        }
        Some("projects" | "clusters") => Ok(Destination::Choices(cloud_choices(&command, &result))),
        Some("connected") => {
            let connection = result["connection"].as_str().ok_or(())?.to_owned();
            let namespace = result["namespace"].as_str().unwrap_or_default().to_owned();
            let kinds = host
                .call(json!({"type":"kinds","connection":connection}))
                .await
                .ok()
                .and_then(|mut data| serde_json::from_value(data["kinds"].take()).ok())
                .map(discover)
                .unwrap_or_default();
            if kinds.is_empty() {
                let _ = host
                    .call(json!({"type":"disconnect","connection":connection}))
                    .await;
                return Err(());
            }
            let selection = &command["selection"];
            let identity = (selection["type"] == "local" && result["oidc"] != false).then(|| {
                json!({
                    "type":"oidcInfo","source":selection["source"],"context":selection["context"]
                })
            });
            Ok(Destination::Connected {
                identity,
                connection,
                kinds,
                namespace,
            })
        }
        _ => Err(()),
    }
}

impl Explorer {
    pub fn new(_args: &str, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let search = cx.new(|cx| Field::new("Search by name", false, cx));
        let nav = cx.new(|cx| Field::new("Filter resources", true, cx));
        let picker = cx.new(|cx| Field::new("Search", false, cx));
        cx.observe(&search, |this, field, cx| {
            let q = field.read(cx).text.trim().to_ascii_lowercase();
            if q != this.inv.query {
                this.inv.filter(&q);
                this.top();
                cx.notify()
            }
        })
        .detach();
        for field in [&nav, &picker] {
            cx.observe(field, |_, _, cx| cx.notify()).detach()
        }
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if weak
                    .update(cx, |this, cx| {
                        if this.inv.kind.is_some() {
                            this.tick += 10;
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
        let mut this = Self {
            state: Live {
                host: Host::new().ok(),
                connection: None,
                kinds: vec![],
                choices: vec![],
                cluster: "Choose cluster".into(),
                namespaces: vec![],
                scope: vec![],
                watch: Watch::new(0),
                generation: 0,
                task: None,
                discovery: None,
                identity: None,
                busy: false,
                notice: "",
                expanded: false,
            },
            inv: Inventory::new(0),
            scroll: UniformListScrollHandle::new(),
            focus,
            tick: 0,
            layout: Layout::load(),
            test: false,
            search,
            nav,
            picker,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../../../../src/port-side.svg").to_vec(),
            )),
            menu: None,
            overlay: false,
            narrow: false,
            drag: None,
            width: 1200.,
            height: 800.,
        };
        this.catalog(cx);
        this
    }
    fn catalog(&mut self, cx: &mut Context<Self>) {
        self.choose(
            Choice {
                label: "Choose cluster".into(),
                command: json!({"type":"sources"}),
            },
            cx,
        )
    }
    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            self.state.notice = "The local profile is unavailable.";
            return;
        };
        self.menu = None;
        self.overlay = false;
        self.close();
        self.state.busy = true;
        self.state.notice = "Loading…";
        self.state.task = None;
        self.state.discovery = None;
        self.state.identity = None;
        self.state.generation += 1;
        self.inv = Inventory::new(self.state.generation);
        self.state.kinds.clear();
        self.state.namespaces.clear();
        self.state.choices.clear();
        self.state.scope.clear();
        self.state.cluster = "Choose cluster".into();
        self.picker.update(cx, |f, cx| f.clear(cx));
        self.search.update(cx, |f, cx| f.clear(cx));
        self.nav.update(cx, |f, cx| f.clear(cx));
        let old = self.state.connection.take();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            if let Some(id) = old {
                let _ = host
                    .call(json!({"type":"disconnect","connection":id}))
                    .await;
            }
            let result = resolve(host, choice.command).await;
            let _ = weak.update(cx, |this, cx| {
                this.state.busy = false;
                match result {
                    Err(()) => {
                        this.state.notice =
                            "Unable to open this source. Check access and try again."
                    }
                    Ok(Destination::Choices(list)) => {
                        this.state.notice = if list.is_empty() {
                            "No connections available. Set up a connection in kubecmdr."
                        } else {
                            ""
                        };
                        this.state.choices = list;
                    }
                    Ok(Destination::Connected {
                        connection,
                        kinds,
                        namespace,
                        identity,
                    }) => {
                        this.state.connection = Some(connection.clone());
                        if let Some(request) = identity {
                            this.guard_identity(connection, request, cx);
                        }
                        this.state.cluster = choice.label;
                        if !namespace.is_empty() {
                            this.state.scope.push(namespace)
                        }
                        this.state.kinds = kinds;
                        this.load_namespaces(cx);
                        this.open_kind(0, cx);
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }
    // Existing OIDC sessions may lose their identity while a watch is still open.
    fn guard_identity(&mut self, connection: String, request: Value, cx: &mut Context<Self>) {
        let Some(host) = self.state.host.clone() else {
            return;
        };
        self.state.identity = Some(cx.spawn(async move |weak, cx| {
            loop {
                let valid = host.call(request.clone()).await.is_ok_and(|info| {
                    info["type"] == "oidcInfo"
                        && info["revoked"] == false
                        && !matches!(info["state"].as_str(), None | Some("none" | "reconnect"))
                });
                if !valid {
                    let _ = weak.update(cx, |this, cx| {
                        if this.state.connection.as_ref() == Some(&connection) {
                            this.catalog(cx)
                        }
                    });
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        }));
    }
    fn load_namespaces(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.state.kinds.iter().find(|k| k.core("Namespace")) else {
            return;
        };
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let id = self.state.connection.clone().unwrap();
        let request = subscription(&id, kind, &[], self.state.generation);
        self.state.discovery = Some(cx.spawn(async move |weak, cx| {
            let Ok(mut stream) = host.stream(request) else {
                return;
            };
            while let Some(packet) = stream.next().await {
                match packet.payload {
                    Payload::Change {
                        change: Change::Snapshot { objects, .. },
                    } => {
                        let mut names: Vec<_> = objects
                            .iter()
                            .filter_map(|o| o["metadata"]["name"].as_str().map(str::to_owned))
                            .collect();
                        names.sort();
                        names.dedup();
                        let _ = weak.update(cx, |this, cx| {
                            if this.state.connection.as_ref() == Some(&id) {
                                this.state.namespaces = names;
                                cx.notify()
                            }
                        });
                        break;
                    }
                    Payload::End => break,
                    _ => {}
                }
            }
        }));
    }
    fn open_kind(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(k) = self.state.kinds.get(index).cloned() else {
            return;
        };
        self.overlay = false;
        self.menu = None;
        self.close();
        self.search.update(cx, |f, cx| f.clear(cx));
        self.inv.kind = Some(k);
        self.open_scope(self.state.scope.clone(), cx);
    }
    pub(super) fn open_scope(&mut self, scope: Vec<String>, cx: &mut Context<Self>) {
        self.state.scope = scope;
        self.start_watch(false, cx)
    }
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.start_watch(true, cx)
    }
    fn start_watch(&mut self, retry: bool, cx: &mut Context<Self>) {
        let (Some(kind), Some(host), Some(id)) = (
            self.inv.kind.clone(),
            self.state.host.clone(),
            self.state.connection.as_ref(),
        ) else {
            return;
        };
        self.state.task = None;
        self.state.generation += 1;
        let generation = self.state.generation;
        let scope = if kind.namespaced {
            self.state.scope.clone()
        } else {
            vec![]
        };
        let request = subscription(id, &kind, &scope, generation);
        let retained = retry && self.inv.has_snapshot();
        if retry {
            self.inv.restart(generation)
        } else {
            self.inv = Inventory::connected(generation, kind, scope);
            self.inv
                .filter(&self.search.read(cx).text.trim().to_ascii_lowercase());
            self.tick = 0;
            self.top();
        }
        self.state.watch = if retained {
            Watch::refreshing(generation)
        } else {
            Watch::new(generation)
        };
        self.state.task = Some(cx.spawn(async move |weak, cx| {
            if let Ok(mut stream) = host.stream(request) {
                while let Some(packet) = stream.next().await {
                    let end = matches!(packet.payload, Payload::End);
                    if !weak
                        .update(cx, |this, cx| {
                            if this.state.generation != generation {
                                return false;
                            }
                            if this.state.watch.accept(packet, &mut this.inv) {
                                cx.notify()
                            }
                            true
                        })
                        .unwrap_or(false)
                        || end
                    {
                        return;
                    }
                }
            }
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation == generation {
                    this.state.watch.fail();
                    cx.notify()
                }
            });
        }));
        cx.notify()
    }
    pub fn select(&mut self, slot: usize) {
        self.inv.select(slot)
    }
    pub(super) fn close(&mut self) {
        self.state.expanded = false;
        self.inv.deselect()
    }
    pub(super) fn cluster_menu(
        &self,
        panel: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = if self.state.connection.is_some() {
            "Disconnect and switch cluster"
        } else {
            "Reload connections"
        };
        panel.child(
            control("connections", label)
                .child(label)
                .on_click(cx.listener(|this, _, _, cx| this.catalog(cx))),
        )
    }
    fn matching(&self, q: &str) -> Vec<(usize, String)> {
        self.state
            .kinds
            .iter()
            .enumerate()
            .map(|(i, k)| (i, k.title()))
            .filter(|(_, name)| name.to_ascii_lowercase().contains(q))
            .collect()
    }
    pub(super) fn first_match(&mut self, cx: &mut Context<Self>) {
        if let Some((i, _)) = self
            .matching(&self.picker.read(cx).text.trim().to_ascii_lowercase())
            .first()
        {
            self.open_kind(*i, cx)
        }
    }
    fn option(&self, i: usize, label: String, cx: &mut Context<Self>) -> Stateful<Div> {
        control(("kind", i), label.clone())
            .border_0()
            .flex_shrink_0()
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.open_kind(i, cx);
                w.focus(&this.focus, cx)
            }))
    }
    pub(super) fn resource_options(
        &self,
        mut options: Stateful<Div>,
        q: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        for (i, name) in self.matching(q) {
            options = options.child(self.option(i, name, cx))
        }
        options
    }
    pub(super) fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let matches = self.matching(&self.nav.read(cx).text.to_ascii_lowercase());
        let mut menu = column()
            .id("nav-list")
            .overflow_y_scroll()
            .flex_1()
            .pt(px(6.));
        for (section, icon_name) in SECTIONS {
            let mut heading = false;
            for (i, title) in &matches {
                let k = &self.state.kinds[*i];
                if k.section != section {
                    continue;
                }
                if !heading {
                    heading = true;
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
                }
                let active = self.inv.kind.as_ref().is_some_and(|s| s.id == k.id);
                menu = menu.child(
                    self.option(*i, title.clone(), cx)
                        .w_full()
                        .h(px(26.))
                        .pl(px(15.))
                        .text_color(rgb(if active { PEACH } else { LIGHT }))
                        .bg(rgb(if active { 0x533629 } else { CHROME }))
                        .hover(|e| e.bg(rgb(RAISED))),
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
    pub(super) fn connected_area(&self, sidebar: f32, cx: &mut Context<Self>) -> Div {
        let mut area = column().flex_1().h_full().bg(rgb(WHITE));
        if self.inv.kind.is_none() {
            let mut list = column()
                .id("connections-list")
                .overflow_y_scroll()
                .gap_1()
                .mt_2();
            let q = self.picker.read(cx).text.to_ascii_lowercase();
            for (i, item) in self.state.choices.iter().enumerate() {
                if !item.label.to_ascii_lowercase().contains(&q) {
                    continue;
                }
                let choice = item.clone();
                list = list.child(
                    control(("choice", i), item.label.clone())
                        .h(px(36.))
                        .flex_shrink_0()
                        .child(icon("Server"))
                        .child(item.label.clone())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.choose(choice.clone(), cx)),
                        ),
                );
            }
            return area.p_4().child(
                column()
                    .max_w(px(560.))
                    .gap_2()
                    .child(
                        line()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(18.))
                                    .child("Connections"),
                            )
                            .child(div().flex_1())
                            .when(!self.state.busy, |el| {
                                el.child(
                                    control("reload", "Reload connections")
                                        .child("All sources")
                                        .on_click(cx.listener(|this, _, _, cx| this.catalog(cx))),
                                )
                            }),
                    )
                    .child(self.picker.clone())
                    .child(div().text_color(rgb(MUTED)).child(self.state.notice))
                    .child(list),
            );
        }
        area = area.child(self.toolbar(cx));
        let notice = match self.state.watch.health {
            Health::Failed => "Unable to load resources. Check access and refresh.",
            Health::Stale => "Watch interrupted. Showing stale data. Refresh to retry.",
            Health::Manual => "Watch unavailable. Refresh manually to update the list.",
            _ => "",
        };
        if !notice.is_empty() {
            area = area.child(line().px_3().text_color(rgb(ACCENT)).child(notice))
        }
        if self.inv.selected().is_none() || !self.state.expanded {
            area = area.child(self.table(self.width - sidebar, cx))
        }
        if let Some(slot) = self.inv.selected() {
            let entry = self.inv.entry(slot);
            let mut fields = column().id("fields").overflow_y_scroll().p_3().gap_1();
            for (key, label) in self.inv.columns() {
                let value = match key {
                    Column::Age => entry.row.created_at.clone().unwrap_or_default(),
                    Column::Restarts => entry.row.restarts.unwrap_or_default().to_string(),
                    Column::Cpu | Column::Memory => continue,
                    _ => entry.value(key).to_owned(),
                };
                fields = fields.child(property(
                    if key == Column::Age {
                        "Created".into()
                    } else {
                        label
                    },
                    value,
                ));
            }
            fields = fields.child(property("UID".into(), entry.row.uid.clone()));
            let title = line()
                .h(px(40.))
                .bg(rgb(BG))
                .px_3()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(entry.row.name.clone()),
                )
                .child(div().flex_1())
                .child(
                    control("expand", "Toggle inspector size")
                        .child(if self.state.expanded {
                            "Restore"
                        } else {
                            "Expand"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.expanded = !this.state.expanded;
                            cx.notify()
                        })),
                )
                .child(
                    control("close", "Close")
                        .child(icon("X"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close();
                            cx.notify()
                        })),
                );
            area = area.child(
                column()
                    .relative()
                    .when(self.state.expanded, |e| e.flex_1())
                    .when(!self.state.expanded, |e| {
                        e.h(px(self.layout.details(self.height))).flex_shrink_0()
                    })
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(title)
                    .child(fields)
                    .when(!self.state.expanded, |e| e.child(self.divider(true, cx))),
            );
        }
        area
    }
}
fn property(name: String, value: String) -> Div {
    line()
        .min_h(px(24.))
        .child(div().w(px(150.)).text_color(rgb(MUTED)).child(name))
        .child(div().flex_1().child(value))
}
