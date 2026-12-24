# ClockWorkDSP mimarisi

> **Durum (Faz 1 uygulandı):** `engine`, `analysis`, `script`, `mcp` ve `app` crate'leri çalışıyor. "(planlanan)" yazan bölümler ve sonraki fazların blokları henüz yok. Hangi işin hangi fazda yapılacağı [PLAN.md](PLAN.md) içindedir.

Bağlayıcı olan ve olmayan kısımlar:

- **Bağlayıcı:** Değişmez kurallar (Bölüm 9), sınırların varlığı (Bölüm 8), bağımlılık yönü (Bölüm 3) ve ADR'ler (Bölüm 14). Değiştirmek için yeni bir ADR gerekir.
- **Değişebilir:** Blok tablosu, araç girdi ve çıktıları, ölçüm tanımları, sınırların başlangıç değerleri. Kodla birlikte ve gerekçesi yazılarak güncellenir.

## 1. Proje nedir?

ClockWorkDSP, yapay zekânın kod yazarak ses üretebildiği bir ses motorudur. Hedef; efekt, enstrüman, konuşma ve şarkıdır. Claude Code, Claude Desktop, Cursor gibi istemciler motoru MCP üzerinden kullanır.

Temel döngü:

1. Yapay zekâ kısa bir JavaScript kodu yazar.
2. Rust motoru kodu çalıştırıp sesi üretir.
3. Analiz katmanı sonucu sayılarla ve spektrogramla bildirir.
4. Yapay zekâ kodu düzeltir ve hedefe yaklaşana kadar tekrarlar.

Projenin farkı, çıktının kapalı bir ses dosyası değil **düzenlenebilir kod** olmasıdır. Tek bir değer değiştirilerek ses değiştirilebilir, aynı koddan sınırsız varyasyon üretilebilir.

**Kullanıcılar:** Ses ihtiyacı olan yapay zekâ ajanları ve onları kullanan oyun, video ve uygulama geliştiricileri.

**Kapsam dışı (şimdilik):** Web sitesi, VST/AU eklentisi, ses klonlama, kendi modelimizi eğitmek.

## 2. Akış: yaz, üret, ölç, düzelt

```mermaid
sequenceDiagram
    participant AI as Yapay zekâ
    participant MCP as mcp
    participant S as script
    participant E as engine
    participant A as analysis
    AI->>MCP: render_sound(code, seed)
    MCP->>S: JS kodunu sınırlar içinde çalıştır
    S-->>MCP: Ses grafiği veya satır numaralı hata
    MCP->>E: Grafiği render et
    E-->>MCP: Ses verisi ve render raporu
    MCP->>A: Ses verisini ölç
    A-->>MCP: Ölçümler, özet, spektrogram
    MCP-->>AI: render_id, ölçümler, spektrogram
    Note over AI: Ölçümü hedefle karşılaştırır, kodu düzeltir
    AI->>MCP: render_sound(düzeltilmiş kod, aynı seed)
    AI->>MCP: compare_sounds(eski, yeni)
    AI->>MCP: export_sound(render_id, ad)
```

## 3. Bileşenler

```mermaid
flowchart TD
    client["MCP istemcisi"] -->|"stdio, JSON-RPC"| app
    user["Komut satırı kullanıcısı"] --> app
    app["app: clockworkdsp programı"] --> mcp["mcp: araçlar ve ortak işlem hattı"]
    mcp --> script["script: rquickjs ortamı"]
    mcp --> analysis["analysis: ölçüm ve spektrogram"]
    mcp --> models["models: ayrı süreç yönetimi"]
    script --> engine["engine: ses grafiği ve DSP"]
    analysis --> engine
    models --> engine
    models -.->|"Faz 3 ve sonrası"| proc["Model süreçleri"]
```

| Yol | Sorumluluk | Bilmediği şeyler | İlk faz |
| --- | --- | --- | --- |
| `crates/engine/` | Ses grafiği, DSP blokları, çevrimdışı render, `AudioBuffer` türü | Dosya, ağ, JS, model | Faz 1 |
| `crates/analysis/` | Ölçümler, özet metni, spektrogram PNG baytları. Yalnızca ses verisi alır | Dosya, JS, sesin nasıl üretildiği | Faz 1 |
| `crates/script/` | rquickjs ortamı, JS API'si, parametre doğrulama, grafiğe çevirme, betik sınırları | Dosya, ağ, model süreçleri | Faz 1 |
| `crates/models/` (planlanan) | `speak`, `foley`, `sing` için ortak arayüz, ayrı süreçler, önbellek | JS, MCP | Faz 3 |
| `crates/mcp/` | rmcp sunucusu, beş araç, ortak işlem hattı, WAV okuma ve yazma, yol denetimi | Komut satırı argümanları | Faz 1 |
| `crates/app/` | `clockworkdsp` programı: `render`, `analyze`, `mcp` alt komutları | DSP ve protokol ayrıntıları | Faz 1 |
| `sounds/` | Test seslerinin JS kodları | | Faz 1 |
| `tools/faust/` (planlanan) | `.dsp` kaynakları ve Rust'a çevirme betiği | | Faz 4 |

**Bağımlılık yönü tek taraflıdır:** app → mcp → script / analysis / models → engine. `engine` hiçbirine bağlı değildir. `script`, `analysis` ve `models` birbirini kullanmaz.

Bu yönün iki sonucu vardır:

- **Ortak işlem hattı `mcp` içindedir.** "JS'i çalıştır, modelleri çöz, render et, ölç" adımları `crates/mcp` içinde protokolden bağımsız bir modülde (`pipeline`) durur. MCP araçları da `clockworkdsp render` komutu da bu modülü çağırır; aynı kodun iki yolu farklı ses üretmez.
- **Model istekleri grafikte açıkta durur.** `script`, `foley()` gibi bir çağrıyı kendi tanımladığı düz bir istek verisi olarak döndürür. Faz 3'ten itibaren `pipeline` bu isteği `models` üzerinden sese çevirir ve grafiğe hazır örnek (`AudioBuffer`) olarak yerleştirir. Böylece `script` ve `engine` modellerden habersiz kalır.

`analysis` ve `models`, `engine` crate'inden yalnızca `AudioBuffer` türünü kullanır.

## 4. Veri akışı ve ses biçimi

