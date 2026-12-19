//! Compile selectors once on a primary list or watch change. Anchor each
//! selector to a single required label, so a Pod contributes at most once.
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Service,
    NetworkPolicy,
    Budget,
    ReplicationController,
}

// Label keys and values cannot contain NUL. Keep the entire label set in
// one allocation per Pod. A final separator preserves empty label values.
#[derive(PartialEq)]
pub(super) struct Labels(Box<str>);
impl Labels {
    pub(super) fn project(o: &Value) -> Self {
        let pairs = || {
            o["metadata"]["labels"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| {
                    let v = v.as_str()?;
                    (!k.contains('\0') && !v.contains('\0')).then_some((k.as_str(), v))
                })
        };
        let mut packed = String::with_capacity(pairs().map(|(k, v)| k.len() + v.len() + 2).sum());
        for (k, v) in pairs() {
            packed.push_str(k);
            packed.push('\0');
            packed.push_str(v);
            packed.push('\0');
        }
        Self(packed.into_boxed_str())
    }
    fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        let mut parts = self.0.split_terminator('\0');
        std::iter::from_fn(move || Some((parts.next()?, parts.next()?)))
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.pairs().find_map(|(k, v)| (k == key).then_some(v))
    }
}

#[derive(PartialEq)]
enum Test {
    Equal(Box<str>),
    Present(bool),
    OneOf(bool, Box<[Box<str>]>),
}
#[derive(PartialEq)]
pub(in crate::inventory) struct Selector(Box<[(Box<str>, Test)]>);
impl Selection {
    pub(super) fn compile(self, spec: &Value) -> Option<Selector> {
        let mut tests = vec![];
        let selector = match self {
            Self::Service if spec["type"] == "ExternalName" => return None,
            Self::NetworkPolicy => &spec["podSelector"],
            _ => &spec["selector"],
        }
        .as_object()?;
        let flat = matches!(self, Self::Service | Self::ReplicationController);
        let labels = if flat {
            if self == Self::Service && selector.is_empty() {
                return None;
            }
            Some(selector)
        } else {
            match selector.get("matchLabels") {
                Some(v) => Some(v.as_object()?),
                None => None,
            }
        };
        for (k, v) in labels.into_iter().flatten() {
            if k.is_empty() {
                return None;
            }
            tests.push((k.as_str().into(), Test::Equal(v.as_str()?.into())));
        }
        if !flat && let Some(expr) = selector.get("matchExpressions") {
            for clause in expr.as_array()? {
                let key = clause["key"].as_str()?;
                if key.is_empty() {
                    return None;
                }
                let values = match clause.get("values") {
                    Some(v) => v.as_array()?.as_slice(),
                    None => &[],
                };
                let op = clause["operator"].as_str()?;
                let test = match op {
                    "Exists" | "DoesNotExist" if values.is_empty() => Test::Present(op == "Exists"),
                    "In" | "NotIn" if !values.is_empty() => {
                        let mut allowed = values
                            .iter()
                            .map(|v| v.as_str().map(Box::<str>::from))
                            .collect::<Option<Vec<_>>>()?;
                        allowed.sort_unstable();
                        allowed.dedup();
                        Test::OneOf(op == "In", allowed.into_boxed_slice())
                    }
                    _ => return None,
                };
                tests.push((key.into(), test));
            }
        }
        Some(Selector(tests.into_boxed_slice()))
    }
}
impl Selector {
    fn choices(&self) -> impl Iterator<Item = (&str, &[Box<str>])> {
        self.0.iter().filter_map(|(key, test)| {
            let values = match test {
                Test::Equal(v) => std::slice::from_ref(v),
                Test::OneOf(true, allowed) => allowed.as_ref(),
                _ => return None,
            };
            Some((key.as_ref(), values))
        })
    }

