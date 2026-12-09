// English texts, and the shape every other language must match (`Messages`).
// Texts with values are functions, so each language decides its own word
// order and plurals. Keep them short and plain, like the rest of the app.

import type { ReactNode } from "react";

export const en = {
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