1. `script`, JS modülünü çalıştırır. JS yalnızca bir grafik tarif eder, ses hesaplamaz (ADR-003).
2. Parametreler türe, sınıra ve birime göre doğrulanır. İlk hatada satır numarasıyla durulur.
3. `script`, birden çok yerde kullanılan sinyalleri çoğaltarak grafiği kurar. Düğüm sınırı hem JS nesneleri oluşturulurken hem **çoğaltma sırasında** sayılır (Bölüm 8). Grafik, indeksli düz bir dizide tutulur; kurma, gezme ve yıkma özyineleme kullanmaz, çünkü derin bir zincir yığını taşırıp süreci düşürebilir.
4. `engine`, grafiği 128 örneklik bloklar hâlinde işler.
5. Çıkış aşaması NaN/Inf değerlerini temizler ve tepe sınırını uygular.
6. `analysis`, çıkış aşamasından geçmiş sesi ölçer.

**İç biçim:** 48 kHz, 32 bit float. Faz hesapları 64 bit. Farklı hızda gelen model çıktısı 48 kHz'e çevrilir; örneğin Stable Audio 3 kendi belgesine göre 44,1 kHz stereo üretir.

**Kanal:** Faz 1'de grafik ve çıktı monodur. `AudioBuffer` baştan kanal sayısı taşır. Stereo yolun nasıl ekleneceği [PLAN.md](PLAN.md) içinde açık karardır.

**WAV çıktısı:** 48 kHz, 24 bit PCM, dither yok (dither rastgelelik ekler).

**Süre:** Her sinyalin bir ana süresi ve bir kuyruğu vardır.

- Kaynağın ana süresi `duration` değeridir, kuyruğu yoktur. `.gain` ikisini de değiştirmez.
- `.filter` ve `.echo` ana süreyi korur, kuyruğu kendi −60 dB'ye inme süresi kadar uzatır. Bir sinyalin toplam kuyruğu en fazla 10 saniyedir ve son 50 ms'si (kuyruk daha kısaysa tamamı) söndürülür.
- `layer` ve `scene` içinde bitiş, öğelerin en geç biteni kadardır: `max(başlangıç + ana süre + kuyruk)`. Erken biten bir sesin yankısı sahnenin sonuna eklenmez.
- Kuyruksuz bitiş 120 saniyeyi aşarsa `duration_limit` döner. Yalnızca kuyruk aşıyorsa ses 120. saniyede söndürülerek kesilir ve uyarı eklenir.

**Çıkış aşaması, sırayla:**

1. NaN/Inf örnekleri 0 yapılır ve `non_finite_samples` olarak sayılır.
2. Tepe değeri `pre_limit_peak_dbfs` olarak kaydedilir.
3. Tepe −1 dBFS'yi aşıyorsa bütün sese tek bir kazanç düşüşü uygulanır ve `output_gain_db` ile bildirilir. Ses asla yükseltilmez.

Bu yöntem çevrimdışı render içindir; dalga biçimini bozmaz. Gerçek zamanlı çalma (Faz 7) ileri bakışlı bir sınırlayıcı gerektirir.

### engine arayüzü

`Graph`, kaynak, işleyici ve toplama düğümlerini sırayla ekletir; her düğümün girdisi kendisinden önce gelir. Uzunluk ve kuyruk hesabı `Length` türündedir ve betik denetimi de aynı türü kullanır.

- `render(&Graph, &RenderOptions)`: Belleği önce hesaplar, sonra ayırır; çevrimdışı render edip çıkış aşamasını uygular.
- `Renderer::new(&Graph)`: Bütün belleği ayırır.
- `Renderer::process(&mut self, &mut [f32; 128])`: Bir blok üretir. Bellek ayırmadığı sayaçlı bir ayırıcıyla test edilir.

Sinüs dışındaki osilatörler 4 kat hızda, PolyBLEP düzeltmesiyle çalışır ve 241 katsayılı bir filtreyle 48 kHz'e indirilir. Filtrenin gecikmesi önceden telafi edildiği için ses gecikmesiz başlar.

## 5. Ses dili

### 5.1 Hedef görünüm (planlanan)

```js
const glass  = impact({ material: "glass", size: 0.2, force: 0.9 })
const creak  = foley("old door creak, dry, close mic", { duration: 1.5 })
const violin1 = violin({ notes: "A4:1 C5:1 E5:2", vibrato: 0.4 })
const voice  = speak("Kim var orada?", { lang: "tr", mood: "scared" })
const custom = expr("sin(2*pi*freq*t) * exp(-t*8)", { freq: 440, duration: 0.5 })

export default scene([
  at(0.0, glass),
  at(0.3, creak),
  at(0.8, voice),
  at(2.0, layer(violin1, custom)),
]).reverb({ room: "corridor", mix: 0.25 })
```

Bu örnek **bütün fazlar bittiğindeki** hedefi gösterir ve bugün çalışmaz. Dilin genel kuralları (Bölüm 5.2) ve blok tablosu (Bölüm 5.3) Faz 1'de kesinleşti. `impact`, `expr` Faz 2; `foley` Faz 3; `violin` Faz 4; `speak` Faz 5 işidir. `reverb` için faz henüz seçilmedi ([PLAN.md](PLAN.md), açık kararlar).

### 5.2 Genel kurallar

- Blok adları kısa ve İngilizcedir.
- Birimler belgede açıktır: süre saniye, frekans Hz, seviye dB veya doğrusal kazanç.
- Her parametrenin makul bir varsayılanı ve sınırı vardır. Sınır dışı değer sessizce kırpılmaz, hata verir. Bilinmeyen parametre adı da hatadır.
- Kaynaklar işlevdir (`osc(...)`), işleyiciler sinyalin yöntemidir (`.filter(...)`). Sinyaller değişmezdir; her yöntem yeni bir sinyal döndürür.
- Betik bir ES modülüdür ve `export default scene([...])` ile biter. `import` kullanılamaz.
- `at(saniye, sinyal)` sahne içinde yerleştirir, `layer(a, b, ...)` sinyalleri üst üste toplar.

**Rastgelelik:** Tohum betiğin değil render isteğinin girdisidir (`seed`, 0 – 2³²−1, varsayılan 0). Üreteç xoshiro256++, tohum türetme SplitMix64'tür; ikisi de sürümler arasında değişmesin diye repo içinde yazılır veya sürümü sabitlenir. `Math.random()` bu tohumla beslenen ayrı bir akışla değiştirilir. Zamana bağlı `Date` ve `performance` ortama hiç eklenmez. Böylece yapay zekânın alışkanlıkla yazdığı kod da tekrarlanabilir kalır.

