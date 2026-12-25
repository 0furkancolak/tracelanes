# Design note

A native OpenTelemetry trace viewer for local development. Traces only: no logs, metrics or persistence.

## Is speed a reason to build it?

Measured 2026-12-24 on an Apple M4, 16 GB. Each viewer received the same generated traces
(8 attributes per span, 6 services, up to 24 levels deep) from `examples/loadgen.rs`.

| One trace of | otel-desktop-viewer 0.10.1 | otel-tui 0.7.6 |
| --- | --- | --- |
| 10,000 spans: open | 0.7 to 1.0 s (4 runs) | 0.38 s (1 run) |
| 10,000 spans: move | scroll frames 10 ms median, 12 ms p95 | 391 ms per key |
| 30,000 spans: open | 2.0 to 2.5 s (3 runs) | not measured |
| 100,000 spans: open | 10.3 to 12.2 s (3 runs) | 43 s (1 run) |
| 100,000 spans: move | scroll frames 10 ms median, 13 ms p95 | about 14 s per key (1 key) |
| 100,000 spans: memory | 2.2 GB JavaScript heap | 375 MB |
| 100,000 spans: export calls | 11.4 s | 0.2 s |

otel-desktop-viewer was measured through its web page in Chromium at 1400 x 900, not in its
Electron app. Opening is timed from navigation to the first painted row.

- "Smoother scrolling" is not a valid claim: otel-desktop-viewer already draws only visible rows.
- Its slow opening looks like a fixable loop: `computeTreeMeta` copies the rest of the list for
  every row. That comes from reading the code, not from a profile.
- otel-tui builds a widget for every span and is slow from 10,000 spans on.

This viewer, same computer and traces, 2026-12-25, window of 1400 x 900, one run each:

| One trace of | Open, until drawn | Draw while moving, median / max | Draw while zooming, median / max | Memory |
| --- | --- | --- | --- | --- |
| 10,000 spans | 22 ms | 2.2 / 5.0 ms | 0.5 / 3.9 ms | 106 MB |
| 100,000 spans | 65 ms | 2.0 / 7.1 ms | 0.4 / 3.4 ms | 249 MB |
| 100,000 spans, 500 workers at once | 120 ms | 3.2 / 6.3 ms | 0.9 / 5.9 ms | 215 MB |
| 300,000 spans | 200 ms | 4.1 / 10.8 ms | 3.3 / 10.9 ms | 391 MB |

- Opening 100,000 spans took 52 to 72 ms in four runs. Moving shows half of the trace, where most
  spans are merged; zooming goes from the whole trace to a ten-thousandth of it.
- The window was covered, and macOS sends no frames to a covered window, so these are the times of
  the main thread and not of frames on the screen. A frame at 60 Hz has 16.7 ms.
- The clocks differ: ours starts when the trace is chosen and stops when the window is drawn, theirs
  starts at navigation. The gap is far larger than that difference, but it is not an exact ratio.
- 1,000,000 spans in ten traces: the oldest were removed and the process stayed at 678 MB. Measured
  with the table that the lanes replaced.

So the reason to choose this viewer is that it is light and opens large traces at once.

## Decisions

- **gpui:** `gpui-kit` 1.1.0, which pins `gpui` 0.3.0. It needs Rust newer than 1.97, so
  `rust-toolchain.toml` pins 1.100.0.
- **OTLP over HTTP (4318) is included**, because many SDKs use HTTP by default. It takes protobuf and
  JSON, which the common exporter of Node.js sends whatever the protocol setting says.
- **Loopback only**, and HTTP refuses content types that a web page can send without a preflight. No
  preflight is answered, so a web page cannot post spans.
- **A port in use is an error**, even where the system allows sharing it: macOS lets a program listen
  on 127.0.0.1 next to one that listens on all addresses, and spans would go to either of them.
- **Memory limit in bytes**, not spans. The oldest traces go first, and a trace never evicts itself.
- **One lane per service**, in order of first appearance. A span takes the topmost free row of its
  lane, so nested and overlapping spans stack (`src/lanes.rs`). This is worked out once per trace,
  off the main thread, and knows nothing about pixels.
- **Own time** is a span's duration without the time its children cover, counting overlapping
  children once. A service's own time is the sum over its spans, so work done at once counts for each.
- **Merging** (`src/merge.rs`): spans under 3 pixels share a cell that is fixed in time, so blocks do
  not flicker while moving. The work depends on the width of the view and not on the number of spans.
- **Lanes are capped** at the height of four rows: rows get lower, then share lines. Selecting a span
  in such a lane or clicking its name expands it.
- **Call lines are left out** when more than one per 16 pixels would show. The selected span always
  keeps its own.
- **Red only means a failure**, and never alone: a × on the block or a taller one, and a count beside
  the service. Service colors have no red (`src/theme.rs`).
- **Details go below the lanes** in windows narrower than 1100 points.
- **The list of blocks is reused between frames.** Allocating it anew left up to 900 MB behind while
  zooming, because macOS is slow to take freed megabytes back.
- **The first trace opens by itself.** Later ones never take over from the one being read.
