# Tracelanes

A native desktop viewer for OpenTelemetry traces, for developers who want to see what their services
do while they run on their own computer. Start it, point your SDK at the default port, and each
request appears as one lane per service, with the calls between them and what failed in red.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.png">
  <img src="docs/demo-light.png" alt="A checkout of 412 ms in seven service lanes. The payments lane shows two timed out requests in red, and the panel on the right shows the error and stack trace of the first.">
</picture>

- **Opens large traces at once.** A trace of 100,000 spans was drawn 65 ms after it was chosen, on an
  Apple M4. [DESIGN.md](DESIGN.md) has the measurements, other viewers and what the numbers leave out.
- **Nothing to set up.** One app: no browser, no database, no account.
- **Stays on your computer.** It listens on localhost only and keeps traces in memory.

Early version, used on macOS (Apple Silicon). On Linux and Windows it builds and passes its tests, but
nobody has used it there yet.

## Install

On macOS with [Homebrew](https://brew.sh), for Apple Silicon and Intel:

```sh
brew install --cask 0furkancolak/tap/tracelanes
```

On Windows with [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install tracelanes
```

Installers are on [the page of the latest release](https://github.com/0furkancolak/tracelanes/releases/latest):
`.dmg` for Mac, `-setup.exe` for Windows, `.deb` for Debian and Ubuntu. The Mac app is approved by Apple.
The Windows file is not signed, so Windows warns when it is opened.

## Build from source

Needs Rust 1.100 (`rust-toolchain.toml` selects it), and Xcode on macOS. The packages for
Ubuntu are in [ci.yml](.github/workflows/ci.yml).

```sh
cargo run --release
```

To try it without an instrumented app, send the traces of a small made-up shop, one of which is the
failed checkout above:

```sh
cargo run --release --example demo
```

## Connect your app

Any app with an OpenTelemetry SDK can send its traces here. Set this before it starts:

```sh
export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318
```

Tried with automatic instrumentation in Python (Flask, requests, sqlite3) and with the OTLP exporter
of Node.js.

- The app listens on this computer only: `127.0.0.1:4317` for gRPC, and `127.0.0.1:4318` for HTTP with
  protobuf or JSON. SDKs use these ports by default.
- "Connect an app", below the trace list, has these settings ready to copy, and those for an app in a
  Docker container and for an OpenTelemetry Collector that sends its traces here too. The last two
  have not been tried yet.
- If another program uses the ports, start the viewer with others, and point your app at them:

  ```sh
  TRACELANES_GRPC_PORT=14317 TRACELANES_HTTP_PORT=14318 cargo run --release
  ```

## Use

- Each service has a lane. Its spans are blocks on a shared time axis, and lines lead from a call to
  the lane it goes to. The time beside a service is its own work, without calls it waited for.
- Red and a × mark what failed. "Failed in ..." leads to the first span that failed by itself.
- Scroll or pinch to zoom, drag to move. The strip on top shows the whole trace and which part is in
  view; its window and both edges can be dragged.
- Spans too narrow to draw are merged into paler blocks, with a red stripe if any of them failed.
  Click one to zoom in.
- A service with more rows than fit is shortened. Click its name to see them all.
- Keys: arrows select the next span, + and - zoom, 0 shows the whole trace, Escape closes.

One trace of 100,000 spans, from `cargo run --release --example loadgen -- http://127.0.0.1:4317 100000`:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/large-dark.png">
  <img src="docs/large-light.png" alt="A trace of 100,000 spans over 3.7 seconds. Every service lane is filled with merged blocks, and red marks the failures among them.">
</picture>

## Limits

- Traces only. Logs and metrics are not received.
- Nothing is saved: closing the app drops all spans.
- The store holds about 512 MB. After that the oldest traces are removed, and the text below the trace list says so.
- "Called by a span that has not arrived" means that the parent is missing.
- Values longer than 2,000 characters are cut in the details panel.
- Service colors repeat after seven services.
- No search yet.

## Develop

```sh
cargo test                    # store, layout and receiver
cargo test --features driver  # also the window, headless
```

`cargo run --release --example bench -- 100000` measures the real window. Send it a trace of 200
spans with `loadgen`, then one of 100000, and keep the window visible.
A last argument of 500 makes `loadgen` run 500 workers at once in one trace. `DESIGN.md` has the decisions and results.

## License

[Apache-2.0](LICENSE). The licences of the libraries, fonts and icons in the packages are in
[THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
