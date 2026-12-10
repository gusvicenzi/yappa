// Fake backend for the showcase page (see main.tsx). Everything here is
// invented sample data, shaped like the Rust IPC types in src/lib/ipc.ts.
import type {
  AppInfo,
  Correction,
  HardwareCheck,
  Message,
  MessageWord,
  ModelStatus,
  Profile,
  ProgressSummary,
  Session,
  SessionListItem,
  Settings,
  SupportedLanguage,
  TtsInfo,
} from "../lib/ipc";

const MIN = 60_000;
const ago = (minutes: number) => new Date(Date.now() - minutes * MIN).toISOString();
const DAY = 24 * 60;

const LANGUAGES: SupportedLanguage[] = [
  { code: "en", name: "English", nativeName: "English", flag: "gb" },
  { code: "es", name: "Spanish", nativeName: "Español", flag: "es" },
  { code: "pt-BR", name: "Portuguese", nativeName: "Português", flag: "br" },
  { code: "it", name: "Italian", nativeName: "Italiano", flag: "it" },
  { code: "de", name: "German", nativeName: "Deutsch", flag: "de" },
];

let settings: Settings = {
  engines: { llm: "ollama", stt: "whisper", tts: "ollama" },
  llm: { model: "gemma4:12b", ollamaUrl: "http://localhost:11434" },
  stt: {
    whisperModel: "whisper-small.en",
    modelByLang: { es: "whisper-small", it: "whisper-small" },
  },
  tts: {
    ollamaModel: "phonon",
    engineByLang: { en: "ollama", es: "macos", it: "macos" },
    voiceByLang: { es: "Paulina", it: "Alice" },
    speed: 1,
    autoSpeak: true,
  },
  patterns: { improvingAfter: 3, masteredAfter: 8, minWords: 3 },
  vad: {
    startThreshold: 0.5,
    endThreshold: 0.35,
    minSpeechMs: 250,
    endSilenceMs: 900,
    maxSpeechMs: 30000,
    handsFree: true,
    bargeIn: true,
    bargeInThreshold: 0.8,
    bargeInMs: 300,
  },
  setup: { completed: true, preset: "balanced", tutorialSeen: true },
  audio: { inputDevice: null },
  analysis: { explanationLanguage: "auto" },
  tutor: { creativity: 3 },
  ui: { language: "system" },
};

let profile: Profile = {
  id: "p1",
  displayName: "Ana",
  nativeLang: "pt",
  targetLang: "en",
  cefrLevel: "B1",
  createdAt: ago(40 * DAY),
};

const learnerLanguages = [
  {
    profileId: "p1",
    targetLang: "en",
    cefrLevel: "B1",
    addedAt: ago(40 * DAY),
    lastUsedAt: ago(5),
  },
  {
    profileId: "p1",
    targetLang: "es",
    cefrLevel: "A2",
    addedAt: ago(20 * DAY),
    lastUsedAt: ago(DAY),
  },
  {
    profileId: "p1",
    targetLang: "it",
    cefrLevel: "A1",
    addedAt: ago(6 * DAY),
    lastUsedAt: ago(3 * DAY),
  },
] as const;

// ---- Conversations ---------------------------------------------------------

interface Turn {
  role: "user" | "tutor";
  text: string;
  /** Words Whisper was unsure about (shown dimmed in the chat). */
  unsure?: string[];
}

interface Chat {
  id: string;
  lang: string;
  startedMinutesAgo: number;
  ended: boolean;
  summary: string | null;
  turns: Turn[];
  corrections: Record<number, Omit<Correction, "id" | "messageId" | "createdAt">[]>;
}

