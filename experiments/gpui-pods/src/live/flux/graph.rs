//! Opening a graph pauses the tree's reads. Refresh the root before
//! requesting any expanded releases and validate each snapshot's identity.
use super::*;
use gpui_pods::inventory::flux::{
    Node,
    graph::{
        Budget, CARD_H, CARD_W, Camera, Diagram, Filter, Graph, Relation, Scope, Selection,
        Snapshot,
    },
};
use std::{
    cell::Cell,
    collections::{HashSet, VecDeque},
};
#[path = "graph/controls.rs"]
mod controls;
#[path = "graph/stage.rs"]
mod stage;
#[path = "graph/view.rs"]
mod view;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Kind,
    Status,
}

pub(super) struct Session {
    root: Rc<Node>,
    selected: Option<Arc<Node>>,
    probe: Option<Pending>,
    available: HashMap<String, Arc<Node>>,
    generation: u64,
    source: Option<Snapshot>,
    failure: Option<FeedFailure>,
    releases: HashMap<String, Snapshot>,
    open: HashSet<String>,
    errors: HashMap<String, String>,
    queue: VecDeque<String>,
    pending: HashMap<Option<String>, Pending>,
    graph: Graph,
    diagram: Diagram,
    expanded: HashSet<String>,
    filter: Filter,
    matches: Vec<usize>,
    highlighted: Vec<bool>,
    cursor: Option<String>,
    picker: Option<Choice>,
    option: usize,
    options: Vec<String>,
    option_scroll: UniformListScrollHandle,
    camera: Camera,
    fit: bool,
    size: (f32, f32),
    drag: Option<(Point<Pixels>, Camera)>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}
impl Browse {
    pub(in crate::workspace::connected) fn clear_graph_selection(&mut self) {
        if let Some(s) = &mut self.graph {
            s.probe = None;
            s.selected = None;
        }
    }
}
impl Session {
    fn selected_item(&self) -> Option<&gpui_pods::inventory::flux::graph::Item> {
        self.graph.get(&self.selected.as_ref()?.row.uid)
    }

