//! Turkish sentences for people and models. At most five each.

use crate::Analysis;

const MAX_SENTENCES: usize = 5;

/// Formats a number with a decimal comma.
fn number(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}

fn join(mut sentences: Vec<String>) -> String {
    sentences.truncate(MAX_SENTENCES);
    sentences.join(" ")
}

pub(crate) fn describe(a: &Analysis) -> String {
    let mut out = Vec::new();
    if a.non_finite_samples > 0 {
        out.push(format!(
            "UYARI: Seste {} geçersiz (NaN/Inf) örnek var.",
            a.non_finite_samples
        ));
    }
    let Some(peak) = a.peak_dbfs else {
        out.push(format!(
            "Ses {} saniye sürüyor ve tamamen sessiz.",
            number(a.duration_s, 2)
        ));
        return join(out);
    };
    if a.clipped_samples > 0 {
        out.push(format!("UYARI: {} örnek kırpılmış.", a.clipped_samples));
    }
    let hits = match a.onsets_s.len() {
        0 => "belirgin bir vuruş içermiyor".to_owned(),
        1 => "tek vuruştan oluşuyor".to_owned(),
        n => format!("{n} vuruş içeriyor"),
    };
    out.push(format!(
        "Ses {} saniye sürüyor, {hits} ve tepe seviyesi {} dBFS.",
        number(a.duration_s, 2),
        number(peak, 1)
    ));
    if let (Some(attack), Some(decay)) = (a.attack_ms, a.decay_ms) {
        let speed = match attack {
            v if v < 10.0 => "çok hızlı",
            v if v < 50.0 => "hızlı",
            v if v < 200.0 => "orta",
            _ => "yavaş",
        };
        out.push(format!(
            "Atak {speed} ({} ms), sönüm {} ms.",
            number(attack, 1),
            number(decay, 0)
        ));
    }
    out.push(describe_pitch(a));
    if let Some(centroid) = a.spectral_centroid_hz {
        let tone = match centroid {
            v if v < 500.0 => "koyu",
            v if v < 2500.0 => "orta parlaklıkta",
            _ => "parlak",
        };
        out.push(format!(
            "Tını {tone}, spektral merkez {} Hz.",
            number(centroid, 0)
        ));
    }
    join(out)
}

fn describe_pitch(a: &Analysis) -> String {
    let (Some(f0), Some(first), Some(last)) = (a.f0_hz, a.f0_track.first(), a.f0_track.last())
    else {
        return match a.spectral_flatness {
            Some(v) if v > 0.3 => "Belirgin bir perde yok, ses gürültüye yakın.".to_owned(),
            _ => "Güvenilir bir perde bulunamadı.".to_owned(),
        };
    };
    let ratio = last[1] / first[1];
    if (0.89..=1.12).contains(&ratio) {
        return format!("Perde {} Hz civarında.", number(f0, 1));
    }
    let direction = if ratio < 1.0 { "iniyor" } else { "çıkıyor" };
    format!(
        "Ölçülen perde {} Hz ile {} Hz arasında {direction}.",
        number(first[1], 0),
        number(last[1], 0)
    )
}

pub(crate) fn describe_difference(a: &Analysis, b: &Analysis, distance: f64) -> String {
    let mut out = Vec::new();
    let mut relative = |name: &str, x: Option<f64>, y: Option<f64>, unit: &str, digits: usize| {
        if let (Some(x), Some(y)) = (x, y)
            && (y - x).abs() > 0.05 * x.abs().max(1e-9)
        {
            let word = if y > x { "arttı" } else { "azaldı" };
            out.push(format!(
                "{name} {} {unit} değerinden {} {unit} değerine {word}.",
                number(x, digits),
                number(y, digits)
            ));
        }
    };
    relative("Perde", a.f0_hz, b.f0_hz, "Hz", 1);
    relative(
        "Spektral merkez",
        a.spectral_centroid_hz,
        b.spectral_centroid_hz,
        "Hz",
        0,
    );
    relative("Süre", Some(a.duration_s), Some(b.duration_s), "saniye", 2);
    relative("Atak", a.attack_ms, b.attack_ms, "ms", 1);
    relative("Sönüm", a.decay_ms, b.decay_ms, "ms", 0);
    if let (Some(x), Some(y)) = (a.momentary_max_lufs, b.momentary_max_lufs)
        && (y - x).abs() >= 0.5
    {
        let word = if y > x { "daha yüksek" } else { "daha alçak" };
        out.push(format!(
            "İkinci ses {} LU {word}.",
            number((y - x).abs(), 1)
        ));
    }
    let overall = match distance {
        0.0 => "İki sesin spektrogramları aynı.".to_owned(),
        v if out.is_empty() => format!(
            "Ölçümlerde belirgin fark yok, spektral uzaklık {} dB.",
            number(v, 2)
        ),
        v => format!("Spektral uzaklık {} dB.", number(v, 2)),
    };
    out.truncate(MAX_SENTENCES - 1);
    out.push(overall);
    join(out)
}
