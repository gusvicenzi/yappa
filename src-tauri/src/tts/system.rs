//! macOS system voices through `/usr/bin/say` (M6.7).
//!
//! `say -v <voice> [-r <wpm>] --data-format=LEI16@24000 -o <tmp>.wav -- <text>`
//! writes 16-bit mono WAV at the same 24 kHz as Phonon; `hound` reads it into
//! an `AudioClip` and the temp file is deleted. About 0.4–0.5 s per sentence.
//!
//! - The text goes in as its own argument after `--` (never through a
//!   shell), so a sentence starting with "-" can't be read as an option.
//! - `say -v '?'` lists installed voices: `Name  locale  # sample`. Names
//!   may contain spaces and parentheses ("Eddy (Spanish (Spain))").
//! - `say` quietly falls back to the system voice when it doesn't know a
//!   name, so voices are checked against the installed list first: a learner
//!   asking for Spanish never hears English.
//! - The voices are OS components: nothing to download or bundle, no GPL.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;

use super::{AudioClip, TtsCapabilities, TtsEngine, TtsOptions, Voice};
use crate::error::{AppError, AppResult};
use crate::tutor::language::{self, LanguagePack};

pub const ID: &str = "system";
const SAY: &str = "/usr/bin/say";
const SAMPLE_RATE: u32 = 24_000;
/// `say`'s usual speaking rate, in words per minute; `speed` scales it.
const BASE_WPM: f32 = 175.0;

/// macOS's joke voices (all en_US): never offered to a learner.
const NOVELTY: &[&str] = &[
    "Albert",
    "Bad News",
    "Bahh",
    "Bells",
    "Boing",
    "Bubbles",
    "Cellos",
    "Fred",
    "Good News",
    "Jester",
    "Junior",
    "Kathy",
    "Organ",
    "Ralph",
    "Superstar",
    "Trinoids",
    "Whisper",
    "Wobble",
    "Zarvox",
];

#[derive(Debug, Clone, PartialEq)]
pub struct SystemVoice {
    /// What `say -v` takes ("Mónica", "Eddy (Spanish (Spain))").
    pub name: String,
    /// BCP-47 ("es-ES"); `say` prints "es_ES".
    pub locale: String,
}

impl SystemVoice {
    /// Lower is better: downloaded Premium/Enhanced voices first, then the
    /// standard ones, then the robotic Eddy/Flo/Grandma family (whose names
    /// carry the language in parentheses).
    fn quality_rank(&self) -> u8 {
        if self.name.contains("(Premium)") {
            0
        } else if self.name.contains("(Enhanced)") {
            1
        } else if !self.name.contains('(') {
            2
        } else {
            3
        }
    }
}

/// Parse `say -v '?'`. Lines that don't fit the format are skipped.
pub fn parse_voices(output: &str) -> Vec<SystemVoice> {
    output
        .lines()
        .filter_map(|line| {
            let head = line.split('#').next()?.trim_end();
            let (name, locale) = head.rsplit_once(char::is_whitespace)?;
            let name = name.trim();
            if name.is_empty() || !locale.contains('_') || NOVELTY.contains(&name) {
                return None;
            }
            Some(SystemVoice {
                name: name.to_string(),
                locale: locale.replace('_', "-"),
            })
        })
        .collect()
}

/// Voices for `pack`, best first: in the order of the pack's locales (its
/// preferred variety first), then by quality, then by name.
pub fn voices_for<'a>(all: &'a [SystemVoice], pack: &LanguagePack) -> Vec<&'a SystemVoice> {
    let locale_rank = |v: &SystemVoice| {
        pack.system_voice_locales
            .iter()
            .position(|l| l.eq_ignore_ascii_case(&v.locale))
    };
    let mut out: Vec<&SystemVoice> = all.iter().filter(|v| locale_rank(v).is_some()).collect();
    out.sort_by(|a, b| {
        (locale_rank(a), a.quality_rank(), &a.name).cmp(&(
            locale_rank(b),
            b.quality_rank(),
            &b.name,
        ))
    });
    out
}

