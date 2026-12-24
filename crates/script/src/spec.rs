//! The single source of truth for block names, parameters and limits.
//! Validation and `list_blocks` both read this table.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Default {
    /// The parameter has to be given.
    Required,
    Number(f64),
    Text(&'static str),
    /// Explained in the description.
    Derived,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Number,
    /// A number or an `env(...)`.
    NumberOrEnvelope,
    Integer,
    Choice,
    Points,
    Signals,
    Signal,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ParamSpec {
    pub name: &'static str,
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'static str>,
    pub required: bool,
    pub default: Default,
    /// Smallest and largest value, or number of items for lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub choices: &'static [&'static str],
    pub description: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BlockSpec {
    pub name: &'static str,
    pub usage: &'static str,
    pub description: &'static str,
    pub params: &'static [ParamSpec],
    /// A complete script. Every example is rendered by a test.
    pub example: &'static str,
}

impl BlockSpec {
    pub(crate) fn param(&self, name: &str) -> Option<&'static ParamSpec> {
        self.params.iter().find(|p| p.name == name)
    }
}

const fn number(
    name: &'static str,
    unit: Option<&'static str>,
    default: f64,
    min: f64,
    max: f64,
    description: &'static str,
) -> ParamSpec {
    ParamSpec {
        name,
        kind: Kind::Number,
        unit,
        required: false,
        default: Default::Number(default),
        min: Some(min),
        max: Some(max),
        choices: &[],
        description,
    }
}

const fn choice(
    name: &'static str,
    choices: &'static [&'static str],
    description: &'static str,
) -> ParamSpec {
    ParamSpec {
        name,
        kind: Kind::Choice,
        unit: None,
        required: false,
        default: Default::Text(choices[0]),
        min: None,
        max: None,
        choices,
        description,
    }
}

const fn list(
    name: &'static str,
    kind: Kind,
    min: f64,
    max: f64,
    description: &'static str,
) -> ParamSpec {
    ParamSpec {
        name,
        kind,
        unit: None,
        required: true,
        default: Default::Required,
        min: Some(min),
        max: Some(max),
        choices: &[],
        description,
    }
}

const fn envelope(spec: ParamSpec) -> ParamSpec {
    ParamSpec {
        kind: Kind::NumberOrEnvelope,
        ..spec
    }
}

const DURATION: ParamSpec = number(
    "duration",
    Some("s"),
    1.0,
    0.001,
    120.0,
    "Süre. Son 2 ms tıklama olmasın diye söndürülür.",
);

pub(crate) const OSC: BlockSpec = BlockSpec {
    name: "osc",
    usage: "osc({ shape, freq, duration, phase })",
    description: "Aliasing önlenmiş osilatör. Tepe değeri yaklaşık 1.",
    params: &[
        choice(
            "shape",
            &["sine", "triangle", "saw", "square"],
            "Dalga biçimi.",
        ),
        envelope(number(
            "freq",
            Some("Hz"),
            440.0,
            10.0,
            20_000.0,
            "Temel frekans.",
        )),
        DURATION,
        number("phase", Some("tur"), 0.0, 0.0, 1.0, "Başlangıç fazı."),
    ],
    example: "export default scene([\n  at(0, osc({ shape: \"triangle\", freq: 440, duration: 0.5 })),\n])",
};

pub(crate) const NOISE: BlockSpec = BlockSpec {
    name: "noise",
    usage: "noise({ color, duration, seed })",
    description: "Gürültü. Bütün renkler yaklaşık 0,25 RMS verir.",
    params: &[
        choice(
            "color",
            &["white", "pink", "brown"],
            "Beyaz düz, pink ve brown giderek daha koyudur.",
        ),
        DURATION,
        ParamSpec {
            name: "seed",
            kind: Kind::Integer,
            unit: None,
            required: false,
            default: Default::Derived,
            min: Some(0.0),
            max: Some(4_294_967_295.0),
            choices: &[],
            description: "Verilmezse render tohumundan ve noise() çağrılarının sırasından türetilir. Karşılaştırma yaparken sabitleyin.",
        },
    ],
    example: "export default scene([\n  at(0, noise({ color: \"pink\", duration: 0.5 }).gain(0.5)),\n])",
};

pub(crate) const ENV: BlockSpec = BlockSpec {
    name: "env",
    usage: "env([[saniye, değer], ...], { curve })",
    description: "Zamanla değişen parametre. Zaman, ait olduğu sinyalin başına göredir. İlk noktadan önce ilk, son noktadan sonra son değer geçerlidir. Eşit iki zaman ani sıçramadır.",
    params: &[
        list(
            "points",
            Kind::Points,
            1.0,
            256.0,
            "[saniye, değer] çiftleri. Zamanlar azalamaz.",
        ),
        choice(
            "curve",
            &["linear", "exp"],
            "exp perde ve sönüm için doğaldır; 0 yerine 0,0001 alır, negatif değer kabul etmez.",
        ),
    ],
    example: "const drop = env([[0, 800], [0.3, 100]], { curve: \"exp\" })\nexport default scene([at(0, osc({ freq: drop, duration: 0.3 }))])",
};

