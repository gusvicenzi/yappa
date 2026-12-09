// Brazilian Portuguese texts. Informal "você", short and plain, like the
// English ones. The shape comes from `en.tsx`.

import type { Messages } from "./en";

export const ptBR: Messages = {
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
