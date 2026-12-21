//! A single active inventory. GPUI owns its subscriptions and drops them on disconnect.
use super::*;
use crate::adapter::Host;
use cloud::Target;
use gpui_pods::{
    live_protocol::{Choice, Health, Payload, Watch, subscription},
    navigation::{Catalog, Item, Matches},
    resources::{Kind, SECTIONS, discover},
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

#[path = "connections.rs"]
mod connections;
use connections::{Chooser, clusters::Controls};
use gpui_pods::live_protocol::recovery::{
    Action as RecoveryAction, Recovery, WatchState, info_request,
};
#[path = "calendar.rs"]
mod calendar;
#[path = "flux.rs"]
mod flux;
#[path = "scroll.rs"]
mod scroll;
#[path = "secrets.rs"]
mod secrets;
use scroll::Scroll;
#[path = "cloud.rs"]
mod cloud;
#[path = "dependencies.rs"]
mod dependencies;
#[path = "details.rs"]
mod details;
#[path = "graphs.rs"]
mod graphs;
#[path = "info.rs"]
mod info;
#[path = "namespaces.rs"]
mod namespaces;
#[path = "navigation.rs"]
mod navigation;
#[path = "related.rs"]
mod related;
#[path = "routes.rs"]
mod routes;
#[path = "usage.rs"]
mod usage;

#[cfg(feature = "volume-browser")]
#[path = "volumes.rs"]
mod volumes;
pub(super) struct Live {
    #[cfg(feature = "volume-browser")]
    volumes: volumes::Manager,
    #[cfg(feature = "port-forwards")]
    forwards: details::forwards::Manager,
    #[cfg(feature = "pod-shells")]
    shells: details::shells::Dock,
    pub(super) flux: Option<flux::Browse>,
    pub(super) info: Option<info::Dashboard>,
    pub(super) routes: Option<routes::Browse>,
    calendar: Option<calendar::Calendar>,
    pub(super) actions: Option<Box<details::actions::Dialog>>,
    action_trigger: Option<(String, FocusHandle)>,
    action_notice: Option<gpui_pods::workload_actions::Notice>,
    pub(super) editor: Option<Box<details::edit::Editor>>,
    panel: Option<details::Panel>,
    secret: Option<secrets::Panel>,
    find: Entity<Field>,
    yaml_copy_focus: FocusHandle,
    host: Option<Host>,
    connection: Option<String>,
    gke: bool,
    catalog: Catalog,
    sidebar: navigation::MenuList,
    sidebar_focus: FocusHandle,
    chart_focus: [FocusHandle; 3],
    pub(super) popup_focus: FocusHandle,
    pub(super) namespace_trigger: FocusHandle,
    pub(super) namespace_search: Entity<Field>,
    quick: navigation::MenuList,
    chooser: Chooser,
    clusters: Controls,
    pub(super) cluster: String,
    pub(super) editable: bool,
    cluster_identity: (String, String),
    namespaces: Option<namespaces::Picker>,
    scope: Vec<String>,
    pub(super) watch: Watch,
    generation: u64,
    task: Option<Task<()>>,
    usage: Vec<Task<()>>,
    support_epoch: u64,
    dependencies: Option<dependencies::Dependencies>,
    dependency_epoch: u64,
    failed_support: Option<Vec<String>>,
    related: Option<related::Sources>,
    identity: Option<Task<()>>,
    advisory: Option<Advisory>,
    busy: bool,
    notice: &'static str,
    expanded: bool,
}
enum Advisory {
    NoRefresh,
    Recover(Recovery),
}

enum Destination {
    Recover(Recovery),
    Home(Chooser),
    Connected {
        connection: String,
        kinds: Vec<Kind>,
        namespace: String,
        identity: Option<bool>,
        editable: bool,
        forwarding: bool,
    },
}

async fn resolve(host: Host, choice: &Choice, local: bool) -> Result<Destination, ()> {
    let command = &choice.command;
    let result = match host.operation(command.clone()).await {
        Ok(reply) if reply["type"] != "error" => reply,
        failure => {
            if !local {
                return Err(());
            }
            let request = info_request(choice).ok_or(())?;
            let code = failure.err().unwrap_or_default();
            let mut info = host.call(request.clone()).await.unwrap_or_default();
            if code.starts_with("oidc") && info["type"] != "oidcInfo" {
                // A failed status read may be transient. Only retry this passive read.
                info = host.call(request).await.unwrap_or_default();
            }
            let mut page = Recovery::new(choice, &info, &code).ok_or(())?;
            if info["type"] != "oidcInfo" {
                page.failed("oidcStorage");
            }
            return Ok(Destination::Recover(page));
        }
    };
    match result["type"].as_str() {
        Some("sources") => Chooser::load(host, result).await.map(Destination::Home),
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
            let identity =
                (local && command["selection"]["type"] == "local" && result["oidc"] != false)
                    .then_some(result["oidc"] == true);
            let capabilities = if cfg!(any(feature = "yaml-edits", feature = "port-forwards")) {
                host.call(json!({"type":"capabilities"}))
                    .await
                    .ok()
                    .filter(|v| v["type"] == "capabilities")
                    .unwrap_or_default()
            } else {
                Value::Null
            };
            let editable = cfg!(feature = "yaml-edits") && capabilities["yamlEdits"] == true;
            let forwarding =
                cfg!(feature = "port-forwards") && capabilities["portForwarding"] == true;
            Ok(Destination::Connected {
                editable,
                forwarding,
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
    pub(super) fn permissions_label(&self) -> String {
        let mut items = Vec::new();
        if self.state.editable {
            items.push("YAML editing");
        }
        if cfg!(feature = "workload-actions") {
            items.push("Workload actions");
        }
        #[cfg(feature = "pod-shells")]
        if self.state.host.as_ref().is_some_and(Host::shells) {
            items.push("Pod shells");
        }
        if self.state.catalog.forwards {
            items.push("Port forwarding");
        }
        if cfg!(feature = "pod-files") {
            items.push("Pod Files");
        }
        if cfg!(feature = "volume-browser") {
            items.push("Volume browsing");
        }
        if items.is_empty() {
            "Read only".into()
        } else {
            items.join(" · ")
        }
    }

    pub fn new(_args: &str, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = Self::root_focus(w, cx);
        Self::protect_window(w, cx);
        #[cfg(not(target_family = "wasm"))]
        crate::about::install_menu(w, cx);
        Self::observe_conceal(w, cx);
        let search = cx.new(|cx| Field::new("Search by name", false, cx));
        let nav = cx.new(|cx| Field::new("Filter resources", true, cx));
        let picker = cx.new(|cx| Field::new("Search", false, cx));
        let namespace_search = cx.new(|cx| Field::dialog_search("Find namespace", cx));
        cx.observe(&namespace_search, |this, field, cx| {
            if let Some(p) = &mut this.state.namespaces {
                p.filter(&field.read(cx).text);
                cx.notify();
            }
        })
        .detach();
        cx.on_focus(
            &namespace_search.read(cx).focus.clone(),
            w,
            |this, _, cx| {
                if let Some(p) = &mut this.state.namespaces {
                    p.focus_search();
                    cx.notify();
                }
            },
        )
        .detach();
        let popup_focus = cx.focus_handle();
        cx.on_focus_out(&popup_focus, w, |this, _, _, cx| {
            if this.menu.take().is_some() {
                this.sync_namespaces(cx);
                cx.notify();
            }
        })
        .detach();
        let chart_focus = std::array::from_fn(|i| {
            let focus = cx.focus_handle().tab_index(0).tab_stop(true);
            cx.on_blur(&focus, w, move |this, _, cx| {
                if this.state.panel.as_mut().is_some_and(|p| p.clear_chart(i))
                    || this.state.info.as_mut().is_some_and(|d| d.clear_chart(i))
                {
                    cx.notify()
                }
            })
            .detach();
            focus
        });
        let sidebar_focus = cx.focus_handle();
        cx.on_focus_out(&sidebar_focus, w, |this, _, _, cx| {
            if this.overlay {
                this.overlay = false;
                cx.notify()
            }
        })
        .detach();
        for (field, quick) in [(&nav, false), (&picker, true)] {
            cx.on_blur(&field.read(cx).focus.clone(), w, move |this, _, cx| {
                let list = if quick {
                    &mut this.state.quick
                } else {
                    &mut this.state.sidebar
                };
                if list.matches.highlight.take().is_some() {
                    cx.notify();
                }
            })
            .detach();
        }
        let find = cx.new(|cx| Field::new("Find in YAML", false, cx));
        cx.observe(&find, |this, field, cx| {
            if let Some(panel) = this.state.panel.as_mut() {
                panel.filter(&field.read(cx).text);
                cx.notify()
            }
        })
        .detach();
        cx.observe(&search, |this, field, cx| {
            let q = field.read(cx).text.trim().to_ascii_lowercase();
            if this.state.flux.is_some() {
                this.filter_graph(q, cx);
                return;
            }
            if this.state.routes.is_some() {
                this.filter_routes(&q, cx);
                return;
            }
            if q != this.inv.query() {
                this.inv.filter(&q);
                if this.inv.filter_changes_usage()
                    && this.state.connection.is_some()
                    && this.state.info.is_none()
                {
                    this.primary_usage(cx);
                }
                this.sync_panel(cx);
                this.top();
                cx.notify()
            }
        })
        .detach();
        cx.observe(&nav, |this, field, cx| {
            this.state
                .sidebar
                .filter(&this.state.catalog, &field.read(cx).text);
            cx.notify()
        })
        .detach();
        cx.observe(&picker, |this, field, cx| {
            this.state
                .chooser
                .directory
                .filter_confirmation(&field.read(cx).text);
            if this.menu == Some(Menu::Resource) {
                this.state
                    .quick
                    .filter(&this.state.catalog, &field.read(cx).text);
            }
            cx.notify()
        })
        .detach();
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if weak
                    .update(cx, |this, cx| {
                        this.expire_review(cx);
                        if let Some(info) = this.state.info.as_mut() {
                            if info
                                .summary
                                .as_mut()
                                .is_some_and(|s| s.expire(usage::now()))
                            {
                                cx.notify();
                            }
                        } else if let Some(view) = &this.state.routes {
                            if view.table.as_ref().is_some_and(|t| t.expired(usage::now())) {
                                this.refresh_totals(cx);
                            }
                        } else if this.inv.kind.is_some() {
                            let now = usage::now();
                            let expired = this.inv.expire_usage(now);
                            if this.inv.totals_expired(now) {
                                this.refresh_totals(cx);
                            }
                            let seconds = now.div_euclid(1000);
                            let redraw = expired || this.ages.due(seconds);
                            if redraw {
                                cx.notify()
                            }
                            // The accessible Age column can be scrolled off the canvas.
                            #[cfg(target_family = "wasm")]
                            if !redraw
                                && let Some(table) = &mut this.web_table
                                && table.ages.due(seconds)
                            {
                                table.publish(&this.inv);
                            }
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
                #[cfg(feature = "volume-browser")]
                volumes: Default::default(),
                #[cfg(feature = "port-forwards")]
                forwards: Default::default(),
                #[cfg(feature = "pod-shells")]
                shells: Default::default(),
                editable: false,
                actions: None,
                action_trigger: None,
                action_notice: None,
                editor: None,
                cluster_identity: Default::default(),
                info: None,
                routes: None,
                flux: None,
                calendar: None,
                panel: None,
                secret: None,
                find,
                yaml_copy_focus: Self::yaml_copy_focus(w, cx),
                host: None,
                connection: None,
                gke: false,
                catalog: Catalog::default(),
                sidebar: Default::default(),
                sidebar_focus,
                chart_focus,
                popup_focus,
                namespace_trigger: cx.focus_handle().tab_index(0).tab_stop(true),
                namespace_search,
                quick: Default::default(),
                chooser: Default::default(),
                clusters: Controls::new(cx),
                cluster: "Choose cluster".into(),
                namespaces: None,
                scope: vec![],
                watch: Watch::new(0),
                generation: 0,
                task: None,
                usage: vec![],
                support_epoch: 0,
                dependencies: None,
                dependency_epoch: 0,
                failed_support: None,
                related: None,
                identity: None,
                advisory: None,
                busy: false,
                notice: "",
                expanded: false,
            },
            inv: Inventory::new(0),
            scroll: UniformListScrollHandle::new(),
            table_horizontal: ScrollHandle::new(),
            focus,
            ages: Default::default(),
            viewport: Default::default(),
            layout: Layout::load(),
            test: false,
            search,
            nav,
            picker,
            brand_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            #[cfg(target_family = "wasm")]
            about: None,
            #[cfg(target_family = "wasm")]
            web_table: None,
            #[cfg(not(target_family = "wasm"))]
            opening_about: None,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../../../../src/port-side.svg").to_vec(),
            )),
            menu: None,
            menu_on_press: None,
            overlay: false,
            overlay_on_press: false,
            narrow: false,
            drag: None,
            width: 1200.,
            height: 800.,
        };
        this.catalog(cx);
        this
    }
    fn catalog(&mut self, cx: &mut Context<Self>) {
        if self.state.host.is_none() {
            self.state.host = Host::new().ok();
            #[cfg(all(feature = "volume-browser", not(target_family = "wasm")))]
            if let Some(host) = self.state.host.clone() {
                let app: &mut App = cx;
                app.on_app_quit(move |_| {
                    host.finish_volumes();
                    std::future::ready(())
                })
                .detach();
            }
        }
        self.navigate(Self::sources_choice(), None, cx)
    }
    fn sources_choice() -> Choice {
        Choice {
            label: "Choose cluster".into(),
            command: json!({"type":"sources"}),
        }
    }
    fn reload_chooser(&mut self, cx: &mut Context<Self>) {
        if self.adding_cluster() {
            self.browse_clusters(Self::sources_choice(), cx);
        } else {
            self.catalog(cx);
        }
    }
    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if choice.command["type"] == "projects" {
            self.open_gke(choice, cx);
        } else if self.adding_cluster() && choice.command["type"] != "connect" {
            self.browse_clusters(choice, cx);
        } else {
            self.navigate(choice, None, cx)
        }
    }

    fn navigate(&mut self, choice: Choice, recovery: Option<Recovery>, cx: &mut Context<Self>) {
        if self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            self.state.notice = "The local profile is unavailable.";
            return;
        };
        #[cfg(feature = "volume-browser")]
        self.state.volumes.disconnect();
        let recovering = self.state.chooser.recovering();
        let prompt_save = choice.command["type"] == "connect"
            && ((self.adding_cluster() && recovery.is_none())
                || (recovering && self.state.clusters.prompt_save));
        self.state.clusters = Controls::new(cx);
        self.state.clusters.prompt_save = prompt_save;
        if let Some(attempt) = self.state.chooser.take_login() {
            let host = host.clone();
            cx.spawn(async move |_, _| {
                let _ = host
                    .call(json!({"type":"signInCancel","attempt":attempt}))
                    .await;
            })
            .detach();
        }
        if self.state.connection.is_some() {
            self.state.chooser.reset_panels();
        } else {
            self.state.chooser.stop_setup();
        }
        self.menu = None;
        self.overlay = false;
        #[cfg(feature = "pod-shells")]
        self.close_shells(cx);
        #[cfg(feature = "port-forwards")]
        {
            self.state.forwards = Default::default();
        }
        self.drop_actions(cx);
        self.state.action_trigger = None;
        self.state.action_notice = None;
        self.drop_editor(cx);
        self.close();
        let local = self.state.chooser.is_local();
        self.state.advisory = None;
        self.state.busy = true;
        self.state.notice = match choice.command["type"].as_str() {
            Some("logout") => "Closing session…",
            Some("sources") => "Loading connections…",
            Some("connect") => "Connecting…",
            _ => "Loading…",
        };
        self.state.task = None;
        self.state.usage.clear();
        self.state.related = None;
        self.state.failed_support = None;
        self.state.dependencies = None;
        self.state.namespaces = None;
        self.state.identity = None;
        self.state.flux = None;
        self.state.calendar = None;
        self.state.info = None;
        self.state.routes = None;
        self.state.generation += 1;
        self.inv = Inventory::new(self.state.generation);
        self.state.catalog = Catalog::default();
        self.state.sidebar = Default::default();
        self.state.quick = Default::default();
        let signing_out = choice.command["type"] == "logout";
        if signing_out {
            self.state.chooser.reset_panels();
            self.state.chooser.directory = Default::default();
        } else if choice.command["type"] == "sources" {
            // Keep tab-only entries across a failed reload and its retry.
            let saved = self.state.chooser.take_tab_saved();
            self.state.chooser = Chooser::default();
            self.state.chooser.directory.saved = saved;
        }
        self.state.scope.clear();
        self.state.cluster = "Choose cluster".into();
        self.state.cluster_identity = Default::default();
        self.picker.update(cx, |f, cx| f.clear(cx));
        self.search.update(cx, |f, cx| f.clear(cx));
        self.nav.update(cx, |f, cx| f.clear(cx));
        self.state.editable = false;
        self.state.gke = false;
        let old = self.state.connection.take();
        cx.notify();
        cx.spawn(async move |weak, cx| {
            if signing_out {
                // Invalidate the connection before logout, including pending
                // volume windows. Never retry a sign-out without a new click.
                if let Some(id) = old {
                    let _ = details::bounded(
                        &host,
                        json!({"type":"disconnect","connection":id}),
                        cx.background_executor().timer(Duration::from_secs(5)),
                    )
                    .await;
                }
                let result = details::bounded(
                    &host,
                    choice.command,
                    cx.background_executor().timer(Duration::from_secs(15)),
                )
                .await;
                if !result.is_ok_and(|reply| reply["type"] == "loggedOut") {
                    let _ = weak.update(cx, |this, cx| {
                        this.state.busy = false;
                        this.state.notice =
                            "Could not confirm sign-out. Reopen kubecmdr to check the session.";
                        cx.notify();
                    });
                }
                return;
            }
            if let Some(id) = old {
                let _ = host
                    .call(json!({"type":"disconnect","connection":id}))
                    .await;
            }
            let selection = &choice.command["selection"];
            let gke = selection["type"] == "google";
            let name = selection[if gke { "cluster" } else { "context" }]
                .as_str()
                .unwrap_or(&choice.label)
                .to_owned();
            let subtitle = if gke {
                [
                    selection["project"].as_str(),
                    selection["location"].as_str(),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
            } else {
                "Kubeconfig context".into()
            };
            let result = match recovery {
                Some(page) => Ok(Destination::Recover(page)),
                None => resolve(host.clone(), &choice, local).await,
            };
            // A grant or save may already have succeeded. Never retain the
            // previous recovery action after an unrelated connection failure.
            let fallback = if recovering && result.is_err() {
                let sources = host
                    .call(json!({"type":"sources"}))
                    .await
                    .unwrap_or_default();
                Some(if sources["type"] == "sources" {
                    Chooser::load(host, sources).await.unwrap_or_default()
                } else {
                    Chooser::default()
                })
            } else {
                None
            };
            let _ = weak.update(cx, |this, cx| {
                this.state.busy = false;
                match result {
                    Err(()) => {
                        this.state.clusters.prompt_save = false;
                        if let Some(page) = fallback {
                            this.state.chooser = page;
                        }
                        this.state.notice =
                            "Unable to open this source. Check access and try again.";
                    }
                    Ok(Destination::Recover(page)) => {
                        this.state.notice = "";
                        this.state.chooser.recover(page);
                    }
                    Ok(Destination::Home(mut page)) => {
                        this.state.notice = "";
                        page.restore_tab_saved(this.state.chooser.take_tab_saved());
                        this.state.chooser = page;
                    }
                    Ok(Destination::Connected {
                        editable,
                        forwarding,
                        connection,
                        kinds,
                        namespace,
                        identity,
                    }) => {
                        this.state.chooser.reset_panels();
                        this.state.editable = editable;
                        this.state.gke = gke;
                        this.state.connection = Some(connection.clone());
                        if let Some(observed) = identity {
                            this.guard_identity(connection, choice.clone(), observed, cx);
                        }
                        this.set_current_cluster(&choice.command["selection"]);
                        this.state.cluster_identity = (name, subtitle);
                        if !namespace.is_empty() {
                            this.state.scope.push(namespace)
                        }
                        this.state.catalog = Catalog::new(kinds);
                        this.state.catalog.forwards = forwarding;
                        #[cfg(feature = "port-forwards")]
                        if forwarding {
                            this.refresh_forwards(cx);
                        }
                        this.state.sidebar = Default::default();
                        this.state.quick = Default::default();
                        this.state
                            .sidebar
                            .filter(&this.state.catalog, &this.nav.read(cx).text);
                        this.state.quick.filter(&this.state.catalog, "");
                        this.open_kind(0, cx);
                        this.offer_cluster_save(cx);
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }
    // Existing OIDC sessions may lose their identity while a watch is still open.
    fn guard_identity(
        &mut self,
        connection: String,
        choice: Choice,
        mut observed: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(host), Some(request)) = (self.state.host.clone(), info_request(&choice)) else {
            return;
        };
        self.state.identity = Some(cx.spawn(async move |weak, cx| {
            loop {
                let mut info = host.call(request.clone()).await.unwrap_or_default();
                let state = WatchState::check(&info, &mut observed);
                let keep = weak.update(cx, |this, cx| {
                    if this.state.connection.as_ref() != Some(&connection) {
                        return false;
                    }
                    let advisory = match state {
                        WatchState::Invalid => {
                            this.state.busy = false;
                            this.catalog(cx);
                            return false;
                        }
                        WatchState::Revoked => {
                            this.state.busy = false;
                            if info["state"] == "none" {
                                info["state"] = json!("reconnect");
                            }
                            if let Some(page) = Recovery::new(&choice, &info, "") {
                                this.navigate(choice.clone(), Some(page), cx);
                            } else {
                                this.catalog(cx);
                            }
                            return false;
                        }
                        WatchState::NoRefresh => Some(Advisory::NoRefresh),
                        WatchState::Attention => {
                            Recovery::new(&choice, &info, "").map(Advisory::Recover)
                        }
                        WatchState::Healthy => None,
                    };
                    if advisory.is_some() || this.state.advisory.is_some() {
                        this.state.advisory = advisory;
                        cx.notify();
                    }
                    true
                });
                if !matches!(keep, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        }));
    }

    pub(super) fn identity_notice(&self, cx: &mut Context<Self>) -> Option<Div> {
        let bar = line().flex_shrink_0().bg(rgb(TINT)).px_3().py_1();
        Some(match self.state.advisory.as_ref()? {
            Advisory::NoRefresh => bar.child("Sign in again when this token expires."),
            Advisory::Recover(page) => {
                let label = if page.action() == Some(RecoveryAction::Save) {
                    "Unsaved credentials · Disconnect to retry save"
                } else {
                    "Sign-in required · Disconnect to sign in"
                };
                bar.child(
                    control("recover-identity", label)
                        .child(label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(Advisory::Recover(page)) = this.state.advisory.take() {
                                this.navigate(page.choice.clone(), Some(page), cx)
                            }
                        })),
                )
            }
        })
    }

    fn open_kind(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(k) = self.state.catalog.kinds.get(index).cloned() else {
            return;
        };
        self.overlay = false;
        self.menu = None;
        self.state.namespaces = None;
        self.close();
        self.search.update(cx, |f, cx| {
            f.placeholder = "Search by name";
            f.clear(cx)
        });
        self.state.flux = None;
        self.state.calendar = None;
        self.state.info = None;
        self.state.routes = None;
        if self.inv.kind.as_ref().is_none_or(|old| old.id != k.id) {
            self.inv.status_filter = None;
            self.table_horizontal.set_offset(point(px(0.), px(0.)));
        }
        self.inv.kind = Some(k);
        self.open_scope(self.state.scope.clone(), cx);
    }
    pub(super) fn open_scope(&mut self, scope: Vec<String>, cx: &mut Context<Self>) {
        if self.state.calendar.is_some() && self.state.scope != scope {
            // Drop old jobs before requesting any data in a new scope.
            self.state.calendar = Some(calendar::Calendar::new(cx));
        }
        self.state.action_notice = None;
        self.state.scope = scope;
        if self.state.routes.is_some() {
            self.refresh_routes(cx)
        } else {
            self.start_watch(false, cx)
        }
    }
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.state.routes.is_some() {
            self.refresh_routes(cx)
        } else {
            self.start_watch(true, cx)
        }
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
        self.state.usage.clear();
        self.state.related = None;
        self.state.failed_support = None;
        self.state.dependencies = None;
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
            self.rebind_panel(cx);
            self.inv.restart(generation)
        } else {
            let filter = self.inv.status_filter;
            self.inv = Inventory::connected(generation, kind.clone(), scope.clone());
            self.inv.status_filter = filter;
            self.inv
                .filter(&self.search.read(cx).text.trim().to_ascii_lowercase());
            self.top();
        }
        self.state.watch = if retained {
            Watch::refreshing(generation)
        } else {
            Watch::new(generation)
        };
        self.sync_panel(cx);
        self.state.task = Some(cx.spawn(async move |weak, cx| {
            if let Ok(mut stream) = host.view(request, kind, scope) {
                while let Some(packet) = stream.next().await {
                    let end = matches!(packet.payload, Payload::End);
                    if !weak
                        .update(cx, |this, cx| {
                            if this.state.generation != generation {
                                return false;
                            }
                            let snapshot = matches!(
                                packet.payload,
                                Payload::Projected(_)
                                    | Payload::Change {
                                        change: Change::Snapshot { .. }
                                    }
                            );
                            #[cfg(feature = "pod-files")]
                            let previous = this.state.watch.health;
                            let revision = this.inv.binding_revision();
                            if this.state.watch.accept(packet, &mut this.inv) {
                                if snapshot && this.inv.kind.as_ref().is_some_and(Kind::nodes) {
                                    this.state.usage.clear();
                                    this.poll_nodes(cx);
                                } else if snapshot || revision != this.inv.binding_revision() {
                                    this.primary_usage(cx)
                                }
                                this.sync_panel(cx);
                                #[cfg(feature = "pod-files")]
                                if snapshot || previous != this.state.watch.health {
                                    this.sync_files(cx);
                                }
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
                    this.hide_secret(cx);
                    #[cfg(feature = "pod-files")]
                    this.sync_files(cx);
                    this.guard_edit(cx);
                    this.guard_actions(cx);
                    cx.notify()
                }
            });
        }));
        cx.notify()
    }
    pub fn select(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.inv.select(slot);
        self.sync_panel(cx)
    }
    pub(super) fn close(&mut self) {
        if let Some(view) = &mut self.state.flux {
            view.clear_graph_selection();
        }
        self.state.expanded = false;
        self.state.panel = None;
        self.state.secret = None;
        self.inv.deselect()
    }
    pub(super) fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.resource_options(false, cx);
        column()
            .id("resource-sidebar")
            .track_focus(&self.state.sidebar_focus)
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
    pub(super) fn connected_area(
        &mut self,
        sidebar: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // The list processor records the next deadline if the table renders.
        // An expanded inspector, a dashboard or an empty list has no Age cells.
        self.ages = Default::default();
        let mut area = column().flex_1().h_full().bg(rgb(WHITE));
        if self.state.flux.is_some() {
            return self.flux_area(area, self.width - sidebar, w, cx);
        }
        if self.state.info.is_some() {
            return area
                .min_w_0()
                .child(self.toolbar(cx))
                .child(self.dashboard(self.width - sidebar, cx));
        }
        if self.state.routes.is_some() {
            return self.routes_area(area, self.width - sidebar, w, cx);
        }
        area = area.child(self.toolbar(cx));
        if let Some(status) = self.inv.status_filter {
            let label = gpui_pods::cluster_info::status(status).0;
            area = area.child(
                line().px_3().py_1().child(
                    control("clear-status", format!("Clear {label} filter"))
                        .text_color(rgb(ACCENT))
                        .child(format!("Status · {label}"))
                        .child(icon("X"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.inv.status_filter = None;
                            this.inv.rebuild();
                            this.top();
                            w.focus(&this.focus, cx);
                            cx.notify();
                        })),
                ),
            );
        }
        let manual_usage = self.state.related.as_ref().is_some_and(|r| r.manual)
            || self.state.dependencies.as_ref().is_some_and(|r| r.manual);
        let unavailable = self.state.failed_support.is_some()
            || self.state.dependencies.as_ref().is_some_and(|n| n.failed());
        let notice = match self.state.watch.health {
            Health::Failed => "Unable to load resources. Check access and refresh.",
            Health::Stale => "Watch interrupted. Showing stale data. Refresh to retry.",
            Health::Manual if unavailable => {
                "Watch and usage unavailable. Check access and refresh manually."
            }
            _ if unavailable => "Usage unavailable. Check access and refresh to retry.",
            _ if self
                .state
                .dependencies
                .as_ref()
                .is_some_and(|d| d.partial()) =>
            {
                "Some workload data is unavailable. Check access and refresh manually."
            }
            Health::Manual if manual_usage => {
                "Watch unavailable. Refresh manually to update the list and usage."
            }
            Health::Manual => "Watch unavailable. Refresh manually to update the list.",
            _ if manual_usage => "Related watch unavailable. Refresh manually to update usage.",
            _ => "",
        };
        if !notice.is_empty() {
            area = area.child(line().px_3().text_color(rgb(ACCENT)).child(notice))
        }
        if let Some(result) = &self.state.action_notice {
            let dismiss = control("dismiss-action-notice", "Dismiss notification")
                .tooltip(|_, cx| cx.new(|_| Tip("Dismiss notification".into())).into())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.action_notice = None;
                    cx.notify()
                }));
            area = area.child(notice_bar(
                "action-notice".into(),
                result.text.clone(),
                result.error,
                dismiss,
            ));
        }
        if self.inv.kind.as_ref().is_some_and(Kind::cronjobs) && !self.state.expanded {
            area = area.child(self.cron_toggle(cx));
            if self.state.calendar.is_some() {
                return area.child(self.cron_calendar(self.width - sidebar, w, cx));
            }
        }
        if self.inv.selected().is_none() || !self.state.expanded {
            area = area.child(self.table(self.width - sidebar, w, cx))
        }
        if let Some(slot) = self.inv.selected() {
            area = area.child(self.live_details(slot, self.width - sidebar, w, cx));
        }
        area
    }
}
