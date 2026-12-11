/**
 * A day's story for News talk's tests: Ella Mobile's own (`tests/news_fixtures.ts`).
 */

import type { DayNews } from "../news.ts";

/** "Area · Current affairs"'s headline, told for each level. */
export const METRO: DayNews = {
  headline: "Pune opens a new metro line",
  source: "The Hindu",
  place: "india",
  headlineHelp: {
    simple: "Pune starts a new train line in the city.",
    words: [{ word: "metro line", meaning: "a fast city train and its route" }],
    hindi: "पुणे में नई मेट्रो लाइन शुरू हुई",
  },
  tellings: {
    A2: {
      story: "Pune opened a new metro line this week. It goes from the city centre to the " +
        "airport. Trains come every ten minutes. Many people use it each day.",
      questions: [
        { ask: "Where does the metro go?", example: "It goes to the airport." },
        { ask: "Is a metro good for a city?", example: "Yes, it helps people travel." },
        { ask: "How do you travel around your town?", example: "I go by bus." },
      ],
    },
    B1: {
      story: "Pune has a new metro line. It goes from the city centre to the airport. " +
        "Trains come every ten minutes.",
      questions: [
        { ask: "Where does the new line go?", example: "It goes to the airport." },
        { ask: "Is a metro good for a big city?", example: "Yes, it saves a lot of time." },
        { ask: "How do you get around your town?", example: "I go everywhere by bus." },
      ],
    },
    B2: {
      story: "Pune opened a new metro line this week, linking the city centre with the " +
        "airport. Trains run every ten minutes, and the city hopes fewer people will drive.",
      questions: [
        { ask: "What does the new line link?", example: "The city centre and the airport." },
        {
          ask: "Will a metro make people drive less?",
          example: "Yes, if the trains are quick and cheap.",
        },
        { ask: "How do you usually travel to work?", example: "I usually take a shared auto." },
      ],
    },
    C1: {
      story: "Pune has opened a new metro line connecting the city centre with the airport. " +
        "With trains every ten minutes, the city hopes to ease its notorious traffic and " +
        "persuade commuters to leave their cars at home.",
      questions: [
        {
          ask: "What does the city hope the line will change?",
          example: "It hopes to ease the traffic.",
        },
        {
          ask: "What would persuade you to leave a car at home?",
          example: "A fast, reliable train near my home.",
        },
        {
          ask: "What is the worst part of your daily journey?",
          example: "The traffic jam near the flyover.",
        },
      ],
    },
  },
};