const CHATS: Chat[] = [
  {
    id: "s-en-1",
    lang: "en",
    startedMinutesAgo: 14,
    ended: false,
    summary: null,
    turns: [
      { role: "tutor", text: "Hi Ana! How was your weekend?" },
      {
        role: "user",
        text: "Hi! My weekend was great, I go to the beach with my friends.",
      },
      { role: "tutor", text: "That sounds lovely! Which beach did you visit?" },
      {
        role: "user",
        text: "We went to Ilhabela. The water was very cold but we enjoyed so much.",
        unsure: ["Ilhabela."],
      },
      { role: "tutor", text: "Ilhabela is beautiful! What was your favorite part of the trip?" },
      {
        role: "user",
        text: "I think the best part was when we cooked a barbecue on the sand.",
      },
      { role: "tutor", text: "A barbecue on the beach sounds perfect! What did you grill?" },
      {
        role: "user",
        text: "We grilled chicken and some vegetables, and my friend brought a guitar.",
      },
      { role: "tutor", text: "How fun! Does your friend play the guitar well?" },
    ],
    corrections: {
      1: [
        {
          kind: "grammar",
          original: "I go to the beach",
          suggestion: "I went to the beach",
          explanation: "You're talking about the weekend, which is over, so use the past simple.",
          severity: 2,
          patternKey: "past-simple-regular-irregular",
        },
      ],
      3: [
        {
          kind: "naturalness",
          original: "we enjoyed so much",
          suggestion: "we enjoyed it a lot",
          explanation:
            "“Enjoy” needs an object in English. “We enjoyed it a lot” or “we had a great time” both sound natural.",
          severity: 1,
          patternKey: "missing-object",
        },
      ],
      5: [
        {
          kind: "vocabulary",
          original: "cooked a barbecue",
          suggestion: "had a barbecue",
          explanation: "You “have” or “make” a barbecue; “cook” is used for the food itself.",
          severity: 1,
          patternKey: "collocations",
        },
      ],
    },
  },
  {
    id: "s-en-2",
    lang: "en",
    startedMinutesAgo: DAY + 30,
    ended: true,
    summary:
      "Ana practiced ordering at a restaurant and talked about her favorite dishes. She used the past simple well, but still mixed up “make” and “do” twice. Next time, try describing a meal you cooked recently.",
    turns: [
      {
        role: "tutor",
        text: "Welcome! Imagine we're at a restaurant. What would you like to order?",
      },
      { role: "user", text: "I would like the grilled salmon, please." },
      { role: "tutor", text: "Great choice! Would you like anything to drink with it?" },
      {
        role: "user",
        text: "Yes, a sparkling water. And I want to do a reservation for tomorrow.",
      },
      { role: "tutor", text: "Of course! For how many people is the reservation?" },
    ],
    corrections: {
      3: [
        {
          kind: "vocabulary",
          original: "do a reservation",
          suggestion: "make a reservation",
          explanation: "We say “make a reservation”. “Do” is used for tasks, like “do the dishes”.",
          severity: 2,
          patternKey: "make-vs-do",
        },
      ],
    },
  },
  {
    id: "s-en-3",
    lang: "en",
    startedMinutesAgo: 3 * DAY,
    ended: true,
    summary: "A short chat about hobbies: Ana plays volleyball and is learning to cook.",
    turns: [
      { role: "tutor", text: "Hello! What do you like to do in your free time?" },
      { role: "user", text: "I like to play volleyball with my friends on Saturdays." },
      { role: "tutor", text: "Nice! How long have you been playing?" },
    ],
    corrections: {},
  },
  {
    id: "s-es-1",
    lang: "es",
    startedMinutesAgo: DAY + 120,
    ended: true,
    summary:
      "Ana habló de su familia y de su ciudad. Usó bien el presente, pero falló la concordancia de género una vez. La próxima vez, intenta describir tu casa.",
    turns: [
      { role: "tutor", text: "¡Hola Ana! ¿Cómo estás hoy?" },
      { role: "user", text: "Hola! Yo estoy bien, gracias. Y tú?" },
      { role: "tutor", text: "¡Muy bien, gracias! ¿Me puedes hablar un poco de tu familia?" },
      {
        role: "user",
        text: "Mi familia es grande. Yo tengo dos hermanos y mi madre es muy simpática.",
      },
      { role: "tutor", text: "¡Qué bonito! ¿Dónde vive tu familia?" },
      { role: "user", text: "Ellos viven en São Paulo. La ciudad es muy grande y ruidoso." },
      { role: "tutor", text: "Entiendo. ¿Te gusta vivir en una ciudad tan grande?" },
    ],
    corrections: {
      5: [
        {
          kind: "grammar",
          original: "muy grande y ruidoso",
          suggestion: "muy grande y ruidosa",
          explanation:
            "“Ruidoso” describe “la ciudad”, que es femenino, así que debe ser “ruidosa”.",
          severity: 2,
          patternKey: "gender-agreement",
        },
      ],
    },
  },
  {
    id: "s-it-1",
    lang: "it",
    startedMinutesAgo: 3 * DAY + 60,
    ended: true,
    summary:
      "Prima conversazione in italiano: Ana si è presentata e ha parlato del suo lavoro. Ottimo inizio!",
    turns: [
      { role: "tutor", text: "Ciao! Come ti chiami?" },
      { role: "user", text: "Ciao, mi chiamo Ana. Sono brasiliana." },
      { role: "tutor", text: "Piacere, Ana! Che lavoro fai?" },
    ],
    corrections: {},
  },
];

