# Değişiklik günlüğü

Bu projedeki önemli değişiklikler bu dosyada tutulur. Biçim [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/) temel alınarak Türkçe başlıklarla yazılır. Sürümler [Anlamsal Sürümleme](https://semver.org/lang/tr/) kurallarına uyar.

Kullanılan başlıklar: Eklendi, Değişti, Kullanımdan kalkacak, Kaldırıldı, Düzeltildi, Güvenlik.

## [Yayımlanmadı]

### Eklendi

- Faz 1: ses motoru. Aliasing önlenmiş osilatör, üç renk gürültü, zarf, filtre, kazanç, karıştırma ve yankı; aynı tohumla bayt bayt aynı WAV çıktısı.
- Faz 1: kısıtlı JavaScript ortamı, satır numaralı Türkçe hatalar ve betiği kesin olarak durdurabilen işçi süreç (ADR-009).
- Faz 1: ölçümler, Türkçe özet, ses karşılaştırması ve spektrogram.
- Faz 1: beş araçlı MCP sunucusu ve `clockworkdsp` programının `render`, `analyze`, `mcp` komutları.
- Faz 1: `sounds/laser.js`.
- CI'da `cargo-deny` ile bilinen güvenlik açıklarına karşı bağımlılık taraması.
- Faz 0: proje belgeleri (CLAUDE.md, PLAN.md, ARCHITECTURE.md) ve sekiz mimari karar kaydı.
- Faz 0: `cargo lint` ve `cargo t` kısa komutları.
- Faz 0: Claude Code izinleri, Rust biçimlendirme hook'u, kural dosyaları ve `new-block`, `sound-test`, `finish-phase` skill'leri.
- Faz 0: üç işletim sisteminde çalışacak CI iş akışı, dependabot ayarı, PR ve issue şablonları.
