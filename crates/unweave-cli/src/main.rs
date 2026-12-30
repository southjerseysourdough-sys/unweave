//! `unweave song.mp3 --stems 6 --out folder`

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use serde_json::{Value, json};
use unweave_core::{
    About, CancelToken, DeviceChoice, Error, Event, ExportOptions, Exported, Format, Layout, Loaded, Manifest, Midi,
    Model, Music, Result, Separator, default_folder, export, find_songs, separate,
};

/// Pull any song apart. Separates songs into stems on this computer.
#[derive(Parser)]
#[command(name = "unweave", version, about, max_term_width = 100)]
struct Args {
    /// Songs, or folders of songs (MP3, WAV, FLAC, M4A, OGG).
    #[arg(required_unless_present_any = ["import_model", "download_model"])]
    songs: Vec<PathBuf>,
    /// How many stems to make.
    #[arg(short, long, value_enum, default_value = "6", conflicts_with = "karaoke")]
    stems: Stems,
    /// Save one file with everything except the vocals.
    #[arg(short, long)]
    karaoke: bool,
    /// Save only these stems, such as vocals,bass.
    #[arg(long, value_delimiter = ',', value_name = "STEMS", conflicts_with = "karaoke")]
    only: Vec<String>,
    /// Write each stem's notes as MIDI too, or only the notes.
    #[arg(short, long, value_enum, num_args = 0..=1, default_missing_value = "also", value_name = "WHEN")]
    midi: Option<MidiArg>,
    /// Save one zip file for each song instead of a folder.
    #[arg(short, long)]
    zip: bool,
    /// Save only a part of the song, such as 1:02-1:18.
    #[arg(short, long, value_parser = part, value_name = "FROM-TO")]
    part: Option<(f64, f64)>,
    /// Where the stems go. Each song gets a folder of its own there.
    #[arg(short, long, default_value = ".")]
    out: PathBuf,
    #[arg(short, long, value_enum, default_value = "wav24")]
    format: FormatArg,
    /// Put whatever the model missed into the last stem, so the stems add up to the original.
    #[arg(short = 'x', long)]
    exact_sum: bool,
    /// Turn every stem up or down by this many decibels.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true, value_name = "DB")]
    gain: f32,
    /// Cut off peaks that don't fit the format, rather than stopping.
    #[arg(long)]
    allow_clipping: bool,
    #[arg(short, long, value_enum, default_value = "auto")]
    device: DeviceArg,
    /// Print one JSON object a line, for scripts.
    #[arg(long)]
    json: bool,
    /// Fetch the model (about 115 MB) without asking, if it isn't here yet.
    #[arg(long)]
    download_model: bool,
    /// Install the model from a file you already have.
    #[arg(long, value_name = "FILE")]
    import_model: Option<PathBuf>,
    /// Keep models in this folder.
    #[arg(long, value_name = "FOLDER")]
    model_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Stems {
    #[value(name = "2")]
    Two,
    #[value(name = "4")]
    Four,
    #[value(name = "6")]
    Six,
}

#[derive(Clone, Copy, ValueEnum)]
enum FormatArg {
    Wav16,
    Wav24,
    /// 32-bit float, which can't clip.
    Wav32,
    /// 24-bit.
    Flac,
}

#[derive(Clone, Copy, ValueEnum)]
enum MidiArg {
    /// Beside the sound.
    Also,
    /// In place of the sound.
    Only,
}

/// Two times, as "1:02.5-1:18" or "62.5-78".
fn part(text: &str) -> std::result::Result<(f64, f64), String> {
    let seconds = |time: &str| {
        time.trim()
            .split(':')
            .try_fold(0.0, |all, part| Some(all * 60.0 + part.parse::<f64>().ok().filter(|v| *v >= 0.0)?))
    };
    let (from, to) = text.split_once('-').ok_or("write it as FROM-TO")?;
    let (from, to) = seconds(from).zip(seconds(to)).ok_or("write times as 1:02 or 62")?;
    if to > from { Ok((from, to)) } else { Err("the second time has to be later".into()) }
}

#[derive(Clone, Copy, ValueEnum)]
enum DeviceArg {
    /// The graphics card if it works, then the processor.
    Auto,
    Gpu,
    Cpu,
}

/// Where news goes: lines of JSON to standard output, or words to standard error.
struct Output {
    json: bool,
    bar: bool,
}

impl Output {
    fn event(&self, value: &Value) {
        if self.json {
            // A script that stopped listening is not a reason to stop separating.
            let _ = writeln!(std::io::stdout(), "{value}");
        }
    }