const msgId = (chat: Chat, i: number) => `${chat.id}-m${i}`;

function words(text: string, unsure: string[] = []) {
  return text.split(" ").map((w) => ({
    text: w,
    confidence: unsure.includes(w) ? 0.46 : 0.93,
  }));
}

function messagesOf(chat: Chat): Message[] {
  return chat.turns.map((t, i) => ({
    id: msgId(chat, i),
    sessionId: chat.id,
    seq: i,
    role: t.role,
    text: t.text,
    audioPath: null,
    sttEngine: t.role === "user" ? "whisper" : null,
    sttAvgConfidence: t.role === "user" ? 0.9 : null,
    latencyMs: t.role === "tutor" ? 850 : null,
    analysisStatus: t.role === "user" ? "done" : "none",
    createdAt: ago(chat.startedMinutesAgo - i),
  }));
}

function wordsOf(chat: Chat): MessageWord[] {
  return chat.turns.flatMap((t, i) =>
    t.role !== "user"
      ? []
      : words(t.text, t.unsure).map((w, idx) => ({
          messageId: msgId(chat, i),
          idx,
          word: w.text,
          startMs: idx * 320,
          endMs: idx * 320 + 300,
          confidence: w.confidence,
        })),
  );
}

function correctionsOf(chat: Chat): Correction[] {
  return Object.entries(chat.corrections).flatMap(([i, list]) =>
    list.map((c, n) => ({
      ...c,
      id: `${chat.id}-c${i}-${n}`,
      messageId: msgId(chat, Number(i)),
      createdAt: ago(chat.startedMinutesAgo - Number(i)),
    })),
  );
}

function sessionItem(chat: Chat): SessionListItem {
  return {
    id: chat.id,
    targetLang: chat.lang,
    startedAt: ago(chat.startedMinutesAgo),
    endedAt: chat.ended ? ago(chat.startedMinutesAgo - 10) : null,
    llmModel: "gemma4:12b",
    messageCount: chat.turns.length,
    firstUserText: chat.turns.find((t) => t.role === "user")?.text ?? null,
    summary: chat.summary,
    archivedAt: null,
  };
}

function sessionOf(chat: Chat): Session {
  return {
    id: chat.id,
    profileId: "p1",
    targetLang: chat.lang,
    scenario: null,
    llmProvider: "ollama",
    llmModel: "gemma4:12b",
    startedAt: ago(chat.startedMinutesAgo),
    endedAt: null,
    summary: chat.summary,
    archivedAt: null,
  };
}

// ---- Progress --------------------------------------------------------------

/** Practice minutes per day, going back from today (0 = no session). */
function recentSessions(pattern: number[]): ProgressSummary["recentSessions"] {
  return pattern.flatMap((n, i) =>
    n === 0 ? [] : [{ startedAt: ago((pattern.length - 1 - i) * DAY + 90), messages: n }],
  );
}