/// The learner's voice if it is installed and suits `pack`, else the best
/// one for `pack`. `None` when no voice for the language is installed.
pub fn pick_voice<'a>(
    all: &'a [SystemVoice],
    pack: &LanguagePack,
    wanted: Option<&str>,
) -> Option<&'a SystemVoice> {
    let suitable = voices_for(all, pack);
    if let Some(name) = wanted {
        if let Some(v) = suitable.iter().find(|v| v.name == name) {
            return Some(v);
        }
        tracing::warn!(
            voice = name,
            lang = pack.code,
            "voice not installed, using the default"
        );
    }
    suitable.first().copied()
}

/// `-r` rate for `speed`; `None` keeps the voice's natural rate.
fn words_per_minute(speed: f32) -> Option<u32> {
    if (speed - 1.0).abs() < 0.01 {
        None
    } else {
        Some((BASE_WPM * speed.clamp(0.3, 2.0)).round() as u32)
    }
}

/// Arguments for `say`. Text always comes last, after `--`.
fn say_args(voice: &str, speed: f32, out: &Path, text: &str) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-v".into(), voice.into()];
    if let Some(wpm) = words_per_minute(speed) {
        args.extend(["-r".into(), wpm.to_string().into()]);
    }
    args.extend([
        format!("--data-format=LEI16@{SAMPLE_RATE}").into(),
        "-o".into(),
        out.as_os_str().to_owned(),
        "--".into(),
        text.into(),
    ]);
    args
}

fn tts_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: "macOS voices".into(),
        message: message.into(),
    }
}

fn no_voice_installed(pack: &LanguagePack) -> AppError {
    tts_err(format!(
        "No {} voice is installed. Add one in System Settings → Accessibility → \
         Spoken Content → System voice → Manage Voices…",
        pack.name
    ))
}

