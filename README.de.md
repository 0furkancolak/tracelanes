<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Logo von Tracelanes">

<h1>Tracelanes</h1>

Ein Desktop-Viewer für OpenTelemetry-Traces in der lokalen Entwicklung, mit einer Spur pro Dienst.

[Website (Englisch)](https://tracelanes.nafru.com/en/) | [Download](https://github.com/0furkancolak/tracelanes/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

[English](README.md) | [Türkçe](README.tr.md) | Deutsch

[![Neueste Version](https://img.shields.io/github/v/release/0furkancolak/tracelanes?label=Version)](https://github.com/0furkancolak/tracelanes/releases/latest)
[![Status der CI](https://github.com/0furkancolak/tracelanes/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/tracelanes/actions/workflows/ci.yml)
[![Lizenz: Apache-2.0](https://img.shields.io/badge/Lizenz-Apache--2.0-blue)](LICENSE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/demo-light.png">
  <img src="docs/demo-light.png" alt="Ein Checkout von 412 ms in sieben Spuren. Die Spur payments zeigt zwei Anfragen mit Zeitüberschreitung in Rot, rechts stehen Fehler und Stacktrace der ersten.">
</picture>

## Die Anfrage ist langsam, aber welcher Dienst ist schuld?

Ein Checkout läuft durch sieben Dienste und kommt mit einem Fehler zurück. In den Logs beschuldigt jeder einen anderen. Dafür Jaeger oder Grafana Tempo aufzusetzen ist viel Arbeit für einen Versuch auf dem eigenen Rechner.

Tracelanes öffnet sich und lauscht auf den Standardports von OpenTelemetry. Sobald Ihre App Traces sendet, erscheint jede Anfrage im Fenster: wie lange jeder Dienst gearbeitet hat, wer auf wen gewartet hat und wo der erste Fehler auftrat.

## Funktionen

- **Eine Spur pro Dienst.** Spans sind Blöcke auf einer gemeinsamen Zeitachse, Linien führen vom Aufruf zu der Spur, in die er geht. Die Zeit neben einem Dienst ist seine eigene Arbeit, ohne Aufrufe, auf die er gewartet hat.
- **Zeigt, wo ein Fehler begann.** Rot und ein × markieren, was gescheitert ist. "Failed in ..." führt zum ersten Span, der selbst gescheitert ist, mit Meldung und Stacktrace.
- **Öffnet große Traces sofort.** Ein Trace mit 100.000 Spans war auf einem Apple M4 65 ms nach der Auswahl gezeichnet. [DESIGN.md](DESIGN.md) (auf Englisch) enthält die Messungen, andere Viewer und was die Zahlen nicht erfassen.
- **Nichts einzurichten.** Eine App: kein Browser, keine Datenbank, kein Konto.
- **Bleibt auf Ihrem Rechner.** Es lauscht nur auf localhost und hält Traces im Arbeitsspeicher.
- **gRPC und HTTP.** Es nimmt OTLP über gRPC an und über HTTP als Protobuf oder JSON.

Ein einzelner Trace mit 100.000 Spans:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/large-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/large-light.png">
  <img src="docs/large-light.png" alt="Ein Trace mit 100.000 Spans über 3,7 Sekunden. Alle Spuren sind mit zusammengefassten Blöcken gefüllt, Rot markiert die Fehler darin.">
</picture>

## Installation

### macOS

Mit [Homebrew](https://brew.sh). Das Mac-Paket läuft auf Apple Silicon und Intel.

```sh
brew install --cask 0furkancolak/tap/tracelanes
```

### Windows

Mit [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install tracelanes
```

### Installationsdateien

Auf [der Seite der neuesten Version](https://github.com/0furkancolak/tracelanes/releases/latest) liegen `.dmg` für den Mac, `-setup.exe` für Windows, `.deb` für Debian und Ubuntu und ein `.tar.gz` für andere Linux-Systeme. Das Mac-Paket ist signiert und von Apple freigegeben. Die Windows-Datei ist nicht signiert, deshalb warnt Windows beim Öffnen.

### Aus dem Quellcode

Nötig sind Rust 1.100 (`rust-toolchain.toml` wählt es aus) und unter macOS Xcode. Die Pakete für Ubuntu stehen in [ci.yml](.github/workflows/ci.yml).

```sh
git clone https://github.com/0furkancolak/tracelanes
cd tracelanes
cargo run --release
```

## Schnellstart

Öffnen Sie Tracelanes und setzen Sie dies, bevor Ihre App startet. Jede App mit einem OpenTelemetry-SDK kann ihre Traces hierher senden:

```sh
export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318
```

Tracelanes lauscht auf `127.0.0.1:4317` für gRPC und auf `127.0.0.1:4318` für HTTP, den Standardports der SDKs. "Connect an app" unter der Trace-Liste hält diese Einstellungen zum Kopieren bereit, ebenso die für eine App in einem Docker-Container und für einen OpenTelemetry Collector. Belegt ein anderes Programm die Ports, starten Sie Tracelanes mit anderen, hier aus dem Quellordner, und richten Ihre App darauf aus:

```sh
TRACELANES_GRPC_PORT=14317 TRACELANES_HTTP_PORT=14318 cargo run --release
```

Zum Ausprobieren ohne eigene App senden Sie aus dem Quellordner die Traces eines kleinen erfundenen Shops. Einer davon ist der gescheiterte Checkout im Bild oben:

```sh
cargo run --release --example demo
```

Klicken Sie auf eine Anfrage in der Liste, dann auf einen Block. Scrollen oder Aufziehen zoomt, Ziehen verschiebt.

| Taste | Wirkung |
| --- | --- |
| Pfeiltasten | Wählen den nächsten Span |
| `+` `-` | Zoomt |
| `0` | Zeigt den ganzen Trace |
| `Escape` | Schließt die Details |

Der Streifen oben zeigt den ganzen Trace und den sichtbaren Teil, sein Fenster und beide Ränder lassen sich ziehen. Zu schmale Spans werden zu blasseren Blöcken zusammengefasst, mit rotem Streifen, wenn einer davon gescheitert ist. Ein Klick zoomt hinein. Ein Dienst mit zu vielen Zeilen wird gekürzt, ein Klick auf seinen Namen zeigt alle.

## Grenzen

- **Dies ist eine frühe Version, benutzt unter macOS mit Apple Silicon.** Unter Linux und Windows lässt sie sich bauen und besteht ihre Tests, aber dort hat sie noch niemand benutzt.
- Nur Traces. Logs und Metriken werden nicht angenommen.
- Nichts wird gespeichert: Beim Schließen der App sind alle Spans weg.
- Der Speicher fasst etwa 512 MB. Danach werden die ältesten Traces entfernt, und der Text unter der Trace-Liste sagt das.
- Eine Suche gibt es noch nicht.
- Getestet mit automatischer Instrumentierung in Python (Flask, requests, sqlite3) und mit dem OTLP-Exporter von Node.js. Die Einstellungen für Docker und den Collector wurden noch nicht getestet.
- "Called by a span that has not arrived" bedeutet, dass der aufrufende Span fehlt.
- Werte über 2.000 Zeichen werden in den Details gekürzt, und die Farben der Dienste wiederholen sich nach sieben Diensten.

## Dokumentation

- [DESIGN.md](DESIGN.md) (auf Englisch): Messungen, Entscheidungen und Ergebnisse
- [Änderungen](CHANGELOG.md) (auf Englisch)

## Mitmachen

Fehler und Ideen sind in [den Issues](https://github.com/0furkancolak/tracelanes/issues) willkommen. `cargo test` führt die Tests aus. `cargo test --features driver` testet auch das Fenster, ohne es anzuzeigen. `cargo run --release --example bench -- 100000` misst das echte Fenster: Senden Sie mit dem Beispiel `loadgen` erst einen Trace mit 200 Spans, dann einen mit 100000, und lassen Sie das Fenster sichtbar.

## Unterstützung

Wenn Ihnen Tracelanes nützt, können Sie das Projekt über [GitHub Sponsors](https://github.com/sponsors/nafrucom) unterstützen. Alle Funktionen bleiben in jedem Fall kostenlos. Für alles andere gibt es [die Kontaktseite von Nafru](https://nafru.com/de/kontakt).

## Lizenz

[Apache-2.0](LICENSE). Die Lizenzen der enthaltenen Software stehen in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
