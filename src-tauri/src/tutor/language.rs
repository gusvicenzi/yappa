//! Per-language behavior. This is the single source of per-language data:
//! adding a target language means adding a `LanguagePack` here (plus its
//! tests, a flag and voices); no schema change and no logic change.
//!
//! Rust note: a `LanguagePack` is a `Copy` struct of `&'static` data compiled
//! into the binary, the Rust version of a frozen TS object literal.

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// What Yappa knows about a target language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguagePack {
    /// BCP-47 code stored in the DB as `target_lang`, e.g. "en" or "pt-BR".
    pub code: &'static str,
    /// Code Whisper understands: only the primary subtag ("pt" for "pt-BR").
    /// Whisper rejects region tags.
    pub whisper_lang: &'static str,
    /// Plain English name, e.g. "Portuguese". Compared with the learner's
    /// native language, so "Portuguese" for both pt-BR and a later pt-PT.
    pub name: &'static str,
    /// Name used inside prompts, with the variety: "Brazilian Portuguese".
    pub prompt_name: &'static str,
    /// The language's name for itself, shown in the UI: "Português".
    pub native_name: &'static str,
    /// Flag asset key for the UI (an ISO 3166 country code, e.g. "br").
    pub flag: &'static str,
    /// Lowercase words that end with a `.` without ending the sentence
    /// (used by the sentence splitter that feeds TTS).
    pub abbreviations: &'static [&'static str],
    /// True when ordinals are written with a dot ("am 3. Oktober"), so a dot
    /// after a 1–2 digit number doesn't end the sentence.
    pub ordinal_dot: bool,
    /// True when every noun is capitalized ("das Haus"): vocabulary lemmas
    /// and topics keep their case instead of being lowercased.
    pub capitalized_nouns: bool,
    /// Spoken by the voice preview (Settings → Tutor voice ▶).
    pub voice_sample: &'static str,
    /// Variety and register for the tutor prompt, e.g. "Use neutral Latin
    /// American Spanish." Empty for English, so its prompt is unchanged.
    pub tutor_notes: &'static str,
    /// This language's own `(pattern_key, description)` starter keys, on top
    /// of `SHARED_PATTERNS`. An entry with a shared key replaces the shared
    /// description with a language-specific one. Use `patterns()` to read.
    pub own_patterns: &'static [(&'static str, &'static str)],
    /// A worked example (learner message + expected JSON) for the analysis
    /// prompt. Keys used here must exist in `patterns()`.
    pub analysis_example: &'static str,
    /// TTS engine id used when the learner hasn't picked one for this
    /// language ("ollama" = Phonon, "system" = OS voices).
    pub preferred_tts: &'static str,
    /// BCP-47 locales of the OS voices that suit this language.
    pub system_voice_locales: &'static [&'static str],
    /// Ollama Phonon tag for this language. `None` for English, which uses
    /// the configured `tts.ollamaModel` (the Apache-2.0 `phonon`), and for
    /// languages Phonon doesn't speak. Gradium's non-English checkpoints are
    /// CC BY-NC 4.0 (non-commercial), so they are never the default engine
    /// and the learner pulls them on purpose.
    pub phonon_model: Option<&'static str>,
    /// Set when the `phonon_model` voice speaks another variety than the
    /// pack's, shown next to the engine in Settings so the learner knows.
    pub phonon_accent: Option<&'static str>,
}

/// Pattern keys that mean the same thing in every language. The model reuses
/// these keys so the same kind of mistake groups together across sessions;
/// the learner's own keys from the DB are listed before them. Descriptions
/// are generic; a pack can override one with its own wording.
///
/// `gender_agreement` is not here because English has no grammatical gender;
/// the packs that need it list it themselves.
pub const SHARED_PATTERNS: &[(&str, &str)] = &[
    ("verb_tense", "Choosing the right tense for the time"),
    ("verb_conjugation", "Verb forms for the subject and tense"),
    ("articles", "Articles"),
    ("prepositions", "Prepositions"),
    ("number_agreement", "Singular and plural agreement"),
    ("pronouns", "Pronouns"),
    ("word_order", "Word order"),
    ("word_choice", "Wrong word for the meaning (false friends)"),
    ("collocation", "Words that naturally go together"),
];

