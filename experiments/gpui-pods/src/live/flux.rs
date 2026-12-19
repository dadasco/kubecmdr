//! Connection-scoped Flux snapshots. Dropping a pending request cancels
//! the underlying subscription, including on collapse and navigation.
use super::*;
use gpui_pods::{
    inventory::flux::{Line, Tree},
    live_protocol::FeedFailure,
};
use std::collections::HashMap;
use std::rc::Rc;
#[path = "flux/graph.rs"]
mod graph;
#[path = "flux/view.rs"]
mod view;

const MAX_READS: usize = 4;
struct Pending {
    token: Rc<()>,
    _task: Task<()>,
}
pub(in crate::workspace) struct Browse {
    graph: Option<graph::Session>,
    tree: Tree,
    pending: HashMap<Option<String>, Pending>,
    pub(in crate::workspace) focus: FocusHandle,
    height: Pixels,
    scroll: UniformListScrollHandle,
    cursor: Option<String>,
}
async fn snapshot(
    host: Host,
    request: Value,
    generation: u64,
    deadline: Task<()>,
) -> Result<Payload, FeedFailure> {
    // Cluster snapshots have a 20s deadline. Also bound a live connection
    // that never delivers its final frame.
    let mut read = std::pin::pin!(async move {
        let mut stream = host
            .stream(request)
            .map_err(|_| FeedFailure::interrupted())?;
        let first = stream.next_result().await?;
        if first.sequence != 1 || first.generation != generation {
            return Err(FeedFailure::interrupted());
        }
        let last = stream.next_result().await?;
        if last.sequence != 2
            || last.generation != generation
            || !matches!(last.payload, Payload::End)
        {
            return Err(FeedFailure::interrupted());
        }
        Ok(first.payload)
    });
    let mut deadline = std::pin::pin!(deadline);
    std::future::poll_fn(|ctx| {
        if deadline.as_mut().poll(ctx).is_ready() {
            std::task::Poll::Ready(Err(FeedFailure::interrupted()))
        } else {
            read.as_mut().poll(ctx)
        }
    })
    .await
}

impl Explorer {
    pub(super) fn open_flux(&mut self, cx: &mut Context<Self>) {
        self.close();
        self.overlay = false;
        self.menu = None;
        self.state.namespaces = None;
        self.state.calendar = None;
        self.state.info = None;
        self.state.routes = None;
        self.state.task = None;
        self.state.related = None;
        self.state.dependencies = None;
        self.state.failed_support = None;
        self.state.usage.clear();
        self.state.generation += 1;
        let generation = self.state.generation;
        self.state.watch = Watch::new(generation);
        self.inv = Inventory::new(generation);
        self.state.flux = Some(Browse {
            graph: None,
            tree: Tree::default(),
            pending: HashMap::new(),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: UniformListScrollHandle::default(),
            cursor: None,
            height: px(0.),
        });
        self.search.update(cx, |field, cx| field.clear(cx));
        self.refresh_flux(cx);
    }

