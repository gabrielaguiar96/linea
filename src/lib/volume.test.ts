import { describe, expect, test } from "bun:test";
import { STATE_TICK_MS } from "./autoCompact";
import { HOLD_SCANS } from "./hold";
import type { WireVolume } from "./state";
import { GESTURE_MS, VOLUME_STEP, VolumeControl, volumeShortcut } from "./volume";

const OWN = "linea:youtube";
const turns = async () => {
  for (let i = 0; i < 8; i++) await Promise.resolve();
};
function rig(at: WireVolume | null = 62) {
  const sent: number[] = [];
  const answers: ((took: boolean) => void)[] = [];
  const questions: ((level: number | null) => void)[] = [];
  let shown: WireVolume | null = null;
  const volume = new VolumeControl(
    (percent) => {
      sent.push(percent);
      return new Promise((resolve) => answers.push(resolve));
    },
    () => new Promise((resolve) => questions.push(resolve)),
    (level) => (shown = level),
  );
  volume.hears(at, OWN);
  const answer = async (took = true) => {
    answers.shift()!(took);
    await turns();
  };
  return { volume, sent, answer, questions, shown: () => shown };
}

describe("the volume", () => {
  test("it shows the player's, whoever changed it, and none where there is none", () => {
    const { volume, shown } = rig();
    expect(shown()).toBe(62);
    volume.hears(30, OWN);
    expect(shown()).toBe(30);
    volume.hears(null, OWN);
    expect(shown()).toBeNull();
    volume.mute();
    expect(shown()).toBeNull();
  });

  test("a drag sends one at a time, and the last one always", async () => {
    const { volume, sent, answer, shown } = rig();
    for (const percent of [60, 50, 41, 40]) volume.drag(percent);
    expect([sent, shown()]).toEqual([[60], 40]);
    await answer();
    expect(sent).toEqual([60, 40]);
    await answer();
    expect(sent).toEqual([60, 40]);
  });

  test("what the person asked for stays until the state agrees, and for as long as it is in their hand", async () => {
    const { volume, answer, shown } = rig();
    volume.drag(20);
    await answer();
    for (let i = 0; i < 3 * HOLD_SCANS; i++) volume.hears(62, OWN);
    expect(shown()).toBe(20);
    volume.release();
    volume.hears(62, OWN);
    expect(shown()).toBe(20);
    volume.hears(21, OWN); // the nearest step it has
    expect(shown()).toBe(21);
    volume.hears(80, OWN);
    expect(shown()).toBe(80);
  });

  test("a player that never does it has the last word, and one that refuses has it at once", async () => {
    const { volume, answer, shown } = rig();
    volume.to(20);
    await answer();
    for (let i = 0; i < HOLD_SCANS; i++) volume.hears(62, OWN);
    expect(shown()).toBe(62);
    volume.to(20);
    await answer(false);
    volume.hears(62, OWN);
    expect(shown()).toBe(62);
  });

  test("the state says nothing while nothing changes: a player that never does it, or refuses, has the last word all the same", async () => {
    const { volume, answer, shown } = rig();
    volume.to(20);
    await answer();
    await Bun.sleep((HOLD_SCANS - 1) * STATE_TICK_MS - 100);
    expect(shown()).toBe(20);
    await Bun.sleep(STATE_TICK_MS + 200);
    expect(shown()).toBe(62);
    volume.to(20);
    await answer(false);
    expect(shown()).toBe(20);
    await Bun.sleep(STATE_TICK_MS + 100);
    expect(shown()).toBe(62);
  });

  test("a mute goes back to the level heard before it", () => {
    const { volume, shown } = rig();
    volume.mute();
    expect(shown()).toBe(0);
    volume.mute();
    expect(shown()).toBe(62);
    // Down to nothing, step by step or by a drag: back to where the gesture began.
    for (let steps = 0; steps < 14; steps++) volume.step(-5);
    expect(shown()).toBe(0);
    volume.mute();
    expect(shown()).toBe(62);
    for (const percent of [30, 2, 0]) volume.drag(percent);
    volume.release();
    volume.mute();
    expect(shown()).toBe(62);
  });

  test("where a gesture rests above silence is what a mute goes back to", async () => {
    const { volume, shown } = rig();
    volume.step(-22);
    await Bun.sleep(GESTURE_MS + 50);
    volume.to(0);
    volume.mute();
    expect(shown()).toBe(40);
  });

  test("another player's level is its own: nothing asked of the last one is shown for it", () => {
    const { volume, shown } = rig();
    volume.mute();
    volume.hears(0, "mpris:vlc");
    expect(shown()).toBe(0);
    volume.mute();
    expect(shown()).toBe(50); // nobody ever heard it
  });

  describe("of a player nobody was asked about", () => {
    test("nothing is asked until the person uses it, and then once", async () => {
      const { volume, sent, questions, shown } = rig("unasked");
      for (let i = 0; i < 5; i++) volume.hears("unasked", OWN);
      expect([shown(), questions.length]).toEqual(["unasked", 0]);
      volume.mute();
      volume.hears("unasked", OWN);
      volume.mute();
      volume.mute();
      expect([shown(), questions.length, sent]).toEqual(["unasked", 1, []]);
      // Allowed, and the state may say so before the answer does.
      volume.hears(48, OWN);
      questions[0]!(48);
      await turns();
      expect([shown(), sent[0]]).toEqual([0, 0]);
      volume.mute();
      expect(shown()).toBe(48);
    });

    test("a step counts from the level it was at, and a drag goes where the hand is", async () => {
      const steps = rig("unasked");
      steps.volume.step(5);
      steps.volume.step(5);
      steps.questions[0]!(40);
      await turns();
      expect(steps.shown()).toBe(50);

      const { volume, sent, questions, shown } = rig("unasked");
      for (const percent of [70, 50, 30]) volume.drag(percent);
      volume.release(); // the question took the pointer
      questions[0]!(62);
      await turns();
      expect([shown(), sent]).toEqual([30, [30]]);
    });

    test("a no takes the speaker away, and nothing the person did is done later", async () => {
      const { volume, sent, questions, shown } = rig("unasked");
      volume.mute();
      questions[0]!(null);
      await turns();
      volume.hears(null, OWN);
      expect(shown()).toBeNull();
      // Allowed in the system's settings, much later.
      volume.hears(33, OWN);
      expect([shown(), sent, questions.length]).toEqual([33, [], 1]);
    });

    test("an answer that comes once another player plays is not about it", async () => {
      const { volume, sent, questions, shown } = rig("unasked");
      volume.mute();
      volume.hears(80, "mpris:vlc");
      questions[0]!(48);
      await turns();
      expect([shown(), sent]).toEqual([80, []]);
    });
  });
});