### 5.3 Faz 1 blokları

Blokların tek kaynağı `crates/script/src/spec.rs` dosyasıdır; doğrulama ve `list_blocks` aynı tabloyu okur. "Zarf olabilir" yazan parametreler sayı yerine `env(...)` de kabul eder.

| Blok | Parametre | Varsayılan | Sınır | Açıklama |
| --- | --- | --- | --- | --- |
| `osc({...})` | `shape` | `"sine"` | `sine`, `triangle`, `saw`, `square` | Aliasing önlenmiş osilatör |
| | `freq` | 440 Hz | 10 – 20.000 | Zarf olabilir |
| | `duration` | 1 s | 0,001 – 120 | |
| | `phase` | 0 tur | 0 – 1 | Başlangıç fazı |
| `noise({...})` | `color` | `"white"` | `white`, `pink`, `brown` | |
| | `duration` | 1 s | 0,001 – 120 | |
| | `seed` | render tohumu ve oluşturulma sırasından türetilir | 0 – 2³²−1 | Verilirse o blok için sabitlenir |
| `env(points, {...})` | `points` | zorunlu | 1 – 256 adet `[saniye, değer]` | Ayrıntı aşağıda |
| | `curve` | `"linear"` | `linear`, `exp` | `exp` eğrisinde 0 yerine 0,0001 alınır, negatif değer hatadır |
| `.filter({...})` | `type` | `"lowpass"` | `lowpass`, `highpass`, `bandpass`, `notch` | |
| | `freq` | 1000 Hz | 20 – 20.000 | Zarf olabilir |
| | `q` | 0,707 | 0,1 – 20 | |
| `.gain(amount)` | `amount` | 1 | 0 – 4, doğrusal | Zarf olabilir |
| `.echo({...})` | `time` | 0,25 s | 0,001 – 2 | Geri beslemeli gecikme |
| | `feedback` | 0,35 | 0 – 0,95 | |
| | `mix` | 0,3 | 0 – 1 | |
| `layer(...signals)` | | | 1 – 64 sinyal | Karıştırma |
| `at(time, signal)` | `time` | zorunlu | 0 – 120 s | Yalnızca `scene` içinde |
| `scene([...])` | | zorunlu | 1 – 1.000 öğe | `.filter`, `.gain`, `.echo` sahneye de uygulanır |

Anlam kuralları:

- **Zarf zamanı:** Ait olduğu sinyalin başlangıcına göredir; sahneye uygulanan işleyicide sahnenin başıdır. İlk noktadan önce ilk değer, son noktadan sonra son değer geçerlidir. Zamanlar azalamaz; eşit iki zaman ani sıçrama demektir ve bu sıçrama bilerek korunur.
- **Zarf değerleri:** Bağlandığı parametrenin sınırlarına göre denetlenir. Zarf örnek başına hesaplanır ve ek yumuşatma uygulanmaz; istenen 5 ms'lik atak olduğu gibi kalır.
- **Kaynak sonu:** Aniden kesilip tıklama üretmesin diye her kaynağın son `min(2 ms, süre/2)` kısmı söndürülür. Başlangıç, atak bozulmasın diye değiştirilmez.
- **Osilatör seviyesi:** Tepe değeri yaklaşık 1'dir.
- **Gürültü seviyesi:** Üç renk de uzun vadede 0,25 RMS (yaklaşık −12 dBFS) verir. `brown`, DC birikmesin diye 20 Hz altında zayıflatılır.
- **Gürültü tohumu:** Sıra, `noise()` çağrılarının JS'teki oluşturulma sırasıdır. Aynı sinyalin kopyaları aynı diziyi üretir; `layer(n, n)` bu yüzden 6 dB yükselir. Araya yeni bir `noise` eklemek sonrakilerin dizisini değiştirir. Karşılaştırma yapılırken `noise.seed` ile sabitlenmelidir.
- **Filtre:** İkinci dereceden (12 dB/oktav), modülasyona dayanıklı bir yapı. `bandpass` tepe kazancı 1'dir.
- **Yankı:** `çıktı = girdi × (1 − mix) + yankı × mix`. Kuyruk, tekrarlar 60 dB düşene kadar sürer; sonuna yalnızca söndürme için 50 ms eklenir.
- **Toplama:** `layer` ve `scene` düz toplar, seviyeyi kendiliğinden düşürmez.

Örnek bir lazer sesi ([sounds/laser.js](sounds/laser.js) dosyasının sadeleştirilmiş hâli):

```js
const pitch = env([[0, 2400], [0.35, 180]], { curve: "exp" })
const amp = env([[0, 0], [0.005, 1], [0.35, 0]])

const laser = osc({ shape: "saw", freq: pitch, duration: 0.35 })
  .filter({ type: "lowpass", freq: 6000, q: 0.9 })
  .gain(amp)

export default scene([at(0, laser)])
```

### 5.4 expr() (planlanan, Faz 2)

`expr()` bir matematik ifadesini Rust tarafında derler ve örnek başına çalıştırır (ADR-004). İfade JavaScript olarak çalıştırılmaz. Faz 2'de kesinleşecek başlangıç kapsamı:

- Değişkenler: `t` (saniye), `pi` ve kullanıcının verdiği adlandırılmış sayılar.
- İşlemler: `+ - * / ^`, parantez, `sin`, `cos`, `tan`, `exp`, `log`, `sqrt`, `abs`, `min`, `max`, `floor`, `tanh`.
- İfade uzunluğu ve iç içe geçme derinliği sınırlıdır; ayrıştırıcı derin girdide yığını taşırmaz.
- Rastgelelik, durum ve döngü yoktur.

## 6. MCP araçları

Sunucu stdio üzerinden çalışır. Araç, alan ve blok adları İngilizce; kullanıcıya görünen açıklama, özet ve hata metinleri Türkçedir.

"Ses kaynağı" iki biçimden biridir: `{ "render_id": "..." }` veya `{ "path": "ornek.wav" }`. `path`, izin verilen okuma klasörlerine göre görelidir.