impl LanguagePack {
    /// Starter pattern keys for analysis: `SHARED_PATTERNS` (with this pack's
    /// overrides), then the pack's own keys.
    ///
    /// Rust note: Rust can't concatenate two `const` slices, so this returns
    /// a lazy iterator, like `[...shared, ...own]` evaluated on demand.
    /// Taking `self` by value (the struct is `Copy`) keeps the iterator free
    /// of borrows.
    pub fn patterns(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let own = self.own_patterns;
        let shared = SHARED_PATTERNS.iter().map(move |&(key, description)| {
            own.iter()
                .copied()
                .find(|(k, _)| *k == key)
                .unwrap_or((key, description))
        });
        let extra = own
            .iter()
            .copied()
            .filter(|(k, _)| !SHARED_PATTERNS.iter().any(|(s, _)| s == k));
        shared.chain(extra)
    }

    /// The starter description for `key`, if it is one of `patterns()`.
    pub fn pattern_description(self, key: &str) -> Option<&'static str> {
        self.patterns().find(|(k, _)| *k == key).map(|(_, d)| d)
    }
}

pub const ENGLISH: LanguagePack = LanguagePack {
    code: "en",
    whisper_lang: "en",
    name: "English",
    prompt_name: "English",
    native_name: "English",
    flag: "gb",
    abbreviations: &[
        "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "mt", "vs", "etc", "e.g", "i.e",
        "approx", "vol", "fig", "inc", "ltd", "co", "jan", "feb", "mar", "apr", "jun", "jul",
        "aug", "sep", "sept", "oct", "nov", "dec", "a.m", "p.m", "u.s", "u.k",
    ],
    ordinal_dot: false,
    capitalized_nouns: false,
    voice_sample: "Hi! I'm your English tutor. What would you like to talk about today?",
    tutor_notes: "",
    own_patterns: &[
        (
            "third_person_s",
            "Third-person -s in present simple (she likes, he doesn't)",
        ),
        (
            "subject_verb_agreement",
            "Subject-verb agreement (they are, there are)",
        ),
        (
            "verb_tense",
            "Choosing the right tense for the time (yesterday I went)",
        ),
        (
            "past_simple_form",
            "Past simple forms (went, didn't go, irregular verbs)",
        ),
        (
            "present_perfect",
            "Present perfect vs past simple (I have lived / I lived)",
        ),
        (
            "be_with_verb",
            "Extra or missing 'be' (I agree, she is tired)",
        ),
        (
            "question_form",
            "Question forms (do/does, word order in questions)",
        ),
        ("modal_verbs", "Modal verbs + base verb (can go, should do)"),
        (
            "verb_pattern",
            "Verb + -ing or to-infinitive (enjoy doing, want to do)",
        ),
        ("phrasal_verbs", "Phrasal verbs (look after, give up)"),
        ("articles", "Articles a / an / the"),
        ("prepositions", "Prepositions (in, on, at, to)"),
        (
            "plural_countable",
            "Plurals and countable/uncountable nouns",
        ),
        ("pronouns", "Pronouns (he/she/it, me/I, his/her)"),
        (
            "comparatives",
            "Comparatives and superlatives (bigger, the best)",
        ),
        ("word_order", "Word order (adjectives, adverbs, objects)"),
        (
            "word_choice",
            "Wrong word for the meaning (false friends, make/do)",
        ),
        (
            "collocation",
            "Words that naturally go together (take a photo)",
        ),
    ],
    analysis_example: r#"Example. Learner: "Last week I go to the beach with my friends and we swimmed a lot."
{"corrections":[{"kind":"grammar","original":"Last week I go","suggestion":"Last week I went","explanation":"'Last week' is in the past, so use the past simple: 'went'.","severity":2,"pattern_key":"verb_tense","pattern_description":"Choosing the right tense for the time"},{"kind":"grammar","original":"we swimmed","suggestion":"we swam","explanation":"'Swim' is irregular. The past simple is 'swam'.","severity":2,"pattern_key":"past_simple_form","pattern_description":"Past simple forms"}],"topics":[{"name":"beach trip","category":"travel"}],"vocabulary":[{"word":"week","lemma":"week","misused":false},{"word":"go","lemma":"go","misused":true},{"word":"beach","lemma":"beach","misused":false},{"word":"friends","lemma":"friend","misused":false},{"word":"swimmed","lemma":"swim","misused":true}]}"#,
    preferred_tts: "ollama",
    system_voice_locales: &["en-US", "en-GB"],
    phonon_model: None,
    phonon_accent: None,
};

