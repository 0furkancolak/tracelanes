<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Tracelanes logosu">

<h1>Tracelanes</h1>

Yerel geliştirme sırasında OpenTelemetry trace'lerini her servise bir kulvar ayırarak gösteren masaüstü uygulaması.

[Web sitesi](https://tracelanes.nafru.com/) | [İndirme](https://github.com/0furkancolak/tracelanes/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

[English](README.md) | Türkçe | [Deutsch](README.de.md)

[![Son sürüm](https://img.shields.io/github/v/release/0furkancolak/tracelanes?label=s%C3%BCr%C3%BCm)](https://github.com/0furkancolak/tracelanes/releases/latest)
[![CI durumu](https://github.com/0furkancolak/tracelanes/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/tracelanes/actions/workflows/ci.yml)
[![Lisans: Apache-2.0](https://img.shields.io/badge/lisans-Apache--2.0-blue)](LICENSE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/demo-light.png">
  <img src="docs/demo-light.png" alt="Yedi servis kulvarında 412 ms süren bir ödeme isteği. payments kulvarında zaman aşımına uğrayan iki istek kırmızı, sağdaki panelde ilkinin hatası ve stack trace'i görünüyor.">
</picture>

## İstek yavaş, ama hangi servis yüzünden?

Ödeme isteği yedi servisten geçer ve hatayla döner. Loglarda her servis bir başkasını suçlar. Bunu görmek için Jaeger ya da Grafana Tempo kurmak, kendi bilgisayarınızdaki bir deneme için uzun iştir.

Tracelanes açılır ve OpenTelemetry'nin varsayılan portlarını dinler. Uygulamanız trace gönderdikçe her istek pencerede belirir: hangi servis ne kadar çalışmış, kim kimi beklemiş, ilk hata nerede çıkmış.

## Özellikler

- **Her servise bir kulvar.** Span'ler ortak zaman ekseninde bloklar olarak durur, çizgiler çağrıdan gittiği kulvara uzanır. Servisin yanındaki süre, beklediği çağrılar hariç kendi işidir.
- **Hatanın başladığı yeri gösterir.** Hata verenler kırmızıdır ve × işareti taşır. "Failed in ..." bağlantısı kendi başına hata veren ilk span'i mesajı ve stack trace'iyle açar.
- **Büyük trace'leri hemen açar.** 100.000 span'lık bir trace, Apple M4 üzerinde seçildikten 65 ms sonra çizildi. Ölçümler, diğer görüntüleyiciler ve sayıların kapsamadıkları [DESIGN.md](DESIGN.md) dosyasındadır (İngilizce).
- **Ayrıca kurulacak bir şey yoktur.** Tek uygulamadır: tarayıcı, veritabanı ve hesap gerekmez.
- **Bilgisayarınızda kalır.** Yalnızca localhost'u dinler ve trace'leri bellekte tutar.
- **gRPC ve HTTP.** OTLP'yi gRPC ile, HTTP üzerinden de protobuf veya JSON olarak kabul eder.

100.000 span'lık tek bir trace:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/large-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/large-light.png">
  <img src="docs/large-light.png" alt="3,7 saniyeye yayılan 100.000 span. Bütün servis kulvarları birleştirilmiş bloklarla dolu, aralarındaki hatalar kırmızı.">
</picture>

## Kurulum

### macOS

[Homebrew](https://brew.sh) ile. Mac paketi Apple Silicon ve Intel işlemcide çalışır.

```sh
brew install --cask 0furkancolak/tap/tracelanes
```

### Windows

[Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install tracelanes
```

### Kurulum dosyaları

[Son sürümün sayfasında](https://github.com/0furkancolak/tracelanes/releases/latest) Mac için `.dmg`, Windows için `-setup.exe`, Debian ve Ubuntu için `.deb`, diğer Linux sistemleri için `.tar.gz` bulunur. Mac paketi imzalı ve Apple onaylıdır. Windows dosyası imzasızdır, bu yüzden Windows açılışta uyarır.

### Kaynaktan derleme

Rust 1.100 (`rust-toolchain.toml` bunu seçer), macOS'ta ayrıca Xcode gerekir. Ubuntu için gereken paketler [ci.yml](.github/workflows/ci.yml) dosyasındadır.

```sh
git clone https://github.com/0furkancolak/tracelanes
cd tracelanes
cargo run --release
```

## Hızlı başlangıç

Tracelanes açıkken, uygulamanız başlamadan önce şu değerler verilebilir. OpenTelemetry SDK'sı olan her uygulama trace'lerini buraya gönderebilir:

```sh
export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318
```

Tracelanes gRPC için `127.0.0.1:4317`, HTTP için `127.0.0.1:4318` adresini dinler. Bunlar SDK'ların varsayılan portlarıdır. Trace listesinin altındaki "Connect an app" bu ayarları, Docker konteynerindeki bir uygulamanın ve OpenTelemetry Collector'ın ayarlarını kopyalanmaya hazır tutar. Portlar başka bir programdaysa Tracelanes, burada kaynak klasöründen olduğu gibi, başka portlarla başlatılabilir ve uygulamanız onlara yönlendirilebilir:

```sh
TRACELANES_GRPC_PORT=14317 TRACELANES_HTTP_PORT=14318 cargo run --release
```

Kendi uygulamanız olmadan denemek için kaynak klasöründen küçük, uydurma bir mağazanın trace'leri gönderilebilir. Biri yukarıdaki görüntüde yer alan başarısız ödemedir:

```sh
cargo run --release --example demo
```

Listedeki bir isteğe, ardından bir bloğa tıklayabilirsiniz. Kaydırmak veya iki parmakla açmak yakınlaştırır, sürüklemek gezdirir.

| Tuş | İş |
| --- | --- |
| Ok tuşları | Sonraki span'i seçer |
| `+` `-` | Yakınlaştırır, uzaklaştırır |
| `0` | Trace'in tamamını gösterir |
| `Escape` | Ayrıntıları kapatır |

Üstteki şerit trace'in tamamını ve görünen bölümünü gösterir, penceresi ve iki kenarı sürüklenebilir. Çizilemeyecek kadar dar span'ler soluk bloklarda birleştirilir, içlerinde hata varsa kırmızı bir çizgi taşırlar. Tıklamak oraya yakınlaştırır. Satırları sığmayan servis kısaltılır, adına tıklayınca hepsi görünür.

## Sınırlar

- **Bu erken bir sürümdür ve Apple Silicon işlemcili macOS'ta kullanıldı.** Linux ve Windows'ta derlenir ve testleri geçer, ama orada henüz kimse kullanmadı.
- Yalnızca trace alır. Log ve metrik almaz.
- Hiçbir şey saklanmaz, uygulama kapanınca bütün span'ler silinir.
- Bellekte yaklaşık 512 MB tutar. Sonrasında en eski trace'ler silinir ve bu, trace listesinin altında yazar.
- Henüz arama yoktur.
- Python'da (Flask, requests, sqlite3) otomatik izlemeyle ve Node.js'in OTLP aktarıcısıyla denendi. Docker ve Collector ayarları henüz denenmedi.
- "Called by a span that has not arrived" yazısı, çağıran span'in eksik olduğunu gösterir.
- Ayrıntı panelinde 2.000 karakterden uzun değerler kesilir, servis renkleri yedi servisten sonra yinelenir.

## Belgeler

- [DESIGN.md](DESIGN.md) (İngilizce): ölçümler, kararlar ve sonuçlar
- [Değişiklikler](CHANGELOG.md) (İngilizce)

## Katkı

Hatalar ve öneriler için [issue sayfasını](https://github.com/0furkancolak/tracelanes/issues) kullanabilirsiniz. Testleri `cargo test` çalıştırır. `cargo test --features driver` pencereyi de ekranda göstermeden dener. `cargo run --release --example bench -- 100000` gerçek pencereyi ölçer: `loadgen` örneğiyle önce 200, sonra 100000 span'lık bir trace gönderilir ve pencere görünür kalır.

## Destek

Tracelanes işinize yarıyorsa [GitHub Sponsors](https://github.com/sponsors/nafrucom) üzerinden destek olabilirsiniz. Destek olsanız da olmasanız da bütün özellikler ücretsiz kalır. Diğer konular için [Nafru iletişim sayfasını](https://nafru.com/tr/iletisim) kullanabilirsiniz.

## Lisans

[Apache-2.0](LICENSE). Programın içindeki yazılımların lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır.
