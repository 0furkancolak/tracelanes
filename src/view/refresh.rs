//! Keeps the viewer in step with the store, with the heavy work off the main thread.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui_kit::*;

use super::{trace_list::ListedTrace, viewer::Viewer};
use crate::{
    lanes::{LaneLayout, Share},
    receiver::Shared,
    store::{StoreStats, TraceId},
    tree::SpanTree,
};

/// The least time between two refreshes while spans keep arriving.
const REFRESH_INTERVAL: Duration = Duration::from_millis(100);

/// The trace in the lanes, and how many of its spans are there.
pub struct ShownTrace {
    pub id: TraceId,
    pub span_count: usize,
}

/// The work of each service, per trace. Kept, because it takes a pass over the trace.
#[derive(Default)]
struct KnownShares(HashMap<TraceId, SharesAt>);

struct SharesAt {
    span_count: usize,
    shares: Arc<[Share]>,
}

/// Runs until the viewer is gone.
pub async fn refresh_on_changes(viewer: WeakEntity<Viewer>, shared: Arc<Shared>, cx: &mut AsyncApp) {
    let mut known_shares = KnownShares::default();
    loop {
        shared.changed.notified().await;
        let (traces, stats);
        (traces, stats, known_shares) = {
            let shared = shared.clone();
            cx.background_spawn(async move { list_traces(&shared, known_shares) }).await
        };
        if refresh(&viewer, &shared, traces, stats, cx).await.is_err() {
            break;
        }
        cx.background_executor().timer(REFRESH_INTERVAL).await;
    }
}

fn list_traces(shared: &Shared, mut known: KnownShares) -> (Vec<ListedTrace>, StoreStats, KnownShares) {
    let (summaries, stats) = {
        let store = shared.store.lock().unwrap();
        (store.summaries(), store.stats())
    };
    // Only what is still stored moves over, so removed traces are forgotten.
    let mut still_known = KnownShares::default();
    let mut traces = Vec::with_capacity(summaries.len());
    for summary in summaries {
        let known = known.0.remove(&summary.id).filter(|known| known.span_count == summary.span_count);
        let shares_at = known.unwrap_or_else(|| {
            let spans = shared.store.lock().unwrap().spans(&summary.id).unwrap_or_default();
            SharesAt {
                span_count: summary.span_count,
                shares: LaneLayout::new(SpanTree::new(spans)).shares(),
            }
        });
        let shares = shares_at.shares.clone();
        still_known.0.insert(summary.id, shares_at);
        traces.push(ListedTrace { summary, shares });
    }
    (traces, stats, still_known)
}

async fn refresh(
    viewer: &WeakEntity<Viewer>,
    shared: &Arc<Shared>,
    traces: Vec<ListedTrace>,
    stats: StoreStats,
    cx: &mut AsyncApp,
) -> Result<()> {
    let shown = viewer.update(cx, |viewer, cx| {
        viewer.update_trace_list(traces, stats, cx);
        viewer.shown_trace(cx)
    })?;
    if let Some(shown) = shown
        && let Some(grown) = lay_out_if_grown(shared.clone(), &shown, cx).await
    {
        viewer.update(cx, |viewer, cx| viewer.show_grown(shown.id, grown, cx))?;
    }
    Ok(())
}

/// Lays a trace out off the main thread. None if it is no longer stored.
pub async fn lay_out(shared: Arc<Shared>, id: TraceId, cx: &AsyncApp) -> Option<Arc<LaneLayout>> {
    cx.background_spawn(async move {
        let spans = shared.store.lock().unwrap().spans(&id)?;
        Some(Arc::new(LaneLayout::new(SpanTree::new(spans))))
    })
    .await
}

/// Like `lay_out`, but None as well if the trace has no spans besides the shown ones.
async fn lay_out_if_grown(shared: Arc<Shared>, shown: &ShownTrace, cx: &AsyncApp) -> Option<Arc<LaneLayout>> {
    let ShownTrace { id, span_count } = *shown;
    cx.background_spawn(async move {
        let spans = shared.store.lock().unwrap().spans(&id)?;
        (spans.len() != span_count).then(|| Arc::new(LaneLayout::new(SpanTree::new(spans))))
    })
    .await
}