| Araç | Girdi | Çıktı |
| --- | --- | --- |
| `list_blocks` | `name?`: tek bir blok | Blokların adı, açıklaması, parametreleri (tür, birim, varsayılan, sınır) ve kısa örneği. Yalnızca çalışan bloklar listelenir |
| `render_sound` | `code`, `seed?` (0), `include_audio?` (false), `include_spectrogram?` (true) | `render_id`, render raporu, ölçümler, spektrogram PNG'si, istenirse ses |
| `analyze_sound` | `source`, `include_spectrogram?` (true) | Ölçümler ve spektrogram |
| `compare_sounds` | `a`, `b`: iki ses kaynağı | Ölçüm başına `a`, `b`, `delta`; spektral uzaklık; farkları anlatan cümleler |
| `export_sound` | `render_id`, `name`, `overwrite?` (false) | Yazılan WAV ve JS dosyalarının yolları |

- **`render_id`:** Kod, tohum ve motor sürümünün SHA-256 özetinin ilk 16 onaltılık hanesidir. Aynı istek aynı kimliği verir.
- **Saklama:** Render'lar sunucunun belleğinde, toplam 256 MB'a kadar tutulur; en uzun süredir kullanılmayan atılır. Bulunamayan kimlik `render_not_found` verir ve yeniden render etmeyi önerir.
- **Ses ekleme:** `include_audio` en fazla 20 saniyelik sesler için çalışır. Daha uzun seslerde render başarılı olur, ses eklenmez ve bir uyarı döner.
- **`export_sound`:** `name`, `/` ile ayrılmış `[A-Za-z0-9_-]{1,64}` parçalarından oluşur (ör. `laser/v2`) ve uzantı içermez. Windows'ta ayrılmış adlar (`CON`, `NUL` gibi) bütün platformlarda reddedilir. `laser/v2.wav` ile `laser/v2.js` yazılır. JS dosyasının **son** satırına tohum ve motor sürümü yorum olarak eklenir, böylece hata satırları kaymaz. Tohum yalnızca bilgidir; dosya yeniden render edilirken `seed` ayrıca verilmelidir. Dosya varsa ve `overwrite` verilmemişse `file_exists` döner.

- **Okunan WAV:** 16, 24, 32 bit PCM ve 32 bit float; 1 veya 2 kanal; 8 – 192 kHz; en fazla 120 saniye ve 200 MB. Tepe, LUFS, kırpılma ve DC kayması dosyanın kendi hızında, diğer ölçümler 48 kHz'e çevrildikten sonra hesaplanır; böylece pencere süreleri bütün dosyalarda aynı kalır. Stereo dosyada bu dördü kanallardan, diğer ölçümler kanalların ortalamasından hesaplanır. Ad iki okuma klasöründe de varsa çıktı klasöründeki kullanılır.
- **Spektral uzaklık:** 64 bantlı (20 Hz – 20 kHz) mel spektrogramların dB farkının ortalama mutlak değeri. −80 dB altı −80 sayılır, kısa ses sessizlikle uzatılır, sesler baştan hizalanır.

Protokol karşılıkları:

| Veri | MCP yanıtındaki yeri |
| --- | --- |
| Sonuç JSON'u | `structuredContent` ve aynı içerikli metin (yapısal içeriği okumayan istemciler için) |
| Spektrogram | `image/png` türünde görsel içerik |
| İsteğe bağlı ses | `audio/wav` türünde ses içeriği |
| Araç hatası | Bölüm 10'daki JSON, `isError: true` |

### Örnek render_sound çıktısı

`sounds/laser.js` çıktısından alınmıştır. `f0_track` ve `partials` kısaltılmıştır.

```json
{
  "render_id": "63a56631fd6242a8",
  "seed": 0,
  "engine_version": "0.1.0",
  "render": {
    "pre_limit_peak_dbfs": -3.39,
    "output_gain_db": 0.0,
    "non_finite_samples": 0,
    "warnings": []
  },
  "analysis": {
    "schema_version": 1,
    "sample_rate_hz": 48000,
    "channels": 1,
    "duration_s": 0.3503,
    "peak_dbfs": -3.39,
    "integrated_lufs": null,
    "momentary_max_lufs": -11.7,
    "attack_ms": 4.0,
    "decay_ms": 342.4,
    "f0_hz": 687.0,
    "f0_track": [[0.021, 2194.6], [0.107, 1180.9], [0.203, 542.7], [0.331, 209.5]],
    "partials": [
      { "freq_hz": 2242.8, "level_db": 0.0 },
      { "freq_hz": 2112.5, "level_db": -0.5 }
    ],
    "spectral_centroid_hz": 2067.5,
    "spectral_flatness": 0.0139,
    "onsets_s": [0.0],
    "silence_ratio": 0.028,
    "clipped_samples": 0,
    "non_finite_samples": 0,
    "dc_offset": 0.0,
    "summary": "Ses 0,35 saniye sürüyor, tek vuruştan oluşuyor ve tepe seviyesi -3,4 dBFS. Atak çok hızlı (4,0 ms), sönüm 342 ms. Ölçülen perde 2195 Hz ile 210 Hz arasında iniyor. Tını orta parlaklıkta, spektral merkez 2068 Hz."
  }
}
```

## 7. Analiz

Geri bildirim önce sayısaldır, spektrogram ektir (ADR-008). Hesaplanamayan ölçüm `null` döner; uydurma bir değer verilmez.

