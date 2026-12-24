---
paths:
  - "crates/mcp/**"
  - "crates/app/**"
---

# MCP kuralları

Kaynak: ARCHITECTURE.md Bölüm 6, 8, 9 ve 10. Birini değiştirirsen diğerini de güncelle.

- stdio modunda stdout yalnızca protokole aittir. Bütün loglar stderr'e gider. `println!`, `print!` ve `dbg!` yasaktır. `render` ve `analyze` komutları JSON sonucunu stdout'a açık bir yazıcıyla yazar.
- Araç hataları sunucuyu düşürmez. Sabit bir İngilizce `code` ve yapay zekânın kendini düzeltebileceği açık bir Türkçe `message` taşıyan araç hatası olarak döner.
- Araçlar: `list_blocks`, `render_sound`, `analyze_sound`, `compare_sounds`, `export_sound`. Ad veya alan değiştirmek ARCHITECTURE.md Bölüm 6'yı da değiştirir.
- Render işlem hattı protokolden bağımsız modülde kalır. Komut satırı da aynı hattı kullanır.
- Uzun süren render, protokol iletilerini bekletmez.
- Dosyalar yalnızca çıktı klasörüne yazılır, yalnızca izin verilen klasörlerden okunur. `..`, mutlak yol ve sembolik bağ kaçışları çözümlenmiş gerçek yol üzerinden reddedilir.
- Ayrı süreçler kabuk üzerinden değil, argüman listesiyle ve zaman aşımıyla başlatılır. Çocuk süreç sunucunun stdin ve stdout'unu miras almaz.
- `list_blocks` yalnızca gerçekten çalışan blokları listeler.
- Araç davranışı gerçek bir stdio oturumuyla test edilir.
