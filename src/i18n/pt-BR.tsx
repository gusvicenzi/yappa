// Brazilian Portuguese texts. Informal "você", short and plain, like the
// English ones. The shape comes from `en.tsx`.

import type { Messages } from "./en";

export const ptBR: Messages = {
  errors: {
    other: (detail) => `Algo deu errado: ${detail}`,
    codes: {
      ollamaNotRunning: ({ url }) =>
        `O Ollama não está rodando em ${url}. Abra o app do Ollama ou rode \`ollama serve\`.`,
      ollamaUnreachable: ({ url, localNetwork }) =>
        `Não foi possível acessar o Ollama em ${url}. Confira o endereço em Configurações → Modelos → Avançado, e se o Ollama naquele computador aceita conexões de rede (OLLAMA_HOST=0.0.0.0).${
          localNetwork
            ? " Permita também o Yappa em Ajustes do Sistema → Privacidade e Segurança → Rede Local."
            : ""
        }`,
      ollamaAddress: ({ problem }) =>
        `Endereço do Ollama: ${
          {
            format: "use um IP ou nome e uma porta, como 192.168.1.50:11434",
            scheme: "ele precisa começar com http:// ou https://",
            credentials: "remova o nome de usuário e a senha",
            query: "remova tudo a partir do ? ou #",
            port: "ele não pode ter uma porta",
          }[problem]
        }`,
      noTutorModel: () => "Escolha um modelo em Configurações primeiro.",
      emptyReply: () => "O modelo devolveu uma resposta vazia.",
      speechModelMissing: ({ language, model }) =>
        `Para falar em ${language}, baixe o modelo de fala "${model}" em Configurações → Reconhecimento de fala.`,
      speechModelNotDownloaded: ({ model }) =>
        `O modelo de fala "${model}" ainda não foi baixado. Baixe em Configurações.`,
      vadModelMissing: () =>
        "Baixe o modelo de detecção de voz em Configurações para usar o modo mãos livres.",
      voiceEngineUnavailable: ({ language, engine }) =>
        `Ainda não há voz para ${language}: o mecanismo de voz "${engine}" não está disponível. As respostas aparecem como texto.`,
      voiceEngineOtherLanguages: ({ language, engine }) =>
        `Ainda não há voz para ${language}: ${engine} só fala outros idiomas. As respostas aparecem como texto.`,
      phononModelMissing: ({ model, nonCommercial }) =>
        `O modelo de fala "${model}" não está instalado no Ollama. Rode \`ollama pull ${model}\`.${
          nonCommercial ? " A licença dele (CC BY-NC 4.0) só permite uso não comercial." : ""
        }`,
      googleKeyMissing: () =>
        "Adicione uma chave de API do Google Cloud em Configurações → Modelos para usar as vozes do Google.",
      googleKeyRejected: () =>
        "O Google recusou a chave de API. Confira a chave em Configurações → Modelos.",
      googleApiDisabled: () =>
        "A Cloud Text-to-Speech API não está ativada no projeto do Google Cloud desta chave. Ative no console do Google Cloud (APIs e serviços → Biblioteca).",
      googleQuota: () => "A cota desta chave no Google acabou. Tente de novo mais tarde.",
      googleOffline: () =>
        "Não foi possível acessar o Google Cloud. Confira sua conexão com a internet.",
      googleNoVoice: ({ language }) =>
        `O Google ainda não tem uma voz em ${language} para o Yappa.`,
      microphoneNotFound: () => "Nenhum microfone encontrado.",
      microphoneFailed: ({ detail }) => `Não foi possível abrir o microfone: ${detail}`,
      downloadFailed: ({ detail }) => `O download falhou: ${detail}`,
      downloadCorrupted: () => "O arquivo baixado está corrompido. Tente de novo.",
      translationNeedsNativeLanguage: () =>
        "Escolha um idioma nativo diferente do que você pratica para ver traduções.",
      translationTimeout: () => "A tradução demorou demais e foi interrompida.",
      translationFailed: () => "O modelo não conseguiu traduzir.",
    },
  },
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
  chat: {
    title: "Conversa",
    handsFree: "Mãos livres",
    stopSpeaking: "Parar de falar",
    sayHelloHandsFree: "Diga oi! É só começar a falar, ou digite abaixo.",
    sayHello: "Diga oi! Segure o botão de falar (ou a barra de espaço) e fale, ou digite abaixo.",
    listening: "Ouvindo…",
    handsFreeHint: "Mãos livres: é só começar a falar.",
    transcribing: "Transcrevendo…",
    placeholder: (language) => `…ou digite em ${language} (Enter para enviar)`,
    send: "Enviar",
    nothingHeardHandsFree: "Não entendi. Tente de novo.",
    nothingHeard: "Não entendi. Segure o botão enquanto fala.",
    tooShort: "Segure o botão (ou a barra de espaço) enquanto fala.",
    voiceUnavailable: (reason) => `A voz do tutor não está disponível: ${reason}`,
    tryAfterTurn: "Tente de novo depois desta resposta.",
    chooseNativeLanguage: "Escolha seu idioma nativo para ver traduções.",
    openSettings: "Abrir Configurações",
    translate: "Traduzir",
    hideTranslation: "Esconder tradução",
    replay: "Ouvir de novo",
    replaySlowly: "Ouvir devagar",
    confidence: (word, percent) => `${word}, ${percent}% de certeza`,
    confidenceTip: (percent) => `${percent}% de certeza`,
    sendNow: "Enviar agora",
    tutorSpeaking: "Tutor falando…",
    thinking: "Pensando…",
  },
  pushToTalk: {
    hold: "Segure para falar",
    tip: "Segure para falar (ou segure a barra de espaço)",
    hearing: "Ouvindo você…",
    listening: "Ouvindo…",
  },
  sidebar: {
    settings: "Configurações",
    expand: (language) => `Abrir ${language}`,
    collapse: (language) => `Fechar ${language}`,
    newConversationIn: (language) => `Nova conversa em ${language}`,
    noConversations: "Nenhuma conversa ainda.",
    hideArchived: "Esconder arquivadas",
    archived: (count) => `Arquivadas (${count})`,
    addLanguage: "+ Adicionar idioma",
    progress: "Progresso",
    models: "Modelos",
    newConversation: "Nova conversa",
    confirmDelete: "Apagar esta conversa e as correções dela? Não dá para desfazer.",
    delete: "Apagar",
    cancel: "Cancelar",
    messages: (count) => (count === 1 ? "1 msg" : `${count} msgs`),
    archive: (title) => `Arquivar "${title}"`,
    unarchive: (title) => `Desarquivar "${title}"`,
    deleteTitle: (title) => `Apagar "${title}"`,
  },
  feedback: {
    title: "Feedback",
    corrections: (count) => (count === 1 ? "1 correção" : `${count} correções`),
    empty: "As correções do que você disser vão aparecer aqui.",
    loadError: "Não foi possível carregar as correções.",
    checking: "Verificando…",
    looksGood: "✓ Tudo certo",
    failed: "Não foi possível verificar esta.",
    notChecked: "Não verificada",
    kinds: {
      grammar: "gramática",
      vocabulary: "vocabulário",
      naturalness: "naturalidade",
      pronunciation: "pronúncia",
    },
    severities: ["", "Leve", "Erro", "Confuso"],
    severity: (n) => `gravidade ${n} de 3`,
    shouldBe: "o certo é",
  },
  progress: {
    title: (language) => `Seu progresso em ${language}`,
    languageTabs: "Idioma",
    loading: "Carregando…",
    emptyTitle: "Nenhum progresso ainda",
    emptyBody:
      "Converse com seu tutor. Seus erros frequentes, assuntos e palavras novas vão aparecer aqui.",
    stats: {
      sessions: "Conversas",
      messages: "Mensagens",
      corrections: "Correções",
      words: "Palavras usadas",
      mastered: "Erros superados",
    },
    perDay: "Mensagens por dia",
    lastDays: (days) => `últimos ${days} dias`,
    mistakes: "Erros frequentes",
    mostFrequent: "os mais frequentes primeiro",
    noMistakes: "Nenhum erro frequente até agora. Muito bem!",
    topics: "Assuntos que você conversou",
    topicsLater: "Os assuntos aparecem depois que suas mensagens são verificadas.",
    words: "Palavras que você usou",
    newestFirst: "as mais recentes primeiro",
    wordsLater: "As palavras aparecem depois que suas mensagens são verificadas.",
    mixedUp: (times) => `· confundida ${times}×`,
    times: (n) => (n === 1 ? "1 vez" : `${n} vezes`),
    status: {
      active: "Praticando",
      improving: "Melhorando",
      mastered: "Superado",
    },
    chartLabel: (days, max) => `Mensagens por dia nos últimos ${days} dias, até ${max} por dia`,
    noPractice: "Sem prática",
    dayDetail: (messages, sessions) =>
      `${messages === 1 ? "1 mensagem" : `${messages} mensagens`} · ${
        sessions === 1 ? "1 conversa" : `${sessions} conversas`
      }`,
    today: "Hoje",
  },
  models: {
    title: "Modelos",
    intro:
      "Tudo roda neste computador. Os modelos só são baixados quando você pede, depois que você aceita a licença deles.",
    markedFor: (language) =>
      ` Os modelos de fala estão marcados para ${language}, seu idioma ativo.`,
    loading: "Carregando…",
    diskUsed: "Espaço em disco usado pelos modelos do Yappa",
    noneDownloaded: "Nenhum modelo baixado ainda.",
    downloaded: (n, total) => `${n} de ${total} modelos baixados.`,
    storedIn: (dir) => <>Salvos em {dir}</>,
    kinds: { stt: "Reconhecimento de fala", vad: "Detecção de voz" },
    notFor: (language) => `Não serve para ${language}`,
    usedFor: (languages) =>
      `O Yappa usa este para entender você em ${languages}. O microfone não vai funcionar nesses idiomas até você baixar um modelo de fala de novo.`,
    handsFreeNeeds:
      "O modo mãos livres precisa deste. Ele vai ficar desligado até você baixar o modelo de novo.",
    inUse: "Em uso",
    downloadedOn: (date) => ` · baixado em ${date}`,
    delete: "Apagar",
    download: "Baixar",
    installed: "Instalado",
    cancel: "Cancelar",
    confirmDelete: (model, size) => `Apagar ${model} e liberar ${size}?`,
    tutorModels: "Modelos do tutor (Ollama)",
    ollamaUnreachable:
      "O Yappa não consegue acessar o Ollama, então não dá para listar os modelos do tutor.",
    noTutorModels: (command) => (
      <>O Ollama ainda não tem modelos de chat. Instale um de ollama.com/library com {command}.</>
    ),
    parameters: (size) => ` · ${size} parâmetros`,
    ollamaTotal: (size, command) => (
      <>
        {size} no Ollama, gerenciados pelo próprio Ollama. Para remover um, use {command}.
      </>
    ),
    needSpeechModel:
      "Baixe um modelo de fala para usar o microfone. O chat por texto funciona sem ele.",
    licenseTitle: (model) => `Baixar ${model}?`,
    licenseSize: (size) => `${size} serão baixados e guardados neste computador.`,
    accept: "Aceitar a licença e baixar",
  },
  voices: {
    engineFor: (language) => `Mecanismo de voz para ${language}`,
    voiceFor: (language) => `Voz para ${language}`,
    default: "Padrão",
    playPreview: (language) => `Ouvir a amostra da voz em ${language}`,
    stopPreview: (language) => `Parar a amostra da voz em ${language}`,
    stop: "Parar",
    hear: "Ouvir esta voz",
    loading: "Carregando vozes…",
    speed: (speed) => `Velocidade · ${speed}×`,
    speedHint: "Só para as vozes que permitem mudar a velocidade.",
    previewFailed: (reason) => `Não foi possível tocar a amostra: ${reason}`,
  },
  speechModels: {
    modelFor: (language) => `Modelo de fala para ${language}`,
    automatic: "Automático",
    notDownloaded: " (não baixado)",
    uses: (model) => `Usa ${model}.`,
    sources: {
      language: "Sua escolha para este idioma.",
      global: "Seu modelo padrão.",
      preset: "Escolhido para o seu computador.",
      installed: "Já baixado.",
    },
    download: (size) => `Baixar · ${size}`,
    downloadToTalk: (language) =>
      `Baixe este modelo para falar em ${language}. O chat por texto funciona sem ele.`,
  },
  cloudVoices: {
    title: "Vozes do Google Cloud",
    intro:
      'Vozes naturais para todos os idiomas, inclusive italiano. Opcional: depois de salvar uma chave, escolha "Google Cloud" para um idioma em Idiomas. Só as respostas do tutor nesses idiomas são enviadas ao Google. O nível gratuito cobre cerca de 1 milhão de caracteres por mês de vozes Chirp 3 HD.',
    checking: "Verificando o cofre de senhas do sistema…",
    saved: "✓ Chave de API salva no cofre de senhas do sistema",
    replace: "Trocar",
    remove: "Remover",
    keyLabel: "Chave de API do Google Cloud",
    keyPlaceholder: "Cole sua chave de API",
    save: "Salvar",
    cancel: "Cancelar",
    howTo: "Como conseguir uma chave",
    steps: [
      "Em console.cloud.google.com, crie um projeto (o faturamento precisa estar ativado).",
      'APIs e serviços → Biblioteca: ative a "Cloud Text-to-Speech API".',
      "APIs e serviços → Credenciais → Criar credenciais → Chave de API. Em Restrições de API, permita só a Cloud Text-to-Speech API.",
      "Cole a chave aqui.",
    ],
  },
  ollamaAddress: {
    label: "Endereço do Ollama",
    connecting: "Conectando…",
    test: "Testar",
    save: "Salvar",
    useThisComputer: (url) => `Usar este computador (${url})`,
    connected: (count) =>
      `✓ Conectado. ${count === 1 ? "1 modelo de chat encontrado" : `${count} modelos de chat encontrados`}.`,
    noAnswer: (reason) => `Salvo, mas ainda sem resposta. ${reason}`,
    help: (example, host) => (
      <>
        Para usar o Ollama em outro computador, informe o IP e a porta dele, por exemplo {example}.
        Inicie o Ollama lá com {host} para ele aceitar conexões. Suas conversas são enviadas para
        esse computador, sem criptografia a menos que o endereço comece com https, então use só um
        servidor e uma rede de confiança. As vozes Phonon também vêm dele.
      </>
    ),
  },
  llmBanner: {
    unreachable: (provider) =>
      provider
        ? `Não foi possível acessar o ${provider}, então o tutor não consegue responder.`
        : "Não foi possível acessar o modelo do tutor, então o tutor não consegue responder.",
    checking: "Verificando…",
  },
  toast: { dismiss: "Fechar" },
};