    fn refresh_flux(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.flux else {
            return;
        };
        view.pending.clear();
        view.tree.refresh();
        self.sync_flux(cx);
        let generation = self.state.generation;
        self.state.task = Some(cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                let again = weak.update(cx, |this, cx| {
                    if this.state.generation != generation {
                        return false;
                    }
                    let Some(view) = &this.state.flux else {
                        return false;
                    };
                    if !view.pending.is_empty() {
                        return true;
                    }
                    this.refresh_flux(cx);
                    false
                });
                if !matches!(again, Ok(true)) {
                    return;
                }
            }
        }));
    }

    fn sync_flux(&mut self, cx: &mut Context<Self>) {
        let (Some(host), Some(connection), Some(view)) = (
            &self.state.host,
            &self.state.connection,
            &mut self.state.flux,
        ) else {
            return;
        };
        let tree = &mut view.tree;
        let generation = tree.generation;
        view.pending.retain(|key, _| match key {
            None => tree.loading(),
            Some(uid) => tree.wanted.contains(uid),
        });
        while view.pending.len() < MAX_READS {
            let parent = if tree.loading() && !view.pending.contains_key(&None) {
                None
            } else if let Some(uid) = tree
                .wanted
                .iter()
                .find(|uid| !view.pending.keys().any(|key| key.as_ref() == Some(*uid)))
            {
                Some(uid.clone())
            } else {
                break;
            };
            let Some(request) =
                tree.request(connection, parent.as_deref(), &self.state.catalog.kinds)
            else {
                if !tree.finish(generation, parent.as_deref(), None) {
                    break;
                }
                continue;
            };
            let token = Rc::new(());
            let guard = token.clone();
            let key = parent.clone();
            let host = host.clone();
            let task = cx.spawn(async move |weak, cx| {
                let timer = cx.background_executor().timer(Duration::from_secs(25));
                let snapshot = match snapshot(host, request, generation, timer).await {
                    Ok(Payload::Flux { snapshot }) => Some(snapshot),
                    _ => None,
                };
                let _ = weak.update(cx, |this, cx| {
                    let Some(view) = &mut this.state.flux else {
                        return;
                    };
                    if !view
                        .pending
                        .get(&key)
                        .is_some_and(|p| Rc::ptr_eq(&p.token, &guard))
                    {
                        return;
                    }
                    view.pending.remove(&key);
                    if view.tree.finish(generation, key.as_deref(), snapshot) {
                        this.sync_flux(cx);
                    }
                });
            });
            view.pending.insert(parent, Pending { token, _task: task });
        }
        if view.cursor.as_ref().is_none_or(|path| {
            !tree
                .lines
                .iter()
                .any(|line| matches!(line,Line::Object(e) if &e.path==path))
        }) {
            view.cursor = tree.lines.iter().find_map(|line| {
                if let Line::Object(e) = line {
                    Some(e.path.clone())
                } else {
                    None
                }
            });
        }
        if let Some(i) = self.inv.selected() {
            let row = &self.inv.entry(i).row;
            let source = tree.node(&row.uid).filter(|n| {
                n.row.name == row.name
                    && n.row.namespace == row.namespace
                    && self.inv.kind.as_ref().is_some_and(|k| k.id == n.resource)
            });
            if let Some(inv) =
                source.and_then(|n| n.inspector(self.state.generation, &self.state.catalog.kinds))
            {
                self.inv = inv;
            } else {
                self.close();
                self.inv = Inventory::new(self.state.generation);
            }
        }
        cx.notify();
    }

    fn activate_flux(&mut self, path: &str, toggle: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.flux else {
            return;
        };
        let Some(Line::Object(e)) = view
            .tree
            .lines
            .iter()
            .find(|l| matches!(l,Line::Object(e) if e.path==path))
        else {
            return;
        };
        w.focus(&view.focus, cx);
        view.cursor = Some(path.to_owned());
        if toggle {
            if view.tree.toggle(path) {
                self.sync_flux(cx);
            }
        } else if let Some(inv) = e
            .node
            .inspector(self.state.generation, &self.state.catalog.kinds)
        {
            self.inv = inv;
            self.sync_panel(cx);
        }
        cx.notify();
    }

    pub(in crate::workspace) fn flux_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = &mut self.state.flux else {
            return false;
        };
        if self.state.expanded || self.overlay || self.menu.is_some() {
            return false;
        }
        if view.graph.is_some() {
            return self.graph_key(event, w, cx);
        }
        if !view.focus.is_focused(w) {
            return false;
        }
        let rows = &view.tree.lines;
        let pos = rows
            .iter()
            .position(|l| matches!(l,Line::Object(e) if Some(&e.path)==view.cursor.as_ref()));
        let Some(pos) = pos else {
            return false;
        };
        let Line::Object(row) = &rows[pos] else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        let object = |i: &usize| matches!(rows[*i], Line::Object(_));
        let next = match key {
            "up" => (0..pos).rev().find(object),
            "down" => (pos + 1..rows.len()).find(object),
            "home" => (0..rows.len()).find(object),
            "end" => (0..rows.len()).rev().find(object),
            "left" if !row.open => row.path.rsplit_once('/').and_then(|(parent, _)| {
                rows.iter()
                    .position(|l| matches!(l,Line::Object(e) if e.path==parent))
            }),
            "right" if row.open => (pos + 1..rows.len())
                .find(object)
                .filter(|i| matches!(&rows[*i],Line::Object(e) if e.depth>row.depth)),
            "g" => {
                let path = row.path.clone();
                self.open_graph(&path, w, cx);
                return true;
            }
            "left" | "right" | "space" | "enter" => {
                let path = row.path.clone();
                self.activate_flux(&path, key != "enter", w, cx);
                return true;
            }
            _ => return false,
        };
        if let Some(i) = next
            && let Line::Object(e) = &rows[i]
        {
            view.cursor = Some(e.path.clone());
            view.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        true
    }
}
