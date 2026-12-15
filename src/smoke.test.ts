import { describe, expect, it } from "vitest";

describe("harness", () => {
  it("runs jsdom vitest suite", () => {
    document.body.innerHTML = "<div id='app'></div>";
    expect(document.getElementById("app")).not.toBeNull();
  });
});
