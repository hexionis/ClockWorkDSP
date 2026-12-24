---
name: new-block
description: Yeni bir DSP bloğu eklerken veya var olan bir bloğun parametrelerini değiştirirken kullan. Bloğun ne zaman bitmiş sayılacağını tanımlar.
---

# Yeni DSP bloğu

Bu skill Faz 1'de `engine`, `script` ve `mcp` crate'leri oluştuktan sonra kullanılabilir.

Bir blok aşağıdakilerin hepsi doğru olduğunda bitmiştir. Uygulama yolu ve sırası serbesttir.

**Parametreler**

- Her parametrenin adı kısa ve İngilizce, birimi belgeli, varsayılanı makul, sınırı tanımlıdır.
- Sınır dışı, yanlış türde ve bilinmeyen parametreler; aralığı, verilen değeri ve satırı söyleyen bir hata verir.

**Ses**

- `.claude/rules/dsp.md` kurallarına uyar.
- Varsayılan değerlerle duyulabilir bir ses üretir. Parametrelerin en küçük ve en büyük değerlerinde NaN/Inf üretmez.

**Testler**

- Bloğun asıl işini ölçen en az bir test var (ör. filtre gerçekten zayıflatıyor, osilatör doğru frekansta).
- Parametre sınırları ve aynı tohumla birebir aynı çıktı test ediliyor.
- `process()` içinde bellek ayrılmadığı test ediliyor.

**Erişim**

- Blok JS API'sinden kullanılabiliyor.
- `list_blocks` çıktısında açıklaması, parametreleri ve kısa örneğiyle görünüyor. Bu bilgi doğrulamada kullanılan sınırlarla aynı kaynaktan geliyor.
- `list_blocks` içindeki örnek gerçekten render ediliyor ve bir testle korunuyor.
- ARCHITECTURE.md içindeki blok tablosu güncel.

Sonunda hangi maddelerin nasıl doğrulandığını yaz. Sesin nasıl duyulduğunu iddia etme, dinlemeyi kullanıcıya bırak.