pub const SPANISH: LanguagePack = LanguagePack {
    code: "es",
    whisper_lang: "es",
    name: "Spanish",
    prompt_name: "Spanish",
    native_name: "Español",
    flag: "es",
    abbreviations: &[
        "sr", "sra", "srta", "dr", "dra", "ud", "uds", "etc", "pág", "núm", "aprox", "av", "p.ej",
        "ee.uu",
    ],
    ordinal_dot: false,
    capitalized_nouns: false,
    voice_sample: "¡Hola! Vamos a practicar español juntos. ¿De qué te gustaría hablar hoy?",
    tutor_notes: "Use neutral Latin American Spanish: tú with the learner, and ustedes, never vosotros.",
    own_patterns: &[
        (
            "ser_estar",
            "Ser vs estar (soy de México, estoy cansado, la casa está en el centro)",
        ),
        ("por_para", "Por vs para (gracias por, es para ti)"),
        (
            "preterite_imperfect",
            "Preterite vs imperfect (fui ayer, iba cada día)",
        ),
        (
            "subjunctive",
            "Subjunctive after wishes, doubt and quiero que (quiero que vengas)",
        ),
        (
            "gender_agreement",
            "Gender agreement of articles and adjectives (la casa blanca)",
        ),
        (
            "number_agreement",
            "Singular and plural agreement (mis amigos, los libros rojos)",
        ),
        ("personal_a", "Personal a before people (veo a María)"),
        (
            "gustar_verbs",
            "Gustar-type verbs (me gustan los perros, le encanta)",
        ),
        ("reflexive_verbs", "Reflexive verbs (me levanto, se llama)"),
        (
            "object_pronouns",
            "Object pronouns and their place (lo veo, se lo di, dímelo)",
        ),
        ("articles", "Articles el / la / los / las / un / una"),
        (
            "verb_conjugation",
            "Verb endings for the subject and tense (tú hablas, ellos comieron)",
        ),
    ],
    analysis_example: r#"Example. Learner: "El sábado pasado yo voy a la playa con mi amigos y el agua estaba muy frío."
{"corrections":[{"kind":"grammar","original":"yo voy","suggestion":"fui","explanation":"'El sábado pasado' es una acción terminada en el pasado, así que usa el pretérito: 'fui'.","severity":2,"pattern_key":"verb_tense","pattern_description":"Choosing the right tense for the time"},{"kind":"grammar","original":"mi amigos","suggestion":"mis amigos","explanation":"'Amigos' es plural, así que el posesivo también va en plural: 'mis'.","severity":2,"pattern_key":"number_agreement","pattern_description":"Singular and plural agreement"},{"kind":"grammar","original":"muy frío","suggestion":"muy fría","explanation":"'Agua' es femenina (aunque se dice 'el agua'), así que el adjetivo va en femenino: 'fría'.","severity":1,"pattern_key":"gender_agreement","pattern_description":"Gender agreement of articles and adjectives"}],"topics":[{"name":"viaje a la playa","category":"travel"}],"vocabulary":[{"word":"sábado","lemma":"sábado","misused":false},{"word":"voy","lemma":"ir","misused":true},{"word":"playa","lemma":"playa","misused":false},{"word":"amigos","lemma":"amigo","misused":false},{"word":"agua","lemma":"agua","misused":false},{"word":"frío","lemma":"frío","misused":true}]}"#,
    preferred_tts: "system",
    // Latin American voices first (the tutor's variety), Spain last.
    system_voice_locales: &[
        "es-MX", "es-US", "es-419", "es-AR", "es-CO", "es-CL", "es-ES",
    ],
    phonon_model: Some("phonon:es"),
    phonon_accent: None,
};