const PROGRESS: Record<string, ProgressSummary> = {
  en: {
    totals: { sessions: 23, messages: 318, corrections: 74, words: 412, patternsMastered: 3 },
    patterns: [
      {
        key: "past_simple_form",
        description: "Past simple instead of present when telling a story",
        occurrences: 14,
        status: "improving",
        lastSeen: ago(14),
      },
      {
        key: "word_choice",
        description: "Confusing “make” and “do”",
        occurrences: 9,
        status: "active",
        lastSeen: ago(DAY + 30),
      },
      {
        key: "missing-object",
        description: "Leaving out the object after verbs like “enjoy”",
        occurrences: 6,
        status: "active",
        lastSeen: ago(14),
      },
      {
        key: "articles",
        description: "Dropping “the” before specific nouns",
        occurrences: 8,
        status: "improving",
        lastSeen: ago(3 * DAY),
      },
      {
        key: "third_person_s",
        description: "Third-person -s (“she play” → “she plays”)",
        occurrences: 11,
        status: "mastered",
        lastSeen: ago(12 * DAY),
      },
      {
        key: "prepositions",
        description: "Prepositions of time (“in Monday” → “on Monday”)",
        occurrences: 7,
        status: "mastered",
        lastSeen: ago(16 * DAY),
      },
    ],
    topics: [
      { name: "Travel", category: "daily life", sessions: 7, mentions: 21 },
      { name: "Food & restaurants", category: "daily life", sessions: 5, mentions: 16 },
      { name: "Hobbies", category: "free time", sessions: 4, mentions: 12 },
      { name: "Work", category: "career", sessions: 4, mentions: 9 },
      { name: "Family", category: "people", sessions: 3, mentions: 7 },
    ],
    recentWords: [
      { lemma: "grill", timesUsed: 3, timesMisused: 0 },
      { lemma: "reservation", timesUsed: 4, timesMisused: 2 },
      { lemma: "sparkling", timesUsed: 2, timesMisused: 0 },
      { lemma: "barbecue", timesUsed: 3, timesMisused: 1 },
      { lemma: "sunscreen", timesUsed: 1, timesMisused: 0 },
      { lemma: "itinerary", timesUsed: 2, timesMisused: 0 },
      { lemma: "delayed", timesUsed: 2, timesMisused: 1 },
      { lemma: "rehearse", timesUsed: 1, timesMisused: 0 },
    ],
    recentSessions: recentSessions([
      0, 2, 0, 6, 8, 0, 0, 5, 0, 10, 12, 0, 4, 0, 0, 7, 9, 0, 11, 0, 6, 0, 0, 14, 9, 0, 12, 0, 10,
      12,
    ]),
  },
  es: {
    totals: { sessions: 8, messages: 96, corrections: 31, words: 140, patternsMastered: 0 },
    patterns: [
      {
        key: "gender_agreement",
        description: "Gender agreement between nouns and adjectives",
        occurrences: 7,
        status: "active",
        lastSeen: ago(DAY + 120),
      },
      {
        key: "ser_estar",
        description: "Choosing between “ser” and “estar”",
        occurrences: 5,
        status: "active",
        lastSeen: ago(DAY + 120),
      },
    ],
    topics: [
      { name: "Family", category: "people", sessions: 3, mentions: 9 },
      { name: "City life", category: "daily life", sessions: 2, mentions: 5 },
    ],
    recentWords: [
      { lemma: "ruidoso", timesUsed: 2, timesMisused: 1 },
      { lemma: "simpático", timesUsed: 1, timesMisused: 0 },
    ],
    recentSessions: recentSessions([
      0, 0, 0, 0, 3, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 8, 0, 0,
    ]),
  },
  it: {
    totals: { sessions: 2, messages: 14, corrections: 3, words: 22, patternsMastered: 0 },
    patterns: [],
    topics: [{ name: "Introductions", category: "people", sessions: 2, mentions: 4 }],
    recentWords: [{ lemma: "brasiliana", timesUsed: 1, timesMisused: 0 }],
    recentSessions: recentSessions([
      0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 6, 0, 0,
    ]),
  },
};

// ---- Models ----------------------------------------------------------------

const MIT = {
  id: "mit",
  name: "MIT",
  url: "https://opensource.org/license/mit",
  summary: "Permissive: use, copy and modify freely.",
};

