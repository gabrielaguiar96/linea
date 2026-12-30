import { describe, expect, test } from "bun:test";
import { windowKey } from "./shortcuts";

const key = (key: string, more: Partial<KeyboardEvent> = {}, on = "") =>
  ({ key, code: "", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, isComposing: false, defaultPrevented: false, target: { closest: (all: string) => (on !== "" && all.split(", ").includes(on) ? {} : null) }, ...more }) as unknown as KeyboardEvent;

describe("the window's keys", () => {
  test("space_plays_but_where_it_is_a_letter_or_a_press", () => {
    expect(windowKey(key(" "), false)).toBe("play");
    for (const on of ["input", "textarea", "[contenteditable]", "button", "[role=button]", "a[href]"]) expect(windowKey(key(" ", {}, on), false)).toBeNull();
    for (const more of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }, { shiftKey: true }, { isComposing: true }, { defaultPrevented: true }]) expect(windowKey(key(" ", more), true)).toBeNull();
  });

  test("the_search_is_ctrl_f_and_cmd_f_on_a_mac_in_a_field_too", () => {
    for (const mac of [false, true]) {
      const [own, other] = mac ? [{ metaKey: true }, { ctrlKey: true }] : [{ ctrlKey: true }, { metaKey: true }];
      expect(windowKey(key("f", own, "input"), mac)).toBe("search");
      expect(windowKey(key("F", own), mac)).toBe("search"); // caps lock
      for (const not of [other, {}, { ...own, ...other }, { ...own, shiftKey: true }, { ...own, altKey: true }]) expect(windowKey(key("f", not), mac)).toBeNull();
      expect(windowKey(key("g", own), mac)).toBeNull();
    }
  });

  test("the_search_is_the_key_of_the_f_in_another_alphabet_and_the_letter_in_another_layout", () => {
    expect(windowKey(key("а", { code: "KeyF", ctrlKey: true }), false)).toBe("search");
    expect(windowKey(key("u", { code: "KeyF", ctrlKey: true }), false)).toBeNull(); // Dvorak's
    expect(windowKey(key("f", { code: "KeyY", ctrlKey: true }), false)).toBe("search");
  });

  test("esc_closes_but_not_while_a_word_is_being_written", () => {
    expect(windowKey(key("Escape", {}, "input"), false)).toBe("close");
    expect(windowKey(key("Escape", { isComposing: true }, "input"), false)).toBeNull();
  });
});