    fn say(&self, text: &str) {
        if !self.json {
            let clear = if self.bar { "\r\x1b[K" } else { "" };
            let _ = writeln!(std::io::stderr(), "{clear}{text}");
        }
    }

    fn progress(&self, what: &str, fraction: f64) {
        if !self.json && self.bar {
            let full = (fraction.clamp(0.0, 1.0) * 30.0) as usize;
            let _ = write!(
                std::io::stderr(),
                "\r\x1b[K  {what} {}{} {:3.0}%",
                "━".repeat(full),
                "╌".repeat(30 - full),
                fraction * 100.0
            );
            let _ = std::io::stderr().flush();
        }
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let output = Output { json: args.json, bar: std::io::stderr().is_terminal() };
    let cancel = CancelToken::new();
    let for_signal = cancel.clone();
    if let Err(err) = ctrlc::set_handler(move || for_signal.cancel()) {
        output.say(&format!("Ctrl+C can't be caught here: {err}"));
    }
    match run(&args, &output, &cancel) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::from(1),
        Err(err) => {
            report(&output, None, &err);
            ExitCode::from(if matches!(err, Error::Cancelled) { 130 } else { 1 })
        }
    }
}

fn report(output: &Output, song: Option<&Path>, err: &Error) {
    output.event(&json!({ "event": "failed", "song": song, "code": err.code(), "message": err.to_string() }));
    let which = song.map(|song| format!("{}: ", song.display())).unwrap_or_default();
    output.say(&format!("✕ {which}{err}"));
    if matches!(err, Error::WouldClip(_)) {
        output.say("  Use --format wav32, or turn it down with --gain, or --allow-clipping.");
    }
}

/// Returns how many songs failed.
fn run(args: &Args, output: &Output, cancel: &CancelToken) -> Result<usize> {
    let model = Manifest::built_in()?.default_model()?;
    let models = args.model_dir.clone().map_or_else(default_folder, Ok)?;
    if let Some(file) = &args.import_model {
        model.import(&models, file)?;
        output.event(&json!({ "event": "model", "path": model.path(&models) }));
        output.say(&format!("✓ Installed the model in {}", models.display()));
    }
    if !model.is_installed(&models) {
        get_model(args, model, &models, output, cancel)?;
    }
    let mut songs = Vec::new();
    for path in &args.songs {
        if path.is_dir() {
            songs.extend(find_songs(path));
        } else {
            songs.push(path.clone());
        }
    }
    if songs.is_empty() {
        return if args.songs.is_empty() { Ok(0) } else { Err(Error::FileMissing) };
    }

    let device = match args.device {
        DeviceArg::Auto => DeviceChoice::Auto,
        DeviceArg::Gpu => DeviceChoice::Gpu,
        DeviceArg::Cpu => DeviceChoice::Cpu,
    };
    let mut separator = Separator::open(&model.path(&models), &model.network, device, None)?;
    let mut failed = 0;
    for song in &songs {
        output.event(&json!({ "event": "started", "song": song }));
        output.say(&format!("{}", song.display()));
        match one(args, model, &mut separator, song, output, cancel) {
            Ok(saved) => {
                output.event(&json!({ "event": "done", "song": song, "result": saved }));
                if let Some(zip) = &saved.zip {
                    output.say(&format!("  ✓ {}", zip.display()));
                    continue;
                }
                for file in &saved.files {
                    output.say(&format!("  ✓ {:<13} {}", file.name, file.path.display()));
                }
                for file in &saved.midi {
                    output.say(&format!("  ✓ {:<13} {} ({} notes)", file.name, file.path.display(), file.notes));
                }
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(err) => {
                report(output, Some(song), &err);
                failed += 1;
            }
        }
    }
    Ok(failed)
}

fn get_model(args: &Args, model: &Model, models: &Path, output: &Output, cancel: &CancelToken) -> Result<()> {
    let size = model.file.size / 1_000_000;
    if !args.download_model {
        if args.json || !std::io::stdin().is_terminal() {
            output.say(&format!("Add --download-model to fetch it ({size} MB), or --import-model FILE."));
            return Err(Error::ModelMissing);
        }
        eprintln!("Unweave needs its stem model, which is a one-time download of {size} MB.");
        eprintln!("  from  {}\n  to    {}\n  license  {}", model.file.url, models.display(), model.license);
        eprint!("Download it now? [y/N] ");
        let _ = std::io::stderr().flush();
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer).map_err(Error::Io)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            return Err(Error::ModelMissing);
        }
    }
    let mut last = None;
    model.download(models, cancel, |done, total| {
        let percent = done * 100 / total.max(1);
        if last != Some(percent) {
            last = Some(percent);
            output.event(&json!({ "event": "download", "bytes": done, "total": total }));
            output.progress("Model    ", done as f64 / total as f64);
        }
    })?;
    output.say("✓ The model is installed.");
    Ok(())
}

