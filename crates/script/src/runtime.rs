use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clockworkdsp_engine::Graph;
use rquickjs::context::intrinsic;
use rquickjs::function::Func;
use rquickjs::{
    Array, CatchResultExt, CaughtError, Context, Ctx, Error, Exception, Function, Module, Object,
    Runtime, Value,
};

use crate::args::{Arg, Args, check_count};
use crate::builder::Builder;
use crate::error::{ErrorCode, ScriptError};
use crate::spec::{self, BlockSpec};

/// Parentheses turn the function into an expression whose value we receive.
const PRELUDE: &str = concat!("(", include_str!("prelude.js"), "\n)");
const MODULE_NAME: &str = "sound.js";

/// `Eval` and `Promise` are needed to run modules at all. `Date`,
/// `Performance`, `TypedArrays`, `Proxy` and `WeakRef` are left out on purpose.
type Intrinsics = (
    intrinsic::Eval,
    intrinsic::Promise,
    intrinsic::Json,
    intrinsic::MapSet,
    intrinsic::RegExpCompiler,
    intrinsic::RegExp,
);

#[derive(Debug, Clone)]
pub struct ScriptLimits {
    /// Soft limit. QuickJS polls it, so long native calls can overshoot; the
    /// caller has to enforce the hard limit by killing the process.
    pub max_time: Duration,
    pub max_memory_bytes: usize,
    pub max_stack_bytes: usize,
    pub max_code_bytes: usize,
    pub max_nodes: usize,
    pub max_seconds: f64,
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            max_time: Duration::from_secs(2),
            max_memory_bytes: 64 * 1024 * 1024,
            max_stack_bytes: 256 * 1024,
            max_code_bytes: 256 * 1024,
            max_nodes: 10_000,
            max_seconds: 120.0,
        }
    }
}

struct State {
    builder: Builder,
    /// The last error thrown by a native function, to recover its details.
    last_error: Option<ScriptError>,
}

type Shared = Rc<RefCell<State>>;

/// Runs a script and returns the graph of the scene it exports.
pub fn run(code: &str, seed: u32, limits: &ScriptLimits) -> Result<Graph, ScriptError> {
    if code.len() > limits.max_code_bytes {
        return Err(ScriptError::new(
            ErrorCode::CodeTooLarge,
            format!(
                "Kod en fazla {} KB olabilir, {} KB verildi",
                limits.max_code_bytes / 1024,
                code.len().div_ceil(1024)
            ),
        ));
    }
    let setup = |e: Error| {
        ScriptError::new(
            ErrorCode::ScriptError,
            format!("JavaScript ortamı kurulamadı: {e}"),
        )
    };
    let runtime = Runtime::new().map_err(setup)?;
    runtime.set_memory_limit(limits.max_memory_bytes);
    runtime.set_max_stack_size(limits.max_stack_bytes);
    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = interrupted.clone();
    let deadline = Instant::now() + limits.max_time;
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let late = Instant::now() >= deadline;
        if late {
            flag.store(true, Ordering::Relaxed);
        }
        late
    })));
    let context = Context::custom::<Intrinsics>(&runtime).map_err(setup)?;
    let state = Rc::new(RefCell::new(State {
        builder: Builder::new(seed, limits.max_nodes, limits.max_seconds),
        last_error: None,
    }));

    let root = context.with(|ctx| {
        evaluate(&ctx, code, &state)
            .catch(&ctx)
            .map_err(|error| translate(&error, &state, limits, &interrupted))
    })?;
    if root < 0 {
        return Err(
            ScriptError::new(ErrorCode::InvalidExport, "Betik bir sahne dışa aktarmalı")
                .hint("Son satır şöyle olmalı: export default scene([at(0, sinyal)])"),
        );
    }
    state.borrow().builder.graph(root as u32)
}

/// Returns the id of the exported scene, or -1 if there is none.
fn evaluate<'js>(ctx: &Ctx<'js>, code: &str, state: &Shared) -> rquickjs::Result<i32> {
    let native = native_functions(ctx, state)?;
    let mut options = rquickjs::context::EvalOptions::default();
    options.filename = Some("prelude.js".to_owned());
    let prelude: Function = ctx.eval_with_options(PRELUDE, options)?;
    let scene_id: Function = prelude.call((native,))?;

    let module = Module::declare(ctx.clone(), MODULE_NAME, code)?;
    let (module, promise) = module.eval()?;
    promise.finish::<()>()?;
    let exported: Value = module.namespace()?.get("default")?;
    scene_id.call((exported,))
}

