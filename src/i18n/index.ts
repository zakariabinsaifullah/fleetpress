import i18n from "i18next";
import { initReactI18next } from "react-i18next";

import bn from "./bn.json";
import en from "./en.json";
import { localDigits } from "./numbers";

export const LANGUAGES = ["en", "bn"] as const;
export type Language = (typeof LANGUAGES)[number];

const STORAGE_KEY = "fleetpress.language";

export function isLanguage(value: unknown): value is Language {
  return LANGUAGES.some((language) => language === value);
}

function storedLanguage(): Language {
  const stored = localStorage.getItem(STORAGE_KEY);
  return isLanguage(stored) ? stored : "en";
}

// `format` still works in i18next 27 but is no longer in its types, so it is passed
// through a variable rather than an object literal.
const interpolation = {
  escapeValue: false,
  alwaysFormat: true,
  format: localDigits,
};

void i18n.use(initReactI18next).init({
  resources: { en: { translation: en }, bn: { translation: bn } },
  lng: storedLanguage(),
  fallbackLng: "en",
  interpolation,
});

function applyLanguage(language: string) {
  document.documentElement.lang = language;
}

applyLanguage(i18n.language);
i18n.on("languageChanged", applyLanguage);

export async function setLanguage(language: Language): Promise<void> {
  localStorage.setItem(STORAGE_KEY, language);
  await i18n.changeLanguage(language);
}

export default i18n;
