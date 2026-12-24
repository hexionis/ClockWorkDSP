//! Validation of block parameters against their specification.

use std::sync::Arc;

use clockworkdsp_engine::{Envelope, Param};

use crate::error::{ErrorCode, ScriptError};
use crate::spec::{BlockSpec, Default, Kind, ParamSpec};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Arg {
    Number(f64),
    Text(String),
    Env(Arc<Envelope>),
    Missing,
    /// Name of a type that no parameter accepts.
    Other(String),
}

impl Arg {
    fn type_name(&self) -> &str {
        match self {
            Self::Number(_) => "sayı",
            Self::Text(_) => "metin",
            Self::Env(_) => "env",
            Self::Missing => "undefined",
            Self::Other(name) => name,
        }
    }
}

/// Named arguments of one block call.
pub(crate) struct Args {
    block: &'static BlockSpec,
    values: Vec<(String, Arg)>,
}

fn invalid(message: String) -> ScriptError {
    ScriptError::new(ErrorCode::InvalidParameter, message)
}

impl Args {
    pub fn new(block: &'static BlockSpec, values: Vec<(String, Arg)>) -> Result<Self, ScriptError> {
        if let Some((name, _)) = values.iter().find(|(n, _)| block.param(n).is_none()) {
            let known: Vec<&str> = block.params.iter().map(|p| p.name).collect();
            let shown: String = name.chars().take(40).collect();
            return Err(
                invalid(format!("{}.{shown} diye bir parametre yok", block.name)).hint(format!(
                    "Kullanılabilir parametreler: {}.",
                    known.join(", ")
                )),
            );
        }
        Ok(Self { block, values })
    }

    fn find(&self, name: &str) -> Result<(&'static ParamSpec, &Arg), ScriptError> {
        let spec = self
            .block
            .param(name)
            .ok_or_else(|| invalid(format!("{}.{name} tanımlı değil", self.block.name)))?;
        let value = self.values.iter().find(|(n, _)| n == name);
        Ok((spec, value.map_or(&Arg::Missing, |(_, v)| v)))
    }

    fn default(&self, spec: &ParamSpec) -> Result<f64, ScriptError> {
        match spec.default {
            Default::Number(v) => Ok(v),
            _ => Err(invalid(format!(
                "{}.{} verilmeli",
                self.block.name, spec.name
            ))),
        }
    }

    fn check(&self, spec: &ParamSpec, value: f64) -> Result<f64, ScriptError> {
        let (min, max) = (spec.min.unwrap_or(f64::MIN), spec.max.unwrap_or(f64::MAX));
        if (min..=max).contains(&value) {
            return Ok(value);
        }
        Err(invalid(format!(
            "{}.{} {min} ile {max} arasında olmalı, {value} verildi",
            self.block.name, spec.name
        )))
    }

    fn wrong_type(&self, spec: &ParamSpec, expected: &str, value: &Arg) -> ScriptError {
        invalid(format!(
            "{}.{} {expected} olmalı, {} verildi",
            self.block.name,
            spec.name,
            value.type_name()
        ))
    }

    pub fn number(&self, name: &str) -> Result<f64, ScriptError> {
        let (spec, value) = self.find(name)?;
        match value {
            Arg::Missing => self.default(spec),
            Arg::Number(v) => self.check(spec, *v),
            Arg::Env(_) => Err(self
                .wrong_type(spec, "sabit bir sayı", value)
                .hint("Bu parametre zamanla değiştirilemez.")),
            _ => Err(self.wrong_type(spec, "sayı", value)),
        }
    }

    pub fn param(&self, name: &str) -> Result<Param, ScriptError> {
        let (spec, value) = self.find(name)?;
        debug_assert_eq!(spec.kind, Kind::NumberOrEnvelope);
        match value {
            Arg::Missing => Ok(Param::Const(self.default(spec)? as f32)),
            Arg::Number(v) => Ok(Param::Const(self.check(spec, *v)? as f32)),
            Arg::Env(env) => {
                for bound in [env.min_value(), env.max_value()] {
                    self.check(spec, f64::from(bound)).map_err(|e| {
                        e.hint("Zarfın bütün değerleri bu parametrenin sınırları içinde olmalı.")
                    })?;
                }
                Ok(Param::Env(env.clone()))
            }
            _ => Err(self.wrong_type(spec, "sayı veya env(...)", value)),
        }
    }

    pub fn integer(&self, name: &str) -> Result<Option<u32>, ScriptError> {
        let (spec, value) = self.find(name)?;
        match value {
            Arg::Missing => Ok(None),
            Arg::Number(v) if v.fract() == 0.0 => Ok(Some(self.check(spec, *v)? as u32)),
            _ => Err(self.wrong_type(spec, "tam sayı", value)),
        }
    }

    /// Index into the choices of the parameter.
    pub fn choice(&self, name: &str) -> Result<usize, ScriptError> {
        let (spec, value) = self.find(name)?;
        let options = || {
            let quoted: Vec<String> = spec.choices.iter().map(|c| format!("\"{c}\"")).collect();
            quoted.join(", ")
        };
        match value {
            Arg::Missing => Ok(0),
            Arg::Text(text) => spec.choices.iter().position(|c| c == text).ok_or_else(|| {
                let shown: String = text.chars().take(40).collect();
                invalid(format!(
                    "{}.{} şunlardan biri olmalı: {}. \"{shown}\" verildi",
                    self.block.name,
                    spec.name,
                    options()
                ))
            }),
            _ => Err(self.wrong_type(spec, &format!("şunlardan biri ({})", options()), value)),
        }
    }
}

/// Checks the number of items passed to a list parameter.
pub(crate) fn check_count(block: &BlockSpec, name: &str, count: usize) -> Result<(), ScriptError> {
    let bounds = block.param(name).and_then(|p| p.min.zip(p.max));
    let Some((min, max)) = bounds else {
        return Ok(());
    };
    if (min..=max).contains(&(count as f64)) {
        return Ok(());
    }
    Err(invalid(format!(
        "{} en az {min}, en fazla {max} öğe alır, {count} verildi",
        block.name
    )))
}
