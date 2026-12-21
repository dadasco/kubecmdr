//! Assemble one ordered snapshot on the subscription worker or browser task.
//! An interrupted feed must never install its partial rows into the active view.
use super::{FeedFailure, Kind, Packet, Payload};
use crate::inventory::{Incoming, related::Projection};

struct Partial {
    generation: u64,
    sequence: u64,
    total: usize,
    received: usize,
    rows: Box<Incoming>,
}

#[derive(Default)]
pub struct Pages(Option<Partial>, Projection);

impl Pages {
    pub fn new(projection: Projection) -> Self {
        Self(None, projection)
    }
    pub fn accept(
        &mut self,
        mut packet: Packet,
        view: Option<&(Kind, Vec<String>)>,
    ) -> Result<Option<Packet>, FeedFailure> {
        let pending = self.0.take();
        let Payload::SnapshotPage {
            offset,
            total,
            objects,
        } = packet.payload
        else {
            // The browser adapter emits a stale status before retrying.
            if pending.is_some()
                && !matches!(&packet.payload, Payload::Status {message} if message == "Data stale. Reconnecting…")
            {
                return Err(FeedFailure::interrupted());
            }
            return Ok(Some(packet));
        };
        let (kind, scope) = view.ok_or_else(FeedFailure::interrupted)?;
        if objects.len() > 256 || objects.is_empty() != (total == 0) || offset > total {
            return Err(FeedFailure::interrupted());
        }
        let mut batch = match pending {
            None if offset == 0 => Partial {
                generation: packet.generation,
                sequence: packet.sequence,
                total,
                received: 0,
                rows: Box::new(Incoming::projected(
                    packet.generation,
                    kind.clone(),
                    scope.clone(),
                    total,
                    self.1,
                )),
            },
            Some(p)
                if p.generation == packet.generation
                    && p.total == total
                    && p.received == offset
                    && p.sequence.checked_add(1) == Some(packet.sequence) =>
            {
                p
            }
            _ => return Err(FeedFailure::interrupted()),
        };
        if objects.len() > total - offset {
            return Err(FeedFailure::interrupted());
        }
        batch.received += objects.len();
        batch.sequence = packet.sequence;
        if !batch.rows.extend(objects) {
            return Err(FeedFailure::interrupted());
        }
        if batch.received == total {
            packet.payload = Payload::Projected(batch.rows);
            Ok(Some(packet))
        } else {
            self.0 = Some(batch);
            Ok(None)
        }
    }
}