| Alan | Tanım |
| --- | --- |
| `duration_s` | Toplam süre |
| `peak_dbfs` | En yüksek mutlak örnek değeri |
| `integrated_lufs` | ITU-R BS.1770 kapılı ses yüksekliği. 0,4 saniyeden kısa seslerde `null` |
| `momentary_max_lufs` | En yüksek 400 ms'lik değer. Kısa sesler sessizlikle 400 ms'ye tamamlanır |
| `attack_ms` | Genlik zarfının, tepesinin %10'unu ilk geçtiği andan %90'ını ilk geçtiği ana kadar geçen süre. Zarf: 1 ms pencereli kayan RMS |
| `decay_ms` | Aynı zarfın tepesinin %98'ine ilk ulaştığı andan, bir daha çıkmamak üzere 40 dB aşağı indiği ana kadar geçen süre. Sesin bitişi de iniş sayılır; sabit genlikli bir ton yaklaşık kendi süresini verir. Yalnızca tamamen sessiz seste `null` |
| `f0_hz` | Perdeli karelerin medyan temel frekansı. YIN benzeri bir yöntem, 50 – 5000 Hz, eşik 0,15. Önce 1024 örneklik pencere, perde hızlı değiştiği için bulunamazsa 256 örneklik pencere denenir. Sessiz olmayan karelerin yarısından azı perdeliyse `null` |
| `f0_track` | `[saniye, Hz]` çiftleri, en fazla 64 nokta. Perde kayması tek sayıyla görülmediği için gereklidir |
| `partials` | Ortalama güç spektrumundaki en güçlü en fazla 10 yerel tepe. Seviye en güçlüye görelidir, −60 dB altı yazılmaz |
| `spectral_centroid_hz` | Ortalama güç spektrumunun ağırlık merkezi |
| `spectral_flatness` | Ortalama güç spektrumunun 20 Hz – 20 kHz arasında geometrik / aritmetik ortalama oranı. 0 tonal, 1 gürültü. Spektrum önce kareler üzerinden ortalanır; tek karede beyaz gürültü bile yaklaşık 0,56 verir |
| `onsets_s` | Vuruş zamanları. Logaritmik spektral akının, 100 ms'lik yerel medyanı en az 3 dB aşan tepeleri; en az 50 ms arayla. Karenin sonu başından 6 dB'den fazla sessizse tepe bir bitiştir ve sayılmaz. Ses −60 dBFS üstünde başlıyorsa ilk vuruş 0'dır. |
| `silence_ratio` | RMS değeri −60 dBFS altındaki 10 ms'lik karelerin oranı |
| `clipped_samples` | Mutlak değeri 0,999 ve üstünde, en az üç ardışık örnekten oluşan kümelerdeki örnek sayısı |
| `non_finite_samples` | Analize verilen sesteki NaN/Inf sayısı. Ölçümden önce 0 sayılır |
| `dc_offset` | Örneklerin ortalaması. Stereo dosyada mutlak değeri büyük olan kanalınki |
| `summary` | En fazla beş cümlelik Türkçe düz yazı |

`render` altındaki değerler çıkış aşamasından **önceki** durumu, `analysis` altındakiler kullanıcının duyacağı sesi anlatır. Kırpılmaya aday bir ses `analysis` içinde temiz görünür ama `pre_limit_peak_dbfs` değerinden anlaşılır.

**Ayarlar:** Hann pencereli 2048 örneklik STFT, 512 örnek adım. Sesin dışında kalan örnekler sıfır sayılır. Ortalama spektrumda ve karşılaştırmada karelerin ortası ilk örnekten son örneğe ilerler; böylece ilk milisaniyelerdeki atak da sayılır. Ortalama güç spektrumu bu karelerin ortalamasıdır. Spektrogram 1024×512 PNG, logaritmik 20 Hz – 20 kHz ekseni, 0 ile −90 dB arası renk ölçeği, eksen etiketleri.

**Doğruluk:** Bilinen sentetik sinyallerle denenir. 440 Hz sinüste `f0_hz` hatası en fazla 1 Hz, bilinen seviyeli sinüste `peak_dbfs` hatası en fazla 0,1 dB, 1 saniyelik beyaz gürültüde `f0_hz` `null` ve `spectral_flatness` 0,9'un üstünde, 5 ms'lik doğrusal atakta `attack_ms` 3 – 5 arasında olmalıdır.

Ölçümler sesin gerçekçi veya güzel olduğunu kanıtlamaz. Bunu yalnızca dinleme gösterir.

## 8. Güvenlik modeli

**Tehdit:** Çalıştırılan JS bir yapay zekâdan gelir ve güvenilmez sayılır. Betik; dosya okumaya, sistemi kilitlemeye, belleği tüketmeye veya çıktı klasörünün dışına yazmaya çalışabilir.

### Başlangıç sınırları

Hepsi ayarlanabilir; komut satırı seçenekleri Bölüm 11'dedir. Ayarlar yalnızca sunucuyu başlatan kişi tarafından değiştirilir; betik veya araç çağrısı sınırları yükseltemez.

| Sınır | Değer | Not |
| --- | --- | --- |
| Betik süresi | 2 saniye | Yalnızca JS çalışması. 0,5 saniye sonra işçi süreç öldürülür |
| Betik belleği | 64 MB | |
| Ses süresi | 120 saniye | |
| Düğüm sayısı | 10.000 | Oluşturulurken ve çoğaltma sonrasında. Zarflar da sayılır. `layer` ve `scene` öğelerinin toplamı ayrıca bu sayının 10 katıyla sınırlıdır |
| Render süresi | 60 saniye | Aşağıya bakın. 2 saniye sonra işçi süreç öldürülür |
| Render belleği | 512 MB | Aşağıya bakın |
| JS yığını | 256 KB | rquickjs varsayılanı, açıkça ayarlanır |
| Kaynak kod boyutu | 256 KB | |

Render süresi sınırı gereklidir: 10.000 düğüm ve 120 saniyelik ses sınırların içindedir ama 57,6 milyar düğüm-örnek hesabı demektir ve betik süresi sınırı bunu durdurmaz. Süre aşımı hata döndürür, yarım ses döndürmez.

Render belleği sınırı da gereklidir: 10.000 adet 2 saniyelik `echo` yaklaşık 3,8 GB gecikme belleği ister. 64 MB'lık sınır yalnızca JS motorunun belleğini sayar. Gereken bellek ayrılmadan önce hesaplanır.

### Betik süresi nasıl kesin uygulanır?

`set_interrupt_handler` **tek başına kesin bir sınır değildir.** QuickJS kesmeyi aralıklı yoklar; uzun süren yerel çağrılar arasında denetim gecikir. 2026-12-24'te rquickjs 0.15.0 ile, 2 saniyelik sınırla yapılan denemede:

| Betik | Durma süresi |
| --- | --- |
| `while(true){}` | 2,0 saniye |
| `while(true){try{while(true){}}catch(e){}}` | 2,0 saniye |
| `/(a+)+$/.test("a".repeat(40)+"b")` | 2,0 saniye |
| `const a=new Array(1e6).fill(0); for(;;) a.fill(1)` | 27 saniye |
| `const a=new Array(5e5).fill("xy"); for(;;) a.join("")` | 35 saniye |
| `const s=JSON.stringify("x".repeat(1e7)); for(;;) JSON.parse(s)` | 38 saniye |
| `const s="x".repeat(3e7); for(;;) s.indexOf("xy")` | 40 saniyede durmadı |

`Float64Array` sıralama döngüsü de 40 saniyede durmadı. `TypedArrays` yerleşiği eklenmediği için bu yol kapalıdır.

