use axum::{
    body::Body,
    response::{IntoResponse, Response},
};
use futures_util::stream;
use kubecmdr_core::{Feed, Payload};
use std::{convert::Infallible, time::Duration};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub fn response(mut feed: Feed, life: CancellationToken) -> Response {
    const CAPACITY: usize = 64;
    let (tx, rx) = mpsc::channel(CAPACITY);
    let overflow = CancellationToken::new();
    let stop = life.clone();
    let reset = overflow.clone();
    // Never block a cluster watch on a stalled socket. Dropping the body
    // closes rx even while the producer is waiting for its first frame.
    tokio::spawn(async move {
        loop {
            let item = tokio::select! {
                biased;
                _ = stop.cancelled() => return,
                _ = tx.closed() => return,
                item = feed.recv() => item,
            };
            let Some(item) = item else {
                reset.cancel();
                return;
            };
            let terminal = item
                .as_ref()
                .map_or(true, |frame| matches!(frame.payload, Payload::End));
            #[cfg(feature = "gpui-ui")]
            let page = item
                .as_ref()
                .is_ok_and(|f| matches!(f.payload, Payload::SnapshotPage { .. }));
            let bytes = match item {
                Ok(frame) => serde_json::to_vec(&frame),
                Err(error) => serde_json::to_vec(&serde_json::json!({"error":error})),
            };
            let Ok(mut line) = bytes else {
                reset.cancel();
                return;
            };
            line.push(b'\n');
            #[cfg(feature = "gpui-ui")]
            if page {
                // A single snapshot can exceed the normal watch queue. Pace
                // pages to four queued chunks, leaving room for live changes.
                let permits = tokio::select! {
                    biased;
                    _ = stop.cancelled() => return,
                    result = tokio::time::timeout(Duration::from_secs(30), tx.reserve_many(CAPACITY - 4 + 1)) => result,
                };
                let Ok(Ok(mut permits)) = permits else {
                    reset.cancel();
                    return;
                };
                permits.next().unwrap().send(line);
                continue;
            }
            if tx.try_send(line).is_err() {
                reset.cancel();
                return;
            }
            if terminal {
                return;
            }
        }
    });
    let body = stream::unfold(Some((rx, life, overflow)), |state| async move {
        let (mut rx, life, overflow) = state?;
        let (line, next) = tokio::select! {
            biased;
            _ = life.cancelled() => (b"{\"expired\":true}\n".to_vec(),None),
            _ = overflow.cancelled() => (b"{\"resync\":true}\n".to_vec(),None),
            line = rx.recv() => (line?,Some((rx,life,overflow))),
            _ = tokio::time::sleep(Duration::from_secs(20)) =>
                (b"{\"heartbeat\":true}\n".to_vec(),Some((rx,life,overflow))),
        };
        Some((Ok::<_, Infallible>(line), next))
    });
    (
        [
            ("content-type", "application/x-ndjson"),
            ("x-accel-buffering", "no"),
        ],
        Body::from_stream(body),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use kubecmdr_core::{Frame, SubscriptionId};
    #[tokio::test]
    async fn abort_releases_idle_feed() {
        let cancel = CancellationToken::new();
        let (_tx, feed) = Feed::channel(cancel.clone());
        drop(response(feed, CancellationToken::new()));
        tokio::task::yield_now().await;
        assert!(cancel.is_cancelled());
    }
    #[tokio::test]
    async fn expired_feed_ends_with_signal() {
        let life = CancellationToken::new();
        let cancel = CancellationToken::new();
        let (_tx, feed) = Feed::channel(cancel.clone());
        let body = response(feed, life.clone()).into_body();
        life.cancel();
        assert_eq!(to_bytes(body, 128).await.unwrap(), "{\"expired\":true}\n");
        cancel.cancelled().await;
    }

    #[cfg(feature = "gpui-ui")]
    #[tokio::test]
    async fn paged_feed_bounds_backlog_without_losing_large_lists() {
        let (tx, feed) = Feed::channel(CancellationToken::new());
        let body = response(feed, CancellationToken::new()).into_body();
        let writer = tokio::spawn(async move {
            let subscription = SubscriptionId::new();
            for sequence in 1..=101 {
                let payload = if sequence == 101 {
                    Payload::End
                } else {
                    Payload::SnapshotPage {
                        offset: (sequence - 1) as usize,
                        total: 100,
                        objects: serde_json::value::to_raw_value(&[sequence]).unwrap().into(),
                    }
                };
                if tx
                    .send(Ok(Frame {
                        generation: 1,
                        sequence,
                        subscription,
                        payload,
                    }))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let bytes = to_bytes(body, 65536).await.unwrap();
        writer.await.unwrap();
        let lines = std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), 101);
        assert!(lines[100].contains("\"type\":\"end\""));
    }

    #[tokio::test]
    async fn slow_reader_discards_backlog() {
        let cancel = CancellationToken::new();
        let (tx, feed) = Feed::channel(cancel.clone());
        let body = response(feed, CancellationToken::new()).into_body();
        for sequence in 1..=65 {
            tx.send(Ok(Frame {
                generation: 1,
                sequence,
                subscription: SubscriptionId::new(),
                payload: Payload::Log {
                    chunk: "test".into(),
                },
            }))
            .await
            .unwrap()
        }
        cancel.cancelled().await;
        assert_eq!(to_bytes(body, 128).await.unwrap(), "{\"resync\":true}\n");
    }
}
