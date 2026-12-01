import { describe, expect, it } from "vitest";

import en from "@/i18n/en.json";
import { lookup } from "@/i18n/keys";

import { GLOSSARY, helpLink, TOPIC_STEPS, TOPICS, topicFor } from "./topics";

describe("help topics", () => {
  const codes = Object.keys(en.errors);

  it("cover every error code the app can show, each exactly once", () => {
    const listed = TOPICS.flatMap((topic) => [...topic.codes]);
    expect(codes.filter((code) => topicFor(code) === null)).toEqual([]);
    expect(
      listed.filter((code) => !codes.includes(code)),
      "codes that do not exist",
    ).toEqual([]);
    expect(listed.length, "no code is in two topics").toBe(new Set(listed).size);
  });

  it("have their text written", () => {
    const keys = [
      ...TOPICS.flatMap((topic) => [
        `help.topics.${topic.id}.title`,
        `help.topics.${topic.id}.intro`,
        ...TOPIC_STEPS.map((step) => `help.topics.${topic.id}.steps.${step}`),
      ]),
      ...GLOSSARY.flatMap((word) => [`help.glossary.${word}.term`, `help.glossary.${word}.meaning`]),
    ];
    expect(keys.filter((key) => !lookup(en, key))).toEqual([]);
  });

  it("link an error to its topic", () => {
    expect(helpLink("ssh_auth_failed")).toBe("/help?topic=sshLogin");
    expect(helpLink("connector_clock_wrong")).toBe("/help?topic=pluginRequests");
    expect(helpLink("made_up")).toBeNull();
  });
});