Bir iş parçacığı dışarıdan güvenle öldürülemez, bir süreç öldürülebilir. Bu yüzden betik ve render bir **işçi süreçte** çalışır (ADR-009):

- `clockworkdsp`, kendisini gizli `worker` komutuyla ve argüman listesiyle başlatır. Ortam değişkenleri aktarılmaz.
- İşçinin stdin ve stdout'u ana süreçle arasındaki özel borulardır; MCP bağlantısını görmez.
- İşçi, betiğin ve render'ın başladığını bildirir. Ana süreç her aşama için ayrı süre tutar ve aşımda işçiyi öldürür.
- Ana süreç ölürse işçi kapanan stdin'den bunu anlar ve çıkar.
- Analiz ana süreçte yapılır.

Tablodaki betiklerin hepsi testte 3 saniyeden kısa sürede `script_timeout` döndürür.

### Betik ortamı

- JS'in dosya, ağ, süreç ve ortam değişkeni erişimi yoktur. Modül yükleyici kurulmaz.
- `Context::full` yerine yalnızca gereken yerleşikler `Context::custom` ile eklenir: `Eval`, `Promise`, `Json`, `MapSet`, `RegExpCompiler`, `RegExp`. `Eval` ve `Promise`, modül çalıştırmak için gereklidir. `Date`, `Performance`, `TypedArrays`, `Proxy` ve `WeakRef` eklenmez.
- `set_interrupt_handler` süre sınırını, `set_memory_limit` bellek sınırını, `set_max_stack_size` yığın sınırını uygular.
- **`set_memory_limit`, `rust-alloc` veya `allocator` özelliği açıkken etkisizdir.** Bu özellikler açılmaz. Sınırın gerçekten çalıştığı, belleği dolduran bir betikle test edilir; bir bağımlılık özelliği dolaylı olarak açarsa test bunu yakalar.
- Süre kesmesi yakalanamaz bir istisna üretir; `try/catch` ile sonsuz döngü sürdürülemez. Üst düzey `await` hiç çözülmezse beklenmez, `script_error` döner.
- Her render yeni bir `Runtime` ile başlar. Betikler arasında durum taşınmaz.
- Betik ve render, MCP olay döngüsünü bekletmez. Aynı anda en fazla 4 araç çağrısı çalışır, diğerleri sıra bekler.

**Çoğaltma bombası:** `a = layer(a, a)` satırını 40 kez yineleyen küçük bir betik bir trilyondan fazla düğüme açılır. Bu yüzden sınır, bellek ayrılmadan önce çoğaltma sırasında denetlenir.

### Dosyalar

- Yazma yalnızca çıktı klasörüne yapılır. Varsayılan `clockworkdsp-output/`, `--output-dir` ile değişir.
- Okuma yalnızca çıktı klasöründen ve `--input-dir` ile verilen klasörden yapılır.
- `..`, mutlak yol, sürücü harfi ve sembolik bağla kaçış reddedilir. Denetim metin karşılaştırmasıyla değil, çözümlenmiş gerçek yol üzerinden yapılır.
- Okunan WAV dosyasının başlığına güvenilmez; süre ve boyut sınırı ayırmadan önce uygulanır.

### Ayrı süreçler

- Kabuk üzerinden değil, argüman listesiyle başlatılır. Kullanıcı metni bir komut satırına yapıştırılmaz.
- Zaman aşımı vardır. Aşan süreç alt süreçleriyle birlikte sonlandırılır.
- Süreç çökerse yalnızca o blok hata verir.

## 9. Değişmez mühendislik kuralları

Aynı kurallar, ilgili crate'in dosyalarına dokunulduğunda yüklenen [.claude/rules/dsp.md](.claude/rules/dsp.md), [.claude/rules/script-security.md](.claude/rules/script-security.md) ve [.claude/rules/mcp.md](.claude/rules/mcp.md) içinde de durur. Model kuralları `script-security.md` içindedir. Birini değiştiren diğerini de günceller.

**DSP**

1. `process()` içinde bellek ayırma, kilit, dosya işlemi, log ve panic yoktur. İlk sürüm çevrimdışı çalışsa da bu kural gerçek zamanlı kullanımın yolunu açık tutar.
2. Aynı kod, tohum, sürüm ve platform birebir aynı sesi üretir. Rastgelelik yalnızca açık tohumla olur. Platformlar arası testlerde tolerans kullanılır.
3. Osilatörlerde aliasing önlenir, parametre değişimleri yumuşatılır, denormal sayılar temizlenir. Örnek başına hesaplanan `env` yumuşatılmaz; kullanıcının yazdığı eğri ve sıçrama korunur.
4. Çıkışta NaN/Inf kontrolü ve güvenli tepe sınırı vardır. Kullanıcının kulağına beklenmedik yüksek ses gitmez.

**Betik güvenliği**

5. Çalıştırılan kod güvenilmezdir. Dosya, ağ, süreç ve ortam değişkeni erişimi yoktur.
6. Zaman, bellek, yığın, süre ve düğüm sınırları her zaman etkindir.
7. Dosyalar yalnızca çıktı klasörüne yazılır. `..`, mutlak yol ve sembolik bağ kaçışları reddedilir.
8. Ayrı süreçler argüman listesiyle ve zaman aşımıyla başlatılır.

**MCP**

9. stdio modunda stdout yalnızca protokole aittir. Bütün loglar stderr'e gider. `println!` yasaktır.
10. Araç hataları sunucuyu düşürmez, açıklayıcı araç hatası olarak döner.

**Modeller**

11. Model kurulu değilse yalnızca o blok hata verir ve nasıl kurulacağını söyler. Motorun geri kalanı çalışır.
12. Model dosyaları repoya veya pakete konmaz. Kullanıcı kendisi indirir ve lisansı kendisi kabul eder.
13. Model çıktısı girdi, tohum ve model sürümünün özetiyle önbelleğe alınır.

Model çıktısı aynı tohumla bile donanıma göre değişebilir. Bu yüzden 2. kural model içeren seslerde önbellekteki ses için geçerlidir.

## 10. Hata yaklaşımı

Hatanın okuyucusu bir yapay zekâdır. İyi hata; neyin yanlış olduğunu, kabul edilen aralığı, verilen değeri ve satırı söyler.

> `impact.force 0 ile 1 arasında olmalı, 9 verildi (satır 3)`

Araç hatası biçimi:

