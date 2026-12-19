use super::*;
pub struct Group {
    pub id: String,
    pub label: &'static str,
    pub summary: String,
    pub tone: Tone,
    pub members: Vec<usize>,
}
impl Graph {
    pub(super) fn group(&mut self) {
        let mut parent = vec![None; self.items.len()];
        let mut controller = vec![false; self.items.len()];
        for &(from, to, relation) in &self.edges {
            if relation == Relation::Owner {
                parent[to] = Some(from);
                controller[from] = true;
            }
        }
        let mut groups = Vec::<Group>::new();
        let mut keys = HashMap::new();
        for (i, item) in self.items.iter().enumerate() {
            let Some(owner) = parent[i] else {
                continue;
            };
            let p = &self.items[owner];
            let namespace = &item.node.row.namespace;
            if item.scope != Scope::Descendant
                || namespace.is_none()
                || *namespace != p.node.row.namespace
            {
                continue;
            }
            let label = match item.kind.as_str() {
                "Pod" => "Pods",
                "ReplicaSet" if item.scaled_down && p.kind == "Deployment" && !controller[i] => {
                    "Scaled-down ReplicaSets"
                }
                _ => continue,
            };
            let index = *keys.entry((owner, label)).or_insert_with(|| {
                groups.push(Group {
                    id: format!(":group/{}/{}", p.node.row.uid, item.kind),
                    label,
                    summary: String::new(),
                    tone: Tone::Unknown,
                    members: Vec::new(),
                });
                groups.len() - 1
            });
            groups[index].members.push(i);
        }
        groups.retain(|g| g.members.len() > 1);
        for (index, g) in groups.iter_mut().enumerate() {
            let mut counts = [0usize; 4];
            for &i in &g.members {
                let item = &mut self.items[i];
                item.group = Some(index);
                counts[match Status::phase(item.status()).tone() {
                    Tone::Bad => 0,
                    Tone::Warning => 1,
                    Tone::Unknown => 2,
                    Tone::Good => 3,
                }] += 1;
            }
            let labels = ["failed", "pending", "unknown", "healthy"];
            g.summary = counts
                .iter()
                .zip(labels)
                .filter(|(count, _)| **count > 0)
                .map(|(count, label)| format!("{count} {label}"))
                .collect::<Vec<_>>()
                .join(" · ");
            g.tone = [Tone::Bad, Tone::Warning, Tone::Unknown, Tone::Good]
                [counts.iter().position(|&n| n > 0).unwrap()];
        }
        self.groups = groups;
    }
}
