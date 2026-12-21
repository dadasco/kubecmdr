use super::*;

// An inventory can be shared by many parents. Limit the expanded display
// independently of the size of the underlying snapshots.
const DISPLAY_LIMIT: usize = 100_000;
const DEPTH_LIMIT: usize = 64;
const PATH_BYTES: usize = 12 * 1024 * 1024;

pub(super) struct Projection<'a> {
    epoch: u64,
    summary: &'a Feed,
    branches: &'a HashMap<String, Feed>,
    links: HashSet<(&'a str, &'a str)>,
    nodes: HashMap<&'a str, &'a Rc<Node>>,
    children: HashMap<&'a str, Vec<(&'a str, bool)>>,
    issues: HashMap<&'a str, Vec<&'a Issue>>,
    pub roots: Vec<&'a str>,
    unlinked: Vec<&'a str>,
    pub counts: [usize; 5],
}
#[derive(Default)]
pub(super) struct Rows {
    pub lines: Vec<Line>,
    pub wanted: Vec<String>,
    pub visible: HashMap<String, Rc<Node>>,
    pub active: HashSet<String>,
    queued: HashSet<String>,
    bytes: usize,
    truncated: bool,
}
impl Rows {
    fn warning(&mut self, issue: &Issue) {
        if self.lines.len() >= DISPLAY_LIMIT
            || self.bytes + issue.label.len() + issue.reason.len() > PATH_BYTES
        {
            self.truncated = true;
            return;
        }
        let text = issue.text();
        self.bytes += text.len();
        self.lines.push(Line::Warning(text));
    }
}
impl<'a> Projection<'a> {
    pub fn new(summary: &'a Feed, branches: &'a HashMap<String, Feed>, epoch: u64) -> Self {
        let mut p = Self {
            epoch,
            summary,
            branches,
            links: HashSet::new(),
            nodes: HashMap::new(),
            children: HashMap::new(),
            issues: HashMap::new(),
            roots: vec![],
            unlinked: vec![],
            counts: [0; 5],
        };
        let mut incoming = HashSet::new();

        let mut ordered = Vec::new();
        for n in &summary.nodes {
            let uid = n.row.uid.as_str();
            if p.nodes.insert(uid, n).is_none() {
                ordered.push(uid);
                p.counts[STATES.iter().position(|&s| s == n.row.status).unwrap_or(3)] += 1;
            }
        }
        let mut unresolved = HashSet::new();
        for i in &summary.issues {
            if let Some(parent) = i.parent.as_deref() {
                if i.reason == "unresolved" {
                    unresolved.insert(parent);
                }
                p.issues.entry(parent).or_default().push(i);
            }
        }
        for edge in &summary.edges {
            if p.connect(edge, summary.generation == epoch) {
                incoming.insert(edge.to.as_str());
            }
        }
        let mut visited = HashSet::new();
        for &uid in &ordered {
            if incoming.contains(uid) {
                continue;
            }
            if p.nodes[uid].expandable || unresolved.contains(uid) {
                p.unlinked.push(uid)
            } else {
                p.roots.push(uid)
            }
            p.visit(uid, &mut visited);
        }
        for uid in ordered {
            if !visited.contains(uid) {
                p.unlinked.push(uid);
                p.visit(uid, &mut visited);
            }
        }
        p.links
            .extend(p.roots.iter().chain(&p.unlinked).map(|id| ("", *id)));
        // Branch data may contribute additional edges and children but
        // never changes summary reachability, names, health or counts.
        let mut feeds: Vec<_> = branches.iter().collect();
        feeds.sort_by_key(|(id, b)| (std::cmp::Reverse(b.generation), id.as_str()));
        for (_, feed) in &feeds {
            for n in &feed.nodes {
                p.nodes.entry(n.row.uid.as_str()).or_insert(n);
            }
        }
        for (uid, feed) in feeds {
            for edge in &feed.edges {
                if &edge.from == uid {
                    p.connect(edge, feed.generation == epoch);
                }
            }
        }
        p
    }
    fn connect(&mut self, edge: &'a Edge, fresh: bool) -> bool {
        let from = edge.from.as_str();
        let to = edge.to.as_str();
        if self.nodes.contains_key(from)
            && self.nodes.contains_key(to)
            && self.links.insert((from, to))
        {
            self.children.entry(from).or_default().push((to, fresh));
            true
        } else {
            false
        }
    }
    fn visit(&self, uid: &'a str, visited: &mut HashSet<&'a str>) {
        let mut stack = vec![uid];
        while let Some(node) = stack.pop() {
            if visited.insert(node)
                && let Some(children) = self.children.get(node)
            {
                stack.extend(children.iter().map(|(id, _)| *id));
            }
        }
    }
    pub fn connected(&self, path: &str) -> bool {
        let mut parent = "";
        for child in path.split('/') {
            if !self.links.contains(&(parent, child)) {
                return false;
            }
            parent = child;
        }
        true
    }
    pub fn rows(&self, expanded: &HashSet<String>) -> Rows {
        let mut rows = Rows::default();
        let mut discovery = false;
        for issue in &self.summary.issues {
            if issue
                .parent
                .as_ref()
                .is_none_or(|id| !self.nodes.contains_key(id.as_str()))
            {
                if rows.lines.is_empty() {
                    rows.lines.push(Line::Warning(
                        "Partial results · Counts may be incomplete. Refresh to retry.".into(),
                    ));
                }
                discovery |=
                    issue.label == "API groups" || issue.label.ends_with(".toolkit.fluxcd.io");
                rows.warning(issue);
                if rows.truncated {
                    break;
                }
            }
        }
        if discovery {
            rows.lines
                .push(Line::Note("Reconnect to retry API discovery.".into()));
        }
        for (unlinked, group) in [(false, &self.roots), (true, &self.unlinked)] {
            if unlinked && !group.is_empty() {
                rows.lines.push(Line::Unlinked);
            }
            for &uid in group {
                if rows.truncated {
                    break;
                }
                self.append(
                    &mut rows,
                    expanded,
                    uid,
                    "",
                    0,
                    self.summary.generation == self.epoch,
                );
            }
        }
        if rows.truncated {
            rows.lines.push(Line::Warning(
                "Display limit reached. Collapse other branches to see more.".into(),
            ));
        }
        rows
    }
    fn append(
        &self,
        out: &mut Rows,
        expanded: &HashSet<String>,
        uid: &str,
        parent: &str,
        depth: usize,
        fresh: bool,
    ) {
        if out.lines.len() >= DISPLAY_LIMIT || out.bytes + parent.len() + uid.len() > PATH_BYTES {
            out.truncated = true;
            return;
        }
        let path = if parent.is_empty() {
            uid.to_owned()
        } else {
            format!("{parent}/{uid}")
        };
        out.bytes += path.len();
        let cycle = parent.split('/').any(|p| p == uid);
        let node = self.nodes[uid];
        let children = self
            .children
            .get(uid)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let toggle = !cycle && (node.expandable || !children.is_empty());
        let open = toggle && expanded.contains(&path);
        out.visible
            .entry(uid.into())
            .or_insert_with(|| node.clone());
        out.lines.push(Line::Object(Object {
            node: node.clone(),
            depth,
            path: path.clone(),
            cycle,
            toggle,
            open,
        }));
        if let Some(issues) = self.issues.get(uid) {
            for i in issues {
                out.warning(i);
                if out.truncated {
                    return;
                }
            }
        }
        if !open {
            return;
        }
        if depth >= DEPTH_LIMIT {
            out.lines
                .push(Line::Warning("Branch depth limit reached.".into()));
            return;
        }
        let mut ready = fresh;
        if node.expandable {
            out.active.insert(uid.into());
            let branch = self.branches.get(uid);
            let current = branch.is_some_and(|b| b.generation == self.epoch);
            let failed = branch.is_some_and(|b| b.failed);
            ready &= current;
            if fresh && !current && !failed {
                if out.queued.insert(uid.into()) {
                    out.wanted.push(uid.into());
                }
                out.lines
                    .push(Line::Note("Loading managed resources…".into()));
            }
            if failed {
                out.lines.push(Line::Warning(
                    "Unable to load managed resources. Refresh to retry.".into(),
                ));
            }
            if let Some(b) = branch {
                if b.generation > 0 && !current {
                    out.lines.push(Line::Warning("Stale results".into()));
                }
                for i in &b.issues {
                    out.warning(i);
                    if out.truncated {
                        return;
                    }
                }
                if !b.issues.is_empty() {
                    out.lines
                        .push(Line::Warning("Partial results. Refresh to retry.".into()));
                }
                if ready && b.issues.is_empty() && children.is_empty() {
                    out.lines.push(Line::Note("No managed resources.".into()));
                }
            }
        }
        for &(child, valid) in children {
            if out.truncated {
                break;
            }
            self.append(out, expanded, child, &path, depth + 1, ready && valid);
        }
    }
}