pub const PORTUGUESE_BR: LanguagePack = LanguagePack {
    code: "pt-BR",
    whisper_lang: "pt",
    name: "Portuguese",
    prompt_name: "Brazilian Portuguese",
    native_name: "Português",
    flag: "br",
    abbreviations: &[
        "sr", "sra", "srta", "dr", "dra", "prof", "profa", "etc", "pág", "núm", "av", "p.ex",
        "v.ex", "aprox", "obs",
    ],
    ordinal_dot: false,
    capitalized_nouns: false,
    voice_sample: "Oi! Vamos praticar português juntos. Sobre o que você quer conversar hoje?",
    tutor_notes: "Use você with the learner; a gente is fine. Keep it colloquial but correct.",
    own_patterns: &[
        ("ser_estar", "Ser vs estar (sou do Brasil, estou cansado)"),
        (
            "preposition_contractions",
            "Prepositions joined with articles (no, na, do, pelo, ao)",
        ),
        (
            "preterite_imperfect",
            "Preterite vs imperfect (fui ontem, ia todo dia)",
        ),
        (
            "subjunctive",
            "Subjunctive, including the future subjunctive (espero que venha, quando eu puder)",
        ),
        (
            "personal_infinitive",
            "Personal infinitive (para nós irmos, antes de eles chegarem)",
        ),
        (
            "gender_agreement",
            "Gender agreement of articles and adjectives (a casa bonita)",
        ),
        (
            "number_agreement",
            "Singular and plural agreement (meus amigos, os livros novos)",
        ),
        (
            "object_pronouns",
            "Object pronouns and where they go (me chama, eu vi ele, te amo)",
        ),
        (
            "articles",
            "Articles o / a / os / as / um / uma, also before possessives and names",
        ),
        (
            "verb_prepositions",
            "Verbs that need a preposition: gosto de cozinhar, preciso de ajuda, penso em você",
        ),
        (
            "verb_conjugation",
            "Verb endings for the subject and tense (você fala, nós comemos)",
        ),
    ],
    analysis_example: r#"Example. Learner: "Sábado passado eu vou com meu amigos assistir um filme em o shopping, e o filme foi muito engraçada."
{"corrections":[{"kind":"grammar","original":"eu vou","suggestion":"eu fui","explanation":"'Sábado passado' é uma ação terminada no passado, então use o pretérito: 'fui'.","severity":2,"pattern_key":"verb_tense","pattern_description":"Choosing the right tense for the time"},{"kind":"grammar","original":"meu amigos","suggestion":"meus amigos","explanation":"'Amigos' está no plural, então o possessivo também vai no plural: 'meus'.","severity":2,"pattern_key":"number_agreement","pattern_description":"Singular and plural agreement"},{"kind":"grammar","original":"em o shopping","suggestion":"no shopping","explanation":"'Em' e 'o' se juntam e viram 'no'.","severity":1,"pattern_key":"preposition_contractions","pattern_description":"Prepositions joined with articles"},{"kind":"grammar","original":"muito engraçada","suggestion":"muito engraçado","explanation":"'Filme' é masculino, então o adjetivo também é masculino: 'engraçado'.","severity":1,"pattern_key":"gender_agreement","pattern_description":"Gender agreement of articles and adjectives"}],"topics":[{"name":"cinema com amigos","category":"hobbies"}],"vocabulary":[{"word":"sábado","lemma":"sábado","misused":false},{"word":"vou","lemma":"ir","misused":true},{"word":"amigos","lemma":"amigo","misused":false},{"word":"assistir","lemma":"assistir","misused":false},{"word":"filme","lemma":"filme","misused":false},{"word":"shopping","lemma":"shopping","misused":false},{"word":"engraçada","lemma":"engraçado","misused":true}]}"#,
    preferred_tts: "system",
    // Brazilian voices only: a European Portuguese voice would model the
    // wrong accent (pt-PT is a separate pack later, see D6).
    system_voice_locales: &["pt-BR"],
    // Gradium's Portuguese checkpoint has a European accent (heard on this
    // Mac); the tutor still writes Brazilian Portuguese.
    phonon_model: Some("phonon:pt"),
    phonon_accent: Some("European Portuguese accent"),
};

