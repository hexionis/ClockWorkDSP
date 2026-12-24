---
name: sound-test
description: Bir sesi ölçümlerle hedefe yaklaştırırken kullan. Ses kalitesini iyileştirme, bir sesi hedefe benzetme veya "bu ses daha çok şöyle olsun" isteklerinde geçerlidir.
---

# Ses iyileştirme döngüsü

Bu skill Faz 1'de render ve ölçüm çalışır hâle geldikten sonra kullanılabilir. Ölçüm için `render_sound`, `compare_sounds`, `export_sound` araçları veya `clockworkdsp render` kullanılır.

1. **Hedefi sayılarla yaz.** İstenen sesi ölçülebilir özelliklere çevir (ör. atak 5 ms altında, spektral merkez 2–4 kHz, süre 0,3–0,5 saniye). Hedef kullanıcının isteğinden çıkarılamıyorsa seçtiğin değerleri varsayım olarak belirt.
2. **Mevcut sesi ölç.** Bu değerler karşılaştırmanın başlangıcıdır.
3. **Hedeften en çok sapan özelliği düzelt.** Her denemede tek bir şeyi hedefle ki etkisi anlaşılsın.
4. **Aynı tohumla yeniden ölç.** Değişikliği yalnızca ölçüm iyileştiyse ve ilgili testler geçiyorsa tut. Yoksa geri al.
5. **Yeni sürümü ayrı klasöre yaz** (ör. `laser/v1`, `laser/v2`). Eskisinin üzerine yazma; ikisi karşılaştırılabilsin.

**Dur:** Hedefe ulaşınca veya üst üste iki deneme iyileştirme getirmeyince.

**Sonunda göster:** Her hedef özellik için önceki ve sonraki değer, tutulan ve geri alınan değişiklikler, iki sürümün dosya yolları.

Ölçümün iyileşmesi sesin daha iyi duyulduğunu kanıtlamaz. Bunu iddia etme, dinlemeyi kullanıcıya bırak.
