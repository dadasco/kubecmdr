//! Keep normalized pages private until the entire scoped list succeeds.
use super::{Change, KResult, Output, Payload, Value};

#[derive(Clone, Copy)]
pub(super) enum Format {
    Full,
    #[cfg(feature = "snapshot-pages")]
    Pages,
}

pub(super) enum Snapshot {
    Full(Vec<Value>),
    #[cfg(feature = "snapshot-pages")]
    Pages(Pages),
}

impl Snapshot {
    pub fn new(format: Format) -> Self {
        match format {
            Format::Full => Self::Full(Vec::new()),
            #[cfg(feature = "snapshot-pages")]
            Format::Pages => Self::Pages(Pages::default()),
        }
    }

    pub fn append(&mut self, items: &mut Vec<Value>) -> KResult<()> {
        match self {
            Self::Full(objects) => objects.append(items),
            #[cfg(feature = "snapshot-pages")]
            Self::Pages(pages) => pages.append(items)?,
        }
        Ok(())
    }

    pub async fn emit(self, out: &mut Output, versions: &[String]) -> KResult<()> {
        match self {
            Self::Full(objects) => {
                out.emit(Payload::Change {
                    change: Change::Snapshot {
                        generation: out.generation,
                        // A merged snapshot has no single Kubernetes resourceVersion.
                        resource_version: if versions.len() == 1 {
                            versions[0].clone()
                        } else {
                            String::new()
                        },
                        objects,
                    },
                })
                .await
            }
            #[cfg(feature = "snapshot-pages")]
            Self::Pages(pages) => pages.emit(out).await,
        }
    }
}

#[cfg(feature = "snapshot-pages")]
#[derive(Default)]
pub(super) struct Pages {
    count: usize,
    pending: Vec<Box<serde_json::value::RawValue>>,
    bytes: usize,
    encoded: Vec<(usize, Box<serde_json::value::RawValue>)>,
}

#[cfg(feature = "snapshot-pages")]
impl Pages {
    fn append(&mut self, items: &mut Vec<Value>) -> KResult<()> {
        // This is downstream of normalization, Secret projection, scope filtering
        // and the cumulative byte budget. Serialize only those validated values.
        const LIMIT: usize = 1024 * 1024;
        for item in items.drain(..) {
            let encoded = serde_json::value::to_raw_value(&item).map_err(|_| super::invalid())?;
            let size = encoded.get().len();
            // The array has two brackets and one comma between adjacent items.
            if !self.pending.is_empty() && self.bytes + size + self.pending.len() + 2 > LIMIT {
                self.flush()?;
            }
            self.pending.push(encoded);
            self.bytes += size;
            // Keep a single oversized resource intact, subject to the existing list budget.
            if self.pending.len() == 256 || self.bytes >= LIMIT {
                self.flush()?;
            }
        }
        Ok(())
    }
    fn flush(&mut self) -> KResult<()> {
        let data = serde_json::value::to_raw_value(&self.pending).map_err(|_| super::invalid())?;
        self.encoded.push((self.count, data));
        self.count += self.pending.len();
        self.pending.clear();
        self.bytes = 0;
        Ok(())
    }
    async fn emit(mut self, out: &mut Output) -> KResult<()> {
        // An empty list still has to replace the previous inventory.
        if self.encoded.is_empty() || !self.pending.is_empty() {
            self.flush()?;
        }
        for (offset, data) in self.encoded {
            out.emit(Payload::SnapshotPage {
                offset,
                total: self.count,
                objects: data.into(),
            })
            .await?;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "snapshot-pages"))]
#[test]
fn pages_cap_both_count_and_bytes_and_isolate_oversized_objects() {
    let mut batch = Pages::default();
    let mut items = vec![Value::Null; 257];
    items.extend(
        [
            "x".repeat(600_000),
            "y".repeat(600_000),
            "z".repeat(1_100_000),
            "end".into(),
        ]
        .into_iter()
        .map(Value::String),
    );
    batch.append(&mut items).unwrap();
    batch.flush().unwrap();
    assert_eq!(batch.count, 261);
    assert_eq!(
        batch
            .encoded
            .iter()
            .map(|(offset, _)| *offset)
            .collect::<Vec<_>>(),
        [0, 256, 258, 259, 260]
    );
    for (offset, page) in batch.encoded {
        assert!(page.get().len() <= 1024 * 1024 || offset == 259);
    }
}