fn one(
    args: &Args,
    model: &Model,
    separator: &mut Separator,
    path: &Path,
    output: &Output,
    cancel: &CancelToken,
) -> Result<Exported> {
    let work = tempfile::Builder::new().prefix("unweave-").tempdir().map_err(Error::Io)?;
    let (loaded, song) = Loaded::new(path, work.path(), cancel)?;
    separate(separator, &loaded, song, None, cancel, |event| match event {
        Event::Device { device, fallback } => {
            output.event(&json!({ "event": "device", "device": device, "fallback": fallback }));
            let name = if device.is_gpu() { "the graphics card" } else { "the processor" };
            let why = fallback.map(|why| format!(", because the graphics card failed: {why}")).unwrap_or_default();
            output.say(&format!("  Running on {name}{why}"));
        }
        Event::Settled { fraction, .. } => {
            output.event(&json!({ "event": "progress", "fraction": fraction }));
            output.progress("Unweaving", fraction);
        }
        Event::QuickStarted { .. } | Event::Quick { .. } => {}
    })?;
    let layout = match args.stems {
        _ if args.karaoke => Layout::Karaoke,
        Stems::Two => Layout::Two,
        Stems::Four => Layout::Four,
        Stems::Six => Layout::Six,
    };
    let format = match args.format {
        FormatArg::Wav16 => Format::Wav16,
        FormatArg::Wav24 => Format::Wav24,
        FormatArg::Wav32 => Format::Wav32,
        FormatArg::Flac => Format::Flac,
    };
    let music = Music::of(&loaded, &model.network.sources, cancel)?;
    let key = music.key.map(|key| key.name());
    output.event(&json!({ "event": "music", "bpm": music.bpm, "steady": music.steady, "key": key }));
    if music.bpm.is_some() || key.is_some() {
        let bpm = music.bpm.map(|bpm| format!("{bpm} BPM"));
        output.say(&format!("  {}", bpm.into_iter().chain(key).collect::<Vec<_>>().join(", ")));
    }
    let options = ExportOptions {
        layout,
        only: args.only.iter().map(|stem| stem.trim().to_lowercase()).collect(),
        midi: match args.midi {
            None => Midi::No,
            Some(MidiArg::Also) => Midi::Also,
            Some(MidiArg::Only) => Midi::Only,
        },
        zip: args.zip,
        range: args.part,
        mix: None,
        format,
        exact_sum: args.exact_sum,
        gain_db: args.gain,
        allow_clipping: args.allow_clipping,
    };
    let text = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (name, file) = (text(path.file_stem()), text(path.file_name()));
    let about = About { name: &name, file: &file, model: &model.id, music: Some(&music) };
    export(&loaded, &about, &args.out, &options, cancel, |at| output.progress("Saving   ", at))
}
