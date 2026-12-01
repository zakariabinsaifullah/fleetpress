import { describe, expect, it } from "vitest";

import { localDigits } from "./numbers";

describe("numbers in sentences", () => {
  it("use Bangla digits in Bangla and plain digits in English", () => {
    expect(localDigits(12, undefined, "bn")).toBe("১২");
    // No thousands separator: ports and similar numbers must read as typed.
    expect(localDigits(2222, undefined, "en")).toBe("2222");
    expect(localDigits("6.4.2", undefined, "bn")).toBe("6.4.2");
  });
});
