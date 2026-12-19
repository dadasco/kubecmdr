//! A route points to Services by namespace/name. Service changes affect the
//! selected Pods independently of the primary list and metric timestamps.
use super::{
    HashMap, Inventory, Membership, Reading, Related, Target, Totals, Value, selectors, target,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Ingress,
    Http,
    Grpc,
    Gateway,
    GatewayClass,
    IngressClass,
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(super) type Backends = Box<[Box<str>]>;

impl Route {
    pub(super) fn backends(self, o: &Value) -> Option<Backends> {
        let local = o["metadata"]["namespace"].as_str()?;
        let spec = &o["spec"];
        let mut keys = vec![];
        let mut add = |ns: &str, name: Option<&str>| {
            if label(ns)
                && let Some(name) = name.filter(|s| label(s))
            {
                keys.push(format!("{ns}/{name}").into_boxed_str());
            }
        };
        match self {
            Self::Gateway | Self::GatewayClass | Self::IngressClass => return None,
            Self::Ingress => {
                let mut backend = |v: &Value| {
                    add(
                        local,
                        v["service"]["name"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .or_else(|| v["serviceName"].as_str()),
                    )
                };
                backend(if spec["defaultBackend"].is_null() {
                    &spec["backend"]
                } else {
                    &spec["defaultBackend"]
                });
                for rule in items(&spec["rules"]) {
                    for path in items(&rule["http"]["paths"]) {
                        backend(&path["backend"]);
                    }
                }
            }
            Self::Http | Self::Grpc => {
                for rule in items(&spec["rules"]) {
                    if items(&rule["filters"])
                        .iter()
                        .any(|f| f["type"] == "RequestRedirect")
                    {
                        continue;
                    }
                    for b in items(&rule["backendRefs"]) {
                        if (!b["group"].is_null() && b["group"] != "")
                            || (!b["kind"].is_null() && b["kind"] != "Service")
                            || b["weight"].as_f64() == Some(0.)
                        {
                            continue;
                        }
                        let ns = match &b["namespace"] {
                            Value::Null => local,
                            Value::String(n) if n.is_empty() => local,
                            Value::String(n) => n.as_str(),
                            _ => continue,
                        };
                        add(ns, b["name"].as_str());
                    }
                }
            }
        }
        keys.sort_unstable();
        keys.dedup();
        (!keys.is_empty()).then(|| keys.into_boxed_slice())
    }
}

#[derive(Default)]
struct Group<'a> {
    rows: Vec<(&'a str, &'a str)>,
    readings: [Reading; 2],
    last_pod: Option<usize>,
}

impl Inventory {
    pub fn filter_changes_usage(&self) -> bool {
        self.loaded
            && matches!(
                self.kind.as_ref().and_then(target),
                Some(Target::Route(_) | Target::Scale(_))
            )
    }

    fn active_routes(&self) -> impl Iterator<Item = (&str, &str, &Backends)> {
        self.bindings.routes.iter().filter_map(|(key, backends)| {
            let entry = self.entry(*self.keys.get(key)?);
            if !self.matches(entry) {
                return None;
            }
            Some((
                entry.row.namespace.as_deref().unwrap_or(&entry.row.name),
                entry.row.uid.as_str(),
                backends,
            ))
        })
    }

    /// None means no supporting reads. An empty vector means all namespaces.
    pub fn support_scope(&self) -> Option<Vec<String>> {
        let t = self.kind.as_ref().and_then(target)?;
        if matches!(t, Target::Scale(_)) && self.bindings.resolved.is_empty() {
            return None;
        }
        if let Target::Route(route) = t {
            if !self.scope.is_empty() && route != Route::Ingress {
                let namespaces: BTreeSet<_> = self
                    .active_routes()
                    .flat_map(|(_, _, backends)| backends)
                    .filter_map(|k| k.split_once('/').map(|(ns, _)| ns))
                    .collect();
                return (!namespaces.is_empty())
                    .then(|| namespaces.into_iter().map(str::to_owned).collect());
            }
            self.active_routes().next()?;
        }
        Some(self.scope.clone())
    }

    pub(super) fn route_totals(&self, pods: &Related, services: &Related, now: i64) -> Totals {
        // Many routes share a backend set. Accumulate that set once, even
        // when thousands of hostnames point to the same Service.
        let mut ids = HashMap::new();
        let mut groups = Vec::new();
        let mut targets: HashMap<&str, Vec<usize>> = HashMap::new();
        for (ns, uid, backends) in self.active_routes() {
            let id = *ids.entry(backends).or_insert_with(|| {
                let id = groups.len();
                groups.push(Group::default());
                for backend in backends {
                    targets.entry(backend).or_default().push(id);
                }
                id
            });
            groups[id].rows.push((ns, uid));
        }
        let index = selectors::Index::build(targets.keys().filter_map(|&backend| {
            let service = services.rows.get(backend)?;
            let Membership::Service(selector) = &service.membership else {
                return None;
            };
            Some((backend.split_once('/')?.0, backend, selector))
        }));
        let mut totals = Totals::default();
        for (i, (key, row)) in pods.rows.iter().enumerate() {
            let (Some((ns, _)), Some(pod), Membership::Labels(labels)) =
                (key.split_once('/'), &row.pod, &row.membership)
            else {
                continue;
            };
            index.visit(ns, labels, |backend| {
                for &id in &targets[backend] {
                    let group = &mut groups[id];
                    // Overlapping selectors still count the Pod once.
                    if group.last_pod != Some(i) {
                        group.last_pod = Some(i);
                        Totals::accumulate(&mut group.readings, pod, now, &mut totals.expires);
                    }
                }
            });
        }
        for group in groups {
            if group.last_pod.is_none() {
                continue;
            }
            for (ns, id) in group.rows {
                totals
                    .groups
                    .entry(ns.into())
                    .or_default()
                    .insert(id.into(), group.readings);
            }
        }
        totals
    }
}
