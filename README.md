<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Logo of Tracelanes">

<h1>Tracelanes</h1>

A desktop viewer for OpenTelemetry traces during local development, with one lane per service.

[Website](https://tracelanes.nafru.com/en/) | [Download](https://github.com/0furkancolak/tracelanes/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

English | [Türkçe](README.tr.md) | [Deutsch](README.de.md)

[![Latest release](https://img.shields.io/github/v/release/0furkancolak/tracelanes?label=release)](https://github.com/0furkancolak/tracelanes/releases/latest)
[![State of the CI](https://github.com/0furkancolak/tracelanes/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/tracelanes/actions/workflows/ci.yml)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/demo-light.png">
  <img src="docs/demo-light.png" alt="A checkout of 412 ms in seven service lanes. The payments lane shows two timed out requests in red, and the panel on the right shows the error and stack trace of the first.">
</picture>

## The request is slow, but because of which service?

A checkout passes through seven services and comes back with an error. In the logs, each one blames another. Setting up Jaeger or Grafana Tempo to see it is a lot of work for a try on your own computer.

Tracelanes opens and listens on the default ports of OpenTelemetry. As your app sends traces, each request appears in the window: how long each service worked, who waited for whom and where the first error came up.

## Features

- **One lane per service.** Spans are blocks on a shared time axis, and lines lead from a call to the lane it goes to. The time beside a service is its own work, without calls it waited for.
- **Shows where a failure began.** Red and a × mark what failed. "Failed in ..." leads to the first span that failed by itself, with its message and stack trace.
- **Opens large traces at once.** A trace of 100,000 spans was drawn 65 ms after it was chosen, on an Apple M4. [DESIGN.md](DESIGN.md) has the measurements, other viewers and what the numbers leave out.
- **Nothing to set up.** One app: no browser, no database, no account.
- **Stays on your computer.** It listens on localhost only and keeps traces in memory.
- **gRPC and HTTP.** It accepts OTLP over gRPC, and over HTTP as protobuf or JSON.

One trace of 100,000 spans:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/large-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/large-light.png">
  <img src="docs/large-light.png" alt="A trace of 100,000 spans over 3.7 seconds. Every service lane is filled with merged blocks, and red marks the failures among them.">
</picture>

## Install

### macOS

With [Homebrew](https://brew.sh). The Mac package runs on Apple Silicon and Intel.

```sh
brew install --cask 0furkancolak/tap/tracelanes
```

### Windows

With [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install tracelanes
```

### Installers

[The page of the latest release](https://github.com/0furkancolak/tracelanes/releases/latest) has `.dmg` for Mac, `-setup.exe` for Windows and `.deb` for Debian and Ubuntu, and a `.tar.gz` for other Linux systems. The Mac package is signed and approved by Apple. The Windows file is not signed, so Windows warns when it is opened.

### From source

Needs Rust 1.100 (`rust-toolchain.toml` selects it), and Xcode on macOS. The packages for Ubuntu are in [ci.yml](.github/workflows/ci.yml).

```sh
git clone https://github.com/0furkancolak/tracelanes
cd tracelanes
cargo run --release
```

## Quick start

Open Tracelanes, then set this before your app starts. Any app with an OpenTelemetry SDK can send its traces here:

```sh
export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318
```

Tracelanes listens on `127.0.0.1:4317` for gRPC and `127.0.0.1:4318` for HTTP, the default ports of the SDKs. "Connect an app", below the trace list, has these settings ready to copy, and those for an app in a Docker container and for an OpenTelemetry Collector. If another program uses the ports, start it with others, from the source folder here, and point your app at them:

```sh
TRACELANES_GRPC_PORT=14317 TRACELANES_HTTP_PORT=14318 cargo run --release
```

To try it without an app of your own, send the traces of a small made-up shop from the source folder. One of them is the failed checkout in the picture above:

```sh
cargo run --release --example demo
```

Click a request in the list, then a block. Scroll or pinch to zoom, drag to move.

| Key | What it does |
| --- | --- |
| Arrows | Select the next span |
| `+` `-` | Zoom |
| `0` | Shows the whole trace |
| `Escape` | Closes the details |

The strip on top shows the whole trace and which part is in view, and its window and both edges can be dragged. Spans too narrow to draw are merged into paler blocks, with a red stripe if any of them failed. A click zooms in. A service with more rows than fit is shortened, and a click on its name shows them all.

## Limits

- **This is an early version, used on macOS with Apple Silicon.** It builds and passes its tests on Linux and Windows, but nobody has used it there yet.
- Traces only. Logs and metrics are not received.
- Nothing is saved: closing the app drops all spans.
- The store holds about 512 MB. After that the oldest traces are removed, and the text below the trace list says so.
- There is no search yet.
- Tried with automatic instrumentation in Python (Flask, requests, sqlite3) and with the OTLP exporter of Node.js. The settings for Docker and for the Collector have not been tried yet.
- "Called by a span that has not arrived" means that the parent is missing.
- Values longer than 2,000 characters are cut in the details panel, and service colours repeat after seven services.

## Documentation

- [DESIGN.md](DESIGN.md): measurements, decisions and results
- [Changelog](CHANGELOG.md)

## Contributing

Bugs and ideas are welcome in [the issues](https://github.com/0furkancolak/tracelanes/issues). `cargo test` runs the tests. `cargo test --features driver` also tests the window, without showing it. `cargo run --release --example bench -- 100000` measures the real window: send it a trace of 200 spans with the `loadgen` example, then one of 100000, and keep the window visible.

## Support

If Tracelanes is useful to you, you can support it on [GitHub Sponsors](https://github.com/sponsors/nafrucom). Every feature stays free either way. For anything else there is [the contact page of Nafru](https://nafru.com/en/contact).

## Licence

[Apache-2.0](LICENSE). The licences of the software inside are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