pub(crate) const FILTER: BlockSpec = BlockSpec {
    name: "filter",
    usage: "sinyal.filter({ type, freq, q })",
    description: "İkinci dereceden (12 dB/oktav) filtre. Çınlaması sese kuyruk olarak eklenir.",
    params: &[
        choice(
            "type",
            &["lowpass", "highpass", "bandpass", "notch"],
            "Filtre türü.",
        ),
        envelope(number(
            "freq",
            Some("Hz"),
            1000.0,
            20.0,
            20_000.0,
            "Kesim veya merkez frekansı.",
        )),
        number(
            "q",
            None,
            0.707,
            0.1,
            20.0,
            "Rezonans. Yüksek değer daha çok çınlar.",
        ),
    ],
    example: "const hiss = noise({ duration: 0.5 })\nexport default scene([at(0, hiss.filter({ type: \"bandpass\", freq: 2000, q: 5 }))])",
};

pub(crate) const GAIN: BlockSpec = BlockSpec {
    name: "gain",
    usage: "sinyal.gain(amount)",
    description: "Sesi doğrusal bir çarpanla değiştirir. env ile ses zarfı yapılır.",
    params: &[envelope(number(
        "amount",
        Some("doğrusal"),
        1.0,
        0.0,
        4.0,
        "1 değiştirmez, 0,5 yaklaşık 6 dB kısar.",
    ))],
    example: "const fade = env([[0, 0], [0.01, 1], [0.4, 0]])\nexport default scene([at(0, osc({ duration: 0.4 }).gain(fade))])",
};

pub(crate) const ECHO: BlockSpec = BlockSpec {
    name: "echo",
    usage: "sinyal.echo({ time, feedback, mix })",
    description: "Geri beslemeli gecikme. Tekrarlar 60 dB düşene kadar, en fazla 10 saniye sürer.",
    params: &[
        number(
            "time",
            Some("s"),
            0.25,
            0.001,
            2.0,
            "Tekrarlar arasındaki süre.",
        ),
        number(
            "feedback",
            None,
            0.35,
            0.0,
            0.95,
            "Her tekrarın bir öncekine oranı.",
        ),
        number(
            "mix",
            None,
            0.3,
            0.0,
            1.0,
            "0 yalnız asıl ses, 1 yalnız yankı.",
        ),
    ],
    example: "const blip = osc({ freq: 900, duration: 0.05 })\nexport default scene([at(0, blip.echo({ time: 0.12, feedback: 0.4, mix: 0.4 }))])",
};

pub(crate) const LAYER: BlockSpec = BlockSpec {
    name: "layer",
    usage: "layer(sinyal, sinyal, ...)",
    description: "Sinyalleri aynı anda başlatıp toplar. Seviyeyi kendiliğinden düşürmez.",
    params: &[list(
        "signals",
        Kind::Signals,
        1.0,
        64.0,
        "Toplanacak sinyaller.",
    )],
    example: "const chord = layer(osc({ freq: 220 }), osc({ freq: 277.18 }), osc({ freq: 329.63 }))\nexport default scene([at(0, chord.gain(0.3))])",
};

pub(crate) const AT: BlockSpec = BlockSpec {
    name: "at",
    usage: "at(saniye, sinyal)",
    description: "Bir sinyali sahnede bir zamana yerleştirir. Yalnızca scene içinde kullanılır.",
    params: &[
        ParamSpec {
            required: true,
            default: Default::Required,
            ..number("time", Some("s"), 0.0, 0.0, 120.0, "Başlama zamanı.")
        },
        ParamSpec {
            name: "signal",
            kind: Kind::Signal,
            unit: None,
            required: true,
            default: Default::Required,
            min: None,
            max: None,
            choices: &[],
            description: "Yerleştirilecek sinyal.",
        },
    ],
    example: "const tick = osc({ freq: 1500, duration: 0.02 })\nexport default scene([at(0, tick), at(0.5, tick)])",
};

pub(crate) const SCENE: BlockSpec = BlockSpec {
    name: "scene",
    usage: "export default scene([at(...), ...])",
    description: "Bitmiş ses. Her betik bir sahne dışa aktarır. filter, gain ve echo sahnenin tamamına da uygulanabilir.",
    params: &[list(
        "items",
        Kind::Signals,
        1.0,
        1000.0,
        "at(...) öğeleri.",
    )],
    example: "const hit = noise({ duration: 0.05 })\nexport default scene([at(0, hit), at(0.3, hit)]).echo({ time: 0.2 })",
};

/// Every block that works today.
pub const BLOCKS: &[BlockSpec] = &[OSC, NOISE, ENV, FILTER, GAIN, ECHO, LAYER, AT, SCENE];
