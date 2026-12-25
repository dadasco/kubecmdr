use super::*;
use std::collections::VecDeque;

pub const CARD_W: f32 = 246.;
pub const CARD_H: f32 = 118.;
pub const STRIDE_X: f32 = CARD_W + 104.;
pub const STRIDE_Y: f32 = CARD_H + 30.;

pub struct Card {
    pub item: usize,
    pub group: Option<usize>,
    pub col: usize,
    pub row: usize,
    pub links: Vec<usize>,
}
impl Card {
    pub fn x(&self) -> f32 {
        self.col as f32 * STRIDE_X
    }
    pub fn y(&self) -> f32 {
        self.row as f32 * STRIDE_Y
    }
}
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub relation: Relation,
    touched: usize,
    total: usize,
}
impl Link {
    pub fn label(&self) -> String {
        let text = self.relation.label();
        if self.touched < self.total {
            format!("{text} {}/{}", self.touched, self.total)
        } else {
            text.into()
        }
    }
}
#[derive(Default)]
pub struct Diagram {
    pub cards: Vec<Card>,
    pub positions: Vec<usize>,
    pub links: Vec<Link>,
    pub(super) columns: Vec<Vec<usize>>,
    pub width: f32,
    pub height: f32,
}
impl Graph {
    pub fn diagram(&self, expanded: &HashSet<String>) -> Diagram {
        let mut d = Diagram::default();
        for (index, item) in self.items.iter().enumerate() {
            let group = item
                .group
                .filter(|&g| !expanded.contains(&self.groups[g].id));
            if let Some(g) = group {
                let first = self.groups[g].members[0];
                if index != first {
                    d.positions.push(d.positions[first]);
                    continue;
                }
            }
            d.positions.push(d.cards.len());
            d.cards.push(Card {
                item: index,
                group,
                col: 0,
                row: 0,
                links: Vec::new(),
            });
        }
        let mut ids = HashMap::new();
        let mut touched = HashSet::new();
        for &(a, b, relation) in &self.edges {
            let from = d.positions[a];
            let to = d.positions[b];
            if from == to {
                continue;
            }
            let hidden = d.cards[from]
                .group
                .map(|g| (g, a))
                .or_else(|| d.cards[to].group.map(|g| (g, b)));
            let id = *ids.entry((from, to, relation)).or_insert_with(|| {
                let id = d.links.len();
                d.cards[from].links.push(id);
                d.cards[to].links.push(id);
                d.links.push(Link {
                    from,
                    to,
                    relation,
                    touched: 0,
                    total: hidden.map_or(0, |(g, _)| self.groups[g].members.len()),
                });
                id
            });
            if let Some((_, member)) = hidden
                && touched.insert((id, member))
            {
                d.links[id].touched += 1;
            }
        }
        d.layout();
        d
    }
}
impl Diagram {
    // Linear topological layering. If all remaining nodes have incoming
    // edges, break the cycle in source order without discarding its links.
    fn layout(&mut self) {
        let mut incoming = vec![0usize; self.cards.len()];
        for e in &self.links {
            incoming[e.to] += 1;
        }
        let mut next: VecDeque<_> = incoming
            .iter()
            .enumerate()
            .filter_map(|(i, &n)| (n == 0).then_some(i))
            .collect();
        let mut placed = vec![false; self.cards.len()];
        let mut start = 0;
        loop {
            let i = if let Some(i) = next.pop_front() {
                i
            } else {
                while start < placed.len() && placed[start] {
                    start += 1;
                }
                if start == placed.len() {
                    break;
                }
                start
            };
            placed[i] = true;
            let col = self.cards[i].col;
            if self.columns.len() <= col {
                self.columns.resize_with(col + 1, Vec::new);
            }
            let column = &mut self.columns[col];
            self.cards[i].row = column.len();
            column.push(i);
            self.width = self.width.max(self.cards[i].x() + CARD_W);
            self.height = self.height.max(self.cards[i].y() + CARD_H);
            for j in 0..self.cards[i].links.len() {
                let e = &self.links[self.cards[i].links[j]];
                if e.from != i || placed[e.to] {
                    continue;
                }
                let target = &mut self.cards[e.to];
                target.col = target.col.max(col + 1);
                incoming[e.to] -= 1;
                if incoming[e.to] == 0 {
                    next.push_back(e.to);
                }
            }
        }
    }
    pub fn visible(&self, camera: &Camera, w: f32, h: f32) -> Vec<usize> {
        let (x, y) = camera.world(0., 0.);
        let (right, bottom) = camera.world(w, h);
        let x1 = ((x - CARD_W) / STRIDE_X).ceil() as usize;
        let y1 = ((y - CARD_H) / STRIDE_Y).ceil() as usize;
        let x2 = (right / STRIDE_X).floor() as usize;
        let y2 = (bottom / STRIDE_Y).floor() as usize;
        let mut result = Vec::new();
        if right >= 0. && bottom >= 0. && x1 <= x2 && y1 <= y2 {
            for col in self.columns.iter().take(x2.saturating_add(1)).skip(x1) {
                result.extend(col.iter().take(y2.saturating_add(1)).skip(y1));
            }
        }
        result
    }
}
