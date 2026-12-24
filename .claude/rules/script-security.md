---
paths:
  - "crates/script/**"
  - "crates/models/**"
---

# Betik güvenliği kuralları

Kaynak: ARCHITECTURE.md Bölüm 8 ve 9. Birini değiştirirsen diğerini de güncelle.

Çalıştırılan kodu güvenilmez say.

- JS'in dosya, ağ, süreç ve ortam değişkeni erişimi yok. Modül yükleyici kurulmaz. `Date` ve `Performance` eklenmez, `Math.random` render tohumuna bağlanır.
- Zaman, bellek ve yığın sınırı her zaman etkindir: `set_interrupt_handler`, `set_memory_limit`, `set_max_stack_size`.
- `set_interrupt_handler` tek başına kesin süre sınırı değildir; uzun yerel çağrılarda (`JSON.parse`, `indexOf`, `fill`) onlarca saniye gecikebilir. Süre betikleri ARCHITECTURE.md Bölüm 8'dedir ve hepsi en geç 3 saniyede durmalıdır.
- `set_memory_limit`, rquickjs'in `rust-alloc` veya `allocator` özelliği açıkken etkisizdir. Bu özellikleri açma. Sınırın çalıştığını belleği dolduran bir betikle test et.
- Başlangıç sınırları: 2 saniye betik süresi, 64 MB bellek, 120 saniye ses, 10.000 düğüm. Hepsi ayarlanabilir, ama betik veya araç çağrısı tarafından yükseltilemez.
- Düğüm sınırı, nesneler oluşturulurken ve paylaşılan sinyaller çoğaltılırken, bellek ayrılmadan önce denetlenir. Grafik işlemleri özyineleme kullanmaz.
- Sınır dışı değer sessizce kırpılmaz. Hata; parametreyi, kabul edilen aralığı, verilen değeri ve satırı söyler. Örnek: `impact.force 0 ile 1 arasında olmalı, 9 verildi (satır 3)`.
- Dosyalar yalnızca çıktı klasörüne yazılır. `..`, mutlak yol ve sembolik bağ kaçışları reddedilir. `script` crate'i dosyaya hiç dokunmaz.
- Ayrı süreçler kabuk üzerinden değil, argüman listesiyle başlatılır ve zaman aşımı vardır. `script` crate'i süreç başlatmaz.
- Her sınır için onu aşmaya çalışan bir test bulunur.

## Modeller

- Model kurulu değilse yalnızca o blok hata verir ve nasıl kurulacağını söyler. Motorun geri kalanı çalışır.
- Model dosyaları repoya veya pakete konmaz. Kullanıcı kendisi indirir ve lisansı kendisi kabul eder.
- Model çıktısı girdi, tohum ve model sürümünün özetiyle önbelleğe alınır.