pub const ITALIAN: LanguagePack = LanguagePack {
    code: "it",
    whisper_lang: "it",
    name: "Italian",
    prompt_name: "Italian",
    native_name: "Italiano",
    flag: "it",
    abbreviations: &[
        "sig", "sigg", "dott", "dr", "prof", "ing", "avv", "ecc", "pag", "p.es", "ca",
    ],
    ordinal_dot: false,
    capitalized_nouns: false,
    voice_sample: "Ciao! Facciamo un po' di pratica di italiano insieme. Di cosa ti piacerebbe parlare oggi?",
    tutor_notes: "Use standard Italian and tu with the learner. Keep it natural and conversational.",
    own_patterns: &[
        (
            "articles",
            "Articles il / lo / l' / la / i / gli / le, also with possessives (la mia casa)",
        ),
        (
            "articulated_prepositions",
            "Prepositions joined with articles (al, nello, sul, dalla, degli)",
        ),
        (
            "auxiliary_essere_avere",
            "Essere or avere in compound tenses (sono andato, ho mangiato)",
        ),
        (
            "passato_prossimo_imperfetto",
            "Passato prossimo vs imperfetto (sono andato ieri, andavo ogni giorno)",
        ),
        (
            "past_participle_agreement",
            "Past participle agreement (siamo arrivate, li ho visti)",
        ),
        (
            "gender_agreement",
            "Gender agreement of articles and adjectives (la casa bianca)",
        ),
        (
            "number_agreement",
            "Singular and plural agreement (i miei amici, le case nuove)",
        ),
        (
            "subjunctive",
            "Congiuntivo after wishes, opinions and doubt (voglio che tu venga, penso che sia)",
        ),
        (
            "ci_ne_pronouns",
            "The pronouns ci and ne (ci vado, ne ho due)",
        ),
        (
            "object_pronouns",
            "Object pronouns and their place (lo vedo, glielo do, dimmelo)",
        ),
        ("reflexive_verbs", "Reflexive verbs (mi alzo, si chiama)"),
        (
            "verb_conjugation",
            "Verb endings for the subject and tense (tu parli, loro hanno mangiato)",
        ),
    ],
    analysis_example: r#"Example. Learner: "Sabato scorso ho andato a la spiaggia con i mio amici e l'acqua era molto freddo."
{"corrections":[{"kind":"grammar","original":"ho andato","suggestion":"sono andato","explanation":"'Andare' è un verbo di movimento e nel passato prossimo usa 'essere': 'sono andato'.","severity":2,"pattern_key":"auxiliary_essere_avere","pattern_description":"Essere or avere in compound tenses"},{"kind":"grammar","original":"a la spiaggia","suggestion":"alla spiaggia","explanation":"'A' e 'la' si uniscono e diventano 'alla'.","severity":1,"pattern_key":"articulated_prepositions","pattern_description":"Prepositions joined with articles"},{"kind":"grammar","original":"i mio amici","suggestion":"i miei amici","explanation":"'Amici' è plurale, quindi anche il possessivo va al plurale: 'miei'.","severity":2,"pattern_key":"number_agreement","pattern_description":"Singular and plural agreement"},{"kind":"grammar","original":"molto freddo","suggestion":"molto fredda","explanation":"'Acqua' è femminile, quindi l'aggettivo va al femminile: 'fredda'.","severity":1,"pattern_key":"gender_agreement","pattern_description":"Gender agreement of articles and adjectives"}],"topics":[{"name":"giornata al mare","category":"travel"}],"vocabulary":[{"word":"sabato","lemma":"sabato","misused":false},{"word":"andato","lemma":"andare","misused":true},{"word":"spiaggia","lemma":"spiaggia","misused":false},{"word":"amici","lemma":"amico","misused":false},{"word":"acqua","lemma":"acqua","misused":false},{"word":"freddo","lemma":"freddo","misused":true}]}"#,
    preferred_tts: "system",
    system_voice_locales: &["it-IT"],
    phonon_model: None,
    phonon_accent: None,
};

