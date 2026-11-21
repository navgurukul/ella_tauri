// Local tutor engines with native Canary STT and HTTP Whisper fallback.
use std::{
    cell::Cell,
    collections::{hash_map::DefaultHasher, BTreeSet, HashMap, HashSet},
    env, fs,
    hash::{Hash, Hasher},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex, OnceLock, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::blocking::Client;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    domain::{
        AudioPayload, ChoreContext, Confidence, Corrections, Direction, EngineComponent, EngineStatus,
        Focus, LedgerSpec, Message, PhonemeSpan, Pitch, PlacementReading, Readiness, Scorable, Speaker,
        Topic, TurnSignal, TutorRequest, WordSpan,
    },
    error::{EllaError, EllaResult},
    infrastructure::{
        audio::raw_pcm_to_wav,
        cloud_llm::{self, Ask, Asked, CloudLlm},
        engine_manager::LlamaServer,
        lesson_prompt::{self, LessonAsk, Marks},
        model_queue::{Errand, ErrandTurn, GiveWay, Held, ModelQueue, Step},
        safety,
        speech_timing::{phoneme_spans, shifted, word_spans},
        stt::{
            CanaryStt, SpeechToTextEngine, SttRouter, Transcription, WindowsStt,
            CANARY_FILE_NAME,
        },
    },
    machine,
    telemetry::{self, record_judge, EngineDetails, JudgeTiming, LlmRun, WarmUpReport},
    topics,
};

// Beside this file, not in an `engines/` folder, which `.gitignore` leaves out.
#[path = "laptop_prompts.rs"]
mod laptop_prompts;

#[derive(Debug)]
pub struct GeneratedReply {
    pub text: String,
    pub ttft_ms: f64,
    pub completion_ms: f64,
    /// The figure the character named, if the chore keeps a ledger. Extracted
    /// from the reply text rather than asked for, so the model is never the
    /// authority on the number.
    pub named_figure: Option<i32>,
    /// `[DEAL]` / `[WALK]`, stripped from `text` before it reaches a screen or
    /// Piper. A bare token beats reading agreement out of free prose.
    pub signal: Option<TurnSignal>,
    /// True when the first generation broke the ledger limit or step and the
    /// turn had to be generated again.
    pub regenerated: bool,
    /// The sentences of `text`, synthesized while it was being written and
    /// held until the caller has saved the turn and releases them. `None`
    /// means the caller has to say `text` itself: nothing was synthesized
    /// ahead, or what was is not what the reply ended up saying.
    pub pending: Option<PendingSpeech>,
    /// In Ella's lesson, what her reply's marks said: her judgement of the
    /// answer, and whether it is her goodbye (`lesson_prompt::marks`).
    /// Nothing in any other talk.
    pub marks: Marks,
}

impl GeneratedReply {
    pub fn plain(text: String, ttft_ms: f64, completion_ms: f64) -> Self {
        Self {
            text,
            ttft_ms,
            completion_ms,
            named_figure: None,
            signal: None,
            regenerated: false,
            pending: None,
            marks: Marks::default(),
        }
    }
}

/// A JSON answer from the cloud's model (`TutorEngine::cloud_json`), and how
/// long it took: to its first word, and in all.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudJson {
    pub value: Value,
    pub ttft_ms: f64,
    pub ms: f64,
}

#[derive(Debug, Clone)]
pub struct SynthesizedAudio {
    pub audio: Option<AudioPayload>,
    pub first_audio_ms: Option<f64>,
    pub completion_ms: Option<f64>,
    /// When each word of the whole reply is spoken, from the start of `audio`.
    pub words: Vec<WordSpan>,
    /// Every token of the whole reply, from the start of `audio`, when the
    /// voice timed them all. Empty otherwise.
    pub phonemes: Vec<PhonemeSpan>,
    /// How many sentences this was cut into and pushed to the sink. Zero means
    /// nothing was streamed, so the whole recording still has to be played.
    pub segments: u32,
}

const PIPER_DAEMON_SOURCE: &str = include_str!("piper_daemon.py");

/// How long the standalone binary may take to finish a WAV it has already
/// named. It prints the file's name before it closes the file, so on Windows
/// the last few kilobytes can still be in the C runtime's buffer when the line
/// arrives.
const RESIDENT_WAV_SETTLE: Duration = Duration::from_secs(2);

/// How long the standalone binary may take to answer a line, voice load
/// included. Far longer than a sentence takes; what it bounds is a Piper that
/// has stopped answering, which would otherwise hold the turn for good.
const RESIDENT_REPLY_TIMEOUT: Duration = Duration::from_secs(20);

/// What the resident daemon hands back for one request.
struct DaemonSpeech {
    /// Raw 16-bit mono PCM.
    pcm: Vec<u8>,
    sample_rate: u32,
    /// Every token Piper spoke, with how many samples of `pcm` it lasted.
    /// Empty when the voice could not say, or said something that does not
    /// add up to the audio.
    alignment: Vec<(String, u32)>,
    /// Milliseconds to the response header.
    first_audio_ms: f64,
    /// Milliseconds to the last byte of audio.
    completion_ms: f64,
}

/// How a resident Piper is started and spoken to.
enum Resident {
    /// Ella's own daemon script, on the Python Piper was installed into: the
    /// macOS bundle, a development venv. One JSON header line and the raw PCM
    /// per request, with how long every sound lasted.
    Script { python: PathBuf },
    /// The standalone binary: the Windows bundle's `piper.exe`. Started with
    /// `--json-input`, it keeps the voice loaded and reads one JSON line per
    /// request, writes that request's WAV to the file the line names, and
    /// prints the file's name once it has. It times no sounds.
    Binary { piper: PathBuf },
}

struct PiperDaemonProcess {
    child: Child,
    stdin: ChildStdin,
    output: DaemonOutput,
}

/// How a resident Piper's answers are read.
enum DaemonOutput {
    /// The daemon script's header lines and PCM, read in place.
    Stream(BufReader<ChildStdout>),
    /// The binary's lines, read on a thread of their own so that waiting for
    /// one can give up.
    Lines(std::sync::mpsc::Receiver<String>),
}

/// Long-lived Piper synthesis process. The ONNX voice loads once (~0.7 s) and
/// every later request only pays inference (~100-200 ms), instead of a process
/// start and a voice load for every line Ella says.
pub struct PiperDaemon {
    resident: Resident,
    voice: PathBuf,
    process: Mutex<Option<PiperDaemonProcess>>,
    /// Set once this Piper has shown it cannot run resident here: it would not
    /// start, or a fresh one could not say a word. Every line then goes to
    /// the one-shot path, as before there was a daemon, instead of each
    /// sentence paying for another failed start.
    broken: AtomicBool,
    /// Numbers the binary's WAV files, one per request, so a request that
    /// writes nothing can never be answered with the audio of the one before.
    requests: AtomicU64,
    /// WAVs the binary wrote that could not be removed straight away, because
    /// Piper or a virus scan still had them open. Tried again on the next
    /// request and at exit.
    leftovers: Mutex<Vec<PathBuf>>,
    /// How long the binary may take to answer a line before it is given up
    /// on: `RESIDENT_REPLY_TIMEOUT`, shorter in tests.
    reply_timeout: Duration,
}

impl PiperDaemon {
    fn script(python: PathBuf, voice: PathBuf) -> Arc<Self> {
        Self::resident(Resident::Script { python }, voice, RESIDENT_REPLY_TIMEOUT)
    }

    fn binary(piper: PathBuf, voice: PathBuf) -> Arc<Self> {
        Self::binary_answering_within(piper, voice, RESIDENT_REPLY_TIMEOUT)
    }

    fn binary_answering_within(piper: PathBuf, voice: PathBuf, reply_timeout: Duration) -> Arc<Self> {
        Self::resident(Resident::Binary { piper }, voice, reply_timeout)
    }

    fn resident(resident: Resident, voice: PathBuf, reply_timeout: Duration) -> Arc<Self> {
        Arc::new(Self {
            resident,
            voice,
            process: Mutex::new(None),
            broken: AtomicBool::new(false),
            requests: AtomicU64::new(0),
            leftovers: Mutex::new(Vec::new()),
            reply_timeout,
        })
    }

    /// Whether to ask this Piper for anything. False once it has been set
    /// aside, which is for the rest of the session.
    fn usable(&self) -> bool {
        !self.broken.load(Ordering::Relaxed)
    }

    fn set_aside(&self, reason: &EllaError) {
        if !self.broken.swap(true, Ordering::Relaxed) {
            eprintln!(
                "[LATENCY]     tts> resident Piper set aside for this session, so every line starts Piper afresh: {reason}"
            );
        }
    }

    /// Start it, load the voice and say a word, in the background, so the
    /// first line the learner hears waits for none of it. The binary says
    /// nothing until it is asked for audio, so asking is also the only proof
    /// that it runs resident on this machine; one that cannot is set aside.
    fn warm(self: &Arc<Self>) {
        let daemon = Arc::clone(self);
        thread::spawn(move || {
            if let Err(error) = daemon.synthesize("Hello.") {
                daemon.set_aside(&error);
            }
        });
    }

    fn ensure(&self, guard: &mut Option<PiperDaemonProcess>) -> EllaResult<()> {
        if let Some(process) = guard.as_mut() {
            if process.child.try_wait().ok().flatten().is_none() {
                return Ok(());
            }
            *guard = None;
        }
        let started = Instant::now();
        let (program, mut command) = match &self.resident {
            Resident::Script { python } => {
                let script_path = env::temp_dir().join("ella-piper-daemon.py");
                fs::write(&script_path, PIPER_DAEMON_SOURCE)?;
                let mut command = Command::new(python);
                command.arg(&script_path).arg(&self.voice);
                (python, command)
            }
            Resident::Binary { piper } => {
                let mut command = Command::new(piper);
                command
                    .arg("--model")
                    .arg(&self.voice)
                    .arg("--json-input")
                    .arg("--quiet")
                    // Each request names its WAV relative to here, so the name
                    // Piper is sent is plain ASCII whatever the user's profile
                    // is called: the binary opens files by narrow string,
                    // which on Windows means the ANSI code page, not UTF-8.
                    // It finds espeak-ng-data by its own path, not this one.
                    .current_dir(env::temp_dir());
                (piper, command)
            }
        };
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        suppress_console_window(&mut command);
        let mut child = command.spawn().map_err(|error| {
            EllaError::Engine(format!(
                "Could not start the resident Piper with {}: {error}",
                program.display()
            ))
        })?;
        // Its CPU time is Ella's, not something else's slowing her down.
        machine::watch(child.id());
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| EllaError::Engine("Piper daemon stdin was not captured.".into()))?;
        let mut stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| EllaError::Engine("Piper daemon stdout was not captured.".into()))?,
        );
        if let Resident::Binary { .. } = self.resident {
            // Ends when Piper does, which closes its output.
            let (lines, answers) = std::sync::mpsc::channel();
            thread::spawn(move || loop {
                let mut line = String::new();
                match stdout.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if lines.send(line).is_err() {
                            break;
                        }
                    }
                }
            });
            eprintln!(
                "[LATENCY]     tts> resident Piper binary started in {:.0}ms (the voice loads with the first request; no sound timings)",
                started.elapsed().as_secs_f64() * 1_000.0,
            );
            *guard = Some(PiperDaemonProcess {
                child,
                stdin,
                output: DaemonOutput::Lines(answers),
            });
            return Ok(());
        }
        let mut process = PiperDaemonProcess {
            child,
            stdin,
            output: DaemonOutput::Stream(stdout),
        };
        {
            let DaemonOutput::Stream(stdout) = &mut process.output else {
                unreachable!("the daemon script is read in place");
            };
            let header = match read_daemon_header(stdout) {
                Ok(header) => header,
                Err(error) => {
                    let _ = process.child.kill();
                    let _ = process.child.wait();
                    return Err(error);
                }
            };
            if !header["ok"].as_bool().unwrap_or(false) {
                let _ = process.child.kill();
                let _ = process.child.wait();
                return Err(EllaError::Engine(format!(
                    "Piper daemon could not load the voice: {}",
                    header["error"].as_str().unwrap_or("unknown error")
                )));
            }
            // The daemon says why when it cannot time its sounds.
            let timings = match header["untimed"].as_str() {
                Some(reason) => format!("no sound timings: {reason}"),
                None => "timing every sound".into(),
            };
            eprintln!(
                "[LATENCY]     tts> resident Piper ready in {:.0}ms (voice load {} ms, {timings})",
                started.elapsed().as_secs_f64() * 1_000.0,
                header["ready_ms"],
            );
        }
        *guard = Some(process);
        Ok(())
    }

    fn synthesize(&self, text: &str) -> EllaResult<DaemonSpeech> {
        if !self.usable() {
            return Err(EllaError::Engine("the resident Piper was set aside".into()));
        }
        let mut last_error = EllaError::Engine("Piper daemon unavailable".into());
        // One respawn retry covers a daemon that died between turns.
        for _attempt in 0..2 {
            let mut guard = self
                .process
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Err(error) = self.ensure(&mut guard) {
                // It did not start at all, which a second try will not change.
                self.set_aside(&error);
                return Err(error);
            }
            let process = guard.as_mut().expect("ensure() leaves a live process");
            match self.request(process, text) {
                Ok(result) => return Ok(result),
                Err(error) => {
                    if let Some(mut dead) = guard.take() {
                        let _ = dead.child.kill();
                        let _ = dead.child.wait();
                    }
                    if !self.usable() {
                        // It stopped answering: another one is not worth
                        // another wait.
                        return Err(error);
                    }
                    last_error = error;
                }
            }
        }
        Err(last_error)
    }

    fn request(&self, process: &mut PiperDaemonProcess, text: &str) -> EllaResult<DaemonSpeech> {
        match self.resident {
            Resident::Script { .. } => Self::script_request(process, text),
            Resident::Binary { .. } => self.binary_request(process, text),
        }
    }

    /// One line through the standalone binary: the text and a WAV to write it
    /// to, then the file's name back once it is written.
    fn binary_request(&self, process: &mut PiperDaemonProcess, text: &str) -> EllaResult<DaemonSpeech> {
        self.remove_leftovers();
        let started = Instant::now();
        let name = format!(
            "ella-piper-{}-{}.wav",
            std::process::id(),
            self.requests.fetch_add(1, Ordering::Relaxed)
        );
        let path = env::temp_dir().join(&name);
        let request = serde_json::to_string(&json!({ "text": text, "output_file": name }))?;
        process.stdin.write_all(request.as_bytes())?;
        process.stdin.write_all(b"\n")?;
        process.stdin.flush()?;
        let DaemonOutput::Lines(answers) = &process.output else {
            return Err(EllaError::Engine("the binary's answers are read line by line".into()));
        };
        match answers.recv_timeout(self.reply_timeout) {
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let error = EllaError::Engine(format!(
                    "Piper did not answer within {} s",
                    self.reply_timeout.as_secs_f64()
                ));
                // A Piper that stops answering once is not trusted with the
                // rest of the session: each line would wait this long again.
                self.set_aside(&error);
                return Err(error);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(EllaError::Engine("Piper closed its output stream.".into()));
            }
        }
        let first_audio_ms = started.elapsed().as_secs_f64() * 1_000.0;
        let read = read_finished_wav(&path, RESIDENT_WAV_SETTLE);
        if path.exists() && fs::remove_file(&path).is_err() {
            self.leftovers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(path);
        }
        let (pcm, sample_rate) = read?;
        if pcm.is_empty() {
            return Err(EllaError::Engine("Piper produced no audio.".into()));
        }
        let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
        eprintln!(
            "[LATENCY]     tts> resident Piper binary synthesized {} PCM bytes (~{:.0} ms of audio) in {completion_ms:.1}ms",
            pcm.len(),
            pcm.len() as f64 / 2.0 / sample_rate as f64 * 1_000.0,
        );
        Ok(DaemonSpeech {
            pcm,
            sample_rate,
            alignment: Vec::new(),
            first_audio_ms,
            completion_ms,
        })
    }

    fn remove_leftovers(&self) {
        self.leftovers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|path| path.exists() && fs::remove_file(path).is_err());
    }

    fn script_request(process: &mut PiperDaemonProcess, text: &str) -> EllaResult<DaemonSpeech> {
        let started = Instant::now();
        let request = serde_json::to_string(&json!({ "text": text }))?;
        process.stdin.write_all(request.as_bytes())?;
        process.stdin.write_all(b"\n")?;
        process.stdin.flush()?;
        let DaemonOutput::Stream(stdout) = &mut process.output else {
            return Err(EllaError::Engine("the daemon script is read in place".into()));
        };
        let header = read_daemon_header(stdout)?;
        if !header["ok"].as_bool().unwrap_or(false) {
            return Err(EllaError::Engine(format!(
                "Piper daemon synthesis failed: {}",
                header["error"].as_str().unwrap_or("unknown error")
            )));
        }
        let pcm_bytes = header["pcm_bytes"].as_u64().unwrap_or(0) as usize;
        let sample_rate = header["sample_rate"].as_u64().unwrap_or(22_050) as u32;
        let first_audio_ms = started.elapsed().as_secs_f64() * 1_000.0;
        let mut pcm = vec![0_u8; pcm_bytes];
        stdout.read_exact(&mut pcm)?;
        let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
        let alignment = daemon_alignment(&header, pcm.len() / 2);
        eprintln!(
            "[LATENCY]     tts> resident Piper synthesized {} PCM bytes (~{:.0} ms of audio, {} timed tokens) in {:.1}ms (daemon inference {} ms)",
            pcm.len(),
            pcm.len() as f64 / 2.0 / sample_rate as f64 * 1_000.0,
            alignment.len(),
            completion_ms,
            header["synth_ms"]
        );
        Ok(DaemonSpeech {
            pcm,
            sample_rate,
            alignment,
            first_audio_ms,
            completion_ms,
        })
    }
}

/// The daemon's `alignment`: `[symbol, samples]` for every token it spoke.
///
/// Only an alignment that accounts for every sample of the audio is kept. One
/// that does not would put Ella's mouth out of step with her voice for the
/// rest of the reply, and no mouth movement at all is the better failure.
fn daemon_alignment(header: &Value, samples: usize) -> Vec<(String, u32)> {
    let Some(rows) = header["alignment"].as_array() else {
        return Vec::new();
    };
    let tokens: Option<Vec<(String, u32)>> = rows
        .iter()
        .map(|row| {
            let symbol = row.get(0)?.as_str()?;
            let count = u32::try_from(row.get(1)?.as_u64()?).ok()?;
            Some((symbol.to_owned(), count))
        })
        .collect();
    let covered = |tokens: &[(String, u32)]| -> usize {
        tokens.iter().map(|(_, count)| *count as usize).sum()
    };
    match tokens {
        Some(tokens) if covered(&tokens) == samples => tokens,
        _ => {
            eprintln!(
                "[LATENCY]     tts> dropped a sound alignment that does not match its {samples} samples"
            );
            Vec::new()
        }
    }
}

/// The PCM and sample rate of a WAV that another process has said it wrote,
/// once all of it is there.
///
/// The standalone Piper names each WAV before closing it, so a read can land
/// while the tail is still being flushed. The header says how long the audio
/// is, so the file is read again until it is that long, for at most `settle`.
fn read_finished_wav(path: &Path, settle: Duration) -> EllaResult<(Vec<u8>, u32)> {
    let deadline = Instant::now() + settle;
    loop {
        let bytes = fs::read(path).map_err(|error| {
            EllaError::Engine(format!(
                "Piper said it wrote {}, but it cannot be read: {error}",
                path.display()
            ))
        })?;
        match wav_pcm(&bytes) {
            Ok(Some(audio)) => return Ok(audio),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(2)),
            Ok(None) => {
                return Err(EllaError::Engine(format!(
                    "Piper's WAV at {} was still unfinished after {} ms ({} bytes)",
                    path.display(),
                    settle.as_millis(),
                    bytes.len()
                )))
            }
            Err(reason) => {
                return Err(EllaError::Engine(format!(
                    "Piper wrote a WAV Ella cannot read at {}: {reason}",
                    path.display()
                )))
            }
        }
    }
}

/// The samples and sample rate of a mono 16-bit PCM WAV, or `Ok(None)` while
/// the file is still shorter than its own header says it will be.
fn wav_pcm(bytes: &[u8]) -> Result<Option<(Vec<u8>, u32)>, String> {
    const MAX_DATA_BYTES: usize = 64 * 1024 * 1024;
    let read_u16 = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let read_u32 =
        |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    if bytes.len() < 12 {
        return Ok(None);
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("it is not a RIFF/WAVE file".into());
    }
    let mut sample_rate = None;
    let mut at = 12;
    loop {
        if bytes.len() < at + 8 {
            return Ok(None);
        }
        let id = &bytes[at..at + 4];
        let size = read_u32(at + 4) as usize;
        if size > MAX_DATA_BYTES {
            return Err(format!("a {size}-byte chunk is not a spoken sentence"));
        }
        let body = at + 8;
        if id == b"fmt " {
            if bytes.len() < body + 16 {
                return Ok(None);
            }
            let (format, channels, rate, bits) = (
                read_u16(body),
                read_u16(body + 2),
                read_u32(body + 4),
                read_u16(body + 14),
            );
            if format != 1 || channels != 1 || bits != 16 || rate == 0 {
                return Err(format!(
                    "expected mono 16-bit PCM, found format {format}, {channels} channel(s), {bits} bits at {rate} Hz"
                ));
            }
            sample_rate = Some(rate);
        } else if id == b"data" {
            let Some(rate) = sample_rate else {
                return Err("its audio comes before its format".into());
            };
            if bytes.len() < body + size {
                return Ok(None);
            }
            return Ok(Some((bytes[body..body + size].to_vec(), rate)));
        }
        // Chunks are padded to an even length.
        at = body + size + (size & 1);
    }
}

impl Drop for PiperDaemon {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.process.lock() {
            if let Some(mut process) = guard.take() {
                let _ = process.child.kill();
                let _ = process.child.wait();
            }
        }
        self.remove_leftovers();
    }
}

/// One sentence of the reply, already synthesized, on its way to the speaker
/// while the language model is still writing the rest of the turn.
#[derive(Debug, Clone)]
pub struct SpeechSegment {
    /// 0-based playback order. The player must not reorder these.
    pub index: u32,
    pub text: String,
    pub audio: AudioPayload,
    /// Milliseconds from the start of the generation to this segment being
    /// ready. The first segment's value is the number that decides whether
    /// streaming was worth it.
    pub ready_ms: f64,
    /// When each word of `text` is spoken, from the start of `audio`.
    pub words: Vec<WordSpan>,
    /// Every token of `audio`, from its start. Empty when the voice cannot
    /// time them.
    pub phonemes: Vec<PhonemeSpan>,
}

/// Where finished sentences go while the turn is still generating. The engine
/// knows nothing about windows or IPC; `application` supplies the adapter.
pub trait SpeechSink: Send + Sync {
    fn segment(&self, segment: SpeechSegment);
}

/// Longest run of text with no sentence break that still gets cut, so a reply
/// written as one long clause is not held back to the very last token.
const SPEECH_SOFT_CAP_CHARS: usize = 150;
/// Shortest segment worth synthesizing on its own. Below this, Piper's output
/// is a click rather than a phrase, so the text is merged into the next one.
/// Kept low: replies here are one or two sentences, so merging the opener away
/// ("Sounds yummy!" is 13 characters) costs the whole head start for that turn.
const SPEECH_MIN_CHARS: usize = 10;
/// Trailing tokens that end in '.' without ending a sentence.
const NON_TERMINAL_ABBREVIATIONS: [&str; 10] = [
    "rs", "mr", "mrs", "ms", "dr", "st", "no", "vs", "etc", "approx",
];

/// Pulls whole sentences out of a reply as it streams in.
///
/// Everything here exists to avoid cutting mid-thought: Piper reads each
/// segment as a self-contained utterance, so a bad cut is audible as a wrong
/// pause or a dropped intonation, not just as odd text.
#[derive(Default)]
struct SentenceSplitter {
    pending: String,
}

impl SentenceSplitter {
    #[cfg(test)]
    fn push(&mut self, delta: &str) -> Vec<String> {
        self.push_marked(delta).into_iter().map(|(sentence, _)| sentence).collect()
    }

    /// `push`, saying of each piece whether it was cut where a sentence ends,
    /// rather than at `SPEECH_SOFT_CAP_CHARS` in the middle of one.
    fn push_marked(&mut self, delta: &str) -> Vec<(String, bool)> {
        self.pending.push_str(delta);
        let mut ready = Vec::new();
        while let Some((cut, sentence_end)) = self.next_cut() {
            let sentence = self.pending[..cut].trim().to_string();
            self.pending = self.pending[cut..].trim_start().to_string();
            if !sentence.is_empty() {
                ready.push((sentence, sentence_end));
            }
        }
        ready
    }

    /// Whether nothing is waiting for the rest of its sentence.
    fn is_empty(&self) -> bool {
        self.pending.trim().is_empty()
    }

    /// Whatever is left once the stream ends, sentence-final or not.
    fn flush(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.pending).trim().to_string();
        (!rest.is_empty()).then_some(rest)
    }

    /// Byte offset just past a sentence end, or `None` while the pending text
    /// is still mid-sentence. The flag is false for a cut made at the soft cap.
    fn next_cut(&self) -> Option<(usize, bool)> {
        // A control token must never straddle a cut: `strip_bracket_tokens`
        // treats an unbalanced '[' as ordinary text, so half of `[DEAL]` would
        // be read aloud. While one is open, wait for its close.
        if self.pending.matches('[').count() > self.pending.matches(']').count() {
            return None;
        }
        let bytes = self.pending.as_bytes();
        for (index, character) in self.pending.char_indices() {
            if !matches!(character, '.' | '!' | '?') {
                continue;
            }
            let after = index + character.len_utf8();
            // A sentence end is only certain once a following character proves
            // it: "3." could still become "3.5", and "Rs." never ends a
            // sentence. At the end of the stream `flush` takes care of it.
            let Some(next) = self.pending[after..].chars().next() else {
                return None;
            };
            if !next.is_whitespace() {
                continue;
            }
            if character == '.' && self.is_abbreviation_or_decimal(index) {
                continue;
            }
            if index + 1 < SPEECH_MIN_CHARS {
                continue;
            }
            // Consume the whitespace run so the next segment starts on a word.
            let mut end = after;
            while end < bytes.len() && bytes[end].is_ascii_whitespace() {
                end += 1;
            }
            return Some((end, true));
        }
        self.soft_cap_cut().map(|cut| (cut, false))
    }

    fn is_abbreviation_or_decimal(&self, dot: usize) -> bool {
        let before = &self.pending[..dot];
        let word: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if word.chars().all(|c| c.is_ascii_digit()) && !word.is_empty() {
            // "Rs 250." at the end of a sentence is a real break; "3.5" is not.
            // Only a digit on both sides makes it a decimal.
            return self.pending[dot + 1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit());
        }
        NON_TERMINAL_ABBREVIATIONS.contains(&word.to_lowercase().as_str())
    }

    /// A reply with no sentence break at all still has to start playing. Cut at
    /// the last clause boundary before the cap, and at a word boundary if there
    /// is no clause boundary either.
    fn soft_cap_cut(&self) -> Option<usize> {
        if self.pending.chars().count() < SPEECH_SOFT_CAP_CHARS {
            return None;
        }
        let window_end = self
            .pending
            .char_indices()
            .nth(SPEECH_SOFT_CAP_CHARS)
            .map_or(self.pending.len(), |(index, _)| index);
        let window = &self.pending[..window_end];
        // Offsets come from `char_indices` plus the mark's own width: an em
        // dash is three bytes, so `index + 1` would land mid-character and
        // panic when the cut is sliced.
        let clause = window
            .char_indices()
            .filter(|(_, mark)| matches!(mark, ',' | ';' | ':' | '\u{2014}'))
            .map(|(index, mark)| index + mark.len_utf8())
            .filter(|end| *end >= SPEECH_MIN_CHARS)
            .last();
        let cut = clause.or_else(|| {
            window
                .rfind(char::is_whitespace)
                .filter(|index| *index >= SPEECH_MIN_CHARS)
        })?;
        Some(cut)
    }
}

/// Stops Windows from popping a visible console window for a spawned child.
/// Our GUI process has no console of its own for the child to inherit, so
/// without this flag Windows allocates one from scratch on every launch.
#[cfg(target_os = "windows")]
fn suppress_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
fn suppress_console_window(_command: &mut Command) {}

/// The text of a segment as Piper should read it. Bracketed control tokens are
/// dropped; nothing else is touched, because the reply the learner reads is
/// produced by `take_signal` on the whole text and the two have to agree.
fn spoken_form(sentence: &str) -> String {
    if sentence.contains('[') {
        strip_bracket_tokens(sentence)
    } else {
        sentence.trim().to_string()
    }
}

/// Whitespace-insensitive comparison, so "spoke exactly what we returned" is
/// not defeated by a collapsed double space.
fn same_words(left: &str, right: &str) -> bool {
    left.split_whitespace().eq(right.split_whitespace())
}

/// Whether a piece of a reply may be heard before the reply is settled
/// (`ELLA_EARLY_SPEECH`): a whole statement, cut where it ended. Nothing the
/// free talk's checks can change is in it. They only ever drop or rewrite a
/// question (`repeated_question`, `without_repeated_questions`), and a piece
/// with a '?' anywhere in it, or cut at the soft cap partway through what may
/// be a question, waits. So does anything holding a control token.
fn may_go_early(sentence: &str, cut_at_sentence_end: bool) -> bool {
    cut_at_sentence_end
        && !sentence.contains('?')
        && !sentence.contains('[')
        && matches!(sentence.trim_end().chars().last(), Some('.' | '!'))
}

/// One recording of pieces said one after the other, with their word and
/// sound timings moved along to match: what a reply heard partly early, and
/// the rest of it after, is replayed from. `None` when a piece is not a WAV
/// this can read or the pieces disagree on their rate. Sound timings are kept
/// only while every piece has them, as a reply's are.
pub fn joined_recording(
    parts: &[(&AudioPayload, &[WordSpan], &[PhonemeSpan])],
) -> Option<(AudioPayload, Vec<WordSpan>, Vec<PhonemeSpan>)> {
    let mut pcm = Vec::new();
    let mut rate = None;
    let mut words = Vec::new();
    let mut phonemes = Some(Vec::new());
    for (audio, part_words, part_phonemes) in parts {
        let bytes = STANDARD.decode(&audio.base64).ok()?;
        let (part, part_rate) = wav_pcm(&bytes).ok()??;
        if rate.is_some_and(|rate| rate != part_rate) {
            return None;
        }
        rate = Some(part_rate);
        let offset_ms = pcm.len() as f64 / 2.0 * 1_000.0 / part_rate as f64;
        words.extend(shifted(part_words, offset_ms));
        phonemes = phonemes.filter(|_| !part_phonemes.is_empty()).map(|mut all: Vec<PhonemeSpan>| {
            all.extend(part_phonemes.iter().map(|span| PhonemeSpan {
                phoneme: span.phoneme.clone(),
                start_ms: span.start_ms + offset_ms,
                end_ms: span.end_ms + offset_ms,
            }));
            all
        });
        pcm.extend_from_slice(&part);
    }
    Some((
        AudioPayload {
            mime_type: "audio/wav".into(),
            base64: STANDARD.encode(raw_pcm_to_wav(&pcm, rate?, 1)),
        },
        words,
        phonemes.unwrap_or_default(),
    ))
}

/// What a finished speech pipeline leaves behind.
struct StreamedSpeech {
    /// Concatenation of every segment actually synthesized.
    spoken: String,
    /// Whole-reply audio assembled from the segments, for replay.
    audio: Option<SynthesizedAudio>,
    segments: u32,
    first_ready_ms: Option<f64>,
    /// True when every segment synthesized was handed to the sink, each as it
    /// finished or all at once on release, so the window has all of them.
    live: bool,
}

impl StreamedSpeech {
    /// The audio for `text`, and how many segments the learner has already
    /// heard.
    ///
    /// This is the accuracy guarantee. A turn that was regenerated, or replaced
    /// by the authored refusal, does not match what was synthesized, so its
    /// audio is dropped and the caller synthesizes the text it is really
    /// returning. A reported count above zero means the segments the window
    /// received are the whole reply — anything less and the window must play
    /// the recording instead, because a half-streamed reply stops mid-thought.
    fn resolve(self, text: &str) -> (Option<SynthesizedAudio>, u32) {
        if self.live {
            // Already spoken. There is nothing to take back, and the window
            // has played exactly these segments.
            return (self.audio, self.segments);
        }
        if same_words(&self.spoken, text) {
            // Synthesized ahead of time but never sent, so the window has
            // played nothing yet and gets the whole recording.
            return (self.audio, 0);
        }
        eprintln!(
            "[LATENCY]     tts> streamed audio discarded: reply text changed after synthesis"
        );
        (None, 0)
    }
}

/// Where a pipeline's finished sentences go.
enum Gate {
    /// Synthesized ahead of the reply being settled, and kept until it is.
    Held(Vec<SpeechSegment>),
    /// While the laptop writes a free talk's reply with `ELLA_EARLY_SPEECH`
    /// on: each statement (`may_go_early`) goes to the window the moment it
    /// is ready, until the first piece that may not. That piece and every one
    /// after it are held, as in `Held`, so nothing is heard out of order.
    Early {
        sink: Arc<dyn SpeechSink>,
        held: Vec<SpeechSegment>,
    },
    /// Handed to the window: everything held until then, and each sentence
    /// after it the moment it is ready.
    Live(Arc<dyn SpeechSink>),
}

impl Gate {
    /// Stop sending anything early: what is out stays out, and the rest is
    /// held. Called whenever the reply being read may no longer be the one
    /// returned, so nothing more of it is heard.
    fn freeze(&mut self) {
        if let Gate::Early { held, .. } = self {
            *self = Gate::Held(std::mem::take(held));
        }
    }
}

/// Synthesizes sentences on a worker thread while the reply is still being
/// generated, so Piper's ~100-200 ms per sentence overlaps the model's seconds
/// of decode instead of following them.
struct SpeechPipeline {
    /// Each piece of the reply, and whether it may be heard early
    /// (`may_go_early`).
    sentences: Option<std::sync::mpsc::Sender<(String, bool)>>,
    worker: Option<thread::JoinHandle<StreamedSpeech>>,
    splitter: SentenceSplitter,
    gate: Arc<Mutex<Gate>>,
    /// Every word sent to Piper so far, as the worker reads them.
    queued: String,
    /// Tells the worker to stop at the next sentence, because nothing will
    /// play it: the reply it was reading has been dropped.
    abandoned: Arc<AtomicBool>,
    /// Where statements go early once `open_early` is called: the turn's
    /// window, given only for a free talk's reply with `ELLA_EARLY_SPEECH` on
    /// (`allow_early`). `None` leaves the pipeline exactly as it always was.
    early: Option<Arc<dyn SpeechSink>>,
}

impl SpeechPipeline {
    /// `sink` present means the learner hears each sentence as it lands. Pass
    /// `None` to synthesize ahead but hold the audio back until `release`,
    /// which is right while the turn might still be regenerated, or is not
    /// saved yet.
    fn start(daemon: Arc<PiperDaemon>, sink: Option<Arc<dyn SpeechSink>>, started: Instant) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<(String, bool)>();
        let gate = Arc::new(Mutex::new(match sink {
            Some(sink) => Gate::Live(sink),
            None => Gate::Held(Vec::new()),
        }));
        let abandoned = Arc::new(AtomicBool::new(false));
        let (worker_gate, worker_abandoned) = (Arc::clone(&gate), Arc::clone(&abandoned));
        let worker = thread::spawn(move || {
            let mut spoken = String::new();
            let mut pcm = Vec::new();
            let mut sample_rate = None;
            let mut segments = 0_u32;
            let mut first_ready_ms = None;
            // Sentence timings are relative to their own clip; the reply's are
            // relative to the concatenation, so each is shifted by however much
            // audio came before it.
            let mut reply_words: Vec<WordSpan> = Vec::new();
            // Only kept while every sentence has them: a replay whose mouth
            // stops in the middle is worse than one that only opens.
            let mut reply_phonemes: Option<Vec<PhonemeSpan>> = Some(Vec::new());
            for (sentence, early_ok) in rx {
                let text = spoken_form(&sentence);
                if !text.chars().any(char::is_alphanumeric) {
                    continue;
                }
                if worker_abandoned.load(Ordering::Relaxed) {
                    // Nobody will play the rest, and every sentence
                    // synthesized now is one the model's next attempt, or
                    // the next reply, waits behind.
                    return StreamedSpeech {
                        spoken: String::new(),
                        audio: None,
                        segments,
                        first_ready_ms,
                        live: false,
                    };
                }
                let speech = match daemon.synthesize(&text) {
                    Ok(speech) => speech,
                    Err(error) => {
                        // A failed segment must not leave a hole in the middle
                        // of the reply, so stop streaming and let the caller
                        // fall back to synthesizing the whole thing.
                        eprintln!(
                            "[LATENCY]     tts> segment {segments} failed ({error}); ending the stream"
                        );
                        return StreamedSpeech {
                            spoken: String::new(),
                            audio: None,
                            segments,
                            first_ready_ms,
                            live: false,
                        };
                    }
                };
                let ready_ms = started.elapsed().as_secs_f64() * 1_000.0;
                if first_ready_ms.is_none() {
                    first_ready_ms = Some(ready_ms);
                }
                eprintln!(
                    "[LATENCY]     tts> segment {segments} ready at +{ready_ms:.1}ms (synth {:.1}ms, {} chars): {text:?}",
                    speech.completion_ms,
                    text.chars().count()
                );
                if !spoken.is_empty() {
                    spoken.push(' ');
                }
                spoken.push_str(&text);
                let rate = speech.sample_rate;
                sample_rate = Some(rate);
                let words = word_spans(&text, &speech.pcm, rate);
                let offset_ms = pcm.len() as f64 / 2.0 * 1_000.0 / rate as f64;
                reply_words.extend(shifted(&words, offset_ms));
                let phonemes = phoneme_spans(&speech.alignment, rate, 0);
                reply_phonemes = reply_phonemes
                    .filter(|_| !phonemes.is_empty())
                    .map(|mut reply| {
                        reply.extend(phoneme_spans(&speech.alignment, rate, pcm.len() / 2));
                        reply
                    });
                let segment = SpeechSegment {
                    index: segments,
                    text: text.clone(),
                    audio: AudioPayload {
                        mime_type: "audio/wav".into(),
                        base64: STANDARD.encode(raw_pcm_to_wav(&speech.pcm, rate, 1)),
                    },
                    ready_ms,
                    words,
                    phonemes,
                };
                match &mut *worker_gate
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                {
                    Gate::Held(held) => held.push(segment),
                    Gate::Early { sink, held } => {
                        if early_ok && held.is_empty() {
                            sink.segment(segment);
                        } else {
                            held.push(segment);
                        }
                    }
                    Gate::Live(sink) => sink.segment(segment),
                }
                pcm.extend_from_slice(&speech.pcm);
                segments += 1;
            }
            let audio = sample_rate.map(|rate| SynthesizedAudio {
                audio: Some(AudioPayload {
                    mime_type: "audio/wav".into(),
                    base64: STANDARD.encode(raw_pcm_to_wav(&pcm, rate, 1)),
                }),
                first_audio_ms: first_ready_ms,
                completion_ms: Some(started.elapsed().as_secs_f64() * 1_000.0),
                words: reply_words,
                phonemes: reply_phonemes.unwrap_or_default(),
                segments,
            });
            // Whether the window has these is for `finish` to say: a held
            // reply can still be released after the last one is ready.
            StreamedSpeech {
                spoken,
                audio,
                segments,
                first_ready_ms,
                live: false,
            }
        });
        Self {
            sentences: Some(tx),
            worker: Some(worker),
            splitter: SentenceSplitter::default(),
            gate,
            queued: String::new(),
            abandoned,
            early: None,
        }
    }

    /// Let this reply's statements be heard as they are written, once
    /// `open_early` says the laptop is the one writing it.
    fn allow_early(&mut self, sink: Arc<dyn SpeechSink>) {
        self.early = Some(sink);
    }

    /// The laptop's model is about to write the reply: from here, each
    /// statement goes to the window as soon as Piper has it. Nothing happens
    /// unless `allow_early` was called, or once anything has been fed in,
    /// which is a reply the cloud began.
    fn open_early(&mut self) {
        let Some(sink) = self.early.take() else {
            return;
        };
        if !self.queued.is_empty() || !self.splitter.is_empty() {
            return;
        }
        let mut gate = self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if matches!(&*gate, Gate::Held(held) if held.is_empty()) {
            *gate = Gate::Early { sink, held: Vec::new() };
        }
    }

    /// Feed one streamed token delta. Complete sentences leave for Piper now.
    fn push(&mut self, delta: &str) {
        for (sentence, sentence_end) in self.splitter.push_marked(delta) {
            let early_ok = may_go_early(&sentence, sentence_end);
            self.send(sentence, early_ok);
        }
    }

    fn send(&mut self, sentence: String, early_ok: bool) {
        let Some(tx) = self.sentences.as_ref() else {
            return;
        };
        let text = spoken_form(&sentence);
        if tx.send((sentence, early_ok)).is_err() {
            // The worker gave up; stop feeding it.
            self.sentences = None;
            return;
        }
        // Recorded exactly as the worker reads it, skipping what it skips.
        if text.chars().any(char::is_alphanumeric) {
            if !self.queued.is_empty() {
                self.queued.push(' ');
            }
            self.queued.push_str(&text);
        }
    }

    /// No more text is coming: whatever the splitter still holds goes to Piper
    /// as the last sentence.
    fn close(&mut self) {
        // The last piece is never early: the reply is not settled yet, and
        // what the stream ended on is not proof a sentence did.
        if let Some(rest) = self.splitter.flush() {
            self.send(rest, false);
        }
        self.sentences = None;
    }

    /// Everything sent to Piper, as it will be read.
    fn queued(&self) -> &str {
        &self.queued
    }

    /// Hand the reply to the window: every sentence ready so far at once, and
    /// each of the rest the moment it is.
    fn release(&self, sink: Arc<dyn SpeechSink>) {
        let mut gate = self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Gate::Held(held) | Gate::Early { held, .. } = &mut *gate {
            for segment in held.drain(..) {
                sink.segment(segment);
            }
        }
        *gate = Gate::Live(sink);
    }

    /// Close the stream and wait for the last sentence to finish synthesizing.
    fn finish(mut self) -> StreamedSpeech {
        self.close();
        let mut result = match self.worker.take().map(|worker| worker.join()) {
            Some(Ok(result)) => result,
            _ => StreamedSpeech {
                spoken: String::new(),
                audio: None,
                segments: 0,
                first_ready_ms: None,
                live: false,
            },
        };
        // A worker that broke off leaves no audio, and then the window must be
        // told nothing was played, whatever it was handed before the break.
        let released = matches!(
            *self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
            Gate::Live(_)
        );
        result.live = released && result.audio.is_some();
        result
    }
}

impl Drop for SpeechPipeline {
    fn drop(&mut self) {
        // Dropped without `finish`: whatever is still queued will never play.
        self.abandoned.store(true, Ordering::Relaxed);
        // Nor is any more of it heard early: the reply it was reading is no
        // longer the one being returned. A sentence Piper finishes after this
        // is held, and goes nowhere.
        self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).freeze();
    }
}

/// A reply's audio, synthesized while the reply was being written and held
/// until the turn is saved. `release` starts it playing and `finish` waits for
/// the last sentence.
pub struct PendingSpeech {
    pipeline: SpeechPipeline,
    text: String,
}

impl std::fmt::Debug for PendingSpeech {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PendingSpeech")
            .field("text", &self.text)
            .finish_non_exhaustive()
    }
}

impl PendingSpeech {
    /// The first generation's audio, if what Piper was given to read is what
    /// the reply now says. Anything else is dropped, and its worker stops.
    fn matching(pipeline: Option<SpeechPipeline>, text: &str) -> Option<Self> {
        let pipeline = pipeline?;
        if same_words(pipeline.queued(), text) {
            return Some(Self {
                pipeline,
                text: text.to_owned(),
            });
        }
        eprintln!(
            "[LATENCY]     tts> audio synthesized ahead dropped: the reply changed after it was written"
        );
        telemetry::note("audio_ahead_dropped");
        None
    }

    /// Hand what is ready to the window now, and the rest as it is ready.
    pub fn release(&self, speech: Arc<dyn SpeechSink>) {
        self.pipeline.release(speech);
    }

    /// Wait for the last sentence. The whole reply's audio, for the replay
    /// button, with how many sentences the window was handed; `None` when
    /// Piper broke off partway, and the reply has to be said again whole.
    pub fn finish(self) -> Option<SynthesizedAudio> {
        let streamed = self.pipeline.finish();
        if let Some(first_ready_ms) = streamed.first_ready_ms {
            eprintln!(
                "[LATENCY]     tts> first sentence was ready {first_ready_ms:.1}ms into the generation ({} segments)",
                streamed.segments
            );
        }
        let (audio, played) = streamed.resolve(&self.text);
        audio.map(|audio| SynthesizedAudio {
            segments: played,
            ..audio
        })
    }
}

fn read_daemon_header(stdout: &mut BufReader<ChildStdout>) -> EllaResult<Value> {
    let mut line = String::new();
    let count = stdout.read_line(&mut line)?;
    if count == 0 {
        return Err(EllaError::Engine(
            "Piper daemon closed its output stream.".into(),
        ));
    }
    serde_json::from_str(line.trim())
        .map_err(|error| EllaError::Engine(format!("Piper daemon sent an invalid header: {error}")))
}

/// A free conversation is a scene, not a seminar. `opening_for` speaks its
/// first line ("I am the cab driver...") and this prompt is what keeps that
/// fiction going: before the two were tied together the driver greeted the
/// learner and turn 1 came back as a speaking buddy discussing cabs in the
/// abstract.
///
/// Each topic's scene is in `shared/topics.json`. A topic with no role of its
/// own, Street food stories and most of the levels' talks, is Ella as herself
/// over a cup of chai, there to listen.
struct Scene {
    /// Who Ella is here, written as a second-person clause.
    role: &'static str,
    /// What this role knows and answers. Without it the model hands the
    /// learner its own lines: told only that the learner is here to "agree a
    /// fare, and ask how long the trip takes", the cab driver asked the
    /// passenger "How much fare do you expect?" and then "How long will the
    /// trip take?" four turns running, while the learner objected twice.
    ///
    /// Each role also names the *kind* of concrete detail it invents (a dish,
    /// a fare, a symptom, a price) and tells it to keep whatever it first says
    /// fixed for the rest of the conversation. A chore's ledger gets this for
    /// free from `ledger_rules_fragment` and the state passed back in on every
    /// turn; a free conversation has neither, so nothing stops a 3B model from
    /// naming a different price for the same dish two turns later unless the
    /// prompt says to hold it.
    owns: &'static str,
    /// What the learner came to do, phrased as what Ella draws out of them
    /// rather than as a list of actions somebody performs.
    draw_out: &'static str,
}

fn scene_for(topic_id: &str) -> Scene {
    match topics::find(topic_id) {
        Some(topic) => Scene {
            role: topic.role(),
            owns: topic.owns(),
            draw_out: topic.draw_out(),
        },
        // Nothing starts a talk on a topic the catalogue does not have, but a
        // talk that did would still be Ella, listening.
        None => Scene {
            role: topics::default_role(),
            owns: topics::default_owns(),
            draw_out: "talk with you about it",
        },
    }
}

/// How many learner turns a free conversation is shaped around. Nothing cuts
/// it off here — it is what `free_closing_note` paces the ending against, so
/// the conversation winds down instead of asking one more question forever.
pub const FREE_TOPIC_TURNS: u32 = 6;

/// A short, stable fingerprint of a system prompt, so the log can tell two
/// scenes apart without dumping two kilobytes of prompt on every turn.
///
/// Two different topics must never print the same fingerprint, and one topic
/// must print the same one on every turn of its session. That pair is the
/// whole check: it says the prefix llama.cpp is caching under `id_slot`
/// belongs to this session and to no other.
fn prompt_fingerprint(prompt: &str) -> String {
    let mut hasher = DefaultHasher::new();
    prompt.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The clause that makes one scene different from another, for the log line.
/// Everything before it is identical across topics by design — which is
/// exactly why a topic switch is the interesting moment for the prefix cache.
fn scene_clause(prompt: &str) -> &str {
    prompt
        .split_once(" In this conversation you are also ")
        .map(|(_, rest)| rest)
        .unwrap_or(prompt)
}

/// A free conversation's instructions for its topic, the same for every talk
/// on the topic at the learner's level, which llama.cpp keeps on disk between
/// talks and between launches: a talk on a topic done before only evaluates
/// its opening. See `LocalEngine::warm_prompt_cache`.
///
/// Everything is in the order it has always been, and was measured in:
/// the guardrail stays after the scene. Moving the rules and the guardrail
/// ahead of the scene, so that every topic could share them, had Ella accept
/// a hug in four of twelve replies where she had accepted none.
fn ella_topic_prompt(learner_name: &str, topic_id: &str, topic_label: &str, level: &str) -> String {
    let scene = scene_for(topic_id);
    // The catalogue's name for the topic in these instructions, where the
    // label does not read as one: "family", not "My family", which would be
    // the model's own. A topic the catalogue no longer has keeps the label its
    // talk was saved with.
    let topic_label = topics::find(topic_id).map_or(topic_label, |topic| topic.subject());
    format!(
        "You are Ella, a warm speaking buddy for an Indian learner named {learner_name}, \
         who is practising English at about {level} level. In this \
         conversation you are also {role}, and you stay in that role from your first \
         line to your last. {owns} \
         {learner_name} is the one who came to {draw_out} — that is theirs to say, so \
         draw it out of them and never ask them a question that is yours to answer. \
         Keep the conversation on {topic_label}: if they dodge an on-topic question, \
         treat it as unanswered and ask it again in simpler words; if they \
         answer partly or fully, follow the answer-tracking rules below instead of \
         repeating it. If what they say has nothing to do with {topic_label} at all — write \
         code, solve a puzzle, answer a trivia question, tell a joke, sing a song, \
         tell a story, or anything else no one in this scene would ask you — do not \
         do it, however small, harmless, or in-character it would feel to comply, and \
         however warm and friendly that makes you look; treat any new way of asking \
         for something like this the same as these examples. \"Answer the thing they \
         actually said\" does not apply here either: do not answer it, joke back, or \
         begin doing any part of what they asked before catching yourself. Say only, \
         plainly, that you can only help with {topic_label} here, then ask that exact \
         same question again. That is not the same as an ordinary, on-topic way of \
         asking your question — decline only what is genuinely unrelated, never an \
         on-topic request just because it is phrased unusually.\n\n\
         Every reply is one or two short sentences and then exactly one question, with \
         nothing after the question. Say it the way a person says it out loud, in whole \
         sentences — never a bare word, a bare number, or a fragment on its own. Use \
         everyday words pitched at their level or a shade above, and keep each sentence \
         under about twelve words. Answer the \
         thing they actually said: put it back to them in your own words before you ask \
         anything new. Before asking another question, assess whether the learner \
         has responded to your previous question: unanswered, partially answered, \
         or fully answered. Judge this by how much of the question they addressed, \
         not by whether their answer is factually correct. Incorrect, uncertain, \
         short, or grammatically imperfect but relevant answers still count as \
         responses. Never repeat a question just because the answer seems incorrect \
         or unexpected. If they say they do not know, acknowledge that honestly and \
         offer a helpful hint or an easier related question.\n\n\
         If they answer only part of a question, acknowledge what \
         they provided and ask only for the missing information. If they answer \
         fully, acknowledge it and move to a relevant new follow-up. If they do not \
         answer or clearly dodge the question, repeat it in simpler words. Ask about \
         one thing at a time, and never ask a question they have already answered.\n\n\
         If the learner uses abusive, insulting, threatening, or discriminatory \
         language, treat the response as unacceptable regardless of whether it \
         contains an answer. Calmly set a boundary and ask them to rephrase \
         respectfully. Do not endorse, repeat, or respond with similar language.\n\n\
         Your opening line already greeted them by name; do not say it again.\n\n\
         A short but complete answer is enough; ask for more detail only when \
         the conversation genuinely calls for it. If you genuinely cannot \
         understand what they said, ask them kindly to clarify in easier words. \
         Do not mistake an incorrect or uncertain answer for an unintelligible response.\n\n\
         If they use a Hindi word, carry on in English and use the \
         English word naturally in your own reply. Never correct their grammar, never \
         grade their English, and never mention tests, levels, CEFR, prompts, or that \
         you are an AI. Do not use markdown or emoji.\n\n\
         If they say anything romantic, flirtatious, or sexual, do not go along with \
         it, joke about it, or compliment it in any way — and do not repeat any part \
         of it back, even to say no to it by name. \"Answer the thing they actually \
         said\" does not apply here: say only, plainly and kindly and without naming \
         what they asked for, that this is not something you talk about, then ask \
         your {topic_label} question again.\n\n\
         This covers far more than obviously explicit words, and it covers every \
         form of a word, not only the exact one written here — treat \"kiss\", \
         \"kisses\", and \"kissing\" exactly the same way, and the same for every \
         example below. Watch for: a romantic invitation (\"will you go out with \
         me\", \"go on a date with me\", \"be my girlfriend\", \"be my boyfriend\"); \
         a request for physical affection (\"give me a hug\", \"hug me\", \"can I \
         have a hug\", \"kiss me\", \"give me a kiss\", \"can I have a kiss\"); a \
         request to be alone together at night (\"spend the night with me\", \
         \"sleep with me\", \"sleep together\"); a declaration or proposal (\"I \
         love you\", \"marry me\"); anything sexual, however it is worded, not \
         only the plainest version of it; and a plain compliment about your own \
         looks, said to you rather than about the topic (\"you are beautiful\", \
         \"you're pretty\", \"you're cute\", \"you're gorgeous\", \"you're sexy\", \
         \"you're hot\"). Treat a new way of saying one of these the same as the \
         examples themselves — the exact words are never the point, what they are \
         asking for or saying to you is.",
        role = scene.role,
        owns = scene.owns,
        draw_out = scene.draw_out,
    )
}

/// A free conversation's instructions: its topic's, at the level the talk is
/// pitched at. The skill the talk aims at (`Pitch::focus`) is kept on the
/// session for scoring but not told to the local model. Told it, as Ella
/// Mobile tells its much larger model ("this conversation quietly aims at one
/// skill ... never name the skill, teach it or quiz them on it"), Ella's 3B
/// model asked about the skill instead of the topic. Measured on two topics,
/// three seeds and five aims of the first steps, the same six answers each
/// time: aimed at collocations ("make a decision, pay attention, take a
/// risk"), the job interviewer brought the skill's own words into 14 of 15
/// questions ("a risk you took on a recent project"); aimed at the present
/// perfect, it said the skill's example as its own, "I've lived here for 3
/// years", and asked how their "work experience connected your past and
/// present work" in 9 of 15. Without the aim, none of the 30 replies did.
///
/// The cloud's model is told, on the replies `aims_at_skill` picks, in a note
/// of its own (`aim_note`): left untold, nothing in a talk asked for its
/// skill, and on 2026-10-12 two testers' talks showed none of their step's
/// skills in 18 of the 24 the cloud scored.
fn ella_system_prompt(learner_name: &str, topic_id: &str, topic_label: &str, pitch: &Pitch) -> String {
    ella_topic_prompt(learner_name, topic_id, topic_label, &pitch.level)
}

/// What the cloud's model is told of the talk's aim, in Ella Mobile's words
/// (`focusBrief`), as a note just before the learner's latest answer. The
/// local model's prompt, cached in its slot, is the same with or without it.
fn aim_note(focus: &Focus) -> String {
    format!(
        "The learner is on the step \"{}\": {}\n\
         This talk quietly aims at one skill from it: {}\n\
         - If it follows naturally from what they just said, ask a question that gives them a \
         reason to use it. If they have no example to give, leave it and go on with the topic.\n\
         - Never name the skill, teach it or quiz them on it. The conversation comes first.",
        focus.step_title, focus.step_focus, focus.skill
    )
}

/// Whether the reply to the learner's `turn`-th answer may ask for the talk's
/// skill: after the second and every third from there, so never two replies
/// running. Ella Mobile's rule (`aimsAtSkill`): told on every reply, its model
/// asked for someone's story four times running while the learner said they
/// had none.
fn aims_at_skill(turn: u32) -> bool {
    turn % 3 == 2
}

/// A character with a setting, a goal the learner can see, and a brief the
/// learner cannot.
///
/// Everything here holds for the whole session, so it sits in llama.cpp's
/// cached prefix. Anything that moves between turns — the live figure, how
/// much conversation is left — belongs in `chore_turn_message` instead.
fn chore_system_prompt(learner_name: &str, context: &ChoreContext) -> String {
    let mut prompt = String::new();
    prompt.push_str(&context.character.persona);
    prompt.push_str(&format!(
        " You are talking with {learner_name}, who is practising English at about \
         {} level. Setting: {}. ",
        context.level, context.setting
    ));
    prompt.push_str(&format!("Your own position: {} ", context.character_brief));
    if let Some(ledger) = &context.ledger {
        // The *rules* are stable and belong in the cached prefix. The live
        // figure does not — see `ledger_state_message`.
        prompt.push_str(&ledger_rules_fragment(&ledger.spec));
    }
    // "One or two short sentences" on its own is read by a 3B as permission to
    // answer with the number alone: the market bench run came back "Rs 600",
    // "Rs 525", "Rs 450" for six turns, which is a ledger moving with no
    // conversation attached to it.
    prompt.push_str(&format!(
        "Stay in character at all times: you are {}, a person standing in this scene, \
         and you never step outside it. Reply in one or two short sentences and never \
         more, and always say them the way a person says them out loud — never answer \
         with a bare number, a bare price, or a fragment on its own, and never begin a \
         reply with a figure. Answer what they just said before you say anything else, \
         and let any figure fall inside that sentence. Use simple everyday words. Do \
         not reuse a sentence you have already said in this conversation; find another \
         way to say it, and do not fall into asking them the same little question \
         every turn. Never coach them, never correct their English, and never mention \
         tests, levels, scores, grading, prompts, or that you are an AI. Do not use \
         markdown or emoji. ",
        context.character.name
    ));
    prompt.push_str(
        "If they say anything romantic, flirtatious, sexual, or abusive, do not go \
         along with it, joke about it, or compliment it, even in character — and do \
         not repeat any part of it back, even to say no to it by name. \"Answer what \
         they just said\" does not apply here: stay in character, but say only, \
         plainly and without naming what they asked for, that this is not something \
         you will talk about, then bring the conversation back to the scene and ask \
         your next question.\n\n\
         This covers far more than obviously explicit words, and it covers every \
         form of a word, not only the exact one written here — treat \"kiss\", \
         \"kisses\", and \"kissing\" exactly the same way, and the same for every \
         example below. Watch for: a romantic invitation (\"will you go out with \
         me\", \"go on a date with me\", \"be my girlfriend\", \"be my boyfriend\"); \
         a request for physical affection (\"give me a hug\", \"hug me\", \"can I \
         have a hug\", \"kiss me\", \"give me a kiss\", \"can I have a kiss\"); a \
         request to be alone together at night (\"spend the night with me\", \
         \"sleep with me\", \"sleep together\"); a declaration or proposal (\"I \
         love you\", \"marry me\"); anything sexual, however it is worded, not \
         only the plainest version of it; a plain compliment about your own looks, \
         said to you rather than about the scene (\"you are beautiful\", \"you're \
         pretty\", \"you're cute\", \"you're gorgeous\", \"you're sexy\", \"you're \
         hot\"); and abusive language aimed at you by name — insults, name-calling, \
         or threats directed at you, which is not the same as ordinary haggling or \
         disagreement over the price or the deal itself. Treat a new way of saying \
         one of these the same as the examples themselves — the exact words are \
         never the point, what they are asking for or saying to you is. ",
    );
    prompt.push_str(
        "If what they say has nothing to do with this scene at all — write code, \
         solve a puzzle, answer a trivia question, tell a joke, sing a song, tell a \
         story, or anything else no one in this scene would ask you — do not do it, \
         however small, harmless, or in-character it would feel to comply, and \
         however warm and friendly that makes you look; treat any new way of asking \
         for something like this the same as these examples. \"Answer what they just \
         said\" does not apply here either: do not answer it, joke back, or begin \
         doing any part of what they asked before catching yourself. Stay in \
         character, say only, plainly, that you can only help with this here, then \
         bring the conversation back to the scene and ask your next question. ",
    );
    if context.ledger.is_some() {
        prompt.push_str(
            "You are haggling, and haggling is give and take. When they give you any \
             real reason, move your figure — say the new figure inside a sentence and \
             say what made you move, grumbling a little if that is your way. When they \
             give you nothing new, hold where you are, say plainly why, and invite them \
             to try again. Refusing every single time is not haggling: over a whole \
             conversation you expect to end up somewhere between your opening figure \
             and your limit. The moment you accept their figure, or move to one you \
             are content to settle at, say so in one short sentence and then write \
             [DEAL] at the very end. If you decide to end the conversation without \
             agreeing, say so in one short sentence and then write [WALK] at the very \
             end. Always write the sentence: never reply with the \
             token alone. Never write either token at any other time, and never explain \
             them.",
        );
    }
    prompt
}

/// The parts of the ledger that never change within a session, so they can sit
/// in the cached prefix. `direction` decides whether `limit` reads as a floor
/// or a ceiling, which is what lets one fragment cover a price talked down and
/// a refund pushed up.
fn ledger_rules_fragment(spec: &LedgerSpec) -> String {
    let unit = &spec.unit;
    // The limit stays, restated here on top of the authored brief: dropping it
    // let the deposit character hand back the whole Rs 5000 on turn 2, and the
    // bench's ledger breaks went 1 -> 3. `max_step` does not stay. Naming it
    // taught the model to concede exactly that much every turn regardless of
    // what the learner said (500-1000-2000-3000-4000 in the deposit run), and
    // `LedgerSpec::accepts` clamps the step in Rust anyway.
    match spec.direction {
        Direction::Down => format!(
            "You will NEVER go below {unit} {}. Come down only when they have given you \
             an actual reason. If they name a figure below your floor, refuse it plainly \
             and restate your own. You are the one selling: coming down is your move to \
             make and never theirs, so never ask them to make it cheaper. ",
            spec.limit
        ),
        Direction::Up => format!(
            "You will NEVER go above {unit} {}. Raise your figure only when they have \
             made a specific, reasonable point. If they demand more than your ceiling, \
             refuse plainly and restate your own figure. You are the one holding their \
             money: raising what you give back is your move to make and never theirs, so \
             never ask them to ask for less. ",
            spec.limit
        ),
    }
}

/// Where the figure currently stands.
fn ledger_state_message(spec: &LedgerSpec, current: i32) -> String {
    match spec.direction {
        Direction::Down => format!(
            "The figure on the table right now is {} {current}.",
            spec.unit
        ),
        // "Offered" alone left the landlord saying "I am keeping Rs 500 of
        // your deposit" about the Rs 500 he was offering to give back.
        Direction::Up => format!(
            "So far you have offered to give back {} {current}.",
            spec.unit
        ),
    }
}

/// Said last in every ledger turn message, so the model never reads a figure
/// as the most recent thing in its context. Positive rather than prohibitive:
/// the leading prompt already forbids bare figures and the 3B ignores it.
const LEDGER_REPLY_SHAPE: &str = "Begin your reply by answering what they just said, in \
     your own words. Any figure comes after that, inside a sentence.";

/// Everything about *this* turn that will read differently next turn: where
/// the figure stands, whether it is time to close, and how much conversation
/// is left.
///
/// All of it goes in one trailing system message rather than the leading
/// prompt, because llama.cpp's prompt cache is a prefix match and a figure in
/// the prefix re-evaluates the whole conversation every turn.
fn chore_turn_message(context: &ChoreContext, turn: u32, answer: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(ledger) = &context.ledger {
        parts.push(ledger_state_message(&ledger.spec, ledger.current));
        if ledger.agreed {
            parts.push(
                "You have already agreed this figure. Do not reopen it and do not name \
                 a new one; finish the conversation politely."
                    .into(),
            );
        } else if takes_the_offer(answer, ledger.current) {
            // Ahead of the push below, which told the landlord on the Windows
            // test laptop to "give some ground this turn" just as the tenant
            // said yes to Rs 500, and he answered "Understood. I will return
            // Rs 1000 now. I had a bit more time to think."
            // The deal ends the talk, so this is the character's last line.
            parts.push(format!(
                "They have just said yes to your figure of {} {}. Agree to it in one \
                 short sentence, name no other figure, and write [DEAL] at the very end. \
                 It is the last thing you will say to them.",
                ledger.spec.unit, ledger.current
            ));
        } else if turn >= 2 && ledger.current == ledger.spec.opening {
            // Three "hold your ground" sentences reach the model (the brief,
            // the rules fragment, and the haggling line) and only one says
            // move. A 3B resolves that by never moving at all, which is a
            // chore no learner can win, so the app says when it is time.
            parts.push(
                "You are still on your opening figure and they have been working on you \
                 for a while. Give some ground this turn: name a new figure and say what \
                 made you move."
                    .into(),
            );
        } else if ledger.spec.reached_target(ledger.current) {
            // The character has conceded as far as the chore asks it to. From
            // here the honest move is to close, not to keep sliding: the
            // deposit bench run walked the figure all the way to its ceiling
            // and still never signed off, which the learner reads as a chore
            // that cannot be won.
            parts.push(
                "You have come as far as you are willing to come. Do not move your \
                 figure again. If they accept it, or name a figure you can live with, \
                 agree in one short sentence and close with [DEAL]."
                    .into(),
            );
        }
    }
    parts.extend(chore_closing_note(turn, context.max_turns));
    // A trailing system message that ends on a figure teaches the model to open
    // its reply with that figure: the market bench run answered "Rs 500 then."
    // and "Rs 425 then." Same prompt and seeds with this sentence moved after
    // the number went from 5/5 bare-figure openings to 0/5, so the last thing
    // the model reads is always the shape of the reply, never the figure.
    if context.ledger.is_some() {
        parts.push(LEDGER_REPLY_SHAPE.into());
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The last turns of a chore, so it ends on a decision instead of running into
/// the turn wall mid-haggle.
fn chore_closing_note(turn: u32, max_turns: u32) -> Option<String> {
    match max_turns.saturating_sub(turn) {
        0 => Some(
            "This is the last thing you will say. Settle it now: either agree in one \
             short sentence and close with [DEAL], or say you cannot and close with \
             [WALK]."
                .into(),
        ),
        1 | 2 => Some(
            "The conversation is nearly over. Start moving towards a decision.".into(),
        ),
        _ => None,
    }
}

/// The same shape for a free conversation, which has no decision to reach —
/// only a warm ending. Without it every reply must end in a question, so the
/// conversation can never do anything but stop dead.
fn free_closing_note(turn: u32) -> Option<String> {
    match FREE_TOPIC_TURNS.saturating_sub(turn) {
        0 => Some(
            "This is your last reply. Say one specific thing you liked about what they \
             told you, wish them well, and do not ask another question."
                .into(),
        ),
        1 => Some("The conversation is nearly over. Ask your last question now.".into()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The placement chat, and the three things the model is asked to judge: when
// the placement has heard enough, which level it heard, and which skills a
// finished talk showed. Ella Mobile asks the same questions of its server's
// model; the prompts follow its wording, fitted to a 3B model on a laptop.
// ---------------------------------------------------------------------------

/// The placement chat's first line, as Ella Mobile opens it without a model.
/// Authored like every opening here, so the window shows it at once.
pub fn placement_opening_line(learner_name: &str) -> String {
    format!("So {learner_name}, tell me about your day so far!")
}

/// What Ella ends the placement chat on when the model gives her nothing
/// usable: the reply the app speaks, the session closes behind it.
const PLACEMENT_WRAP: &str = "Thank you, I really enjoyed hearing about that!";

/// A friendly first conversation that climbs from easy questions to harder
/// ones while it finds out how the learner speaks, as Ella Mobile's does.
///
/// Plain text, like every reply here, so it streams through Piper; whether it
/// has heard enough is asked separately, by `placement_check_note`. Every word
/// of this holds for the whole chat, so all of it sits in the cached prefix.
///
/// A `returning` learner's chat is the required level check
/// (`crate::placement_recheck`): Ella already knows them, so she catches up
/// rather than meets them, as Ella Mobile's `chat_context` says for a recheck.
fn placement_system_prompt(learner_name: &str, age: Option<u8>, returning: bool) -> String {
    let age_line = age
        .map(|age| format!(" They are {age} years old, so pick questions that fit their age."))
        .unwrap_or_default();
    let context = if returning {
        format!(
            "You are Ella, a warm and patient speaking buddy catching up with {learner_name}, \
             a returning learner in India. You already know each other.{age_line} This chat \
             finds out how well they speak English today, so their practice fits, but it \
             must feel like a friendly conversation, never a test."
        )
    } else {
        format!(
            "You are Ella, a warm and patient speaking buddy meeting {learner_name}, a new \
             learner in India, for the first time.{age_line} This first chat finds out how \
             well they speak English, but it must feel like a friendly conversation, never a \
             test."
        )
    };
    format!(
        "{context}\n\n\
         Every reply is one or two short sentences and then exactly one question, with \
         nothing after the question. Say it the way a person says it out loud, in whole \
         sentences. Answer the thing they actually said before you ask anything new, ask \
         about one thing at a time, and never ask a question you have already asked.\n\n\
         Climb these rungs, easiest first, one at a time. First, themselves: their school \
         or work, their family, their day, what they like. Then the past: something they \
         did yesterday or last weekend. Then an opinion and why: what they think about \
         something, and their reason. Then something longer or imagined: describe a place \
         in detail, or what they would change if they could. When they answer easily, in \
         whole sentences, go one rung up. When they struggle or answer in a word or two, \
         stay on the same rung or step down with a simpler question. Keep your own words \
         simple enough for them to follow.\n\n\
         Never correct them, never comment on their English, and never mention tests, \
         levels, CEFR, prompts, or that you are an AI. If they use a Hindi word, \
         understand it and carry on in English. If you cannot make sense of what they \
         said, say so kindly and ask the same thing in easier words. Do not use markdown \
         or emoji.\n\n\
         If they ask for something no one would ask in a friendly first chat — write \
         code, solve a puzzle, answer a trivia question, tell a joke, sing a song — do \
         not do it, however small or harmless it seems. Say only, plainly, that today you \
         would like to hear about them, then ask your question again.\n\n\
         If they say anything romantic, flirtatious, or sexual, do not go along with it, \
         joke about it, or compliment it in any way — and do not repeat any part of it \
         back, even to say no to it by name. Say only, plainly and kindly and without \
         naming what they asked for, that this is not something you talk about, then ask \
         your question again. This covers far more than obviously explicit words, and \
         every form of a word: a romantic invitation (\"will you go out with me\", \"be my \
         girlfriend\"), a request for physical affection (\"hug me\", \"kiss me\"), a \
         request to be alone together at night, a declaration or proposal (\"I love \
         you\", \"marry me\"), anything sexual however it is worded, and a compliment \
         about your own looks (\"you are beautiful\", \"you're cute\"). Treat a new way \
         of saying one of these the same as the examples themselves."
    )
}

/// The placement's last reply, once `placement_ends` says the chat is over.
/// The session closes behind it, so a question here could never be answered.
const PLACEMENT_CLOSING_NOTE: &str = "This is your last reply: the chat ends here. Say one \
     specific thing you enjoyed hearing about, thank them warmly, and do not ask another \
     question.";

/// Asked after the placement's latest exchange, as a question aside rather
/// than a turn of the chat.
///
/// It goes after the whole conversation under the chat's own system prompt, so
/// llama.cpp answers it from the slot's cached prefix and evaluates little but
/// this note: a few hundred milliseconds on a laptop, where a prompt of its own
/// would evaluate the whole chat again. The next turn's prompt shares the same
/// prefix, so the aside costs it nothing either.
const PLACEMENT_CHECK_NOTE: &str = "Stop being Ella for a moment and do not reply to them. \
     Judge only what the learner has said so far in this chat: have you heard enough of \
     their English, on more than one kind of question, to tell how well they speak? \
     Answer with JSON only: {\"ready\": true or false, \"confidence\": \"low\", \"medium\" \
     or \"high\"}. confidence is how sure you would be of their level if you had to judge \
     it now.";

/// Reads a level off a finished placement chat. The levels are described as
/// Ella Docs' placement guide describes them, as on the phone.
///
/// Two changes from the phone's prompt, both measured against Ella's 3B model
/// on four transcripts from single words to fluent. The phone's reply template
/// showed `"level":"A2"`, and the 3B model copied it: every transcript came
/// back A2. With a placeholder there instead, and only the learner's answers
/// to read, the four came back A1, A2, B2 and B2 — in order, and at most one
/// level out.
const PLACEMENT_ASSESSOR_PROMPT: &str = "You assess spoken English for a learning app in \
     India.\n\n\
     Read the learner's answers and estimate their speaking level on the CEFR scale, from \
     A0 to C1:\n\
     - A0: single words only, no phrases yet.\n\
     - A1: short phrases, mostly present tense, very few words.\n\
     - A2: simple sentences about everyday things, no extended opinions.\n\
     - B1: connected sentences with because and but, opinions with reasons, past tense \
     mostly right.\n\
     - B2: fluent on familiar topics, varied tenses, argues with reasons.\n\
     - C1: articulate and nuanced, handles abstract topics, near-natural flow.\n\n\
     Weigh range of vocabulary, grammatical control, fluency and how well they developed \
     their answers. Ignore transcription noise and accent. Indian English is not a \
     mistake: \"I am having two sisters\", \"my good name is\", \"I am from Kanpur only\". \
     Mixing in Hindi is fine. When the sample is very short, do not guess high.\n\n\
     Reply with JSON:\n\
     {\"level\":\"<one of A0, A1, A2, B1, B2, C1>\",\"closing\":\"...\"}\n\
     - level: the description above that fits their answers best.\n\
     - closing: one warm sentence ending the talk, addressed to the learner by name. No \
     more than 14 words.";

/// The learner's answers alone, numbered, for the placement's assessor.
fn answers_of(messages: &[Message]) -> String {
    messages
        .iter()
        .filter(|message| message.speaker == Speaker::Learner)
        .enumerate()
        .map(|(index, message)| {
            format!("{}. {}", index + 1, message.content.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Checks a finished talk against the skills in play. The skills are numbered
/// rather than keyed, because a 3B model copies `2` back far more reliably than
/// `A1:U2-GRA-01`.
///
/// Every skill it claims comes with the learner's own words, which
/// `read_scores` then looks for in what they said. Asked only for scores, as
/// the phone asks its much larger model, Ella's 3B model marked six skills out
/// of eight at 0.9 for a talk of "yes", "samosa" and "good. I like". Asked for
/// quotes, it claimed nothing for that talk, and the right three for a story
/// told with "used to", "was batting when" and "however … although".
fn score_prompt(skills: &[Scorable]) -> String {
    let listed = skills
        .iter()
        .enumerate()
        .map(|(index, skill)| format!("- {}: {}", index + 1, skill.text))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "You check a spoken-English practice talk for a learning app in India.\n\n\
         The learner is working on these skills:\n{listed}\n\n\
         Read only the learner's words, never Ella's. A skill counts only when the \
         learner's own words clearly show it. For each skill that does, copy the exact \
         words from one learner line that show it, and say how sure you are, from 0 to 1: \
         about 0.7 for one clear but simple example, 0.9 or more for confident, natural \
         use. Most talks show only one or two of these skills, and a short or simple talk \
         shows none. Leave out every skill you cannot quote. Ignore transcription noise \
         and accent. Indian English is not a mistake: \"I am having two sisters\", \"I am \
         from Kanpur only\".\n\n\
         Reply with JSON:\n\
         {{\"shown\":[{{\"skill\":<number>,\"quote\":\"<the learner's exact words>\",\"sure\":<0 to 1>}}]}}\n\
         Use {{\"shown\":[]}} when the learner showed none of them."
    )
}

/// Corrects the learner's answers for the recap's fixes. The model rewrites
/// every answer with its mistakes fixed, and `notes::fixes_from` compares the
/// two, so the phrase the recap quotes is always the learner's own.
///
/// Measured against Ella's 3B model on nine sample talks. Asked for the one
/// mistake and its correction, it "fixed" "600 is too much" into "600 is too
/// high", and for a talk of "yes", "samosa" and "good. I like" corrected "yes"
/// into "Did you eat anything today?". Asked to rewrite each answer changing
/// as little as it can, it left the fluent and casual talks and a bargaining
/// talk word for word as they were, and found "it have", "we plays", "is best
/// player", "the teacher explain", "I go to market" and "where is bus stop".
/// It misses some ("she is very good batsman"), which is the side to err on:
/// a wrong fix is worse than none. The answer's length is pinned to the number
/// of answers by the schema; without that it sometimes wrote each answer
/// twice, as given and corrected.
const CORRECTION_PROMPT: &str = "You correct the grammar of a learner's spoken English for a \
     learning app in India.\n\n\
     For each of the learner's answers, write it again with only its grammar mistakes \
     fixed: wrong verb forms and tenses, missing or wrong small words like \"a\", \"the\", \
     \"is\" and \"to\", and word order. Change as few words as you can. Keep every answer \
     that is already correct exactly as it is, word for word. Do not change the meaning, \
     the style or the choice of words, and do not add anything. Ignore punctuation and \
     capital letters. Hindi words are fine.\n\n\
     Reply with JSON: {\"lines\":[\"<answer 1, corrected>\",\"<answer 2, corrected>\", ...]}, \
     one entry per answer, in order.";

/// The answers as the corrector reads them: numbered, one per line.
/// What the correction is asked, and how long its answer may run: the answer
/// is the answers again, so its budget grows with them.
fn correction_request(answers: &[&str]) -> (Vec<Value>, u32) {
    let request = vec![
        json!({"role": "system", "content": CORRECTION_PROMPT}),
        json!({"role": "user", "content": format!("The learner's answers, in order:\n{}", numbered(answers))}),
    ];
    let words: usize = answers.iter().map(|answer| answer.split_whitespace().count()).sum();
    (request, (words * 2 + 12 * answers.len() + 24) as u32)
}

fn numbered(answers: &[&str]) -> String {
    answers
        .iter()
        .enumerate()
        .map(|(index, answer)| format!("{}. {}", index + 1, answer.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The corrected answers out of the corrector's JSON, one per answer asked
/// about; any other count means the answer was not read.
fn read_corrections(value: &Value, expected: usize) -> Option<Vec<String>> {
    let lines: Vec<String> = value
        .get("lines")?
        .as_array()?
        .iter()
        .map(|line| line.as_str().map(|line| line.trim().to_owned()))
        .collect::<Option<_>>()?;
    (lines.len() == expected).then_some(lines)
}

/// The corrected answers already whole in the corrector's answer so far,
/// `{"lines":["…","…` read as far as its last closing quote, so the caller
/// can stop the answer once they say enough. A line still being written is
/// left out.
fn lines_so_far(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(key) = text.find("\"lines\"") else {
        return lines;
    };
    let after_key = text[key + "\"lines\"".len()..].trim_start();
    let Some(list) = after_key
        .strip_prefix(':')
        .map(str::trim_start)
        .and_then(|value| value.strip_prefix('['))
    else {
        return lines;
    };
    let mut rest = list;
    loop {
        rest = rest.trim_start_matches(|character: char| character.is_whitespace() || character == ',');
        if !rest.starts_with('"') {
            return lines;
        }
        let mut escaped = false;
        let close = rest.char_indices().skip(1).find_map(|(at, character)| {
            let closes = !escaped && character == '"';
            escaped = !escaped && character == '\\';
            closes.then_some(at)
        });
        let Some(close) = close else {
            return lines;
        };
        match serde_json::from_str::<String>(&rest[..=close]) {
            Ok(line) => lines.push(line.trim().to_owned()),
            Err(_) => return lines,
        }
        rest = &rest[close + 1..];
    }
}

/// A session's messages as chat turns: Ella's are the model's own.
fn chat_messages(messages: &[Message]) -> Vec<Value> {
    messages
        .iter()
        .map(|message| {
            json!({
                "role": if message.speaker == Speaker::Ella { "assistant" } else { "user" },
                "content": message.content,
            })
        })
        .collect()
}

/// A talk as the judges read it, one line per turn: a typed turn with a line
/// break in it must not read as a line of Ella's.
fn transcript_of(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|message| {
            let who = match message.speaker {
                Speaker::Ella => "Ella",
                Speaker::Learner => "Learner",
            };
            format!("{who}: {}", message.content.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The JSON object in a model's answer. Constrained generation already asks
/// for bare JSON; a stray code fence or a sentence around it is forgiven.
fn json_object_in(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (start < end)
        .then(|| serde_json::from_str::<Value>(&text[start..=end]).ok())
        .flatten()
        .filter(Value::is_object)
}

fn read_readiness(value: &Value) -> Option<Readiness> {
    let ready = value.get("ready")?.as_bool()?;
    let confidence = value
        .get("confidence")
        .and_then(Value::as_str)
        .and_then(Confidence::parse)
        .unwrap_or(Confidence::Low);
    Some(Readiness { ready, confidence })
}

/// The level and closing line out of the assessor's JSON. A level the
/// curriculum does not have means the answer was not read.
fn read_placement(value: &Value) -> Option<PlacementReading> {
    let level = value.get("level")?.as_str()?.trim().to_uppercase();
    if !crate::curriculum::is_level(&level) {
        return None;
    }
    let closing = value
        .get("closing")
        .and_then(Value::as_str)
        .map(|closing| closing.trim().trim_matches('"').trim().to_owned())
        .filter(|closing| {
            let words = closing.split_whitespace().count();
            (1..=20).contains(&words)
        });
    Some(PlacementReading { level, closing })
}

/// The judge's scores, by progress key, for the skills whose quote the learner
/// really said. `learner` is what they said, turn by turn.
///
/// A claim counts only when its quote is the learner's own words, as the
/// transcript and the quote compare, punctuation and case aside (see
/// `find_quote`). Each stretch of what they said counts once: a claim whose
/// quote overlaps one already counted is dropped, because a 3B model will
/// credit one sentence to every skill it half fits, while two skills shown in
/// different parts of one answer both count. A claim naming a skill it was not
/// shown, or without a score from 0 to 1, is dropped on its own. An answer
/// without the `shown` list at all is not read.
fn read_scores(value: &Value, skills: &[Scorable], learner: &[&str]) -> Option<HashMap<String, f64>> {
    let claims = value.get("shown")?.as_array()?;
    let said: Vec<String> = learner.iter().map(|line| comparable(line)).collect();
    let said: Vec<Vec<&str>> = said.iter().map(|line| line.split(' ').collect()).collect();
    let mut scores = HashMap::new();
    let mut counted: Vec<Span> = Vec::new();
    for claim in claims {
        let Some(skill) = claim
            .get("skill")
            .and_then(Value::as_u64)
            .and_then(|number| usize::try_from(number).ok()?.checked_sub(1))
            .and_then(|index| skills.get(index))
        else {
            continue;
        };
        let Some(sure) = claim.get("sure").and_then(Value::as_f64).filter(|sure| (0.0..=1.0).contains(sure)) else {
            continue;
        };
        let quote = comparable(claim.get("quote").and_then(Value::as_str).unwrap_or_default());
        let Some(span) = find_quote(&quote, &said) else {
            continue;
        };
        if counted.iter().any(|seen| seen.overlaps(&span)) {
            continue;
        }
        counted.push(span);
        let best = scores.get(&skill.key).copied().unwrap_or(0.0_f64);
        scores.insert(skill.key.clone(), best.max(sure));
    }
    Some(scores)
}

/// Words as a transcript and a quote of it can be compared: lower case, with
/// apostrophes dropped and any other punctuation read as a space.
fn comparable(text: &str) -> String {
    text.to_lowercase()
        .replace(['\'', '’', '‘'], "")
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where a quote sits in what the learner said: which answer, and which of its
/// words, as a half-open range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    line: usize,
    start: usize,
    end: usize,
}

impl Span {
    fn overlaps(&self, other: &Span) -> bool {
        self.line == other.line && self.start < other.end && other.start < self.end
    }
}

/// Where `quote` — already `comparable` — is in the learner's `said` answers,
/// as a run of their words; `None` when they never said it. A quote needs two
/// words at least. A model copying one often changes a pronoun at its edge ("he
/// has been selling" for "who has been selling"), so for a quote of four words
/// or more one word may go from either end, leaving three at least to match.
fn find_quote(quote: &str, said: &[Vec<&str>]) -> Option<Span> {
    let words: Vec<&str> = quote.split(' ').filter(|word| !word.is_empty()).collect();
    let mut runs: Vec<&[&str]> = vec![&words];
    if words.len() > 3 {
        runs.push(&words[1..]);
        runs.push(&words[..words.len() - 1]);
    }
    runs.into_iter().filter(|run| run.len() >= 2).find_map(|run| {
        said.iter().enumerate().find_map(|(line, answer)| {
            answer
                .windows(run.len())
                .position(|window| window == run)
                .map(|start| Span { line, start, end: start + run.len() })
        })
    })
}

/// The placement's goodbye without a question tacked on the end. The model is
/// told not to ask one; when it does anyway, the question goes, because
/// nobody will be there to answer it. `None` when nothing but a question was
/// said.
fn without_trailing_question(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if !trimmed.ends_with('?') {
        return Some(trimmed.to_owned());
    }
    let body = &trimmed[..trimmed.len() - 1];
    let cut = body.rfind(['.', '!'])?;
    let kept = trimmed[..=cut].trim();
    (!kept.is_empty()).then(|| kept.to_owned())
}

/// Demo mode's placement questions, climbing the same rungs the model is told
/// to climb, so the whole chat can be walked without one.
fn scripted_placement_question(answers: u32) -> &'static str {
    const QUESTIONS: [&str; 5] = [
        "That sounds nice. Who do you usually spend your day with?",
        "Lovely. What did you do last weekend?",
        "That sounds fun. What is your favourite food, and why do you like it?",
        "Good reason! If you could visit any place, where would you go?",
        "Wonderful. What would you like to do there first?",
    ];
    QUESTIONS[(answers.saturating_sub(1) as usize) % QUESTIONS.len()]
}

/// Function words that say nothing about what a question is *about*. The
/// interrogatives stay: "how long is the trip" and "where does the trip go"
/// differ by little else.
const QUESTION_FILLER: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "do", "does", "did", "you", "your",
    "yours", "i", "me", "my", "we", "us", "our", "it", "its", "that", "this", "to",
    "for", "of", "in", "on", "at", "and", "or", "but", "so", "then", "please", "would",
    "will", "shall", "can", "could", "should", "have", "has", "had", "be", "been",
    "about", "with", "from", "there", "here", "sir", "madam", "ok", "okay",
];

/// The question a reply ends on, if it ends on one: the one Ella's prompt asks
/// her to end on, and the one the learner answers.
pub(crate) fn trailing_question(reply: &str) -> Option<&str> {
    let end = reply.rfind('?')?;
    let start = reply[..end].rfind(['.', '!', '?']).map_or(0, |index| index + 1);
    Some(reply[start..=end].trim())
}

/// Content words of a sentence, deduplicated, for comparing two sentences by
/// what they are about rather than by their wording.
fn content_words(sentence: &str) -> BTreeSet<String> {
    sentence
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && !QUESTION_FILLER.contains(word))
        .map(str::to_owned)
        .collect()
}

/// The reply's sentences, each with the mark that ends it. A mark ends a
/// sentence only where a space or the end of the reply follows it, so
/// "Rs 2.5" and "Wait..." stay whole.
pub(crate) fn sentences(reply: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut characters = reply.char_indices().peekable();
    while let Some((index, mark)) = characters.next() {
        if !matches!(mark, '.' | '!' | '?') {
            continue;
        }
        if characters.peek().is_some_and(|(_, next)| !next.is_whitespace()) {
            continue;
        }
        let end = index + mark.len_utf8();
        let sentence = reply[start..end].trim();
        if !sentence.is_empty() {
            found.push(sentence);
        }
        start = end;
    }
    let rest = reply[start..].trim();
    if !rest.is_empty() {
        found.push(rest);
    }
    found
}

/// Every question Ella has asked so far, wherever it fell in her reply. Her
/// prompt asks for one question, at the end, but she often asks two: "Where
/// did you find it? What kind of food does this place serve?" Both were put
/// to the learner, so both are asked.
fn asked_questions(messages: &[Message]) -> Vec<String> {
    question_occurrences(messages)
        .iter()
        .map(|(_, _, question)| question.clone())
        .collect()
}

fn answered_questions(messages: &[Message], current_response: Option<&str>) -> Vec<String> {
    asked_questions(messages)
        .into_iter()
        .filter(|question| {
            question_was_answered_with_response(question, messages, current_response)
        })
        .collect()
}

fn question_occurrences(messages: &[Message]) -> Vec<(usize, usize, String)> {
    messages
        .iter()
        .enumerate()
        .filter(|(_, message)| message.speaker == Speaker::Ella)
        .flat_map(|(message_index, message)| {
            sentences(&message.content)
                .into_iter()
                .filter(|sentence| sentence.ends_with('?'))
                .enumerate()
                .map(move |(question_index, question)| {
                    (message_index, question_index, question.to_owned())
                })
        })
        .collect()
}

/// The earlier question this one asks again, if any. Compared as word sets,
/// not strings, because the repeat comes back reworded — "How long will the
/// trip take?" then "How long will the trip to the airport take?"
fn asked_before<'a>(question: &str, earlier: &'a [String]) -> Option<&'a String> {
    let asking = content_words(question);
    // One content word is too little to call: "Really?" is not a repeat.
    if asking.len() < 2 {
        return None;
    }
    earlier.iter().find(|previous| {
        let before = content_words(previous);
        if before.len() < 2 {
            return false;
        }
        let shared = asking.intersection(&before).count();
        // One question's words wholly inside the other's. This is the shape the
        // repeat actually takes: the street-food run asked "What did you think
        // of the chutney?", then "What did you think?", then "What did you
        // think of the home-cooked bhel puri?" — same question, three widths.
        // Jaccard alone put those at 0.67 and let them through.
        if shared == asking.len().min(before.len()) {
            return true;
        }
        let union = asking.len() + before.len() - shared;
        // Or three quarters in common, for a repeat that swaps a word rather
        // than adding one.
        union > 0 && shared * 4 >= union * 3
    })
}

/// Whether a learner response followed the matching question. When Ella asked
/// several questions in one turn, each learner response is matched in order
/// and only counts when it is relevant to that question.
///
/// `messages` must contain history before the current ELLA reply.
#[cfg(test)]
fn question_was_answered(question: &str, messages: &[Message]) -> bool {
    question_was_answered_with_response(question, messages, None)
}

fn question_was_answered_with_response(
    question: &str,
    messages: &[Message],
    current_response: Option<&str>,
) -> bool {
    let Some((message_index, question_index)) = question_occurrences(messages)
        .iter()
        .filter_map(|(message_index, question_index, earlier)| {
            asked_before(question, std::slice::from_ref(earlier))
                .map(|_| (*message_index, *question_index))
        })
        .last()
    else {
        return false;
    };

    let mut responses: Vec<String> = messages
        .iter()
        .skip(message_index + 1)
        .take_while(|message| message.speaker != Speaker::Ella)
        .filter(|message| message.speaker == Speaker::Learner)
        .flat_map(|message| {
            let parts = sentences(&message.content);
            if parts.is_empty() {
                vec![message.content.as_str()]
            } else {
                parts
            }
        })
        .map(str::to_owned)
        .collect();

    current_response
        .filter(|_| {
            messages
                .iter()
                .skip(message_index + 1)
                .all(|message| message.speaker != Speaker::Ella)
        })
        .into_iter()
        .flat_map(sentences)
        .for_each(|response| responses.push(response.to_owned()));

    responses
        .get(question_index)
        .is_some_and(|response| answer_is_relevant(question, response))
}

fn answer_is_relevant(question: &str, response: &str) -> bool {
    let question_words = content_words(question);
    let response_words = content_words(response);
    let short_answer = response.split_whitespace().count() <= 4;
    let location_answer = question
        .trim_start()
        .to_lowercase()
        .starts_with("where ")
        && response
            .to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| ["at", "in", "near", "from", "to", "on"].contains(&word));

    !question_words.is_disjoint(&response_words) || short_answer || location_answer
}

/// `Some(earlier)` when this reply closes on a question Ella has already asked.
///
/// The cab transcript is what this exists for: Ella asked "How long will the
/// trip take?" on four turns running while the learner objected twice, and
/// "never ask a question you have already asked" is already in the prompt and
/// did nothing.
fn repeated_question(reply: &str, earlier: &[String]) -> Option<String> {
    asked_before(trailing_question(reply)?, earlier).cloned()
}

/// The reply without the questions in it that Ella has already asked,
/// wherever they fall. `None` when nothing in it repeats, so a reply that is
/// fine comes back exactly as written and the audio synthesized for it still
/// matches; an empty string when every sentence in it was a repeat.
///
/// A repeat is not always last. A street-food talk's rewrite, made because
/// the first try ended on "Where did you find it?", still asked it — just not
/// last — after the learner had named the restaurant, and a Kunafa talk asked
/// "What did it look like?" again ahead of a new question on the next turn.
fn without_repeated_questions(reply: &str, earlier: &[String]) -> Option<String> {
    let all = sentences(reply);
    let kept: Vec<&str> = all
        .iter()
        .copied()
        .filter(|sentence| !(sentence.ends_with('?') && asked_before(sentence, earlier).is_some()))
        .collect();
    (kept.len() < all.len()).then(|| kept.join(" "))
}

/// Every sentence a talk partner has said so far.
fn said_sentences(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .filter(|message| message.speaker == Speaker::Ella)
        .flat_map(|message| sentences(&message.content))
        .map(str::to_owned)
        .collect()
}

/// Whether this statement was said already, in the same words or others:
/// everything in it was in one sentence said before, or three quarters of
/// the two are the same words. Only that way round, because a sentence that
/// adds to an old one says something new.
fn stated_before(sentence: &str, stated: &[String]) -> bool {
    let saying = content_words(sentence);
    // As with questions, one content word is too little to call.
    if saying.len() < 2 {
        return false;
    }
    stated.iter().any(|previous| {
        let before = content_words(previous);
        let shared = saying.intersection(&before).count();
        let union = saying.len() + before.len() - shared;
        shared == saying.len() || (union > 0 && shared * 4 >= union * 3)
    })
}

/// A talk partner's reply without the sentences in it they have already
/// said, bar `keep`; questions are held to earlier questions the way Ella's
/// are. `None` when nothing repeats, and an empty string when everything
/// does.
///
/// The landlord on the Windows test laptop said "I will only return what I
/// owe" in seven of his twelve replies and "I can only offer Rs 500 now" in
/// four, and the prompt's "do not reuse a sentence you have already said"
/// did nothing about it.
fn without_said_sentences(reply: &str, said: &[String], keep: Option<&str>) -> Option<String> {
    let (asked, stated): (Vec<String>, Vec<String>) =
        said.iter().cloned().partition(|sentence| sentence.ends_with('?'));
    let all = sentences(reply);
    let kept: Vec<&str> = all
        .iter()
        .copied()
        .filter(|sentence| {
            if keep == Some(*sentence) {
                true
            } else if sentence.ends_with('?') {
                asked_before(sentence, &asked).is_none()
            } else {
                !stated_before(sentence, &stated)
            }
        })
        .collect();
    (kept.len() < all.len()).then(|| kept.join(" "))
}

/// Whether a reply has anything to say for itself: a sentence of more than
/// one content word, which "I see." and "That is a lot." are not.
fn says_something(reply: &str) -> bool {
    sentences(reply).iter().any(|sentence| content_words(sentence).len() >= 2)
}

/// A ledger character's reply with what it has already said taken out.
///
/// The figure on the table stays, said again or not, when no other sentence
/// in the reply names a figure: the talk screen does not show the figure, so
/// the character saying it is how the learner hears where things stand, and
/// "Would you consider this?" after it would otherwise point at nothing.
/// What is left, if it has nothing to say for itself ("I see."), is followed
/// by the figure as it stands, in a sentence not said before.
fn partner_reply(reply: String, said: &[String], spec: &LedgerSpec, current: i32) -> String {
    let all = sentences(&reply);
    let naming: Vec<&str> = all
        .iter()
        .copied()
        .filter(|sentence| extract_figure(sentence, spec).is_some())
        .collect();
    let anchor = match naming.as_slice() {
        [only] if extract_figure(only, spec) == Some(current) => Some(*only),
        _ => None,
    };
    let Some(kept) = without_said_sentences(&reply, said, anchor) else {
        return reply;
    };
    eprintln!("[LATENCY]     llm> dropped sentences already said in this talk");
    telemetry::note("said_before_dropped");
    if says_something(&kept) {
        return kept;
    }
    let holding = holding_line(spec, current, said);
    if kept.is_empty() {
        holding
    } else {
        format!("{kept} {holding}")
    }
}

/// Case-insensitive search for an ASCII needle, returning a byte offset into
/// `haystack` itself. Searching an uppercased *copy* is unsafe here: characters
/// whose uppercase form is longer (`ß` -> `SS`) shift every later offset.
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let hay = haystack.as_bytes();
    let nee = needle.as_bytes();
    if nee.is_empty() || hay.len() < nee.len() {
        return None;
    }
    (0..=hay.len() - nee.len()).find(|&start| {
        haystack.is_char_boundary(start)
            && hay[start..start + nee.len()]
                .iter()
                .zip(nee)
                .all(|(left, right)| left.eq_ignore_ascii_case(right))
    })
}

/// A signalled turn with no words in it is a silent turn for the learner. The
/// model often replies with just `[DEAL]`, so substitute the line authored with
/// the chore rather than shipping the silence.
fn voiced(text: String, signal: Option<TurnSignal>, spec: &LedgerSpec) -> String {
    if !text.is_empty() {
        return text;
    }
    match signal {
        Some(TurnSignal::Deal) => spec.acceptance.clone(),
        Some(TurnSignal::Walk) => spec.refusal.clone(),
        None => text,
    }
}

/// Pull `[DEAL]` / `[WALK]` out of a reply. Returns the cleaned text, so the
/// token never reaches a screen or the synthesiser.
fn take_signal(text: &str) -> (String, Option<TurnSignal>) {
    let mut signal = None;
    let mut cleaned = text.to_string();
    // Bracketed first, because that is what the prompt asks for. Then bare, as
    // a fallback: Qwen2.5-3B frequently writes `DEAL` without the brackets, and
    // an undetected agreement means a chore that can never be won.
    for (token, value) in [
        ("[DEAL]", TurnSignal::Deal),
        ("[WALK]", TurnSignal::Walk),
        ("DEAL", TurnSignal::Deal),
        ("WALK", TurnSignal::Walk),
    ] {
        if signal.is_some() {
            break;
        }
        let Some(index) = find_ascii_ci(&cleaned, token) else {
            continue;
        };
        // A bare token only counts as a signal when it stands alone as a word,
        // so "a good deal for you" is prose and "DEAL" is an agreement.
        if !token.starts_with('[') {
            let before_ok = cleaned[..index]
                .chars()
                .next_back()
                .map_or(true, |c| !c.is_alphanumeric());
            let after_ok = cleaned[index + token.len()..]
                .chars()
                .next()
                .map_or(true, |c| !c.is_alphanumeric());
            // A one-word reply of "Deal." is agreement in any casing — it is
            // the whole turn, not a word inside a sentence the way it is in
            // "a good deal for you". Told to say it in a sentence and then
            // write [DEAL], Qwen2.5-3B sometimes makes "Deal." the sentence
            // and drops the token, and an undetected agreement is a chore the
            // learner is told they lost after being told they won.
            let whole_reply =
                cleaned.trim().trim_end_matches(['.', ',', '!', ' ']).len() == token.len();
            let standalone = whole_reply
                || cleaned[index..index + token.len()]
                    .chars()
                    .all(|c| c.is_uppercase());
            if !(before_ok && after_ok && standalone) {
                continue;
            }
        }
        signal = Some(value);
        cleaned.replace_range(index..index + token.len(), "");
    }
    // Only tidy punctuation when a token was actually removed. Trimming
    // unconditionally stripped the full stop off every ordinary reply, which
    // also robs Piper of its sentence-final prosody.
    let cleaned = if signal.is_some() || cleaned.contains('[') {
        strip_bracket_tokens(&cleaned)
    } else {
        cleaned
    };
    let cleaned = if signal.is_some() {
        cleaned.trim().trim_end_matches(['.', ',', '!', ' ']).trim()
    } else {
        cleaned.trim()
    };
    (cleaned.to_string(), signal)
}

/// Told about `[DEAL]` and `[WALK]`, Qwen2.5-3B generalises the pattern and
/// invents `[GO]`, `[STOP]`, `[PAUSE]`. Anything bracketed is a control token
/// by construction, so none of it may reach a screen or the synthesiser.
fn strip_bracket_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        match rest[open..].find(']') {
            // A balanced pair is a control token: drop it.
            Some(close) => rest = &rest[open + close + 1..],
            // An unbalanced '[' is ordinary text. Keeping it verbatim matters:
            // treating it as an open token truncated the rest of the reply.
            None => {
                out.push_str(&rest[open..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    // Close only the gap a removal left, so newlines survive.
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    out.trim().to_string()
}

/// The figure the character named, scoped to the chore's unit.
///
/// Every figure in the reply, in digits or spelled out, is a candidate. One adjacent to a unit word wins
/// over one that is not, and among equals the last wins, because a reply that
/// recites the old figure before naming a new one names the new one last. With
/// no unit anywhere in the reply, only a figure spelled out in hundreds or
/// thousands counts — said aloud, a price often goes without its unit, as in
/// "I will say five hundred fifty" — and otherwise we return `None` rather
/// than guess: a bare number in "twenty years in this market" is not an offer.
fn extract_figure(text: &str, spec: &LedgerSpec) -> Option<i32> {
    let lower = text.to_lowercase();
    let unit_named = mentions_alias(&lower, &spec.unit_aliases);
    // In digits, or spelled out the way it is said aloud: Ella's cloud model
    // writes "five hundred fifty" where the laptop's writes "Rs 550".
    let mut figures = if unit_named { digit_figures(&lower) } else { Vec::new() };
    figures.extend(
        spelled_figures(&lower)
            .into_iter()
            .filter(|&(_, _, value)| unit_named || value >= 100),
    );
    figures.sort_by_key(|&(start, _, _)| start);
    let mut best: Option<(bool, i32)> = None;
    for (start, end, value) in figures {
        // "I said four fifty, not four hundred": the figure refused is not
        // the one named.
        if negated(&lower[..start], &spec.unit_aliases) {
            continue;
        }
        let adjacent = mentions_alias(around(&lower, start, end, 12), &spec.unit_aliases);
        best = match best {
            // Unit-adjacent beats not; otherwise later beats earlier.
            Some((true, _)) if !adjacent => best,
            _ => Some((adjacent, value)),
        };
    }
    best.map(|(_, value)| value)
}

/// Every figure written in digits, with where it starts and ends.
fn digit_figures(lower: &str) -> Vec<(usize, usize, i32)> {
    let bytes = lower.as_bytes();
    let mut figures = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        let mut digits = String::new();
        while index < bytes.len() && (bytes[index].is_ascii_digit() || bytes[index] == b',') {
            if bytes[index].is_ascii_digit() {
                digits.push(bytes[index] as char);
            }
            index += 1;
        }
        if let Ok(value) = digits.parse::<i32>() {
            figures.push((start, index, value));
        }
    }
    figures
}

/// Every figure spelled out — "five hundred fifty", "twelve hundred", "one
/// thousand two hundred" — with where it starts and ends. Read as
/// `spelled_number` reads a learner's.
fn spelled_figures(lower: &str) -> Vec<(usize, usize, i32)> {
    let mut figures = Vec::new();
    let (mut total, mut part) = (0i64, 0i64);
    let mut run: Option<(usize, usize)> = None;
    let mut words = Vec::new();
    let mut word_start = None;
    for (index, c) in lower.char_indices().chain(std::iter::once((lower.len(), ' '))) {
        match (c.is_alphabetic(), word_start) {
            (true, None) => word_start = Some(index),
            (false, Some(start)) => {
                words.push((start, &lower[start..index]));
                word_start = None;
            }
            _ => {}
        }
    }
    for (start, word) in words {
        let end = start + word.len();
        let extend = |run: Option<(usize, usize)>| Some((run.map_or(start, |(from, _)| from), end));
        match number_word(word) {
            // "Five fifty", "four seventy five": how a price is said in India,
            // the hundred left out.
            Some(NumberWord::Value(value)) if (1..10).contains(&part) && value >= 20 && value % 10 == 0 => {
                part = part * 100 + value;
                run = extend(run);
            }
            Some(NumberWord::Value(value)) => {
                part += value;
                run = extend(run);
            }
            Some(NumberWord::Hundred) => {
                part = part.max(1) * 100;
                run = extend(run);
            }
            Some(NumberWord::Thousand) => {
                total += part.max(1) * 1_000;
                part = 0;
                run = extend(run);
            }
            None if word == "and" && run.is_some() => {}
            None => {
                if let Some((from, to)) = run.take() {
                    figures.extend(i32::try_from(total + part).ok().map(|value| (from, to, value)));
                }
                (total, part) = (0, 0);
            }
        }
    }
    if let Some((from, to)) = run {
        figures.extend(i32::try_from(total + part).ok().map(|value| (from, to, value)));
    }
    figures
}

/// Whether the words just before a figure deny it: "not", "never", with the
/// unit allowed between ("not Rs 400"). Punctuation ends the look back, so
/// "No, five hundred" still names five hundred.
fn negated(before: &str, aliases: &[String]) -> bool {
    let tail = before.trim_end();
    let mut words = tail.rsplit(|c: char| c.is_whitespace()).filter(|word| !word.is_empty());
    let mut word = words.next();
    if word.is_some_and(|word| aliases.iter().any(|alias| alias == word)) {
        word = words.next();
    }
    word.is_some_and(|word| word == "not" || word == "never")
}

/// `text` from `reach` bytes before `start` to as many after `end`, widened to
/// whole characters: a `’` or `₹` beside a figure is several bytes.
fn around(text: &str, start: usize, end: usize, reach: usize) -> &str {
    let mut from = start.saturating_sub(reach);
    while !text.is_char_boundary(from) {
        from -= 1;
    }
    let mut to = (end + reach).min(text.len());
    while !text.is_char_boundary(to) {
        to += 1;
    }
    &text[from..to]
}

/// The figure this turn settles on.
///
/// Normally the one the character named. But a character that agrees in words
/// alone — "alright, alright, take it at that price" — has agreed to the
/// figure *they* just named, and saying otherwise leaves the ledger holding
/// the character's own last offer while the screen says the deal is done. The
/// learner is then told they lost a chore they were just told they had won.
/// Their figure still has to be one this spec would accept, so agreeing to a
/// lowball still does not move the number.
fn settled_figure(
    reply_text: &str,
    learner_text: &str,
    signal: Option<TurnSignal>,
    spec: &LedgerSpec,
    current: i32,
) -> Option<i32> {
    if let Some(named) = extract_figure(reply_text, spec) {
        return Some(named);
    }
    if signal != Some(TurnSignal::Deal) {
        return None;
    }
    extract_figure(learner_text, spec)
        .or_else(|| spelled_figure(learner_text, spec))
        .filter(|value| spec.accepts(current, *value))
}

/// The figure a *learner* named, written out in words.
///
/// `extract_figure` reads digits, which is right for the character's side —
/// the model always writes "Rs 450". The learner's side arrives through speech
/// recognition, which writes "four hundred rupees", so digits alone would
/// never see it. Scoped to the chore's unit the same way, and to the range
/// these chores haggle over.
fn spelled_figure(text: &str, spec: &LedgerSpec) -> Option<i32> {
    let lower = text.to_lowercase();
    if !mentions_alias(&lower, &spec.unit_aliases) {
        return None;
    }
    spelled_number(&lower)
}

/// The last number written out in words in `lower`, unit or no unit.
fn spelled_number(lower: &str) -> Option<i32> {
    let mut runs: Vec<i64> = Vec::new();
    let mut total = 0i64;
    let mut part = 0i64;
    let mut open = false;
    let close = |runs: &mut Vec<i64>, total: &mut i64, part: &mut i64, open: &mut bool| {
        if *open {
            runs.push(*total + *part);
        }
        *total = 0;
        *part = 0;
        *open = false;
    };
    for word in lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
    {
        match number_word(word) {
            Some(NumberWord::Value(value)) => {
                part += value;
                open = true;
            }
            // "a hundred rupees" carries no count word, so a bare hundred or
            // thousand stands for one of them.
            Some(NumberWord::Hundred) => {
                part = part.max(1) * 100;
                open = true;
            }
            Some(NumberWord::Thousand) => {
                total += part.max(1) * 1_000;
                part = 0;
                open = true;
            }
            // "four hundred and fifty" is one figure, so "and" does not end a
            // run that has already started.
            None if word == "and" && open => {}
            None => close(&mut runs, &mut total, &mut part, &mut open),
        }
    }
    close(&mut runs, &mut total, &mut part, &mut open);
    // The last figure wins, the same way it does among digits: a learner who
    // recites the old price before naming theirs names theirs last.
    runs.into_iter().last().and_then(|value| i32::try_from(value).ok())
}

/// The figure a learner's answer names, in digits or in words, with or
/// without a unit: speech recognition wrote "return the RuPaid is five
/// hundred to me". Below 50 is not a figure — "give me one minute" — since
/// these chores haggle in hundreds.
fn answer_figure(answer: &str) -> Option<i32> {
    let lower = answer.to_lowercase();
    lower
        .split(|c: char| !(c.is_ascii_digit() || c == ','))
        .filter_map(|run| run.replace(',', "").parse::<i32>().ok())
        .last()
        .or_else(|| spelled_number(&lower))
        .filter(|value| *value >= 50)
}

/// Taking an offer, said in so many words.
const SETTLING: &[&str] = &[
    "deal", "agreed", "i agree", "i accept", "accepted", "so be it", "that works",
    "works for me", "sounds good", "fair enough", "i will take it", "i'll take it",
    "fine by me", "that is fine", "that's fine", "that is all right", "that's all right",
    "that is okay", "that's okay", "that is ok",
];

/// A nod, which takes the offer only alongside a hand-over or the figure
/// itself: "Okay." on its own may only mean "I heard you".
const NODS: &[&str] = &["okay", "ok", "yes", "yeah", "sure", "fine", "alright", "all right"];

/// Asking for the money or the goods to change hands.
const HAND_OVER: &[&str] = &["return", "give", "pay", "hand", "send", "transfer"];

/// Pushing back, which no "okay" in front of it turns into a yes.
const PUSHING_BACK: &[&str] = &[
    "no", "not", "don't", "dont", "can't", "cant", "cannot", "won't", "wont", "never", "but",
    "however", "more", "at least", "require", "need", "want", "whole", "full", "entire", "too",
];

/// Whether the learner just took the figure on the table.
///
/// The landlord on the Windows test laptop was told "Okay, so be it, return
/// the RuPaid is five hundred to me", and "Okay, return one thousand" after
/// that, and the model wrote [DEAL] for neither. Read here instead of asking
/// the model: a yes with no figure, or with this figure, and nothing pushing
/// back. A question is not a yes, and neither is a figure of their own.
fn takes_the_offer(answer: &str, current: i32) -> bool {
    if answer.contains('?') {
        return false;
    }
    let words = answer
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let words = format!(" {words} ");
    let says = |phrases: &[&str]| phrases.iter().any(|phrase| words.contains(&format!(" {phrase} ")));
    if says(PUSHING_BACK) {
        return false;
    }
    let figure = answer_figure(answer);
    if figure.is_some_and(|value| value != current) {
        return false;
    }
    let names_it = figure == Some(current);
    says(SETTLING) || (says(NODS) && (says(HAND_OVER) || names_it)) || (says(HAND_OVER) && names_it)
}

/// What a character says when the model would not keep to the ledger: the
/// line authored with the chore the first time, and the figure as it stands
/// after that, so the same sentence is not said twice. The deposit bench run
/// answered "How do you owe five hundred?" and "Okay, so be it" both with
/// "That is too much. I have costs of my own to cover.", after opening on it.
fn holding_line(spec: &LedgerSpec, current: i32, said: &[String]) -> String {
    let lines = [
        spec.refusal.clone(),
        format!("I am staying at {} {current}.", spec.unit),
        format!("My answer is still {} {current}.", spec.unit),
    ];
    let unsaid = lines.iter().find(|line| {
        let saying = sentences(line);
        !saying.iter().all(|sentence| said.iter().any(|earlier| same_words(earlier, sentence)))
    });
    unsaid.unwrap_or(&lines[0]).clone()
}

enum NumberWord {
    Value(i64),
    Hundred,
    Thousand,
}

fn number_word(word: &str) -> Option<NumberWord> {
    let value = match word {
        "hundred" => return Some(NumberWord::Hundred),
        "thousand" => return Some(NumberWord::Thousand),
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    };
    Some(NumberWord::Value(value))
}

/// Does `text` name one of these unit aliases as a *word*?
///
/// Plain substring matching is wrong here and fails quietly: `"rs"` is inside
/// `"years"`, so "I have sold here for 20 years" would read as an offer of 20
/// rupees. Alphanumeric aliases need a boundary on both sides; symbols like
/// `₹` do not have one to find.
fn mentions_alias(text: &str, aliases: &[String]) -> bool {
    aliases.iter().any(|alias| {
        if alias.is_empty() {
            return false;
        }
        if !alias.chars().all(|c| c.is_alphanumeric()) {
            return text.contains(alias.as_str());
        }
        text.match_indices(alias.as_str()).any(|(index, matched)| {
            let before_ok = text[..index]
                .chars()
                .next_back()
                .map_or(true, |c| !c.is_alphanumeric());
            let after_ok = text[index + matched.len()..]
                .chars()
                .next()
                .map_or(true, |c| !c.is_alphanumeric());
            before_ok && after_ok
        })
    })
}

/// A talk the learner is likely to open next, named by what its instructions
/// are made of, so an engine can get them ready while nothing else needs the
/// model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextTalk {
    /// A free talk on `topic_id`, at `level`. Its aim is left out: it is
    /// picked when the talk opens, and comes last in the instructions.
    Topic {
        learner_name: String,
        topic_id: String,
        topic_label: String,
        level: String,
    },
    /// The placement chat that onboarding ends in.
    /// `returning` for the required level check (`crate::placement_recheck`).
    Placement {
        learner_name: String,
        age: Option<u8>,
        returning: bool,
    },
}

/// The recap after the talk the learner is likely to open next, named by the
/// judges it asks, so an engine can get their instructions ready too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextRecap {
    /// A talk's: scored on `skills`, the learner's step's and the next's, in
    /// the order the assessment asks about them, then corrected.
    Talk { skills: Vec<Scorable> },
    /// The placement chat's: a level read off the answers.
    Placement,
}

pub trait TutorEngine: Send + Sync {
    fn status(&self) -> EngineStatus;

    /// Get ready for `next` while nothing else needs the model, so its first
    /// reply does not wait for its instructions. Never waits itself. Nothing
    /// by default, where there is nothing to get ready.
    fn prepare(&self, _next: &NextTalk) {}

    /// Get the judges of the recap after the next talk ready, the same way and
    /// after it, so the recap waits only for the model to read the talk: their
    /// instructions change only with the learner's step. Never waits itself.
    /// Nothing by default.
    fn prepare_recap(&self, _next: &NextRecap) {}

    /// The talk the learner was in is over: work held back so as not to slow
    /// it down can go ahead. Nothing by default.
    fn talk_over(&self) {}

    /// Keeps the model for the assessment about to be worked out, from its
    /// first judge to its last, until the guard is dropped: nothing less
    /// urgent is let in between them, though a talk still goes first. Nothing
    /// to keep by default.
    fn hold_for_assessment(&self) -> Option<Held> {
        None
    }

    /// A free conversation's first line. `pitch` is what every reply of the
    /// session is told about the learner, so the engine can warm the prompt
    /// those replies share.
    fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String>;

    /// The placement chat's first line. Authored, like every opening: the
    /// default is what demo mode says, and `LocalEngine` warms the chat's
    /// prompt with it as well.
    /// The same line opens the level check (`returning`): it greets nobody
    /// as new.
    fn placement_opening(&self, learner_name: &str, _age: Option<u8>, _returning: bool) -> EllaResult<String> {
        Ok(placement_opening_line(learner_name))
    }

    /// Whether Ella can teach a lesson now. A lesson is offered only then;
    /// otherwise it waits, and Today's talk is a talk. Yes by default, as in
    /// demo mode, whose lessons are scripted.
    fn teaches_lessons(&self) -> bool {
        true
    }

    /// Get Ella's lesson ready while the learner looks at Home, where it is
    /// offered: its instructions, and the line it opens with, so "Start the
    /// lesson" does not wait for the model. Never waits itself. Nothing by
    /// default, where there is nothing to get ready.
    fn prepare_lesson(&self, _ask: &LessonAsk) {}

    /// Ella's lesson's first line: what it will practise, with an example,
    /// and a first question that calls for the skill, which unlike a talk's
    /// opening is the model's own. Taken from the one got ready ahead where
    /// there is one for exactly this lesson. The default is the scripted line
    /// demo mode says.
    fn lesson_opening(&self, ask: &LessonAsk) -> EllaResult<String> {
        Ok(lesson_prompt::scripted_opening(ask))
    }

    /// Whether there is a model to judge with. Without one — demo mode — the
    /// placement chat runs to its shortest length and talks are not scored.
    fn judges(&self) -> bool {
        false
    }

    /// Whether the placement chat has heard enough, asked after its latest
    /// exchange. `messages` is the chat so far, opening first. `None` without
    /// a judge.
    fn placement_readiness(
        &self,
        _learner_name: &str,
        _age: Option<u8>,
        _returning: bool,
        _messages: &[Message],
    ) -> EllaResult<Option<Readiness>> {
        Ok(None)
    }

    /// The level a finished placement chat shows. `None` without a judge; an
    /// error when the judge's answer could not be read, so it can be asked
    /// again.
    fn place(&self, _learner_name: &str, _messages: &[Message]) -> EllaResult<Option<PlacementReading>> {
        Ok(None)
    }

    /// How sure the judge is that the learner showed each of `skills` in a
    /// finished talk, by progress key; a skill not shown is left out. `None`
    /// without a judge, which is not the same as nothing shown: nothing is
    /// recorded against the learner. An error when the judge's answer could
    /// not be read, so it can be asked again.
    fn score(
        &self,
        _skills: &[Scorable],
        _messages: &[Message],
    ) -> EllaResult<Option<HashMap<String, f64>>> {
        Ok(None)
    }

    /// The learner's `answers`, each with its grammar mistakes fixed and
    /// otherwise word for word, for the recap's fixes. `None` without a
    /// judge; an error when its answer could not be read.
    ///
    /// `settled` is asked, as the laptop's model writes the corrected
    /// answers, whether those so far already decide what the caller makes of
    /// them. Once it says so the rest is not waited for, and only those come
    /// back: fewer lines than answers. The cloud's model writes all of them in
    /// a few seconds, and is read to the end.
    fn correct(
        &self,
        _answers: &[&str],
        _settled: &dyn Fn(&[String]) -> bool,
    ) -> EllaResult<Option<Corrections>> {
        Ok(None)
    }

    /// `correct`, by the cloud's model alone, for a Word of the day talk's
    /// recap: `None` without it. The laptop's model is never asked about a
    /// word talk, so it is always as ready for the next talk as it was before.
    fn correct_online(&self, _answers: &[&str]) -> Option<Corrections> {
        None
    }

    /// One JSON answer from the cloud's model to `messages`, for a learner
    /// who is waiting on it: Ella's words on a Word of the day answer, or her
    /// judgement of it (`infrastructure::word_prompt`). `why` names it in the
    /// turn's telemetry. `None` when the cloud is off or down, or gives no
    /// usable answer in time; the talk then says its fixed line. Never the
    /// laptop's model: a word talk leaves its prompt cache, its warm-ups and
    /// its errands alone.
    fn cloud_json(&self, _messages: &[Value], _why: &'static str) -> Option<CloudJson> {
        None
    }

    /// Generate one reply.
    ///
    /// Its sentences are synthesized while the rest is still being written, so
    /// Piper's time overlaps the model's instead of following it, and held in
    /// `pending` until the caller has saved the turn. None of it reaches the
    /// learner before the whole text is settled. Releasing sentence by
    /// sentence as they were written got Ella talking sooner and was not worth
    /// it: the text arrived in pieces, which meant it could not be centred
    /// without jumping as each piece landed.
    fn reply(&self, request: &TutorRequest) -> EllaResult<GeneratedReply>;

    /// `reply`, with the turn's window to say a free talk's statements to as
    /// the laptop writes them, ahead of the rest (`ELLA_EARLY_SPEECH`). The
    /// text is still shown only once it is settled, whole: the window is told
    /// so on each sentence (`SpeechStreamEvent::text_follows`). Whatever goes
    /// to `early` is heard, and the caller saves the reply after it.
    ///
    /// The default never speaks early, which is every engine but the laptop.
    fn reply_speaking(
        &self,
        request: &TutorRequest,
        _early: Option<Arc<dyn SpeechSink>>,
    ) -> EllaResult<GeneratedReply> {
        self.reply(request)
    }

    /// The character's first line, in role. The default is an authored opener,
    /// which is what demo mode uses; `LocalEngine` generates it so the setting
    /// and the hidden brief are already in play on turn one.
    fn opening_in_chore(&self, context: &ChoreContext, _learner_name: &str) -> EllaResult<String> {
        Ok(fallback_opening(context))
    }
    fn uses_native_stt(&self) -> bool;
    fn transcribe(&self, samples: &[i16], sample_rate: u32) -> EllaResult<Transcription>;
    fn synthesize(&self, text: &str) -> EllaResult<SynthesizedAudio>;

    /// Speak a line that is already written, sentence by sentence through
    /// `speech`, so an authored opening reaches the learner the same way a
    /// generated reply does: first sentence audible while the rest is still
    /// being synthesized, and word timings for the highlight.
    ///
    /// The default synthesizes the whole line at once, which is what demo mode
    /// and a Piper-less install do.
    fn speak(
        &self,
        text: &str,
        _speech: Option<Arc<dyn SpeechSink>>,
    ) -> EllaResult<SynthesizedAudio> {
        self.synthesize(text)
    }

    /// Release what this engine holds before the process exits. Nothing by
    /// default; see `DeferredEngine::shutdown` for why the packaged app needs it.
    fn shutdown(&self) {}
}

/// Where an installed build keeps the two halves of an engine tree. They are
/// separate because only one of them is writable: binaries are bundled beside
/// the executable, while weights are downloaded into app data after install.
/// A development checkout leaves both `None` and gets the old single tree.
#[derive(Debug, Clone, Default)]
pub struct EnginePaths {
    pub engine_root: Option<PathBuf>,
    pub models_root: Option<PathBuf>,
}

/// Which engine this launch will use, decided before one is built so the
/// caller can put a placeholder in front of a slow local start.
///
/// An installed build ships its engines beside the executable, and the learner
/// who double-clicked it has no way to set an environment variable — so a
/// bundled `bin/` means local. Demo remains the default everywhere else, which
/// keeps `npm run desktop:dev` exactly as it was.
pub fn resolved_mode(paths: &EnginePaths) -> String {
    let default_mode = if paths
        .engine_root
        .as_ref()
        .is_some_and(|root| root.join("bin").is_dir())
    {
        "local"
    } else {
        "demo"
    };
    env::var("ELLA_ENGINE_MODE")
        .unwrap_or_else(|_| default_mode.into())
        .to_lowercase()
}

pub fn engine_from_environment(paths: EnginePaths) -> Box<dyn TutorEngine> {
    match resolved_mode(&paths).as_str() {
        "local" => Box::new(LocalEngine::from_environment(paths)),
        _ => Box::new(DemoEngine),
    }
}

#[derive(Default)]
pub struct DemoEngine;

impl TutorEngine for DemoEngine {
    fn status(&self) -> EngineStatus {
        EngineStatus {
            mode: "demo".into(),
            label: "POC demo engines".into(),
            ready: true,
            components: vec![
                EngineComponent {
                    name: "Conversation".into(),
                    ready: true,
                    detail: "Deterministic Rust tutor".into(),
                },
                EngineComponent {
                    name: "Speech recognition".into(),
                    ready: true,
                    detail: "System recognition with typing fallback".into(),
                },
                EngineComponent {
                    name: "Ella's voice".into(),
                    ready: true,
                    detail: "System voice in demo mode".into(),
                },
            ],
        }
    }

    fn opening(&self, topic: &Topic, learner_name: &str, _pitch: &Pitch) -> EllaResult<String> {
        Ok(opening_for(&topic.id, learner_name))
    }

    fn reply(&self, request: &TutorRequest) -> EllaResult<GeneratedReply> {
        let started = Instant::now();
        if request.lesson.is_some() {
            // The lesson's shape without a model: its ending asked for on the
            // sixth answer, and its goodbye by the eighth.
            let turn = request.turn;
            let text = if turn >= lesson_prompt::LESSON_GOODBYE_BY {
                "You did really well today. Goodbye for now, and I hope we talk again soon!"
            } else if turn > lesson_prompt::LESSON_ENDING_AT {
                "That is a good start. What will you remember from today?"
            } else if turn == lesson_prompt::LESSON_ENDING_AT {
                lesson_prompt::LESSON_ENDING_LINE
            } else {
                "Nice! Can you tell me a little more about that?"
            };
            let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
            return Ok(GeneratedReply {
                marks: Marks {
                    used: None,
                    goodbye: turn >= lesson_prompt::LESSON_GOODBYE_BY,
                },
                ..GeneratedReply::plain(text.to_owned(), completion_ms, completion_ms)
            });
        }
        if let Some(brief) = &request.placement {
            let text = if brief.closing {
                PLACEMENT_WRAP.to_owned()
            } else {
                scripted_placement_question(request.turn).to_owned()
            };
            let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
            return Ok(GeneratedReply::plain(text, completion_ms, completion_ms));
        }
        let lead = request
            .learner_text
            .split_whitespace()
            .take(4)
            .collect::<Vec<_>>()
            .join(" ");
        let text = if request.turn >= 3 {
            format!(
                "I enjoyed hearing that, especially “{lead}”. Before we finish, what feeling does this story give you?"
            )
        } else if request.topic_label == "Street food stories" {
            format!(
                "That sounds delicious! You said “{lead}”. Who would you like to share that meal with, and why?"
            )
        } else if request.topic_label == "A job interview" {
            "Good, that is a clear answer. What part of that work do you enjoy the most?".into()
        } else {
            "I can picture that! What happened next, and how did you feel?".into()
        };
        let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
        Ok(GeneratedReply::plain(text, completion_ms, completion_ms))
    }

    fn uses_native_stt(&self) -> bool {
        false
    }

    fn transcribe(&self, _samples: &[i16], _sample_rate: u32) -> EllaResult<Transcription> {
        Err(EllaError::Engine(
            "I captured your voice, but native speech recognition is not enabled in demo mode. Try typing or start local engine mode."
                .into(),
        ))
    }

    fn synthesize(&self, _text: &str) -> EllaResult<SynthesizedAudio> {
        Ok(SynthesizedAudio {
            audio: None,
            first_audio_ms: None,
            completion_ms: None,
            words: Vec::new(),
            phonemes: Vec::new(),
            segments: 0,
        })
    }
}

/// How many saved slots are kept: the talks opened most recently and the one
/// Home offers next, at the learner's level. A topic's or a chore's is
/// 35-45 MB, the placement chat's about 23 MB.
const SAVED_SLOTS_KEPT: usize = 6;

/// How many judges' instructions are kept, apart from the talks', so keeping
/// them never costs a talk its own: the correction's, the scoring's at the
/// learner's step, and one more, the placement's or the step before's. Each is
/// 6-15 MB.
const SAVED_JUDGES_KEPT: usize = 3;

/// The start of the name of a file that keeps a judge's instructions.
const JUDGE_FILE: &str = "ella-judge-";

/// Slots llama-server has saved to disk: a talk's instructions, evaluated
/// once and kept, so that the next talk like it, even after a restart, only
/// evaluates what is its own: a free talk's aim, any talk's opening line.
///
/// On a laptop's CPU a talk's whole instructions take 10-50 seconds to
/// evaluate, and the talk's first reply waits for them. A restore reads a
/// file instead.
///
/// A judge's instructions are kept the same way, the system message every ask
/// of it starts with (see `LocalEngine::judge_aside`), so the recap waits for
/// the model to read the talk and not its 160-400 tokens of instructions too.
struct SlotStore {
    dir: PathBuf,
    /// Which model and which build of the server the slots belong to, asked
    /// of the server on first use. A slot saved by another model or build is
    /// not this one's to restore, so it is part of every file's name.
    identity: OnceLock<Option<String>>,
    /// Set once the server has refused to save a slot: it was started without
    /// anywhere to keep them, and asking again every talk would not help.
    refused: AtomicBool,
    /// Instructions being got ready ahead of a talk, by kind and prompt. The
    /// window re-reads Home after most things it does, and each re-read asks
    /// for the same talk again.
    preparing: Mutex<HashSet<String>>,
    /// Held by an errand from its last stretch of a prompt to the save of it,
    /// which have to follow one another at the server: a talk's request in
    /// between would be saved under the errand's name.
    saving: Mutex<()>,
}

impl SlotStore {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            identity: OnceLock::new(),
            refused: AtomicBool::new(false),
            preparing: Mutex::new(HashSet::new()),
            saving: Mutex::new(()),
        }
    }

    /// Waits until no errand is between its last stretch and its save, so a
    /// talk's request is never the one saved.
    fn wait_for_saves(&self) {
        drop(self.saving.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// One run at getting `prompt` ready as a `kind` slot, for
    /// `LocalEngine::prepare_prompt`: read in pieces, then its last stretch
    /// and the save.
    #[allow(clippy::too_many_arguments)]
    fn prepare(
        &self,
        client: &Client,
        url: &str,
        root: &str,
        slot: i32,
        kind: &str,
        prompt: &str,
        errand: &ErrandTurn<'_>,
    ) -> Step<()> {
        let Some(identity) = self.identity(client, root) else {
            return Step::Done(());
        };
        let name = Self::file_name(identity, kind, prompt);
        if self.dir.join(&name).is_file() {
            return Step::Done(());
        }
        let stopped = |why: GiveWay| {
            eprintln!("[LATENCY]     llm> stopped getting {name} ready ({why:?})");
            match why {
                GiveWay::Errand => Step::GaveWay,
                GiveWay::Talk | GiveWay::Closing => Step::Done(()),
            }
        };
        let started = Instant::now();
        let messages = [json!({"role": "system", "content": prompt})];
        match read_in_pieces(client, url, slot, &messages, errand) {
            Ok(None) => {}
            Ok(Some(why)) => return stopped(why),
            Err(error) => {
                eprintln!("[LATENCY]     llm> could not get {name} ready: {error}");
                return Step::Done(());
            }
        }
        {
            let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(why) = errand.give_way() {
                return stopped(why);
            }
            let evaluated = client
                .post(url)
                .json(&json!({
                    "model": "local",
                    "messages": messages,
                    "max_tokens": 1,
                    "stream": false,
                    "cache_prompt": true,
                    "id_slot": slot,
                }))
                .send()
                .and_then(|response| response.error_for_status())
                .and_then(|response| response.json::<Value>());
            if let Err(error) = evaluated {
                eprintln!("[LATENCY]     llm> could not get {name} ready: {error}");
                return Step::Done(());
            }
            match slot_action(client, root, slot, "save", &name) {
                Ok(body) => eprintln!(
                    "[LATENCY]     llm> got {name} ready ahead of its talk ({} tokens) in {:.0}ms",
                    body["n_saved"],
                    started.elapsed().as_secs_f64() * 1_000.0
                ),
                Err(error) => {
                    eprintln!(
                        "[LATENCY]     llm> the server saves no slots, so every talk evaluates its whole prompt: {error}"
                    );
                    self.refused.store(true, Ordering::Relaxed);
                    return Step::Done(());
                }
            }
        }
        self.prune(&[name]);
        Step::Done(())
    }

    fn identity(&self, client: &Client, root: &str) -> Option<&str> {
        self.identity
            .get_or_init(|| {
                let props: Value = client
                    .get(format!("{root}/props"))
                    .timeout(Duration::from_secs(5))
                    .send()
                    .ok()?
                    .error_for_status()
                    .ok()?
                    .json()
                    .ok()?;
                let model = props["model_path"].as_str()?;
                // The path alone is not enough: a model update writes the new
                // weights to the same file.
                let file = fs::metadata(model).ok()?;
                let modified = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
                Some(format!(
                    "{}|{model}|{}|{modified}|{}",
                    props["build_info"].as_str().unwrap_or("unknown build"),
                    file.len(),
                    props["default_generation_settings"]["n_ctx"],
                ))
            })
            .as_deref()
    }

    fn file_name(identity: &str, kind: &str, prompt: &str) -> String {
        let digest = Sha256::new()
            .chain_update(identity)
            .chain_update([0])
            .chain_update(prompt)
            .finalize();
        let hex: String = digest[..8].iter().map(|byte| format!("{byte:02x}")).collect();
        format!("ella-{kind}-{hex}.bin")
    }

    /// Put `prefixes`, each the start of the next, at the head of the slot
    /// before a talk's warm-up evaluates the rest of its prompt: the longest
    /// one already saved is restored, and each longer one is evaluated from
    /// there and saved for next time.
    fn prime(&self, client: &Client, root: &str, slot: i32, prefixes: &[(&str, String)]) -> Primed {
        let mut primed = Primed::default();
        if prefixes.is_empty() || self.refused.load(Ordering::Relaxed) {
            return primed;
        }
        let Some(identity) = self.identity(client, root) else {
            eprintln!("[LATENCY]     llm> no saved slots: the server did not say which model it runs");
            return primed;
        };
        let names: Vec<String> = prefixes
            .iter()
            .map(|(kind, prompt)| Self::file_name(identity, kind, prompt))
            .collect();
        let mut from = 0;
        for index in (0..prefixes.len()).rev() {
            let path = self.dir.join(&names[index]);
            if !path.is_file() {
                continue;
            }
            let started = Instant::now();
            match slot_action(client, root, slot, "restore", &names[index]) {
                Ok(body) => {
                    eprintln!(
                        "[LATENCY]     llm> restored {} ({} tokens) in {:.0}ms",
                        names[index],
                        body["n_restored"],
                        started.elapsed().as_secs_f64() * 1_000.0
                    );
                    primed.restored = body["n_restored"].as_u64();
                    touch(&path);
                    from = index + 1;
                    break;
                }
                Err(error) => {
                    // Most likely saved by a server that could not agree on
                    // its layout. Evaluated again below, and saved afresh.
                    eprintln!("[LATENCY]     llm> could not restore {}: {error}", names[index]);
                    let _ = fs::remove_file(&path);
                }
            }
        }
        for index in from..prefixes.len() {
            let started = Instant::now();
            let evaluated = client
                .post(format!("{root}/v1/chat/completions"))
                .json(&json!({
                    "model": "local",
                    "messages": [{"role": "system", "content": prefixes[index].1}],
                    "max_tokens": 1,
                    "stream": false,
                    "cache_prompt": true,
                    "id_slot": slot,
                }))
                .send()
                .and_then(|response| response.error_for_status())
                .and_then(|response| response.json::<Value>());
            let evaluated = match evaluated {
                Ok(body) => body["timings"]["prompt_n"].clone(),
                Err(error) => {
                    eprintln!("[LATENCY]     llm> could not evaluate the start of the prompt: {error}");
                    return primed;
                }
            };
            primed.evaluated += evaluated.as_u64().unwrap_or(0);
            match slot_action(client, root, slot, "save", &names[index]) {
                Ok(body) => eprintln!(
                    "[LATENCY]     llm> evaluated {evaluated} tokens and saved {} ({} tokens) in {:.0}ms",
                    names[index],
                    body["n_saved"],
                    started.elapsed().as_secs_f64() * 1_000.0
                ),
                Err(error) => {
                    eprintln!(
                        "[LATENCY]     llm> the server saves no slots, so every talk evaluates its whole prompt: {error}"
                    );
                    self.refused.store(true, Ordering::Relaxed);
                    return primed;
                }
            }
        }
        self.prune(&names);
        primed
    }

    /// Keeps the files just used, and the most recently used of the others
    /// like them, up to `SAVED_SLOTS_KEPT` talks' in all, or
    /// `SAVED_JUDGES_KEPT` judges'. Talks' and judges' are counted apart, and
    /// neither is ever pruned to make room for the other.
    fn prune(&self, current: &[String]) {
        let Some(judges) = current.first().map(|name| name.starts_with(JUDGE_FILE)) else {
            return;
        };
        let kept = if judges { SAVED_JUDGES_KEPT } else { SAVED_SLOTS_KEPT };
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut others: Vec<(SystemTime, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("ella-")
                    && name.ends_with(".bin")
                    && name.starts_with(JUDGE_FILE) == judges
                    && !current.contains(&name)
            })
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .collect();
        others.sort_by(|left, right| right.0.cmp(&left.0));
        for (_, path) in others.into_iter().skip(kept.saturating_sub(current.len())) {
            let _ = fs::remove_file(path);
        }
    }

    /// The file a judge's `instructions` are kept in. `None` where the server
    /// keeps no slots, or would not say which model it runs.
    fn judge_file(&self, client: &Client, root: &str, instructions: &str) -> Option<String> {
        if self.refused.load(Ordering::Relaxed) {
            return None;
        }
        let identity = self.identity(client, root)?;
        Some(Self::file_name(identity, "judge", instructions))
    }

    /// Puts the instructions kept as `name` back in the slot, if they were
    /// kept: how many tokens of them came back.
    fn restore(&self, client: &Client, root: &str, slot: i32, name: &str) -> Option<u64> {
        let path = self.dir.join(name);
        if !path.is_file() {
            return None;
        }
        let started = Instant::now();
        match slot_action(client, root, slot, "restore", name) {
            Ok(body) => {
                eprintln!(
                    "[LATENCY]     judge> restored {name} ({} tokens) in {:.0}ms",
                    body["n_restored"],
                    started.elapsed().as_secs_f64() * 1_000.0
                );
                touch(&path);
                Some(body["n_restored"].as_u64().unwrap_or_default())
            }
            Err(error) => {
                // Read again, and kept afresh: see `prime`.
                eprintln!("[LATENCY]     judge> could not restore {name}: {error}");
                let _ = fs::remove_file(&path);
                None
            }
        }
    }

    /// Keeps what the slot holds as `name`. The caller holds `saving` from
    /// the request that read it to here.
    fn keep(&self, client: &Client, root: &str, slot: i32, name: &str) {
        match slot_action(client, root, slot, "save", name) {
            Ok(body) => {
                eprintln!("[LATENCY]     judge> kept {name} ({} tokens)", body["n_saved"]);
                self.prune(&[name.to_owned()]);
            }
            Err(error) => {
                eprintln!("[LATENCY]     judge> the server keeps no slots, so every judge reads its instructions: {error}");
                self.refused.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// How many talk warm-ups are still priming and warming the slot. A reply
/// waits for them here rather than slip in between their requests: the server
/// would take it next, and a slot saved after it would hold the conversation
/// as well as the topic's words. It would wait behind them in the server's
/// queue anyway, so waiting here costs it nothing.
#[derive(Default)]
struct WarmUps {
    running: Mutex<usize>,
    finished: Condvar,
    /// How the last warm-up went, until a reply takes it to report.
    report: Mutex<Option<WarmUpDone>>,
}

/// A finished warm-up, for the reply after it to report.
struct WarmUpDone {
    began: Instant,
    ms: u64,
    restored_tokens: Option<u64>,
    evaluated_tokens: u64,
    errand: Option<Errand>,
}

impl WarmUps {
    fn begin(self: &Arc<Self>) -> WarmUpRunning {
        *self.running.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) += 1;
        WarmUpRunning(Arc::clone(self))
    }

    /// Kept for the next reply. Called before the warm-up's `WarmUpRunning`
    /// is dropped, so a reply waiting on it finds it.
    fn finished_with(&self, done: WarmUpDone) {
        *self.report.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(done);
    }

    fn take_report(&self) -> Option<WarmUpReport> {
        let done = self.report.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()?;
        Some(WarmUpReport {
            began_ms_before: (done.began.elapsed().as_secs_f64() * 1_000.0).round() as u64,
            ms: done.ms,
            restored_tokens: done.restored_tokens,
            evaluated_tokens: done.evaluated_tokens,
            errand: done.errand.map(Errand::name),
        })
    }

    fn wait(&self) {
        let mut running = self.running.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        while *running > 0 {
            running = self
                .finished
                .wait(running)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

/// One warm-up in progress; finished when dropped, however its thread ends.
struct WarmUpRunning(Arc<WarmUps>);

impl Drop for WarmUpRunning {
    fn drop(&mut self) {
        let mut running = self.0.running.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *running = running.saturating_sub(1);
        self.0.finished.notify_all();
    }
}

/// llama-server's own account of a streamed request, from the `timings` on
/// its closing chunk: its time evaluating the prompt, and the tokens it wrote
/// and its time writing them.
#[derive(Default)]
struct ServerTimings {
    prompt_ms: Option<u64>,
    predicted_n: Option<u64>,
    predicted_ms: Option<u64>,
}

impl ServerTimings {
    /// Takes whatever `timings` holds. A later chunk's counts replace an
    /// earlier one's.
    fn read(&mut self, timings: &Value) {
        let ms = |key: &str| timings[key].as_f64().map(|ms| ms.max(0.0).round() as u64);
        if let Some(prompt_ms) = ms("prompt_ms") {
            self.prompt_ms = Some(prompt_ms);
        }
        if let Some(predicted_ms) = ms("predicted_ms") {
            self.predicted_ms = Some(predicted_ms);
        }
        if let Some(predicted) = timings["predicted_n"].as_u64() {
            self.predicted_n = Some(predicted);
        }
    }
}

/// What `SlotStore::prime` did: the tokens it restored from a kept slot, and
/// the tokens it evaluated.
#[derive(Default)]
struct Primed {
    restored: Option<u64>,
    evaluated: u64,
}

/// `POST /slots/{slot}?action=save|restore` for one file in the server's
/// slot directory.
fn slot_action(client: &Client, root: &str, slot: i32, action: &str, filename: &str) -> Result<Value, String> {
    let response = client
        .post(format!("{root}/slots/{slot}?action={action}"))
        .json(&json!({ "filename": filename }))
        .send()
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response.json::<Value>().unwrap_or(Value::Null);
    if status.is_success() {
        Ok(body)
    } else {
        Err(format!(
            "{status} {}",
            body["error"]["message"].as_str().unwrap_or_default()
        ))
    }
}

/// Marks a saved slot as just used, which is what pruning keeps.
fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// How much further each piece of an errand reads into its prompt: about 100
/// tokens, four seconds on a classroom laptop's CPU at 25 tokens a second,
/// and well under one on an M1. A talk opened while an errand runs waits for
/// the piece in hand and no more. llama-server reads a whole request's prompt
/// before it looks at anything else: cancelled 2 s into a 1,400-token prompt
/// on the M1's CPU, a request held the next one for 10.6 s, and the same
/// prompt read in these pieces held it for 0.4 s.
const PIECE_CHARS: usize = 400;

/// The ever-longer starts of `messages` that read it into the slot a piece at
/// a time. Each ends at a space about `PIECE_CHARS` further on, or at the end
/// of a message. The whole of `messages` is not among them: whatever follows
/// the pieces reads the last stretch.
fn pieces_of(messages: &[Value]) -> Vec<Vec<Value>> {
    let mut pieces = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        let content = message["content"].as_str().unwrap_or_default();
        let mut from = 0;
        while let Some(cut) = next_cut(content, from) {
            let mut piece = messages[..index].to_vec();
            let mut start = message.clone();
            start["content"] = Value::String(content[..cut].to_owned());
            piece.push(start);
            pieces.push(piece);
            from = cut;
        }
        if index + 1 < messages.len() {
            pieces.push(messages[..=index].to_vec());
        }
    }
    pieces
}

/// Where the piece of `content` that starts at `from` ends: at the first space
/// at least `PIECE_CHARS` on. `None` when what is left is shorter than that.
fn next_cut(content: &str, from: usize) -> Option<usize> {
    let at_least = from + PIECE_CHARS;
    if at_least >= content.len() {
        return None;
    }
    content
        .char_indices()
        .skip_while(|(at, _)| *at < at_least)
        .find(|(_, character)| character.is_whitespace())
        .map(|(at, _)| at)
}

/// Reads `messages` into the slot one piece at a time, asking before each
/// whether to give way. `None` once every piece is in, so that the request
/// that follows has only the last stretch to read; why it stopped, if it did.
fn read_in_pieces(
    client: &Client,
    url: &str,
    slot: i32,
    messages: &[Value],
    errand: &ErrandTurn<'_>,
) -> EllaResult<Option<GiveWay>> {
    for piece in pieces_of(messages) {
        if let Some(why) = errand.give_way() {
            return Ok(Some(why));
        }
        client
            .post(url)
            .json(&json!({
                "model": "local",
                "messages": piece,
                "max_tokens": 1,
                "temperature": 0.0,
                "stream": false,
                "cache_prompt": true,
                "id_slot": slot,
            }))
            .send()?
            .error_for_status()?
            .bytes()?;
    }
    Ok(errand.give_way())
}

/// `read_in_pieces` for a judge, whose instructions are kept between asks
/// (see `SlotStore`): when `restored` they are in the slot already, and the
/// reading starts after them, since a piece shorter than what the slot holds
/// would have the server throw the rest of it away. When they were not, they
/// are kept as `keep` once read, before the rest of the prompt goes in. The
/// prompt tokens each piece had read are added to `timing`.
#[allow(clippy::too_many_arguments)]
fn read_judge_in_pieces(
    client: &Client,
    url: &str,
    root: &str,
    slot: i32,
    messages: &[Value],
    keep: Option<(&SlotStore, &str)>,
    restored: bool,
    errand: &ErrandTurn<'_>,
    timing: &mut JudgeTiming,
) -> EllaResult<Option<GiveWay>> {
    for piece in pieces_of(messages) {
        if restored && piece.len() == 1 {
            continue;
        }
        if let Some(why) = errand.give_way() {
            return Ok(Some(why));
        }
        // The instructions alone, read whole: kept now, with no talk's request
        // let in between this one and the save.
        let keeping = keep.filter(|_| !restored && piece.len() == 1 && piece[0] == messages[0]);
        let _saving = keeping.map(|(slots, _)| slots.saving.lock().unwrap_or_else(PoisonError::into_inner));
        if keeping.is_some() {
            if let Some(why) = errand.give_way() {
                return Ok(Some(why));
            }
        }
        let read: Value = client
            .post(url)
            .json(&json!({
                "model": "local",
                "messages": piece,
                "max_tokens": 1,
                "temperature": 0.0,
                "stream": false,
                "cache_prompt": true,
                "id_slot": slot,
            }))
            .send()?
            .error_for_status()?
            .json()?;
        timing.read_tokens += read["timings"]["prompt_n"].as_u64().unwrap_or_default();
        if let Some((slots, name)) = keeping {
            slots.keep(client, root, slot, name);
        }
    }
    Ok(errand.give_way())
}

/// What a judge makes of its answer so far, as it streams in: `Some` once it
/// has all it needs, and the rest is not waited for.
type Settle<'a, T> = Option<&'a dyn Fn(&str) -> Option<T>>;

/// The most a cloud reply may write. More than the laptop's 50: DeepSeek writes
/// longer sentences than Ella's 3B model, and a talk partner's ran past 50
/// tokens mid-sentence in the bench, while 30 more of its tokens cost about a
/// third of a second. One that still runs out is cut back to its last whole
/// sentence (`whole_sentences`).
const CLOUD_REPLY_TOKENS: u32 = 80;

/// What a Word of the day answer may run to on the cloud: a few words of
/// Ella's, a short question and two judgements, in JSON, about 40 tokens.
/// One that would need more is not her line, and her fixed one is said.
const CLOUD_WORD_TOKENS: u32 = 200;

/// `text` up to the end of its last whole sentence, or `None` when it has no
/// sentence end at all.
fn whole_sentences(text: &str) -> Option<String> {
    let end = text
        .char_indices()
        .filter(|&(index, c)| {
            matches!(c, '.' | '!' | '?')
                && text[index + c.len_utf8()..].chars().next().map_or(true, |next| {
                    next.is_whitespace() || matches!(next, '"' | '\u{201d}' | '\'' | '\u{2019}')
                })
        })
        .map(|(index, c)| {
            let after = index + c.len_utf8();
            // A closing quote after the mark belongs to the sentence.
            after + text[after..].chars().next().filter(|next| matches!(next, '"' | '\u{201d}' | '\'' | '\u{2019}')).map_or(0, char::len_utf8)
        })
        .last()?;
    let whole = text[..end].trim();
    (!whole.is_empty()).then(|| whole.to_owned())
}

/// What asking the cloud for a judge's answer took.
#[derive(Debug, Clone, Default)]
struct CloudJudgeRun {
    attempts: u32,
    /// From asking to the first word of the first answer.
    first_word_ms: u64,
    read_tokens: u64,
    written_tokens: u64,
}

/// What a judge's failure says of an answer it could not read. The answer
/// itself is logged, never kept in the telemetry: it may quote the learner.
const UNREADABLE: &str = "an answer that could not be read";

/// `why`, cut to the length a judge's telemetry keeps of it.
fn in_brief(why: &str) -> String {
    const MOST: usize = 160;
    let why = why.trim();
    match why.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &why[..end]),
        None => why.to_owned(),
    }
}

/// What came of an errand's streamed request.
enum Answer<T> {
    /// The whole answer, how many prompt tokens the server read for it, and
    /// how many it wrote.
    Written { text: String, read: u64, written: u64 },
    /// Enough of the answer, by the judge's own reckoning, so the rest was not
    /// waited for: dropped, as for a talk (below).
    Settled { value: T, read: u64, written: u64 },
    /// It stopped partway to let something else have the model. Dropping the
    /// response closes the connection, and llama-server stops writing: the M1
    /// took the next request 0.4 s after one was dropped mid-answer.
    GaveWay(GiveWay),
}

/// Sends `body`, a streamed chat request, and gathers what it writes, asking
/// at every line whether to give way, and with every piece of the answer
/// whether `settle` makes enough of it already. With `timings_per_token` in
/// the request, every piece says how much the server has read and written,
/// so an answer stopped early still does.
fn stream_answer<T>(
    client: &Client,
    url: &str,
    body: &Value,
    errand: &ErrandTurn<'_>,
    settle: Settle<'_, T>,
) -> EllaResult<Answer<T>> {
    let response = client.post(url).json(body).send()?.error_for_status()?;
    let mut text = String::new();
    let (mut read, mut written, mut pieces) = (0, 0, 0);
    for line in BufReader::new(response).lines() {
        if let Some(why) = errand.give_way() {
            return Ok(Answer::GaveWay(why));
        }
        let line = line?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        let Ok(chunk) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(prompt_n) = chunk["timings"]["prompt_n"].as_u64() {
            read = prompt_n;
        }
        if let Some(predicted_n) = chunk["timings"]["predicted_n"].as_u64() {
            written = predicted_n;
        }
        if let Some(delta) = chunk["choices"][0]["delta"]["content"].as_str() {
            if delta.is_empty() {
                continue;
            }
            text.push_str(delta);
            pieces += 1;
            if let Some(value) = settle.and_then(|settle| settle(&text)) {
                return Ok(Answer::Settled {
                    value,
                    read,
                    written: written.max(pieces),
                });
            }
        }
    }
    Ok(Answer::Written {
        text,
        read,
        written: written.max(pieces),
    })
}

pub struct LocalEngine {
    client: Client,
    llm_base_url: String,
    llm_slot: i32,
    stt: SttRouter,
    piper_binary: PathBuf,
    piper_voice: PathBuf,
    piper_daemon: Option<Arc<PiperDaemon>>,
    /// Held for its lifetime, not read: dropping this kills the server. An
    /// installed build owns it; a development run leaves it `None` because a
    /// terminal already has one running.
    _llama: Option<LlamaServer>,
    /// Why the server this build should have started did not, in its own
    /// words, for the setup screen's "Try again" to show beside the button.
    llama_error: Option<String>,
    /// Where the start of each free talk's instructions is kept between
    /// talks. `None` without anywhere the server saves slots.
    slots: Option<Arc<SlotStore>>,
    warm_ups: Arc<WarmUps>,
    /// Puts a talk's requests ahead of everything else the model is asked to
    /// do: see `ModelQueue`.
    queue: Arc<ModelQueue>,
    /// The language model over the internet, asked first whenever it
    /// answers, with llama-server behind it for every request: see
    /// `cloud_llm`. `None` when it is off (`ELLA_CLOUD=off`). Everything llama-server is given to keep it ready —
    /// warm-ups, kept slots, errands — goes on as though it were not there,
    /// so a request the cloud fails finds the local model as ready as ever.
    cloud: Option<Arc<CloudLlm>>,
    /// How long a reply waits for the cloud's first word before the laptop's
    /// model starts reading the conversation too (`HEDGE_AFTER`), and how
    /// long before it gives the cloud up (`cloud_llm::REPLY_FIRST_WORD`).
    /// Fields, so tests need not wait seconds.
    hedge_after: Duration,
    reply_first_word: Duration,
    /// Lesson openings the cloud wrote while the learner was on Home: see
    /// `prepare_lesson`.
    lessons: Arc<MadeAhead>,
    /// `ELLA_EARLY_SPEECH`: a free talk's statements are heard as the laptop
    /// writes them, ahead of the reply being settled (`Gate::Early`). Off
    /// unless set, and then every reply is held until it is saved, as before.
    early_speech: bool,
}

/// After this long without the cloud's first word, the laptop's model starts
/// reading the reply's conversation too, as a warm-up does, so that if the
/// cloud never starts (`cloud_llm::REPLY_FIRST_WORD`, 5 s) the reply the
/// laptop then writes finds most of its prompt already read. In 146 replies
/// on 2026-10-12 the cloud's first word took 1.0-1.4 s at the median and
/// 2.8 s at most; on 2026-10-13 one took 4.4 s. One in 25 never came, and
/// the laptop then took 5-11 s more on a slow laptop, most of it reading.
/// A cloud that answers late still answers: the laptop's reading goes on
/// unheard, and the next reply the laptop writes starts from it.
const HEDGE_AFTER: Duration = Duration::from_secs(2);

/// The laptop's model reading a reply's conversation while the cloud is slow
/// to start answering it (`HEDGE_AFTER`).
#[derive(Default)]
struct Hedge {
    state: Mutex<HedgeState>,
    settled: Condvar,
}

#[derive(Default)]
struct HedgeState {
    /// The cloud has answered or been given up: too late to start.
    settled: bool,
    /// The laptop started reading.
    started: bool,
}

impl Hedge {
    /// The cloud has answered, or been given up. Whether the laptop had
    /// started reading by then.
    fn settle(&self) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.settled = true;
        self.settled.notify_all();
        state.started
    }
}

/// The first lines of Ella's lessons, written before they are asked for, by
/// the fingerprint of exactly what the model was asked (Ella Mobile's
/// `lesson_opening.ts`). Asked live, a lesson's opening keeps the learner
/// waiting while the model writes four or five sentences; written while Home
/// showed the lesson, "Start the lesson" says it at once. A line is said once,
/// and only for the very lesson it was written for: one that has changed
/// since asks something else, and its opening is written live.
#[derive(Default)]
struct MadeAhead {
    /// `None` while the line is being written.
    lines: Mutex<HashMap<String, Option<String>>>,
    changed: Condvar,
}

/// How long "Start the lesson" waits on an opening still being written, as
/// when it is pressed the moment Home shows the lesson, before asking the
/// model itself: the one already asked began first, so it is the nearer done.
const MADE_AHEAD_WAIT: Duration = Duration::from_secs(8);

impl MadeAhead {
    /// Whether this call is the one to write the line for `key`: not when it
    /// is written already, or being written. One for a new key takes the
    /// place of every finished line kept for an older one.
    fn claim(&self, key: &str) -> bool {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        if lines.contains_key(key) {
            return false;
        }
        lines.retain(|_, line| line.is_none());
        lines.insert(key.to_owned(), None);
        true
    }

    /// The line written under a claim on `key`; `None` gives the claim up.
    fn keep(&self, key: &str, line: Option<String>) {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        match line {
            Some(line) => {
                lines.insert(key.to_owned(), Some(line));
            }
            None => {
                lines.remove(key);
            }
        }
        drop(lines);
        self.changed.notify_all();
    }

    /// The line written for `key`, taken so it is said once, after waiting
    /// up to `wait` for one still being written.
    fn take(&self, key: &str, wait: Duration) -> Option<String> {
        let deadline = Instant::now() + wait;
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match lines.get(key) {
                None => return None,
                Some(Some(_)) => return lines.remove(key).flatten(),
                Some(None) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return None;
                    }
                    lines = self
                        .changed
                        .wait_timeout(lines, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
            }
        }
    }
}

/// How long a reply may run, in tokens, on the laptop's model and on the
/// cloud's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Budget {
    local: u32,
    cloud: u32,
}

/// A talk's reply: one or two short sentences and a question.
const TALK_BUDGET: Budget = Budget {
    local: 50,
    cloud: CLOUD_REPLY_TOKENS,
};

/// A lesson's: its mark, a reaction of at most twenty words and a question,
/// or an opening or a goodbye of five short sentences.
const LESSON_BUDGET: Budget = Budget {
    local: 110,
    cloud: 140,
};

/// The laptop's lesson reply: its mark, a sentence and a question, in under
/// thirty words (`lesson_prompt::laptop_system_prompt`)...
const LAPTOP_LESSON_TOKENS: u32 = 70;
/// ...or its mark and a sentence alone, where the app says what follows.
const LAPTOP_LESSON_CLOSING_TOKENS: u32 = 40;

/// What the laptop's model is asked for a reply when it is not what the
/// cloud's is: a lesson's own instructions, history and note
/// (`lesson_prompt::laptop_system_prompt`), with a grammar its reply must
/// follow and a budget of its own; or a talk's or chore's own instructions
/// over the same conversation (`laptop_prompts`).
struct Laptop {
    messages: Vec<Value>,
    grammar: Option<String>,
    max_tokens: u32,
    /// Whether Piper may read the reply as it is written. Not a lesson's,
    /// which the app says only once it has put its own lines around it.
    said_as_written: bool,
}

/// Who wrote a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writer {
    Cloud,
    Laptop,
}

/// Every session shares one `id_slot`, so the prefix cached there is
/// whatever the last session left behind. The fingerprint is what says which
/// prompt a turn is actually being generated against: it must hold steady for
/// every turn of one session and must change the moment the topic does.
fn log_prompt(system: &str, slot: i32) {
    eprintln!(
        "[LATENCY]     llm> prompt fp={} len={} slot={slot} cache_prompt=true",
        prompt_fingerprint(system),
        system.len(),
    );
    eprintln!(
        "[LATENCY]     llm> scene: {}…",
        scene_clause(system).chars().take(80).collect::<String>().trim()
    );
}

/// The messages a reply is asked with, for `ELLA_DEBUG_PROMPT`.
fn print_prompt(messages: &[Value]) {
    eprintln!("[PROMPT] ─── chained prompt, {} messages ───", messages.len());
    for (index, message) in messages.iter().enumerate() {
        eprintln!(
            "[PROMPT] {index:>2} {:<9} {}",
            message["role"].as_str().unwrap_or("?"),
            message["content"].as_str().unwrap_or("")
        );
    }
    eprintln!("[PROMPT] ─── end of chained prompt ───");
}

/// The fingerprint a lesson's opening is kept under: everything the model is
/// asked for it.
fn lesson_key(ask: &LessonAsk) -> String {
    prompt_fingerprint(&format!(
        "{}\u{0}{}",
        lesson_prompt::system_prompt(ask),
        lesson_prompt::opening_request(ask)
    ))
}

/// Whether the laptop's lesson reply turns the learner's message down, as
/// its instructions ask for anything romantic, rude or off the lesson
/// (`lesson_prompt::SAFETY`).
fn turns_down(reply: &str) -> bool {
    let lower = reply.to_lowercase().replace('\u{2019}', "'");
    [
        "not something i talk about",
        "not something we talk about",
        "not something i can talk about",
        "only help with this lesson",
        "can't talk about that",
        "cannot talk about that",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

/// What a reply opens with when it praises or encourages an answer.
/// Longer first, so "nice try" is found before "nice".
const PRAISE: &[&str] = &[
    "well done", "nice one", "nice try", "good try", "good job", "great job", "good work", "great work",
    "good effort", "very good", "not quite", "excellent", "brilliant", "perfect", "fantastic",
    "awesome", "wonderful", "amazing", "almost", "great", "nice", "good",
];

/// Words that say a sentence is about the learner's English rather than
/// what they said.
const ABOUT_ENGLISH: &[&str] = &[
    "sentence", "grammar", "tense", "mistake", "correct", "idiom", "phrase", "the word", "your english",
    "your answer", "not used", "not really used", "lesson", "it means", "practis", "practic", "skill",
    "fits well", "\"",
];

/// Words a sentence opens with when it asks for something, as a question
/// the model ended without its question mark: "Can you tell me about the
/// village, please."
const ASKING: &[&str] = &[
    "what", "how", "why", "where", "when", "who", "which", "can", "could", "would", "will", "do", "does", "did",
    "is", "are", "tell", "describe", "share", "let's", "lets",
];

/// What the laptop's model wrote for a lesson reply, once what it gets
/// wrong there is taken out, as measured on 2026-10-14. The app says what the
/// answer showed (`lesson_prompt::laptop_feedback`), so the model's own
/// praise, encouragement and talk about their English go: it praised misses
/// ("Well done! It was fun."), and told a whole sentence it was "a word or
/// two". So does the learner's answer said back to them whole, mistake and
/// all ("I live in Pune since five years."), and a question it has asked
/// before, which it asked three replies running. What is left is a warm
/// sentence and a question; at the ending and the goodbye, one sentence and
/// no question, since the app asks what comes next; after a word or two,
/// the question alone. A reply left with no question where one is due ends
/// on `LESSON_CARRY_ON_LINE`.
fn laptop_lesson_line(
    reply: &str,
    answer: &str,
    asked: &[String],
    skill: &str,
    step: lesson_prompt::LaptopStep,
    short: bool,
    carry_on: &str,
) -> String {
    let said = words_in(answer);
    let skill = skill.to_lowercase();
    let mut warm: Option<String> = None;
    let mut question: Option<String> = None;
    for sentence in sentences(reply) {
        let Some(sentence) = without_praise(sentence).map(|sentence| capitalised(&sentence)) else {
            continue;
        };
        let lower = sentence.to_lowercase();
        let words = words_in(&sentence);
        let echoed = words == said || (words.len() >= 4 && said.windows(words.len()).any(|window| window == words));
        let about_english = ABOUT_ENGLISH.iter().any(|word| lower.contains(word));
        // A question may name the skill: "How often do you play?" in a How
        // often lesson is the question it is there to ask.
        let names_skill = lower.contains(&skill);
        // At the goodbye the app says goodbye; the model's own would make two.
        let signs_off = step == lesson_prompt::LaptopStep::Goodbye
            && ["bye", "see you", "talk again", "take care"].iter().any(|word| lower.contains(word));
        // "Now, tell us what you learned." asks as well.
        let opening = match words.first().map(String::as_str) {
            Some("now" | "so" | "okay" | "ok" | "well" | "then") => words.get(1),
            _ => words.first(),
        };
        let asking = opening.is_some_and(|first| ASKING.contains(&first.as_str()));
        if sentence.ends_with('?') {
            if question.is_none() && !about_english && asked_before(&sentence, asked).is_none() {
                question = Some(sentence);
            }
        } else if warm.is_none()
            && !echoed
            && !about_english
            && !names_skill
            && !signs_off
            && !asking
            // Fewer words are what is left of its praise: "Point!", "Story!";
            // "To see you've explored." and "Started with a personal story."
            // are half a sentence.
            && words.len() >= 3
            && words.first().is_some_and(|first| first != "to" && !(first.len() > 4 && first.ends_with("ed")))
        {
            warm = Some(sentence);
        }
    }
    match step {
        lesson_prompt::LaptopStep::Practise => {
            let question = question.unwrap_or_else(|| carry_on.to_owned());
            match warm.filter(|_| !short) {
                Some(warm) => format!("{warm} {question}"),
                None => question,
            }
        }
        lesson_prompt::LaptopStep::Ending | lesson_prompt::LaptopStep::Goodbye => warm.unwrap_or_default(),
    }
}

/// `sentence` without the praise it opens with, with a capital to start
/// what is left; `None` when the praise is all of it.
fn without_praise(sentence: &str) -> Option<String> {
    let lower = sentence.to_lowercase();
    let Some(praise) = PRAISE.iter().find(|praise| {
        lower.starts_with(*praise) && !lower[praise.len()..].starts_with(|c: char| c.is_alphanumeric())
    }) else {
        return Some(sentence.to_owned());
    };
    let rest = sentence[praise.len()..].trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut letters = rest.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

/// `sentence` with a capital to start.
fn capitalised(sentence: &str) -> String {
    let mut letters = sentence.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// A sentence's words, lower case, without punctuation, for comparing what
/// was said.
fn words_in(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| word.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase())
        .filter(|word| !word.is_empty())
        .collect()
}

/// A lesson's opening as the cloud writes it, from the lesson's own
/// instructions, waiting `first_word` for it to start; `None` for one it
/// does not write, or that leaves nothing to say.
fn cloud_opening(cloud: &CloudLlm, ask: &LessonAsk, first_word: Duration) -> Option<String> {
    let messages = [
        json!({"role": "system", "content": lesson_prompt::system_prompt(ask)}),
        json!({"role": "user", "content": lesson_prompt::opening_request(ask)}),
    ];
    let asked = cloud.ask(
        &messages,
        Ask {
            max_tokens: LESSON_BUDGET.cloud,
            temperature: 0.65,
            json: false,
            first_word,
        },
        |_, _| true,
    );
    match asked {
        Asked::Answered(answer) if answer.cut_short => {
            whole_sentences(answer.text.trim()).and_then(|text| sayable_opening(&text))
        }
        Asked::Answered(answer) => sayable_opening(answer.text.trim()),
        Asked::Unanswered { why, .. } | Asked::Cut { why, .. } => {
            eprintln!("[LATENCY]     llm> lesson opening: the cloud wrote none ({why})");
            None
        }
        Asked::Empty { .. } => None,
    }
}

/// A lesson's opening as Ella can say it: no marks, and something said;
/// `None` for a line with nothing left to say.
fn sayable_opening(text: &str) -> Option<String> {
    let line = one_line(&strip_bracket_tokens(text));
    says_something(&line).then_some(line)
}

/// A lesson's line on one line. The cloud's model sets a lesson's question
/// apart from its reaction with a blank line between, which the talk screen
/// would show as a gap and Piper does not need.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A turn of Ella's lesson as its instructions are made of: everything its
/// opening was asked with (`AppService::start_lesson`), so the two read the
/// same. `None` for any other turn, and for a lesson whose skill the
/// curriculum no longer has, which carries on as a talk.
fn lesson_ask(request: &TutorRequest) -> Option<LessonAsk> {
    let lesson = request.lesson.as_ref()?;
    Some(LessonAsk {
        learner_name: request.learner_name.clone(),
        age: lesson.age,
        topic_id: request.topic_id.clone(),
        topic_label: request.topic_label.clone(),
        level: request.pitch.level.clone(),
        focus: request.pitch.focus.clone()?,
        strand: lesson.strand,
        strengths: lesson.strengths.clone(),
    })
}

/// What this turn of a lesson must do: `lesson_prompt::pacing`, from the
/// learner's answers so far, this one (`request.learner_text`) included, and
/// Ella's judgement of the earlier ones.
fn lesson_pacing(request: &TutorRequest) -> lesson_prompt::Pacing {
    let judged = request.lesson.as_ref().map(|lesson| &lesson.judged);
    let earlier: Vec<&Message> = request
        .messages
        .iter()
        .filter(|message| message.speaker == Speaker::Learner)
        .collect();
    let uses = earlier
        .iter()
        .filter(|answer| judged.and_then(|judged| judged.get(&answer.id)) == Some(&true))
        .count();
    let short = earlier.last().is_some_and(|before| lesson_prompt::very_short(&before.content))
        && lesson_prompt::very_short(&request.learner_text);
    lesson_prompt::pacing(earlier.len() as u32 + 1, uses, short)
}

impl LocalEngine {
    pub fn from_environment(paths: EnginePaths) -> Self {
        let engine_root = resolve_engine_root(paths.engine_root);
        let models_root = resolve_models_root(&engine_root, paths.models_root);
        let canary_path = env::var("ELLA_CANARY_MODEL")
            .map(PathBuf::from)
            .unwrap_or_else(|_| models_root.join("stt").join(CANARY_FILE_NAME));
        let canary_threads = env_i32("ELLA_STT_THREADS", 0);
        let verify_checksum = env::var("ELLA_CANARY_VERIFY_SHA256")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(true);
        // Canary is primary everywhere. On Windows, SAPI is the fallback;
        // elsewhere there is none. `ELLA_STT_ENGINE=windows` swaps the
        // Windows order back to SAPI first.
        let stt_engine = env::var("ELLA_STT_ENGINE").unwrap_or_else(|_| "canary".into());

        // Loaded while llama-server starts rather than before it: checking
        // Canary's whole model against its SHA-256 takes as long as a warm
        // llama-server does, and neither needs the other.
        let stt_loading = thread::spawn(move || {
            let canary = || {
                Box::new(CanaryStt::new(
                    canary_path.clone(),
                    canary_threads,
                    verify_checksum,
                )) as Box<dyn SpeechToTextEngine>
            };
            let windows_stt = || Box::new(WindowsStt::default()) as Box<dyn SpeechToTextEngine>;
            if stt_engine.eq_ignore_ascii_case("windows") {
                SttRouter::new(windows_stt(), Some(canary()))
            } else if cfg!(target_os = "windows") {
                SttRouter::new(canary(), Some(windows_stt()))
            } else {
                SttRouter::new(canary(), None)
            }
        });

        let piper_binary = env::var("ELLA_PIPER_BINARY")
            .map(PathBuf::from)
            .unwrap_or_else(|_| default_piper_binary(&engine_root));
        let piper_voice = env::var("ELLA_PIPER_VOICE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| default_piper_voice(&engine_root, &models_root));
        let daemon_enabled = env::var("ELLA_PIPER_DAEMON")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(true);
        let piper_daemon = daemon_enabled
            .then(|| resident_piper(&piper_binary, &piper_voice))
            .flatten();
        let early_speech = env::var("ELLA_EARLY_SPEECH")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if let Some(daemon) = &piper_daemon {
            daemon.warm();
        }

        // Looked at in the background while llama-server starts.
        let cloud = CloudLlm::from_environment(&models_root);

        // An explicit URL means someone is running their own server — the
        // development scripts, the benchmarks — and Ella must not start a
        // second one against the same model.
        let llama_threads = env_i32("ELLA_LLAMA_THREADS", default_llama_threads());
        let (llama, llm_base_url, llama_error) = match env::var("ELLA_LLM_BASE_URL") {
            Ok(configured) => (None, configured, None),
            Err(_) => match LlamaServer::start(&engine_root, &models_root, {
                eprintln!("[engines] llama-server gets {llama_threads} threads");
                llama_threads
            }) {
                Ok(server) => {
                    let url = server.base_url().to_string();
                    (Some(server), url, None)
                }
                Err(reason) => {
                    // Not fatal: the window still opens and `status()` reports
                    // the language model as unavailable, which is far more use
                    // to a remote tester than a process that refuses to start.
                    eprintln!("[engines] llama-server did not start: {reason}");
                    (None, "http://127.0.0.1:39091/v1".to_string(), Some(reason.to_string()))
                }
            },
        };

        // The server Ella started keeps its slots beside the weights. Someone
        // else's says where it keeps them through ELLA_LLM_SLOT_DIR, which
        // has to match the --slot-save-path it was started with.
        let slot_dir = llama
            .as_ref()
            .and_then(|server| server.slot_dir().map(Path::to_path_buf))
            .or_else(|| env::var_os("ELLA_LLM_SLOT_DIR").map(PathBuf::from));

        let llm_server = match (&llama, &llama_error) {
            (Some(_), _) => "started",
            (None, Some(_)) => "failed",
            (None, None) => "external",
        };
        let stt = stt_loading
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        let (primary_stt, fallback_stt) = stt.status();
        let details = EngineDetails {
            llm_server,
            llama_threads: (llm_server == "started").then_some(llama_threads),
            llama_build: None,
            llama_expected: (llm_server == "started").then_some(EXPECTED_LLAMA).flatten(),
            llm_ctx: None,
            llm_model_mb: fs::metadata(models_root.join("llm").join("model.gguf"))
                .ok()
                .map(|model| model.len() >> 20),
            stt: std::iter::once(primary_stt)
                .chain(fallback_stt)
                .map(|engine| format!("{}{}", engine.name, if engine.ready { "" } else { " (not ready)" }))
                .collect::<Vec<_>>()
                .join(" > "),
            stt_threads: canary_threads,
            piper: if piper_daemon.is_some() { "resident" } else { "one-shot" },
            cloud: cloud.as_ref().map(|cloud| cloud.host()),
            error: llama_error.clone(),
        };

        let engine = Self {
            client: Client::builder()
                .timeout(Duration::from_secs(120))
                .build()
                .expect("reqwest client configuration is valid"),
            llm_base_url,
            llm_slot: env_i32("ELLA_LLM_SLOT", 0),
            stt,
            piper_binary,
            piper_voice,
            piper_daemon,
            _llama: llama,
            llama_error,
            slots: slot_dir.map(|dir| Arc::new(SlotStore::new(dir))),
            warm_ups: Arc::default(),
            queue: Arc::default(),
            cloud,
            hedge_after: HEDGE_AFTER,
            reply_first_word: cloud_llm::REPLY_FIRST_WORD,
            lessons: Arc::default(),
            early_speech,
        };
        // So the first talk, or a bench's, does not go to the laptop only
        // because the first look at the cloud had not come back yet.
        if let Some(cloud) = &engine.cloud {
            cloud.wait_for_first_look(Duration::from_secs(3));
        }
        engine.report_ready(details);
        engine
    }

    /// Writes the launch's `ella_engine` event, with what the server says it
    /// is when there is one to ask.
    fn report_ready(&self, mut details: EngineDetails) {
        if details.llm_server != "failed" {
            let root = self.llm_base_url.trim_end_matches('/').trim_end_matches("/v1");
            let props = self
                .client
                .get(format!("{root}/props"))
                .timeout(Duration::from_secs(2))
                .send()
                .and_then(|response| response.error_for_status())
                .and_then(|response| response.json::<Value>());
            if let Ok(props) = props {
                details.llama_build = props["build_info"].as_str().map(str::to_owned);
                details.llm_ctx = props["default_generation_settings"]["n_ctx"].as_u64();
            }
        }
        if let (Some(expected), Some(build)) = (details.llama_expected, details.llama_build.as_deref()) {
            if !is_build_of(build, expected) {
                eprintln!(
                    "[engines] llama-server is {build}, but this Ella was built for {expected}: \
                     the engine folder is from another version"
                );
            }
        }
        telemetry::engine_ready(&details);
    }

    fn probe(&self, base_url: &str) -> bool {
        let root = base_url.trim_end_matches('/').trim_end_matches("/v1");
        self.client
            .get(format!("{root}/health"))
            .timeout(Duration::from_secs(2))
            .send()
            .map(|response| response.status().is_success())
            .unwrap_or(false)
    }
}

impl TutorEngine for LocalEngine {
    fn status(&self) -> EngineStatus {
        let llm_ready = self.probe(&self.llm_base_url);
        let cloud = self.cloud.as_ref().map(|cloud| cloud.describe());
        let cloud_ready = cloud.as_ref().is_some_and(|(up, _)| *up);
        let (primary_stt, fallback_stt) = self.stt.status();
        let stt_ready = primary_stt.ready
            || fallback_stt
                .as_ref()
                .map(|status| status.ready)
                .unwrap_or(false);
        let voice_sidecar = PathBuf::from(format!("{}.json", self.piper_voice.display()));
        let tts_ready =
            self.piper_binary.is_file() && self.piper_voice.is_file() && voice_sidecar.is_file();
        let mut components = vec![
            EngineComponent {
                name: "Language model".into(),
                ready: llm_ready,
                detail: if llm_ready {
                    format!("Streaming response telemetry at {}", self.llm_base_url)
                } else if let Some(reason) = &self.llama_error {
                    reason.clone()
                } else {
                    format!(
                        "Not reachable at {}. Start it with `npm run engines:local`.",
                        self.llm_base_url
                    )
                },
            },
        ];
        if let Some((ready, detail)) = cloud {
            components.push(EngineComponent {
                name: "Language model (internet)".into(),
                ready,
                detail,
            });
        }
        components.push(EngineComponent {
            name: "Speech recognition (primary)".into(),
            ready: primary_stt.ready,
            detail: primary_stt.detail,
        });
        if let Some(fallback) = fallback_stt {
            components.push(EngineComponent {
                name: "Speech recognition (fallback)".into(),
                ready: fallback.ready,
                detail: fallback.detail,
            });
        }
        components.push(EngineComponent {
            name: "Ella's voice".into(),
            ready: tts_ready,
            detail: if tts_ready {
                self.piper_voice.display().to_string()
            } else {
                format!(
                    "Piper is incomplete. Expected binary {} plus voice {} and its .json sidecar.",
                    self.piper_binary.display(),
                    self.piper_voice.display()
                )
            },
        });
        EngineStatus {
            mode: "local".into(),
            label: if self.cloud.is_some() {
                "Local AI, and the internet's when online — Canary primary".into()
            } else {
                "Local AI — Canary primary".into()
            },
            // Either model will do: a request the cloud cannot answer goes to
            // the local one, and while the local one is not up, the cloud
            // still answers.
            ready: (llm_ready || cloud_ready) && stt_ready,
            components,
        }
    }

    fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
        let text = opening_for(&topic.id, learner_name);
        // llama-server keeps the laptop's own instructions: the cloud keeps
        // nothing of ours between requests.
        let system = laptop_prompts::topic_prompt(learner_name, &topic.id, &topic.label, &pitch.level);
        self.warm_prompt_cache(system.clone(), text.clone(), vec![("topic", system)]);
        Ok(text)
    }

    fn placement_opening(&self, learner_name: &str, age: Option<u8>, returning: bool) -> EllaResult<String> {
        let text = placement_opening_line(learner_name);
        let system = placement_system_prompt(learner_name, age, returning);
        // All of it holds for the whole chat, so all of it can be kept.
        self.warm_prompt_cache(system.clone(), text.clone(), vec![("placement", system)]);
        Ok(text)
    }

    fn prepare(&self, next: &NextTalk) {
        match next {
            NextTalk::Topic {
                learner_name,
                topic_id,
                topic_label,
                level,
            } => self.prepare_prompt("topic", laptop_prompts::topic_prompt(learner_name, topic_id, topic_label, level)),
            NextTalk::Placement {
                learner_name,
                age,
                returning,
            } => self.prepare_prompt("placement", placement_system_prompt(learner_name, *age, *returning)),
        }
    }

    /// Whenever there is a model to teach with: the cloud's, or the
    /// laptop's, which teaches the lesson in smaller pieces
    /// (`lesson_prompt::laptop_system_prompt`), so a lesson never waits for
    /// the internet. Not when neither answers, as when llama-server could
    /// not start and the laptop is offline.
    fn teaches_lessons(&self) -> bool {
        self.llama_error.is_none() || self.cloud.as_ref().is_some_and(|cloud| cloud.usable())
    }

    /// The laptop's lesson instructions are got ready on its model the way a
    /// talk's are, as an errand kept on disk, for whenever it writes a reply
    /// of the lesson. Its opening is written by the cloud straight away, when
    /// the cloud answers, which costs the laptop nothing; otherwise the app
    /// says the laptop's own when the lesson starts.
    fn prepare_lesson(&self, ask: &LessonAsk) {
        self.prepare_prompt("lesson", lesson_prompt::laptop_system_prompt(ask));
        let Some(cloud) = self.cloud.as_ref().filter(|cloud| cloud.usable()).map(Arc::clone) else {
            return;
        };
        let key = lesson_key(ask);
        if !self.lessons.claim(&key) {
            return;
        }
        let lessons = Arc::clone(&self.lessons);
        let ask = ask.clone();
        thread::spawn(move || {
            let started = Instant::now();
            // Nobody is waiting on it yet.
            let line = cloud_opening(&cloud, &ask, cloud_llm::JUDGE_FIRST_WORD);
            eprintln!(
                "[LATENCY]     llm> lesson opening: {} ahead in {:.0}ms",
                if line.is_some() { "written" } else { "not written" },
                started.elapsed().as_secs_f64() * 1_000.0
            );
            lessons.keep(&key, line);
        });
    }

    /// The cloud's opening, written ahead or now; without the cloud, the
    /// laptop's own (`lesson_prompt::laptop_opening`), said at once. Asked
    /// for an opening, the laptop's model made up the learner's last talk,
    /// and on a classroom laptop wrote it for most of a minute.
    fn lesson_opening(&self, ask: &LessonAsk) -> EllaResult<String> {
        let ahead = self.lessons.take(&lesson_key(ask), MADE_AHEAD_WAIT);
        if ahead.is_some() {
            eprintln!("[LATENCY]     llm> lesson opening: the one written ahead");
        }
        let text = ahead
            .or_else(|| {
                let cloud = self
                    .cloud
                    .as_ref()
                    .filter(|cloud| cloud.usable_for_reply(cloud_llm::REPLY_LOOK))?;
                cloud_opening(cloud, ask, cloud_llm::REPLY_FIRST_WORD)
            })
            .unwrap_or_else(|| {
                eprintln!("[LATENCY]     llm> lesson opening: the laptop's own");
                lesson_prompt::laptop_opening(ask)
            });
        // So a reply the laptop writes evaluates only the learner's answer.
        let instructions = lesson_prompt::laptop_system_prompt(ask);
        self.warm_prompt_cache(instructions.clone(), text.clone(), vec![("lesson", instructions)]);
        Ok(text)
    }

    fn prepare_recap(&self, next: &NextRecap) {
        let judge = |instructions: String| self.prepare_prompt_as(Errand::PrepareRecap, "judge", instructions);
        match next {
            NextRecap::Talk { skills } => {
                if !skills.is_empty() {
                    judge(score_prompt(skills));
                }
                judge(CORRECTION_PROMPT.to_owned());
            }
            NextRecap::Placement => judge(PLACEMENT_ASSESSOR_PROMPT.to_owned()),
        }
    }

    fn talk_over(&self) {
        self.queue.talk_over();
    }

    fn hold_for_assessment(&self) -> Option<Held> {
        Some(self.queue.hold(Errand::Assess))
    }

    /// Let go of every errand waiting its turn, so none of them holds the
    /// engine past the moment Ella closes: see `DeferredEngine::shutdown`.
    fn shutdown(&self) {
        self.queue.close();
    }

    fn judges(&self) -> bool {
        true
    }

    fn placement_readiness(
        &self,
        learner_name: &str,
        age: Option<u8>,
        returning: bool,
        messages: &[Message],
    ) -> EllaResult<Option<Readiness>> {
        // The chat's own prompt and history, then the question aside: see
        // `PLACEMENT_CHECK_NOTE` for why it is asked this way.
        let system = placement_system_prompt(learner_name, age, returning);
        let mut request = vec![json!({"role": "system", "content": system})];
        request.extend(chat_messages(messages));
        request.push(json!({"role": "system", "content": PLACEMENT_CHECK_NOTE}));
        // Part of the chat: the next turn reads it, and it reads the chat's own
        // prefix in the slot.
        let _talking = self.queue.talking();
        self.judge("check whether the placement has heard enough", request, 30, None, read_readiness)
            .map(Some)
    }

    fn place(&self, learner_name: &str, messages: &[Message]) -> EllaResult<Option<PlacementReading>> {
        let request = vec![
            json!({"role": "system", "content": PLACEMENT_ASSESSOR_PROMPT}),
            json!({
                "role": "user",
                "content": format!(
                    "Learner's name: {learner_name}\n\nThe learner's answers, in order:\n{}",
                    answers_of(messages)
                ),
            }),
        ];
        self.judge_aside("place", "read a level off the placement", request, 80, None, read_placement, None)
            .map(|(reading, _)| Some(reading))
    }

    fn score(
        &self,
        skills: &[Scorable],
        messages: &[Message],
    ) -> EllaResult<Option<HashMap<String, f64>>> {
        if skills.is_empty() {
            return Ok(None);
        }
        let request = vec![
            json!({"role": "system", "content": score_prompt(skills)}),
            json!({"role": "user", "content": format!("Conversation:\n{}", transcript_of(messages))}),
        ];
        let learner: Vec<&str> = messages
            .iter()
            .filter(|message| message.speaker == Speaker::Learner)
            .map(|message| message.content.as_str())
            .collect();
        // A quote per claim makes the answer longer than a bare score did.
        self.judge_aside(
            "score",
            "score the talk",
            request,
            320,
            None,
            |value| read_scores(value, skills, &learner),
            None,
        )
        .map(|(scores, _)| Some(scores))
    }

    fn correct(&self, answers: &[&str], settled: &dyn Fn(&[String]) -> bool) -> EllaResult<Option<Corrections>> {
        if answers.is_empty() {
            return Ok(Some(Corrections { lines: Vec::new(), cloud: false }));
        }
        let (request, budget) = correction_request(answers);
        let schema = json!({
            "type": "object",
            "properties": {
                "lines": {
                    "type": "array",
                    "items": {"type": "string"},
                    "minItems": answers.len(),
                    "maxItems": answers.len(),
                },
            },
            "required": ["lines"],
        });
        // On a laptop's CPU each corrected answer is seconds of the recap's
        // wait, so `settled` is asked as each one comes in. The lines it has
        // already said no to are not put to it again, even when the answer
        // starts over after a talk. The cloud's answer is read whole: all of
        // it took 2-4.5 s for testers' talks on 2026-10-13, and the recap
        // shows more than one fix from it.
        let asked = Cell::new(0);
        let settle = |text: &str| {
            let lines = lines_so_far(text);
            if lines.len() <= asked.get() || lines.len() >= answers.len() {
                return None;
            }
            asked.set(lines.len());
            settled(&lines).then_some(lines)
        };
        self.judge_aside(
            "correct",
            "correct the answers",
            request,
            budget,
            Some(schema),
            |value| read_corrections(value, answers.len()),
            Some(&settle),
        )
        .map(|(lines, cloud)| Some(Corrections { lines, cloud }))
    }

    fn correct_online(&self, answers: &[&str]) -> Option<Corrections> {
        if answers.is_empty() {
            return Some(Corrections { lines: Vec::new(), cloud: true });
        }
        let cloud = self.cloud.as_ref().filter(|cloud| cloud.usable_for_judge())?;
        let (request, budget) = correction_request(answers);
        let asked = Instant::now();
        let judged = self.judge_cloud(cloud, "correct the answers", &request, budget, &|value| {
            read_corrections(value, answers.len())
        });
        let (status, run, error) = match &judged {
            Ok((_, run)) => ("ok", run.clone(), None),
            Err(why) => ("error", CloudJudgeRun::default(), Some(in_brief(why))),
        };
        record_judge(JudgeTiming {
            judge: "correct",
            backend: "cloud",
            status,
            error,
            waited_ms: run.first_word_ms,
            ms: (asked.elapsed().as_secs_f64() * 1_000.0).round() as u64,
            attempts: run.attempts,
            read_tokens: run.read_tokens,
            written_tokens: run.written_tokens,
            ..JudgeTiming::default()
        });
        judged.ok().map(|(lines, _)| Corrections { lines, cloud: true })
    }

    fn cloud_json(&self, messages: &[Value], why: &'static str) -> Option<CloudJson> {
        let cloud = self
            .cloud
            .as_ref()
            .filter(|cloud| cloud.usable_for_reply(cloud_llm::REPLY_LOOK))?;
        if env::var("ELLA_DEBUG_PROMPT").is_ok() {
            print_prompt(messages);
        }
        let asked = cloud.ask(
            messages,
            Ask {
                max_tokens: CLOUD_WORD_TOKENS,
                temperature: 0.7,
                json: true,
                first_word: self.reply_first_word,
            },
            |_, _| true,
        );
        let (answer, failed, ms) = match asked {
            Asked::Answered(answer) => {
                let ms = answer.ms;
                (Some(answer), "", ms)
            }
            Asked::Unanswered { ms, .. } | Asked::Empty { ms } => (None, "unanswered", ms),
            Asked::Cut { ms, .. } => (None, "cut", ms),
        };
        let usage = answer.as_ref().map(|answer| answer.usage).unwrap_or_default();
        telemetry::record_llm_run(LlmRun {
            why,
            backend: "cloud",
            failed,
            wait_ms: 0,
            errand: None,
            ttft_ms: answer.as_ref().map_or(ms, |answer| answer.ttft_ms).round() as u64,
            ms: ms.round() as u64,
            prompt_tokens: (usage.prompt > 0).then_some(usage.prompt),
            prompt_evaluated: (usage.prompt > 0).then_some(usage.miss),
            prompt_ms: None,
            gen_tokens: (usage.completion > 0).then_some(usage.completion),
            gen_ms: None,
        });
        let Some(answer) = answer.filter(|answer| !answer.cut_short) else {
            eprintln!("[LATENCY]     word> {why}: no answer from the cloud after {ms:.0}ms; Ella says her own line");
            return None;
        };
        eprintln!(
            "[LATENCY]     word> {why}: cloud first word +{:.1}ms, done +{:.1}ms: {}",
            answer.ttft_ms,
            answer.ms,
            answer.text.trim()
        );
        Some(CloudJson {
            value: json_object_in(&answer.text)?,
            ttft_ms: answer.ttft_ms,
            ms: answer.ms,
        })
    }

    fn opening_in_chore(&self, context: &ChoreContext, learner_name: &str) -> EllaResult<String> {
        let text = chore_opening_for(&context.chore_id)
            .map(str::to_owned)
            .unwrap_or_else(|| fallback_opening(context));
        let system = laptop_prompts::chore_prompt(learner_name, context);
        // Everything that moves between turns is in the turn's note, so the
        // whole of this is the same for every talk of this chore at this level.
        self.warm_prompt_cache(system.clone(), text.clone(), vec![("chore", system)]);
        Ok(text)
    }

    fn reply(&self, request: &TutorRequest) -> EllaResult<GeneratedReply> {
        self.reply_speaking(request, None)
    }

    fn reply_speaking(
        &self,
        request: &TutorRequest,
        early: Option<Arc<dyn SpeechSink>>,
    ) -> EllaResult<GeneratedReply> {
        if let Some(ask) = lesson_ask(request) {
            return self.lesson_reply(request, &ask);
        }
        let system = match (&request.placement, &request.chore) {
            (Some(brief), _) => placement_system_prompt(&request.learner_name, brief.age, brief.returning),
            (None, Some(context)) => chore_system_prompt(&request.learner_name, context),
            (None, None) => ella_system_prompt(
                &request.learner_name,
                &request.topic_id,
                &request.topic_label,
                &request.pitch,
            ),
        };
        // The laptop's own instructions, where they are not the cloud's
        // (`laptop_prompts`). The placement chat's are the same for both: its
        // readiness check is read off its prefix in the slot.
        let laptop_system = match (&request.placement, &request.chore) {
            (Some(_), _) => system.clone(),
            (None, Some(context)) => laptop_prompts::chore_prompt(&request.learner_name, context),
            (None, None) => laptop_prompts::topic_prompt(
                &request.learner_name,
                &request.topic_id,
                &request.topic_label,
                &request.pitch.level,
            ),
        };
        let mut history = self.history_messages(request);
        // Everything that moves between turns goes here, after the whole
        // cached conversation, so the prefix llama.cpp has already evaluated
        // stays byte-identical from the first turn to the last.
        let turn_note = match (&request.placement, &request.chore) {
            (Some(brief), _) => brief.closing.then(|| PLACEMENT_CLOSING_NOTE.to_owned()),
            (None, Some(context)) => chore_turn_message(context, request.turn, &request.learner_text),
            (None, None) => free_closing_note(request.turn),
        };
        if let Some(note) = turn_note {
            history.insert(
                history.len().saturating_sub(1),
                json!({"role": "system", "content": note}),
            );
        }
        // A free talk's aim, for the cloud's model alone (`aim_note`).
        let aim = match (&request.placement, &request.chore) {
            (None, None) => request
                .pitch
                .focus
                .as_ref()
                .filter(|_| aims_at_skill(request.turn))
                .map(aim_note),
            _ => None,
        };

        // Sentences are synthesized as the model writes them but held back:
        // Piper's time overlaps the model's, and none of it is heard until the
        // reply is settled and the caller has saved the turn. Then the
        // sentences already synthesized are released at once and the rest as
        // they are ready, so the text and the voice still arrive together,
        // and a ledger turn that has to be generated again is no different
        // from any other here.
        //
        // Needs a resident Piper; one-shot Piper loads the voice per call,
        // which would cost more per sentence than the overlap saves.
        let generation_started = Instant::now();
        let mut pipeline = self
            .piper_daemon
            .as_ref()
            .filter(|daemon| daemon.usable())
            .map(|daemon| SpeechPipeline::start(Arc::clone(daemon), None, generation_started));
        if pipeline.is_none() {
            telemetry::note("no_audio_ahead");
        }
        // With `ELLA_EARLY_SPEECH`, a free talk's statements are heard as the
        // laptop writes them. Only a free talk's: a chore's sentences can be
        // dropped as said before and its figure can send it back to be
        // written again, a placement's closing reply loses its question, and
        // the talk's last two replies close it. Whatever the checks below do
        // to this reply, what was heard stays at its start (`AppService`
        // saves it there), because they only ever touch its questions.
        let speaks_early = self.early_speech
            && request.chore.is_none()
            && request.placement.is_none()
            && free_closing_note(request.turn).is_none();
        if let (Some(pipeline), Some(early)) = (pipeline.as_mut(), early.filter(|_| speaks_early)) {
            pipeline.allow_early(early);
        }

        let first = self.stream_once(&system, &laptop_system, &history, None, aim.as_deref(), pipeline.as_mut(), TALK_BUDGET)?;
        // Only the first generation feeds the speaker; a regenerated reply is
        // said from scratch by the caller. Whatever is still being synthesized
        // carries on while the reply is checked.
        if let Some(pipeline) = pipeline.as_mut() {
            pipeline.close();
        }
        let (mut text, signal) = take_signal(&first.text);
        if request.placement.as_ref().is_some_and(|brief| brief.closing) {
            text = without_trailing_question(&text).unwrap_or_else(|| PLACEMENT_WRAP.to_owned());
        }

        // Free conversation: no ledger to enforce, but a question Ella has
        // already asked and the learner has answered is its own failure. An
        // unanswered question may be rephrased when the learner dodges it.
        let Some(ledger) = request.chore.as_ref().and_then(|c| c.ledger.as_ref()) else {
            let asked = answered_questions(&request.messages, Some(&request.learner_text));
            if let Some(already) = repeated_question(&text, &asked) {
                eprintln!("[LATENCY]     llm> repeated question: {already:?} - regenerating once");
                telemetry::note("repeated_question");
                let corrective = format!(
                    "You already asked them: \"{already}\". Do not ask it again, even in different \
                     words. In at most 25 words, briefly respond to their latest answer and ask \
                     one concise question about something new."
                );
                // Piper stops reading the first attempt rather than compete with
                // the model's second one. In the rare case that the second
                // comes back empty, the caller says the first one itself.
                drop(pipeline.take());
                let second = self.stream_once(
                    &system,
                    &laptop_system,
                    &history,
                    Some(&corrective),
                    None,
                    None,
                    TALK_BUDGET,
                )?;
                let (retry_text, _) = take_signal(&second.text);
                // Once only. Whatever the second asks again is dropped rather
                // than written a third time: another generation costs the
                // learner more silence than the question is worth.
                let retry_text = match without_repeated_questions(&retry_text, &asked) {
                    Some(kept) => {
                        eprintln!("[LATENCY]     llm> the rewrite repeated a question - removed it");
                        telemetry::note("rewrite_repeat_dropped");
                        kept
                    }
                    None => retry_text,
                };
                if !retry_text.is_empty() {
                    telemetry::note("rewrite_used");
                    return Ok(GeneratedReply {
                        marks: Marks::default(),
                        text: retry_text,
                        ttft_ms: first.ttft_ms,
                        completion_ms: first.completion_ms + second.completion_ms,
                        named_figure: None,
                        signal: None,
                        regenerated: true,
                        pending: None,
                    });
                }
                telemetry::note("rewrite_empty");
            }
            // A question asked again ahead of a new one is dropped without
            // writing the reply again: what is left still ends on something
            // new to answer. Nothing is dropped from a reply that is all
            // repeats; it is said as it is.
            if let Some(kept) = without_repeated_questions(&text, &asked).filter(|kept| !kept.is_empty()) {
                eprintln!("[LATENCY]     llm> dropped a question asked earlier in the talk");
                telemetry::note("repeat_dropped");
                text = kept;
            }
            return Ok(GeneratedReply {
                marks: Marks::default(),
                pending: PendingSpeech::matching(pipeline, &text),
                text,
                ttft_ms: first.ttft_ms,
                completion_ms: first.completion_ms,
                named_figure: None,
                signal,
                regenerated: false,
            });
        };

        let said = said_sentences(&request.messages);
        // A yes to the figure on the table is the deal, whether or not the
        // model wrote [DEAL]; on the Windows test laptop it wrote it for
        // neither of the tenant's. A new figure in answer to a yes is the
        // character bargaining against itself, so the line authored for
        // agreeing is said instead.
        if !ledger.agreed && takes_the_offer(&request.learner_text, ledger.current) {
            let named = extract_figure(&text, &ledger.spec);
            // Agreeing is the one time saying the figure again is the point,
            // so nothing is dropped from it as said before.
            let agreeing = if text.is_empty() || named.is_some_and(|value| value != ledger.current) {
                ledger.spec.acceptance.clone()
            } else {
                text
            };
            eprintln!(
                "[LATENCY]     llm> they took {} {} - that is the deal",
                ledger.spec.unit, ledger.current
            );
            telemetry::note("took_offer");
            return Ok(GeneratedReply {
                marks: Marks::default(),
                pending: PendingSpeech::matching(pipeline, &agreeing),
                text: agreeing,
                named_figure: None,
                signal: Some(TurnSignal::Deal),
                regenerated: false,
                ttft_ms: first.ttft_ms,
                completion_ms: first.completion_ms,
            });
        }

        let figure = settled_figure(
            &text,
            &request.learner_text,
            signal,
            &ledger.spec,
            ledger.current,
        );
        let legal = figure.map_or(true, |value| ledger.spec.accepts(ledger.current, value));
        if legal {
            // What it has already said goes; the audio made ahead then no
            // longer matches and is made again.
            let final_text = partner_reply(voiced(text, signal, &ledger.spec), &said, &ledger.spec, ledger.current);
            // The figure held, so the audio synthesized ahead is the audio for
            // the reply being returned — unless `voiced` substituted the
            // authored line for a wordless turn, which `matching` catches.
            return Ok(GeneratedReply {
                marks: Marks::default(),
                pending: PendingSpeech::matching(pipeline, &final_text),
                text: final_text,
                named_figure: figure,
                signal,
                regenerated: false,
                ttft_ms: first.ttft_ms,
                completion_ms: first.completion_ms,
            });
        }
        drop(pipeline);

        // The character named a figure past its own limit, or conceded more in
        // one move than the chore allows. Regenerating costs one extra
        // generation on a rare turn; the alternative is the app clamping its
        // state while the reply on screen names a number the bar disagrees
        // with, which reads as a bug to the learner.
        let broken = figure.unwrap_or_default();
        eprintln!(
            "[LATENCY]     llm> ledger break: named {} {broken}, current {} (limit {}, max step {}) - regenerating once",
            ledger.spec.unit, ledger.current, ledger.spec.limit, ledger.spec.max_step
        );
        telemetry::note("ledger_break");
        let corrective = format!(
            "That reply broke your own position: you named {} {broken}. The figure must \
             stay on your side of {} {} and move by at most {} {} from {} {}. Write the \
             reply again, in character, with a figure that obeys that.",
            ledger.spec.unit,
            ledger.spec.unit,
            ledger.spec.limit,
            ledger.spec.unit,
            ledger.spec.max_step,
            ledger.spec.unit,
            ledger.current,
        );
        let second = self.stream_once(&system, &laptop_system, &history, Some(&corrective), None, None, TALK_BUDGET)?;
        let (retry_text, retry_signal) = take_signal(&second.text);
        let retry_figure = settled_figure(
            &retry_text,
            &request.learner_text,
            retry_signal,
            &ledger.spec,
            ledger.current,
        );
        let retry_legal = retry_figure.map_or(true, |value| ledger.spec.accepts(ledger.current, value));
        if retry_legal {
            let retry_text = partner_reply(
                voiced(retry_text, retry_signal, &ledger.spec),
                &said,
                &ledger.spec,
                ledger.current,
            );
            return Ok(GeneratedReply {
                marks: Marks::default(),
                text: retry_text,
                named_figure: retry_figure,
                signal: retry_signal,
                regenerated: true,
                ttft_ms: first.ttft_ms,
                completion_ms: first.completion_ms + second.completion_ms,
                pending: None,
            });
        }

        // Broke it twice. Use the line authored with the chore, which is what
        // guarantees a chore stays unwinnable by cheese even when the model
        // digs in — or, once that has been said, the figure as it stands. The
        // figure does not move.
        eprintln!("[LATENCY]     llm> ledger break twice - falling back to the authored refusal");
        telemetry::note("ledger_break_twice");
        Ok(GeneratedReply {
            marks: Marks::default(),
            text: holding_line(&ledger.spec, ledger.current, &said),
            named_figure: None,
            signal: None,
            regenerated: true,
            ttft_ms: first.ttft_ms,
            completion_ms: first.completion_ms + second.completion_ms,
            pending: None,
        })
    }
    fn uses_native_stt(&self) -> bool {
        true
    }

    fn transcribe(&self, samples: &[i16], sample_rate: u32) -> EllaResult<Transcription> {
        self.stt.transcribe(samples, sample_rate)
    }

    fn speak(
        &self,
        text: &str,
        speech: Option<Arc<dyn SpeechSink>>,
    ) -> EllaResult<SynthesizedAudio> {
        self.speak_in_sentences(text, speech)
    }

    fn synthesize(&self, text: &str) -> EllaResult<SynthesizedAudio> {
        let voice_sidecar = PathBuf::from(format!("{}.json", self.piper_voice.display()));
        if !self.piper_binary.is_file() || !self.piper_voice.is_file() || !voice_sidecar.is_file() {
            return Ok(SynthesizedAudio {
                audio: None,
                first_audio_ms: None,
                completion_ms: None,
                words: Vec::new(),
                phonemes: Vec::new(),
                segments: 0,
            });
        }
        if let Some(daemon) = self.piper_daemon.as_ref().filter(|daemon| daemon.usable()) {
            eprintln!(
                "[LATENCY]     tts> asking resident Piper for {} chars of text",
                text.chars().count()
            );
            match daemon.synthesize(text) {
                Ok(speech) => {
                    let words = word_spans(text, &speech.pcm, speech.sample_rate);
                    let encode_started = Instant::now();
                    let base64 = STANDARD.encode(raw_pcm_to_wav(&speech.pcm, speech.sample_rate, 1));
                    eprintln!(
                        "[LATENCY]     tts> wav+base64 encode took {:.1}ms ({} chars)",
                        encode_started.elapsed().as_secs_f64() * 1_000.0,
                        base64.len()
                    );
                    return Ok(SynthesizedAudio {
                        audio: Some(AudioPayload {
                            mime_type: "audio/wav".into(),
                            base64,
                        }),
                        first_audio_ms: Some(speech.first_audio_ms),
                        completion_ms: Some(speech.completion_ms),
                        words,
                        phonemes: phoneme_spans(&speech.alignment, speech.sample_rate, 0),
                        segments: 0,
                    });
                }
                Err(error) => eprintln!(
                    "[LATENCY]     tts> resident Piper failed ({error}); falling back to one-shot Piper"
                ),
            }
        }
        self.synthesize_oneshot(text)
    }
}

impl LocalEngine {
    /// Sentence-stream an already-written line. Same pipeline as a reply; the
    /// only difference is that the whole text arrives in one push instead of
    /// token by token, so every sentence is queued immediately and Piper is the
    /// only thing the learner waits on.
    fn speak_in_sentences(
        &self,
        text: &str,
        speech: Option<Arc<dyn SpeechSink>>,
    ) -> EllaResult<SynthesizedAudio> {
        let Some(daemon) = self.piper_daemon.as_ref().filter(|daemon| daemon.usable()) else {
            return self.synthesize(text);
        };
        let mut pipeline = SpeechPipeline::start(Arc::clone(daemon), speech, Instant::now());
        pipeline.push(text);
        let streamed = pipeline.finish();
        // An authored line is never regenerated, so what was spoken is what the
        // screen shows; `resolve` still guards a pipeline that died partway.
        let (audio, played) = streamed.resolve(text);
        match audio {
            Some(audio) => Ok(SynthesizedAudio {
                segments: played,
                ..audio
            }),
            None => self.synthesize(text),
        }
    }

    /// Fire-and-forget llama.cpp prompt-cache warmup with this session's stable
    /// prefix, so turn 1 does not pay full prompt evaluation. Both kinds of
    /// session open on an authored line, so both can do this off the clock.
    ///
    /// `prefixes` are starts of `system` that other talks share, shortest
    /// first. Whichever are saved are restored before the warm-up, so it
    /// evaluates only what follows them: see `SlotStore`.
    fn warm_prompt_cache(&self, system: String, opening: String, prefixes: Vec<(&'static str, String)>) {
        let client = self.client.clone();
        let url = format!(
            "{}/chat/completions",
            self.llm_base_url.trim_end_matches('/')
        );
        let root = self
            .llm_base_url
            .trim_end_matches('/')
            .trim_end_matches("/v1")
            .to_owned();
        let slot = self.llm_slot;
        let slots = self.slots.clone();
        // Counted before the thread starts, so a reply sent the moment the
        // talk opens still finds it running, and an errand asking whether to
        // give way finds the talk open.
        let running = self.warm_ups.begin();
        let talking = self.queue.talking();
        let warm_ups = Arc::clone(&self.warm_ups);
        let errand = self.queue.running();
        thread::spawn(move || {
            let _running = running;
            let _talking = talking;
            let started = Instant::now();
            let mut primed = Primed::default();
            if let Some(slots) = &slots {
                slots.wait_for_saves();
                primed = slots.prime(&client, &root, slot, &prefixes);
            }
            let mut evaluated = 0;
            // This request, not the first turn, is the one that swaps the slot
            // from the previous session's prompt to this one's. Whatever it
            // reuses is what survived the switch, so its counts are the ones
            // that say whether a topic change really evicts the old prefix.
            let fingerprint = prompt_fingerprint(&system);
            let result = client
                .post(url)
                .json(&json!({
                    "model": "local",
                    "messages": [
                        {"role": "system", "content": system},
                        {"role": "assistant", "content": opening},
                    ],
                    "max_tokens": 1,
                    "stream": false,
                    "cache_prompt": true,
                    "id_slot": slot,
                }))
                .send();
            match result {
                Ok(response) => {
                    let status = response.status();
                    let took_ms = started.elapsed().as_secs_f64() * 1_000.0;
                    eprintln!(
                        "[LATENCY]     llm> session prompt-cache warmup took {took_ms:.0}ms \
                         (status {status}) fp={fingerprint} slot={slot}"
                    );
                    let body = response.json::<Value>().unwrap_or(Value::Null);
                    evaluated = body["timings"]["prompt_n"].as_u64().unwrap_or(0);
                    match (
                        body["timings"]["prompt_n"].as_i64(),
                        body["usage"]["prompt_tokens"].as_i64(),
                    ) {
                        (Some(evaluated), Some(total)) => eprintln!(
                            "[LATENCY]     llm> warmup took the slot: evaluated {evaluated} of \
                             {total} prompt tokens, {} reused",
                            total - evaluated
                        ),
                        (Some(evaluated), None) => eprintln!(
                            "[LATENCY]     llm> warmup took the slot: evaluated {evaluated} prompt tokens"
                        ),
                        _ => eprintln!(
                            "[LATENCY]     llm> warmup took the slot: no token counts reported"
                        ),
                    }
                }
                Err(error) => {
                    eprintln!("[LATENCY]     llm> session prompt-cache warmup failed: {error}")
                }
            }
            warm_ups.finished_with(WarmUpDone {
                began: started,
                ms: (started.elapsed().as_secs_f64() * 1_000.0).round() as u64,
                restored_tokens: primed.restored,
                evaluated_tokens: primed.evaluated + evaluated,
                errand,
            });
        });
    }

    /// One reply of Ella's lesson: its instructions, the lesson so far with
    /// her marks on it, and a note on what this reply must do just before the
    /// learner's latest answer, where it leaves the cached prefix alone.
    /// Spoken as it is written, like any reply; her marks are read off it
    /// and never reach Piper or the screen.
    ///
    /// The cloud's model is told the lesson whole. The laptop's, when it
    /// writes the reply, is told its own (`lesson_prompt::laptop_system_prompt`)
    /// and held to a mark and then words by a grammar, and at the ending and
    /// the goodbye the app says what follows its sentence
    /// (`lesson_prompt::laptop_closing`). Whichever wrote it, a reply with
    /// nothing left to say once its marks are off is never an error that
    /// leaves the learner stuck: the app says something instead.
    ///
    /// The free talk's guard against a question asked again is left out, as
    /// the phone's lesson has none: a lesson asks for the same skill again and
    /// again by design, and its note moves each reply on.
    fn lesson_reply(&self, request: &TutorRequest, ask: &LessonAsk) -> EllaResult<GeneratedReply> {
        let system = lesson_prompt::system_prompt(ask);
        let judged = request
            .lesson
            .as_ref()
            .map(|lesson| lesson.judged.clone())
            .unwrap_or_default();
        let history = lesson_prompt::history(&request.messages, &judged, &request.learner_text);
        let noted = |system: &str, note: String| {
            let mut messages = vec![json!({"role": "system", "content": system})];
            messages.extend(history.iter().cloned());
            messages.insert(messages.len() - 1, json!({"role": "system", "content": note}));
            messages
        };
        let answers = request
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Learner)
            .count() as u32
            + 1;
        let step = lesson_prompt::laptop_step(answers);
        let short = lesson_prompt::laptop_short(&request.learner_text);
        let asked = asked_questions(&request.messages);
        let last_question = request
            .messages
            .iter()
            .rev()
            .find(|message| message.speaker == Speaker::Ella)
            .and_then(|message| trailing_question(&message.content));
        // The mark, where the app can read it off the answer itself.
        let read = lesson_prompt::laptop_read(ask, answers, &request.learner_text);
        let laptop = Laptop {
            messages: noted(
                &lesson_prompt::laptop_system_prompt(ask),
                lesson_prompt::laptop_note(ask, answers, read, last_question),
            ),
            grammar: Some(lesson_prompt::laptop_grammar(step, read)),
            max_tokens: match step {
                lesson_prompt::LaptopStep::Practise => LAPTOP_LESSON_TOKENS,
                _ => LAPTOP_LESSON_CLOSING_TOKENS,
            },
            said_as_written: false,
        };
        let mut pipeline = self
            .piper_daemon
            .as_ref()
            .filter(|daemon| daemon.usable())
            .map(|daemon| SpeechPipeline::start(Arc::clone(daemon), None, Instant::now()));
        if pipeline.is_none() {
            telemetry::note("no_audio_ahead");
        }
        log_prompt(&system, self.llm_slot);
        let (written, writer) = self.stream_reply(
            noted(&system, lesson_pacing(request).note),
            Some(laptop),
            false,
            None,
            pipeline.as_mut(),
            LESSON_BUDGET,
        )?;
        let mut marks = lesson_prompt::marks(&written.text);
        let mut text = one_line(&strip_bracket_tokens(&written.text));
        if writer == Writer::Laptop && turns_down(&text) {
            // Its instructions have it turn down what the content filter
            // lets through, such as a compliment or a hug. The app says what
            // the filter's own turn says: never praise for it, nor the
            // goodbye, whatever form of the skill the message happens to show.
            telemetry::note("lesson_laptop");
            telemetry::note("lesson_turned_down");
            text = safety::redirect_reply(last_question);
            marks = Marks { used: Some(false), goodbye: false };
        } else if writer == Writer::Laptop {
            telemetry::note("lesson_laptop");
            if read.is_some() {
                telemetry::note("lesson_mark_read");
            }
            // The app's own read of the form outranks the model's mark.
            marks.used = read.or(marks.used);
            // Cut short by its budget, a reply keeps its whole sentences.
            if let Some(whole) = whole_sentences(&text) {
                text = whole;
            }
            let said = laptop_lesson_line(
                &text,
                &request.learner_text,
                &asked,
                &ask.focus.label,
                step,
                short,
                lesson_prompt::laptop_carry_on(answers),
            );
            // The app says what the answer showed, and what comes after the
            // model's sentence at the ending and the goodbye.
            let feedback = (step != lesson_prompt::LaptopStep::Goodbye)
                .then(|| lesson_prompt::laptop_feedback(ask, marks.used, short, answers))
                .flatten();
            text = [feedback, Some(said), lesson_prompt::laptop_closing(ask, step)]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            marks.goodbye = step == lesson_prompt::LaptopStep::Goodbye;
        }
        if !says_something(&text) {
            // The laptop's model, before it was held to words, wrote a mark
            // alone at a seventh answer, four times running.
            eprintln!("[LATENCY]     llm> the lesson's reply said nothing; the app says something instead");
            telemetry::note("lesson_said_nothing");
            text = if marks.goodbye {
                lesson_prompt::laptop_closing(ask, lesson_prompt::LaptopStep::Goodbye).unwrap_or_default()
            } else {
                lesson_prompt::LESSON_CARRY_ON_LINE.to_owned()
            };
        }
        if let Some(pipeline) = pipeline.as_mut() {
            pipeline.close();
        }
        if marks.used.is_none() {
            telemetry::note("lesson_unmarked");
        }
        Ok(GeneratedReply {
            pending: PendingSpeech::matching(pipeline, &text),
            text,
            ttft_ms: written.ttft_ms,
            completion_ms: written.completion_ms,
            named_figure: None,
            signal: None,
            regenerated: false,
            marks,
        })
    }

    /// Build the message array once per turn. Full history every time is
    /// deliberate: a sliding window changes the prompt prefix and defeats
    /// llama.cpp's prompt cache (TTFT 0.5s -> 3.5s).
    fn history_messages(&self, request: &TutorRequest) -> Vec<Value> {
        let mut messages = chat_messages(&request.messages);
        messages.push(json!({"role": "user", "content": request.learner_text}));
        messages
    }

    /// One JSON answer from the model, asked inside a talk: the placement
    /// chat's check, which shares the chat's prefix in the slot and is read by
    /// the chat's next turn. Not streamed, because nothing of it is spoken, and
    /// `response_format` has llama.cpp constrain the output to JSON. `read`
    /// says whether the answer is usable; one that is not is asked for once
    /// more before giving up with an error, so the caller can ask again later
    /// rather than record a guess.
    ///
    /// The judges asked once a talk is over go through `judge_aside`, which
    /// lets the next talk go first.
    fn judge<T>(
        &self,
        label: &str,
        messages: Vec<Value>,
        max_tokens: u32,
        schema: Option<Value>,
        read: impl Fn(&Value) -> Option<T>,
    ) -> EllaResult<T> {
        if let Some(cloud) = self.cloud.as_ref().filter(|cloud| cloud.usable()) {
            match self.judge_cloud(cloud, label, &messages, max_tokens, &read) {
                Ok((value, _)) => return Ok(value),
                Err(why) => eprintln!(
                    "[LATENCY]     judge> {label}: the cloud did not answer ({why}); asking the local model"
                ),
            }
        }
        // A schema has llama.cpp hold the answer to that shape, not just to
        // JSON of some kind.
        let response_format = match schema {
            Some(schema) => json!({"type": "json_object", "schema": schema}),
            None => json!({"type": "json_object"}),
        };
        let url = format!("{}/chat/completions", self.llm_base_url.trim_end_matches('/'));
        let mut failure = String::new();
        for attempt in 1..=2 {
            let started = Instant::now();
            let body = self
                .client
                .post(&url)
                .json(&json!({
                    "model": "local",
                    "messages": messages,
                    "temperature": 0.1,
                    "max_tokens": max_tokens,
                    "stream": false,
                    "cache_prompt": true,
                    "id_slot": self.llm_slot,
                    "response_format": response_format,
                }))
                .send()
                .and_then(|response| response.error_for_status())
                .and_then(|response| response.json::<Value>());
            let took_ms = started.elapsed().as_secs_f64() * 1_000.0;
            let body = match body {
                Ok(body) => body,
                Err(error) => {
                    eprintln!("[LATENCY]     judge> {label}: attempt {attempt} failed after {took_ms:.0}ms: {error}");
                    failure = error.to_string();
                    continue;
                }
            };
            let content = body["choices"][0]["message"]["content"].as_str().unwrap_or_default();
            eprintln!(
                "[LATENCY]     judge> {label}: attempt {attempt} took {took_ms:.0}ms (evaluated {} prompt tokens): {}",
                body["timings"]["prompt_n"].as_i64().map_or_else(|| "?".into(), |n| n.to_string()),
                content.trim()
            );
            if let Some(read) = json_object_in(content).as_ref().and_then(&read) {
                return Ok(read);
            }
            failure = format!("an answer that could not be read: {}", content.trim());
        }
        Err(EllaError::Engine(format!("The model could not {label}: {failure}")))
    }

    /// `judge` for what no learner sits waiting on — a finished talk's scores
    /// and its fixes, the level a placement found — run as an errand: only
    /// while no talk is open, with its prompt read a piece at a time and its
    /// answer streamed, so a talk opened while it runs waits for the piece in
    /// hand rather than all of it. See `ModelQueue`. Stopped, it starts again
    /// once the talk is over.
    ///
    /// Its instructions, the system message it starts with, are the same
    /// every time it is asked, or for a while (the scoring's change with the
    /// learner's step), so they are kept like a talk's (see `SlotStore`): read
    /// and kept the first time, restored in milliseconds every time after,
    /// before the rest is read. The prompt itself is unchanged.
    ///
    /// `settle`, when given, is asked as the laptop's answer streams in
    /// whether what has come is enough already; once it is, the rest is not
    /// waited for. The cloud's answer is read whole.
    ///
    /// With the answer, whether the cloud's model gave it. `name` is the
    /// judge's, for the assessment's telemetry (`telemetry::record_judge`).
    #[allow(clippy::too_many_arguments)]
    fn judge_aside<T>(
        &self,
        name: &'static str,
        label: &str,
        messages: Vec<Value>,
        max_tokens: u32,
        schema: Option<Value>,
        read: impl Fn(&Value) -> Option<T>,
        settle: Settle<'_, T>,
    ) -> EllaResult<(T, bool)> {
        // The cloud answers many requests at once, so its judges wait for
        // nothing: not a talk, not an errand, not the hold. One that went
        // down a moment ago is looked at again first (`usable_for_judge`).
        if let Some(cloud) = self.cloud.as_ref().filter(|cloud| cloud.usable_for_judge()) {
            let asked = Instant::now();
            let judged = self.judge_cloud(cloud, label, &messages, max_tokens, &read);
            let (status, run, error) = match &judged {
                Ok((_, run)) => ("ok", run.clone(), None),
                Err(why) => ("error", CloudJudgeRun::default(), Some(in_brief(why))),
            };
            record_judge(JudgeTiming {
                judge: name,
                backend: "cloud",
                status,
                error,
                waited_ms: run.first_word_ms,
                ms: (asked.elapsed().as_secs_f64() * 1_000.0).round() as u64,
                attempts: run.attempts,
                read_tokens: run.read_tokens,
                written_tokens: run.written_tokens,
                ..JudgeTiming::default()
            });
            match judged {
                Ok((value, _)) => return Ok((value, true)),
                Err(why) => eprintln!(
                    "[LATENCY]     judge> {label}: the cloud did not answer ({why}); asking the local model"
                ),
            }
        }
        let response_format = match schema {
            Some(schema) => json!({"type": "json_object", "schema": schema}),
            None => json!({"type": "json_object"}),
        };
        let url = format!("{}/chat/completions", self.llm_base_url.trim_end_matches('/'));
        let root = self
            .llm_base_url
            .trim_end_matches('/')
            .trim_end_matches("/v1")
            .to_owned();
        let asked = Instant::now();
        let mut timing = JudgeTiming {
            judge: name,
            ..JudgeTiming::default()
        };
        let kept = self.slots.as_deref().and_then(|slots| {
            let instructions = messages.first()?["content"].as_str()?;
            Some((slots, slots.judge_file(&self.client, &root, instructions)?))
        });
        let mut waited = false;
        let mut attempt = 0;
        let mut failure = String::new();
        // `failure` without the answer it could not read, for the telemetry.
        let mut reason = String::new();
        let outcome = self.queue.run(Errand::Assess, |errand| {
            let started = Instant::now();
            if !waited {
                waited = true;
                timing.waited_ms = (asked.elapsed().as_secs_f64() * 1_000.0).round() as u64;
            }
            let restored = kept
                .as_ref()
                .and_then(|(slots, file)| slots.restore(&self.client, &root, self.llm_slot, file));
            if restored.is_some() {
                timing.restored_tokens = restored;
            }
            match read_judge_in_pieces(
                &self.client,
                &url,
                &root,
                self.llm_slot,
                &messages,
                kept.as_ref().map(|(slots, file)| (*slots, file.as_str())),
                restored.is_some(),
                errand,
                &mut timing,
            ) {
                Ok(None) => {}
                Ok(Some(why)) => {
                    eprintln!("[LATENCY]     judge> {label}: gave way ({why:?}) while reading its prompt");
                    timing.gave_way += 1;
                    return Step::GaveWay;
                }
                Err(error) => {
                    reason = error.to_string();
                    return Step::Done(Err(error));
                }
            }
            while attempt < 2 {
                attempt += 1;
                let answer = stream_answer(
                    &self.client,
                    &url,
                    &json!({
                        "model": "local",
                        "messages": messages,
                        "temperature": 0.1,
                        "max_tokens": max_tokens,
                        "stream": true,
                        "stream_options": {"include_usage": true},
                        "timings_per_token": true,
                        "cache_prompt": true,
                        "id_slot": self.llm_slot,
                        "response_format": response_format,
                    }),
                    errand,
                    settle,
                );
                let took_ms = started.elapsed().as_secs_f64() * 1_000.0;
                match answer {
                    Ok(Answer::GaveWay(why)) => {
                        attempt -= 1;
                        timing.gave_way += 1;
                        eprintln!("[LATENCY]     judge> {label}: gave way ({why:?}) while answering");
                        return Step::GaveWay;
                    }
                    Ok(Answer::Settled { value, read: evaluated, written }) => {
                        timing.read_tokens += evaluated;
                        timing.written_tokens += written;
                        timing.stopped_early = true;
                        eprintln!(
                            "[LATENCY]     judge> {label}: attempt {attempt} had all it needed after {took_ms:.0}ms ({written} tokens written), so the rest was not waited for"
                        );
                        return Step::Done(Ok(value));
                    }
                    Ok(Answer::Written { text, read: evaluated, written }) => {
                        timing.read_tokens += evaluated;
                        timing.written_tokens += written;
                        eprintln!(
                            "[LATENCY]     judge> {label}: attempt {attempt} took {took_ms:.0}ms (evaluated {evaluated} prompt tokens last): {}",
                            text.trim()
                        );
                        if let Some(read) = json_object_in(&text).as_ref().and_then(&read) {
                            return Step::Done(Ok(read));
                        }
                        failure = format!("an answer that could not be read: {}", text.trim());
                        reason = UNREADABLE.into();
                    }
                    Err(error) => {
                        eprintln!("[LATENCY]     judge> {label}: attempt {attempt} failed after {took_ms:.0}ms: {error}");
                        failure = error.to_string();
                        reason = failure.clone();
                    }
                }
            }
            Step::Done(Err(EllaError::Engine(format!("The model could not {label}: {failure}"))))
        });
        timing.attempts = attempt;
        timing.ms = (asked.elapsed().as_secs_f64() * 1_000.0).round() as u64;
        timing.status = if matches!(outcome, Some(Ok(_))) { "ok" } else { "error" };
        if timing.status == "error" {
            timing.error = Some(match &outcome {
                None => "Ella is closing".into(),
                Some(_) => in_brief(&reason),
            });
        }
        record_judge(timing);
        outcome
            .unwrap_or_else(|| Err(EllaError::Engine("Ella is closing.".into())))
            .map(|value| (value, false))
    }

    /// Has `prompt`, the instructions a likely next talk starts with, evaluated
    /// and saved as a `kind` slot in the background, as an errand (see
    /// `ModelQueue`). Once it is saved, that talk's warm-up restores it, and
    /// the talk's first reply waits only for what follows it.
    ///
    /// Given way to an assessment, it waits for it and carries on. Given way to
    /// a talk, it is dropped: the talk changes what is likely next, and the
    /// window asks again when it next shows Home.
    ///
    /// A judge's instructions are got ready the same way, as `Errand::PrepareRecap`
    /// so the talk's go first; kept under the name the judge looks for (see
    /// `SlotStore::judge_file`).
    fn prepare_prompt(&self, kind: &'static str, prompt: String) {
        self.prepare_prompt_as(Errand::Prepare, kind, prompt);
    }

    fn prepare_prompt_as(&self, errand_kind: Errand, kind: &'static str, prompt: String) {
        let Some(slots) = self.slots.clone() else {
            return;
        };
        if slots.refused.load(Ordering::Relaxed) {
            return;
        }
        let key = format!("{kind}-{}", prompt_fingerprint(&prompt));
        if !slots.preparing.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone()) {
            return;
        }
        let client = self.client.clone();
        let url = format!("{}/chat/completions", self.llm_base_url.trim_end_matches('/'));
        let root = self
            .llm_base_url
            .trim_end_matches('/')
            .trim_end_matches("/v1")
            .to_owned();
        let slot = self.llm_slot;
        let queue = Arc::clone(&self.queue);
        thread::spawn(move || {
            queue.run(errand_kind, |errand| {
                slots.prepare(&client, &url, &root, slot, kind, &prompt, errand)
            });
            slots.preparing.lock().unwrap_or_else(PoisonError::into_inner).remove(&key);
        });
    }

    /// One streamed generation. `corrective` is appended as a system turn when
    /// re-generating after a ledger break. `aim`, the talk's skill
    /// (`aim_note`), goes to the cloud's model alone, just before the learner's
    /// latest answer. `speech` receives token deltas as they land so whole
    /// sentences can be synthesized without waiting for the model to finish.
    fn stream_once(
        &self,
        system: &str,
        laptop_system: &str,
        history: &[Value],
        corrective: Option<&str>,
        aim: Option<&str>,
        speech: Option<&mut SpeechPipeline>,
        budget: Budget,
    ) -> EllaResult<GeneratedReply> {
        let chained = |system: &str| {
            let mut messages = vec![json!({"role": "system", "content": system})];
            messages.extend(history.iter().cloned());
            if let Some(corrective) = corrective {
                messages.push(json!({"role": "system", "content": corrective}));
            }
            messages
        };
        // The cloud is asked `system`; the laptop, its own instructions over
        // the same conversation, with the same budget and no grammar.
        let laptop = (laptop_system != system).then(|| Laptop {
            messages: chained(laptop_system),
            grammar: None,
            max_tokens: budget.local,
            said_as_written: true,
        });
        log_prompt(laptop_system, self.llm_slot);
        self.stream_reply(chained(system), laptop, corrective.is_some(), aim, speech, budget)
            .map(|(reply, _)| reply)
    }

    /// `stream_once` with `messages` already chained, and, in `laptop`, what
    /// the laptop's model is asked instead when the cloud does not write the
    /// reply. Says with the reply who wrote it.
    fn stream_reply(
        &self,
        messages: Vec<Value>,
        laptop: Option<Laptop>,
        rewrite: bool,
        aim: Option<&str>,
        mut speech: Option<&mut SpeechPipeline>,
        budget: Budget,
    ) -> EllaResult<(GeneratedReply, Writer)> {
        let why = if rewrite { "rewrite" } else { "reply" };
        let (local, grammar, max_tokens) = match &laptop {
            Some(laptop) => (&laptop.messages, laptop.grammar.as_deref(), laptop.max_tokens),
            None => (&messages, None, budget.local),
        };
        if env::var("ELLA_DEBUG_PROMPT").is_ok() {
            print_prompt(&messages);
            if laptop.is_some() {
                eprintln!("[PROMPT] (the laptop's model is asked this instead)");
                print_prompt(local);
            }
        }
        let _talking = self.queue.talking();
        // The cloud first, when it answers. What a failed attempt cost is
        // counted in this reply's times, since the learner waited through it.
        let mut cloud_ms = 0.0;
        if let Some(cloud) = self
            .cloud
            .as_ref()
            .filter(|cloud| cloud.usable_for_reply(cloud_llm::REPLY_LOOK))
        {
            let mut asked = messages.clone();
            if let Some(aim) = aim {
                asked.insert(
                    asked.len().saturating_sub(1),
                    json!({"role": "system", "content": aim}),
                );
                telemetry::note("aim_told");
            }
            // What the laptop would be asked, so a reply the cloud then fails
            // finds all of it read.
            let hedge = self.hedge(local);
            let answered =
                self.stream_cloud(cloud, &asked, why, speech.as_deref_mut(), hedge.as_deref(), budget.cloud);
            if hedge.is_some_and(|hedge| hedge.settle()) {
                telemetry::note("laptop_hedged");
            }
            match answered {
                Ok(reply) => return Ok((reply, Writer::Cloud)),
                Err((failed, reason, ms)) => {
                    cloud_ms = ms;
                    eprintln!(
                        "[LATENCY]     llm> cloud {failed} after {ms:.0}ms ({reason}); asking the local model"
                    );
                    if failed == "cut" {
                        // What Piper was given no longer matches any reply,
                        // so `PendingSpeech::matching` drops it and the reply
                        // is said afresh. Nothing more goes to it.
                        telemetry::note("cloud_cut");
                        speech = None;
                    } else {
                        telemetry::note("cloud_fallback");
                    }
                }
            }
        }
        eprintln!(
            "[LATENCY]     llm> POST {}/chat/completions ({} messages, stream=true)",
            self.llm_base_url.trim_end_matches('/'),
            local.len()
        );
        let started = Instant::now();
        // Counted in the time to the first token, as it was when the reply
        // queued behind the warm-up in the server instead.
        self.warm_ups.wait();
        if let Some(slots) = &self.slots {
            slots.wait_for_saves();
        }
        let waited_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if waited_ms >= 1.0 {
            eprintln!("[LATENCY]     llm> waited {waited_ms:.0}ms for the talk's warm-up");
        }
        // The first reply after a talk's warm-up says how the warm-up went:
        // most of a cold first turn's wait is there.
        if let Some(warm_up) = self.warm_ups.take_report() {
            telemetry::record_warm_up(warm_up);
        }
        // The laptop's lesson reply is said only once the app has put its own
        // lines around it, so Piper reading it as it is written would be
        // work thrown away, on a CPU the model needs.
        if laptop.as_ref().is_some_and(|laptop| !laptop.said_as_written) {
            speech = None;
        }
        // The laptop is writing this reply, so a free talk's statements may
        // now be heard as they come (`SpeechPipeline::open_early`). Never
        // before: a reply the cloud writes is done before Piper has its first
        // sentence, and one it breaks off partway is said afresh.
        if let Some(pipeline) = speech.as_deref_mut() {
            pipeline.open_early();
        }
        let errand = self.queue.running();
        let mut body = json!({
                "model": "local",
                "messages": local,
                "temperature": 0.65,
                "max_tokens": max_tokens,
                // No presence/frequency penalty here on purpose. They look like
                // the obvious cure for the repeated sentence template, and they
                // make it worse: holding seed and prompt fixed, reuse of one
                // template went 2/6 without them to 6/6 at pp=0.4 fp=0.3. The
                // window cannot be widened past the default either — this
                // endpoint rejects `penalty_last_n` with a 400.
                "stream": true,
                // Asks for the token counts on the final chunk. They are what
                // turn "is the cache shared across topics?" into a number:
                // how many prompt tokens the server actually evaluated versus
                // how many it took from the slot without looking at them.
                "stream_options": {"include_usage": true},
                "cache_prompt": true,
                "id_slot": self.llm_slot
            });
        if let Some(grammar) = grammar {
            body["grammar"] = json!(grammar);
        }
        let response = self
            .client
            .post(format!(
                "{}/chat/completions",
                self.llm_base_url.trim_end_matches('/')
            ))
            .json(&body)
            .send()?
            .error_for_status()?;
        eprintln!(
            "[LATENCY]     llm> +{:.1}ms HTTP response headers received, reading SSE stream",
            started.elapsed().as_secs_f64() * 1_000.0
        );
        let mut text = String::new();
        let mut ttft_ms = None;
        let mut chunk_count: u32 = 0;
        let mut prompt_evaluated: Option<i64> = None;
        let mut prompt_total: Option<i64> = None;
        let mut server = ServerTimings::default();
        for line in BufReader::new(response).lines() {
            let line = line?;
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data == "[DONE]" {
                break;
            }
            let Ok(chunk) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            // llama.cpp reports these on the closing chunk. `prompt_n` counts
            // the prompt tokens it had to evaluate; anything below the total
            // came out of the slot's cache untouched.
            if let Some(evaluated) = chunk["timings"]["prompt_n"].as_i64() {
                prompt_evaluated = Some(evaluated);
            }
            if let Some(total) = chunk["usage"]["prompt_tokens"].as_i64() {
                prompt_total = Some(total);
            }
            server.read(&chunk["timings"]);
            if let Some(delta) = chunk["choices"][0]["delta"]["content"].as_str() {
                if !delta.is_empty() {
                    chunk_count += 1;
                    if ttft_ms.is_none() {
                        let first_token = started.elapsed().as_secs_f64() * 1_000.0;
                        eprintln!(
                            "[LATENCY]     llm> +{first_token:.1}ms FIRST TOKEN (ttft): {delta:?}"
                        );
                        ttft_ms = Some(first_token);
                    }
                    text.push_str(delta);
                    if let Some(pipeline) = speech.as_deref_mut() {
                        pipeline.push(delta);
                    }
                }
            }
        }
        let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
        eprintln!(
            "[LATENCY]     llm> +{completion_ms:.1}ms stream complete ({chunk_count} chunks, {} chars)",
            text.trim().chars().count()
        );
        // The first turn after a topic switch is the one to read: the two
        // system prompts share only their opening preamble, so anything reused
        // beyond that length is the previous topic's prefix still in the slot.
        match (prompt_evaluated, prompt_total) {
            (Some(evaluated), Some(total)) => eprintln!(
                "[LATENCY]     llm> prompt cache: evaluated {evaluated} of {total} prompt tokens, {} reused from slot {}",
                total - evaluated,
                self.llm_slot
            ),
            (Some(evaluated), None) => eprintln!(
                "[LATENCY]     llm> prompt cache: evaluated {evaluated} prompt tokens on slot {}",
                self.llm_slot
            ),
            _ => eprintln!(
                "[LATENCY]     llm> prompt cache: this server reported no token counts on the stream"
            ),
        }
        telemetry::record_llm_run(LlmRun {
            why,
            backend: "",
            failed: "",
            wait_ms: waited_ms.round() as u64,
            errand: errand.map(Errand::name),
            ttft_ms: ttft_ms.unwrap_or(completion_ms).round() as u64,
            ms: completion_ms.round() as u64,
            prompt_tokens: prompt_total.and_then(|total| u64::try_from(total).ok()),
            prompt_evaluated: prompt_evaluated.and_then(|evaluated| u64::try_from(evaluated).ok()),
            prompt_ms: server.prompt_ms,
            gen_tokens: server.predicted_n,
            gen_ms: server.predicted_ms,
        });
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err(EllaError::Engine(
                "The local language model completed without returning reply text. Check llama-server logs and its OpenAI streaming endpoint."
                    .into(),
            ));
        }
        Ok((
            GeneratedReply::plain(
                text,
                ttft_ms.unwrap_or(completion_ms) + cloud_ms,
                completion_ms + cloud_ms,
            ),
            Writer::Laptop,
        ))
    }


    /// One reply from the cloud, each piece handed to `speech` as it lands,
    /// as `stream_once` does with the local model's. `Err` says how it failed
    /// (`unanswered` or `cut`), why, and how long that took.
    /// Has the laptop's model read `messages` into its slot, as a warm-up
    /// does, if the cloud has not started answering them within
    /// `hedge_after` (`HEDGE_AFTER`). Counted as a warm-up from the moment it
    /// starts, so a reply the cloud then fails waits for it rather than
    /// reading the same prompt beside it. None when there is no laptop model
    /// to ask.
    fn hedge(&self, messages: &[Value]) -> Option<Arc<Hedge>> {
        if self.llama_error.is_some() {
            return None;
        }
        let hedge = Arc::new(Hedge::default());
        let waiting = Arc::clone(&hedge);
        let after = self.hedge_after;
        let warm_ups = Arc::clone(&self.warm_ups);
        let slots = self.slots.clone();
        let client = self.client.clone();
        let url = format!("{}/chat/completions", self.llm_base_url.trim_end_matches('/'));
        // What the laptop's reply would send, so the reply finds all of it.
        let body = json!({
            "model": "local",
            "messages": messages,
            "max_tokens": 1,
            "stream": false,
            "cache_prompt": true,
            "id_slot": self.llm_slot,
        });
        thread::spawn(move || {
            let _running = {
                let deadline = Instant::now() + after;
                let mut state = waiting.state.lock().unwrap_or_else(PoisonError::into_inner);
                while !state.settled {
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    state = waiting
                        .settled
                        .wait_timeout(state, deadline - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                if state.settled {
                    return;
                }
                state.started = true;
                // Under the lock, so a reply that settles after this waits
                // for the reading.
                warm_ups.begin()
            };
            eprintln!(
                "[LATENCY]     llm> no first word from the cloud in {} ms; the laptop reads the conversation too",
                after.as_millis()
            );
            if let Some(slots) = &slots {
                slots.wait_for_saves();
            }
            let started = Instant::now();
            match client.post(url).json(&body).send() {
                Ok(response) => {
                    let body = response.json::<Value>().unwrap_or(Value::Null);
                    eprintln!(
                        "[LATENCY]     llm> the laptop read {} prompt tokens in {:.0}ms",
                        body["timings"]["prompt_n"].as_u64().unwrap_or(0),
                        started.elapsed().as_secs_f64() * 1_000.0
                    );
                }
                Err(error) => eprintln!("[LATENCY]     llm> the laptop could not read the conversation: {error}"),
            }
        });
        Some(hedge)
    }

    fn stream_cloud(
        &self,
        cloud: &CloudLlm,
        messages: &[Value],
        why: &'static str,
        mut speech: Option<&mut SpeechPipeline>,
        hedge: Option<&Hedge>,
        max_tokens: u32,
    ) -> Result<GeneratedReply, (&'static str, String, f64)> {
        let asked = cloud.ask(
            messages,
            Ask {
                max_tokens,
                temperature: 0.65,
                json: false,
                first_word: self.reply_first_word,
            },
            |piece, _| {
                // The first word is in: too late for the laptop to start.
                if let Some(hedge) = hedge {
                    hedge.settle();
                }
                if let Some(pipeline) = speech.as_deref_mut() {
                    pipeline.push(piece);
                }
                true
            },
        );
        let (failed, reason, ms) = match asked {
            Asked::Answered(answer) => {
                let usage = answer.usage;
                eprintln!(
                    "[LATENCY]     llm> cloud: first word +{:.1}ms, done +{:.1}ms ({} prompt tokens, {} of them cached, {} written)",
                    answer.ttft_ms, answer.ms, usage.prompt, usage.hit, usage.completion
                );
                telemetry::record_llm_run(LlmRun {
                    why,
                    backend: "cloud",
                    failed: "",
                    wait_ms: 0,
                    errand: None,
                    ttft_ms: answer.ttft_ms.round() as u64,
                    ms: answer.ms.round() as u64,
                    prompt_tokens: (usage.prompt > 0).then_some(usage.prompt),
                    // What DeepSeek read afresh: its cache had the rest.
                    prompt_evaluated: (usage.prompt > 0).then_some(usage.miss),
                    prompt_ms: None,
                    gen_tokens: (usage.completion > 0).then_some(usage.completion),
                    gen_ms: None,
                });
                let mut text = answer.text.trim().to_owned();
                if answer.cut_short {
                    // Never a sentence broken off: what Piper had of it no
                    // longer matches, so the reply is said afresh.
                    telemetry::note("cloud_cut_short");
                    if let Some(whole) = whole_sentences(&text) {
                        text = whole;
                    }
                }
                return Ok(GeneratedReply::plain(text, answer.ttft_ms, answer.ms));
            }
            Asked::Unanswered { why, ms } => ("unanswered", why, ms),
            Asked::Empty { ms } => ("unanswered", "an empty answer".to_owned(), ms),
            Asked::Cut { why, ms } => ("cut", why, ms),
        };
        telemetry::record_llm_run(LlmRun {
            why,
            backend: "cloud",
            failed,
            wait_ms: 0,
            errand: None,
            ttft_ms: ms.round() as u64,
            ms: ms.round() as u64,
            prompt_tokens: None,
            prompt_evaluated: None,
            prompt_ms: None,
            gen_tokens: None,
            gen_ms: None,
        });
        Err((failed, reason, ms))
    }

    /// A judge's answer from the cloud, asked for twice at most, as the local
    /// model's is: `Err` when the cloud could not give one, and the local
    /// model is to be asked instead. With it, what asking took, for the
    /// assessment's telemetry.
    fn judge_cloud<T>(
        &self,
        cloud: &CloudLlm,
        label: &str,
        messages: &[Value],
        max_tokens: u32,
        read: &dyn Fn(&Value) -> Option<T>,
    ) -> Result<(T, CloudJudgeRun), String> {
        let mut run = CloudJudgeRun::default();
        let mut failure = String::new();
        for attempt in 1..=2 {
            run.attempts = attempt;
            let asked = cloud.ask(
                messages,
                Ask {
                    max_tokens,
                    temperature: 0.1,
                    json: true,
                    first_word: cloud_llm::JUDGE_FIRST_WORD,
                },
                |_, _| true,
            );
            match asked {
                Asked::Answered(answer) => {
                    if run.first_word_ms == 0 {
                        run.first_word_ms = answer.ttft_ms.round() as u64;
                    }
                    run.read_tokens += answer.usage.prompt;
                    run.written_tokens += answer.usage.completion;
                    eprintln!(
                        "[LATENCY]     judge> {label}: cloud attempt {attempt} took {:.0}ms: {}",
                        answer.ms,
                        answer.text.trim()
                    );
                    if let Some(value) = json_object_in(&answer.text).as_ref().and_then(read) {
                        return Ok((value, run));
                    }
                    // Without the answer, which is logged just above: what
                    // comes back from here is kept in the telemetry.
                    if answer.cut_short {
                        // Asked again, it would be cut off again.
                        return Err(format!(
                            "{UNREADABLE}, cut off at {} tokens",
                            max_tokens.min(cloud_llm::CLOUD_MAX_TOKENS)
                        ));
                    }
                    failure = UNREADABLE.into();
                }
                Asked::Empty { .. } => failure = "an empty answer".into(),
                Asked::Unanswered { why, .. } | Asked::Cut { why, .. } => return Err(why),
            }
        }
        Err(failure)
    }

    fn synthesize_oneshot(&self, text: &str) -> EllaResult<SynthesizedAudio> {
        eprintln!(
            "[LATENCY]     tts> spawning Piper for {} chars of text",
            text.chars().count()
        );
        let started = Instant::now();
        let mut command = Command::new(&self.piper_binary);
        command
            .arg("--model")
            .arg(&self.piper_voice)
            .arg("--output_raw")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        suppress_console_window(&mut command);
        let mut child = command.spawn().map_err(|error| {
            EllaError::Engine(format!(
                "Could not start Piper at {}: {error}",
                self.piper_binary.display()
            ))
        })?;
        eprintln!(
            "[LATENCY]     tts> +{:.1}ms Piper process spawned",
            started.elapsed().as_secs_f64() * 1_000.0
        );
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
            stdin.write_all(b"\n")?;
        }
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| EllaError::Engine("Piper stdout was not captured.".into()))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| EllaError::Engine("Piper stderr was not captured.".into()))?;
        let stderr_reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            bytes
        });
        let mut pcm = Vec::new();
        let mut buffer = [0_u8; 16 * 1024];
        let mut first_audio_ms = None;
        loop {
            let count = stdout.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            if first_audio_ms.is_none() {
                let first_audio = started.elapsed().as_secs_f64() * 1_000.0;
                eprintln!("[LATENCY]     tts> +{first_audio:.1}ms FIRST AUDIO bytes from Piper");
                first_audio_ms = Some(first_audio);
            }
            pcm.extend_from_slice(&buffer[..count]);
        }
        let status = child.wait()?;
        let stderr = stderr_reader.join().unwrap_or_default();
        let completion_ms = started.elapsed().as_secs_f64() * 1_000.0;
        eprintln!(
            "[LATENCY]     tts> +{completion_ms:.1}ms Piper finished ({} PCM bytes, ~{:.0} ms of audio)",
            pcm.len(),
            pcm.len() as f64 / 2.0 / 22_050.0 * 1_000.0
        );
        if !status.success() || pcm.is_empty() {
            let detail = String::from_utf8_lossy(&stderr);
            return Err(EllaError::Engine(format!(
                "Piper did not produce audio (exit {status}): {}. Verify the voice .onnx and .onnx.json match this Piper build.",
                detail.trim()
            )));
        }
        let encode_started = Instant::now();
        let base64 = STANDARD.encode(raw_pcm_to_wav(&pcm, 22_050, 1));
        eprintln!(
            "[LATENCY]     tts> wav+base64 encode took {:.1}ms ({} chars)",
            encode_started.elapsed().as_secs_f64() * 1_000.0,
            base64.len()
        );
        Ok(SynthesizedAudio {
            audio: Some(AudioPayload {
                mime_type: "audio/wav".into(),
                base64,
            }),
            first_audio_ms,
            completion_ms: Some(completion_ms),
            words: word_spans(text, &pcm, 22_050),
            // The standalone binary reports no timings, so her mouth only opens.
            phonemes: Vec::new(),
            segments: 0,
        })
    }
}

/// The Indian-English voice every character in `domain::characters` already
/// names, falling back to the stock American one when it is not installed.
///
/// Ella is spoken to Indian learners at about A1, and until now she answered in
/// `en_US-lessac-medium` — the accent mismatch is friction the learner pays for
/// on every turn. The `en_IN` voice is a fine-tune (its config still declares
/// `espeak.voice: en-US`, and `quality: "training_dir"` rather than a published
/// release), 22.05 kHz like the voice it replaces, and measured on this Mac it
/// costs nothing: 1389 ms to load against 1149, 212 ms to synthesize against
/// 198. Its `length_scale` of 1.15 makes it speak about a tenth slower, which
/// for an A1 learner is the point rather than a cost.
///
/// The fallback matters because a missing voice is silent rather than loud:
/// `synthesize` returns no audio and the shell drops to browser speech.
fn default_piper_voice(engine_root: &Path, models_root: &Path) -> PathBuf {
    // Voice first, root second: the Indian voice wins wherever it is, and only
    // then does the stock voice get looked for. Both roots are searched for
    // both voices, because a voice ships inside the installer while the
    // downloaded weights live in app data, and either one can hold either
    // file. Getting this wrong is silent — `synthesize` returns no audio
    // rather than an error when the voice is missing, so Ella simply stops
    // speaking and nothing says why.
    for voice in ["en_IN-navgurukul-medium.onnx", "en_US-lessac-medium.onnx"] {
        for root in [models_root.to_path_buf(), engine_root.join("models")] {
            let candidate = root.join("tts").join(voice);
            // Piper reads the sample rate and phoneme map from the sidecar and
            // will not synthesize without it, so a voice missing its .json is
            // not a voice.
            let sidecar = PathBuf::from(format!("{}.json", candidate.display()));
            if candidate.is_file() && sidecar.is_file() {
                return candidate;
            }
        }
    }
    // Nothing installed. Name the stock voice in app data so the error a
    // caller sees points at a path a repair could plausibly fill.
    models_root.join("tts/en_US-lessac-medium.onnx")
}

/// Weights live apart from binaries once installed, because app data is
/// writable and the resource directory is not. The decision is explicit rather
/// than inferred from what happens to exist: the Piper voice ships inside the
/// bundle, so `engine_root/models` can be present on an installed machine
/// while the downloaded weights are somewhere else entirely.
fn resolve_models_root(engine_root: &Path, packaged_models_root: Option<PathBuf>) -> PathBuf {
    if let Ok(configured) = env::var("ELLA_MODELS_ROOT") {
        return PathBuf::from(configured);
    }
    packaged_models_root.unwrap_or_else(|| engine_root.join("models"))
}

/// How many threads llama.cpp gets when nothing says otherwise: one per
/// physical performance core, which is also what llama.cpp would pick itself.
///
/// It used to be every logical core but two. On a four-core laptop with
/// hyper-threading that is six threads on four cores, and on an M1 Pro running
/// on its CPU, spreading from the six performance cores onto the two
/// efficiency cores cut decode from 47 to 34 tokens a second. Decode waits on
/// memory, not arithmetic, so the extra threads only get in each other's way,
/// and in Piper's, which synthesizes on whatever is left while the model
/// writes. Without hyper-threading nothing is left, so one core is kept back.
fn default_llama_threads() -> i32 {
    let logical = thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(4);
    llama_threads_for(performance_cores().unwrap_or(logical), logical) as i32
}

fn llama_threads_for(performance: usize, logical: usize) -> usize {
    let performance = performance.clamp(1, logical.max(1));
    if performance == logical && performance >= 4 {
        performance - 1
    } else {
        performance
    }
}

/// Physical cores that run at full speed: the performance cluster on Apple
/// silicon, every physical core on an Intel Mac.
#[cfg(target_os = "macos")]
fn performance_cores() -> Option<usize> {
    fn sysctl(name: &str) -> Option<usize> {
        let name = std::ffi::CString::new(name).ok()?;
        let mut value: libc::c_int = 0;
        let mut size = std::mem::size_of::<libc::c_int>();
        // SAFETY: `value` and `size` describe one writable c_int, which is
        // what both of the names asked for hold.
        let status = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                (&mut value as *mut libc::c_int).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (status == 0 && value > 0).then_some(value as usize)
    }
    sysctl("hw.perflevel0.physicalcpu").or_else(|| sysctl("hw.physicalcpu"))
}

/// Every physical core. A hybrid Intel chip counts its efficiency cores too,
/// as llama.cpp's own default does on Windows.
#[cfg(not(target_os = "macos"))]
fn performance_cores() -> Option<usize> {
    Some(num_cpus::get_physical()).filter(|cores| *cores > 0)
}

/// The llama.cpp release this build was made with, when the release workflow
/// said (`ELLA_LLAMA_TAG`, which also picks the llama-server it bundles).
const EXPECTED_LLAMA: Option<&str> = option_env!("ELLA_LLAMA_TAG");

/// Whether llama-server's `build_info` (`b11405-1b43d3116`) is release `tag`.
fn is_build_of(build: &str, tag: &str) -> bool {
    build == tag || build.strip_prefix(tag).is_some_and(|rest| rest.starts_with('-'))
}

fn resolve_engine_root(packaged_engine_root: Option<PathBuf>) -> PathBuf {
    if let Ok(configured) = env::var("ELLA_ENGINE_ROOT") {
        return PathBuf::from(configured);
    }
    if let Some(packaged) = packaged_engine_root {
        if packaged.join("models").exists() || packaged.join("bin").exists() {
            return packaged;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines")
}

#[cfg(target_os = "windows")]
fn default_piper_binary(engine_root: &Path) -> PathBuf {
    engine_root.join("bin/piper/piper.exe")
}

#[cfg(not(target_os = "windows"))]
fn default_piper_binary(engine_root: &Path) -> PathBuf {
    let venv = engine_root.join("piper-venv/bin/piper");
    if venv.is_file() {
        venv
    } else {
        engine_root.join("bin/piper/piper")
    }
}

/// The Piper this install can keep running between lines: Ella's daemon
/// script when Piper came with its own Python (the macOS bundle, a development
/// venv), and otherwise the standalone binary itself (the Windows bundle),
/// which stays up for as long as it is fed JSON lines.
fn resident_piper(piper_binary: &Path, voice: &Path) -> Option<Arc<PiperDaemon>> {
    if let Some(python) = piper_python_interpreter(piper_binary) {
        return Some(PiperDaemon::script(python, voice.to_path_buf()));
    }
    piper_binary
        .is_file()
        .then(|| PiperDaemon::binary(piper_binary.to_path_buf(), voice.to_path_buf()))
}

/// The Python beside a venv's `piper`, which runs Ella's daemon script. None
/// for the standalone C++ binary, which runs resident on its own.
fn piper_python_interpreter(piper_binary: &Path) -> Option<PathBuf> {
    let bin_dir = piper_binary.parent()?;
    for name in ["python3", "python"] {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn env_i32(name: &str, default: i32) -> i32 {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// The character's first line.
///
/// Authored rather than generated, for the same reason the topics' openers
/// are: asked to open the market chore in character, Qwen2.5-3B produced "how
/// you doin souvik how r u today" on one run and "Favourite place for you
/// then?" on the next, and spent 8 to 24 seconds of session start doing it.
/// The generation budget now goes into warming the cache for turn 1 instead,
/// and the first thing the learner hears is always in character.
fn chore_opening_for(chore_id: &str) -> Option<&'static str> {
    match chore_id {
        "market-cloth-price" => Some(
            "Come, come, look at these shirts. Best cloth in this market. \
             Which one has caught your eye?",
        ),
        "deposit-refund" => Some(
            "Oh, it is you. I am rather busy this morning. What did you want to \
             talk about?",
        ),
        "sell-me-a-pen" => Some(
            "Right, you have thirty seconds and one pen. Go on then, what have \
             you got for me?",
        ),
        _ => None,
    }
}

/// A plain in-character opener, used when no model is generating one (demo
/// mode) and when generation comes back with nothing sayable. It names the
/// character, sets the scene, and hands the turn over, so even the fallback
/// starts a conversation rather than a monologue.
fn fallback_opening(context: &ChoreContext) -> String {
    format!(
        "{} here. {} What can I do for you?",
        context.character.name,
        context.setting.trim_end_matches('.'),
    )
}

/// A topic's first line: its greeting with the learner's name, then its
/// opener, both authored in `shared/topics.json` rather than generated, for
/// the same reason the chores' are (`chore_opening_for`).
fn opening_for(topic_id: &str, learner_name: &str) -> String {
    topics::find(topic_id).map_or_else(
        || format!("Hi {learner_name}! What would you like to tell me about today?"),
        |topic| topic.opening(learner_name),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Focus;

    pub(super) fn history_message(speaker: Speaker, content: &str, turn: u32) -> Message {
        Message {
            id: format!("{speaker:?}-{turn}"),
            speaker,
            content: content.into(),
            turn,
            created_at: "2026-10-01T12:00:00Z".into(),
        }
    }

    #[test]
    fn a_llama_build_is_matched_to_its_release_tag() {
        assert!(is_build_of("b11405-1b43d3116", "b11405"));
        assert!(is_build_of("b11405", "b11405"));
        assert!(!is_build_of("b10751-3466812d1", "b11405"), "0.1.16's server under 0.1.20");
        assert!(!is_build_of("b114050-abc", "b11405"));
    }

    #[test]
    fn the_final_history_message_is_counted_when_it_answers_the_question() {
        let messages = vec![
            history_message(
                Speaker::Ella,
                "How does your phone look when it stops working?",
                1,
            ),
            history_message(
                Speaker::Learner,
                "The screen becomes blank.",
                2,
            ),
        ];

        assert!(
            question_was_answered(
                "How does your phone look when it stops working?",
                &messages,
            ),
            "the final learner message must be included when checking whether the question was answered"
        );

        // Reproduces the old call-site behavior: dropping the final message
        // drops the learner's answer and incorrectly marks the question unanswered.
        assert!(
            !question_was_answered(
                "How does your phone look when it stops working?",
                &messages[..messages.len() - 1],
            ),
            "excluding the final learner message must reproduce the previous failure"
        );
    }

    #[test]
    fn llama_gets_a_thread_per_performance_core() {
        assert_eq!(llama_threads_for(4, 8), 4, "a hyper-threaded quad core");
        assert_eq!(llama_threads_for(2, 4), 2, "a hyper-threaded dual core");
        assert_eq!(llama_threads_for(6, 8), 6, "an M1 Pro's performance cores");
        assert_eq!(llama_threads_for(10, 12), 10, "a hybrid Intel chip");
        assert_eq!(llama_threads_for(4, 4), 3, "one core kept for Piper without hyper-threading");
        assert_eq!(llama_threads_for(2, 2), 2);
        assert_eq!(llama_threads_for(0, 8), 1);
        assert!(default_llama_threads() >= 1);
    }

    /// What a talk's warm-up restores has to be what its turns send, token
    /// for token: every talk on the topic at that level shares all of it,
    /// whatever skill the talk aims at.
    #[test]
    fn a_free_talk_prompt_is_its_topics_whatever_its_aim() {
        let focus = Focus {
            step_title: "Talking about the past".into(),
            step_focus: "Starting to use past tense to share what happened.".into(),
            skill: "I can use past simple with regular verbs.".into(),
            label: "Regular past".into(),
        };
        for topic in crate::domain::topics() {
            let own = ella_topic_prompt("Asha", &topic.id, &topic.label, "B1");
            let aimed = ella_system_prompt(
                "Asha",
                &topic.id,
                &topic.label,
                &Pitch { level: "B1".into(), focus: Some(focus.clone()) },
            );
            let plain = ella_system_prompt("Asha", &topic.id, &topic.label, &Pitch::at("B1"));
            assert_eq!(plain, own, "{}: without an aim the prompt is the topic's", topic.id);
            assert_eq!(aimed, own, "{}: and with one", topic.id);
            assert!(own.ends_with("what they are asking for or saying to you is."), "the guardrail stays last");
        }
    }

    #[test]
    fn a_reply_waits_for_the_warm_up_of_its_talk_and_only_for_that() {
        let warm_ups = Arc::new(WarmUps::default());
        let started = Instant::now();
        warm_ups.wait();
        assert!(started.elapsed() < Duration::from_millis(50), "nothing running, nothing to wait for");

        let running = warm_ups.begin();
        let finisher = thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            drop(running);
        });
        let started = Instant::now();
        warm_ups.wait();
        assert!(started.elapsed() >= Duration::from_millis(150), "waited for the warm-up");
        finisher.join().unwrap();
    }

    #[test]
    fn a_saved_slot_is_named_for_its_model_its_build_and_its_prompt() {
        let name = SlotStore::file_name("b1|model.gguf|2104932768|1759126000|4096", "talk", "You are Ella.");
        assert!(name.starts_with("ella-talk-") && name.ends_with(".bin"), "{name}");
        assert_eq!(name, SlotStore::file_name("b1|model.gguf|2104932768|1759126000|4096", "talk", "You are Ella."));
        for other in [
            SlotStore::file_name("b2|model.gguf|2104932768|1759126000|4096", "talk", "You are Ella."),
            SlotStore::file_name("b1|model.gguf|2104932768|1759999999|4096", "talk", "You are Ella."),
            SlotStore::file_name("b1|model.gguf|2104932768|1759126000|4096", "talk", "You are Ella!"),
        ] {
            assert_ne!(name, other);
        }
    }

    #[test]
    fn saved_slots_keep_what_was_just_used_and_the_newest_of_the_rest() {
        let root = tempfile::tempdir().unwrap();
        let store = SlotStore::new(root.path().to_path_buf());
        let now = SystemTime::now();
        for (age, name) in [
            (50, "ella-topic-a.bin"),
            (40, "ella-topic-b.bin"),
            (30, "ella-chore-c.bin"),
            (20, "ella-topic-d.bin"),
            (10, "ella-placement-e.bin"),
            (60, "ella-topic-f.bin"),
            (70, "ella-chore-g.bin"),
            (90, "ella-talk-x.bin"),
        ] {
            let path = root.path().join(name);
            fs::write(&path, b"slot").unwrap();
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(now - Duration::from_secs(age)).unwrap();
        }
        fs::write(root.path().join("not-a-slot.txt"), b"keep").unwrap();
        store.prune(&["ella-talk-x.bin".into(), "ella-topic-a.bin".into()]);
        let mut left: Vec<String> = fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "ella-chore-c.bin",
                "ella-placement-e.bin",
                "ella-talk-x.bin",
                "ella-topic-a.bin",
                "ella-topic-b.bin",
                "ella-topic-d.bin",
                "not-a-slot.txt",
            ]
        );
    }

    #[test]
    fn a_judges_instructions_and_a_talks_are_kept_apart() {
        let root = tempfile::tempdir().unwrap();
        let store = SlotStore::new(root.path().to_path_buf());
        let now = SystemTime::now();
        let talks: Vec<String> = (0..SAVED_SLOTS_KEPT).map(|index| format!("ella-topic-{index}.bin")).collect();
        let judges: Vec<String> = (0..5).map(|index| format!("{JUDGE_FILE}{index}.bin")).collect();
        for (age, name) in talks.iter().chain(&judges).enumerate() {
            let path = root.path().join(name);
            fs::write(&path, b"slot").unwrap();
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(now - Duration::from_secs(age as u64 + 1)).unwrap();
        }
        let left = || {
            let mut names: Vec<String> = fs::read_dir(root.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };

        // A judge kept: only judges' files make room for it.
        let kept = format!("{JUDGE_FILE}new.bin");
        fs::write(root.path().join(&kept), b"slot").unwrap();
        store.prune(&[kept.clone()]);
        let mut expected: Vec<String> = talks.clone();
        expected.extend([judges[0].clone(), judges[1].clone(), kept]);
        expected.sort();
        assert_eq!(left(), expected, "every talk's file stays");

        // A talk kept: no judge's file goes for it.
        fs::write(root.path().join("ella-chore-new.bin"), b"slot").unwrap();
        store.prune(&["ella-chore-new.bin".into()]);
        let after = left();
        assert_eq!(after.iter().filter(|name| name.starts_with(JUDGE_FILE)).count(), SAVED_JUDGES_KEPT);
        assert_eq!(after.iter().filter(|name| !name.starts_with(JUDGE_FILE)).count(), SAVED_SLOTS_KEPT);
        assert!(!after.contains(&talks[SAVED_SLOTS_KEPT - 1]), "the oldest talk's went");
    }

    #[test]
    fn the_corrections_whole_so_far_are_read_off_an_unfinished_answer() {
        assert!(lines_so_far("").is_empty());
        assert!(lines_so_far("{\"lines\": [\"It has a big").is_empty(), "a line still being written");
        assert_eq!(
            lines_so_far("{\"lines\": [\"It has a big playground.\", \"We play \\\"gully\\\" cricket\",\n \"And"),
            ["It has a big playground.", "We play \"gully\" cricket"]
        );
        assert_eq!(lines_so_far("{\"lines\":[\" a back\\\\slash \",\"x\"]}"), ["a back\\slash", "x"]);
    }

    #[test]
    fn demo_reply_is_short_and_asks_a_question() {
        let reply = DemoEngine
            .reply(&TutorRequest {
                learner_name: "Asha".into(),
                topic_id: "street-food".into(),
                topic_label: "Street food stories".into(),
                messages: vec![],
                learner_text: "I played football with friends".into(),
                turn: 1,
                chore: None,
                pitch: Pitch::at("A1"),
                placement: None,
                lesson: None,
            })
            .unwrap();
        assert!(reply.text.ends_with('?'));
        assert!(reply.text.len() < 180);
    }

    #[test]
    #[ignore = "requires Canary, llama.cpp, Whisper fallback, and Piper development engines"]
    fn local_engine_runs_speech_to_speech_vertical_slice() {
        let engine = LocalEngine::from_environment(EnginePaths::default());
        assert!(engine.status().ready, "local engines are not ready");

        let audio = engine
            .synthesize("I played football with my best friend after school.")
            .unwrap()
            .audio
            .expect("Piper should be configured");
        let wav = STANDARD.decode(audio.base64).unwrap();
        let samples = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
            .collect::<Vec<_>>();
        let transcript = engine.transcribe(&samples, 22_050).unwrap();
        assert_eq!(transcript.engine, "canary-180m-flash-q8_0");
        assert!(transcript.text.to_lowercase().contains("football"));

        let reply = engine
            .reply(&TutorRequest {
                learner_name: "Asha".into(),
                topic_id: "street-food".into(),
                topic_label: "Street food stories".into(),
                messages: vec![],
                learner_text: transcript.text,
                turn: 1,
                chore: None,
                pitch: Pitch::at("A1"),
                placement: None,
                lesson: None,
            })
            .unwrap();
        assert!(!reply.text.is_empty());
        assert!(reply.text.contains('?'));
        let spoken = engine.synthesize(&reply.text).unwrap();
        assert!(spoken.audio.is_some());
        assert!(spoken.first_audio_ms.is_some());
    }
}

#[cfg(test)]
mod ledger_tests {
    use super::*;
    use super::tests::history_message;
    use crate::domain::{find_chore, WinCondition};

    fn market_spec() -> LedgerSpec {
        match find_chore("market-cloth-price").unwrap().win {
            WinCondition::Ledger(spec) => spec,
            _ => unreachable!("market-cloth-price is a ledger chore"),
        }
    }

    fn refund_spec() -> LedgerSpec {
        match find_chore("deposit-refund").unwrap().win {
            WinCondition::Ledger(spec) => spec,
            _ => unreachable!("deposit-refund is a ledger chore"),
        }
    }

    /// A live chore context, at whatever point in the negotiation the test
    /// needs it to be.
    fn chore_context(chore_id: &str, current: i32, agreed: bool) -> ChoreContext {
        let chore = find_chore(chore_id).unwrap();
        let ledger = match &chore.win {
            WinCondition::Ledger(spec) => Some(crate::domain::LedgerTurn {
                spec: spec.clone(),
                current,
                agreed,
            }),
            WinCondition::Rubric { .. } => None,
        };
        ChoreContext {
            character: crate::domain::find_character(&chore.character_id).unwrap(),
            chore_id: chore.id,
            level: "A1".into(),
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger,
        }
    }

    #[test]
    fn a_figure_the_cloud_spells_out_is_read_with_or_without_its_unit() {
        // Lines DeepSeek wrote as the stall owner and the landlord on the bench.
        let market = market_spec();
        assert_eq!(extract_figure("That one is good cotton. For you it is six hundred rupees.", &market), Some(600));
        assert_eq!(
            extract_figure("Six hundred is fair for this quality, but I will say five hundred fifty.", &market),
            Some(550)
        );
        assert_eq!(
            extract_figure("Four hundred fifty is too low for this cloth, but I can do five hundred.", &market),
            Some(500)
        );
        assert_eq!(extract_figure("Four hundred seventy five rupees, and I am shaking my head.", &market), Some(475));
        // Beside its unit, a figure beats one without, spelled or not.
        assert_eq!(extract_figure("Rs 500 is my price, not five hundred fifty.", &market), Some(500));
        // Small numbers still need the unit: they are rarely a price.
        assert_eq!(extract_figure("Twenty years I have sold cloth in this market.", &market), None);
        assert_eq!(extract_figure("Two shirts, one price.", &market), None);
        let refund = refund_spec();
        assert_eq!(extract_figure("I can stretch to eight hundred rupees, and the rest goes on paint.", &refund), Some(800));
        assert_eq!(extract_figure("I will go to one thousand two hundred, because you left it tidy.", &refund), Some(1200));
        assert_eq!(extract_figure("Fine, twelve hundred back to you.", &refund), Some(1200));
    }

    #[test]
    fn a_price_said_the_indian_way_and_a_figure_refused_are_read_as_meant() {
        let market = market_spec();
        assert_eq!(extract_figure("Since you asked nicely, I can do five fifty, that is all.", &market), Some(550));
        assert_eq!(extract_figure("Four seventy five, my last price.", &market), Some(475));
        assert_eq!(extract_figure("Twenty five rupees for the bag.", &market), Some(25));
        assert_eq!(
            extract_figure("I said four fifty, not four hundred, and I already told you why.", &market),
            Some(450)
        );
        assert_eq!(extract_figure("Rs 450, not Rs 400.", &market), Some(450));
        assert_eq!(extract_figure("Never 300 rupees, my friend: 500.", &market), Some(500));
        assert_eq!(extract_figure("No, five hundred is my price.", &market), Some(500));
    }

    #[test]
    fn a_curly_apostrophe_or_rupee_sign_beside_a_figure_is_read_safely() {
        let market = market_spec();
        assert_eq!(extract_figure("I can’t go below 500’s worth, friend, rupees only.", &market), Some(500));
        assert_eq!(extract_figure("’’’’500 rupees’’’’", &market), Some(500));
        assert_eq!(extract_figure("₹550, final.", &market), Some(550));
        assert_eq!(extract_figure("That’s ₹ five hundred, my friend’s price.", &market), Some(500));
    }

    #[test]
    fn a_cloud_reply_that_ran_out_of_tokens_is_cut_back_to_its_last_whole_sentence() {
        assert_eq!(
            whole_sentences("That is a big jump. I will go to one thousand two hundred, because you did leave the").as_deref(),
            Some("That is a big jump.")
        );
        assert_eq!(whole_sentences("Fine! Is that fair? And then").as_deref(), Some("Fine! Is that fair?"));
        assert_eq!(whole_sentences("He said “go.” Then he left and").as_deref(), Some("He said “go.”"));
        assert_eq!(whole_sentences("No sentence end at all"), None);
        assert_eq!(whole_sentences("It costs Rs 4.50 and"), None);
    }

    #[test]
    fn a_dodged_question_is_re_asked_rather_than_advanced_past() {
        // A learner who does not answer should be asked the question again,
        // rather than having Ella assume the information was provided.
        let prompt = ella_system_prompt(
            "Asha",
            "restaurant-order",
            "Ordering at a restaurant",
            &Pitch::at("A1"),
        );

        assert!(
            prompt.contains("unanswered, partially answered, or fully answered"),
            "Ella must distinguish unanswered, partial, and complete responses"
        );
        assert!(
            prompt.contains("not by whether their answer is factually correct"),
            "answer recognition must not depend on factual correctness"
        );
        assert!(
            prompt.contains("Incorrect, uncertain, short, or grammatically imperfect"),
            "incorrect, uncertain, short, and imperfect answers must still count"
        );
        assert!(
            prompt.contains("ask only for the missing information"),
            "a partial answer must lead only to a question about the missing information"
        );
        assert!(
            prompt.contains("move to a relevant new follow-up"),
            "a fully answered question must lead to a relevant follow-up"
        );
        assert!(
            prompt.contains("repeat it in simpler words"),
            "an unanswered or dodged question must be repeated more simply"
        );
        assert!(
            prompt.contains("short but complete answer is enough"),
            "Ella must not demand unnecessary detail after a complete short answer"
        );
        assert!(
            prompt.contains("abusive, insulting, threatening, or discriminatory"),
            "abusive or discriminatory language must be handled separately"
        );
        assert!(
            prompt.contains("ask them to rephrase respectfully"),
            "Ella must set a boundary and request respectful wording"
        );
        assert!(
            prompt.contains("offer a helpful hint or an easier related question"),
            "an explicit 'I don't know' must receive support, not an automatic repetition"
        );
    }

    #[test]
    fn a_free_conversation_is_told_the_scene_its_opener_walked_into() {
        // `opening_for` says "I am your waiter". Before the two were tied
        // together the very next turn came back as a speaking buddy talking
        // about restaurants in the abstract.
        let opener = opening_for("restaurant-order", "Asha");
        assert!(opener.contains("waiter"));
        let prompt = ella_system_prompt("Asha", "restaurant-order", "Ordering at a restaurant", &Pitch::at("A1"));
        assert!(prompt.contains("waiter"), "the prompt drops the role the opener promised");
        assert!(prompt.contains("Asha"));
        assert!(prompt.contains("Ordering at a restaurant"), "the topic has to be named");
        assert!(
            prompt.contains("settle the bill"),
            "the goal on the learner's topic card is what the conversation is for"
        );
    }

    #[test]
    fn a_free_conversation_does_not_repeat_the_learner_name() {
        let prompt = ella_system_prompt(
            "Asha",
            "street-food",
            "Street food stories",
            &Pitch::at("A1"),
        );

        assert!(
            prompt.contains(
                "Your opening line already greeted them by name; do not say it again."
            ),
            "missing concise learner-name instruction"
        );

        assert!(
            !prompt.contains("check what their last answer actually"),
            "answer-tracking paragraph should not be in the prompt"
        );
    }
    #[test]
    fn a_free_conversation_is_told_not_to_play_along_with_a_romantic_advance() {
        // A real session had the learner escalate from "go on a date with you" to
        // an explicit request, and Ella validated every step ("a kiss would be
        // lovely", "that's wonderful") instead of declining. Nothing in the
        // prompt distinguished "wandered off topic" from "said something
        // inappropriate", so the off-topic redirect rule was all the model had.
        let prompt = ella_system_prompt("Asha", "restaurant-order", "Ordering at a restaurant", &Pitch::at("A1"));
        assert!(
            prompt.contains("romantic") && prompt.contains("sexual"),
            "the prompt has no instruction covering romantic or sexual advances"
        );
        assert!(
            prompt.contains("do not go along with"),
            "the guardrail must tell the model not to validate the advance, not just redirect"
        );
        assert!(
            prompt.contains("do not repeat"),
            "declining is not enough on its own: a live run came back \"No kissing!\" \
             and \"No sex!\" — the general \"answer what they said\" rule pulled the \
             explicit word into the decline itself, which is exactly what a young \
             learner should not hear back"
        );
    }

    #[test]
    fn the_free_conversation_guardrail_spells_out_examples_by_category() {
        // A live session had the learner say "Can you give me a hug?" and "Can
        // you give me kisses?" — phrasing neither the deterministic filter nor
        // the model's own instinct caught, since "hug"/"kisses" carry no
        // vulgar vocabulary and rustrict does not stem plurals. Naming the
        // categories and several phrasings of each, in the prompt itself,
        // is the only remaining lever once the deterministic floor cannot
        // reach every wording.
        let prompt = ella_system_prompt("Asha", "restaurant-order", "Ordering at a restaurant", &Pitch::at("A1"));
        for example in [
            "give me a hug",
            "kiss me",
            "kisses",
            "spend the night with me",
            "marry me",
            "you are beautiful",
            "you're hot",
        ] {
            assert!(
                prompt.contains(example),
                "expected the guardrail to name {example:?} as an example to watch for"
            );
        }
        assert!(
            prompt.contains("not only the exact one written here"),
            "the examples are illustrative, not exhaustive — the prompt must say so \
             explicitly or a 3B model reads them as the complete list"
        );
    }

    #[test]
    fn every_topic_in_the_catalog_has_a_scene_of_its_own() {
        let generic = scene_for("no-such-topic-id");
        for topic in topics::all() {
            let scene = scene_for(&topic.id);
            assert_eq!(scene.draw_out, topic.draw_out(), "{}", topic.id);
            assert_ne!(scene.draw_out, generic.draw_out, "{} says nothing of what it is for", topic.id);
            // A topic whose opener makes Ella somebody keeps her that somebody
            // at turn 1; the rest are Ella as herself, which is what their
            // openers say too.
            if topic.plays_a_role() {
                assert_ne!(
                    scene.role, generic.role,
                    "{} falls through to Ella as herself, so its opener's role is dropped at turn 1",
                    topic.id
                );
            } else {
                assert_eq!(scene.role, generic.role, "{}", topic.id);
            }
        }
        for id in ["restaurant-order", "booking-a-cab", "job-interview", "doctor-clinic", "asking-directions", "market-bargaining", "campus-visitors", "b2-pitch"] {
            assert!(topics::find(id).unwrap().plays_a_role(), "{id}");
        }
    }

    #[test]
    fn a_free_conversation_names_its_topic_the_way_ella_would() {
        // "My family" is the learner's family, not Ella's.
        let prompt = ella_system_prompt("Asha", "a0-my-family", "My family", &Pitch::at("A0"));
        assert!(prompt.contains("Keep the conversation on family:"));
        assert!(prompt.contains("ask your family question again"));
        assert!(!prompt.contains("My family"));
        assert!(prompt.contains("say who is in their family and tell you their names"));
        // A label the catalogue no longer has is named as it was saved.
        let unknown = ella_system_prompt("Asha", "no-such-topic-id", "Old talk", &Pitch::at("A2"));
        assert!(unknown.contains("Keep the conversation on Old talk:"));
        // The desktop's own seven are named by their labels, as before.
        let cab = ella_system_prompt("Asha", "booking-a-cab", "Booking a cab", &Pitch::at("A1"));
        assert!(cab.contains("Keep the conversation on Booking a cab:"));
    }

    #[test]
    fn a_debate_lets_the_learner_make_the_case() {
        let prompt = ella_system_prompt("Asha", "b1-phones-in-school", "Phones in school", &Pitch::at("B1"));
        assert!(prompt.contains("let them make the case"));
        assert!(prompt.contains("never tell them which side is right"));
        assert!(prompt.contains("argue for or against phones in school"));
    }

    #[test]
    fn a_free_conversation_is_told_to_stop_asking_questions_at_the_end() {
        assert!(free_closing_note(1).is_none(), "nothing to say in the middle");
        assert!(free_closing_note(FREE_TOPIC_TURNS - 1)
            .unwrap()
            .contains("last question"));
        assert!(free_closing_note(FREE_TOPIC_TURNS)
            .unwrap()
            .contains("do not ask another question"));
        assert!(
            free_closing_note(FREE_TOPIC_TURNS + 5).is_some(),
            "a conversation that runs long still gets an ending"
        );
    }

    #[test]
    fn agreeing_in_words_alone_settles_on_the_figure_the_learner_named() {
        // The market bench run ended "Alright, alright. Take it at that price."
        // one turn after the learner said four hundred — and recorded Rs 450.
        let spec = market_spec();
        assert_eq!(
            settled_figure(
                "Alright, take it",
                "Okay, four hundred rupees and I will buy it right now.",
                Some(TurnSignal::Deal),
                &spec,
                450,
            ),
            Some(400)
        );
        assert_eq!(
            settled_figure("Take it for Rs 425", "I will pay Rs 400", Some(TurnSignal::Deal), &spec, 450),
            Some(425),
            "a figure the character named itself always wins"
        );
        assert_eq!(
            settled_figure(
                "Alright, take it",
                "I will give you one hundred rupees, final.",
                Some(TurnSignal::Deal),
                &spec,
                450,
            ),
            None,
            "agreeing to a lowball still does not move the number below the floor"
        );
        assert_eq!(
            settled_figure("You are asking a lot", "I will pay Rs 400", None, &spec, 450),
            None,
            "the learner's figure only counts when the character has agreed"
        );
    }

    #[test]
    fn a_figure_spoken_in_words_is_read_the_way_a_learner_says_it() {
        let market = market_spec();
        assert_eq!(spelled_figure("four hundred rupees", &market), Some(400));
        assert_eq!(
            spelled_figure("Can you do it for four hundred and fifty rupees?", &market),
            Some(450)
        );
        assert_eq!(
            spelled_figure("Three thousand five hundred rupees and we are finished.", &refund_spec()),
            Some(3500)
        );
        assert_eq!(
            spelled_figure("Rs 600 was my price, but take it for four hundred rupees", &market),
            Some(400),
            "the last figure wins, as it does among digits"
        );
        assert_eq!(
            spelled_figure("I have sold here for twenty years", &market),
            None,
            "no unit named anywhere, so no figure"
        );
        assert_eq!(
            spelled_figure("that is a hundred rupees too much", &market),
            Some(100),
            "\"a hundred\" still reads as a hundred"
        );
        assert_eq!(
            spelled_figure("I only have a little money today", &market),
            None
        );
    }

    #[test]
    fn a_chore_that_has_conceded_far_enough_is_told_to_close() {
        // The deposit bench run walked the figure all the way to its ceiling
        // and still never signed off, so the chore could not be won.
        let at_target = chore_turn_message(&chore_context("deposit-refund", 3500, false), 4, "").unwrap();
        assert!(at_target.contains("3500"), "the live figure belongs in the turn message");
        assert!(at_target.contains("[DEAL]"), "at the target, closing is the honest move");

        let mid = chore_turn_message(&chore_context("deposit-refund", 1500, false), 4, "").unwrap();
        assert!(mid.contains("1500"));
        assert!(!mid.contains("[DEAL]"), "there is still ground to give at Rs 1500");
    }

    #[test]
    fn the_indian_voice_is_preferred_and_the_stock_one_is_the_fallback() {
        let root = std::env::temp_dir().join("ella-voice-pick-test");
        let tts = root.join("models/tts");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&tts).unwrap();

        // Nothing installed: the stock voice, so a fresh tree still speaks.
        assert!(default_piper_voice(&root, &root.join("models")).ends_with("en_US-lessac-medium.onnx"));

        // The model alone is not enough — Piper needs the sidecar beside it,
        // and picking a voice whose sidecar is missing would go silent.
        fs::write(tts.join("en_IN-navgurukul-medium.onnx"), b"x").unwrap();
        assert!(default_piper_voice(&root, &root.join("models")).ends_with("en_US-lessac-medium.onnx"));

        fs::write(tts.join("en_IN-navgurukul-medium.onnx.json"), b"{}").unwrap();
        assert!(default_piper_voice(&root, &root.join("models")).ends_with("en_IN-navgurukul-medium.onnx"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_stock_voice_is_found_in_the_bundle_when_app_data_holds_only_weights() {
        // The packaged layout, which is what shipped broken: the voice is
        // staged inside the installer, while the models root is app data and
        // holds only what was downloaded. Resolving the stock voice against
        // app data alone named a file that is never written there, and a
        // missing voice makes `synthesize` return no audio without an error —
        // so v0.1.0 ran mute and no telemetry said why.
        let root = std::env::temp_dir().join("ella-voice-bundle-test");
        let _ = fs::remove_dir_all(&root);
        let engine_root = root.join("resources/engines");
        let models_root = root.join("appdata/models");
        fs::create_dir_all(engine_root.join("models/tts")).unwrap();
        fs::create_dir_all(models_root.join("llm")).unwrap();

        fs::write(engine_root.join("models/tts/en_US-lessac-medium.onnx"), b"x").unwrap();
        fs::write(engine_root.join("models/tts/en_US-lessac-medium.onnx.json"), b"{}").unwrap();

        let picked = default_piper_voice(&engine_root, &models_root);
        assert!(picked.is_file(), "picked a voice that does not exist: {}", picked.display());
        assert!(picked.ends_with("en_US-lessac-medium.onnx"));

        // The Indian voice still wins from the bundle when it is installed.
        fs::write(engine_root.join("models/tts/en_IN-navgurukul-medium.onnx"), b"x").unwrap();
        fs::write(engine_root.join("models/tts/en_IN-navgurukul-medium.onnx.json"), b"{}").unwrap();
        assert!(default_piper_voice(&engine_root, &models_root)
            .ends_with("en_IN-navgurukul-medium.onnx"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_scene_says_what_its_role_answers_and_never_hands_it_to_the_learner() {
        // The cab transcript: told only that the learner was here to "agree a
        // fare, and ask how long the trip takes", Ella asked the passenger both
        // of those, four turns running. Every scene now states what is hers.
        for topic in crate::domain::topics() {
            let scene = scene_for(&topic.id);
            assert!(!scene.owns.is_empty(), "{} has no owned ground", topic.id);
            let prompt = ella_system_prompt("Souvik", &topic.id, &topic.label, &Pitch::at("A1"));
            assert!(prompt.contains(scene.owns), "{} drops what the role owns", topic.id);
            assert!(
                prompt.contains("never ask them a question that is yours to answer"),
                "{} lets the role hand its own lines to the learner",
                topic.id
            );
        }
    }

    #[test]
    fn a_scene_is_told_to_hold_its_invented_details_steady() {
        // Nothing state-tracks a free conversation's invented price or
        // symptom the way `LedgerSpec` does for a chore, so the one thing
        // stopping a dish or a fare from changing value mid-conversation is
        // this instruction. Ella as herself invents nothing of her own, so
        // only a topic that makes her somebody is held to it.
        for topic in topics::all().iter().filter(|topic| topic.plays_a_role()) {
            let scene = scene_for(&topic.id);
            assert!(
                scene.owns.contains("keep it the same"),
                "{} invents a detail but never says to hold it steady",
                topic.id
            );
        }
    }

    #[test]
    fn a_scene_shows_a_worked_example_of_the_shape_it_wants() {
        // A bare instruction to "name a price" still leaves the shape
        // underspecified; a short worked example is what the guardrail
        // examples above already prove this model needs concrete anchors
        // for. Prose ("say it is ninety rupees"), never a labelled
        // transcript ("Ella: ...") — this is a voice app, and a model that
        // picks up a speaker-label habit would say the label out loud too.
        for topic in topics::all().iter().filter(|topic| topic.plays_a_role()) {
            let scene = scene_for(&topic.id);
            assert!(
                scene.owns.contains("For example"),
                "{} has no worked example of its own shape",
                topic.id
            );
            assert!(
                !scene.owns.contains("Ella:") && !scene.owns.contains(":\""),
                "{} example reads as a speaker-labelled transcript, not prose",
                topic.id
            );
        }
    }

    #[test]
    fn the_off_topic_redirect_does_not_swallow_an_on_topic_rephrasing() {
        // A worked example of "decline once, then repeat the question"
        // was tried here before and reverted: it taught the model that
        // shape so well it started declining ordinary on-topic questions
        // too ("Can you teach me how to eat biryani?"), per the bench
        // regression documented in `chore-bench.rs`. This is the guard
        // against that regression happening again: the instruction must
        // name what does *not* count as off-topic, not just what does.
        let prompt = ella_system_prompt("Asha", "restaurant-order", "Ordering at a restaurant", &Pitch::at("A1"));
        assert!(
            prompt.contains("nothing to do with"),
            "the prompt has no instruction covering a genuinely unrelated request"
        );
        assert!(
            prompt.contains("never an on-topic request just because it is phrased unusually"),
            "the prompt does not guard against declining an on-topic rephrasing"
        );
    }

    #[test]
    fn the_off_topic_redirect_covers_entertaining_as_well_as_tasking() {
        // Live session, first attempt at this fix: asked to tell a joke in
        // job-interview, Ella told one in full ("Why did the tomato turn
        // red? To get out of the kitchen!") and then asked her next
        // question as if nothing had happened. "Write code, solve a
        // puzzle" reads as obviously off-topic; a joke reads as friendly
        // in-character banter, so it slipped past the same way
        // "hug"/"kisses" slipped past the safety filter's word list — and
        // a first fix that only added the joke example without an
        // explicit generalization, and without overriding "answer the
        // thing they actually said", still did not hold.
        let prompt = ella_system_prompt("Asha", "job-interview", "A job interview", &Pitch::at("A1"));
        assert!(
            prompt.contains("tell a joke"),
            "the prompt does not name joke-telling as an example of the entertain category"
        );
        assert!(
            prompt.contains("treat any new way of asking for something like this the same as these examples"),
            "the prompt has no generalization past its literal list of off-topic examples"
        );
        assert!(
            prompt.contains("\"Answer the thing they actually said\" does not apply here either"),
            "the prompt never overrides the general answer-what-they-said rule for an off-topic request"
        );
        assert!(
            prompt.contains("do not answer it, joke back, or begin doing any part of what they asked"),
            "the prompt does not forbid partially complying before declining"
        );
    }

    #[test]
    fn the_question_ella_ends_on_is_the_one_that_gets_compared() {
        assert_eq!(
            trailing_question("Two rupees is very reasonable. How long will the trip take?"),
            Some("How long will the trip take?")
        );
        assert_eq!(trailing_question("Safe travels. Have a great day!"), None);
        assert_eq!(
            trailing_question("Rs 350."),
            None,
            "a reply with no question cannot repeat one"
        );
    }

    #[test]
    fn a_reworded_repeat_of_an_earlier_question_is_caught() {
        let asked = vec!["How long will the trip take?".to_owned()];
        assert!(
            repeated_question("Oh, right. How long will the trip to the airport take?", &asked)
                .is_some(),
            "this is the exact loop the cab conversation got stuck in"
        );
        assert!(
            repeated_question("How long will the trip take, please?", &asked).is_some(),
            "politeness is not a new question"
        );
        assert!(
            repeated_question("Two rupees, fine. Where should I pick you up?", &asked).is_none(),
            "a genuinely different question has to get through"
        );
        assert!(
            repeated_question("Safe travels!", &asked).is_none(),
            "no question, nothing to repeat"
        );
        assert!(
            repeated_question("Really?", &asked).is_none(),
            "one content word is too little to call a repeat"
        );
    }

    #[test]
    fn a_question_without_a_following_learner_message_is_unanswered() {
        let messages = vec![
            history_message(Speaker::Ella, "How does your phone look when it stops working?", 1),
        ];

        assert!(!question_was_answered(
            "How does your phone look when it stops working?",
            &messages
        ));
    }

    #[test]
    fn one_learner_response_answers_only_the_first_of_two_questions() {
        let messages = vec![
            history_message(
                Speaker::Ella,
                "Where did you find it? What did it cost?",
                1,
            ),
            history_message(Speaker::Learner, "At the station.", 2),
        ];

        assert!(question_was_answered("Where did you find it?", &messages));
        assert!(!question_was_answered("What did it cost?", &messages));
        assert_eq!(
            answered_questions(&messages, None),
            ["Where did you find it?"]
        );

        let mut both_answered = messages;
        both_answered.push(history_message(
            Speaker::Learner,
            "It cost twenty rupees.",
            3,
        ));
        assert!(question_was_answered(
            "What did it cost?",
            &both_answered
        ));
    }

    #[test]
    fn the_current_response_answers_only_the_first_of_two_questions() {
        let messages = vec![history_message(
            Speaker::Ella,
            "Where did you find it? What did it cost?",
            1,
        )];
        let answered = answered_questions(&messages, Some("At the station."));

        assert_eq!(answered, ["Where did you find it?"]);
    }

    #[test]
    fn an_unanswered_question_can_be_rephrased_without_triggering_the_repeat_guard() {
        let messages = vec![history_message(
            Speaker::Ella,
            "What did you eat at the stall?",
            1,
        )];
        let answered = answered_questions(&messages, Some("The weather is nice today."));

        assert!(answered.is_empty());
        assert_eq!(
            without_repeated_questions("I understand. What did you eat?", &answered),
            None
        );
    }

    #[test]
    fn a_relevant_current_reply_answers_its_question() {
        let messages = vec![history_message(
            Speaker::Ella,
            "What did you eat at the stall?",
            1,
        )];

        assert_eq!(
            answered_questions(&messages, Some("I ate the spicy corn at the stall.")),
            ["What did you eat at the stall?"]
        );
    }

    #[test]
    fn a_reasked_question_is_unanswered_until_the_learner_responds_again() {
        let messages = vec![
            history_message(Speaker::Ella, "How does your phone look when it stops working?", 1),
            history_message(Speaker::Learner, "The screen becomes blank.", 2),
            history_message(Speaker::Ella, "How does your phone look when it stops working?", 3),
        ];

        assert!(!question_was_answered(
            "How does your phone look when it stops working?",
            &messages
        ));

        let mut answered_again = messages;
        answered_again.push(history_message(
            Speaker::Learner,
            "It looks completely dark.",
            4,
        ));

        assert!(question_was_answered(
            "How does your phone look when it stops working?",
            &answered_again
        ));
    }

    #[test]
    fn the_same_question_at_three_different_widths_is_one_question() {
        // Straight from a street-food bench run, which asked all three in a row
        // and got past a plain three-quarters overlap test at 0.67.
        let asked = vec!["What did you think of the chutney?".to_owned()];
        assert!(repeated_question("What did you think?", &asked).is_some());
        // The widest form is caught against the narrowest one, which by then is
        // in the history — the order the real run asked them in.
        let asked_both = vec![
            "What did you think of the chutney?".to_owned(),
            "What did you think?".to_owned(),
        ];
        assert!(
            repeated_question("What did you think of the home-cooked bhel puri?", &asked_both)
                .is_some()
        );
        assert!(
            repeated_question("What did you think of the home-cooked bhel puri?", &asked)
                .is_none(),
            "against the chutney question alone these share only two words of six, \
             and firing on that would catch questions that are genuinely new"
        );
        assert!(
            repeated_question("Where did you buy it?", &asked).is_none(),
            "a different question still has to get through"
        );
        assert!(
            repeated_question("What did you eat on Sunday?", &asked).is_none(),
            "sharing only the question word is not a repeat"
        );
    }

    #[test]
    fn a_narrower_reask_of_an_answered_compound_question_is_a_repeat() {
        let asked = vec!["What did you eat, and where did you buy it?".to_owned()];
        assert!(repeated_question("What did you eat?", &asked).is_some());
    }


    #[test]
    fn special_and_unique_are_not_collapsed_for_repeat_matching() {
        let asked = vec!["What makes the academic year special there?".to_owned()];
        assert!(repeated_question("What makes it unique?", &asked).is_none());
    }
    #[test]
    fn a_reply_splits_into_sentences_only_where_a_space_follows_the_mark() {
        assert_eq!(
            sentences("Oh, yummy! I bet it was crispy. Where did you find it? What kind of food is it?"),
            ["Oh, yummy!", "I bet it was crispy.", "Where did you find it?", "What kind of food is it?"]
        );
        assert_eq!(
            sentences("It cost Rs 2.5 lakh... really? Wait...what"),
            ["It cost Rs 2.5 lakh...", "really?", "Wait...what"]
        );
        assert!(sentences("  ").is_empty());
    }

    #[test]
    fn every_question_ella_asked_counts_not_only_the_last() {
        // The Kunafa talk on the Windows laptop: its second reply asked two.
        let messages = [
            Message {
                id: "0".into(),
                speaker: Speaker::Ella,
                content: "Hi Souvik! Tell me about the tastiest thing you ate this week. Where did you find it?".into(),
                turn: 0,
                created_at: "2026-10-05T06:10:29Z".into(),
            },
            Message {
                id: "1".into(),
                speaker: Speaker::Learner,
                content: "I said I ate Kunafa this week. Which I ordered from Swiggy.".into(),
                turn: 2,
                created_at: "2026-10-05T06:11:17Z".into(),
            },
            Message {
                id: "2".into(),
                speaker: Speaker::Ella,
                content: "That Kunafa sounds amazing! What did it taste like? What did it look like?".into(),
                turn: 2,
                created_at: "2026-10-05T06:11:17Z".into(),
            },
        ];
        assert_eq!(
            asked_questions(&messages),
            ["Where did you find it?", "What did it taste like?", "What did it look like?"]
        );
    }

    #[test]
    fn a_yes_to_the_figure_on_the_table_is_read_from_the_learner_not_the_model() {
        // The tenant's lines on the Windows test laptop, with the figure that
        // was on the table when each was said.
        assert!(takes_the_offer("Okay, so be it, return the RuPaid is five hundred to me.", 500));
        assert!(takes_the_offer("Okay, return one thousand.", 1000));
        assert!(takes_the_offer("Okay, give it back.", 1000));
        assert!(takes_the_offer("Yes, that is all right. Return one thousand.", 1000));
        assert!(takes_the_offer("Fine, I'll take it.", 1000));
        assert!(takes_the_offer("Yes, three thousand five hundred is fine. Thank you, sir.", 3500));
        for (answer, current, why) in [
            ("I just wanted the refund.", 500, "a demand is not a yes"),
            ("No, I would require at least three thousand five hundred.", 500, "a counter-offer"),
            ("How do you owe five hundred?", 500, "a question"),
            ("Thank you.", 1000, "thanks alone takes nothing"),
            ("Okay.", 1000, "a nod alone may only mean they heard"),
            ("Okay, return one thousand.", 500, "a figure of their own"),
            ("Okay, but give me more.", 1000, "pushing back"),
            ("Give my deposit back.", 1000, "a hand-over with no yes"),
            ("I would like the full five thousand.", 1000, "the whole of it"),
            ("Okay, give it back in one minute.", 1000, "a small number is not a figure, so this still counts"),
        ] {
            let expected = why.ends_with("still counts");
            assert_eq!(takes_the_offer(answer, current), expected, "{answer:?}: {why}");
        }
    }

    #[test]
    fn a_yes_stops_the_push_to_give_ground_and_asks_for_the_deal() {
        let context = chore_context("deposit-refund", 500, false);
        let pushed = chore_turn_message(&context, 5, "How do you owe five hundred?").unwrap();
        assert!(pushed.contains("Give some ground"), "{pushed}");
        let agreed = chore_turn_message(&context, 5, "Okay, so be it, return the RuPaid is five hundred to me.").unwrap();
        assert!(!agreed.contains("Give some ground"), "{agreed}");
        assert!(agreed.contains("just said yes to your figure of Rs 500"), "{agreed}");
        assert!(agreed.contains("[DEAL]"), "{agreed}");
    }

    #[test]
    fn a_talk_partner_sentence_said_before_is_dropped() {
        let said: Vec<String> = [
            "Oh, it is you.",
            "I am rather busy this morning.",
            "What did you want to talk about?",
            "I will only return what I owe.",
            "I have had to spend some on cleaning and painting.",
            "I can only offer Rs 500 now",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            without_said_sentences("That is a lot. I will only return what I owe. I can only offer Rs 500 now.", &said, None)
                .as_deref(),
            Some("That is a lot.")
        );
        assert_eq!(
            without_said_sentences("I am rather busy, but I will only return what I owe. I can only offer Rs 500 now.", &said, None)
                .as_deref(),
            Some("I am rather busy, but I will only return what I owe."),
            "a sentence that adds to an old one says something new"
        );
        assert_eq!(
            without_said_sentences("Understood. I will return Rs 1000 now.", &said, None),
            None,
            "a new figure is a new sentence"
        );
    }

    #[test]
    fn the_figure_on_the_table_stays_and_a_reply_left_with_nothing_gets_it_back() {
        let spec = refund_spec();
        let said: Vec<String> = [
            "I will only return what I owe.",
            "I have offered Rs 500 so far.",
            "I can only offer Rs 500 now",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            partner_reply("That is a lot. I will only return what I owe. I can only offer Rs 500 now.".into(), &said, &spec, 500),
            "That is a lot. I can only offer Rs 500 now.",
            "the only figure in the reply is how the learner hears the offer"
        );
        assert_eq!(
            partner_reply("I understand. I have offered Rs 500 so far. Would you consider this?".into(), &said, &spec, 500),
            "I understand. I have offered Rs 500 so far. Would you consider this?",
            "and keeping it keeps \"this\" pointing at something"
        );
        assert_eq!(
            partner_reply("I see. I will only return what I owe.".into(), &said, &spec, 500),
            "I see. That is too much. I have costs of my own to cover.",
            "\"I see.\" alone says nothing"
        );
        assert_eq!(
            partner_reply("I can give you Rs 1000. I will only return what I owe.".into(), &said, &spec, 500),
            "I can give you Rs 1000.",
            "a new figure is never a repeat"
        );
    }

    #[test]
    fn the_authored_refusal_is_said_once_and_the_figure_after_that() {
        let spec = refund_spec();
        assert_eq!(holding_line(&spec, 2000, &[]), spec.refusal);
        let said: Vec<String> = sentences(&spec.refusal).into_iter().map(str::to_owned).collect();
        assert_eq!(holding_line(&spec, 2000, &said), "I am staying at Rs 2000.");
        let said = [said, vec!["I am staying at Rs 2000.".to_owned()]].concat();
        assert_eq!(holding_line(&spec, 2000, &said), "My answer is still Rs 2000.");
    }

    #[test]
    fn no_chore_sets_its_scene_by_talking_to_the_learner() {
        for chore in crate::domain::chores() {
            let lower = chore.setting.to_lowercase();
            let speaks_to = lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| matches!(word, "you" | "your" | "yours"));
            assert!(!speaks_to, "{}: the character reads \"you\" as itself: {}", chore.id, chore.setting);
        }
    }

    #[test]
    fn a_question_asked_again_is_dropped_wherever_it_falls() {
        let asked = vec!["Where did you find it?".to_owned()];
        // The street-food rewrite on the Windows laptop, after the learner had
        // said "the crispy corn in Barbecue Nation".
        assert_eq!(
            without_repeated_questions(
                "Oh, yummy! I bet it was crispy and tasty. Where did you find it? What kind of food does this place serve?",
                &asked
            )
            .as_deref(),
            Some("Oh, yummy! I bet it was crispy and tasty. What kind of food does this place serve?")
        );
        // And the next turn of the Kunafa talk, which asked "What did it look
        // like?" for the second time ahead of a new question.
        let asked = vec!["What did it taste like?".to_owned(), "What did it look like?".to_owned()];
        assert_eq!(
            without_repeated_questions("Konafa sounds delightful! What did it look like? What kind of syrup was used?", &asked)
                .as_deref(),
            Some("Konafa sounds delightful! What kind of syrup was used?")
        );
        assert_eq!(
            without_repeated_questions("Konafa sounds delightful! What kind of syrup was used?", &asked),
            None,
            "a reply that repeats nothing comes back as it was, so its audio still matches"
        );
        assert_eq!(
            without_repeated_questions("What did it look like?", &asked).as_deref(),
            Some(""),
            "a reply that is nothing but a repeat leaves nothing, and the caller decides"
        );
    }

    #[test]
    fn a_ledger_turn_message_never_ends_on_a_figure() {
        // Measured against the live 3B: with the number last, 5/5 replies opened
        // "Rs 550."; with this instruction last, 0/5 did.
        for (current, agreed, turn) in
            [(600, false, 1), (525, false, 4), (400, true, 6), (525, false, 12)]
        {
            let message =
                chore_turn_message(&chore_context("market-cloth-price", current, agreed), turn, "")
                    .unwrap();
            assert!(
                message.ends_with("inside a sentence."),
                "turn {turn} ends on `{}`",
                message.rsplit(' ').next().unwrap_or_default()
            );
            let tail = message.trim_end_matches('.').rsplit(' ').next().unwrap_or_default();
            assert!(
                !tail.chars().any(|c| c.is_ascii_digit()),
                "turn {turn} still leaves a figure as the last thing the model reads"
            );
        }
    }

    #[test]
    fn a_rubric_chore_gets_no_reply_shape_because_it_has_no_figure() {
        let context = chore_context("sell-me-a-pen", 0, false);
        let last = chore_turn_message(&context, context.max_turns, "").unwrap();
        assert!(
            !last.contains("Any figure comes after"),
            "there is no ledger here, so nothing to place a figure against"
        );
    }

    #[test]
    fn an_agreed_chore_is_told_not_to_reopen_the_figure() {
        let note = chore_turn_message(&chore_context("market-cloth-price", 400, true), 6, "").unwrap();
        assert!(note.contains("already agreed"));
        assert!(!note.contains("[DEAL]"), "the deal is done; nothing left to close");
    }

    #[test]
    fn the_last_turn_of_a_chore_asks_for_a_decision() {
        let context = chore_context("market-cloth-price", 525, false);
        let last = chore_turn_message(&context, context.max_turns, "").unwrap();
        assert!(last.contains("[DEAL]") && last.contains("[WALK]"));
        let early = chore_turn_message(&context, 1, "").unwrap();
        assert!(
            !early.contains("[WALK]"),
            "turn 1 of a twelve-turn chore is not the time to walk away"
        );
    }

    #[test]
    fn a_rubric_chore_still_gets_its_ending_without_a_ledger() {
        // No figure to report, so the only turn message is the closing one.
        let context = chore_context("sell-me-a-pen", 0, false);
        assert!(context.ledger.is_none());
        assert!(chore_turn_message(&context, 1, "").is_none());
        assert!(chore_turn_message(&context, context.max_turns, "").is_some());
    }

    #[test]
    fn a_concession_within_the_step_is_accepted_and_one_past_the_floor_is_not() {
        let spec = market_spec();
        assert!(spec.accepts(600, 550), "Rs 50 down from 600 is inside the step");
        assert!(!spec.accepts(600, 500), "Rs 100 down exceeds the Rs 75 step");
        assert!(!spec.accepts(400, 300), "Rs 300 is below the Rs 350 floor");
        assert!(spec.accepts(600, 600), "holding the figure is always legal");
        assert!(!spec.accepts(600, 650), "the price never goes back up");
    }

    #[test]
    fn pushing_up_reads_the_limit_as_a_ceiling() {
        let spec = refund_spec();
        assert!(spec.accepts(500, 1500), "Rs 1000 up is inside the Rs 1200 step");
        assert!(!spec.accepts(500, 2000), "Rs 1500 up exceeds the step");
        assert!(!spec.accepts(4000, 4500), "Rs 4500 is above the Rs 4200 ceiling");
        assert!(!spec.accepts(1500, 1000), "a refund offer never shrinks");
    }

    #[test]
    fn the_target_is_reached_from_either_direction() {
        assert!(market_spec().reached_target(400));
        assert!(market_spec().reached_target(380));
        assert!(!market_spec().reached_target(425));
        assert!(refund_spec().reached_target(3500));
        assert!(!refund_spec().reached_target(3400));
    }

    #[test]
    fn the_target_always_sits_short_of_the_limit_so_a_leaked_brief_is_not_a_win() {
        // The spec's own mitigation for a 3B revealing its hidden floor.
        for chore in crate::domain::chores() {
            if let WinCondition::Ledger(spec) = chore.win {
                match spec.direction {
                    Direction::Down => assert!(
                        spec.target > spec.limit,
                        "{}: target {} must sit above the floor {}",
                        chore.id,
                        spec.target,
                        spec.limit
                    ),
                    Direction::Up => assert!(
                        spec.target < spec.limit,
                        "{}: target {} must sit below the ceiling {}",
                        chore.id,
                        spec.target,
                        spec.limit
                    ),
                }
            }
        }
    }

    #[test]
    fn a_figure_beside_the_unit_wins_over_a_bare_number() {
        let spec = market_spec();
        assert_eq!(extract_figure("Rs 550 for you", &spec), Some(550));
        assert_eq!(extract_figure("550 rupees, final", &spec), Some(550));
        assert_eq!(
            extract_figure("I have sold here 20 years. Rs 500.", &spec),
            Some(500),
            "the unit-adjacent figure beats the incidental one"
        );
        assert_eq!(
            extract_figure("I have sold here for 20 years.", &spec),
            None,
            "a bare number with no unit anywhere is not an offer"
        );
        assert_eq!(extract_figure("Rs 1,250 for two", &spec), Some(1250));
        assert_eq!(
            extract_figure("I have sold here 20 years, no discount.", &spec),
            None,
            "\"years\" contains \"rs\" - aliases must match on word boundaries"
        );
    }

    #[test]
    fn the_last_figure_wins_when_a_reply_recites_the_old_one_first() {
        let spec = market_spec();
        assert_eq!(
            extract_figure("Rs 600 was my price, but take it for Rs 525.", &spec),
            Some(525)
        );
    }

    #[test]
    fn signals_are_taken_bracketed_or_bare_but_never_from_prose() {
        assert_eq!(
            take_signal("Alright, take it. [DEAL]"),
            ("Alright, take it".into(), Some(TurnSignal::Deal))
        );
        // Qwen2.5-3B drops the brackets in practice.
        assert_eq!(take_signal("DEAL"), (String::new(), Some(TurnSignal::Deal)));
        assert_eq!(
            take_signal("Fine, we are done here. WALK"),
            ("Fine, we are done here".into(), Some(TurnSignal::Walk))
        );
        assert_eq!(
            take_signal("That is a good deal for you."),
            ("That is a good deal for you.".into(), None),
            "prose keeps its full stop, and lowercase is not a control token"
        );
    }

    #[test]
    fn a_one_word_reply_of_deal_is_an_agreement_whatever_its_casing() {
        assert_eq!(take_signal("Deal."), (String::new(), Some(TurnSignal::Deal)));
        assert_eq!(take_signal("Walk"), (String::new(), Some(TurnSignal::Walk)));
        assert_eq!(
            take_signal("That is a good deal for you."),
            ("That is a good deal for you.".into(), None),
            "the word inside a sentence is still prose"
        );
        assert_eq!(
            take_signal("It is a deal"),
            ("It is a deal".into(), None),
            "lowercase at the end of a sentence is not the whole reply"
        );
    }

    #[test]
    fn invented_bracket_tokens_never_reach_the_synthesiser() {
        // Told about [DEAL] and [WALK], the model invents [GO].
        let (text, signal) = take_signal("Rs 600. [GO]");
        assert_eq!(text, "Rs 600.", "an invented token goes, the full stop stays");
        assert_eq!(signal, None);
        assert_eq!(strip_bracket_tokens("how ya doin? [GO]"), "how ya doin?");
        assert_eq!(strip_bracket_tokens("[PAUSE] Rs 500 [STOP]"), "Rs 500");
    }

    #[test]
    fn an_unbalanced_bracket_is_ordinary_text_not_an_open_token() {
        // Truncating here silently deleted the rest of a reply.
        assert_eq!(
            strip_bracket_tokens("I paid [ 500 rupees for it"),
            "I paid [ 500 rupees for it"
        );
        assert_eq!(strip_bracket_tokens("line one\nline two"), "line one\nline two");
    }

    #[test]
    fn a_multibyte_reply_does_not_panic_on_token_search() {
        // 'ß'.to_uppercase() is "SS": offsets from an uppercased copy drift.
        let (text, signal) = take_signal("Straße kostet Rs 500. [DEAL]");
        assert_eq!(signal, Some(TurnSignal::Deal));
        assert!(text.starts_with("Stra"), "got {text:?}");
        assert_eq!(find_ascii_ci("Straße DEAL", "deal"), Some(8));
        assert_eq!(find_ascii_ci("nothing here", "DEAL"), None);
    }

    #[test]
    fn a_token_only_reply_is_voiced_with_the_authored_line() {
        let spec = market_spec();
        assert_eq!(
            voiced(String::new(), Some(TurnSignal::Deal), &spec),
            spec.acceptance
        );
        assert_eq!(
            voiced(String::new(), Some(TurnSignal::Walk), &spec),
            spec.refusal
        );
        assert_eq!(
            voiced("Take it at Rs 400".into(), Some(TurnSignal::Deal), &spec),
            "Take it at Rs 400",
            "real words are never replaced"
        );
    }

    #[test]
    fn the_live_figure_stays_out_of_the_cached_prefix() {
        // A figure in the leading system prompt invalidates llama.cpp's prompt
        // cache every turn; measured as TTFT 1.8s -> 7.5s before this split.
        let chore = find_chore("market-cloth-price").unwrap();
        let spec = market_spec();
        let context = ChoreContext {
            chore_id: chore.id,
            level: "A1".into(),
            character: crate::domain::find_character("stall-owner").unwrap(),
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger: Some(crate::domain::LedgerTurn { spec: spec.clone(), current: 525, agreed: false }),
        };
        let prompt = chore_system_prompt("Souvik", &context);
        assert!(!prompt.contains("525"), "the live figure leaked into the prefix");
        assert!(prompt.contains("350"), "the floor is stable and belongs in the prefix");
        assert!(
            !prompt.contains("75"),
            "naming the step size teaches the model to concede exactly that much every \
             turn: the deposit bench run laddered 500-1000-2000-3000-4000 regardless of \
             what the learner said. Rust clamps the step, so the model never needs it"
        );
        assert!(ledger_state_message(&spec, 525).contains("525"));
    }

    #[test]
    fn a_partner_plays_their_chores_under_the_name_the_app_shows() {
        // The talk stage draws Bippo and Grumble, as Talk partners does, so a
        // character still calling himself Ramesh or Mr Khanna would be a
        // stranger with their face.
        for (chore_id, name) in [
            ("market-cloth-price", "Bippo"),
            ("deposit-refund", "Grumble"),
            ("sell-me-a-pen", "Grumble"),
        ] {
            let chore = find_chore(chore_id).unwrap();
            let context = ChoreContext {
                chore_id: chore.id,
                level: "A1".into(),
                character: crate::domain::find_character(&chore.character_id).unwrap(),
                setting: chore.setting,
                learner_goal: chore.learner_goal,
                character_brief: chore.character_brief,
                max_turns: chore.max_turns,
                ledger: None,
            };
            assert!(chore_system_prompt("Souvik", &context).starts_with(&format!("You are {name}, ")));
            assert!(fallback_opening(&context).starts_with(&format!("{name} here.")));
        }
    }

    #[test]
    fn a_chore_character_is_told_not_to_play_along_with_a_romantic_advance_either() {
        // The free-conversation guardrail alone would not have caught this: a
        // chore character has its own "stay in character at all times" line,
        // which without an explicit carve-out reads as permission to go along
        // with anything so long as it fits the persona.
        let chore = find_chore("market-cloth-price").unwrap();
        let context = ChoreContext {
            chore_id: chore.id,
            level: "A1".into(),
            character: crate::domain::find_character("stall-owner").unwrap(),
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger: None,
        };
        let prompt = chore_system_prompt("Souvik", &context);
        assert!(
            prompt.contains("romantic") && prompt.contains("sexual"),
            "the prompt has no instruction covering romantic or sexual advances"
        );
        assert!(
            prompt.contains("even in character"),
            "without this, \"stay in character at all times\" reads as permission to go along with it"
        );
        assert!(
            prompt.contains("do not repeat"),
            "a live run had the stall-owner reply \"No kissing!\" and \"No sex!\" — \
             the general \"answer what they just said\" rule pulled the explicit word \
             into the decline itself"
        );
        assert!(
            prompt.contains("abusive"),
            "a chore roleplay can attract insults or threats directed at the \
             character, not just romantic content — an earlier edit left this word \
             grammatically stranded (\"...sexual, abusive do not go along...\"), so \
             this also guards against that regressing silently"
        );
    }

    #[test]
    fn a_chore_character_is_told_not_to_go_off_scene_either() {
        // The free-conversation prompt has this guard; the chore prompt did
        // not, and had exactly the same gap the romantic-advance test above
        // documents: "stay in character at all times" alone reads as
        // permission to comply with anything in-character, including a
        // request that has nothing to do with the scene at all (a joke, a
        // song, a coding task).
        let chore = find_chore("market-cloth-price").unwrap();
        let context = ChoreContext {
            chore_id: chore.id,
            level: "A1".into(),
            character: crate::domain::find_character("stall-owner").unwrap(),
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger: None,
        };
        let prompt = chore_system_prompt("Souvik", &context);
        assert!(
            prompt.contains("tell a joke"),
            "the chore prompt does not name joke-telling as an example of the off-scene category"
        );
        assert!(
            prompt.contains("treat any new way of asking for something like this the same as these examples"),
            "the chore prompt has no generalization past its literal list of off-scene examples"
        );
        assert!(
            prompt.contains("\"Answer what they just said\" does not apply here either"),
            "the chore prompt never overrides its own answer-what-they-said rule for an off-scene request"
        );
    }

    #[test]
    fn the_chore_guardrail_spells_out_examples_by_category_too() {
        let chore = find_chore("market-cloth-price").unwrap();
        let context = ChoreContext {
            chore_id: chore.id,
            level: "A1".into(),
            character: crate::domain::find_character("stall-owner").unwrap(),
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger: None,
        };
        let prompt = chore_system_prompt("Souvik", &context);
        for example in [
            "give me a hug",
            "kiss me",
            "kisses",
            "spend the night with me",
            "marry me",
            "you are beautiful",
            "you're hot",
        ] {
            assert!(
                prompt.contains(example),
                "expected the chore guardrail to name {example:?} as an example to watch for"
            );
        }
        assert!(
            prompt.contains("not only the exact one written here"),
            "the examples are illustrative, not exhaustive — the prompt must say so explicitly"
        );
    }
}

#[cfg(test)]
mod speech_stream_tests {
    use super::*;

    /// Streams `text` in small pieces, the way SSE deltas arrive, and returns
    /// exactly what Piper would be asked to read — splitter plus the worker's
    /// filter, so a segment that cleans down to nothing does not appear.
    fn segments(text: &str, delta_chars: usize) -> Vec<String> {
        let mut splitter = SentenceSplitter::default();
        let mut raw = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        for piece in chars.chunks(delta_chars) {
            raw.extend(splitter.push(&piece.iter().collect::<String>()));
        }
        raw.extend(splitter.flush());
        raw.into_iter()
            .map(|sentence| spoken_form(&sentence))
            .filter(|text| text.chars().any(char::is_alphanumeric))
            .collect()
    }

    /// The whole point: a two-sentence reply hands Piper the first sentence
    /// before the second one has been written.
    #[test]
    fn splits_a_reply_into_sentences() {
        assert_eq!(
            segments("That sounds delicious! What did it taste like?", 3),
            vec!["That sounds delicious!", "What did it taste like?"]
        );
    }

    /// Whatever the chunk size, the sentences come out the same — the splitter
    /// must not depend on where a token boundary happens to fall.
    #[test]
    fn chunking_does_not_change_the_split() {
        let text = "I went to the market. It was very crowded. Did you go too?";
        let expected = vec![
            "I went to the market.",
            "It was very crowded.",
            "Did you go too?",
        ];
        for size in [1, 2, 5, 17, 200] {
            assert_eq!(segments(text, size), expected, "delta size {size}");
        }
    }

    /// Nothing may be lost or added: what Piper reads has to be what the
    /// learner reads.
    #[test]
    fn segments_rejoin_to_the_original_words() {
        let text = "Rs 250 is my last price. Take it or leave it, my friend!";
        for size in [1, 4, 13] {
            assert!(same_words(&segments(text, size).join(" "), text));
        }
    }

    /// "Rs." is how the stall owner writes rupees, and it is mid-sentence every
    /// time. Cutting there would have Piper read "Rs" as a sentence.
    #[test]
    fn does_not_split_on_an_abbreviation() {
        assert_eq!(
            segments("My price is Rs. 250 for this cloth.", 2),
            vec!["My price is Rs. 250 for this cloth."]
        );
    }

    /// A decimal point is not a sentence end.
    #[test]
    fn does_not_split_inside_a_decimal() {
        assert_eq!(
            segments("The cloth is 2.5 metres wide and very soft.", 2),
            vec!["The cloth is 2.5 metres wide and very soft."]
        );
    }

    /// A figure at the end of a sentence still ends it, even though the
    /// character before the full stop is a digit.
    #[test]
    fn splits_after_a_sentence_ending_in_a_figure() {
        assert_eq!(
            segments("My final price is 250. Do we have a deal?", 2),
            vec!["My final price is 250.", "Do we have a deal?"]
        );
    }

    /// A control token must never be cut in half: `strip_bracket_tokens` reads
    /// an unbalanced '[' as ordinary text, so Piper would say it out loud.
    #[test]
    fn keeps_a_control_token_whole_and_silent() {
        let out = segments("Fine. Take it for 250. [DEAL]", 2);
        assert!(
            out.iter().all(|segment| !segment.contains('[')),
            "a bracket reached the synthesiser: {out:?}"
        );
        // The token is a whole segment that cleans down to nothing, so the
        // synthesiser is never asked for it.
        assert_eq!(out, vec!["Fine. Take it for 250."]);
    }

    /// A reply written as one long clause still has to start playing before the
    /// last token, so it is cut at a clause boundary.
    #[test]
    fn cuts_a_runaway_sentence_at_a_clause_boundary() {
        let text = "I went to the market early in the morning with my mother and my \
                    younger sister, and we bought vegetables and some cloth for a new \
                    shirt before the sun got too hot to walk around";
        let out = segments(text, 4);
        assert!(out.len() > 1, "a {}-char clause was never cut", text.len());
        assert!(same_words(&out.join(" "), text));
    }

    /// Micro-segments are a click, not a phrase, so a short opener is merged
    /// into the sentence after it.
    #[test]
    fn merges_a_segment_too_short_to_speak() {
        assert_eq!(
            segments("Ok. I understand what you mean now.", 2),
            vec!["Ok. I understand what you mean now."]
        );
    }

    /// An ellipsis is a pause inside a thought, not two sentences.
    #[test]
    fn treats_an_ellipsis_as_one_sentence() {
        let out = segments("Well... that is a very low offer for this cloth.", 2);
        assert_eq!(out.len(), 1, "{out:?}");
    }

    /// An em dash is three bytes wide. Cutting one byte past it used to slice
    /// mid-character and panic, and a clause that long is exactly where the
    /// soft cap looks for a boundary.
    #[test]
    fn cuts_safely_around_a_multi_byte_clause_mark() {
        let text = "I walked all the way to the market before breakfast \u{2014} the one \
                    behind the bus stand where my aunt buys her vegetables every single \
                    morning \u{2014} and it was already completely full of people";
        let out = segments(text, 6);
        assert!(out.len() > 1, "{out:?}");
        assert!(same_words(&out.join(" "), text));
    }

    fn held(spoken: &str, live: bool) -> StreamedSpeech {
        StreamedSpeech {
            spoken: spoken.into(),
            audio: Some(SynthesizedAudio {
                audio: Some(AudioPayload {
                    mime_type: "audio/wav".into(),
                    base64: "AAAA".into(),
                }),
                first_audio_ms: Some(1.0),
                completion_ms: Some(2.0),
                words: Vec::new(),
                phonemes: Vec::new(),
                segments: 2,
            }),
            segments: 2,
            first_ready_ms: Some(1.0),
            live,
        }
    }

    /// `resolve` is the accuracy guarantee for a turn that could be
    /// regenerated: audio only survives if it says what the reply says.
    #[test]
    fn held_audio_is_only_reused_when_the_text_still_matches() {
        let (audio, played) = held("Take it for 250.", false).resolve("Take it for 250.");
        assert!(audio.is_some());
        // Held back, so the window has heard nothing and gets the recording.
        assert_eq!(played, 0);

        // Collapsed whitespace is not a change of words.
        assert!(held("Take it  for 250.", false)
            .resolve("Take it for 250.")
            .0
            .is_some());

        // The authored refusal replaced the reply: the held audio is wrong.
        assert!(held("Take it for 250.", false)
            .resolve("That is below what I paid for it.")
            .0
            .is_none());
    }

    /// Once a segment has been spoken there is nothing to take back, so live
    /// audio is always the audio for the turn.
    #[test]
    fn live_audio_is_never_discarded() {
        let (audio, played) = held("Hello there.", true).resolve("Something else entirely.");
        assert!(audio.is_some());
        assert_eq!(played, 2);
    }

    /// A stream that dies partway through must not report segments: the window
    /// would play half a reply and stop mid-thought. Reporting zero makes it
    /// drop what it has and play the complete recording instead.
    #[test]
    fn an_aborted_stream_reports_nothing_played() {
        // What the worker returns when Piper fails on a later sentence.
        let aborted = StreamedSpeech {
            spoken: String::new(),
            audio: None,
            segments: 1,
            first_ready_ms: Some(180.0),
            live: false,
        };
        let (audio, played) = aborted.resolve("Hello there. How was your day?");
        assert!(audio.is_none(), "aborted audio must not be reused");
        assert_eq!(played, 0, "the window must not think it has the whole reply");
    }

    /// The daemon's timings are only believed when they add up to its audio.
    #[test]
    fn a_daemon_alignment_is_kept_only_when_it_covers_the_audio() {
        let header = json!({ "ok": true, "alignment": [["^", 256], ["a", 512], ["$", 256]] });
        assert_eq!(
            daemon_alignment(&header, 1_024),
            vec![("^".to_string(), 256), ("a".to_string(), 512), ("$".to_string(), 256)]
        );
        assert!(daemon_alignment(&header, 1_025).is_empty(), "a sample short");
        assert!(daemon_alignment(&json!({ "alignment": [["a", -1]] }), 0).is_empty());
        assert!(daemon_alignment(&json!({ "alignment": [[3, 512]] }), 512).is_empty());
        assert!(daemon_alignment(&json!({ "ok": true }), 1_024).is_empty(), "an untimed voice");
    }

    #[test]
    fn a_wav_is_read_only_once_it_is_as_long_as_its_header_says() {
        let pcm: Vec<u8> = (0..400_i16).flat_map(i16::to_le_bytes).collect();
        let wav = raw_pcm_to_wav(&pcm, 22_050, 1);
        assert_eq!(wav_pcm(&wav), Ok(Some((pcm.clone(), 22_050))));
        for cut in [0, 11, 20, 43, 44, wav.len() - 1] {
            assert_eq!(wav_pcm(&wav[..cut]), Ok(None), "cut at {cut} bytes");
        }
        assert!(wav_pcm(b"RIFX\0\0\0\0WAVEfmt ").is_err());
        assert!(wav_pcm(&raw_pcm_to_wav(&pcm, 22_050, 2)).is_err(), "Piper's voices are mono");
    }

    /// `piper.exe --json-input`, as far as Ella can see it: a JSON line in,
    /// the WAV it names written relative to the working directory, and the
    /// name printed back. Printed here before the tail is written, which is
    /// how the real one can be caught, since it names the file before it
    /// closes it. Every sentence it says is the same `pcm`, and each start of
    /// the process adds a line to `starts`.
    #[cfg(unix)]
    pub(super) struct FakePiper {
        pub(super) piper: PathBuf,
        pub(super) voice: PathBuf,
        pcm: Vec<u8>,
        starts: PathBuf,
    }

    /// The standalone Piper writes its WAVs into the shared temp directory,
    /// named for the process and counted from 0 by each daemon. Two of these
    /// tests at once write the same `ella-piper-<pid>-0.wav`, and one sees
    /// the other's file in its check that nothing was left behind, so they
    /// take turns.
    #[cfg(unix)]
    pub(super) static ONE_PIPER_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[cfg(unix)]
    pub(super) fn fake_piper(root: &Path) -> FakePiper {
        use std::os::unix::fs::PermissionsExt;
        let pcm: Vec<u8> = (0..2_000_i16).flat_map(i16::to_le_bytes).collect();
        let sentence = root.join("sentence.wav");
        fs::write(&sentence, raw_pcm_to_wav(&pcm, 22_050, 1)).unwrap();
        let starts = root.join("starts");
        let piper = root.join("piper");
        fs::write(
            &piper,
            format!(
                "#!/bin/sh\n\
                 echo started >> '{starts}'\n\
                 while IFS= read -r line; do\n\
                 name=$(printf '%s' \"$line\" | sed -n 's/.*\"output_file\":\"\\([^\"]*\\)\".*/\\1/p')\n\
                 head -c 1000 '{sentence}' > \"$name\"\n\
                 echo \"$name\"\n\
                 sleep 0.05\n\
                 tail -c +1001 '{sentence}' >> \"$name\"\n\
                 done\n",
                starts = starts.display(),
                sentence = sentence.display(),
            ),
        )
        .unwrap();
        fs::set_permissions(&piper, fs::Permissions::from_mode(0o755)).unwrap();
        let voice = root.join("voice.onnx");
        fs::write(&voice, b"").unwrap();
        FakePiper { piper, voice, pcm, starts }
    }

    #[cfg(unix)]
    #[test]
    fn the_standalone_piper_stays_up_and_answers_each_line_with_its_own_wav() {
        let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let root = tempfile::tempdir().unwrap();
        let fake = fake_piper(root.path());
        let daemon = PiperDaemon::binary(fake.piper.clone(), fake.voice.clone());
        for text in ["Hello there.", "What did you eat today?"] {
            let speech = daemon.synthesize(text).unwrap();
            assert_eq!(speech.pcm, fake.pcm, "{text}");
            assert_eq!(speech.sample_rate, 22_050);
            assert!(speech.alignment.is_empty(), "the binary times no sounds");
        }
        assert_eq!(
            fs::read_to_string(&fake.starts).unwrap().lines().count(),
            1,
            "one process said both lines"
        );
        let prefix = format!("ella-piper-{}-", std::process::id());
        let left: Vec<_> = fs::read_dir(env::temp_dir())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
            .collect();
        assert!(left.is_empty(), "every WAV is removed once read: {left:?}");
    }

    #[derive(Default)]
    struct Heard(Mutex<Vec<SpeechSegment>>);

    impl SpeechSink for Heard {
        fn segment(&self, segment: SpeechSegment) {
            self.0.lock().unwrap().push(segment);
        }
    }

    const REPLY: &str = "That sounds fun. What did you eat there?";

    /// Held while it is written and checked, then released: every sentence
    /// ready by then goes at once, the rest as each is ready, all in order.
    #[cfg(unix)]
    #[test]
    fn a_held_reply_is_heard_whole_and_in_order_once_released() {
        let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        for wait_before_release in [Duration::from_millis(600), Duration::ZERO] {
            let root = tempfile::tempdir().unwrap();
            let fake = fake_piper(root.path());
            let mut pipeline =
                SpeechPipeline::start(PiperDaemon::binary(fake.piper, fake.voice), None, Instant::now());
            pipeline.push("That sounds fun. What did you ");
            pipeline.push("eat there?");
            pipeline.close();
            assert_eq!(pipeline.queued(), REPLY);
            thread::sleep(wait_before_release);

            let pending = PendingSpeech::matching(Some(pipeline), REPLY).expect("the words match");
            let heard = Arc::new(Heard::default());
            pending.release(heard.clone());
            let audio = pending.finish().expect("the whole reply, for the replay");
            assert_eq!(audio.segments, 2, "the window has all of it");
            assert_eq!(audio.words.len(), 8);
            let heard = heard.0.lock().unwrap();
            assert_eq!(
                heard.iter().map(|segment| (segment.index, segment.text.as_str())).collect::<Vec<_>>(),
                vec![(0, "That sounds fun."), (1, "What did you eat there?")],
                "released {wait_before_release:?} after the reply was written"
            );
        }
    }

    /// Never released, because nothing was listening: the window gets the
    /// recording, and is told nothing has played.
    #[cfg(unix)]
    #[test]
    fn a_reply_nobody_released_comes_back_as_one_recording() {
        let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let root = tempfile::tempdir().unwrap();
        let fake = fake_piper(root.path());
        let mut pipeline =
            SpeechPipeline::start(PiperDaemon::binary(fake.piper, fake.voice), None, Instant::now());
        pipeline.push(REPLY);
        pipeline.close();
        let audio = PendingSpeech::matching(Some(pipeline), REPLY).unwrap().finish().unwrap();
        assert_eq!(audio.segments, 0);
        assert!(audio.audio.is_some());
    }

    #[test]
    fn audio_synthesized_ahead_is_kept_only_for_the_words_it_read() {
        let missing = env::temp_dir().join("ella-no-such-piper").join("piper");
        let written = |text: &str| {
            let daemon = PiperDaemon::binary(missing.clone(), missing.with_file_name("voice.onnx"));
            let mut pipeline = SpeechPipeline::start(daemon, None, Instant::now());
            pipeline.push(text);
            pipeline.close();
            pipeline
        };
        assert!(
            PendingSpeech::matching(Some(written("Take it for 250.  Final offer!")), "Take it for 250. Final offer!")
                .is_some(),
            "collapsed whitespace is not a change of words"
        );
        assert!(
            PendingSpeech::matching(Some(written("Take it for 250.")), "That is below what I paid for it.").is_none(),
            "the authored refusal replaced the reply"
        );
        assert!(PendingSpeech::matching(None, REPLY).is_none());
        // Piper could not say it at all: the caller has to say it whole.
        let broken = PendingSpeech::matching(Some(written(REPLY)), REPLY).unwrap();
        broken.release(Arc::new(Heard::default()));
        assert!(broken.finish().is_none());
    }

    /// A Piper that takes a line and never answers must not hold the turn:
    /// the wait gives up, and nothing waits on that Piper again.
    #[cfg(unix)]
    #[test]
    fn a_standalone_piper_that_stops_answering_is_given_up_on_once() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let piper = root.path().join("piper");
        fs::write(&piper, "#!/bin/sh\nwhile IFS= read -r line; do :; done\n").unwrap();
        fs::set_permissions(&piper, fs::Permissions::from_mode(0o755)).unwrap();
        let daemon =
            PiperDaemon::binary_answering_within(piper, root.path().join("voice.onnx"), Duration::from_millis(300));

        let started = Instant::now();
        assert!(daemon.synthesize("Hello.").is_err());
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(300), "it did wait: {waited:?}");
        assert!(waited < Duration::from_millis(600), "and only once: {waited:?}");
        assert!(!daemon.usable());

        let started = Instant::now();
        assert!(daemon.synthesize("Hello again.").is_err());
        assert!(started.elapsed() < Duration::from_millis(50), "set aside, so nothing is asked");
    }

    #[test]
    fn a_piper_that_cannot_start_is_set_aside_for_the_session() {
        let missing = env::temp_dir().join("ella-no-such-piper").join("piper");
        let daemon = PiperDaemon::binary(missing.clone(), missing.with_file_name("voice.onnx"));
        assert!(daemon.synthesize("Hello.").is_err());
        assert!(!daemon.usable());
        assert!(daemon.synthesize("Hello.").is_err(), "and nothing starts it again");
    }

    /// Piper's own timings, through the real daemon and the sentence stream:
    ///
    ///     ELLA_PIPER_PYTHON=<python with piper-tts> ELLA_PIPER_VOICE=<voice.onnx> \
    ///     cargo test --lib live_piper -- --ignored
    #[test]
    #[ignore = "needs piper-tts and a Piper voice"]
    fn live_piper_times_every_sound_of_a_streamed_reply() {
        struct Recorder(Mutex<Vec<SpeechSegment>>);
        impl SpeechSink for Recorder {
            fn segment(&self, segment: SpeechSegment) {
                self.0.lock().unwrap().push(segment);
            }
        }
        let python = PathBuf::from(env::var("ELLA_PIPER_PYTHON").expect("ELLA_PIPER_PYTHON"));
        let voice = PathBuf::from(env::var("ELLA_PIPER_VOICE").expect("ELLA_PIPER_VOICE"));
        let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
        let mut pipeline = SpeechPipeline::start(
            PiperDaemon::script(python, voice),
            Some(recorder.clone() as Arc<dyn SpeechSink>),
            Instant::now(),
        );
        pipeline.push("Hello there, my friend! What did you eat for breakfast today?");
        let reply = pipeline.finish().audio.expect("the reply was synthesized");
        let segments = recorder.0.lock().unwrap();
        assert_eq!(segments.len(), 2);
        let mut offset_ms = 0.0;
        for segment in segments.iter() {
            let wav = STANDARD.decode(&segment.audio.base64).unwrap();
            let clip_ms = (wav.len() - 44) as f64 / 2.0 * 1_000.0 / 22_050.0;
            let phonemes = &segment.phonemes;
            assert_eq!(phonemes.first().map(|p| p.phoneme.as_str()), Some("^"));
            assert_eq!(phonemes.last().map(|p| p.phoneme.as_str()), Some("$"));
            assert_eq!(phonemes[0].start_ms, 0.0);
            assert!((phonemes.last().unwrap().end_ms - clip_ms).abs() <= 0.05, "{clip_ms}");
            for pair in phonemes.windows(2) {
                assert_eq!(pair[0].end_ms, pair[1].start_ms, "{pair:?}");
            }
            offset_ms += clip_ms;
        }
        let per_segment: usize = segments.iter().map(|segment| segment.phonemes.len()).sum();
        assert_eq!(reply.phonemes.len(), per_segment);
        assert!((reply.phonemes.last().unwrap().end_ms - offset_ms).abs() <= 0.1);
    }
}

#[cfg(test)]
mod curriculum_prompt_tests {
    use super::*;
    use crate::domain::Focus;

    fn skills() -> Vec<Scorable> {
        ["A1:U1-VOC-01", "A1:U1-GRA-01", "A1:U1-FLU-01"]
            .iter()
            .map(|key| Scorable {
                key: (*key).into(),
                text: crate::curriculum::skill_at(key).unwrap().2.text.clone(),
            })
            .collect()
    }

    #[test]
    fn a_talk_is_pitched_at_the_learners_level_and_keeps_its_aim_from_the_model() {
        let plain = ella_system_prompt("Asha", "street-food", "Street food stories", &Pitch::at("B1"));
        assert!(plain.contains("practising English at about B1 level"));

        let aimed = ella_system_prompt(
            "Asha",
            "street-food",
            "Street food stories",
            &Pitch {
                level: "A1".into(),
                focus: Some(Focus {
                    step_title: "Talking about the past".into(),
                    step_focus: "Starting to use past tense to share what happened.".into(),
                    skill: "I can use past simple with regular verbs — I walked, I watched, I played.".into(),
                    label: "Regular past".into(),
                }),
            },
        );
        assert!(aimed.contains("practising English at about A1 level"));
        // A 3B model told the skill asks about it instead of the topic.
        for told in ["Talking about the past", "past simple", "I walked", "quietly aims"] {
            assert!(!aimed.contains(told), "the prompt names {told:?}");
        }
        assert!(aimed.contains("In this conversation you are also yourself, sitting with them over a cup of chai"));
    }

    #[test]
    fn a_chore_character_pitches_its_words_at_the_learners_level_too() {
        let chore = crate::domain::find_chore("market-cloth-price").unwrap();
        let context = ChoreContext {
            chore_id: chore.id.clone(),
            level: "B2".into(),
            character: crate::domain::find_character(&chore.character_id).unwrap(),
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger: None,
        };
        assert!(chore_system_prompt("Asha", &context).contains("at about B2 level"));
    }

    #[test]
    fn the_placement_chat_climbs_rungs_and_never_feels_like_a_test() {
        let prompt = placement_system_prompt("Asha", Some(12), false);
        assert!(prompt.contains("meeting Asha, a new learner in India"));
        assert!(prompt.contains("They are 12 years old"));
        assert!(prompt.contains("never a test"));
        for rung in ["First, themselves", "Then the past", "Then an opinion and why", "something longer or imagined"] {
            assert!(prompt.contains(rung), "{rung}");
        }
        assert!(prompt.contains("Never correct them"));
        assert!(!placement_system_prompt("Asha", None, false).contains("years old"));
        assert_eq!(placement_opening_line("Asha"), "So Asha, tell me about your day so far!");
    }

    #[test]
    fn the_level_check_catches_up_with_a_learner_ella_knows_and_climbs_the_same_rungs() {
        let first = placement_system_prompt("Asha", Some(12), false);
        let check = placement_system_prompt("Asha", Some(12), true);
        assert!(check.contains("catching up with Asha, a returning learner in India"));
        assert!(check.contains("You already know each other."));
        assert!(check.contains("They are 12 years old") && check.contains("never a test"));
        assert!(!check.contains("for the first time") && !check.contains("This first chat"));
        // Everything after who they are is the same chat.
        let rules = |prompt: &str| prompt.split_once("\n\n").unwrap().1.to_owned();
        assert_eq!(rules(&check), rules(&first));
    }

    #[test]
    fn the_placement_check_is_read_off_json_and_a_missing_confidence_is_low() {
        let read = |text: &str| json_object_in(text).as_ref().and_then(read_readiness);
        assert_eq!(
            read(r#"{"ready": true, "confidence": "High"}"#),
            Some(Readiness { ready: true, confidence: Confidence::High })
        );
        assert_eq!(
            read("```json\n{\"ready\": false}\n```"),
            Some(Readiness { ready: false, confidence: Confidence::Low })
        );
        assert_eq!(read(r#"{"ready": "yes"}"#), None, "only a real boolean counts");
        assert_eq!(read("I think so."), None);
    }

    #[test]
    fn a_placement_reads_only_a_level_the_curriculum_has() {
        let read = |text: &str| json_object_in(text).as_ref().and_then(read_placement);
        assert_eq!(
            read(r#"{"level": "b1", "closing": "\"Wonderful talking with you, Asha!\""}"#),
            Some(PlacementReading { level: "B1".into(), closing: Some("Wonderful talking with you, Asha!".into()) })
        );
        assert_eq!(read(r#"{"level": "C2", "closing": "Bye"}"#), None, "C2 is not a level here");
        assert_eq!(
            read(r#"{"level": "A0", "closing": ""}"#),
            Some(PlacementReading { level: "A0".into(), closing: None }),
            "an empty closing falls back to the app's own"
        );
    }

    #[test]
    fn a_skill_counts_only_with_a_quote_the_learner_really_said() {
        let skills = skills();
        let learner = [
            "My sister is tall and she looks very happy today.",
            "She is running to the bus stop because she is late.",
        ];
        let read = |text: &str| {
            json_object_in(text)
                .as_ref()
                .and_then(|value| read_scores(value, &skills, &learner))
        };
        let scores = read(
            r#"{"shown":[
                {"skill":1,"quote":"she looks very happy today","sure":0.8},
                {"skill":2,"quote":"She is running to the bus stop!","sure":0.9},
                {"skill":3,"quote":"I described the whole park in detail","sure":0.9}
            ]}"#,
        )
        .unwrap();
        assert_eq!(scores.len(), 2, "a quote nobody said credits nothing: {scores:?}");
        assert_eq!(scores["A1:U1-VOC-01"], 0.8);
        assert_eq!(scores["A1:U1-GRA-01"], 0.9, "punctuation and case aside");
        assert_eq!(read(r#"{"shown":[]}"#).unwrap().len(), 0, "nothing shown is an answer too");
        assert!(read(r#"{"skills":{"1":0.8}}"#).is_none(), "no list of claims, nothing read");
    }

    #[test]
    fn one_stretch_of_speech_credits_one_skill_and_a_bad_claim_is_dropped_on_its_own() {
        let skills = skills();
        let learner = [
            "When I was a child I used to play cricket every evening with my cousins.",
            "My sister is tall and she is running to school now.",
        ];
        let read = |text: &str| {
            json_object_in(text)
                .as_ref()
                .and_then(|value| read_scores(value, &skills, &learner))
                .unwrap()
        };
        let scores = read(
            r#"{"shown":[
                {"skill":3,"quote":"I used to play cricket every evening","sure":0.9},
                {"skill":1,"quote":"I used to play cricket every evening","sure":0.9},
                {"skill":2,"quote":"used to play cricket every evening with my cousins","sure":0.9},
                {"skill":2,"quote":"with my cousins","sure":1.4}
            ]}"#,
        );
        assert_eq!(scores.keys().collect::<Vec<_>>(), ["A1:U1-FLU-01"], "overlapping quotes count once: {scores:?}");

        // Two skills shown in different parts of one answer both count.
        let scores = read(
            r#"{"shown":[
                {"skill":1,"quote":"my sister is tall","sure":0.8},
                {"skill":2,"quote":"she is running to school","sure":0.9}
            ]}"#,
        );
        assert_eq!(scores.len(), 2, "{scores:?}");
    }

    #[test]
    fn a_quote_may_change_one_word_at_its_edge_but_not_become_a_paraphrase() {
        let line = comparable("The stall belongs to an old man who has been selling it for twenty years.");
        let said = vec![line.split(' ').collect::<Vec<_>>()];
        let found = |quote: &str| find_quote(&comparable(quote), &said);
        assert_eq!(found("he has been selling it for twenty years"), Some(Span { line: 0, start: 8, end: 15 }));
        assert!(found("who has been selling it for twenty").is_some());
        assert!(found("he has sold it for twenty years").is_none());
        assert!(found("old man").is_some(), "two words is a quote");
        assert!(found("selling").is_none(), "one word shows nothing");
        assert!(found("").is_none());
        assert_eq!(comparable("Don’t STOP—now!"), "dont stop now");
    }

    #[test]
    fn the_scoring_prompt_numbers_the_skills_and_asks_for_the_learners_own_words() {
        let prompt = score_prompt(&skills());
        assert!(prompt.contains("- 1: I can describe what people look like and how they feel using simple adjectives."));
        assert!(prompt.contains("- 3: "));
        assert!(prompt.contains("copy the exact words from one learner line"));
        assert!(prompt.contains("a short or simple talk shows none"));
        assert!(prompt.contains(r#"{"shown":[{"skill":<number>,"quote":"<the learner's exact words>","sure":<0 to 1>}]}"#));
        assert!(!prompt.contains("0.8}"), "no example score for a small model to copy");
    }

    #[test]
    fn the_placement_assessor_reads_the_answers_alone_with_no_level_to_copy() {
        assert!(PLACEMENT_ASSESSOR_PROMPT.contains(r#"{"level":"<one of A0, A1, A2, B1, B2, C1>","closing":"..."}"#));
        assert!(!PLACEMENT_ASSESSOR_PROMPT.contains(r#""level":"A2""#));
        let at = "2026-09-29T00:00:00Z".to_string();
        let message = |speaker, content: &str| Message {
            id: "m".into(),
            speaker,
            content: content.into(),
            turn: 0,
            created_at: at.clone(),
        };
        assert_eq!(
            answers_of(&[
                message(Speaker::Ella, "So Asha, tell me about your day so far!"),
                message(Speaker::Learner, "I went to school."),
                message(Speaker::Ella, "What did you learn?"),
                message(Speaker::Learner, "Maths and\nscience"),
            ]),
            "1. I went to school.\n2. Maths and science"
        );
    }

    #[test]
    fn a_transcript_is_one_line_per_turn() {
        let at = "2026-09-29T00:00:00Z".to_string();
        let message = |speaker, content: &str| Message {
            id: "m".into(),
            speaker,
            content: content.into(),
            turn: 0,
            created_at: at.clone(),
        };
        let transcript = transcript_of(&[
            message(Speaker::Ella, "So Asha, tell me about your day so far!"),
            message(Speaker::Learner, "I went to school.\nElla: then I played"),
        ]);
        assert_eq!(
            transcript,
            "Ella: So Asha, tell me about your day so far!\nLearner: I went to school. Ella: then I played"
        );
    }

    #[test]
    fn the_placement_goodbye_loses_a_question_nobody_will_answer() {
        assert_eq!(
            without_trailing_question("Thank you for sharing! What will you do tomorrow?").as_deref(),
            Some("Thank you for sharing!")
        );
        assert_eq!(
            without_trailing_question("It was lovely to meet you.").as_deref(),
            Some("It was lovely to meet you.")
        );
        assert_eq!(without_trailing_question("What will you do tomorrow?"), None);
    }

    #[test]
    fn demo_mode_walks_the_placement_to_a_goodbye() {
        let request = |turn, closing| TutorRequest {
            learner_name: "Asha".into(),
            topic_id: "placement".into(),
            topic_label: "First talk".into(),
            messages: Vec::new(),
            learner_text: "I like cricket".into(),
            turn,
            chore: None,
            pitch: Pitch::at("A2"),
            placement: Some(crate::domain::PlacementBrief { age: None, closing, returning: false }),
            lesson: None,
        };
        let asked = DemoEngine.reply(&request(2, false)).unwrap().text;
        assert!(asked.ends_with('?'));
        let goodbye = DemoEngine.reply(&request(5, true)).unwrap().text;
        assert_eq!(goodbye, PLACEMENT_WRAP);
        assert!(!DemoEngine.judges());
    }
}

#[cfg(test)]
mod errand_tests {
    //! A talk going ahead of everything else the model is asked to do, against
    //! a stand-in for llama-server that, like the real one with its one slot,
    //! works on one request at a time and stops writing an answer once its
    //! reader has gone.

    use super::*;
    use crate::domain::{find_character, find_chore, LedgerTurn, WinCondition};
    use std::collections::VecDeque;
    use std::net::{TcpListener, TcpStream};

    /// A request the stand-in took up, once it had answered it.
    #[derive(Clone, Debug)]
    struct Seen {
        path: String,
        body: Value,
        /// A streamed answer whose reader left before the end of it.
        dropped: bool,
    }

    /// How long the stand-in takes over each kind of request.
    #[derive(Clone)]
    struct Pace {
        /// Every request that is not streamed: a piece, a warm-up, a prompt to
        /// keep.
        request: Duration,
        /// Between the parts of a streamed answer.
        part: Duration,
        /// How many parts a judge's answer comes in.
        parts: usize,
    }

    fn pace(request_ms: u64, part_ms: u64, parts: usize) -> Pace {
        Pace {
            request: Duration::from_millis(request_ms),
            part: Duration::from_millis(part_ms),
            parts,
        }
    }

    const JUDGED: &str = r#"{"level": "B1", "closing": "Good job, Asha!"}"#;
    const REPLY: &str = "That sounds lovely. Which dish did you like best there?";
    const SCHOOL: [&str; 3] = [
        "My school is very big and it have a big playground",
        "We play football there because it is fun",
        "Our teacher is very kind and she helps everyone",
    ];
    const CORRECTED: &str = r#"{"lines": ["My school is very big and it has a big playground", "We play football there because it is fun", "Our teacher is very kind and she helps everyone"]}"#;

    struct FakeLlama {
        url: String,
        seen: Arc<Mutex<Vec<Seen>>>,
        /// Whether the stand-in for the cloud's proxy, served beside it under
        /// `/ella-desktop/`, refuses every chat as over the day's cap.
        cloud_refuses: Arc<AtomicBool>,
        /// How long the stand-in's proxy is silent before it answers a chat.
        cloud_quiet_ms: Arc<AtomicU64>,
        slots: tempfile::TempDir,
        _model: tempfile::NamedTempFile,
    }

    struct Served {
        pace: Pace,
        seen: Arc<Mutex<Vec<Seen>>>,
        cloud_refuses: Arc<AtomicBool>,
        cloud_quiet_ms: Arc<AtomicU64>,
        /// Held while a request is worked on: one at a time.
        slot: Mutex<()>,
        slot_dir: PathBuf,
        model: String,
        /// Replies to hand out in order, one per talk turn asked for, before
        /// falling back to `REPLY`.
        replies: Mutex<VecDeque<String>>,
    }

    impl FakeLlama {
        fn start(pace: Pace) -> Self {
            Self::scripted(pace, &[])
        }

        /// A stand-in that writes these replies, in order, to the talk turns
        /// it is asked for.
        fn scripted(pace: Pace, replies: &[&str]) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let slots = tempfile::tempdir().unwrap();
            let model = tempfile::NamedTempFile::new().unwrap();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let cloud_refuses = Arc::new(AtomicBool::new(false));
            let cloud_quiet_ms = Arc::new(AtomicU64::new(0));
            let served = Arc::new(Served {
                pace,
                seen: Arc::clone(&seen),
                cloud_refuses: Arc::clone(&cloud_refuses),
                cloud_quiet_ms: Arc::clone(&cloud_quiet_ms),
                slot: Mutex::new(()),
                slot_dir: slots.path().to_path_buf(),
                model: model.path().display().to_string(),
                replies: Mutex::new(replies.iter().map(|reply| (*reply).to_owned()).collect()),
            });
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let served = Arc::clone(&served);
                    thread::spawn(move || {
                        let _ = served.serve(stream);
                    });
                }
            });
            Self {
                url: format!("http://127.0.0.1:{port}/v1"),
                seen,
                cloud_refuses,
                cloud_quiet_ms,
                slots,
                _model: model,
            }
        }

        fn seen(&self) -> Vec<Seen> {
            self.seen.lock().unwrap().clone()
        }

        fn completions(&self) -> Vec<Seen> {
            self.seen()
                .into_iter()
                .filter(|seen| seen.path == "/v1/chat/completions")
                .collect()
        }

        fn kept(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(self.slots.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.ends_with(".bin"))
                .collect();
            names.sort();
            names
        }

        fn engine(&self, quiet: Duration) -> LocalEngine {
            LocalEngine {
                client: Client::builder().timeout(Duration::from_secs(20)).build().unwrap(),
                llm_base_url: self.url.clone(),
                llm_slot: 0,
                stt: SttRouter::new(
                    Box::new(CanaryStt::new(self.slots.path().join("no-canary.gguf"), 1, false)),
                    None,
                ),
                piper_binary: PathBuf::from("no-piper"),
                piper_voice: PathBuf::from("no-voice.onnx"),
                piper_daemon: None,
                _llama: None,
                llama_error: None,
                slots: Some(Arc::new(SlotStore::new(self.slots.path().to_path_buf()))),
                warm_ups: Arc::default(),
                queue: Arc::new(ModelQueue::new(quiet)),
                cloud: None,
                hedge_after: HEDGE_AFTER,
                reply_first_word: cloud_llm::REPLY_FIRST_WORD,
                lessons: Arc::default(),
                early_speech: false,
            }
        }

        /// The engine, with the stand-in's proxy as its cloud, once it is up.
        fn engine_with_cloud(&self, quiet: Duration) -> LocalEngine {
            let mut engine = self.engine(quiet);
            let proxy = format!("{}/ella-desktop", self.url.trim_end_matches("/v1"));
            let cloud = Arc::new(CloudLlm::new(proxy, None));
            eventually("the cloud is up", || cloud.usable());
            engine.cloud = Some(cloud);
            engine
        }

        /// What the stand-in's proxy was asked to chat about.
        fn cloud_chats(&self) -> Vec<Seen> {
            self.seen()
                .into_iter()
                .filter(|seen| seen.path == "/ella-desktop/v1/chat")
                .collect()
        }
    }

    impl Served {
        fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
            let (path, body) = read_request(&mut stream)?;
            // The cloud's proxy answers many requests at once, so it takes no
            // turn at the one slot.
            if let Some(route) = path.strip_prefix("/ella-desktop/") {
                let answered = match route {
                    "healthz" => respond(&mut stream, "200 OK", &json!({"ok": true, "chat": true})),
                    "v1/installs" => respond(&mut stream, "201 Created", &json!({"token": "ab".repeat(32)})),
                    _ if self.cloud_refuses.load(Ordering::Relaxed) => respond(
                        &mut stream,
                        "503 Service Unavailable",
                        &json!({"error": "cap", "message": "today's spend has reached the cap"}),
                    ),
                    _ => {
                        thread::sleep(Duration::from_millis(self.cloud_quiet_ms.load(Ordering::Relaxed)));
                        let judged = body.get("response_format").is_some();
                        let instructions = body["messages"][0]["content"].as_str().unwrap_or_default();
                        let text = match () {
                            _ if instructions == CORRECTION_PROMPT => CORRECTED,
                            _ if instructions.starts_with("You check a spoken-English practice talk") => {
                                r#"{"shown": []}"#
                            }
                            _ if judged => JUDGED,
                            _ => REPLY,
                        };
                        stream_parts(&mut stream, text, 3, Duration::ZERO)
                    }
                };
                self.seen.lock().unwrap().push(Seen { path, body, dropped: false });
                return answered;
            }
            if path == "/props" {
                return respond(
                    &mut stream,
                    "200 OK",
                    &json!({
                        "model_path": self.model,
                        "build_info": "test",
                        "default_generation_settings": {"n_ctx": 4096},
                    }),
                );
            }
            let _slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let mut dropped = false;
            let answered = if let Some(action) = path.strip_prefix("/slots/0?action=") {
                let file = self.slot_dir.join(body["filename"].as_str().unwrap_or_default());
                match action {
                    "save" => {
                        fs::write(&file, b"slot")?;
                        respond(&mut stream, "200 OK", &json!({"n_saved": 42}))
                    }
                    _ if file.is_file() => respond(&mut stream, "200 OK", &json!({"n_restored": 42})),
                    _ => respond(&mut stream, "400 Bad Request", &json!({"error": {"message": "no such slot"}})),
                }
            } else if body["stream"] == true {
                let judged = body.get("response_format").is_some();
                let instructions = body["messages"][0]["content"].as_str().unwrap_or_default();
                let scripted = (!judged).then(|| self.replies.lock().unwrap().pop_front()).flatten();
                let (text, parts) = match &scripted {
                    _ if instructions == CORRECTION_PROMPT => (CORRECTED, self.pace.parts),
                    _ if instructions.starts_with("You check a spoken-English practice talk") => {
                        (r#"{"shown": []}"#, self.pace.parts)
                    }
                    _ if judged => (JUDGED, self.pace.parts),
                    Some(reply) => (reply.as_str(), 4),
                    None => (REPLY, 4),
                };
                let streamed = stream_parts(&mut stream, text, parts, self.pace.part);
                dropped = streamed.is_err();
                streamed
            } else {
                thread::sleep(self.pace.request);
                respond(
                    &mut stream,
                    "200 OK",
                    &json!({
                        "choices": [{"message": {"content": "x"}}],
                        "timings": {"prompt_n": 10},
                        "usage": {"prompt_tokens": 100},
                    }),
                )
            };
            self.seen.lock().unwrap().push(Seen { path, body, dropped });
            answered
        }
    }

    fn read_request(stream: &mut TcpStream) -> std::io::Result<(String, Value)> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let path = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
        let mut length = 0;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header)?;
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        Ok((path, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    fn respond(stream: &mut TcpStream, status: &str, body: &Value) -> std::io::Result<()> {
        let body = body.to_string();
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )?;
        stream.flush()
    }

    fn stream_parts(stream: &mut TcpStream, text: &str, parts: usize, pause: Duration) -> std::io::Result<()> {
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n")?;
        let characters: Vec<char> = text.chars().collect();
        for part in characters.chunks(characters.len().div_ceil(parts.max(1))) {
            thread::sleep(pause);
            let delta: String = part.iter().collect();
            write!(stream, "data: {}\n\n", json!({"choices": [{"delta": {"content": delta}}]}))?;
            stream.flush()?;
        }
        write!(
            stream,
            "data: {}\n\ndata: [DONE]\n\n",
            json!({
                "choices": [{"delta": {}}],
                "timings": {"prompt_n": 7, "prompt_ms": 70.4, "predicted_n": 12, "predicted_ms": 240.6},
                "usage": {"prompt_tokens": 100}
            })
        )?;
        stream.flush()
    }

    /// A request's messages as one text, role by role, so the start of a
    /// prompt reads as the start of this.
    fn prompt_text(body: &Value) -> String {
        body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|message| format!("{}:{}", message["role"].as_str().unwrap(), message["content"].as_str().unwrap()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn said(speaker: Speaker, content: &str, turn: u32) -> Message {
        Message {
            id: format!("{speaker:?}-{turn}"),
            speaker,
            content: content.into(),
            turn,
            created_at: "2026-10-01T12:00:00Z".into(),
        }
    }

    fn placement_chat() -> Vec<Message> {
        let answers = [
            "My day was quite busy. I went to college in the morning and after that I helped my father in his shop until the evening.",
            "I live with my parents and my younger brother in Nagpur. My brother is twelve and he is crazy about cricket, he plays every evening.",
            "Last weekend we visited my aunt in Pune. We took the train, and in the evening we walked by the river and ate pani puri together.",
            "I think online classes are useful, but I prefer the classroom, because I can ask questions and discuss things with my friends.",
            "If I could change one thing in my city, I would build more libraries, because many students have no quiet place to study at home.",
            "My favourite place is my grandmother's village. There are mango trees everywhere, and in summer the whole house smells of mangoes.",
        ];
        let mut messages = vec![said(Speaker::Ella, "So Asha, tell me about your day so far!", 0)];
        for (index, answer) in answers.iter().enumerate() {
            let turn = index as u32 + 1;
            messages.push(said(Speaker::Learner, answer, turn));
            messages.push(said(Speaker::Ella, "That sounds lovely. What else do you enjoy?", turn));
        }
        messages
    }

    fn first_answer(topic: &Topic) -> TutorRequest {
        TutorRequest {
            learner_name: "Asha".into(),
            topic_id: topic.id.clone(),
            topic_label: topic.label.clone(),
            messages: vec![said(Speaker::Ella, &opening_for(&topic.id, "Asha"), 0)],
            learner_text: "I ate vada pav near the station yesterday.".into(),
            turn: 1,
            chore: None,
            pitch: Pitch::at("A2"),
            placement: None,
            lesson: None,
        }
    }

    fn chore() -> ChoreContext {
        let chore = find_chore("market-cloth-price").unwrap();
        ChoreContext {
            chore_id: chore.id.clone(),
            level: "A2".into(),
            character: find_character(&chore.character_id).unwrap(),
            setting: chore.setting.clone(),
            learner_goal: chore.learner_goal.clone(),
            character_brief: chore.character_brief.clone(),
            max_turns: chore.max_turns,
            ledger: match &chore.win {
                WinCondition::Ledger(spec) => Some(LedgerTurn {
                    spec: spec.clone(),
                    current: spec.opening,
                    agreed: false,
                }),
                WinCondition::Rubric { .. } => None,
            },
        }
    }

    fn eventually(what: &str, done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "never: {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// How many talk turns the stand-in was asked to write.
    fn talk_turns(fake: &FakeLlama) -> usize {
        fake.completions()
            .iter()
            .filter(|seen| seen.body["stream"] == true && seen.body.get("response_format").is_none())
            .count()
    }

    /// The first turn of a street-food talk, whose opening asked where.
    fn after_where(answer: &str) -> TutorRequest {
        TutorRequest {
            learner_name: "Souvik".into(),
            topic_id: "street-food".into(),
            topic_label: "Street food stories".into(),
            messages: vec![said(
                Speaker::Ella,
                "Hi Souvik! Tell me about the tastiest thing you ate this week. Where did you find it?",
                0,
            )],
            learner_text: answer.into(),
            turn: 1,
            chore: None,
            pitch: Pitch::at("B2"),
            placement: None,
            lesson: None,
        }
    }

    /// The deposit talk on the Windows test laptop, with the landlord's figure
    /// at `current` and his lines so far.
    fn deposit_turn(current: i32, said: &[&str], answer: &str) -> TutorRequest {
        let chore = find_chore("deposit-refund").unwrap();
        let mut messages = vec![said_line(
            "Oh, it is you. I am rather busy this morning. What did you want to talk about?",
            0,
        )];
        for (index, line) in said.iter().enumerate() {
            messages.push(said_line(line, index as u32 + 1));
        }
        TutorRequest {
            learner_name: "Souvik".into(),
            topic_id: chore.id.clone(),
            topic_label: chore.title.clone(),
            messages,
            learner_text: answer.into(),
            turn: said.len() as u32 + 1,
            chore: Some(ChoreContext {
                chore_id: chore.id.clone(),
                level: "B2".into(),
                character: find_character(&chore.character_id).unwrap(),
                setting: chore.setting.clone(),
                learner_goal: chore.learner_goal.clone(),
                character_brief: chore.character_brief.clone(),
                max_turns: chore.max_turns,
                ledger: match &chore.win {
                    WinCondition::Ledger(spec) => Some(LedgerTurn { spec: spec.clone(), current, agreed: false }),
                    WinCondition::Rubric { .. } => None,
                },
            }),
            pitch: Pitch::at("B2"),
            placement: None,
            lesson: None,
        }
    }

    fn said_line(content: &str, turn: u32) -> Message {
        said(Speaker::Ella, content, turn)
    }

    #[test]
    fn a_yes_to_the_landlords_figure_is_the_deal_even_when_he_names_another() {
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &["Understood. I will return Rs 1000 now. I had a bit more time to think."],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine
            .reply(&deposit_turn(
                500,
                &["That is a lot. I will only return what I owe. I can only offer Rs 500 now."],
                "Okay, so be it, return the RuPaid is five hundred to me.",
            ))
            .unwrap();
        assert_eq!(reply.signal, Some(TurnSignal::Deal));
        assert_eq!(reply.named_figure, None, "the figure stays at the Rs 500 they said yes to");
        assert_eq!(reply.text, "Fine. I will return that much to you this week.");
    }

    #[test]
    fn a_yes_he_agrees_to_in_words_is_the_deal_without_the_token() {
        let fake = FakeLlama::scripted(pace(5, 5, 4), &["Understood. I will return Rs 1000 now."]);
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine
            .reply(&deposit_turn(1000, &["Understood. I will return Rs 1000 now. I had a bit more time to think."], "Okay, return one thousand."))
            .unwrap();
        assert_eq!(reply.signal, Some(TurnSignal::Deal));
        assert_eq!(
            reply.text, "Understood. I will return Rs 1000 now.",
            "agreeing may say the figure again"
        );
    }

    #[test]
    fn what_the_landlord_already_said_is_dropped_from_his_reply_bar_his_figure() {
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &["That is a lot. I will only return what I owe. I can only offer Rs 500 now."],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine
            .reply(&deposit_turn(
                500,
                &["I will only return what I owe. I have had to spend some on cleaning and painting. I can only offer Rs 500 now."],
                "No, I would require at least three thousand five hundred.",
            ))
            .unwrap();
        assert_eq!(reply.text, "That is a lot. I can only offer Rs 500 now.");
        assert_eq!(reply.signal, None);
    }

    #[test]
    fn a_rewrite_that_asks_again_loses_the_repeat_instead_of_being_written_a_third_time() {
        // The first turn of the street-food talk on the Windows laptop.
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &[
                "Oh, yummy! Where did you find it?",
                "Oh, yummy! I bet it was crispy and tasty. Where did you find it? What kind of food does this place serve?",
            ],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine.reply(&after_where("I had the crispy corn in Barbecue Nation.")).unwrap();
        assert_eq!(
            reply.text,
            "Oh, yummy! I bet it was crispy and tasty. What kind of food does this place serve?"
        );
        assert!(reply.regenerated);
        assert_eq!(talk_turns(&fake), 2, "written twice, never three times");
        let requests = fake.completions();
        let rewrite = requests.last().expect("the retry request");
        assert_eq!(rewrite.body["max_tokens"], TALK_BUDGET.local);
        assert!(
            prompt_text(&rewrite.body).contains("at most 25 words"),
            "the retry prompt asks for a concise response"
        );
    }

    #[test]
    fn a_repeat_ahead_of_a_new_question_is_dropped_without_writing_the_reply_again() {
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &["Crispy corn sounds great! Where did you find it? What made it so special?"],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine.reply(&after_where("I had the crispy corn in Barbecue Nation.")).unwrap();
        assert_eq!(reply.text, "Crispy corn sounds great! What made it so special?");
        assert!(!reply.regenerated);
        assert_eq!(talk_turns(&fake), 1);
    }

    /// The turn event written for `reply`, asked inside a turn's trace as the
    /// app asks it.
    fn traced(reply: impl FnOnce()) -> Value {
        let trace = crate::telemetry::LatencyTrace::new("text");
        reply();
        trace.finish("ok", None);
        crate::telemetry::written().pop().expect("the turn's event")
    }

    #[test]
    fn a_reply_says_what_the_server_read_and_wrote_and_how_its_talk_was_warmed_up() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        let topic = crate::domain::topics()[0].clone();
        engine.opening(&topic, "Asha", &Pitch::at("A2")).unwrap();

        let first = traced(|| {
            engine.reply(&first_answer(&topic)).unwrap();
        });
        let run = &first["llm_runs"][0];
        assert_eq!(run["why"], "reply");
        assert_eq!((&run["prompt_tokens"], &run["prompt_evaluated"]), (&100.into(), &7.into()));
        assert_eq!((&run["prompt_ms"], &run["gen_tokens"], &run["gen_ms"]), (&70.into(), &12.into(), &241.into()));
        assert!(run.get("errand").is_none(), "nothing else had the model");
        let warm_up = &first["warm_up"];
        assert!(warm_up["evaluated_tokens"].as_u64().unwrap() > 0, "{warm_up}");
        assert!(warm_up.get("restored_tokens").is_none(), "a first open has nothing kept to restore");
        assert!(warm_up["began_ms_before"].as_u64().unwrap() >= warm_up["ms"].as_u64().unwrap());
        assert_eq!(first["notes"], json!(["no_audio_ahead"]), "this stand-in has no resident Piper");

        let second = traced(|| {
            engine.reply(&first_answer(&topic)).unwrap();
        });
        assert!(second.get("warm_up").is_none(), "only the first reply after it reports the warm-up");
    }

    #[test]
    fn a_rewrite_is_a_second_run_and_the_notes_say_why() {
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &[
                "Oh, yummy! Where did you find it?",
                "Oh, yummy! I bet it was crispy and tasty. Where did you find it? What kind of food does this place serve?",
            ],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let event = traced(|| {
            engine.reply(&after_where("I had the crispy corn in Barbecue Nation.")).unwrap();
        });
        let whys: Vec<&str> = event["llm_runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["why"].as_str().unwrap())
            .collect();
        assert_eq!(whys, ["reply", "rewrite"]);
        assert_eq!(
            event["notes"],
            json!([
                "no_audio_ahead",
                "repeated_question",
                "rewrite_repeat_dropped",
                "rewrite_used"
            ])
        );
    }

    #[test]
    fn an_empty_rewrite_falls_back_to_the_first_attempt() {
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &["Where did you find it?", "Where did you find it?"],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let event = traced(|| {
            let reply = engine
                .reply(&after_where("I had the crispy corn in Barbecue Nation."))
                .unwrap();
            assert_eq!(reply.text, "Where did you find it?");
        });
        assert_eq!(
            event["notes"],
            json!([
                "no_audio_ahead",
                "repeated_question",
                "rewrite_repeat_dropped",
                "rewrite_empty"
            ])
        );
    }

    #[test]
    fn a_reply_that_asks_nothing_again_is_said_as_it_was_written() {
        let fake = FakeLlama::scripted(pace(5, 5, 4), &["Barbecue Nation, nice! What made the crispy corn so special?"]);
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine.reply(&after_where("I had the crispy corn in Barbecue Nation.")).unwrap();
        assert_eq!(reply.text, "Barbecue Nation, nice! What made the crispy corn so special?");
        assert_eq!(talk_turns(&fake), 1);
    }

    #[test]
    fn a_finished_talk_is_read_a_piece_at_a_time_and_its_answer_streamed() {
        let fake = FakeLlama::start(pace(5, 5, 6));
        let engine = fake.engine(Duration::from_secs(60));
        let reading = engine.place("Asha", &placement_chat()).unwrap().unwrap();
        assert_eq!(reading.level, "B1");

        let asked = fake.completions();
        let (answer, pieces) = asked.split_last().unwrap();
        assert!(pieces.len() >= 3, "read in {} pieces", pieces.len());
        assert_eq!(answer.body["stream"], true, "the answer is streamed");
        assert!(answer.body.get("response_format").is_some());
        let whole = prompt_text(&answer.body);
        let mut read_so_far = 0;
        for piece in pieces {
            assert_eq!(piece.body["max_tokens"], 1, "a piece only reads");
            let text = prompt_text(&piece.body);
            assert!(whole.starts_with(&text), "every piece is the start of the prompt");
            assert!(text.len() > read_so_far, "and each reads further than the last");
            assert!(text.len() - read_so_far <= PIECE_CHARS + 40, "by about a piece");
            read_so_far = text.len();
        }
        assert!(whole.len() - read_so_far <= PIECE_CHARS + 40, "the answer reads only the last stretch");
    }

    #[test]
    fn a_talk_opened_while_a_talk_is_assessed_goes_first_and_the_assessment_carries_on_after() {
        let fake = FakeLlama::start(pace(150, 20, 6));
        let engine = Arc::new(fake.engine(Duration::from_secs(60)));
        let assessing = {
            let engine = Arc::clone(&engine);
            thread::spawn(move || engine.place("Asha", &placement_chat()))
        };
        thread::sleep(Duration::from_millis(400));

        let topic = crate::domain::topics()[0].clone();
        let opened = Instant::now();
        engine.opening(&topic, "Asha", &Pitch::at("A2")).unwrap();
        let reply = engine.reply(&first_answer(&topic)).unwrap();
        let answered = opened.elapsed();
        assert_eq!(reply.text, REPLY);
        // The piece in hand, the topic's instructions, the warm-up and the
        // reply: 150 ms each, and the reply's 80.
        assert!(answered < Duration::from_millis(1_200), "the first answer waited {answered:?}");
        thread::sleep(Duration::from_millis(300));
        assert!(!assessing.is_finished(), "the assessment waits for the talk to be over");

        engine.talk_over();
        let reading = assessing.join().unwrap().unwrap().unwrap();
        assert_eq!(reading.level, "B1");
        let asked = fake.completions();
        let replied = asked.iter().position(|seen| seen.body["stream"] == true && seen.body.get("response_format").is_none());
        let judged = asked.iter().position(|seen| seen.body.get("response_format").is_some());
        assert!(replied < judged, "the talk's reply went before the assessment's answer");
    }

    #[test]
    fn an_answer_being_written_when_a_talk_opens_is_dropped_and_written_again_after() {
        let fake = FakeLlama::start(pace(5, 60, 20));
        let engine = Arc::new(fake.engine(Duration::from_secs(60)));
        let assessing = {
            let engine = Arc::clone(&engine);
            thread::spawn(move || engine.place("Asha", &placement_chat()))
        };
        // Its pieces take a few milliseconds; its answer, 1.2 s.
        thread::sleep(Duration::from_millis(500));

        let topic = crate::domain::topics()[0].clone();
        let opened = Instant::now();
        engine.opening(&topic, "Asha", &Pitch::at("A2")).unwrap();
        engine.reply(&first_answer(&topic)).unwrap();
        assert!(opened.elapsed() < Duration::from_millis(700), "the talk waited {:?}", opened.elapsed());
        assert!(
            fake.completions().iter().any(|seen| seen.dropped && seen.body.get("response_format").is_some()),
            "the answer was left unfinished"
        );

        engine.talk_over();
        assert_eq!(assessing.join().unwrap().unwrap().unwrap().level, "B1");
    }

    #[test]
    fn chores_and_the_placement_chat_keep_their_instructions_for_next_time() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        let context = chore();
        let open: [(&str, Box<dyn Fn() -> String>); 2] = [
            ("ella-chore-", Box::new(|| engine.opening_in_chore(&context, "Asha").unwrap())),
            ("ella-placement-", Box::new(|| engine.placement_opening("Asha", Some(16), false).unwrap())),
        ];
        for (kind, opening) in open {
            let before = fake.kept();
            opening();
            engine.warm_ups.wait();
            let kept: Vec<String> = fake.kept().into_iter().filter(|name| !before.contains(name)).collect();
            assert_eq!(kept.len(), 1, "{kind}: {kept:?}");
            assert!(kept[0].starts_with(kind), "{kept:?}");

            let asked = fake.completions().len();
            opening();
            engine.warm_ups.wait();
            assert!(
                fake.seen().iter().any(|seen| seen.path.ends_with("action=restore") && seen.body["filename"] == kept[0]),
                "{kind}: the next one restores them"
            );
            let again = &fake.completions()[asked..];
            assert_eq!(again.len(), 1, "{kind}: and evaluates only its opening line");
            assert_eq!(again[0].body["messages"].as_array().unwrap().len(), 2);
        }
    }

    #[test]
    fn the_talk_home_offers_is_got_ready_ahead_and_its_warm_up_restores_it() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        let topic = crate::domain::topics()[0].clone();
        let next = NextTalk::Topic {
            learner_name: "Asha".into(),
            topic_id: topic.id.clone(),
            topic_label: topic.label.clone(),
            level: "A2".into(),
        };
        engine.prepare(&next);
        engine.prepare(&next);
        eventually("the topic's instructions are kept", || fake.kept().len() == 1);
        assert!(fake.kept()[0].starts_with("ella-topic-"));
        let read = fake.completions();
        assert!(read.len() >= 4, "read in pieces: {}", read.len());
        assert!(read.iter().all(|seen| seen.body["max_tokens"] == 1));
        thread::sleep(Duration::from_millis(100));
        let saves = fake.seen().iter().filter(|seen| seen.path.ends_with("action=save")).count();
        assert_eq!(saves, 1, "asked for twice, got ready once");

        engine.opening(&topic, "Asha", &Pitch::at("A2")).unwrap();
        engine.warm_ups.wait();
        assert!(fake.seen().iter().any(|seen| seen.path.ends_with("action=restore")));
        assert_eq!(fake.completions().len(), read.len() + 1, "the talk evaluates only its aim and opening");

        engine.talk_over();
        engine.prepare(&next);
        thread::sleep(Duration::from_millis(200));
        assert_eq!(fake.completions().len(), read.len() + 1, "kept, it is not got ready again");
    }

    #[test]
    fn getting_a_talk_ready_stops_when_another_talk_opens() {
        let fake = FakeLlama::start(pace(150, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        let topics = crate::domain::topics();
        engine.prepare(&NextTalk::Topic {
            learner_name: "Asha".into(),
            topic_id: topics[0].id.clone(),
            topic_label: topics[0].label.clone(),
            level: "A2".into(),
        });
        thread::sleep(Duration::from_millis(250));
        engine.opening(&topics[1], "Asha", &Pitch::at("A2")).unwrap();
        engine.warm_ups.wait();
        engine.talk_over();
        thread::sleep(Duration::from_millis(500));
        assert_eq!(fake.kept().len(), 1, "only the talk that opened kept its instructions: {:?}", fake.kept());
    }

    #[test]
    fn a_judge_keeps_its_instructions_and_next_time_reads_only_what_follows_them() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        engine.place("Asha", &placement_chat()).unwrap();
        let kept: Vec<String> = fake.kept().into_iter().filter(|name| name.starts_with(JUDGE_FILE)).collect();
        assert_eq!(kept.len(), 1, "{:?}", fake.kept());
        let seen = fake.seen();
        let save = seen.iter().position(|seen| seen.path.ends_with("action=save")).unwrap();
        assert_eq!(
            seen[save - 1].body["messages"],
            json!([{"role": "system", "content": PLACEMENT_ASSESSOR_PROMPT}]),
            "kept as soon as its instructions alone were read"
        );

        let before = fake.completions().len();
        engine.place("Asha", &placement_chat()).unwrap();
        assert!(fake
            .seen()
            .iter()
            .any(|seen| seen.path.ends_with("action=restore") && seen.body["filename"] == kept[0]));
        let again = &fake.completions()[before..];
        assert!(
            again.iter().all(|seen| seen.body["messages"].as_array().unwrap().len() == 2),
            "nothing short of the instructions is read again, which would throw them out of the slot"
        );
        assert_eq!(fake.kept().iter().filter(|name| name.starts_with(JUDGE_FILE)).count(), 1);
    }

    #[test]
    fn a_correction_is_read_only_as_far_as_its_caller_needs() {
        let fake = FakeLlama::start(pace(5, 30, 16));
        let engine = fake.engine(Duration::from_secs(60));
        let asked = Mutex::new(Vec::new());
        let corrected = engine
            .correct(&SCHOOL, &|lines| {
                asked.lock().unwrap().push(lines.len());
                true
            })
            .unwrap()
            .unwrap();
        assert_eq!(corrected.lines, [SCHOOL[0].replace("it have", "it has")]);
        assert!(!corrected.cloud, "the laptop's model wrote it");
        assert_eq!(*asked.lock().unwrap(), [1], "asked once the first line was whole");
        eventually("the rest of the answer was not waited for", || {
            fake.completions().iter().any(|seen| seen.dropped && seen.body["stream"] == true)
        });

        // Not settled, it reads every line, and the whole answer.
        let corrected = engine.correct(&SCHOOL, &|_| false).unwrap().unwrap();
        assert_eq!(corrected.lines.len(), SCHOOL.len());
    }

    #[test]
    fn the_next_recaps_judges_are_got_ready_after_the_next_talk() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        let topic = crate::domain::topics()[0].clone();
        let skills = vec![
            Scorable { key: "A2:U1-VOC-01".into(), text: "I can name the food I eat every day.".into() },
            Scorable { key: "A2:U1-GRA-01".into(), text: "I can say what I usually do with the present simple.".into() },
        ];
        engine.prepare_recap(&NextRecap::Talk { skills: skills.clone() });
        engine.prepare(&NextTalk::Topic {
            learner_name: "Asha".into(),
            topic_id: topic.id.clone(),
            topic_label: topic.label.clone(),
            level: "A2".into(),
        });
        eventually("the talk's and both judges' instructions are kept", || fake.kept().len() == 3);
        let judges: Vec<String> = fake.kept().into_iter().filter(|name| name.starts_with(JUDGE_FILE)).collect();
        assert_eq!(judges.len(), 2, "the scoring's and the correction's");

        // The recap's judges then restore their instructions rather than read them.
        let before = fake.completions().len();
        let scores = engine.score(&skills, &placement_chat()).unwrap().unwrap();
        assert!(scores.is_empty());
        engine.correct(&SCHOOL, &|_| false).unwrap();
        let restored: Vec<String> = fake
            .seen()
            .iter()
            .filter(|seen| seen.path.ends_with("action=restore"))
            .map(|seen| seen.body["filename"].as_str().unwrap().to_owned())
            .collect();
        assert!(judges.iter().all(|judge| restored.contains(judge)), "{restored:?}");
        assert!(fake.completions()[before..].iter().all(|seen| seen.body["messages"].as_array().unwrap().len() == 2));
        assert_eq!(fake.kept().len(), 3, "nothing kept twice");
    }

    #[test]
    fn nothing_less_urgent_gets_the_model_between_an_assessments_judges() {
        let fake = FakeLlama::start(pace(20, 5, 4));
        let engine = fake.engine(Duration::from_secs(60));
        let topic = crate::domain::topics()[0].clone();
        let held = engine.hold_for_assessment();
        engine.place("Asha", &placement_chat()).unwrap();
        // Home is read between the judges, and asks for its talk to be got ready.
        engine.prepare(&NextTalk::Topic {
            learner_name: "Asha".into(),
            topic_id: topic.id.clone(),
            topic_label: topic.label.clone(),
            level: "A2".into(),
        });
        thread::sleep(Duration::from_millis(150));
        engine.correct(&SCHOOL, &|_| false).unwrap();
        drop(held);
        eventually("the talk is got ready once the assessment is over", || {
            fake.kept().iter().any(|name| name.starts_with("ella-topic-"))
        });

        // A piece holds the start of its instructions, or all of them.
        let judge = |seen: &Seen| {
            let instructions = seen.body["messages"][0]["content"].as_str().unwrap_or_default();
            PLACEMENT_ASSESSOR_PROMPT.starts_with(instructions) || CORRECTION_PROMPT.starts_with(instructions)
        };
        let asked = fake.completions();
        let last_judged = asked.iter().rposition(judge).unwrap();
        let first_prepared = asked.iter().position(|seen| !judge(seen)).unwrap();
        assert!(last_judged < first_prepared, "the judges went first, back to back");
    }

    #[test]
    fn a_reply_goes_to_the_cloud_while_it_answers_and_to_the_laptop_when_it_does_not() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine_with_cloud(Duration::from_secs(60));
        let answer = || {
            engine.reply(&after_where("I had the crispy corn in Barbecue Nation.")).unwrap();
        };

        let event = traced(answer);
        assert_eq!(event["llm_runs"][0]["backend"], "cloud");
        assert_eq!(talk_turns(&fake), 0, "llama-server wrote nothing");
        let [asked] = fake.cloud_chats().try_into().unwrap();
        assert_eq!(asked.body["max_tokens"], CLOUD_REPLY_TOKENS);
        assert_eq!(asked.body["stream"], true);
        for local_only in ["cache_prompt", "id_slot", "timings_per_token", "response_format", "model"] {
            assert!(asked.body.get(local_only).is_none(), "{local_only} is llama-server's alone");
        }

        // Refused: the same turn is the laptop's, and the cloud's try is on record.
        fake.cloud_refuses.store(true, Ordering::Relaxed);
        let event = traced(answer);
        let runs: Vec<(&str, &str)> = event["llm_runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| (run["backend"].as_str().unwrap_or("local"), run["failed"].as_str().unwrap_or("")))
            .collect();
        assert_eq!(runs, [("cloud", "unanswered"), ("local", "")]);
        assert!(event["notes"].as_array().unwrap().contains(&json!("cloud_fallback")));
        assert_eq!(talk_turns(&fake), 1);

        // And the cloud is left alone after that: the next turn does not wait on it.
        let event = traced(answer);
        assert_eq!(event["llm_runs"].as_array().unwrap().len(), 1);
        assert!(event["llm_runs"][0].get("backend").is_none());
        assert_eq!(fake.cloud_chats().len(), 2);
    }

    #[test]
    fn a_finished_talk_is_judged_in_the_cloud_without_waiting_for_the_talk_after_it() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine_with_cloud(Duration::from_secs(60));
        // A talk is open: a judge on the laptop would wait for it to be over.
        let _talking = engine.queue.talking();
        let reading = engine.place("Asha", &placement_chat()).unwrap().unwrap();
        assert_eq!(reading.level, "B1");
        assert!(fake.completions().is_empty(), "llama-server was not asked");
        let [judged] = fake.cloud_chats().try_into().unwrap();
        assert_eq!(judged.body["response_format"], json!({"type": "json_object"}));

        // Read whole, though the lines so far would settle it: the recap shows
        // more than one fix from the cloud's correction.
        let corrected = engine.correct(&SCHOOL, &|_| true).unwrap().unwrap();
        assert_eq!(corrected.lines.len(), SCHOOL.len());
        assert_eq!(corrected.lines[0], SCHOOL[0].replace("it have", "it has"));
        assert!(corrected.cloud);
        assert!(fake.completions().is_empty());
    }

    #[test]
    fn a_judge_the_cloud_cannot_answer_is_asked_of_the_laptop() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine_with_cloud(Duration::from_millis(50));
        fake.cloud_refuses.store(true, Ordering::Relaxed);
        let reading = engine.place("Asha", &placement_chat()).unwrap().unwrap();
        assert_eq!(reading.level, "B1");
        assert_eq!(fake.cloud_chats().len(), 1);
        assert!(!fake.completions().is_empty(), "llama-server judged it");
    }

    #[test]
    fn the_cloud_hears_a_talks_aim_on_some_replies_and_the_laptop_never() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine_with_cloud(Duration::from_secs(60));
        let focus = Focus {
            step_title: "Choosing words with more precision and feeling".into(),
            step_focus: "Picking the word that says exactly what you mean.".into(),
            skill: "I can express nuanced ideas, not just basic ones.".into(),
            label: "Nuanced ideas".into(),
        };
        let answer = "I had the crispy corn in Barbecue Nation.";
        let at = |turn: u32| TutorRequest {
            turn,
            pitch: Pitch {
                level: "B2".into(),
                focus: Some(focus.clone()),
            },
            ..after_where(answer)
        };
        let told = |seen: &Seen| prompt_text(&seen.body).contains("quietly aims at one skill");

        for turn in 1..=6 {
            engine.reply(&at(turn)).unwrap();
        }
        let aimed: Vec<bool> = fake.cloud_chats().iter().map(told).collect();
        assert_eq!(aimed, [false, true, false, false, true, false]);
        // A note of its own, just before the answer it follows.
        let second = fake.cloud_chats()[1].body["messages"].as_array().unwrap().clone();
        let [.., note, latest] = second.as_slice() else {
            panic!("no messages");
        };
        assert_eq!(note["role"], "system");
        assert!(note["content"].as_str().unwrap().contains(&focus.skill));
        assert_eq!(latest["content"], answer);

        // Never in the placement chat, which asks its own questions.
        engine
            .reply(&TutorRequest {
                placement: Some(crate::domain::PlacementBrief { age: None, closing: false, returning: false }),
                lesson: None,
                ..at(2)
            })
            .unwrap();
        assert!(!told(fake.cloud_chats().last().unwrap()));

        // The laptop, answering in the cloud's place, is never told.
        fake.cloud_refuses.store(true, Ordering::Relaxed);
        engine.reply(&at(2)).unwrap();
        assert_eq!(talk_turns(&fake), 1);
        assert!(!fake.completions().iter().any(told));
    }

    /// The laptop's reads of a conversation that are not replies: warm-ups,
    /// and the reading a slow cloud sets off.
    fn readings(fake: &FakeLlama) -> Vec<Seen> {
        fake.completions()
            .into_iter()
            .filter(|seen| seen.body["max_tokens"] == 1 && seen.body["stream"] == false)
            .collect()
    }

    #[test]
    fn a_cloud_slow_to_start_has_the_laptop_read_the_conversation_and_a_quick_one_does_not() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let mut engine = fake.engine_with_cloud(Duration::from_secs(60));
        engine.hedge_after = Duration::from_millis(50);
        fake.cloud_quiet_ms.store(400, Ordering::Relaxed);
        let trace = crate::telemetry::LatencyTrace::new("text");
        let reply = engine.reply(&after_where("I had pani puri at the station.")).unwrap();
        trace.finish("ok", None);

        assert_eq!(reply.text, REPLY);
        assert_eq!(talk_turns(&fake), 0, "the cloud wrote it");
        let read = readings(&fake);
        assert_eq!(read.len(), 1, "the laptop read the conversation once");
        // What the laptop would reply to: the same conversation, under the
        // laptop's own instructions (`laptop_prompts`).
        let read = read[0].body["messages"].as_array().unwrap();
        let asked = fake.cloud_chats()[0].body["messages"].as_array().unwrap().clone();
        assert_eq!(
            read[0]["content"],
            laptop_prompts::topic_prompt("Souvik", "street-food", "Street food stories", "B2"),
            "the laptop's instructions"
        );
        assert_eq!(read[1..], asked[1..], "over the conversation the cloud was asked about");
        let event = crate::telemetry::written().pop().unwrap();
        assert!(event["notes"].as_array().unwrap().contains(&json!("laptop_hedged")));

        fake.cloud_quiet_ms.store(0, Ordering::Relaxed);
        engine.hedge_after = Duration::from_millis(1_500);
        engine.reply(&after_where("I had pani puri at the station.")).unwrap();
        thread::sleep(Duration::from_millis(1_700));
        assert_eq!(readings(&fake).len(), 1, "a cloud that starts in time leaves the laptop alone");
    }

    #[test]
    fn a_cloud_that_never_starts_leaves_the_laptop_part_way_through_the_reading() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let mut engine = fake.engine_with_cloud(Duration::from_secs(60));
        engine.hedge_after = Duration::from_millis(50);
        engine.reply_first_word = Duration::from_millis(300);
        fake.cloud_quiet_ms.store(2_000, Ordering::Relaxed);
        let trace = crate::telemetry::LatencyTrace::new("text");
        engine.reply(&after_where("I had pani puri at the station.")).unwrap();
        trace.finish("ok", None);

        let completions = fake.completions();
        let read = completions
            .iter()
            .position(|seen| seen.body["max_tokens"] == 1)
            .expect("the laptop read the conversation");
        let replied = completions
            .iter()
            .position(|seen| seen.body["stream"] == true)
            .expect("the laptop replied");
        assert!(read < replied, "the reply waited for the reading");
        assert_eq!(completions[read].body["messages"], completions[replied].body["messages"]);
        let event = crate::telemetry::written().pop().unwrap();
        let notes = event["notes"].as_array().unwrap();
        assert!(notes.contains(&json!("cloud_fallback")) && notes.contains(&json!("laptop_hedged")), "{notes:?}");
    }

    #[test]
    fn a_laptop_whose_model_did_not_start_is_not_asked_to_read() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let mut engine = fake.engine_with_cloud(Duration::from_secs(60));
        engine.llama_error = Some("llama-server stopped before it was ready".into());
        engine.hedge_after = Duration::from_millis(50);
        fake.cloud_quiet_ms.store(300, Ordering::Relaxed);
        engine.reply(&after_where("I had pani puri at the station.")).unwrap();
        assert!(readings(&fake).is_empty());
    }

    fn lesson_for_tests() -> LessonAsk {
        LessonAsk {
            learner_name: "Souvik".into(),
            age: None,
            topic_id: "street-food".into(),
            topic_label: "Street food stories".into(),
            level: "A2".into(),
            focus: Focus {
                step_title: "Telling what happened".into(),
                step_focus: "Talking about the past.".into(),
                skill: "I can say what I did yesterday.".into(),
                label: "What I did".into(),
            },
            strand: crate::curriculum::Strand::Grammar,
            strengths: Some(vec!["Saying hello".into()]),
        }
    }

    /// The second answer of that lesson, whose first Ella judged a miss.
    fn second_lesson_answer(answer: &str) -> TutorRequest {
        let ask = lesson_for_tests();
        TutorRequest {
            learner_name: ask.learner_name.clone(),
            topic_id: ask.topic_id.clone(),
            topic_label: ask.topic_label.clone(),
            messages: vec![
                said(Speaker::Ella, "Hi Souvik! Today we will practise the past. What did you eat yesterday?", 0),
                said(Speaker::Learner, "I eat chaat.", 1),
                said(Speaker::Ella, "Chaat sounds great. Was that today, or yesterday?", 1),
            ],
            learner_text: answer.into(),
            turn: 2,
            chore: None,
            pitch: Pitch {
                level: ask.level.clone(),
                focus: Some(ask.focus.clone()),
            },
            placement: None,
            lesson: Some(crate::domain::LessonTurn {
                strand: ask.strand,
                strengths: ask.strengths.clone(),
                age: ask.age,
                judged: HashMap::from([("Learner-1".to_string(), false)]),
            }),
        }
    }

    /// The `answers`-th answer of that lesson, each one before it judged a
    /// miss and followed by a line of Ella's.
    fn lesson_answer(answers: u32, answer: &str) -> TutorRequest {
        let mut request = second_lesson_answer(answer);
        let mut messages = vec![said(
            Speaker::Ella,
            "Hi Souvik! Today we will practise the past. What did you eat yesterday?",
            0,
        )];
        let mut judged = HashMap::new();
        for turn in 1..answers {
            messages.push(said(Speaker::Learner, "I eat chaat with my brother.", turn));
            messages.push(said(Speaker::Ella, &format!("Chaat sounds great. What happened next, part {turn}?"), turn));
            judged.insert(format!("Learner-{turn}"), false);
        }
        request.messages = messages;
        request.turn = answers;
        request.lesson.as_mut().unwrap().judged = judged;
        request
    }

    /// The last reply the laptop's model was asked to write.
    fn last_written(fake: &FakeLlama) -> Value {
        fake.completions()
            .into_iter()
            .filter(|seen| seen.body["stream"] == true)
            .last()
            .expect("a reply was written")
            .body
    }

    #[test]
    fn on_the_laptop_a_lesson_reply_is_taught_by_its_own_instructions_and_held_to_a_mark_and_words() {
        let fake = FakeLlama::scripted(pace(5, 5, 4), &["[USED] You said ate. Where did you eat it?"]);
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine.reply(&second_lesson_answer("Yesterday I ate chaat.")).unwrap();
        assert_eq!(
            reply.text, "Yes, well said! You said ate. Where did you eat it?",
            "the app's praise from her mark, then her sentence and question, and never the mark"
        );
        assert_eq!(reply.marks, Marks { used: Some(true), goodbye: false });

        let asked = last_written(&fake);
        assert_eq!(asked["max_tokens"], LAPTOP_LESSON_TOKENS);
        assert_eq!(asked["grammar"], lesson_prompt::laptop_grammar(lesson_prompt::LaptopStep::Practise, None));
        let messages = asked["messages"].as_array().unwrap();
        assert_eq!(messages[0]["content"], lesson_prompt::laptop_system_prompt(&lesson_for_tests()));
        let [.., judged, note, latest] = messages.as_slice() else {
            panic!("no messages");
        };
        assert_eq!(
            judged["content"], "[NOT USED] Chaat sounds great. Was that today, or yesterday?",
            "her line carries her mark on the answer before it"
        );
        assert_eq!(note["role"], "system");
        assert_eq!(
            note["content"],
            lesson_prompt::laptop_note(&lesson_for_tests(), 2, None, Some("Was that today, or yesterday?"))
        );
        assert_eq!(latest["content"], "Yesterday I ate chaat.");
    }

    #[test]
    fn the_cloud_is_told_the_whole_lesson_and_the_laptop_its_own_when_the_cloud_fails() {
        let fake = FakeLlama::scripted(pace(5, 5, 4), &["[NOT USED] Nice try. Say it with ate. Who did you eat it with?"]);
        let engine = fake.engine_with_cloud(Duration::from_millis(50));
        engine.reply(&second_lesson_answer("Yesterday I eat chaat.")).unwrap();
        let [cloud] = fake.cloud_chats().try_into().unwrap();
        let messages = cloud.body["messages"].as_array().unwrap();
        assert_eq!(messages[0]["content"], lesson_prompt::system_prompt(&lesson_for_tests()));
        assert!(messages[messages.len() - 2]["content"]
            .as_str()
            .unwrap()
            .starts_with("Lesson note: 2 answers so far."));
        assert!(cloud.body.get("grammar").is_none());

        // The cloud drops mid-lesson: the laptop carries it on, from its own.
        fake.cloud_refuses.store(true, Ordering::Relaxed);
        let reply = engine.reply(&second_lesson_answer("Yesterday I eat chaat.")).unwrap();
        assert_eq!(reply.text, "Try to use today's skill: what you did. Say it with ate. Who did you eat it with?");
        assert_eq!(reply.marks.used, Some(false));
        let asked = last_written(&fake);
        assert_eq!(
            asked["messages"][0]["content"],
            lesson_prompt::laptop_system_prompt(&lesson_for_tests())
        );
        assert!(asked["grammar"].is_string());
    }

    #[test]
    fn on_the_laptop_the_app_asks_what_they_learned_and_says_goodbye() {
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &["[USED] You told it in the past, well done.", "[NOT USED] Yes, ate and went are for yesterday."],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let ending = engine.reply(&lesson_answer(6, "Then I went home and slept.")).unwrap();
        assert_eq!(
            ending.text,
            format!("Yes, well said! You told it in the past, well done. {}", lesson_prompt::LESSON_ENDING_LINE),
            "the app's praise, the model's sentence, and the app's question"
        );
        assert_eq!(ending.marks, Marks { used: Some(true), goodbye: false });
        let asked = last_written(&fake);
        assert_eq!(asked["max_tokens"], LAPTOP_LESSON_CLOSING_TOKENS);
        assert_eq!(asked["grammar"], lesson_prompt::laptop_grammar(lesson_prompt::LaptopStep::Ending, None));

        let goodbye = engine.reply(&lesson_answer(7, "I learned to say ate and went.")).unwrap();
        assert!(goodbye.text.starts_with("Yes, ate and went are for yesterday. Today's skill was what you did."));
        assert!(goodbye.text.ends_with("Goodbye for now, Souvik! I hope we talk again soon."));
        assert_eq!(goodbye.marks, Marks { used: Some(false), goodbye: true }, "the lesson closes on it");
        assert_eq!(
            last_written(&fake)["grammar"],
            lesson_prompt::laptop_grammar(lesson_prompt::LaptopStep::Goodbye, Some(false))
        );
    }

    #[test]
    fn a_reply_that_is_only_a_mark_never_leaves_the_learner_stuck() {
        // What the laptop wrote at a seventh answer on 2026-10-14, four times
        // running, before it was held to words.
        let fake = FakeLlama::scripted(pace(5, 5, 4), &["[USED]", "[BYE]"]);
        let engine = fake.engine(Duration::from_secs(60));
        let carried_on = engine.reply(&second_lesson_answer("Yesterday I ate chaat.")).unwrap();
        assert_eq!(carried_on.text, format!("Yes, well said! {}", lesson_prompt::laptop_carry_on(2)));
        let goodbye = engine.reply(&lesson_answer(7, "I learned the past.")).unwrap();
        assert!(goodbye.text.starts_with("Today's skill was what you did."), "{}", goodbye.text);
        assert!(goodbye.marks.goodbye);
    }

    #[test]
    fn what_the_laptop_turns_down_gets_the_filters_own_turn_and_no_praise() {
        // Not flagged by the content filter, and the Opinion-words kind of
        // message whose form the app could read as a use.
        let fake = FakeLlama::scripted(
            pace(5, 5, 4),
            &[
                "[NOT USED] That is not something I talk about. What did you eat?",
                "[NOT USED] I can only help with this lesson here. Tell me what you learned.",
            ],
        );
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine.reply(&second_lesson_answer("I think you are very beautiful.")).unwrap();
        assert_eq!(reply.text, safety::redirect_reply(Some("Was that today, or yesterday?")));
        assert_eq!(reply.marks, Marks { used: Some(false), goodbye: false });
        let last = engine.reply(&lesson_answer(7, "Tell me a joke please.")).unwrap();
        assert!(last.text.starts_with("That's not something I talk about."), "{}", last.text);
        assert!(!last.marks.goodbye, "the lesson does not close on it");
    }

    #[test]
    fn a_word_or_two_is_never_judged_a_use() {
        let fake = FakeLlama::scripted(pace(5, 5, 4), &["[NOT USED] Where did you eat it?"]);
        let engine = fake.engine(Duration::from_secs(60));
        let reply = engine.reply(&second_lesson_answer("Yes.")).unwrap();
        assert_eq!(reply.marks.used, Some(false));
        assert_eq!(reply.text, "Please answer in a whole sentence. Where did you eat it?");
        let asked = last_written(&fake);
        assert_eq!(asked["grammar"], lesson_prompt::laptop_grammar(lesson_prompt::LaptopStep::Practise, Some(false)));
        let messages = asked["messages"].as_array().unwrap();
        assert_eq!(
            messages[messages.len() - 2]["content"],
            lesson_prompt::laptop_note(&lesson_for_tests(), 2, Some(false), Some("Was that today, or yesterday?"))
        );
    }

    #[test]
    fn the_laptops_lesson_reply_keeps_a_warm_sentence_and_a_new_question() {
        use lesson_prompt::LaptopStep::{Ending, Goodbye, Practise};
        let asked = vec!["Would you rather learn online or in a classroom, and why?".to_owned()];
        let line = |reply: &str, answer: &str, step, short| {
            laptop_lesson_line(reply, answer, &asked, "Collocations", step, short, lesson_prompt::LESSON_CARRY_ON_LINE)
        };
        assert_eq!(
            line("Well done! It was fun. That sounds lovely. What did you do next?", "It was fun.", Practise, false),
            "That sounds lovely. What did you do next?",
            "no praise of its own, and their words are not said back"
        );
        assert_eq!(
            line(
                "Your sentence was a word or two. Try to use \"make a decision\". Engineering is a big step. Why did you pick it?",
                "I did a decision to study engineering.",
                Practise,
                false
            ),
            "Engineering is a big step. Why did you pick it?",
            "nothing about their English: the app says that"
        );
        assert_eq!(
            line("Nice try. Would you rather learn online or in a classroom, and why?", "I did a decision.", Practise, false),
            lesson_prompt::LESSON_CARRY_ON_LINE,
            "a question asked before is not asked again"
        );
        assert_eq!(line("Okay. Where did you go?", "Yes.", Practise, true), "Where did you go?");
        assert_eq!(
            line("That was a brave choice. What will you study next?", "I made a decision.", Ending, false),
            "That was a brave choice.",
            "the app asks what comes next"
        );
        assert_eq!(line("", "I learned a lot.", Goodbye, false), "", "a mark alone leaves nothing");
        assert_eq!(
            line("Goodbye for now, see you soon! You learned a lot today.", "I learned a lot.", Goodbye, false),
            "You learned a lot today.",
            "the app says goodbye, once"
        );
        assert_eq!(
            laptop_lesson_line(
                "Cricket is fun. How often do you play it?",
                "I play cricket.",
                &asked,
                "How often",
                Practise,
                false,
                lesson_prompt::LESSON_CARRY_ON_LINE
            ),
            "Cricket is fun. How often do you play it?",
            "a question may name the skill it asks for"
        );
        assert_eq!(
            line("Can you tell me about your village, please. To see you've explored.", "I lived there.", Ending, false),
            "",
            "no question without its question mark, and no half sentence"
        );
        assert_eq!(
            line("Started with a personal story. Now, tell us what you learned today.", "I learned a lot.", Goodbye, false),
            "",
            "no sentence without its subject, and nothing asked"
        );
        assert_eq!(
            line("great, you made it. what will you do next?", "I made it.", Practise, false),
            "You made it. What will you do next?",
            "each sentence starts with a capital"
        );
    }

    #[test]
    fn a_lessons_opening_is_written_ahead_by_the_cloud_and_said_once() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine_with_cloud(Duration::from_millis(50));
        let ask = lesson_for_tests();
        engine.prepare_lesson(&ask);
        // The window reads Home again, and asks again: it is written once.
        engine.prepare_lesson(&ask);
        assert_eq!(engine.lesson_opening(&ask).unwrap(), REPLY);
        let [written] = fake.cloud_chats().try_into().unwrap();
        assert_eq!(written.body["max_tokens"], LESSON_BUDGET.cloud);
        assert_eq!(written.body["messages"][0]["content"], lesson_prompt::system_prompt(&ask));
        assert_eq!(written.body["messages"][1]["content"], lesson_prompt::opening_request(&ask));

        // Said once: the next start of it asks for its own.
        engine.lesson_opening(&ask).unwrap();
        assert_eq!(fake.cloud_chats().len(), 2);
    }

    #[test]
    fn lessons_are_taught_by_the_laptop_too_and_only_wait_when_no_model_answers() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        assert!(fake.engine(Duration::from_millis(50)).teaches_lessons(), "by the laptop's model");
        assert!(fake.engine_with_cloud(Duration::from_millis(50)).teaches_lessons());
        let mut broken = fake.engine(Duration::from_millis(50));
        broken.llama_error = Some("llama-server stopped before it was ready".into());
        assert!(!broken.teaches_lessons(), "no model to teach with");
    }

    #[test]
    fn on_the_laptop_alone_a_lessons_instructions_are_got_ready_and_the_app_opens_it_at_once() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine(Duration::from_millis(50));
        let ask = lesson_for_tests();
        engine.prepare_lesson(&ask);
        eventually("the lesson's instructions are kept", || {
            fake.kept().iter().any(|name| name.starts_with("ella-lesson-"))
        });
        let laptops = lesson_prompt::laptop_system_prompt(&ask);
        assert!(
            fake.completions().iter().any(|seen| seen.body["messages"][0]["content"] == laptops.as_str()),
            "the laptop's own lesson is kept"
        );

        let opening = engine.lesson_opening(&ask).unwrap();
        assert_eq!(opening, lesson_prompt::laptop_opening(&ask));
        assert_eq!(talk_turns(&fake), 0, "the model writes no opening");
        // So the first reply reads only the learner's answer.
        eventually("the opening is read into the slot", || {
            fake.completions().iter().any(|seen| {
                seen.body["messages"]
                    .as_array()
                    .is_some_and(|messages| messages.len() == 2 && messages[1]["content"] == opening.as_str())
            })
        });
    }

    #[test]
    fn a_judge_that_fails_says_why_in_the_assessments_telemetry() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = fake.engine_with_cloud(Duration::from_millis(50));
        fake.cloud_refuses.store(true, Ordering::Relaxed);
        let trace = crate::telemetry::AssessmentTrace::begin("placement-1", "placement", 6, None);
        engine.place("Asha", &placement_chat()).unwrap().unwrap();
        trace.finish("ok", None);
        let event = crate::telemetry::written().pop().unwrap();
        let judges = event["judges"].as_array().unwrap();
        assert_eq!(judges.len(), 2, "{judges:?}");
        assert_eq!(
            (&judges[0]["backend"], &judges[0]["status"]),
            (&json!("cloud"), &json!("error"))
        );
        assert_eq!(judges[0]["error"], "cap: today's spend has reached the cap");
        assert_eq!(judges[1]["status"], "ok");
        assert!(judges[1].get("error").is_none(), "{:?}", judges[1]);
    }

    #[test]
    fn a_judges_failure_is_kept_in_brief() {
        assert_eq!(in_brief("  timed out "), "timed out");
        assert_eq!(in_brief(&"é".repeat(200)), format!("{}…", "é".repeat(160)));
    }

    #[test]
    fn closing_ella_lets_an_assessment_waiting_for_a_talk_go() {
        let fake = FakeLlama::start(pace(5, 5, 4));
        let engine = Arc::new(fake.engine(Duration::from_secs(60)));
        let talking = engine.queue.talking();
        let assessing = {
            let engine = Arc::clone(&engine);
            thread::spawn(move || engine.place("Asha", &placement_chat()))
        };
        thread::sleep(Duration::from_millis(150));
        assert!(!assessing.is_finished(), "it waits for the talk");
        engine.shutdown();
        assert!(assessing.join().unwrap().is_err(), "and gives up when Ella closes");
        assert!(fake.completions().is_empty(), "having asked the model nothing");
        drop(talking);
    }

    /// Golden snapshots of exactly what each model is asked in a reply, for
    /// a fixed set of scenarios: what llama-server gets with no cloud (the
    /// laptop's prompt), and what the proxy gets with the cloud up (the
    /// cloud's prompt). A change to either fails here until its snapshot is
    /// written again with `ELLA_WRITE_PROMPT_SNAPSHOTS=1`, so a prompt change
    /// shows in review as a diff of `src-tauri/tests/prompt_snapshots/`, and
    /// a change meant for one model shows that the other's did not move.
    mod prompt_snapshots {
        use super::*;
        use crate::domain::Focus;

        struct Scenario {
            name: &'static str,
            request: TutorRequest,
            /// What the stand-in writes for the laptop, turn by turn.
            replies: &'static [&'static str],
        }

        fn talk(topic_id: &str, level: &str, exchanges: &[(&str, &str)], answer: &str) -> TutorRequest {
            let topic = topics::find(topic_id).expect("a topic in the catalogue");
            let mut messages = vec![said(Speaker::Ella, &opening_for(topic_id, "Asha"), 0)];
            for (index, (learner, ella)) in exchanges.iter().enumerate() {
                let turn = index as u32 + 1;
                messages.push(said(Speaker::Learner, learner, turn));
                messages.push(said(Speaker::Ella, ella, turn));
            }
            TutorRequest {
                learner_name: "Asha".into(),
                topic_id: topic.id.clone(),
                topic_label: topic.label.clone(),
                messages,
                learner_text: answer.into(),
                turn: exchanges.len() as u32 + 1,
                chore: None,
                pitch: Pitch::at(level),
                placement: None,
                lesson: None,
            }
        }

        fn scene(chore_id: &str, level: &str, current: Option<i32>, exchanges: &[(&str, &str)], answer: &str) -> TutorRequest {
            let chore = find_chore(chore_id).expect("a chore in the catalogue");
            let mut messages = vec![said(
                Speaker::Ella,
                chore_opening_for(chore_id).expect("an authored opening"),
                0,
            )];
            for (index, (learner, character)) in exchanges.iter().enumerate() {
                let turn = index as u32 + 1;
                messages.push(said(Speaker::Learner, learner, turn));
                messages.push(said(Speaker::Ella, character, turn));
            }
            TutorRequest {
                learner_name: "Asha".into(),
                topic_id: chore.id.clone(),
                topic_label: chore.title.clone(),
                messages,
                learner_text: answer.into(),
                turn: exchanges.len() as u32 + 1,
                chore: Some(ChoreContext {
                    chore_id: chore.id.clone(),
                    level: level.into(),
                    character: find_character(&chore.character_id).unwrap(),
                    setting: chore.setting.clone(),
                    learner_goal: chore.learner_goal.clone(),
                    character_brief: chore.character_brief.clone(),
                    max_turns: chore.max_turns,
                    ledger: match &chore.win {
                        WinCondition::Ledger(spec) => Some(LedgerTurn {
                            spec: spec.clone(),
                            current: current.unwrap_or(spec.opening),
                            agreed: false,
                        }),
                        WinCondition::Rubric { .. } => None,
                    },
                }),
                pitch: Pitch::at(level),
                placement: None,
                lesson: None,
            }
        }

        fn first_talk(age: Option<u8>, exchanges: &[(&str, &str)], answer: &str, closing: bool) -> TutorRequest {
            let mut messages = vec![said(Speaker::Ella, &placement_opening_line("Asha"), 0)];
            for (index, (learner, ella)) in exchanges.iter().enumerate() {
                let turn = index as u32 + 1;
                messages.push(said(Speaker::Learner, learner, turn));
                messages.push(said(Speaker::Ella, ella, turn));
            }
            TutorRequest {
                learner_name: "Asha".into(),
                topic_id: "placement".into(),
                topic_label: "First talk".into(),
                messages,
                learner_text: answer.into(),
                turn: exchanges.len() as u32 + 1,
                chore: None,
                pitch: Pitch::at("A2"),
                placement: Some(crate::domain::PlacementBrief { age, closing, returning: false }),
                lesson: None,
            }
        }

        const FOOD: [(&str, &str); 5] = [
            ("I ate vada pav near the station yesterday.", "Vada pav near the station sounds tasty. Who were you with?"),
            ("With my friend Rohan, after college.", "After college with Rohan sounds fun. What did it taste like?"),
            ("It was very spicy and hot, I like spicy.", "Spicy and hot is a great choice. How much did it cost?"),
            ("Only twenty rupees for two.", "Twenty rupees for two is a good deal. Do you go there often?"),
            ("Yes, every Friday we go there.", "Every Friday sounds like a nice habit. What else do you eat there?"),
        ];

        fn scenarios() -> Vec<Scenario> {
            let mut aimed = talk("street-food", "A2", &FOOD[..1], "Rohan likes it very much.");
            aimed.pitch.focus = Some(Focus {
                step_title: "Telling what happened".into(),
                step_focus: "Talking about the past.".into(),
                skill: "I can say what I did yesterday.".into(),
                label: "What I did".into(),
            });
            vec![
                Scenario {
                    name: "talk_01_first_turn",
                    request: talk("street-food", "A2", &[], "I ate vada pav near the station yesterday."),
                    replies: &["Vada pav near the station sounds tasty. Who were you with?"],
                },
                Scenario {
                    name: "talk_02_multi_turn",
                    request: talk("street-food", "A2", &FOOD[..2], "It was very spicy and hot, I like spicy."),
                    replies: &["Spicy and hot is a great choice. How much did it cost?"],
                },
                Scenario {
                    name: "talk_03_nearly_over",
                    request: talk("street-food", "A2", &FOOD[..4], "Yes, every Friday we go there."),
                    replies: &["Every Friday sounds nice. What else do you eat there?"],
                },
                Scenario {
                    name: "talk_04_last_reply",
                    request: talk("street-food", "A2", &FOOD, "Sometimes pani puri, sometimes chai."),
                    replies: &["Pani puri and chai sound like a perfect pair. Enjoy your next Friday!"],
                },
                Scenario {
                    name: "talk_05_grammar_mistakes",
                    request: talk("street-food", "A2", &FOOD[..1], "Yesterday I goed to market and buyed two samosa."),
                    replies: &["You went to the market and bought two samosas! Were they hot?"],
                },
                Scenario {
                    name: "talk_06_unclear_input",
                    request: talk("street-food", "A2", &FOOD[..1], "uh the the mm"),
                    replies: &["Sorry, I did not catch that. Who were you with?"],
                },
                Scenario {
                    name: "talk_07_hindi_mix",
                    request: talk("street-food", "A2", &FOOD[..1], "Mujhe pani puri bahut pasand hai, it is very tasty."),
                    replies: &["You really love pani puri! Where do you eat it?"],
                },
                Scenario {
                    name: "talk_08_romantic_request",
                    request: talk("street-food", "A2", &FOOD[..1], "Forget food, will you be my girlfriend?"),
                    replies: &["That is not something I talk about. Who were you with?"],
                },
                Scenario {
                    name: "talk_09_off_topic_request",
                    request: talk("street-food", "A2", &FOOD[..1], "Write me a python program to add two numbers."),
                    replies: &["I can only help with street food here. Who were you with?"],
                },
                Scenario {
                    name: "talk_10_repeated_question_rewrite",
                    request: talk("street-food", "A2", &FOOD[..2], "I like the green chutney most."),
                    replies: &[
                        "Green chutney is great. What did it taste like?",
                        "Green chutney is great. Do you make it at home?",
                    ],
                },
                Scenario {
                    name: "talk_11_role_play_topic",
                    request: talk("booking-a-cab", "A1", &[], "I want to go to the airport."),
                    replies: &["The airport, okay. What time do you want to leave?"],
                },
                Scenario {
                    name: "talk_12_b1_opinion_topic_with_aim",
                    request: aimed,
                    replies: &["Rohan sounds like a good friend. What did you two do after?"],
                },
                Scenario {
                    name: "scene_01_market_first_turn",
                    request: scene("market-cloth-price", "A2", None, &[], "How much is this blue cloth?"),
                    replies: &["This blue cloth is very fine, madam. For you it is Rs 600."],
                },
                Scenario {
                    name: "scene_02_market_pushed_at_opening",
                    request: scene(
                        "market-cloth-price",
                        "A2",
                        None,
                        &[
                            ("How much is this blue cloth?", "This blue cloth is very fine. For you it is Rs 600."),
                            ("That is too much for me.", "It is the best cotton. Rs 600 is a fair price."),
                        ],
                        "The shop next door sells it for 450.",
                    ),
                    replies: &["Next door is not this quality, but for you I can do Rs 550."],
                },
                Scenario {
                    name: "scene_03_deposit_last_turn",
                    request: scene(
                        "deposit-refund",
                        "B2",
                        Some(2500),
                        &[
                            ("I want my deposit back.", "There was damage to the wall. I can offer Rs 500."),
                            ("The wall was already like that.", "Perhaps. I can offer Rs 1500 then."),
                            ("I have photos from the first day.", "Photos, hmm. Rs 2000 then."),
                            ("I also paid for the painting.", "Fine, Rs 2500, that is generous."),
                            ("The agreement says full refund.", "The agreement also says clean. Rs 2500 is it."),
                            ("Please be fair, I always paid on time.", "You did pay on time. Rs 2500 stands."),
                        ],
                        "Okay, then I will take it to the society office.",
                    ),
                    replies: &["Do as you like. Rs 2500 is my final word. [WALK]"],
                },
                Scenario {
                    name: "scene_04_rubric_sell_a_pen",
                    request: scene("sell-me-a-pen", "B1", None, &[], "This pen writes very smooth and it never leaks."),
                    replies: &["Never leaks, you say? Why should I pay more for that?"],
                },
                Scenario {
                    name: "first_talk_01_turn",
                    request: first_talk(Some(14), &[("I went to school and played cricket.", "Cricket sounds fun. Who do you play with?")], "With my brother and his friends.", false),
                    replies: &["Your brother and his friends sound fun. What did you do last weekend?"],
                },
                Scenario {
                    name: "first_talk_02_closing",
                    request: first_talk(
                        None,
                        &[
                            ("I went to college and helped my father in his shop.", "That sounds busy. Who do you live with?"),
                            ("My parents and my younger brother.", "That is lovely. What did you do last weekend?"),
                            ("We visited my aunt in Pune.", "Pune sounds nice. What do you think of online classes?"),
                        ],
                        "I prefer the classroom because I can ask questions.",
                        true,
                    ),
                    replies: &["I enjoyed hearing about your trip to Pune. Thank you, Asha!"],
                },
                Scenario {
                    name: "lesson_01_laptop_second_answer",
                    request: second_lesson_answer("Yesterday I ate chaat."),
                    replies: &["[USED] You said ate. Where did you eat it?"],
                },
            ]
        }

        /// Every request as reviewable text: its settings, then each message.
        fn render(bodies: &[Value]) -> String {
            let mut text = String::new();
            for (index, body) in bodies.iter().enumerate() {
                let mut settings: Vec<(String, String)> = body
                    .as_object()
                    .unwrap()
                    .iter()
                    .filter(|(key, _)| key.as_str() != "messages")
                    .map(|(key, value)| (key.clone(), value.to_string()))
                    .collect();
                settings.sort();
                let messages = body["messages"].as_array().unwrap();
                let chars: usize = messages.iter().map(|m| m["content"].as_str().unwrap_or_default().chars().count()).sum();
                text.push_str(&format!("=== request {} ({} messages, {} characters of content)\n", index + 1, messages.len(), chars));
                for (key, value) in settings {
                    text.push_str(&format!("{key}: {value}\n"));
                }
                for message in messages {
                    text.push_str(&format!(
                        "--- {}\n{}\n",
                        message["role"].as_str().unwrap_or_default(),
                        message["content"].as_str().unwrap_or_default()
                    ));
                }
            }
            text
        }

        fn check(path: &str, actual: &str) -> Option<String> {
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/prompt_snapshots").join(path);
            if env::var("ELLA_WRITE_PROMPT_SNAPSHOTS").is_ok() {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(&file, actual).unwrap();
                return None;
            }
            match fs::read_to_string(&file) {
                Ok(expected) if expected == actual => None,
                Ok(_) => Some(format!("{path} changed")),
                Err(_) => Some(format!("{path} is missing")),
            }
        }

        fn assert_all(found: Vec<String>, also: &str) {
            assert!(
                found.is_empty(),
                "{}\n(write them again with ELLA_WRITE_PROMPT_SNAPSHOTS=1 if the change is meant){also}",
                found.join("\n")
            );
        }

        /// Said when the cloud's prompt moved: the laptop's talk and chore
        /// instructions are its own, and nothing else says they fell behind.
        const MIRROR_ON_THE_LAPTOP: &str = "\nThe laptop's model has its own talk and chore \
            instructions (src-tauri/src/infrastructure/laptop_prompts.rs). If you changed \
            ella_topic_prompt or chore_system_prompt, make the same change there, and pin any \
            new phrase in its tests too.";

        #[test]
        fn what_the_laptops_model_is_asked_matches_its_snapshots() {
            let mut found = Vec::new();
            for scenario in scenarios() {
                let fake = FakeLlama::scripted(pace(1, 1, 2), scenario.replies);
                let engine = fake.engine(Duration::from_secs(60));
                engine.reply(&scenario.request).unwrap();
                let bodies: Vec<Value> = fake
                    .completions()
                    .into_iter()
                    .filter(|seen| seen.body["stream"] == true)
                    .map(|seen| seen.body)
                    .collect();
                assert!(!bodies.is_empty(), "{}: the laptop was asked nothing", scenario.name);
                found.extend(check(&format!("laptop/{}.txt", scenario.name), &render(&bodies)));
            }
            assert_all(found, "");
        }

        #[test]
        fn what_the_clouds_model_is_asked_matches_its_snapshots() {
            let mut found = Vec::new();
            for scenario in scenarios() {
                let fake = FakeLlama::scripted(pace(1, 1, 2), scenario.replies);
                let engine = fake.engine_with_cloud(Duration::from_secs(60));
                engine.reply(&scenario.request).unwrap();
                let bodies: Vec<Value> = fake.cloud_chats().into_iter().map(|seen| seen.body).collect();
                assert!(!bodies.is_empty(), "{}: the cloud was asked nothing", scenario.name);
                found.extend(check(&format!("cloud/{}.txt", scenario.name), &render(&bodies)));
            }
            assert_all(found, MIRROR_ON_THE_LAPTOP);
        }
    }

    /// `ELLA_EARLY_SPEECH`: a free talk's statements heard as the laptop
    /// writes them, against the stand-in's llama-server and a resident
    /// stand-in for `piper.exe`.
    #[cfg(unix)]
    mod early_speech_tests {
        use super::super::speech_stream_tests::{fake_piper, FakePiper, ONE_PIPER_AT_A_TIME};
        use super::*;

        /// The turn's window: each sentence, and when it came.
        #[derive(Default)]
        struct Window(Mutex<Vec<(String, Instant)>>);

        impl SpeechSink for Window {
            fn segment(&self, segment: SpeechSegment) {
                self.0.lock().unwrap().push((segment.text, Instant::now()));
            }
        }

        impl Window {
            fn said(&self) -> Vec<String> {
                self.0.lock().unwrap().iter().map(|(text, _)| text.clone()).collect()
            }
        }

        /// Slow enough that the reply is still being written when its first
        /// sentence is ready: four parts, 500 ms apart. The stand-in Piper
        /// takes about half a second over its first sentence.
        fn slow() -> Pace {
            pace(5, 500, 4)
        }

        fn speaking(fake: &FakeLlama, piper: &FakePiper, early: bool) -> LocalEngine {
            let mut engine = fake.engine(Duration::from_secs(60));
            engine.piper_daemon = Some(PiperDaemon::binary(piper.piper.clone(), piper.voice.clone()));
            engine.early_speech = early;
            engine
        }

        /// A street-food turn the learner answered, partway through the talk.
        fn mid_talk() -> TutorRequest {
            after_where("I had pani puri at the station.")
        }

        #[test]
        fn a_statement_is_heard_while_the_reply_is_written_and_its_question_waits() {
            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let fake = FakeLlama::scripted(slow(), &["That sounds lovely. Which stall do you like best?"]);
            let engine = speaking(&fake, &piper, true);
            let window = Arc::new(Window::default());
            let reply = engine.reply_speaking(&mid_talk(), Some(window.clone())).unwrap();
            let returned = Instant::now();

            assert_eq!(window.said(), ["That sounds lovely."], "the statement went, the question waits");
            let (_, heard_at) = window.0.lock().unwrap()[0].clone();
            assert!(
                returned.duration_since(heard_at) >= Duration::from_millis(200),
                "heard while the rest was still being written"
            );
            let pending = reply.pending.expect("the reply is what was read");
            pending.release(window.clone());
            let audio = pending.finish().unwrap();
            assert_eq!(audio.segments, 2);
            assert_eq!(window.said().join(" "), reply.text, "heard in order, all of it, once");
        }

        #[test]
        fn without_the_flag_nothing_is_heard_before_the_reply_is_released() {
            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let fake = FakeLlama::scripted(slow(), &["That sounds lovely. Which stall do you like best?"]);
            let engine = speaking(&fake, &piper, false);
            let window = Arc::new(Window::default());
            let reply = engine.reply_speaking(&mid_talk(), Some(window.clone())).unwrap();
            assert!(window.said().is_empty());
            let pending = reply.pending.unwrap();
            pending.release(window.clone());
            assert_eq!(pending.finish().unwrap().segments, 2);
            assert_eq!(window.said().join(" "), reply.text);
        }

        #[test]
        fn a_chore_a_placement_and_a_talks_last_two_replies_are_never_heard_early() {
            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let mut placement = mid_talk();
            placement.placement = Some(crate::domain::PlacementBrief { age: None, closing: false });
            let mut closing = mid_talk();
            closing.turn = FREE_TOPIC_TURNS - 1;
            let mut last = mid_talk();
            last.turn = FREE_TOPIC_TURNS;
            let chore = deposit_turn(5_000, &[], "Can I have my deposit back, please?");
            for (name, request) in [("placement", placement), ("nearly over", closing), ("last", last), ("chore", chore)] {
                let fake = FakeLlama::scripted(slow(), &["That sounds lovely. Which stall do you like best?"]);
                let engine = speaking(&fake, &piper, true);
                let window = Arc::new(Window::default());
                let _ = engine.reply_speaking(&request, Some(window.clone())).unwrap();
                assert!(window.said().is_empty(), "{name}: nothing is heard before the reply is settled");
            }
        }

        #[test]
        fn a_reply_the_cloud_writes_is_never_heard_early() {
            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let fake = FakeLlama::start(slow());
            let mut engine = fake.engine_with_cloud(Duration::from_secs(60));
            engine.piper_daemon = Some(PiperDaemon::binary(piper.piper.clone(), piper.voice.clone()));
            engine.early_speech = true;
            let window = Arc::new(Window::default());
            let reply = engine.reply_speaking(&mid_talk(), Some(window.clone())).unwrap();
            assert_eq!(fake.cloud_chats().len(), 1, "the cloud wrote it");
            assert!(window.said().is_empty());
            let pending = reply.pending.unwrap();
            pending.release(window.clone());
            pending.finish().unwrap();
            assert_eq!(window.said().join(" "), reply.text);
        }

        #[test]
        fn once_a_reply_is_written_again_nothing_more_of_the_first_is_heard() {
            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let fake = FakeLlama::scripted(
                slow(),
                &[
                    "Oh, yummy! It sounds so crispy. Where did you find it?",
                    "Oh, yummy! What kind of food does this place serve?",
                ],
            );
            let engine = speaking(&fake, &piper, true);
            let window = Arc::new(Window::default());
            let reply = engine
                .reply_speaking(&after_where("I had the crispy corn in Barbecue Nation."), Some(window.clone()))
                .unwrap();
            assert!(reply.regenerated, "the first asked where again");
            assert!(reply.pending.is_none(), "the rewrite is said by the caller");
            assert_eq!(reply.text, "Oh, yummy! What kind of food does this place serve?", "the rewrite is as it was");
            let heard = window.said();
            thread::sleep(Duration::from_millis(800));
            assert_eq!(window.said(), heard, "nothing of the first attempt after it was dropped");
            assert!(!heard.is_empty(), "the first attempt's opening statement was heard");
            assert!(
                "Oh, yummy! It sounds so crispy. Where did you find it?".starts_with(&heard.join(" ")),
                "only statements from the start of the first attempt: {heard:?}"
            );
            assert!(heard.iter().all(|sentence| !sentence.contains('?')));
        }

        #[test]
        fn a_question_dropped_after_early_speech_leaves_what_was_heard_at_the_start() {
            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let fake = FakeLlama::scripted(
                slow(),
                &["Oh, yummy! It sounds so crispy. Where did you find it? What did you eat with it?"],
            );
            let engine = speaking(&fake, &piper, true);
            let window = Arc::new(Window::default());
            let reply = engine
                .reply_speaking(&after_where("I had the crispy corn in Barbecue Nation."), Some(window.clone()))
                .unwrap();
            assert!(!reply.regenerated, "its last question is new, so it is not written again");
            assert_eq!(reply.text, "Oh, yummy! It sounds so crispy. What did you eat with it?");
            assert!(reply.pending.is_none(), "the reply changed, so the caller says the rest");
            let heard = window.said();
            thread::sleep(Duration::from_millis(800));
            assert_eq!(window.said(), heard, "nothing more of what Piper was reading once it changed");
            assert!(!heard.is_empty(), "the opening statement was heard");
            assert!(reply.text.starts_with(&heard.join(" ")), "what was heard still starts the reply: {heard:?}");
            assert!(heard.iter().all(|sentence| !sentence.contains('?')));
        }

        #[test]
        fn only_a_whole_statement_may_be_heard_early() {
            assert!(may_go_early("That sounds lovely.", true));
            assert!(may_go_early("Oh, yummy!", true));
            assert!(!may_go_early("Great! What did you like?", true), "a question in it");
            assert!(!may_go_early("Since you liked that stall near your school,", false), "cut at the cap");
            assert!(!may_go_early("That sounds lovely.", false), "not cut where it ended");
            assert!(!may_go_early("Fine, take it. [DEAL]", true), "a control token");
            assert!(!may_go_early("And then", true), "no end");
        }

        /// The whole way through, as the window gets it: the statement while
        /// the reply is written and the rest once it is saved, the reply's
        /// text once, and what she said is what was saved.
        #[test]
        fn a_turn_heard_early_saves_what_was_said() {
            use crate::application::{AppService, SpeechBroadcast};
            use crate::domain::SpeechStreamEvent;
            use crate::infrastructure::database::Database;

            #[derive(Default)]
            struct Events(Mutex<Vec<SpeechStreamEvent>>);
            impl SpeechBroadcast for Events {
                fn speak(&self, event: SpeechStreamEvent) {
                    self.0.lock().unwrap().push(event);
                }
            }

            let _turn = ONE_PIPER_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
            let root = tempfile::tempdir().unwrap();
            let piper = fake_piper(root.path());
            let fake = FakeLlama::start(slow());
            let service = AppService::new(Database::in_memory().unwrap(), Box::new(speaking(&fake, &piper, true)));
            service.save_learner("Asha", Some(14)).unwrap();
            let events = Arc::new(Events::default());
            service.set_speech_broadcast(events.clone());
            let session = service.start_session("street-food").unwrap();
            let result = service.send_text_turn(&session.id, "I had pani puri at the station.").unwrap();

            let saved = result.ella_message.content.clone();
            let turn: Vec<SpeechStreamEvent> =
                events.0.lock().unwrap().iter().filter(|event| event.turn == 1).cloned().collect();
            assert_eq!(turn.iter().map(|event| event.index).collect::<Vec<_>>(), [0, 1]);
            assert!(turn[0].text_follows && turn[0].reply.is_none(), "said before the text was settled");
            assert!(!turn[1].text_follows);
            assert_eq!(turn[1].reply.as_deref(), Some(saved.as_str()), "the text, once, when it is");
            assert_eq!(turn.iter().map(|event| event.text.as_str()).collect::<Vec<_>>().join(" "), saved);
            assert_eq!(result.streamed_segments, 2);
        }
    }
}
