# ClockWorkDSP planı

Tasarımın ayrıntıları [ARCHITECTURE.md](ARCHITECTURE.md), çalışma kuralları [CLAUDE.md](CLAUDE.md) içindedir.

## Şu an neredeyiz

- **Faz 0 tamamlandı.**
- **Faz 1 uygulandı, henüz kapanmadı.** Bağımsız inceleme yapıldı, bulguları düzeltildi. Kalan: macOS CI sonucu ve lazer sesinin dinlenmesi.
- Faz 2'ye geçmek için kullanıcının onayı gerekir.

## Bu plan nasıl okunur?

- Çıktılar sonucu anlatır, yolu uygulayan seçer.
- **[İnsan]** işaretli ölçütleri Claude tek başına karşılayamaz. Diğerleri komut çalıştırılarak kontrol edilir.
- Bir faz, bütün kabul ölçütleri kanıtla karşılanınca biter. Kapanışı kullanıcı `/finish-phase` ile başlatır.
- Fazlar için takvim verilmez.

## Faz 0: Başlangıç

**Amaç:** Repoyu ilk kez gören bir Rust geliştiricisi soru sormadan Faz 1'e başlayabilsin.

**Çıktılar**

- [x] CLAUDE.md, PLAN.md, ARCHITECTURE.md, CHANGELOG.md ve .gitignore
- [x] `.cargo/config.toml` kısa komutları
- [x] `.claude/` izinleri, biçimlendirme hook'u, üç kural dosyası ve üç skill
- [x] `.github/` CI, dependabot ve şablonlar

**Kabul ölçütleri**

- [x] JSON, TOML ve YAML dosyaları hatasız ayrıştırılıyor.
- [x] Hook, Rust olmayan dosyada ve Cargo.toml yokken sessizce geçiyor.
- [x] Belgelerdeki adlar, sınırlar ve bağlantılar tutarlı.

**Sınırlar:** Rust kodu, Cargo.toml ve crate oluşturulmaz.

**Riskler:** CI iş akışı GitHub üzerinde ilk push'a kadar denenmemiş olur.

## Faz 1: Uçtan uca ince dilim

**Amaç:** Yapay zekâ basit bir sesi MCP üzerinden üretsin, ölçsün, düzeltsin ve değişikliği sayılarla doğrulasın.

**Çıktılar**

- [x] Cargo workspace (edition 2024) ve sabit sürümlü `rust-toolchain.toml`. `Cargo.lock` repoda.
- [x] `engine`, `analysis`, `script`, `mcp` ve `app` crate'leri; bağımlılık yönü ARCHITECTURE.md Bölüm 3'teki gibi. `models` Faz 3'te oluşturulur.
- [x] Bloklar: osilatör, gürültü, zarf, filtre, kazanç, karıştırma, basit yankı (ARCHITECTURE.md Bölüm 5.3).
- [x] Bölüm 8'deki bütün sınırlarla çalışan JS ortamı ve satır numaralı hatalar.
- [x] 48 kHz WAV çıktısı, Bölüm 7'deki ölçümler ve spektrogram.
- [x] Beş MCP aracı: `list_blocks`, `render_sound`, `analyze_sound`, `compare_sounds`, `export_sound`.
- [x] `clockworkdsp` programının `render`, `analyze` ve `mcp` alt komutları.
- [x] `sounds/` içinde en az bir lazer sesi.
- [x] Ses dilinin genel kuralları ve blok tablosu kesinleşti, "Faz 1'de kesinleşecek" işareti kaldırıldı.
- [x] `.github/dependabot.yml` dosyasına `cargo` eklendi.
- [x] CLAUDE.md içindeki "Faz 1'e kadar çalışmaz" notu kaldırıldı.

**Kabul ölçütleri**