    fn new(root: Rc<Node>) -> Self {
        Self {
            root,
            selected: None,
            probe: None,
            available: HashMap::new(),
            generation: 0,
            source: None,
            failure: None,
            releases: HashMap::new(),
            open: HashSet::new(),
            errors: HashMap::new(),
            queue: VecDeque::new(),
            pending: HashMap::new(),
            graph: Graph::default(),
            diagram: Diagram::default(),
            expanded: HashSet::new(),
            filter: Filter::default(),
            matches: Vec::new(),
            highlighted: Vec::new(),
            cursor: None,
            picker: None,
            option: 0,
            options: Vec::new(),
            option_scroll: UniformListScrollHandle::default(),
            camera: Camera::default(),
            fit: true,
            size: (0., 0.),
            drag: None,
            bounds: Default::default(),
        }
    }
    fn removed(&self) -> bool {
        self.failure.as_ref().is_some_and(|e| e.code == "notFound")
    }
    fn rebuild(&mut self, kinds: &[Kind]) {
        self.graph = self
            .source
            .as_ref()
            .map(|s| Graph::new(s, &self.releases, kinds))
            .unwrap_or_default();
        if self.graph.truncated {
            self.graph
                .warnings
                .insert(0, "Resource or relationship limit reached.".into());
        }
        for (uid, error) in &self.errors {
            if let Some(item) = self.graph.get(uid) {
                self.graph.warnings.push(format!(
                    "HelmRelease {}/{} · {error}",
                    item.node.row.namespace.as_deref().unwrap_or_default(),
                    item.node.row.name
                ));
            }
        }
        if let Some(selected) = &self.selected
            && let Some(group) = self
                .graph
                .get(&selected.row.uid)
                .and_then(|item| item.group)
        {
            self.expanded.insert(self.graph.groups[group].id.clone());
        }
        let groups: HashSet<_> = self.graph.groups.iter().map(|g| g.id.as_str()).collect();
        self.expanded.retain(|id| groups.contains(id.as_str()));
        self.diagram = self.graph.diagram(&self.expanded);
        if self
            .cursor
            .as_deref()
            .is_some_and(|uid| self.graph.index(uid).is_none())
        {
            self.cursor = None;
        }
        self.update_filter();
        self.camera
            .constrain(&self.diagram, self.size.0, self.size.1);
    }
    fn update_filter(&mut self) {
        self.matches = self.graph.find(&self.filter);
        self.highlighted.clear();
        self.highlighted.resize(self.diagram.cards.len(), false);
        for &i in &self.matches {
            self.highlighted[self.diagram.positions[i]] = true;
        }
    }
    fn accept_root(&mut self, result: Result<Snapshot, FeedFailure>, kinds: &[Kind]) {
        match result {
            Ok(mut data) => {
                data.bound();
                self.failure = None;
                self.available = data.releases(kinds);
                self.open.retain(|uid| self.available.contains_key(uid));
                self.errors.retain(|uid, _| self.open.contains(uid));
                let mut budget = Budget::default();
                let fits = budget.include(&data);
                // A larger refreshed root can leave less room for retained children.
                let mut ids: Vec<_> = self.open.iter().cloned().collect();
                ids.sort();
                for uid in ids {
                    let n = &self.available[&uid];
                    if let Some(old) = self.releases.get(&uid)
                        && (!old.matches(n) || !fits || !budget.include(old))
                    {
                        self.releases.remove(&uid);
                    }
                    self.queue.push_back(uid);
                }
                self.releases.retain(|uid, _| self.open.contains(uid));
                self.source = Some(data);
            }
            Err(failure) => {
                if !failure.retryable || failure.code == "notFound" {
                    self.source = None;
                    self.releases.clear();
                    self.errors.clear();
                    self.open.clear();
                    self.available.clear();
                }
                self.failure = Some(failure);
            }
        }
        self.rebuild(kinds);
    }
    fn accept_release(
        &mut self,
        id: String,
        result: Result<Snapshot, FeedFailure>,
        kinds: &[Kind],
    ) {
        let mut budget = Budget::default();
        let fits = self.source.as_ref().is_some_and(|s| budget.include(s))
            && self
                .releases
                .iter()
                .all(|(uid, s)| uid == &id || budget.include(s));
        match result {
            Ok(data) if fits && budget.include(&data) => {
                self.errors.remove(&id);
                self.releases.insert(id, data);
            }
            Ok(_) => {
                self.releases.remove(&id);
                self.errors.insert(
                    id,
                    "Graph limit reached. Collapse other releases to make room.".into(),
                );
            }
            Err(e) => {
                let message = if e.code == "notFound" {
                    "Removed or replaced"
                } else if e.retryable && self.releases.contains_key(&id) {
                    "Stale inventory"
                } else {
                    "Inventory unavailable"
                };
                if !e.retryable || e.code == "notFound" {
                    self.releases.remove(&id);
                }
                self.errors.insert(id, message.into());
            }
        }
        self.rebuild(kinds);
    }
}
impl Explorer {
    fn graph_mut(&mut self) -> Option<&mut Session> {
        self.state.flux.as_mut()?.graph.as_mut()
    }
    pub(super) fn open_graph(&mut self, path: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.flux else {
            return;
        };
        let Some(Line::Object(e)) = view
            .tree
            .lines
            .iter()
            .find(|line| matches!(line,Line::Object(e) if e.path==path))
        else {
            return;
        };
        if e.cycle || !e.node.graph_root(&self.state.catalog.kinds) {
            return;
        }
        view.pending.clear();
        view.cursor = Some(path.to_owned());
        view.graph = Some(Session::new(e.node.clone()));
        w.focus(&view.focus, cx);
        self.close();
        self.state.generation += 1;
        self.inv = Inventory::new(self.state.generation);
        self.search.update(cx, |field, cx| {
            field.placeholder = "Name or namespace";
            field.clear(cx)
        });
        self.refresh_graph(cx);
    }
    fn back_tree(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.flux else {
            return;
        };
        view.graph = None;
        w.focus(&view.focus, cx);
        self.close();
        self.state.generation += 1;
        self.inv = Inventory::new(self.state.generation);
        self.search.update(cx, |field, cx| field.clear(cx));
        self.refresh_flux(cx);
    }
    fn refresh_graph(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.graph_mut() else {
            return;
        };
        if s.removed() {
            return;
        }
        s.probe = None;
        s.generation += 1;
        s.pending.clear();
        s.queue.clear();
        let generation = self.state.generation;
        self.read_graph(None, cx);
        self.state.task = Some(cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                let waiting = weak.update(cx, |this, cx| {
                    if this.state.generation != generation {
                        return false;
                    }
                    let Some(s) = this.graph_mut() else {
                        return false;
                    };
                    if !s.pending.is_empty() {
                        return true;
                    }
                    this.refresh_graph(cx);
                    false
                });
                if !matches!(waiting, Ok(true)) {
                    return;
                }
            }
        }));
        cx.notify();
    }
    fn read_graph(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        let (Some(host), Some(id), Some(s)) = (
            self.state.host.clone(),
            &self.state.connection,
            self.state.flux.as_mut().and_then(|v| v.graph.as_mut()),
        ) else {
            return;
        };
        let generation = s.generation;
        let release = if let Some(uid) = &key {
            let Some(node) = s.available.get(uid).cloned() else {
                return;
            };
            Some(node)
        } else {
            None
        };
        let node = release.as_deref().unwrap_or(&s.root);
        let request = json!({"type":"fluxGraph","object":node.object(id,generation)});
        let guard = Rc::new(());
        let token = guard.clone();
        let pending = key.clone();
        let task = cx.spawn(async move |weak, cx| {
            let deadline = cx.background_executor().timer(Duration::from_secs(25));
            let result = snapshot(host, request, generation, deadline).await;
            let _ = weak.update(cx, |this, cx| {
                let kinds = &this.state.catalog.kinds;
                let Some(s) = this.state.flux.as_mut().and_then(|v| v.graph.as_mut()) else {
                    return;
                };
                if generation != s.generation
                    || !s
                        .pending
                        .get(&key)
                        .is_some_and(|p| Rc::ptr_eq(&p.token, &guard))
                {
                    return;
                }
                s.pending.remove(&key);
                let node = release.as_deref().unwrap_or(&s.root);
                let result = result.and_then(|payload| match payload {
                    Payload::FluxGraph { snapshot } if snapshot.matches(node) => Ok(snapshot),
                    _ => Err(FeedFailure::interrupted()),
                });
                if let Some(uid) = key {
                    s.accept_release(uid, result, kinds);
                } else {
                    s.accept_root(result, kinds);
                }
                this.sync_graph(cx);
            });
        });
        s.pending.insert(pending, Pending { token, _task: task });
    }
    fn sync_graph(&mut self, cx: &mut Context<Self>) {
        while let Some(s) = self.graph_mut() {
            if s.pending.len() >= MAX_READS || s.pending.contains_key(&None) {
                break;
            }
            let Some(uid) = s.queue.pop_front() else {
                break;
            };
            self.read_graph(Some(uid), cx);
        }
        self.sync_graph_selection(cx);
        cx.notify();
    }
    fn sync_graph_selection(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self
            .state
            .flux
            .as_mut()
            .and_then(|view| view.graph.as_mut())
        else {
            return;
        };
        let Some(selected) = &s.selected else {
            return;
        };
        s.probe = None;
        match s.graph.selection(selected) {
            Selection::Present => {
                if let Some(inv) = s.graph.get(&selected.row.uid).and_then(|i| {
                    i.node
                        .inspector(self.state.generation, &self.state.catalog.kinds)
                }) {
                    self.inv = inv;
                    return;
                }
            }
            Selection::Uncertain if s.source.is_some() => {
                // Incomplete inventory cannot prove that a resource vanished.
                // Keep its exact view and only close on a confirmed deletion.
                if s.failure.is_some() || !s.pending.is_empty() {
                    return;
                }
                let (Some(host), Some(id)) = (self.state.host.clone(), &self.state.connection)
                else {
                    return;
                };
                let request =
                    json!({"type":"details","object":selected.object(id,self.state.generation)});
                let token = Rc::new(());
                let guard = token.clone();
                let task = cx.spawn(async move |weak, cx| {
                    if !host.details_missing(request).await {
                        return;
                    }
                    let _ = weak.update(cx, |this, cx| {
                        if this
                            .graph_mut()
                            .and_then(|s| s.probe.as_ref())
                            .is_some_and(|p| Rc::ptr_eq(&p.token, &guard))
                        {
                            this.close();
                            cx.notify();
                        }
                    });
                });
                s.probe = Some(Pending { token, _task: task });
                return;
            }
            _ => {}
        }
        self.close();
        self.inv = Inventory::new(self.state.generation);
    }
    fn toggle_release(&mut self, uid: &str, cx: &mut Context<Self>) {
        let Some(s) = self.state.flux.as_mut().and_then(|v| v.graph.as_mut()) else {
            return;
        };
        if s.selected_item().and_then(|it| it.release.as_deref()) == Some(uid) {
            return;
        }
        if s.open.remove(uid) {
            s.pending.remove(&Some(uid.into()));
            s.queue.retain(|id| id != uid);
            s.releases.remove(uid);
            s.errors.remove(uid);
            s.rebuild(&self.state.catalog.kinds);
        } else if s.failure.is_none()
            && !s.pending.contains_key(&None)
            && s.available.contains_key(uid)
        {
            s.open.insert(uid.into());
            s.queue.push_back(uid.into());
        }
        self.sync_graph(cx);
    }
}