pub const GERMAN: LanguagePack = LanguagePack {
    code: "de",
    whisper_lang: "de",
    name: "German",
    prompt_name: "German",
    native_name: "Deutsch",
    flag: "de",
    abbreviations: &[
        "hr", "fr", "dr", "prof", "nr", "str", "st", "tel", "ca", "bzw", "usw", "evtl", "ggf",
        "inkl", "vgl", "sog", "mio", "mrd", "z.b", "d.h", "u.a", "z.t",
        // The lowercase letters of the spaced forms: "z. B.", "d. h.", "u. a."
        "z", "h", "a",
    ],
    ordinal_dot: true,
    capitalized_nouns: true,
    voice_sample: "Hallo! Lass uns zusammen Deutsch üben. Worüber möchtest du heute sprechen?",
    tutor_notes: "Use standard German as spoken in Germany and du with the learner. Keep it natural and conversational.",
    own_patterns: &[
        (
            "verb_second",
            "Verb in second place in main clauses (heute gehe ich, dann habe ich gegessen)",
        ),
        (
            "subordinate_word_order",
            "Verb at the end after dass, wenn, ob, weil (ich glaube, dass er krank ist)",
        ),
        (
            "preposition_case",
            "Case after prepositions (mit dem Bus, für den Freund, in die Stadt / in der Stadt)",
        ),
        (
            "accusative_dative",
            "Accusative or dative after verbs (ich sehe den Mann, ich helfe dem Mann)",
        ),
        (
            "gender_agreement",
            "Noun gender: der, die or das (das Haus, die Wohnung, mein Auto)",
        ),
        (
            "adjective_endings",
            "Adjective endings before nouns (ein kleiner Hund, das neue Auto)",
        ),
        (
            "auxiliary_haben_sein",
            "Haben or sein in the Perfekt (ich bin gegangen, ich habe gegessen)",
        ),
        (
            "past_participle",
            "Past participle forms (gegangen, gekauft, angerufen, not gegeht)",
        ),
        (
            "separable_verbs",
            "Separable verbs (ich stehe um sieben auf, ich rufe dich an)",
        ),
        (
            "plural_forms",
            "Noun plurals (die Kinder, zwei Bücher, die Autos)",
        ),
        ("negation", "Nicht vs kein (ich habe kein Auto)"),
        (
            "reflexive_verbs",
            "Reflexive verbs (ich freue mich, ich ziehe mir die Schuhe an)",
        ),
        (
            "subjunctive",
            "Konjunktiv II for wishes and polite requests (ich hätte gern, ich würde gehen)",
        ),
        (
            "articles",
            "Missing or extra articles (ich bin Lehrer, ich fahre in die Schweiz)",
        ),
        (
            "verb_conjugation",
            "Verb endings for the subject and tense (du sprichst, er fährt, wir waren)",
        ),
    ],
    // The verb-last mistake uses "dass": main-clause order after "weil" is
    // common in spoken German, so it makes a poor example of an error.
    analysis_example: r#"Example. Learner: "Am Samstag ich bin mit meine Freunde ins Kino gegangen. Ich finde, dass der Film war super, und danach haben wir nach Hause gefahren."
{"corrections":[{"kind":"grammar","original":"Am Samstag ich bin","suggestion":"Am Samstag bin ich","explanation":"Im Hauptsatz steht das Verb an zweiter Stelle: 'Am Samstag bin ich'.","severity":2,"pattern_key":"verb_second","pattern_description":"Verb in second place in main clauses"},{"kind":"grammar","original":"mit meine Freunde","suggestion":"mit meinen Freunden","explanation":"Nach 'mit' kommt immer der Dativ: 'mit meinen Freunden'.","severity":2,"pattern_key":"preposition_case","pattern_description":"Case after prepositions"},{"kind":"grammar","original":"dass der Film war super","suggestion":"dass der Film super war","explanation":"Nach 'dass' steht das Verb am Ende: 'dass der Film super war'.","severity":2,"pattern_key":"subordinate_word_order","pattern_description":"Verb at the end after dass, wenn, ob, weil"},{"kind":"grammar","original":"haben wir nach Hause gefahren","suggestion":"sind wir nach Hause gefahren","explanation":"'Fahren' ist hier eine Bewegung zu einem Ziel und bildet das Perfekt mit 'sein'.","severity":2,"pattern_key":"auxiliary_haben_sein","pattern_description":"Haben or sein in the Perfekt"}],"topics":[{"name":"Kinoabend","category":"hobbies"}],"vocabulary":[{"word":"Samstag","lemma":"Samstag","misused":false},{"word":"Freunde","lemma":"Freund","misused":true},{"word":"Kino","lemma":"Kino","misused":false},{"word":"gegangen","lemma":"gehen","misused":false},{"word":"Film","lemma":"Film","misused":false},{"word":"super","lemma":"super","misused":false},{"word":"gefahren","lemma":"fahren","misused":true}]}"#,
    preferred_tts: "system",
    system_voice_locales: &["de-DE"],
    phonon_model: Some("phonon:de"),
    phonon_accent: None,
};

/// Target languages Yappa supports today.
pub const SUPPORTED: &[LanguagePack] = &[ENGLISH, SPANISH, PORTUGUESE_BR, ITALIAN, GERMAN];

pub fn pack(code: &str) -> Option<LanguagePack> {
    SUPPORTED.iter().copied().find(|p| p.code == code)
}

/// Like `pack`, but an unsupported code is an error. Use this wherever a
/// stored `target_lang` drives behavior, so a bad row fails loudly instead of
/// quietly behaving like English.
pub fn require(code: &str) -> AppResult<LanguagePack> {
    pack(code)
        .ok_or_else(|| AppError::Invalid(format!("target language '{code}' isn't supported yet")))
}

/// A supported language, as the UI shows it (`list_languages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageInfo {
    pub code: &'static str,
    pub name: &'static str,
    pub native_name: &'static str,
    pub flag: &'static str,
}

impl From<LanguagePack> for LanguageInfo {
    fn from(p: LanguagePack) -> Self {
        Self {
            code: p.code,
            name: p.name,
            native_name: p.native_name,
            flag: p.flag,
        }
    }
}

