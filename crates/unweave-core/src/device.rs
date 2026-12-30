//! Choosing where the model runs, and opening it there.
//!
//! Adapted from Prisjam's `infer` crate (MIT OR Apache-2.0), commit 997636c.
//! Changed: no CUDA pack, no global broken list, and errors that explain themselves.
//!
//! IMPORTANT, from Prisjam: `ort` is built with feature `api-21`. With api-22 and later,
//! `SessionBuilder::new` always sets ONNX Runtime's "MaxEfficiency" device policy, which
//! overrode the chosen execution provider: on an M3 Max the CPU session returned all-zero
//! or NaN outputs for HTDemucs and took 15 s to load.

use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::ep;
use ort::session::Session;

use crate::error::{Error, Result};

/// Where the model runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Device {
    /// Any DirectX 12 graphics card on Windows.
    DirectMl,
    /// The Apple GPU.
    CoreMl,
    Cpu,
}

impl Device {
    pub fn is_gpu(self) -> bool {
        self != Self::Cpu
    }

    /// This system's graphics card, when Unweave has a way to use one.
    pub fn gpu() -> Option<Self> {
        if cfg!(windows) {
            Some(Self::DirectMl)
        } else if cfg!(target_os = "macos") {
            Some(Self::CoreMl)
        } else {
            None
        }
    }
}

/// What was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceChoice {
    /// The graphics card if it works, and the processor if it doesn't.
    #[default]
    Auto,
    /// Only the graphics card. A failure is an error.
    Gpu,
    Cpu,
}

/// Opens the model on the best device allowed. The text says why a graphics card wasn't used.
pub(crate) fn open(
    model: &Path,
    choice: DeviceChoice,
    cache: Option<&Path>,
) -> Result<(Session, Device, Option<String>)> {
    if !model.is_file() {
        return Err(Error::ModelMissing);
    }
    let gpu = Device::gpu().filter(|_| choice != DeviceChoice::Cpu);
    let mut reason = None;
    if let Some(gpu) = gpu {
        match open_on(model, gpu, cache) {
            Ok(session) => return Ok((session, gpu, None)),
            Err(err) => {
                tracing::warn!("{gpu:?} could not load the model: {err}");
                reason = Some(short(&err));
            }
        }
    }
    if choice == DeviceChoice::Gpu {
        let why = reason.unwrap_or_else(|| "there is no supported graphics card on this system".into());
        return Err(Error::Gpu(why));
    }
    open_on(model, Device::Cpu, cache).map(|session| (session, Device::Cpu, reason)).map_err(Error::from_engine)
}

/// The first line of an engine message, which is the only readable one.
pub(crate) fn short(err: &impl std::fmt::Display) -> String {
    let text = err.to_string();
    let line = text.lines().next().unwrap_or_default().trim();
    line.chars().take(160).collect()
}

/// Without ONNX Runtime's memory arena, each run's buffers go back to the system.
fn cpu() -> ep::ExecutionProviderDispatch {
    ep::CPU::default().with_arena_allocator(false).build()
}

/// One for the whole program. ONNX Runtime's own Windows event tracing is turned off.
fn environment() -> std::result::Result<&'static Environment, ort::Error> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    let new = ort::init().with_name("unweave").with_telemetry(false).build()?;
    Ok(ENVIRONMENT.get_or_init(|| new))
}

/// Opens a small model that's part of the program, on the processor.
pub(crate) fn open_small(model: &[u8]) -> Result<Session> {
    let open = || -> std::result::Result<Session, ort::Error> {
        let builder = Session::builder(environment()?)?;
        builder.with_execution_providers([cpu()]).map_err(ort::Error::<()>::from)?.commit_from_memory(model)
    };
    open().map_err(Error::from_engine)
}

fn open_on(model: &Path, device: Device, cache: Option<&Path>) -> std::result::Result<Session, ort::Error> {
    #[cfg(feature = "fault-injection")]
    if device.is_gpu() && std::env::var("UNWEAVE_FAIL_GPU").is_ok_and(|when| when == "load") {
        return Err(ort::Error::new("the graphics card failed on purpose"));
    }
    let provider = match device {
        #[cfg(windows)]
        Device::DirectMl => ep::DirectML::default()
            // The real graphics card of a laptop that also has a weaker built-in one.
            .with_performance_preference(ep::directml::PerformancePreference::HighPerformance)
            .build(),
        #[cfg(target_os = "macos")]
        Device::CoreMl => {
            use ep::coreml::{ComputeUnits, ModelFormat};
            let mut coreml = ep::CoreML::default()
                .with_model_format(ModelFormat::MLProgram)
                .with_compute_units(ComputeUnits::CPUAndGPU)
                .with_low_precision_accumulation_on_gpu(false)
                .with_static_input_shapes(true);
            if let Some(dir) = cache
                && std::fs::create_dir_all(dir).is_ok()
            {
                coreml = coreml.with_model_cache_dir(dir.display());
            }
            coreml.build()
        }
        Device::Cpu => cpu(),
        #[allow(unreachable_patterns)]
        _ => return Err(ort::Error::new("this device isn't available on this system")),
    };
    let _ = cache;
    let mut providers = vec![provider.error_on_failure()];
    if device.is_gpu() {
        providers.push(cpu()); // It runs whatever the graphics card can't.
    }
    // A preplanned memory pattern measured larger in Prisjam, at the same speed.
    let mut builder = Session::builder(environment()?)?.with_memory_pattern(false).map_err(ort::Error::<()>::from)?;
    if device == Device::DirectMl {
        // Fusing the graph made this model's output loud nonsense on an RTX 4070 Ti SUPER
        // (ONNX Runtime 1.31, DirectML 1.15). Without it the card agrees with the processor to
        // better than 80 dB, and is no slower.
        builder = builder.with_parallel_execution(false).map_err(ort::Error::<()>::from)?;
        builder = builder.with_config_entry("ep.dml.disable_graph_fusion", "1").map_err(ort::Error::<()>::from)?;
    }
    builder.with_execution_providers(providers).map_err(ort::Error::<()>::from)?.commit_from_file(model)
}
