---
paths:
  - "crates/engine/**"
---

# DSP kuralları

Kaynak: ARCHITECTURE.md Bölüm 9. Birini değiştirirsen diğerini de güncelle.

- `process()` içinde bellek ayırma, kilit, dosya işlemi, log ve panic yok. Bellek `prepare()` içinde ayrılır. İlk sürüm çevrimdışı çalışsa da bu kural gerçek zamanlı kullanımın yolunu açık tutar.
- Panic yasağı dolaylı yolları da kapsar: sınır dışı indeks, `unwrap`, `expect`, tamsayı taşması ve sıfıra bölme.
- Aynı kod, tohum, sürüm ve platform birebir aynı sesi üretir. Rastgelelik yalnızca açık tohumla olur. `HashMap` dolaşma sırası, sistem saati ve iş parçacığı zamanlaması sonucu etkileyemez.
- Platformlar arası testlerde bayt eşitliği değil tolerans kullanılır.
- İç biçim 48 kHz ve 32 bit float. Faz hesapları 64 bit.
- Osilatörlerde aliasing önlenir, parametre değişimleri yumuşatılır (örnek başına hesaplanan `env` hariç; kullanıcının yazdığı eğri ve sıçrama korunur), denormal sayılar temizlenir.
- Çıkışta NaN/Inf kontrolü ve −1 dBFS güvenli tepe sınırı vardır. Kullanıcının kulağına beklenmedik yüksek ses gitmez.
- `engine` dosya, ağ, JS ve model bilmez. Başka bir proje crate'ine bağlı olamaz.