    fn matches(&self, labels: &Labels) -> bool {
        self.0.iter().all(|(k, test)| {
            let value = labels.get(k);
            match test {
                Test::Equal(v) => value == Some(v.as_ref()),
                Test::Present(yes) => value.is_some() == *yes,
                Test::OneOf(yes, allowed) => {
                    value.is_some_and(|v| allowed.binary_search_by(|a| a.as_ref().cmp(v)).is_ok())
                        == *yes
                }
            }
        })
    }
}

type Candidates<'a> = Vec<(&'a str, &'a Selector)>;
#[derive(Default)]
pub(super) struct Index<'a> {
    exact: HashMap<(&'a str, &'a str, &'a str), Candidates<'a>>,
    other: HashMap<&'a str, Candidates<'a>>,
}
impl<'a> Index<'a> {
    pub(super) fn build(
        rows: impl Iterator<Item = (&'a str, &'a str, &'a Selector)> + Clone,
    ) -> Self {
        // Counting required labels avoids testing every selector sharing a
        // common label when a more selective requirement is available.
        let mut frequency = HashMap::new();
        for (ns, _, selector) in rows.clone() {
            for (key, values) in selector.choices() {
                for value in values {
                    *frequency.entry((ns, key, value.as_ref())).or_insert(0usize) += 1;
                }
            }
        }
        let mut index = Self::default();
        for (ns, id, selector) in rows {
            let anchor = selector.choices().min_by_key(|&(key, values)| {
                values
                    .iter()
                    .map(|v| frequency[&(ns, key, v.as_ref())])
                    .sum::<usize>()
            });
            if let Some((key, values)) = anchor {
                // Values were deduplicated at compile time. The Pod has one
                // value per key, so even a multi-value In can match only once.
                for value in values {
                    index
                        .exact
                        .entry((ns, key, value.as_ref()))
                        .or_default()
                        .push((id, selector));
                }
            } else {
                index.other.entry(ns).or_default().push((id, selector));
            }
        }
        index
    }

    pub(super) fn visit(&self, ns: &str, labels: &Labels, mut add: impl FnMut(&'a str)) {
        for &(id, s) in self.other.get(ns).into_iter().flatten() {
            if s.matches(labels) {
                add(id);
            }
        }
        if self.exact.is_empty() {
            return;
        }
        for (k, v) in labels.pairs() {
            if let Some(candidates) = self.exact.get(&(ns, k, v)) {
                for &(id, s) in candidates {
                    if s.0.len() == 1 || s.matches(labels) {
                        add(id);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shared_labels_do_not_turn_a_thousand_services_into_one_bucket() {
        let selectors: Vec<_> = (0..1000)
            .map(|i| {
                let id = i.to_string();
                let s = Selection::Service
                    .compile(&json!({"selector":{"app":"shared","instance":id}}))
                    .unwrap();
                (id, s)
            })
            .collect();
        let index = Index::build(selectors.iter().map(|(id, s)| ("a", id.as_str(), s)));
        assert_eq!(index.exact.values().map(Vec::len).max(), Some(1));
        for i in 0..10000 {
            let name = (i % 1000).to_string();
            let labels =
                Labels::project(&json!({"metadata":{"labels":{"app":"shared","instance":name}}}));
            let mut ids = vec![];
            index.visit("a", &labels, |id| ids.push(id));
            assert_eq!(ids, [name]);
        }
    }
    #[test]
    fn multi_value_in_uses_exact_buckets_and_matches_once() {
        let s=Selection::Budget.compile(&json!({"selector":{"matchExpressions":[{"key":"tier","operator":"In","values":["a","a","b"]}]}})).unwrap();
        let index = Index::build(std::iter::once(("a", "id", &s)));
        assert!(index.other.is_empty());
        assert_eq!(index.exact.len(), 2);
        let labels = Labels::project(&json!({"metadata":{"labels":{"tier":"a"}}}));
        let mut ids = vec![];
        index.visit("a", &labels, |id| ids.push(id));
        assert_eq!(ids, ["id"]);
    }
}
