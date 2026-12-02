//! Replaying a tutor message, at normal speed or slowly.
//!
//! Tutor audio isn't stored (`messages.audio_path` stays empty), so a replay
//! re-synthesizes the text sentence by sentence through the normal speech
//! path. "Slow" uses the engine's own speed control when it has one, and
//! otherwise a pitch-preserving time-stretch of each synthesized clip
//! (`audio::stretch`), so it works with every engine, including Phonon.

use sqlx::SqlitePool;

use crate::db::messages::{self, Role};
use crate::db::sessions;
use crate::error::{AppError, AppResult};
use crate::tts::{TtsCapabilities, TtsOptions};
use crate::tutor::language::{self, LanguagePack};
use crate::tutor::sentences::SentenceSplitter;

/// Speed of a slow replay, relative to the normal one.
pub const SLOW_SPEED: f32 = 0.75;

/// How to speak a replay: engine options, plus a tempo applied to each clip
/// after synthesis (1.0 = untouched).
#[derive(Debug, Clone)]
pub struct ReplayPlan {
    pub opts: TtsOptions,
    pub tempo: f32,
}

/// `base` holds the options a live reply would use (voice, language, and the
/// learner's speed, which only counts when the engine supports speed).
pub fn plan(caps: &TtsCapabilities, base: TtsOptions, slow: bool) -> ReplayPlan {
    let factor = if slow { SLOW_SPEED } else { 1.0 };
    if caps.speed {
        ReplayPlan {
            opts: TtsOptions {
                speed: base.speed * factor,
                ..base
            },
            tempo: 1.0,
        }
    } else {
        ReplayPlan {
            opts: TtsOptions { speed: 1.0, ..base },
            tempo: factor,
        }
    }
}

/// The sentences of a tutor message, split with its session's language
/// rules, ready to hand to a `SpeechTurn` one by one (so the first sentence
/// plays while the rest are synthesized), plus that language (for the voice).
pub async fn sentences(
    pool: &SqlitePool,
    message_id: &str,
) -> AppResult<(LanguagePack, Vec<String>)> {
    let message = messages::get(pool, message_id).await?;
    if message.role != Role::Tutor {
        return Err(AppError::Invalid(
            "only tutor messages can be replayed".into(),
        ));
    }
    let session = sessions::get(pool, &message.session_id).await?;
    let pack = language::require(&session.target_lang)?;
    let mut splitter = SentenceSplitter::new(&pack);
    let mut out = splitter.push(&message.text);
    out.extend(splitter.finish());
    Ok((pack, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::messages::NewMessage;
    use crate::db::sessions::tests::setup;

    fn base(voice: Option<&str>, speed: f32) -> TtsOptions {
        TtsOptions {
            lang: "es".into(),
            voice: voice.map(Into::into),
            speed,
        }
    }

    #[test]
    fn slow_uses_engine_speed_when_supported() {
        let p = plan(&TtsCapabilities { speed: true }, base(None, 1.2), true);
        assert!((p.opts.speed - 0.9).abs() < 1e-6);
        assert_eq!(p.tempo, 1.0);

        let p = plan(&TtsCapabilities { speed: true }, base(None, 1.2), false);
        assert!((p.opts.speed - 1.2).abs() < 1e-6);
    }

    #[test]
    fn slow_falls_back_to_time_stretch() {
        let p = plan(
            &TtsCapabilities { speed: false },
            base(Some("zoey"), 1.2),
            true,
        );
        assert_eq!(p.opts.speed, 1.0);
        assert_eq!(p.opts.voice.as_deref(), Some("zoey"));
        assert_eq!(p.opts.lang, "es");
        assert_eq!(p.tempo, SLOW_SPEED);

        let p = plan(&TtsCapabilities { speed: false }, base(None, 1.2), false);
        assert_eq!(p.tempo, 1.0);
    }

    #[tokio::test]
    async fn splits_tutor_messages_and_rejects_others() {
        let (pool, session) = setup().await;
        let tutor = messages::append(
            &pool,
            NewMessage::text(
                &session.id,
                Role::Tutor,
                "Nice to meet you, Mr. Smith! Where are you from?",
            ),
        )
        .await
        .unwrap();
        let (pack, said) = sentences(&pool, &tutor.id).await.unwrap();
        assert_eq!(pack.code, "en");
        assert_eq!(
            said,
            ["Nice to meet you, Mr. Smith!", "Where are you from?"]
        );

        let user = messages::append(&pool, NewMessage::text(&session.id, Role::User, "Hi"))
            .await
            .unwrap();
        assert!(matches!(
            sentences(&pool, &user.id).await,
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            sentences(&pool, "missing").await,
            Err(AppError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn slow_replay_plays_through_the_speaker() {
        use std::sync::{Arc, Mutex};

        use crate::audio::playback::Playback;
        use crate::tts::stub::StubTts;
        use crate::tutor::speech::{SentenceSink, Speaker};

        let speaker = Speaker::new(Playback::new(Arc::new(|_| {})));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let e2 = errors.clone();
        let p = plan(
            &TtsCapabilities { speed: false },
            TtsOptions::default(),
            true,
        );
        let turn = speaker.begin_turn_at_tempo(
            Arc::new(StubTts),
            p.opts,
            p.tempo,
            Arc::new(move |e| e2.lock().unwrap().push(e.to_string())),
        );
        turn.say("Where are you from?");
        drop(turn);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(speaker.is_playing(), "stretched clip queued");
        speaker.stop();
        assert!(errors.lock().unwrap().is_empty());
    }
}