```json
{
  "code": "invalid_parameter",
  "message": "osc.freq 10 ile 20000 arasında olmalı, 50000 verildi (satır 4)",
  "line": 4,
  "hint": "Daha tiz bir ses için shape değerini \"saw\" yapmayı deneyin."
}
```

`code` sabittir ve İngilizcedir; istemciler metne değil koda bakar. `line` ve `hint` isteğe bağlıdır. Eksik, bilinmeyen veya yanlış türde araç argümanlarını MCP kitaplığı araç çalışmadan reddeder; bu iletiler İngilizcedir ve kod taşımaz, ama sorunun ne olduğunu söyler.

| Kod | Durum |
| --- | --- |
| `script_error` | JS sözdizimi veya çalışma hatası |
| `script_timeout`, `script_memory`, `script_stack` | Betik sınırı aşıldı |
| `invalid_export` | `export default scene([...])` yok |
| `invalid_parameter` | Tür, sınır veya bilinmeyen parametre |
| `code_too_large` | Kaynak kod boyutu sınırı aşıldı |
| `duration_limit`, `node_limit`, `render_memory`, `render_timeout` | Ses veya render sınırı aşıldı |
| `render_not_found` | `render_id` bellekte yok |
| `path_not_allowed`, `file_exists`, `invalid_audio_file` | Dosya sorunları |
| `model_not_installed`, `model_failed`, `model_timeout` | Model sorunları (Faz 3 ve sonrası) |
| `io_error` | Dosya okuma veya yazma hatası |
| `internal_error` | Motor hatası. Ayrıntı stderr'e yazılır |

Rust tarafında kütüphane crate'leri türlü hata döndürür, `unwrap` ve `expect` yalnızca testlerde kullanılır. Beklenmeyen bir panic araç sınırında yakalanır ve `internal_error` olur.

## 11. Komut satırı ve bağımlılıklar

```text
clockworkdsp render <dosya.js> [--seed N] [--output-dir KLASÖR] [--name AD] [--overwrite]
clockworkdsp analyze <dosya.wav>
clockworkdsp mcp [--output-dir KLASÖR] [--input-dir KLASÖR]
```

- `render`, çıktı klasörüne `AD.wav` ve `AD.png` (spektrogram) yazar. `--name` verilmezse JS dosyasının uzantısız adı kullanılır. Dosya varsa `--overwrite` olmadan `file_exists` döner.
- `analyze` dosya yazmaz.
- `render` ve `mcp` sınır seçeneklerini de alır: `--max-script-seconds`, `--max-script-memory-mb`, `--max-audio-seconds`, `--max-nodes`, `--max-render-seconds`, `--max-render-memory-mb`, `--max-stack-kb`, `--max-code-kb`.
- Hata durumunda Bölüm 10'daki JSON stdout'a yazılır ve çıkış kodu 1 olur.

`render` ve `analyze`, MCP araçlarıyla aynı JSON'u stdout'a yazar. Komut satırında dosya yolunu kullanıcı kendisi verdiği için `render` ve `analyze` girdisi klasör sınırına tabi değildir; `render` çıktısı tabidir.

Kullanılan başlıca kütüphaneler. Kesin sürümler `Cargo.lock` dosyasındadır.

| İhtiyaç | Kütüphane | Not |
| --- | --- | --- |
| JS ortamı | `rquickjs` 0.15 (MIT) | ADR-002 |
| MCP | `rmcp` 3.17 (Apache-2.0) | Resmî Rust SDK |
| FFT, WAV, PNG, LUFS | `realfft` (MIT), `hound` (Apache-2.0), `png` (MIT veya Apache-2.0), `ebur128` (MIT) | `hound` 2023'ten beri güncellenmedi. Bozuk dosyada panic olasılığına karşı çağrı yalıtılır |
| Komut satırı | `clap` (MIT veya Apache-2.0) | |

Hız dönüşümü (`resample`) ve rastgele sayı üreteci `engine` içinde yazılıdır; bir bağımlılık güncellemesi sesi değiştiremez.

rquickjs bir C kütüphanesi derler, bu yüzden C derleyicisi gerekir. Belgesi `x86_64-pc-windows-msvc` hedefini QuickJS tarafında "experimental" sayar; Windows CI'da derleme ve testler geçti (2026-12-24).

## 12. Test stratejisi

| Tür | Neyi yakalar |
| --- | --- |
| Birim | Blok davranışı, parametre sınırları, ifade ayrıştırma |
| Ölçüm | Bilinen sentetik sinyallerde analiz doğruluğu (Bölüm 7) |
| Tekrarlanabilirlik | Aynı platformda iki render'ın bayt bayt eşitliği |
| Platformlar arası | Aynı sesin ölçümleri tolerans içinde |
| Gerçek zaman | `process()` içinde bellek ayrılmadığı, sayaçlı bir test ayırıcısıyla |
| Aliasing | 2093 Hz testere dişinde harmonik dışındaki en güçlü bileşen, temelden en az 50 dB aşağıda. Ölçülen: 2093 Hz'de −75,5 dB; 440 – 7001 Hz arasında bütün şekillerde en kötü −56,3 dB. Üçgen dalga daha yukarıda hedefin altında kalır: 12.346 Hz'de −47 dB, 19.999 Hz'de −38 dB |
| Güvenlik | Bölüm 8'deki süre betikleri, bellek ve yığın doldurma, 10.000 halkalı zincir, çoğaltma bombası, yol kaçışları, bozuk WAV |
| Protokol | Gerçek stdio oturumu; stdout'ta protokol dışı bayt olmadığı |
| Uçtan uca | `sounds/` içindeki her betiğin hatasız render edilmesi |
| Dinleme | İnsan yapar. Otomatik testler gerçekçiliği ölçmez |

Bayt bayt eşitlik platformlar arasında beklenmez, çünkü `sin` gibi işlevlerin sonucu platforma göre değişebilir.

## 13. Üçüncü taraf lisansları

**Bu bölümdeki her madde dağıtımdan önce asıl lisans metninden doğrulanacak.** Hukuki görüş değildir.

