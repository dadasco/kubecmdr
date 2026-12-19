//! A Gateway or class may cover routes in several namespaces. Resolve all
//! discovered sources together, before selecting backend Services or Pods.
use super::{
    HashMap, HashSet, Inventory, Kind, Membership, Projection, Route, Target, Value,
    routes::Backends, target,
};
const GATEWAY_GROUP: &str = "gateway.networking.k8s.io";

pub(super) fn parent_kind(k: &Kind) -> Option<Route> {
    match (
        k.namespaced,
        k.group.as_str(),
        k.kind.as_str(),
        k.plural.as_str(),
    ) {
        (true, GATEWAY_GROUP, "Gateway", "gateways") => Some(Route::Gateway),
        (false, GATEWAY_GROUP, "GatewayClass", "gatewayclasses") => Some(Route::GatewayClass),
        (false, "networking.k8s.io", "IngressClass", "ingressclasses") => Some(Route::IngressClass),
        _ => None,
    }
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn text(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}

fn parent<'a>(v: &'a Value, ns: &'a str) -> Option<(&'a str, &'a str)> {
    if (!v["group"].is_null() && v["group"] != GATEWAY_GROUP)
        || (!v["kind"].is_null() && v["kind"] != "Gateway")
    {
        return None;
    }
    Some((text(&v["namespace"]).unwrap_or(ns), text(&v["name"])?))
}

fn accepted(o: &Value, ns: &str) -> Vec<Box<str>> {
    let mut keys = vec![];
    for reference in items(&o["spec"]["parentRefs"]) {
        let Some(key) = parent(reference, ns) else {
            continue;
        };
        let rejected = items(&o["status"]["parents"]).iter().any(|report| {
            let other = &report["parentRef"];
            parent(other, ns) == Some(key)
                && reference.get("sectionName") == other.get("sectionName")
                && reference.get("port") == other.get("port")
                && items(&report["conditions"]).iter().any(|c| {
                    c.get("observedGeneration") == o["metadata"].get("generation")
                        && matches!(c["type"].as_str(), Some("Accepted" | "ResolvedRefs"))
                        && c["status"] == "False"
                })
        });
        if !rejected {
            keys.push(format!("{}/{}", key.0, key.1).into_boxed_str());
        }
    }
    keys.sort_unstable();
    keys.dedup();
    keys
}

#[derive(PartialEq)]
pub(super) enum Link {
    Gateway(Box<str>),
    Route {
        parents: Box<[Box<str>]>,
        backends: Backends,
    },
}

impl Link {
    pub(super) fn project(kind: Route, o: &Value) -> Option<Self> {
        let spec = &o["spec"];
        let class = |name: &str| format!("/{name}").into_boxed_str();
        let parents = match kind {
            Route::Gateway => return Some(Self::Gateway(class(text(&spec["gatewayClassName"])?))),
            Route::Ingress => vec![class(text(&spec["ingressClassName"]).or_else(|| {
                text(&o["metadata"]["annotations"]["kubernetes.io/ingress.class"])
            })?)],
            Route::Http | Route::Grpc => accepted(o, o["metadata"]["namespace"].as_str()?),
            _ => return None,
        };
        if parents.is_empty() {
            return None;
        }
        Some(Self::Route {
            parents: parents.into_boxed_slice(),
            backends: kind.backends(o)?,
        })
    }
}

pub struct Links {
    generation: u64,
    primary: Kind,
    kinds: Vec<(Kind, Route)>,
    pub sources: Vec<Inventory>,
}

impl Links {
    pub fn new(generation: u64, primary: &Kind, kinds: &[Kind]) -> Option<Self> {
        let lookup = |route| {
            kinds
                .iter()
                .find(|k| target(k) == Some(Target::Route(route)))
                .map(|k| (k.clone(), route))
        };
        let mut required = vec![];
        match parent_kind(primary)? {
            Route::IngressClass => {
                let k = kinds.iter().find(|k| {
                    k.group == "networking.k8s.io"
                        && target(k) == Some(Target::Route(Route::Ingress))
                });
                required.push(
                    k.map(|k| (k.clone(), Route::Ingress))
                        .or_else(|| lookup(Route::Ingress))?,
                );
            }
            t @ (Route::Gateway | Route::GatewayClass) => {
                required.extend([Route::Http, Route::Grpc].into_iter().filter_map(lookup));
                if required.is_empty() {
                    return None;
                }
                if t == Route::GatewayClass {
                    required.push(lookup(Route::Gateway)?);
                }
            }
            _ => return None,
        }
        let sources = required
            .iter()
            .map(|(k, r)| {
                Inventory::projected(generation, k.clone(), vec![], Projection::Links(*r))
            })
            .collect();
        Some(Self {
            generation,
            primary: primary.clone(),
            kinds: required,
            sources,
        })
    }
    pub fn subscriptions(&self) -> impl Iterator<Item = (Kind, Projection)> + '_ {
        self.kinds
            .iter()
            .map(|(k, r)| (k.clone(), Projection::Links(*r)))
    }
    /// None rejects incomplete or superseded inputs. A successful install
    /// reports whether Pod membership needs to be recomputed.
    pub fn install(&self, inv: &mut Inventory) -> Option<bool> {
        if !inv.loaded
            || inv.generation != self.generation
            || inv.kind.as_ref() != Some(&self.primary)
            || self.sources.len() != self.kinds.len()
            || self
                .sources
                .iter()
                .zip(&self.kinds)
                .any(|(source, (kind, r))| {
                    !source.loaded
                        || source.generation != self.generation
                        || !source.scope.is_empty()
                        || source.kind.as_ref() != Some(kind)
                        || source.projection() != Projection::Links(*r)
                })
        {
            return None;
        }
        let gateways = self
            .sources
            .iter()
            .find(|v| v.projection() == Projection::Links(Route::Gateway))
            .and_then(|v| v.related.as_ref());
        let mut by_parent: HashMap<&str, HashSet<&str>> = HashMap::new();
        for source in &self.sources {
            if source.projection() == Projection::Links(Route::Gateway) {
                continue;
            }
            for record in source.related.as_ref().unwrap().rows.values() {
                let Membership::Link(link) = &record.membership else {
                    continue;
                };
                let Link::Route { parents, backends } = link.as_ref() else {
                    continue;
                };
                for key in parents {
                    let mut receiver = key.as_ref();
                    if let Some(gateways) = gateways {
                        let Some(record) = gateways.rows.get(key) else {
                            continue;
                        };
                        let Membership::Link(v) = &record.membership else {
                            continue;
                        };
                        let Link::Gateway(class) = v.as_ref() else {
                            continue;
                        };
                        receiver = class;
                    }
                    if inv.keys.contains_key(receiver) {
                        by_parent
                            .entry(receiver)
                            .or_default()
                            .extend(backends.iter().map(AsRef::as_ref));
                    }
                }
            }
        }
        let routes = by_parent
            .into_iter()
            .map(|(receiver, names)| {
                let mut keys: Vec<Box<str>> = names.into_iter().map(Box::from).collect();
                keys.sort_unstable();
                (receiver.to_owned(), keys.into_boxed_slice())
            })
            .collect();
        if inv.bindings.routes == routes {
            return Some(false);
        }
        inv.clear_totals();
        inv.bindings.routes = routes;
        Some(true)
    }
}

impl Inventory {
    pub fn needs_routes(&self) -> bool {
        self.kind.as_ref().and_then(parent_kind).is_some()
    }
    pub fn clear_route_links(&mut self) {
        if self.needs_routes() {
            self.bindings.routes.clear();
            self.clear_totals();
        }
    }
}
