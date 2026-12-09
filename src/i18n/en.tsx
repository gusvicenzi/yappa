// English texts, and the shape every other language must match (`Messages`).
// Texts with values are functions, so each language decides its own word
// order and plurals. Keep them short and plain, like the rest of the app.

import type { ReactNode } from "react";
import type {
  CefrLevel,
  Correction,
  ModelKind,
  PatternStatus,
  PresetId,
  SpeechModelSource,
  UserError,
  UserErrorParams,
} from "../lib/ipc";

/** One text per `UserError` code, given its params (language names
 *  already in the interface language). */
type ErrorTexts = { [C in UserError["code"]]: (params: UserErrorParams<C>) => string };

export const en = {
  errors: {
    /** Errors without a code: the English detail as it is. */
    other: (detail: string) => detail,
    codes: {
      ollamaNotRunning: ({ url }) =>
        `Ollama isn't running at ${url}. Open the Ollama app or run \`ollama serve\`.`,
      ollamaUnreachable: ({ url, localNetwork }) =>
        `Can't reach Ollama at ${url}. Check the address in Settings → Models → Advanced, and that Ollama on that computer accepts network connections (OLLAMA_HOST=0.0.0.0).${
          localNetwork
            ? " Also allow Yappa in System Settings → Privacy & Security → Local Network."
            : ""
        }`,
      ollamaAddress: ({ problem }) =>
        `Ollama address: ${
          {
            format: "use an IP or name and a port, like 192.168.1.50:11434",
            scheme: "it must start with http:// or https://",
            credentials: "remove the user name and password",
            query: "remove everything from the ? or # on",
            port: "it can't have a port",
          }[problem]
        }`,
      noTutorModel: () => "Pick a model in Settings first.",
      emptyReply: () => "The model returned an empty reply.",
      speechModelMissing: ({ language, model }) =>
        `To talk in ${language}, download the speech model "${model}" in Settings → Speech recognition.`,
      speechModelNotDownloaded: ({ model }) =>
        `The speech model "${model}" isn't downloaded yet. Download it in Settings.`,
      vadModelMissing: () =>
        "Download the voice detection model in Settings to use hands-free mode.",
      voiceEngineUnavailable: ({ language, engine }) =>
        `No voice for ${language} yet: the "${engine}" voice engine isn't available. Replies are shown as text.`,
      voiceEngineOtherLanguages: ({ language, engine }) =>
        `No voice for ${language} yet: ${engine} only speaks other languages. Replies are shown as text.`,
      phononModelMissing: ({ model, nonCommercial }) =>
        `The speech model "${model}" isn't installed in Ollama. Run \`ollama pull ${model}\`.${
          nonCommercial ? " Its license (CC BY-NC 4.0) allows non-commercial use only." : ""
        }`,
      googleKeyMissing: () =>
        "Add a Google Cloud API key in Settings → Models to use Google voices.",
      googleKeyRejected: () => "Google rejected the API key. Check it in Settings → Models.",
      googleApiDisabled: () =>
        "The Cloud Text-to-Speech API isn't enabled for this key's Google Cloud project. Enable it in the Google Cloud console (APIs & Services → Library).",
      googleQuota: () => "Google's quota for this key is used up. Try again later.",
      googleOffline: () => "Couldn't reach Google Cloud. Check your internet connection.",
      googleNoVoice: ({ language }) => `Google has no ${language} voice for Yappa yet.`,
      microphoneNotFound: () => "No microphone found.",
      microphoneFailed: ({ detail }) => `Couldn't open the microphone: ${detail}`,
      downloadFailed: ({ detail }) => `The download failed: ${detail}`,
      downloadCorrupted: () => "The downloaded file is corrupted. Try again.",
      translationNeedsNativeLanguage: () =>
        "Choose a native language other than the one you practice to see translations.",
      translationTimeout: () => "The translation took too long and was stopped.",
      translationFailed: () => "The model didn't give a usable translation.",
    } satisfies ErrorTexts as ErrorTexts,
  },
  common: {
    back: "Back",
    next: "Next",
    close: "Close",
    refresh: "Refresh",
    retry: "Retry",
    preferNotToSay: "Prefer not to say",
    levels: {
      A1: "A1 · Beginner",
      A2: "A2 · Elementary",
      B1: "B1 · Intermediate",
      B2: "B2 · Upper intermediate",
      C1: "C1 · Advanced",
      C2: "C2 · Proficient",
    } satisfies Record<CefrLevel, string>,
    interfaceLanguage: "Interface language",
    sameAsComputer: "Same as my computer",
    interfaceLanguageHint:
      "Menus, buttons and messages. The tutor keeps speaking the language you practice.",
  },
  presets: {
    light: {
      name: "Light",
      description:
        "Fast on any machine. Simpler tutor replies, and speech recognition can miss strong accents.",
    },
    balanced: {
      name: "Balanced",
      description:
        "Good replies and accurate speech recognition. Best for most computers with 16 GB of memory.",
    },
    quality: {
      name: "Quality",
      description:
        "The most natural tutor and the most accurate transcripts. Needs 32 GB of memory or more.",
    },
  } satisfies Record<PresetId, { name: string; description: string }>,
  wizard: {
    stepTitles: {
      1: "What do you want to practice?",
      2: "Welcome to Yappa",
      3: "Choose your models",
    },
    stepOf: (step: number, total: number) => `Setup · step ${step} of ${total}`,
    pickIntro:
      "Pick one or more. Each language gets its own conversations, level and progress, and you can add more later.",
    yourLevel: "Your level",
    unsure: "I'm not sure (start at A2)",
    nativeLanguage: "Your native language",
    nativeHint: "At beginner levels, corrections are explained in it.",
    hardwareIntro:
      "Everything runs on your computer, so the right setup depends on it. Here's what we found:",
    checking: "Checking your computer…",
    setupLegend: "Setup",
    recommended: "Recommended",
    tutorModel: "Tutor model",
    chooseModel: "Choose a model…",
    suggested: " · suggested",
    noModelFits: (preset: string, billions: number) =>
      `None of your models fit the ${preset} setup. Install one with about ${billions}B parameters or fewer from ollama.com/library, or pick one above anyway.`,
    ollamaUnreachable:
      "Yappa can't reach Ollama, which runs the tutor. Open the Ollama app, then retry.",
    noChatModels: "Ollama has no chat models yet.",
    remoteOllama:
      "Is Ollama on another computer? Finish setup, then enter its address in Settings → Models → Advanced.",
    installModel: (billions: number) =>
      `Install a chat model with about ${billions}B parameters or fewer from ollama.com/library, for example:`,
    speechRecognition: "Speech recognition",
    presetUsesModel: (preset: string) =>
      `The ${preset} setup uses the highlighted model. You can download it now or later in Settings.`,
    yourLanguages: "Your languages",
    speechModel: (name: string) => `Speech recognition: ${name}`,
    notDownloaded: " · not downloaded yet (Settings → Speech recognition)",
    voice: (text: string) => `Voice: ${text}`,
    voiceChecking: "Voice: checking…",
    skip: "Skip setup",
    start: "Start practicing",
    finish: "Finish",
    hardware: (gb: number, cores: number) => `${gb} GB memory · ${cores} cores`,
    gpuSpeech: " · speech runs on the GPU",
    cpuSpeech: "Speech recognition runs on the processor here, so we suggest a lighter setup.",
  },
  tutorial: {
    progress: (n: number, total: number) => `How Yappa works · ${n} of ${total}`,
    talk: {
      title: "Talk with your tutor",
      holdToTalk: "Hold to talk",
      or: "or",
      space: "Space",
      handsFree: "✓ Hands-free",
      hold: (
        <>
          <b>Hold the button or Space</b> while you speak, then let go to send. You can also type.
        </>
      ),
      handsFreePoint: (
        <>
          <b>Hands-free</b> listens by itself, so you just talk. It needs the voice detection model
          from Settings → Models.
        </>
      ),
    },
    replay: {
      title: "Didn't catch that?",
      translation: "Hi! What did you do at the weekend?",
      replayPoint: (
        <>
          <b>Replay</b> any tutor message. Press it again to hear it slowly.
        </>
      ),
      translatePoint: (
        <>
          <b>Translate</b> a message into your native language, or <b>click a word</b> to see what
          it means.
        </>
      ),
    },
    mistakes: {
      title: "Learn from your mistakes",
      explanation: "“Yesterday” is in the past, so use “went”.",
      feedbackPoint: (
        <>
          The tutor never stops you to correct you. Corrections show up in <b>Feedback</b>, beside
          the chat. If you can't see it, make the window wider.
        </>
      ),
      underlinedPoint: (underline: (text: string) => ReactNode) => (
        <>
          An {underline("underlined word")} in your message is one Yappa wasn't sure it heard right.
        </>
      ),
    },
    keepGoing: {
      title: "Keep going",
      addLanguage: "+ Add a language",
      progress: "Progress",
      newPoint: (
        <>
          Press <b>+</b> beside a language for a new conversation. The tutor writes a summary of the
          one you leave.
        </>
      ),
      progressPoint: (
        <>
          <b>Progress</b> shows the mistakes you repeat and the words you use.
        </>
      ),
    },
    skip: "Skip tutorial",
    done: "Done",
    startConversation: "Start a conversation",
    chooseTutorModel: "Choose a tutor model",
    reopenHint: "You can see this again in Settings → General.",
  },
  addLanguage: {
    title: "Add a language",
    alreadyAdded: "Already added",
    allAdded: "You're already practicing every language Yappa supports. More are coming.",
    level: "Your level",
    levelHint: "Not sure? Start at A2. You can change it later in Settings.",
    cancel: "Cancel",
    add: "Add language",
  },
  settings: {
    title: "Settings",
    tabs: { general: "General", models: "Models", languages: "Languages" },
    nativeLanguage: "Your native language",
    explainIn: "Explain corrections in",
    explainAuto: "Automatic: my language at A1–A2, then the one I practice",
    explainNative: "My native language",
    explainTarget: "The language I'm practicing",
    explainHint: "Also used for the summary at the end of a conversation.",
    explainNoNative:
      " Pick your native language above, or explanations stay in the language you practice.",
    talking: "Talking with the tutor",
    creativity: "Tutor creativity",
    creativityLevels: [
      "1: Very predictable",
      "2: Predictable",
      "3: Balanced (default)",
      "4: Creative",
      "5: Very creative",
    ],
    creativityHint:
      "Higher levels vary the tutor's replies more, but may stray further from your level.",
    autoSpeak: "Speak the tutor's replies out loud",
    bargeIn: "Let me interrupt the tutor (hands-free)",
    bargeInHint:
      "Start talking while the tutor speaks and it stops to listen. On a Mac's built-in speakers, Yappa cancels the tutor's echo so the mic hears only you (this needs the system's default mic, and other apps' sound gets a little quieter while hands-free is on). With other speakers, headphones work best: turn this off if the tutor cuts itself off.",
    tutorial: "Tutorial",
    tutorialHint: "How to talk, replay, translate and read your feedback.",
    showTutorial: "Show tutorial",
    tutorModel: "Tutor model (Ollama)",
    loadingModels: "Loading models…",
    noChatModels: (example: ReactNode) => (
      <>No chat models found. Pull one first, for example {example}.</>
    ),
    chooseModel: "Choose a model…",
    notInstalled: (model: string) => `${model} (not installed)`,
    modelHint: "Smaller models reply faster. New conversations use the selected model.",
    whisper: "Speech recognition (Whisper)",
    whisperHint:
      "The default model, used for every language it understands unless the language picks its own under Languages. English-only models are more accurate in English.",
    vad: "Voice detection",
    vadHint: "Notices when you start and stop talking. Needed for hands-free mode.",
    advanced: "Advanced",
    addLanguageFirst: "Add a language from the sidebar first.",
    level: (language: string) => `Your ${language} level`,
    levelHint: "The tutor adapts how it speaks to this level.",
    tutorVoice: "Tutor voice",
    speechRecognition: "Speech recognition",
    footer: (version: string, dataDir: ReactNode) => (
      <>
        Yappa {version} · data in {dataDir}
      </>
    ),
  },
  microphone: {
    label: "Microphone",
    loading: "Loading microphones…",
    systemDefault: (name: string | null) => (name ? `System default (${name})` : "System default"),
    bluetooth: " · Bluetooth",
    disconnected: "Disconnected mic (using the default)",
    bluetoothNote:
      "Bluetooth mics lower the headset's sound quality while they're on. In hands-free mode Yappa keeps this mic on for the whole conversation, so the sound doesn't switch back and forth each turn. For the best tutor voice, pick your computer's built-in mic and keep the headphones for listening.",
  },
  app: {
    welcomeTitle: "Ready to practice?",
    welcomeBody: (language: string | null) =>
      language
        ? `Chat with a friendly tutor in ${language}. Everything runs on your computer.`
        : "Chat with a friendly tutor. Everything runs on your computer.",
    startConversation: "Start a conversation",
    chooseTutorModel: "Choose a tutor model",
    nothingSaid: "Nothing was said in this conversation.",
    summary: "Summary",
    summaryPending: "The tutor writes a summary a few seconds after a conversation ends.",
    ended: (continueIt: ReactNode, startNew: ReactNode) => (
      <>
        This conversation has ended. {continueIt} or {startNew}
      </>
    ),
    continueIt: "Continue it",
    startNewOne: "start a new one",
  },
  chat: {
    title: "Conversation",
    handsFree: "Hands-free",
    stopSpeaking: "Stop speaking",
    sayHelloHandsFree: "Say hello! Just start talking, or type below.",
    sayHello: "Say hello! Hold the talk button (or Space) and speak, or type below.",
    listening: "Listening…",
    handsFreeHint: "Hands-free: just start talking.",
    transcribing: "Transcribing…",
    placeholder: (language: string) => `…or type in ${language} (Enter to send)`,
    send: "Send",
    nothingHeardHandsFree: "I didn't catch that. Try again.",
    nothingHeard: "I didn't catch that. Hold the button while you speak.",
    tooShort: "Hold the button (or Space) while you speak.",
    voiceUnavailable: (reason: string) => `The tutor's voice isn't available: ${reason}`,
    tryAfterTurn: "Try again after this turn.",
    chooseNativeLanguage: "Choose your native language to see translations.",
    openSettings: "Open Settings",
    translate: "Translate",
    hideTranslation: "Hide translation",
    replay: "Replay",
    replaySlowly: "Replay slowly",
    confidence: (word: string, percent: number) => `${word}, ${percent}% confident`,
    confidenceTip: (percent: number) => `${percent}% confident`,
    sendNow: "Send now",
    tutorSpeaking: "Tutor speaking…",
    thinking: "Thinking…",
  },
  pushToTalk: {
    hold: "Hold to talk",
    tip: "Hold to talk (or hold Space)",
    hearing: "Hearing you…",
    listening: "Listening…",
  },
  sidebar: {
    settings: "Settings",
    expand: (language: string) => `Expand ${language}`,
    collapse: (language: string) => `Collapse ${language}`,
    newConversationIn: (language: string) => `New conversation in ${language}`,
    noConversations: "No conversations yet.",
    hideArchived: "Hide archived",
    archived: (count: number) => `Archived (${count})`,
    addLanguage: "+ Add a language",
    progress: "Progress",
    models: "Models",
    newConversation: "New conversation",
    confirmDelete: "Delete this conversation and its corrections? This can't be undone.",
    delete: "Delete",
    cancel: "Cancel",
    messages: (count: number) => (count === 1 ? "1 msg" : `${count} msgs`),
    archive: (title: string) => `Archive "${title}"`,
    unarchive: (title: string) => `Unarchive "${title}"`,
    deleteTitle: (title: string) => `Delete "${title}"`,
  },
  feedback: {
    title: "Feedback",
    corrections: (count: number) => (count === 1 ? "1 correction" : `${count} corrections`),
    empty: "Corrections for what you say will show up here.",
    loadError: "Couldn't load corrections.",
    checking: "Checking…",
    looksGood: "✓ Looks good",
    failed: "Couldn't check this one.",
    notChecked: "Not checked",
    kinds: {
      grammar: "grammar",
      vocabulary: "vocabulary",
      naturalness: "naturalness",
      pronunciation: "pronunciation",
    } satisfies Record<Correction["kind"], string>,
    severities: ["", "Minor", "Mistake", "Unclear"],
    severity: (n: number) => `severity ${n} of 3`,
    shouldBe: "should be",
  },
  progress: {
    title: (language: string) => `Your ${language} progress`,
    languageTabs: "Language",
    loading: "Loading…",
    emptyTitle: "No progress yet",
    emptyBody:
      "Have a conversation with your tutor. Your recurring mistakes, topics and new words will show up here.",
    stats: {
      sessions: "Conversations",
      messages: "Messages",
      corrections: "Corrections",
      words: "Words used",
      mastered: "Mistakes mastered",
    },
    perDay: "Messages per day",
    lastDays: (days: number) => `last ${days} days`,
    mistakes: "Recurring mistakes",
    mostFrequent: "most frequent first",
    noMistakes: "No recurring mistakes so far. Nice!",
    topics: "Topics you've talked about",
    topicsLater: "Topics appear once your messages are checked.",
    words: "Words you've used",
    newestFirst: "newest first",
    wordsLater: "Words appear once your messages are checked.",
    mixedUp: (times: number) => `· mixed up ${times}×`,
    times: (n: number) => (n === 1 ? "1 time" : `${n} times`),
    status: {
      active: "Practicing",
      improving: "Improving",
      mastered: "Mastered",
    } satisfies Record<PatternStatus, string>,
    chartLabel: (days: number, max: number) =>
      `Messages per day over the last ${days} days, up to ${max} a day`,
    noPractice: "No practice",
    dayDetail: (messages: number, sessions: number) =>
      `${messages === 1 ? "1 message" : `${messages} messages`} · ${
        sessions === 1 ? "1 conversation" : `${sessions} conversations`
      }`,
    today: "Today",
  },
  models: {
    title: "Models",
    intro:
      "Everything runs on this computer. Models are downloaded only when you ask, after you accept their license.",
    markedFor: (language: string) =>
      ` Speech models are marked for ${language}, your active language.`,
    loading: "Loading…",
    diskUsed: "Disk space used by Yappa's models",
    noneDownloaded: "No models downloaded yet.",
    downloaded: (n: number, total: number) => `${n} of ${total} models downloaded.`,
    storedIn: (dir: ReactNode) => <>Stored in {dir}</>,
    kinds: { stt: "Speech recognition", vad: "Voice detection" } satisfies Record<
      ModelKind,
      string
    >,
    notFor: (language: string) => `Not for ${language}`,
    usedFor: (languages: string) =>
      `Yappa uses this one to understand you in ${languages}. The microphone won't work there until you download a speech model again.`,
    handsFreeNeeds: "Hands-free mode needs this. It will turn off until you download it again.",
    inUse: "In use",
    downloadedOn: (date: string) => ` · downloaded ${date}`,
    delete: "Delete",
    download: "Download",
    installed: "Installed",
    cancel: "Cancel",
    confirmDelete: (model: string, size: string) => `Delete ${model} and free ${size}?`,
    tutorModels: "Tutor models (Ollama)",
    ollamaUnreachable: "Yappa can't reach Ollama, so it can't list tutor models.",
    noTutorModels: (command: ReactNode) => (
      <>Ollama has no chat models yet. Install one from ollama.com/library with {command}.</>
    ),
    parameters: (size: string) => ` · ${size} parameters`,
    ollamaTotal: (size: string, command: ReactNode) => (
      <>
        {size} in Ollama, managed by Ollama itself. Remove one with {command}.
      </>
    ),
    needSpeechModel: "Download a speech model to use the microphone. Text chat works without one.",
    licenseTitle: (model: string) => `Download ${model}?`,
    licenseSize: (size: string) => `${size} will be downloaded and stored on this computer.`,
    accept: "Accept license and download",
  },
  voices: {
    engineFor: (language: string) => `Voice engine for ${language}`,
    voiceFor: (language: string) => `Voice for ${language}`,
    default: "Default",
    playPreview: (language: string) => `Play the ${language} voice preview`,
    stopPreview: (language: string) => `Stop the ${language} voice preview`,
    stop: "Stop",
    hear: "Hear this voice",
    loading: "Loading voices…",
    speed: (speed: string) => `Speed · ${speed}×`,
    speedHint: "Only for voices that support speed changes.",
    previewFailed: (reason: string) => `Couldn't play the preview: ${reason}`,
  },
  speechModels: {
    modelFor: (language: string) => `Speech model for ${language}`,
    automatic: "Automatic",
    notDownloaded: " (not downloaded)",
    uses: (model: string) => `Uses ${model}.`,
    sources: {
      language: "Your pick for this language.",
      global: "Your default model.",
      preset: "Picked for your computer.",
      installed: "Already downloaded.",
    } satisfies Record<SpeechModelSource, string>,
    download: (size: string) => `Download · ${size}`,
    downloadToTalk: (language: string) =>
      `Download it to talk in ${language}. Text chat works without it.`,
  },
  cloudVoices: {
    title: "Google Cloud voices",
    intro:
      'Natural voices for every language, including Italian. Optional: once a key is saved, pick "Google Cloud" for a language under Languages. Only the tutor\'s replies in those languages are sent to Google. The free tier covers about 1 million characters a month of Chirp 3 HD voices.',
    checking: "Checking the keychain…",
    saved: "✓ API key saved in your keychain",
    replace: "Replace",
    remove: "Remove",
    keyLabel: "Google Cloud API key",
    keyPlaceholder: "Paste your API key",
    save: "Save",
    cancel: "Cancel",
    howTo: "How to get a key",
    steps: [
      "In console.cloud.google.com, create a project (billing must be turned on).",
      'APIs & Services → Library: enable "Cloud Text-to-Speech API".',
      "APIs & Services → Credentials → Create credentials → API key. Under API restrictions, allow only the Cloud Text-to-Speech API.",
      "Paste the key here.",
    ],
  },
  ollamaAddress: {
    label: "Ollama address",
    connecting: "Connecting…",
    test: "Test",
    save: "Save",
    useThisComputer: (url: string) => `Use this computer (${url})`,
    connected: (count: number) =>
      `✓ Connected. ${count === 1 ? "1 chat model" : `${count} chat models`} found.`,
    noAnswer: (reason: string) => `Saved, but there's no answer yet. ${reason}`,
    help: (example: ReactNode, host: ReactNode) => (
      <>
        To use Ollama on another computer, enter its IP and port, for example {example}. Start
        Ollama there with {host} so it accepts connections. Your conversations are sent to that
        computer, unencrypted unless the address starts with https, so only use a server and network
        you trust. Phonon voices come from it too.
      </>
    ),
  },
  llmBanner: {
    unreachable: (provider: string | null) =>
      provider
        ? `${provider} isn't reachable, so the tutor can't reply.`
        : "The tutor model isn't reachable, so the tutor can't reply.",
    checking: "Checking…",
  },
  toast: { dismiss: "Dismiss" },
};

export type Messages = typeof en;
