// Brazilian Portuguese texts. Informal "você", short and plain, like the
// English ones. The shape comes from `en.tsx`.

import type { Messages } from "./en";

export const ptBR: Messages = {
  common: {
    back: "Voltar",
    next: "Próximo",
    close: "Fechar",
    refresh: "Atualizar",
    retry: "Tentar de novo",
    preferNotToSay: "Prefiro não dizer",
    levels: {
      A1: "A1 · Iniciante",
      A2: "A2 · Básico",
      B1: "B1 · Intermediário",
      B2: "B2 · Intermediário avançado",
      C1: "C1 · Avançado",
      C2: "C2 · Proficiente",
    },
    interfaceLanguage: "Idioma da interface",
    sameAsComputer: "Igual ao do computador",
    interfaceLanguageHint:
      "Menus, botões e mensagens. O tutor continua falando o idioma que você pratica.",
  },
  presets: {
    light: {
      name: "Leve",
      description:
        "Rápida em qualquer computador. Respostas do tutor mais simples, e o reconhecimento de fala pode errar com sotaques fortes.",
    },
    balanced: {
      name: "Equilibrada",
      description:
        "Boas respostas e reconhecimento de fala preciso. Ideal para a maioria dos computadores com 16 GB de memória.",
    },
    quality: {
      name: "Qualidade",
      description:
        "O tutor mais natural e as transcrições mais precisas. Precisa de 32 GB de memória ou mais.",
    },
  },
  wizard: {
    stepTitles: {
      1: "O que você quer praticar?",
      2: "Boas-vindas ao Yappa",
      3: "Escolha seus modelos",
    },
    stepOf: (step, total) => `Configuração · etapa ${step} de ${total}`,
    pickIntro:
      "Escolha um ou mais. Cada idioma tem suas próprias conversas, nível e progresso, e você pode adicionar outros depois.",
    yourLevel: "Seu nível",
    unsure: "Não tenho certeza (começar no A2)",
    nativeLanguage: "Seu idioma nativo",
    nativeHint: "Nos níveis iniciais, as correções são explicadas nele.",
    hardwareIntro:
      "Tudo roda no seu computador, então a configuração certa depende dele. Veja o que encontramos:",
    checking: "Verificando seu computador…",
    setupLegend: "Configuração",
    recommended: "Recomendada",
    tutorModel: "Modelo do tutor",
    chooseModel: "Escolha um modelo…",
    suggested: " · sugerido",
    noModelFits: (preset, billions) =>
      `Nenhum dos seus modelos cabe na configuração ${preset}. Instale um com cerca de ${billions}B parâmetros ou menos em ollama.com/library, ou escolha um acima mesmo assim.`,
    ollamaUnreachable:
      "O Yappa não consegue acessar o Ollama, que roda o tutor. Abra o app do Ollama e tente de novo.",
    noChatModels: "O Ollama ainda não tem modelos de chat.",
    remoteOllama:
      "O Ollama está em outro computador? Termine a configuração e depois informe o endereço em Configurações → Modelos → Avançado.",
    installModel: (billions) =>
      `Instale um modelo de chat com cerca de ${billions}B parâmetros ou menos em ollama.com/library, por exemplo:`,
    speechRecognition: "Reconhecimento de fala",
    presetUsesModel: (preset) =>
      `A configuração ${preset} usa o modelo destacado. Você pode baixá-lo agora ou depois em Configurações.`,
    yourLanguages: "Seus idiomas",
    speechModel: (name) => `Reconhecimento de fala: ${name}`,
    notDownloaded: " · ainda não baixado (Configurações → Reconhecimento de fala)",
    voice: (text) => `Voz: ${text}`,
    voiceChecking: "Voz: verificando…",
    skip: "Pular configuração",
    start: "Começar a praticar",
    finish: "Concluir",
    hardware: (gb, cores) => `${gb} GB de memória · ${cores} núcleos`,
    gpuSpeech: " · a fala roda na GPU",
    cpuSpeech:
      "Aqui o reconhecimento de fala roda no processador, então sugerimos uma configuração mais leve.",
  },
  tutorial: {
    progress: (n, total) => `Como o Yappa funciona · ${n} de ${total}`,
    talk: {
      title: "Converse com seu tutor",
      holdToTalk: "Segure para falar",
      or: "ou",
      space: "Espaço",
      handsFree: "✓ Mãos livres",
      hold: (
        <>
          <b>Segure o botão ou a barra de espaço</b> enquanto fala e solte para enviar. Você também
          pode digitar.
        </>
      ),
      handsFreePoint: (
        <>
          No modo <b>mãos livres</b>, o Yappa escuta sozinho e é só falar. Ele precisa do modelo de
          detecção de voz, em Configurações → Modelos.
        </>
      ),
    },
    replay: {
      title: "Não entendeu?",
      translation: "Oi! O que você fez no fim de semana?",
      replayPoint: (
        <>
          <b>Ouça de novo</b> qualquer mensagem do tutor. Aperte outra vez para ouvir mais devagar.
        </>
      ),
      translatePoint: (
        <>
          <b>Traduza</b> uma mensagem para o seu idioma nativo, ou <b>clique em uma palavra</b> para
          ver o que ela significa.
        </>
      ),
    },
    mistakes: {
      title: "Aprenda com seus erros",
      explanation: "“Yesterday” está no passado, então use “went”.",
      feedbackPoint: (
        <>
          O tutor nunca interrompe você para corrigir. As correções aparecem em <b>Feedback</b>, ao
          lado do chat. Se não estiver vendo, deixe a janela mais larga.
        </>
      ),
      underlinedPoint: (underline) => (
        <>
          Uma {underline("palavra sublinhada")} na sua mensagem é uma que o Yappa não teve certeza
          se ouviu direito.
        </>
      ),
    },
    keepGoing: {
      title: "Continue praticando",
      addLanguage: "+ Adicionar idioma",
      progress: "Progresso",
      newPoint: (
        <>
          Aperte <b>+</b> ao lado de um idioma para começar uma nova conversa. O tutor escreve um
          resumo da que você deixou.
        </>
      ),
      progressPoint: (
        <>
          <b>Progresso</b> mostra os erros que você repete e as palavras que você usa.
        </>
      ),
    },
    skip: "Pular tutorial",
    done: "Concluir",
    startConversation: "Começar uma conversa",
    chooseTutorModel: "Escolher um modelo de tutor",
    reopenHint: "Você pode ver isto de novo em Configurações → Geral.",
  },
  addLanguage: {
    title: "Adicionar idioma",
    alreadyAdded: "Já adicionado",
    allAdded: "Você já pratica todos os idiomas que o Yappa oferece. Outros estão a caminho.",
    level: "Seu nível",
    levelHint: "Não tem certeza? Comece no A2. Você pode mudar depois em Configurações.",
    cancel: "Cancelar",
    add: "Adicionar idioma",
  },
  settings: {
    title: "Configurações",
    tabs: { general: "Geral", models: "Modelos", languages: "Idiomas" },
    nativeLanguage: "Seu idioma nativo",
    explainIn: "Explicar as correções em",
    explainAuto: "Automático: no meu idioma no A1–A2, depois no que eu pratico",
    explainNative: "Meu idioma nativo",
    explainTarget: "O idioma que estou praticando",
    explainHint: "Também vale para o resumo no fim de cada conversa.",
    explainNoNative:
      " Escolha seu idioma nativo acima, ou as explicações ficam no idioma que você pratica.",
    talking: "Conversando com o tutor",
    creativity: "Criatividade do tutor",
    creativityLevels: [
      "1: Muito previsível",
      "2: Previsível",
      "3: Equilibrada (padrão)",
      "4: Criativa",
      "5: Muito criativa",
    ],
    creativityHint:
      "Níveis mais altos variam mais as respostas do tutor, mas podem se afastar mais do seu nível.",
    autoSpeak: "Falar as respostas do tutor em voz alta",
    bargeIn: "Deixar eu interromper o tutor (mãos livres)",
    bargeInHint:
      "Comece a falar enquanto o tutor fala e ele para para ouvir. Nos alto-falantes do Mac, o Yappa cancela o eco do tutor para o microfone ouvir só você (isso precisa do microfone padrão do sistema, e o som dos outros apps fica um pouco mais baixo enquanto o mãos livres está ligado). Com outros alto-falantes, fones de ouvido funcionam melhor: desligue isto se o tutor se interromper sozinho.",
    tutorial: "Tutorial",
    tutorialHint: "Como falar, ouvir de novo, traduzir e ler seu feedback.",
    showTutorial: "Ver tutorial",
    tutorModel: "Modelo do tutor (Ollama)",
    loadingModels: "Carregando modelos…",
    noChatModels: (example) => (
      <>Nenhum modelo de chat encontrado. Baixe um antes, por exemplo {example}.</>
    ),
    chooseModel: "Escolha um modelo…",
    notInstalled: (model) => `${model} (não instalado)`,
    modelHint: "Modelos menores respondem mais rápido. Novas conversas usam o modelo escolhido.",
    whisper: "Reconhecimento de fala (Whisper)",
    whisperHint:
      "O modelo padrão, usado em todos os idiomas que ele entende, a menos que o idioma tenha o seu próprio em Idiomas. Modelos só de inglês são mais precisos em inglês.",
    vad: "Detecção de voz",
    vadHint: "Percebe quando você começa e para de falar. Necessário para o modo mãos livres.",
    advanced: "Avançado",
    addLanguageFirst: "Adicione um idioma na barra lateral primeiro.",
    level: (language) => `Seu nível de ${language}`,
    levelHint: "O tutor adapta o jeito de falar a esse nível.",
    tutorVoice: "Voz do tutor",
    speechRecognition: "Reconhecimento de fala",
    footer: (version, dataDir) => (
      <>
        Yappa {version} · dados em {dataDir}
      </>
    ),
  },
  microphone: {
    label: "Microfone",
    loading: "Carregando microfones…",
    systemDefault: (name) => (name ? `Padrão do sistema (${name})` : "Padrão do sistema"),
    bluetooth: " · Bluetooth",
    disconnected: "Microfone desconectado (usando o padrão)",
    bluetoothNote:
      "Microfones Bluetooth reduzem a qualidade do som do fone enquanto estão ligados. No modo mãos livres, o Yappa mantém este microfone ligado durante toda a conversa, para o som não ficar mudando a cada turno. Para a melhor voz do tutor, escolha o microfone do próprio computador e use os fones só para ouvir.",
  },
  app: {
    welcomeTitle: "Pronto para praticar?",
    welcomeBody: (language) =>
      language
        ? `Converse com um tutor simpático em ${language}. Tudo roda no seu computador.`
        : "Converse com um tutor simpático. Tudo roda no seu computador.",
    startConversation: "Começar uma conversa",
    chooseTutorModel: "Escolher um modelo de tutor",
    nothingSaid: "Nada foi dito nesta conversa.",
    summary: "Resumo",
    summaryPending: "O tutor escreve um resumo alguns segundos depois que a conversa termina.",
    ended: (continueIt, startNew) => (
      <>
        Esta conversa terminou. {continueIt} ou {startNew}
      </>
    ),
    continueIt: "Continuar",
    startNewOne: "começar uma nova",
  },
};