describe("another player while one is being told", () => {
  test("the new one is told at once, and the old one's answer is not about it", async () => {
    const { volume, sent, answer, shown } = rig(62);
    volume.drag(40);
    volume.release();
    volume.hears(80, "mpris:vlc");
    expect(shown()).toBe(80);
    volume.drag(30);
    volume.release();
    expect(sent).toEqual([40, 30]);
    await answer(false); // the old one refused
    volume.hears(80, "mpris:vlc"); // a state from before the new one was told
    expect(shown()).toBe(30);
    await answer();
    expect(sent).toEqual([40, 30]);
  });
});

describe("the window's keys", () => {
  const key = (key: string, more: object = {}) => ({ key, altKey: false, shiftKey: false, metaKey: false, ctrlKey: false, target: null, ...more }) as unknown as KeyboardEvent;
  test("are the platform's own modifier and an arrow, and nothing else", () => {
    expect(volumeShortcut(key("ArrowUp", { metaKey: true }), true)).toBe(VOLUME_STEP);
    expect(volumeShortcut(key("ArrowDown", { ctrlKey: true }), false)).toBe(-VOLUME_STEP);
    expect(volumeShortcut(key("ArrowUp", { ctrlKey: true }), true)).toBe(0);
    expect(volumeShortcut(key("ArrowUp", { metaKey: true }), false)).toBe(0);
    expect(volumeShortcut(key("ArrowUp"), false)).toBe(0);
    expect(volumeShortcut(key("ArrowUp", { ctrlKey: true, shiftKey: true }), false)).toBe(0);
    expect(volumeShortcut(key("ArrowLeft", { ctrlKey: true }), false)).toBe(0);
  });
  test("are the field's where one types", () => {
    expect(volumeShortcut(key("ArrowUp", { ctrlKey: true, target: { closest: () => ({}) } }), false)).toBe(0);
  });
});