/// Run `say -v '?'` (blocking).
fn list_installed() -> AppResult<Vec<SystemVoice>> {
    let out = Command::new(SAY)
        .args(["-v", "?"])
        .output()
        .map_err(|e| tts_err(format!("could not run say: {e}")))?;
    if !out.status.success() {
        return Err(tts_err(format!(
            "listing voices failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(parse_voices(&String::from_utf8_lossy(&out.stdout)))
}

/// Deletes the temp WAV however synthesis ends (`Drop` works like `finally`).
struct TempFile(std::path::PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Run `say` into a temp WAV and read it back (blocking).
pub(crate) fn synthesize_blocking(voice: &str, speed: f32, text: &str) -> AppResult<AudioClip> {
    let tmp =
        TempFile(std::env::temp_dir().join(format!("yappa-tts-{}.wav", uuid::Uuid::now_v7())));
    let out = Command::new(SAY)
        .args(say_args(voice, speed, &tmp.0, text))
        .output()
        .map_err(|e| tts_err(format!("could not run say: {e}")))?;
    if !out.status.success() {
        return Err(tts_err(format!(
            "say failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let mut reader = hound::WavReader::open(&tmp.0)
        .map_err(|e| tts_err(format!("could not read say's audio: {e}")))?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.bits_per_sample != 16 {
        return Err(tts_err(format!(
            "unexpected audio format from say: {spec:?}"
        )));
    }
    let samples = reader
        .samples::<i16>()
        .map(|s| s.map(|s| s as f32 / 32_768.0))
        .collect::<Result<Vec<f32>, _>>()
        .map_err(|e| tts_err(format!("could not read say's audio: {e}")))?;
    Ok(AudioClip {
        samples,
        sample_rate: spec.sample_rate,
    })
}

/// Rust note: blocking work (a child process, file IO) goes through
/// `spawn_blocking` so it doesn't stall the async runtime, like moving work
/// off the event loop in Node.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| tts_err(format!("voice task failed: {e}")))?
}

#[derive(Default)]
pub struct SystemTts {
    /// Installed voices, read once and refreshed whenever Settings lists
    /// them (the learner may have just downloaded one).
    installed: Mutex<Option<Arc<Vec<SystemVoice>>>>,
}

impl SystemTts {
    async fn installed(&self, refresh: bool) -> AppResult<Arc<Vec<SystemVoice>>> {
        let cached = self
            .installed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let (false, Some(list)) = (refresh, cached) {
            return Ok(list);
        }
        let list = Arc::new(blocking(list_installed).await?);
        *self.installed.lock().unwrap_or_else(|p| p.into_inner()) = Some(list.clone());
        Ok(list)
    }
}

#[async_trait]
impl TtsEngine for SystemTts {
    fn id(&self) -> &'static str {
        ID
    }

    fn name(&self) -> &'static str {
        "macOS voices"
    }

    fn capabilities(&self) -> TtsCapabilities {
        TtsCapabilities { speed: true }
    }

    /// Every supported language: each pack lists the locales that suit it.
    /// Whether a voice is installed is checked when speaking.
    fn languages(&self) -> &'static [&'static str] {
        static CODES: OnceLock<Vec<&'static str>> = OnceLock::new();
        CODES.get_or_init(|| language::SUPPORTED.iter().map(|p| p.code).collect())
    }

    async fn voices(&self, lang: &str) -> AppResult<Vec<Voice>> {
        let pack = language::require(lang)?;
        let all = self.installed(true).await?;
        let voices: Vec<Voice> = voices_for(&all, &pack)
            .into_iter()
            .map(|v| Voice {
                id: v.name.clone(),
                name: format!("{} · {}", v.name, v.locale),
            })
            .collect();
        if voices.is_empty() {
            return Err(no_voice_installed(&pack));
        }
        Ok(voices)
    }

    async fn synthesize(&self, text: &str, opts: &TtsOptions) -> AppResult<AudioClip> {
        let pack = language::require(&opts.lang)?;
        let all = self.installed(false).await?;
        let voice = pick_voice(&all, &pack, opts.voice.as_deref())
            .ok_or_else(|| no_voice_installed(&pack))?
            .name
            .clone();
        let text = text.to_string();
        let speed = opts.speed;
        let clip = blocking(move || synthesize_blocking(&voice, speed, &text)).await?;
        if clip.sample_rate != SAMPLE_RATE {
            tracing::debug!(
                rate = clip.sample_rate,
                "say returned an unexpected sample rate"
            );
        }
        Ok(clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tutor::language::{ENGLISH, SPANISH};

    const SAY_OUTPUT: &str = "\
Albert              en_US    # Hello! My name is Albert.
Alice               it_IT    # Ciao! Mi chiamo Alice.
Eddy (Spanish (Spain)) es_ES    # ¡Hola! Me llamo Eddy.
Mónica              es_ES    # ¡Hola! Me llamo Mónica.
Paulina             es_MX    # ¡Hola! Me llamo Paulina.
Mónica (Enhanced)   es_ES    # ¡Hola! Me llamo Mónica.
Samantha            en_US    # Hello! My name is Samantha.
not a voice line
";

    fn names<'a>(vs: &[&'a SystemVoice]) -> Vec<&'a str> {
        vs.iter().map(|v| v.name.as_str()).collect()
    }

    #[test]
    fn parses_names_with_spaces_and_skips_novelty_voices() {
        let all = parse_voices(SAY_OUTPUT);
        assert_eq!(all.len(), 6, "{all:?}");
        assert!(!all.iter().any(|v| v.name == "Albert"));
        assert!(all.contains(&SystemVoice {
            name: "Eddy (Spanish (Spain))".into(),
            locale: "es-ES".into(),
        }));
        assert!(all.contains(&SystemVoice {
            name: "Mónica (Enhanced)".into(),
            locale: "es-ES".into(),
        }));
    }

    #[test]
    fn voices_follow_the_packs_variety_then_quality() {
        let all = parse_voices(SAY_OUTPUT);
        assert_eq!(
            names(&voices_for(&all, &SPANISH)),
            [
                "Paulina",
                "Mónica (Enhanced)",
                "Mónica",
                "Eddy (Spanish (Spain))"
            ]
        );
        assert_eq!(names(&voices_for(&all, &ENGLISH)), ["Samantha"]);
    }

    #[test]
    fn picks_the_learners_voice_only_if_it_suits_the_language() {
        let all = parse_voices(SAY_OUTPUT);
        let pick = |wanted| pick_voice(&all, &SPANISH, wanted).map(|v| v.name.as_str());
        assert_eq!(pick(Some("Mónica")), Some("Mónica"));
        assert_eq!(pick(None), Some("Paulina"));
        // An English voice (or one that's gone) never speaks Spanish.
        assert_eq!(pick(Some("Samantha")), Some("Paulina"));
        assert_eq!(pick(Some("Uninstalled")), Some("Paulina"));
        assert_eq!(pick_voice(&[], &SPANISH, None), None);
    }

    #[test]
    fn speed_maps_to_words_per_minute() {
        assert_eq!(words_per_minute(1.0), None);
        assert_eq!(words_per_minute(0.75), Some(131));
        assert_eq!(words_per_minute(1.2), Some(210));
    }

    #[test]
    fn text_is_the_last_argument_after_a_double_dash() {
        let args = say_args("Mónica", 0.75, Path::new("/tmp/x.wav"), "-v Zarvox");
        let args: Vec<_> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-v",
                "Mónica",
                "-r",
                "131",
                "--data-format=LEI16@24000",
                "-o",
                "/tmp/x.wav",
                "--",
                "-v Zarvox"
            ]
        );
    }

    #[test]
    fn no_voice_error_says_how_to_add_one() {
        let msg = no_voice_installed(&SPANISH).to_string();
        assert!(msg.contains("No Spanish voice"), "{msg}");
        assert!(msg.contains("Manage Voices"), "{msg}");
    }

    /// Runs the real `say`: `cargo test live_system_tts -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_system_tts() {
        let tts = SystemTts::default();
        let voices = tts.voices("en").await.unwrap();
        assert!(!voices.is_empty());
        let opts = TtsOptions {
            lang: "en".into(),
            voice: None,
            speed: 1.0,
        };
        let clip = tts
            .synthesize("Hello! How was your weekend?", &opts)
            .await
            .unwrap();
        assert_eq!(clip.sample_rate, SAMPLE_RATE);
        assert!(clip.duration_ms() > 500, "{} ms", clip.duration_ms());
        assert!(clip.samples.iter().any(|s| s.abs() > 0.01), "not silent");
        let slow = tts
            .synthesize(
                "Hello! How was your weekend?",
                &TtsOptions { speed: 0.6, ..opts },
            )
            .await
            .unwrap();
        assert!(slow.duration_ms() > clip.duration_ms(), "slower is longer");
    }

    /// Speaks German with the default system voice and transcribes it back:
    /// `YAPPA_WHISPER_MODEL=/path/ggml-large-v3-turbo-q5_0.bin cargo test live_system_german -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_system_german_round_trip() {
        use crate::audio::resample::resample_mono;
        use crate::stt::{SttEngine, whisper::WhisperStt};

        let model = std::env::var("YAPPA_WHISPER_MODEL").expect("set YAPPA_WHISPER_MODEL");
        let stt = WhisperStt::from_path(std::path::PathBuf::from(model));
        let tts = SystemTts::default();
        println!("default voice: {}", tts.voices("de").await.unwrap()[0].name);
        let opts = TtsOptions {
            lang: "de".into(),
            voice: None,
            speed: 1.0,
        };
        let text = "Hallo, wie geht's? Am 3. Oktober fahre ich mit meinen Freunden nach München.";
        let clip = tts.synthesize(text, &opts).await.unwrap();
        let audio = resample_mono(&clip.samples, clip.sample_rate, 16_000).unwrap();
        let t = stt.transcribe(audio, "de", "test").await.unwrap();
        println!("heard ({:.2}): {}", t.avg_confidence, t.text.trim());
        assert!(t.text.contains("München"), "{}", t.text);
        assert!(t.avg_confidence > 0.8, "{:.2}", t.avg_confidence);
    }
}