fn native_functions<'js>(ctx: &Ctx<'js>, state: &Shared) -> rquickjs::Result<Object<'js>> {
    let native = Object::new(ctx.clone())?;

    macro_rules! source {
        ($name:literal, $spec:expr, $method:ident) => {{
            let state = state.clone();
            native.set(
                $name,
                Function::new(ctx.clone(), move |ctx: Ctx<'js>, values: Array<'js>| {
                    let args = read_args(&ctx, &state, &$spec, &values)?;
                    attempt(&ctx, &state, |b| b.$method(&args))
                })?,
            )?;
        }};
    }
    macro_rules! processor {
        ($name:literal, $spec:expr, $method:ident) => {{
            let state = state.clone();
            native.set(
                $name,
                Function::new(
                    ctx.clone(),
                    move |ctx: Ctx<'js>, input: u32, values: Array<'js>| {
                        let args = read_args(&ctx, &state, &$spec, &values)?;
                        attempt(&ctx, &state, |b| b.$method(input, &args))
                    },
                )?,
            )?;
        }};
    }
    source!("osc", spec::OSC, osc);
    source!("noise", spec::NOISE, noise);
    processor!("filter", spec::FILTER, filter);
    processor!("gain", spec::GAIN, gain);
    processor!("echo", spec::ECHO, echo);

    let shared = state.clone();
    let env = move |ctx: Ctx<'js>, points: Value<'js>, values: Array<'js>| {
        let args = read_args(&ctx, &shared, &spec::ENV, &values)?;
        let points = read_points(&ctx, &shared, &points)?;
        attempt(&ctx, &shared, |b| b.env(points, &args))
    };
    native.set("env", Function::new(ctx.clone(), env)?)?;

    let shared = state.clone();
    let layer = move |ctx: Ctx<'js>, ids: Vec<u32>| attempt(&ctx, &shared, |b| b.layer(ids));
    native.set("layer", Function::new(ctx.clone(), layer)?)?;

    let shared = state.clone();
    let at = move |ctx: Ctx<'js>, values: Array<'js>| {
        let args = read_args(&ctx, &shared, &spec::AT, &values)?;
        attempt(&ctx, &shared, |_| args.number("time"))
    };
    native.set("at", Function::new(ctx.clone(), at)?)?;

    let shared = state.clone();
    let scene = move |ctx: Ctx<'js>, flat: Vec<f64>| {
        let items = flat
            .as_chunks()
            .0
            .iter()
            .map(|&[time, id]| (time, id as u32))
            .collect();
        attempt(&ctx, &shared, |b| b.scene(items))
    };
    native.set("scene", Function::new(ctx.clone(), scene)?)?;

    let shared = state.clone();
    let fail = move |ctx: Ctx<'js>, message: String| {
        attempt(&ctx, &shared, |_| {
            Err::<(), _>(ScriptError::new(ErrorCode::InvalidParameter, message))
        })
    };
    native.set("fail", Function::new(ctx.clone(), fail)?)?;

    let shared = state.clone();
    native.set(
        "random",
        Func::from(move || shared.borrow_mut().builder.random()),
    )?;
    Ok(native)
}

/// Runs a builder operation and turns its error into a JavaScript exception.
fn attempt<T>(
    ctx: &Ctx<'_>,
    state: &Shared,
    operation: impl FnOnce(&mut Builder) -> Result<T, ScriptError>,
) -> rquickjs::Result<T> {
    let mut state = state.borrow_mut();
    operation(&mut state.builder).map_err(|error| {
        let thrown = Exception::throw_range(ctx, &error.message);
        state.last_error = Some(error);
        thrown
    })
}

/// Reads the `[name, kind, value]` triples produced by the prelude. Reading
/// can run user code, so the state must not be borrowed meanwhile.
fn read_args(
    ctx: &Ctx<'_>,
    state: &Shared,
    block: &'static BlockSpec,
    values: &Array<'_>,
) -> rquickjs::Result<Args> {
    let mut out = Vec::new();
    // One more than allowed is enough to report the unknown name.
    for triple in values.iter::<Array>().take(block.params.len() + 1) {
        let triple = triple?;
        let kind: String = triple.get(1)?;
        let arg = match kind.as_str() {
            "number" => Arg::Number(triple.get(2)?),
            "text" => Arg::Text(triple.get(2)?),
            "missing" => Arg::Missing,
            "env" => {
                let id = triple.get(2)?;
                match state.borrow().builder.envelope(id) {
                    Some(env) => Arg::Env(env),
                    None => Arg::Other("env".to_owned()),
                }
            }
            _ => Arg::Other(triple.get(2)?),
        };
        out.push((triple.get(0)?, arg));
    }
    attempt(ctx, state, |_| Args::new(block, out))
}