| Bileşen | Bilinen durum | Doğrulama |
| --- | --- | --- |
| Stable Audio 3 Small SFX (model) | Stability AI Community License. Ticari kullanım için kayıt ve yıllık 1 milyon dolar gelir sınırı var. Dağıtımda "Powered by Stability AI" ibaresi istenir. Çıktılarla rakip (temel üretken) model eğitilemez. İndirme, giriş ve onay ister. Komut dili İngilizce | Dağıtımdan önce asıl lisans metninden doğrulanacak |
| Stable Audio 3 (resmî kod), sa3.cpp | GitHub'da ikisi de MIT görünüyor. Kod lisansı model lisansını değiştirmez | Dağıtımdan önce asıl lisans metninden doğrulanacak |
| Piper | Arşivlenen eski depo (`rhasspy/piper`) MIT, geliştirilen `piper1-gpl` GPL-3.0. Ses dosyalarının lisansı ayrıca kontrol edilir | Dağıtımdan önce asıl lisans metninden doğrulanacak |
| Chatterbox Multilingual | MIT, Türkçe destekli. Belgesine göre ürettiği her sese duyulmayan bir filigran ekler | Dağıtımdan önce asıl lisans metninden doğrulanacak |
| Faust | Derleyici GPL, ama üretilen kod kullanılan kütüphanenin lisansına tabi. Her `.lib` ayrı kontrol edilir | Dağıtımdan önce asıl lisans metninden doğrulanacak |

ClockWorkDSP'nin kendi lisansı henüz seçilmedi ([PLAN.md](PLAN.md), açık kararlar).

## 14. Mimari kararlar (ADR)

Hepsinin durumu: **Kabul edildi**, 2026-12-24. Bir karar değişirse eski kayıt silinmez; "ADR-0XX ile değişti" diye işaretlenir ve yeni numarayla kayıt açılır. "Reddedilen" satırında yalnızca gerçekten değerlendirilen seçenekler; "Karşıt seçenek" satırında kararın doğrudan dışladığı yol yazar.

### ADR-001: Motor, analiz ve MCP sunucusu Rust

- **Gerekçe:** Hız, bellek güvenliği, tek çalıştırılabilir dosya.
- **Reddedilen:** C++ (bellek güvenliği geliştiriciye kalır), Python (örnek başına hesap yavaş, tek dosya dağıtımı zor).
- **Sonuç:** rquickjs nedeniyle derlemede C derleyicisi yine de gerekir.

### ADR-002: Yapay zekânın yazdığı dil JavaScript, rquickjs ile gömülü

- **Gerekçe:** Derleme beklenmez, yapay zekâlar dili iyi bilir, kısıtlı ortamda çalışır.
- **Reddedilen:** Rust (her denemede derleme beklenir), Faust (yapay zekâlar daha az tanır, sahne ve model çağrılarını anlatmaya uygun değil), yeni bir dil (öğretmek ve araçlarını yazmak gerekir).
- **Sonuç:** Betik sınırları ve ortamın kısıtlanması bizim sorumluluğumuzdur.

### ADR-003: JavaScript sesi yalnızca tarif eder, hesabı Rust yapar

- **Gerekçe:** JS bir ses grafiği kurar, örnek başına JS çağrısı yapılmaz. Hız ve tekrarlanabilirlik JS motoruna bağlı kalmaz.
- **Karşıt seçenek:** JS'in örnek üretmesi. Saniyede 48.000 çağrı gerektirir.
- **Sonuç:** Hazır blokların yetmediği yerde ADR-004 devreye girer.

### ADR-004: Hazır blokların yetmediği yer için expr() bloğu

- **Gerekçe:** Matematik ifadesi Rust tarafında derlenip örnek başına çalışır. "Her türlü ses" hedefi hazır bloklarla sınırlı kalmaz.
- **Karşıt seçenek:** Yalnızca hazır bloklar. Her yeni ses fikri için motor sürümü gerekir.
- **Sonuç:** İfade dili de güvenilmez girdidir ve sınırları vardır.

### ADR-005: Yapay zekâ modelleri isteğe bağlı ve ayrı süreçte çalışır

- **Gerekçe:** Model çökerse motor ayakta kalır, kurulum hafif olur, lisanslar ayrı durur.
- **Karşıt seçenek:** Modelleri programın içine bağlamak. Çökme, boyut ve lisans riskini ana programa taşır.
- **Sonuç:** "Tek çalıştırılabilir dosya" yalnızca çekirdek için geçerlidir; model kurulumu ayrıdır.

### ADR-006: foley() için Stable Audio 3 Small SFX

- **Gerekçe:** Kodla zor olan organik sesler ve doku katmanı için. Çekirdek değildir.
- **Karşıt seçenek:** Organik sesleri de yalnızca DSP ile üretmek.
- **Sonuç:** Model 44,1 kHz üretir, 48 kHz'e çevrilir. Komutlar İngilizce yazılır. Çalıştırma yolu (resmî Python veya sa3.cpp) Faz 3'te seçilir.

### ADR-007: Fiziksel enstrüman modelleri Faust'tan Rust koduna çevrilir

- **Gerekçe:** Faust yalnızca geliştirme aracıdır, kullanıcı kurmaz. Üretilen kod repoya konur.
- **Karşıt seçenek:** Faust'u kullanıcıya kurdurmak veya modelleri sıfırdan yazmak.
- **Sonuç:** Üretilen kodun DSP kurallarına uyduğu ve kullanılan `.lib` dosyalarının lisansı ayrıca denetlenir. Üretilen kod elle düzenlenmez.

### ADR-008: Geri bildirim önce sayısal, spektrogram ek

- **Gerekçe:** Her istemci sesi modele iletmez, modeller yalnız spektrogramdan enstrüman tanımada zayıf.
- **Karşıt seçenek:** Yalnızca ses veya yalnızca görsel döndürmek.
- **Sonuç:** Ölçümlerin doğruluğu motor kadar önemlidir ve kendi testleri vardır.

### ADR-009: Betik ve render ayrı bir işçi süreçte çalışır

- **Gerekçe:** rquickjs'in kesme mekanizması süre sınırını garanti etmiyor; ölçülen aşım 40 saniyeyi geçti (Bölüm 8). Süreç kesin olarak öldürülebilir. Yığın taşması veya bellek tükenmesi de sunucuyu düşürmez.
- **Reddedilen:** Aynı süreçte iş parçacığı (takılan betik durdurulamaz), yalnızca riskli yerleşikleri kaldırmak (`JSON.parse` ve metin işlemleri de yeterli).
- **Sonuç:** Her render yeni bir süreç başlatır ve sesi borudan kopyalar. 5 saniyelik basit bir ses, süreç başlatma ve analiz dahil 0,17 saniyede üretildi (release, 20 çekirdekli geliştirme makinesi). rquickjs programa gömülü kalır, ADR-002 değişmez.