const MODELS: ModelStatus[] = [
  {
    id: "whisper-small.en",
    kind: "stt",
    name: "Whisper small (English)",
    description: "Fast and accurate for English.",
    languages: ["en"],
    fileName: "ggml-small.en.bin",
    sizeBytes: 487_614_201,
    sha256: "",
    license: MIT,
    installed: true,
    installedAt: ago(30 * DAY),
  },
  {
    id: "whisper-small",
    kind: "stt",
    name: "Whisper small (multilingual)",
    description: "Good for Spanish, Portuguese, Italian and German.",
    languages: ["en", "es", "pt-BR", "it", "de"],
    fileName: "ggml-small.bin",
    sizeBytes: 487_601_967,
    sha256: "",
    license: MIT,
    installed: true,
    installedAt: ago(19 * DAY),
  },
  {
    id: "whisper-large-v3-turbo",
    kind: "stt",
    name: "Whisper large v3 turbo",
    description: "Best accuracy; needs about 3 GB of memory.",
    languages: ["en", "es", "pt-BR", "it", "de"],
    fileName: "ggml-large-v3-turbo.bin",
    sizeBytes: 1_624_555_275,
    sha256: "",
    license: MIT,
    installed: false,
    installedAt: null,
  },
  {
    id: "silero-vad",
    kind: "vad",
    name: "Silero VAD",
    description: "Detects when you start and stop talking (hands-free).",
    languages: [],
    fileName: "silero_vad.onnx",
    sizeBytes: 2_327_524,
    sha256: "",
    license: MIT,
    installed: true,
    installedAt: ago(30 * DAY),
  },
];

const HARDWARE: HardwareCheck = {
  hardware: {
    chip: "Apple M3 Pro",
    arch: "aarch64",
    totalMemoryBytes: 36 * 1024 ** 3,
    physicalCores: 11,
    logicalCores: 11,
    gpuSpeech: true,
  },
  recommended: "balanced",
  presets: [
    {
      id: "light",
      name: "Light",
      description: "Small models. Fastest, lowest memory.",
      whisperModel: "whisper-base.en",
      whisperMultilingual: "whisper-base",
      llmMaxBillions: 4,
      suggestedLlm: "gemma3:4b",
    },
    {
      id: "balanced",
      name: "Balanced",
      description: "A good mix of speed and quality for most Macs.",
      whisperModel: "whisper-small.en",
      whisperMultilingual: "whisper-small",
      llmMaxBillions: 12,
      suggestedLlm: "gemma4:12b",
    },
    {
      id: "quality",
      name: "Quality",
      description: "Largest models. Best answers, needs plenty of memory.",
      whisperModel: "whisper-large-v3-turbo",
      whisperMultilingual: "whisper-large-v3-turbo",
      llmMaxBillions: 30,
      suggestedLlm: "gemma4:27b",
    },
  ],
  llmError: null,
};

const LLM_MODELS = [
  { name: "gemma4:12b", sizeBytes: 8_100_000_000, family: "gemma4", parameterSize: "12B" },
  { name: "gemma3:4b", sizeBytes: 3_300_000_000, family: "gemma3", parameterSize: "4B" },
  { name: "qwen3:8b", sizeBytes: 5_200_000_000, family: "qwen3", parameterSize: "8B" },
];

function ttsInfo(lang: string): TtsInfo {
  const macos = { id: "macos", name: "macOS voice", accentNote: null };
  const phonon = { id: "ollama", name: "Phonon (local)", accentNote: null };
  const names: Record<string, string[]> = {
    en: ["Samantha", "Ava (Premium)", "Daniel"],
    es: ["Paulina", "Mónica"],
    it: ["Alice", "Federica"],
    "pt-BR": ["Luciana"],
    de: ["Anna"],
  };
  return {
    engine: settings.tts.engineByLang[lang] ?? (lang === "en" ? "ollama" : "macos"),
    engines: lang === "en" ? [phonon, macos] : [macos],
    speed: false,
    voices: (names[lang] ?? []).map((n) => ({ id: n, name: n })),
    error: null,
  };
}

/** Answer after a moment, like a local model. */
const later = <T>(value: T) => new Promise<T>((done) => setTimeout(() => done(value), 700));

