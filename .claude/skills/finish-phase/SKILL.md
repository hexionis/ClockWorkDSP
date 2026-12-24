---
name: finish-phase
description: Bir fazı kanıtla kapatır. Kabul ölçütlerini kontrol eder, bağımsız inceleme yaptırır, belgeleri günceller.
argument-hint: "[faz numarası]"
disable-model-invocation: true
---

# Fazı kapat

Faz: $ARGUMENTS (boşsa PLAN.md içindeki "Şu an neredeyiz" bölümünde süren faz).

**1. Kabul ölçütleri.** PLAN.md içindeki her ölçüt için onu gerçekten sınayan komutu çalıştır ve sonucunu kaydet. Kanıtı olmayan ölçüt işaretlenmez. **[İnsan]** işaretli ölçütleri kendin geçti sayma; kullanıcının ne yapması gerektiğini yaz.

**2. Bağımsız inceleme.** İşi görmemiş yeni bir alt ajana fazın değişikliklerini, PLAN.md ve ARCHITECTURE.md dosyalarını ver. Titiz bir Rust ve DSP uzmanı gözüyle hataları, belgeyle çelişkileri ve eksik testleri aramasını iste. Bulguları kendin değerlendir, haklı olanları düzelt, katılmadıklarını gerekçesiyle not et. En fazla iki tur.

**3. Belgeler.** PLAN.md işaretlerini ve "Şu an neredeyiz" bölümünü, CHANGELOG.md dosyasını, CLAUDE.md içindeki faz bilgisini güncelle. ARCHITECTURE.md içinde uygulanan bölümlerden "(planlanan)" ibaresini kaldır.

**4. Rapor.** Şunları yaz:

- Her ölçütün sonucu ve kanıtı, başarısız olanlar dahil
- Hâlâ zayıf veya doğrulanmamış olanlar
- Kullanıcının dinlemesi veya karar vermesi gerekenler

Karşılanmayan bir ölçüt varsa faz kapanmaz. Sonraki faza kullanıcı onayı olmadan geçme.