- [ ] `cargo fmt --all --check`, `cargo lint` ve `cargo t` hatasız biter; CI üç işletim sisteminde yeşildir. (CI'da Ubuntu ve Windows geçti, macOS bekleniyor.)
- [x] Claude Code, MCP üzerinden bir lazer sesi üretir, ölçümü okur, kodu değiştirir ve ölçülen değişikliği `compare_sounds` ile doğrular. Sunucu şöyle eklenebilir: `claude mcp add clockworkdsp -- <mutlak yol>/target/release/clockworkdsp mcp --output-dir <mutlak yol>/clockworkdsp-output`
- [x] Sonsuz döngülü JS ve ARCHITECTURE.md Bölüm 8'deki süre tablosunun bütün betikleri en geç 3 saniyede `script_timeout` ile, belleği dolduran JS `script_memory` ile durur. Sonrasında aynı sunucu normal bir render yapar.
- [x] Aynı kod ve tohumla iki render'ın WAV dosyaları bayt bayt aynıdır. Farklı tohum, gürültü içeren seste farklı dosya verir.
- [x] Yol kaçışı denemeleri (`..`, mutlak yol, sembolik bağ) `path_not_allowed` döndürür ve dışarıya dosya yazılmaz.
- [x] stdio oturumunda stdout yalnızca geçerli protokol iletileri içerir.
- [x] Aşağıdaki hız betiği sıradan bir dizüstünde release derlemesiyle 1 saniyeden kısa sürede render edilir. (Ölçülen: 0,17 saniye.)
- [ ] **[İnsan]** Lazer sesi dinlenir; tıklama, çatlama veya beklenmedik yükseklik olmadığı onaylanır.

Hız betiği (5 saniyelik basit ses):

```js
const tone = osc({ shape: "saw", freq: 220, duration: 5 })
const air = noise({ color: "pink", duration: 5 }).gain(0.2)

export default scene([
  at(0, layer(tone, air).filter({ type: "lowpass", freq: 2000 }).gain(0.5)),
])
```

**Sınırlar:** `expr()`, fiziksel modeller, yapay zekâ modelleri, stereo ve gerçek zamanlı çalma yok. 1 saniye hedefi bir başlangıçtır, ilk ölçümden sonra gözden geçirilir.

**Riskler**

- rquickjs'in Windows MSVC desteği deneysel sayılıyor. Windows CI'yı ilk JS satırıyla birlikte denemek sorunu erken gösterir.
- rquickjs'in kesme mekanizması süre sınırını tek başına garanti etmiyor; ölçülen aşım 40 saniyeyi geçti (ARCHITECTURE.md Bölüm 8).
- Bazı MCP istemcilerinin kendi istek zaman aşımı 60 saniyelik render sınırından kısa olabilir. O durumda kullanıcı `render_timeout` yerine istemcinin hatasını görür.
- Bellek sınırı, bir bağımlılık `rust-alloc` veya `allocator` özelliğini açarsa sessizce etkisizleşir. Test bunu yakalamalıdır.
- Hızlı perde kaymalarında temel frekans ölçümü yanılabilir. `f0_track` sentetik bir kaymayla sınanmalıdır.

## Faz 2: Efektler

**Amaç:** Yalnızca DSP ile tanınabilir ses efektleri üretmek.

**Çıktılar**

- [ ] Modal rezonatör, granüler, darbe, rüzgâr, sıvı ve motor modelleri.
- [ ] `expr()` bloğu (ARCHITECTURE.md Bölüm 5.4).
- [ ] `sounds/` içinde on test sesi: cam kırılması, yağmur, ahşap kapı gıcırtısı, lazer, metal darbe, rüzgâr, araba motoru, çakılda ayak sesi, bildirim sesi, patlama.
- [ ] Her sesin hedef ölçümleri ve son ölçümleri kayıtlı.

**Kabul ölçütleri**

- [ ] On ses de hatasız render edilir; `render` raporunda `non_finite_samples` ve `output_gain_db` 0'dır, yani tepe sınırı devreye girmemiştir.
- [ ] Bozuk, çok uzun veya çok derin `expr()` girdileri açık hata verir, motor çökmez.
- [ ] Yeni blokların tamamı [new-block](.claude/skills/new-block/SKILL.md) ölçütlerini karşılar.
- [ ] **[İnsan]** Ne olduğu söylenmeden dinleyen biri en az 8 sesi tanır.

**Sınırlar:** Yapay zekâ modeli kullanılmaz. Ölçümler sesin gerçekçi olduğunu kanıtlamaz.

**Riskler:** Yağmur, gıcırtı ve ayak sesi gibi dokular saf DSP ile inandırıcı olmayabilir. Bunlar Faz 3'te yeniden ele alınır.

## Faz 3: foley()

**Amaç:** Kodla zor olan organik sesleri isteğe bağlı bir modelle üretmek.

**Çıktılar**

- [ ] Resmî Python yolu ile topluluk yapımı sa3.cpp karşılaştırması: lisans, bakım durumu, tohum desteği, işlemci hızı. Sonuç bir ADR olur.
- [ ] `models` crate'i: ayrı süreç yönetimi, zaman aşımı, önbellek.
- [ ] Stable Audio 3 Small SFX ile çalışan `foley()` ve 44,1 kHz'den 48 kHz'e dönüşüm.
- [ ] Modeli kullanıcının nasıl kuracağını ve lisansı nasıl kabul edeceğini anlatan belge.

**Kabul ölçütleri**

- [ ] Model kuruluyken `foley()` ses üretir; aynı istek ikinci kez önbellekten gelir.
- [ ] Model yokken `foley()` `model_not_installed` ve kurulum yolunu döndürür, diğer bloklar çalışır.
- [ ] Süreç öldürüldüğünde veya zaman aşımına uğradığında sunucu ayakta kalır.
- [ ] Faz 2'de zayıf kalan sesler DSP ve foley katmanıyla yeniden denenir, önceki ve sonraki ölçümler yazılır.
- [ ] **[İnsan]** Lisansın kabulü ve model indirme. Yeniden denenen sesler dinlenir.

**Sınırlar:** Model dosyası repoya veya pakete konmaz. Model çekirdek için zorunlu olmaz.

**Riskler:** Lisans koşulları veya gelir sınırı kullanıcıların bir kısmını dışarıda bırakabilir. Topluluk projesinin bakımı kesilebilir. İşlemcide üretim yavaş olabilir.

## Faz 4: Enstrümanlar

**Amaç:** Notayla çalınan, tanınabilir fiziksel enstrüman modelleri.

**Çıktılar**

- [ ] Perde hatası için kabul sınırı, **fazın başında ve uygulamadan önce** bu dosyaya yazıldı.
- [ ] Nota yazımı (`"A4:1 C5:1 E5:2"`) ve süre biriminin tanımı, artikülasyon.
- [ ] Gitar, keman, flüt, klarnet, bakır nefesli, marimba ve çan.
- [ ] `tools/faust/` içinde `.dsp` kaynakları ve Rust'a çevirme betiği. Üretilen kod repoda.
- [ ] Kullanılan her Faust `.lib` dosyasının lisans kaydı.

**Kabul ölçütleri**

- [ ] Her enstrümanın perde hatası çalma aralığı boyunca ölçülür ve belirlenen sınırın altındadır.
- [ ] Faust kurulu olmayan bir makinede proje derlenir.
- [ ] Üretilen kod DSP kurallarını ve testlerini geçer.
- [ ] **[İnsan]** Gerçekçilik dinleme testiyle değerlendirilir. Yetersiz kalanlar için sinir ağı seçenekleri araştırılır.

**Sınırlar:** Kullanıcı Faust kurmaz. Kendi modelimiz eğitilmez.

**Riskler:** Keman ve bakır nefesliler fiziksel modelle inandırıcı olmayabilir. Üretilen kod kurallara uymayabilir.

## Faz 5: Türkçe konuşma

**Amaç:** `speak()` ile anlaşılır Türkçe konuşma.

**Çıktılar**

- [ ] Chatterbox ve Piper karşılaştırması: kalite, hız, donanım, lisans. Sonuç bir ADR olur.
- [ ] Seçilen modelle çalışan `speak()` ve desteklenen `mood` değerlerinin listesi.
- [ ] 20 cümlelik Türkçe test kümesi: ğ, ı, ö, ş, ü, sayılar ve soru vurgusu dahil.

**Kabul ölçütleri**

- [ ] 20 cümle hatasız render edilir. Model yokken açık hata döner.
- [ ] **[İnsan]** 20 Türkçe cümle doğru anlaşılır. ğ, ı, ö, ş, ü, sayılar ve soru vurgusu ayrıca denenir.

**Sınırlar:** Ses klonlama kapsam dışıdır; `speak()` başvuru sesi kabul etmez.

**Riskler:** Piper'ın bakımı süren sürümü GPL-3.0'dır. Chatterbox filigran ekler ve başvuru sesiyle klonlama yapabilir; yalnızca yerleşik sesle kullanılması gerekir. İkisinde de `mood` için doğrudan bir karşılık olmayabilir.

## Faz 6: Şarkı (araştırma)

**Amaç:** `sing()` yapılabilir mi, karar vermek.

**Çıktılar**

- [ ] Söz ve nota ile çalışan açık modellerin incelemesi: dil, lisans, donanım, kalite.
- [ ] Yap, ertele veya vazgeç kararını veren kısa bir rapor.

**Kabul ölçütleri**

- [ ] Rapor her aday için kaynak bağlantısı ve denenip denenmediği bilgisini içerir.
- [ ] **[İnsan]** Karar kullanıcı tarafından onaylanır.

**Sınırlar:** Ürün kodu yazılmaz, model eğitilmez.

**Riskler:** Türkçe destekli hazır model bulunamadı. Projenin en büyük belirsizliği budur.

## Faz 7: Yayın

**Amaç:** Başkalarının kurup kullanabileceği bir sürüm.

**Çıktılar**

- [ ] Windows, macOS ve Linux paketleri.
- [ ] Kullanım belgesi ve örnek ses kitaplığı.
- [ ] Gerçek zamanlı çalma ve WebAssembly için değerlendirme raporu.
- [ ] Projenin lisansı ve üçüncü taraf bildirimleri.

**Kabul ölçütleri**

- [ ] Paketler üç işletim sisteminin temiz CI makinelerinde açılır, bir ses render eder ve MCP oturumu başlatır.
- [ ] Üçüncü taraf lisanslarının her biri asıl metinden doğrulanmış ve tarihiyle yazılmıştır.
- [ ] **[İnsan]** Projeyi bilmeyen biri yalnızca belgeyle kurup ilk sesini üretir.
- [ ] **[İnsan]** Yayın onayı verilir.

**Sınırlar:** Web sitesi ve VST/AU eklentisi yok. Model dosyaları pakete girmez.

**Riskler:** İşletim sistemlerinin imzalama gereksinimleri. Lisans seçilmeden dağıtım yapılamaz.

## Açık kararlar

| Karar | En geç | Şimdilik geçerli olan |
| --- | --- | --- |
| Projenin lisansı | Faz 7, dışarıdan katkı kabul edilmeden önce | Lisans yok. Repo herkese açık olsa da kimseye kullanım izni verilmiş sayılmaz |
| `reverb()` hangi fazda yapılacak? Hedef taslakta var, fazlarda yok | Faz 2 başı | Faz 1'deki "basit yankı", geri beslemeli gecikme (`echo`) olarak yorumlandı |
| Render süresi (60 saniye) ve belleği (512 MB) sınırları uygun mu? | Faz 2 sonu | Bu değerler, ayarlanabilir. İlk ölçüm: 118 saniyelik, 100 sesli sahne 4,6 saniye |
| Stereo yol ve `pan` | Faz 3 başı | Mono. Stable Audio 3 stereo ürettiği için o fazda gerekir |
| Hata ve özet metinlerinin dili | Faz 7 | Türkçe metin, İngilizce sabit hata kodu |
| Model önbelleğinin yeri ve boyutu | Faz 3 | Yok |

## Riskler

| Risk | Etki | Karşılık |
| --- | --- | --- |
| Türkçe şarkı için hazır model yok | Faz 6 iptal olabilir | Araştırma fazı ve açık vazgeçme seçeneği |
| Saf DSP organik seslerde yetersiz kalır | Faz 2 kabulü zorlaşır | 10 sesten 8'i yeterli, Faz 3'te foley katmanı |
| Güvenilmez betik sınırları aşar | Sistem kilitlenir veya dosya sızar | ARCHITECTURE.md Bölüm 8, güvenlik testleri |
| İyi ölçüm kötü sesi gizler | Yapay zekâ yanlış hedefe ilerler | Dinleme ölçütleri insana ayrıldı |
| Model lisansları değişir veya kısıtlar | Dağıtım gecikir | Modeller isteğe bağlı ve ayrı süreçte, dağıtımdan önce doğrulama |
| rquickjs veya rmcp uyumsuz değişiklik yapar | Bakım yükü | `Cargo.lock` repoda, güncellemeler dependabot ile tek tek |