// ---- Command router --------------------------------------------------------

export function handle(cmd: string, args: Record<string, unknown>, screen: string | null): unknown {
  if (screen === "wizard") {
    settings = {
      ...settings,
      setup: { completed: false, preset: null, tutorialSeen: false },
      llm: { ...settings.llm, model: null },
    };
    profile = { ...profile, nativeLang: "und" };
  }
  if (screen === "tutorial" && cmd === "get_settings") {
    settings = { ...settings, setup: { ...settings.setup, tutorialSeen: false } };
  }
  const chatById = (id: unknown) => CHATS.find((c) => c.id === id);

  switch (cmd) {
    case "get_system_language":
      // `?lang=pt-BR` shows the interface in Portuguese.
      return new URLSearchParams(location.search).get("lang") === "pt-BR" ? "pt-BR" : "en";
    case "get_app_info":
      return {
        version: "0.1.0",
        dataDir: "~/Library/Application Support/app.yappa",
        dbPath: "~/Library/Application Support/app.yappa/yappa.db",
        engines: settings.engines,
        profile,
      } satisfies AppInfo;
    case "get_settings":
      return settings;
    case "update_settings":
      settings = args.settings as Settings;
      return settings;
    case "list_llm_models":
      return LLM_MODELS;
    case "check_llm":
      return { provider: "ollama", reachable: true, modelCount: LLM_MODELS.length, error: null };
    case "run_hardware_check":
      return HARDWARE;
    case "list_models":
      return MODELS;
    case "get_models_overview":
      return {
        models: MODELS,
        diskBytes: 975_000_000,
        modelsDir: "~/Library/Application Support/app.yappa/models",
      };
    case "list_speech_models_by_lang":
      return [
        {
          targetLang: "en",
          modelId: "whisper-small.en",
          name: "Whisper small (English)",
          source: "language",
          installed: true,
        },
        {
          targetLang: "es",
          modelId: "whisper-small",
          name: "Whisper small (multilingual)",
          source: "language",
          installed: true,
        },
        {
          targetLang: "it",
          modelId: "whisper-small",
          name: "Whisper small (multilingual)",
          source: "language",
          installed: true,
        },
      ];
    case "cloud_key_status":
      return [{ provider: "google-tts", saved: false }];
    case "list_languages":
      return LANGUAGES;
    case "get_profile":
      return profile;
    case "update_profile":
      profile = { ...profile, nativeLang: args.nativeLang as string };
      return profile;
    case "set_active_language": {
      const l = learnerLanguages.find((x) => x.targetLang === args.targetLang);
      profile = {
        ...profile,
        targetLang: args.targetLang as string,
        cefrLevel: l?.cefrLevel ?? profile.cefrLevel,
      };
      return profile;
    }
    case "list_learner_languages":
      return screen === "wizard" ? [] : learnerLanguages;
    case "list_sessions":
      return screen === "wizard" || screen === "tutorial" ? [] : CHATS.map(sessionItem);
    case "start_session":
      return sessionOf(CHATS[0]);
    case "end_session":
    case "archive_session":
      return sessionOf(chatById(args.sessionId) ?? CHATS[0]);
    case "get_session_messages":
      return messagesOf(chatById(args.sessionId) ?? CHATS[0]);
    case "get_session_words":
      return wordsOf(chatById(args.sessionId) ?? CHATS[0]);
    case "get_session_corrections":
      return correctionsOf(chatById(args.sessionId) ?? CHATS[0]);
    case "get_progress_summary":
      return PROGRESS[args.targetLang as string] ?? PROGRESS.en;
    case "translate_message":
      return later("Que delícia! O que você mais gostou de fazer por lá?");
    case "translate_word":
      return later("fim de semana");
    case "get_tts_info":
      return ttsInfo(args.lang as string);
    case "list_input_devices":
      return [
        { id: "mbp", name: "MacBook Pro Microphone", bluetooth: false, isDefault: true },
        { id: "airpods", name: "AirPods Pro", bluetooth: true, isDefault: false },
      ];
    default:
      // stop_playback, cancel_recording, plugin:* and the like: nothing to do.
      return null;
  }
}