pub fn list() -> Vec<LanguageInfo> {
    SUPPORTED.iter().copied().map(LanguageInfo::from).collect()
}

/// English name for any language code, for describing the learner's native
/// language in prompts. Unknown or "und" (undetermined) codes return `None`.
pub fn display_name(code: &str) -> Option<&'static str> {
    let name = match code {
        "en" => "English",
        "pt" => "Portuguese",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "nl" => "Dutch",
        "pl" => "Polish",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "tr" => "Turkish",
        "ar" => "Arabic",
        "hi" => "Hindi",
        "zh" => "Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "vi" => "Vietnamese",
        "id" => "Indonesian",
        _ => return None,
    };
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_key(key: &str) -> bool {
        !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    }

    #[test]
    fn finds_english() {
        assert_eq!(pack("en"), Some(ENGLISH));
        assert_eq!(pack("xx"), None);
        assert_eq!(require("xx").unwrap_err().kind(), "invalid");
        assert_eq!(display_name("pt"), Some("Portuguese"));
        assert_eq!(display_name("und"), None);
    }

    #[test]
    fn shared_patterns_are_valid_keys() {
        for (key, description) in SHARED_PATTERNS {
            assert!(is_key(key), "{key}");
            assert!(!description.is_empty());
        }
    }

    #[test]
    fn patterns_are_shared_first_with_overrides_then_own() {
        let keys: Vec<_> = ENGLISH.patterns().map(|(k, _)| k).collect();
        let shared: Vec<_> = SHARED_PATTERNS.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys[..shared.len()], shared[..]);
        // The English wording replaces the generic one, and is listed once.
        assert_eq!(
            ENGLISH.pattern_description("articles"),
            Some("Articles a / an / the")
        );
        assert_eq!(keys.iter().filter(|k| **k == "articles").count(), 1);
        // A shared key English doesn't override keeps the generic text.
        assert_eq!(
            ENGLISH.pattern_description("number_agreement"),
            Some("Singular and plural agreement")
        );
        assert!(keys.contains(&"third_person_s"));
        assert_eq!(ENGLISH.pattern_description("nope"), None);
    }

    /// Rules every pack must follow. A new pack gets these for free.
    #[test]
    fn pack_invariants() {
        for (i, p) in SUPPORTED.iter().enumerate() {
            assert!(
                SUPPORTED[..i].iter().all(|q| q.code != p.code),
                "duplicate code {}",
                p.code
            );
            // Whisper takes only the primary subtag, which starts the code.
            assert!(
                p.whisper_lang.len() == 2 && p.whisper_lang.chars().all(|c| c.is_ascii_lowercase()),
                "{}: whisper_lang {}",
                p.code,
                p.whisper_lang
            );
            assert_eq!(p.code.split('-').next(), Some(p.whisper_lang), "{}", p.code);
            for field in [
                p.name,
                p.prompt_name,
                p.native_name,
                p.voice_sample,
                p.preferred_tts,
            ] {
                assert!(!field.is_empty(), "{}: empty field", p.code);
            }
            assert!(
                p.flag.len() == 2 && p.flag.chars().all(|c| c.is_ascii_lowercase()),
                "{}: flag {}",
                p.code,
                p.flag
            );
            assert!(!p.system_voice_locales.is_empty(), "{}", p.code);
            for a in p.abbreviations {
                assert_eq!(*a, a.to_lowercase(), "{}: abbreviation {a}", p.code);
                assert!(!a.ends_with('.'), "{}: abbreviation {a}", p.code);
            }
            // Notes are a sentence the prompt can append, or nothing.
            assert!(
                p.tutor_notes.is_empty() || p.tutor_notes.ends_with('.'),
                "{}",
                p.code
            );

            let mut seen = Vec::new();
            for (key, description) in p.own_patterns {
                assert!(is_key(key), "{}: {key}", p.code);
                assert!(!description.is_empty(), "{}: {key}", p.code);
                assert!(!seen.contains(key), "{}: duplicate {key}", p.code);
                seen.push(key);
            }

            let json_start = p.analysis_example.find('{').unwrap();
            let example: serde_json::Value =
                serde_json::from_str(&p.analysis_example[json_start..]).unwrap();
            for c in example["corrections"].as_array().unwrap() {
                let key = c["pattern_key"].as_str().unwrap();
                assert!(
                    p.pattern_description(key).is_some(),
                    "{}: example key {key} not in patterns()",
                    p.code
                );
            }
        }
    }

    #[test]
    fn spanish_has_its_own_keys_and_wording() {
        assert_eq!(pack("es"), Some(SPANISH));
        let keys: Vec<_> = SPANISH.patterns().map(|(k, _)| k).collect();
        for key in [
            "ser_estar",
            "por_para",
            "preterite_imperfect",
            "subjunctive",
            "gender_agreement",
            "personal_a",
            "gustar_verbs",
            "reflexive_verbs",
            "object_pronouns",
        ] {
            assert!(keys.contains(&key), "{key}");
        }
        assert_eq!(
            SPANISH.pattern_description("articles"),
            Some("Articles el / la / los / las / un / una")
        );
        assert!(!keys.contains(&"third_person_s"), "no English keys");
        assert!(SPANISH.tutor_notes.contains("vosotros"));
        assert_eq!(SPANISH.preferred_tts, "system");
        assert!(SPANISH.system_voice_locales[0].starts_with("es-"));
    }

    #[test]
    fn brazilian_portuguese_has_its_own_keys_and_variety() {
        assert_eq!(pack("pt-BR"), Some(PORTUGUESE_BR));
        assert_eq!(pack("pt"), None, "only the Brazilian variety ships");
        assert_eq!(PORTUGUESE_BR.whisper_lang, "pt");
        assert_eq!(PORTUGUESE_BR.prompt_name, "Brazilian Portuguese");
        let keys: Vec<_> = PORTUGUESE_BR.patterns().map(|(k, _)| k).collect();
        for key in [
            "ser_estar",
            "preposition_contractions",
            "preterite_imperfect",
            "subjunctive",
            "personal_infinitive",
            "gender_agreement",
            "object_pronouns",
            "verb_prepositions",
        ] {
            assert!(keys.contains(&key), "{key}");
        }
        assert!(!keys.contains(&"por_para"), "no Spanish keys");
        assert!(PORTUGUESE_BR.tutor_notes.contains("você"));
        assert_eq!(PORTUGUESE_BR.system_voice_locales, ["pt-BR"]);
    }

    #[test]
    fn italian_has_its_own_keys() {
        assert_eq!(pack("it"), Some(ITALIAN));
        let keys: Vec<_> = ITALIAN.patterns().map(|(k, _)| k).collect();
        for key in [
            "articulated_prepositions",
            "auxiliary_essere_avere",
            "passato_prossimo_imperfetto",
            "past_participle_agreement",
            "gender_agreement",
            "subjunctive",
            "ci_ne_pronouns",
            "object_pronouns",
            "reflexive_verbs",
        ] {
            assert!(keys.contains(&key), "{key}");
        }
        assert!(
            ITALIAN
                .pattern_description("articles")
                .unwrap()
                .contains("gli")
        );
        assert!(!keys.contains(&"ser_estar"), "no Spanish keys");
        assert_eq!(ITALIAN.system_voice_locales, ["it-IT"]);
    }

    #[test]
    fn german_has_its_own_keys() {
        assert_eq!(pack("de"), Some(GERMAN));
        assert_eq!(display_name("de"), Some(GERMAN.name));
        let keys: Vec<_> = GERMAN.patterns().map(|(k, _)| k).collect();
        for key in [
            "verb_second",
            "subordinate_word_order",
            "preposition_case",
            "accusative_dative",
            "gender_agreement",
            "adjective_endings",
            "auxiliary_haben_sein",
            "past_participle",
            "separable_verbs",
            "plural_forms",
            "negation",
            "reflexive_verbs",
            "subjunctive",
        ] {
            assert!(keys.contains(&key), "{key}");
        }
        assert!(!keys.contains(&"auxiliary_essere_avere"), "no Italian keys");
        assert!(GERMAN.tutor_notes.contains("du with the learner"));
        assert_eq!(GERMAN.system_voice_locales, ["de-DE"]);
    }

    #[test]
    fn lists_supported_languages_for_the_ui() {
        let json = serde_json::to_value(list()).unwrap();
        assert_eq!(
            json[0],
            serde_json::json!({
                "code": "en",
                "name": "English",
                "nativeName": "English",
                "flag": "gb",
            })
        );
        assert_eq!(json[1]["nativeName"], "Español");
        assert_eq!(json[2]["code"], "pt-BR");
        assert_eq!(json[3]["nativeName"], "Italiano");
        assert_eq!(json[4]["nativeName"], "Deutsch");
    }
}
