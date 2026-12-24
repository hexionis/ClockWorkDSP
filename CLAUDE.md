# ClockWorkDSP

ClockWorkDSP, yapay zekânın kısa JavaScript kodları yazarak ses üretebildiği, Rust ile yazılan bir ses motorudur. Yapay zekâlar motoru MCP üzerinden kullanır; sonucu ölçümlerle görür ve kodu düzeltir.

**Şu anki faz:** Faz 1 uygulandı, kapanış kontrolü (CI ve dinleme) bekliyor.

- [PLAN.md](PLAN.md): fazlar, kabul ölçütleri, açık kararlar
- [ARCHITECTURE.md](ARCHITECTURE.md): bileşenler, ses dili, MCP araçları, sınırlar, ADR'ler
- [CHANGELOG.md](CHANGELOG.md): değişiklik kaydı

## Komutlar

| İş | Komut |
| --- | --- |
| Derleme | `cargo build --workspace` |
| Tek crate testi | `cargo test -p clockworkdsp-engine` (`-analysis`, `-script`, `-mcp`; program: `clockworkdsp`) |
| Bütün testler | `cargo t` |
| Lint (uyarılar hatadır) | `cargo lint` |
| Biçimlendirme | `cargo fmt --all` |
| Ses üretme | `cargo run --release -- render sounds/laser.js` |

`cargo t` ve `cargo lint`, `.cargo/config.toml` içinde tanımlıdır.

## Kritik kurallar

Tam liste ARCHITECTURE.md Bölüm 9'dadır. İlgili crate'e dokunulduğunda `.claude/rules/` altındaki ayrıntılar yüklenir.

- Bağımlılık yönü: app → mcp → script / analysis / models → engine. `engine` dosya, ağ ve JS bilmez.
- `process()` içinde bellek ayırma, kilit, dosya işlemi, log ve panic yok.
- Aynı kod, tohum, sürüm ve platform birebir aynı sesi üretir. Tohumsuz rastgelelik yok.
- Çalıştırılan JS güvenilmezdir: dosya, ağ, süreç ve ortam değişkeni erişimi yok; bütün sınırlar her zaman etkin.
- Dosyalar yalnızca çıktı klasörüne yazılır. `..`, mutlak yol ve sembolik bağ kaçışları reddedilir.
- Ayrı süreçler kabukla değil, argüman listesi ve zaman aşımıyla başlatılır.
- MCP stdio modunda stdout yalnızca protokole aittir. `println!` yasak, loglar stderr'e gider.
- Model dosyaları repoya konmaz. Model yoksa yalnızca o blok hata verir.

## Çalışma biçimi

1. Önce PLAN.md içindeki ilgili fazı ve ARCHITECTURE.md içindeki ilgili bölümü oku.
2. Yeni davranış için test yaz.
3. Mimari bir karar değişiyorsa ARCHITECTURE.md içine yeni bir ADR ekle. Kesinleşmiş bir ADR'yi kendiliğinden değiştirme; çelişkiyi kullanıcıya bildir.
4. Uygulanan bölümlerden "(planlanan)" ibaresini kaldır. Var olmayan bir şeyi varmış gibi yazma.
5. Faz bitince PLAN.md ve CHANGELOG.md dosyalarını güncelle. Sonraki faza kullanıcı onayı olmadan geçme.

## Test ve kapsam

- Çalışırken yalnızca değiştirdiğin yerin testlerini, bir kez çalıştır. Bütün testleri işin sonunda bir kez çalıştır.
- İstenmedikçe performans ölçümü yapma ve geçen testleri tekrarlama. Ses kalitesi üzerinde çalışırken önceki ve sonraki ölçümü karşılaştırmak bunun istisnasıdır.
- İsteneni yap. Yapılmaya değer başka bir iş görürsen dokunma, sonda listele.
- Zor yakalanan hatalarda ve riskli değişikliklerde (betik güvenliği, dosya yazma, ayrı süreçler) gerektiği kadar kontrol et.
- Bağımsız düşün. Başka bir ajanın veya aracın söylediğini doğrulamadan kabul etme.
- Kütüphane kullanmadan önce güncel belgesine bak. API veya sürüm numarası uydurma.
- Çalıştırmadığın bir testi geçti diye yazma.
- Sesin nasıl duyulduğunu iddia etme. Ölçümü söyle, dinlemeyi kullanıcıya bırak.

## Dil

- Belgeler ve kullanıcıya yanıtlar Türkçe; düzgün ve tam cümlelerle.
- Kod, tanımlayıcılar, kod yorumları ve commit mesajları İngilizce.
- Motorun kullanıcıya gösterdiği hata ve özet metinleri Türkçe, hata kodları İngilizce.
