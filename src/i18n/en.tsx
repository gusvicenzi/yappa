// English texts, and the shape every other language must match (`Messages`).
// Texts with values are functions, so each language decides its own word
// order and plurals. Keep them short and plain, like the rest of the app.

import type { ReactNode } from "react";
import type { CefrLevel, PresetId } from "../lib/ipc";

export const en = {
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
};

export type Messages = typeof en;