fn read_points(
    ctx: &Ctx<'_>,
    state: &Shared,
    points: &Value<'_>,
) -> rquickjs::Result<Vec<(f64, f32)>> {
    let wrong = || {
        attempt(ctx, state, |_| {
            Err(ScriptError::new(
                ErrorCode::InvalidParameter,
                "env.points [[saniye, değer], ...] biçiminde bir dizi olmalı",
            )
            .hint("Örnek: env([[0, 1], [0.5, 0]])"))
        })
    };
    let Some(list) = points.as_array() else {
        return wrong();
    };
    attempt(ctx, state, |_| {
        check_count(&spec::ENV, "points", list.len())
    })?;
    let mut out = Vec::with_capacity(list.len());
    for item in list.iter::<Value>() {
        let item = item?;
        let Some(pair) = item.as_array().filter(|p| p.len() == 2) else {
            return wrong();
        };
        let (time, value): (Value, Value) = (pair.get(0)?, pair.get(1)?);
        let (Some(time), Some(value)) = (time.as_number(), value.as_number()) else {
            return wrong();
        };
        out.push((time, value as f32));
    }
    Ok(out)
}

/// Line of the innermost frame that belongs to the user's script.
fn script_line(stack: &str) -> Option<u32> {
    let (_, rest) = stack
        .split_once("(sound.js:")
        .or_else(|| stack.split_once("sound.js:"))?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn translate(
    error: &CaughtError<'_>,
    state: &Shared,
    limits: &ScriptLimits,
    interrupted: &AtomicBool,
) -> ScriptError {
    let (message, line) = match error {
        CaughtError::Exception(e) => (
            e.message().unwrap_or_default(),
            e.stack().as_deref().and_then(script_line),
        ),
        CaughtError::Error(Error::WouldBlock) => {
            return ScriptError::new(
                ErrorCode::ScriptError,
                "Betikteki await hiçbir zaman tamamlanmıyor",
            )
            .hint("Ses betiklerinde await gerekmez.");
        }
        CaughtError::Error(e) => (e.to_string(), None),
        // QuickJS throws null when no memory is left for the error object.
        CaughtError::Value(v) if v.is_null() => ("out of memory".to_owned(), None),
        CaughtError::Value(v) => (
            v.as_string()
                .and_then(|s| s.to_string().ok())
                .unwrap_or_else(|| "bilinmeyen hata".to_owned()),
            None,
        ),
    };
    let known = state
        .try_borrow_mut()
        .ok()
        .and_then(|mut s| s.last_error.take())
        .filter(|e| e.message == message);
    let mut result = if interrupted.load(Ordering::Relaxed) {
        ScriptError::new(
            ErrorCode::ScriptTimeout,
            format!(
                "Betik {} saniyeden uzun sürdü ve durduruldu",
                limits.max_time.as_secs_f64()
            ),
        )
        .hint("Betik sesi yalnızca tarif etmeli; örnekleri döngüde hesaplamayın.")
    } else if let Some(error) = known {
        error
    } else if message.contains("out of memory")
        || matches!(error, CaughtError::Error(Error::Allocation))
    {
        ScriptError::new(
            ErrorCode::ScriptMemory,
            format!(
                "Betik {} MB bellek sınırını aştı",
                limits.max_memory_bytes / (1024 * 1024)
            ),
        )
    } else if message.contains("call stack size exceeded") || message.contains("stack overflow") {
        ScriptError::new(ErrorCode::ScriptStack, "Betik çok derin özyineleme yaptı")
    } else {
        let shown: String = message.chars().take(300).collect();
        let error = ScriptError::new(
            ErrorCode::ScriptError,
            format!("JavaScript hatası: {shown}"),
        );
        if message.contains("could not load module") {
            error.hint("import kullanılamaz; bütün bloklar hazır gelir.")
        } else if message.contains("is not defined") || message.contains("not a function") {
            error.hint(
                "Kaynaklar: osc, noise. Sinyal yöntemleri: .filter, .gain, .echo. Diğerleri: env, layer, at, scene.",
            )
        } else {
            error
        }
    };
    result.line = line;
    result
}
