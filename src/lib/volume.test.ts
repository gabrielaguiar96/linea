import { describe, expect, test } from "bun:test";
import { HOLD_SCANS } from "./hold";
import { GESTURE_MS, VolumeControl } from "./volume";

const OWN = "linea:youtube";
function rig(at: number | null = 62) {
  const sent: number[] = [];
  const answers: ((took: boolean) => void)[] = [];
  let shown: number | null = null;
  const volume = new VolumeControl(
    (percent) => {
      sent.push(percent);
      return new Promise((resolve) => answers.push(resolve));
    },
    (percent) => (shown = percent),
  );
  volume.hears(at, OWN);
  const answer = async (took = true) => {
    answers.shift()!(took);
    for (let i = 0; i < 5; i++) await Promise.resolve();
  };
  return { volume, sent, answer, shown: () => shown };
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
    volume.step(20);
    await answer();
    for (let i = 0; i < HOLD_SCANS; i++) volume.hears(62, OWN);
    expect(shown()).toBe(62);
    volume.step(20);
    await answer(false);
    volume.hears(62, OWN);
    expect(shown()).toBe(62);
  });

  test("a mute goes back to the level heard before it", () => {
    const { volume, shown } = rig();
    volume.mute();
    expect(shown()).toBe(0);
    volume.mute();
    expect(shown()).toBe(62);
    // Down to nothing, step by step or by a drag: back to where the gesture began.
    for (let percent = 57; percent > -5; percent -= 5) volume.step(percent);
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
    volume.step(40);
    await Bun.sleep(GESTURE_MS + 50);
    volume.step(0);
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
});
