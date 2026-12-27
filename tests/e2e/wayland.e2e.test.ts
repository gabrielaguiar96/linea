// Linea's window on a Wayland desktop (Linux): it is a window of the desktop's X server, it has every size the app gives it,
// and it says, through a change of form, where its content ends, so that a compositor that frames every window frames that
// (src-tauri/src/desktop.rs, outline.rs). The desktop is sway, on no screen, which says of itself what COSMIC does. It has not
// COSMIC's own fault, of telling a window that floats that it is tiled: what is held here is what keeps Linea away from it.
// LINEA_E2E_WAYLAND=1 selects it:
//   LINEA_E2E=1 LINEA_E2E_WAYLAND=1 LINEA_HEADLESS_WAYLAND=1 LINEA_LRCLIB_URL=http://127.0.0.1:17912 \
//     LINEA_NETEASE_URL=http://127.0.0.1:17912 sh scripts/headless/run-linux.sh "bun test tests/e2e/wayland.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { run } from "../../tools/linea-ctl";
import { WIDE_SIZE } from "../../src/lib/design";
import { okWith } from "./ctl-ok";
import { preferMotion } from "./line-step";
import { startLyricsFake, THE_CURE } from "./lyrics-fake";
import { invoked, placedOnScreen } from "./screen-place";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);
const evaluate = async (expression: string) => ((await ctlOk("eval", expression)) as { value: string }).value;

type Size = { width: number; height: number };
type Node = { shell?: string; window?: number; window_properties?: { class: string }; rect: Size & { x: number; y: number }; geometry: Size; nodes: Node[]; floating_nodes: Node[] };

function said(command: string[]): string {
  const { exitCode, stdout, stderr } = Bun.spawnSync(command);
  if (exitCode !== 0) throw new Error(`${command.join(" ")}: exit ${exitCode}, ${stderr}`);
  return stdout.toString();
}
/** Linea's window, as the desktop has it. */
function onDesktop(): Node {
  const all = (node: Node): Node[] => [node, ...[...node.nodes, ...node.floating_nodes].flatMap(all)];
  const found = all(JSON.parse(said(["swaymsg", "-t", "get_tree", "-r"]))).filter((node) => node.window_properties?.class === "Linea");
  expect(found).toHaveLength(1);
  return found[0];
}
/** How much of the window, at its right and at its foot, it says is not its content. */
function past(id: number): [number, number] {
  const [left, right, top, foot] = (/= (.*)/.exec(said(["xprop", "-id", String(id), "_GTK_FRAME_EXTENTS"]))?.[1] ?? "0, 0, 0, 0").split(", ").map(Number);
  expect([left, top]).toEqual([0, 0]);
  return [right, foot];
}

const HANG = 30_000;
async function until(condition: () => Promise<boolean>): Promise<void> {
  for (const deadline = Date.now() + HANG; !(await condition()); await Bun.sleep(50)) {
    if (Date.now() > deadline) throw new Error("it never came");
  }
}
const still = async () => (await evaluate("String(!document.querySelector('[data-form-moving]') && !document.getElementById('linea').style.width)")) === "true";

type Look = { size: Size; past: [number, number] };
/** Presses the button of a form, and looks at the window until it rests. */
async function change(action: string): Promise<{ looks: Look[]; rests: Look }> {
  const id = onDesktop().window!;
  const look = (): Look => ({ past: past(id), size: onDesktop().geometry });
  const before = await evaluate("document.getElementById('linea').dataset.surface");
  await ctlOk("click", `[data-action=${action}]`);
  const looks: Look[] = [];
  await until(async () => {
    for (let i = 0; i < 5; i += 1) looks.push(look());
    return (await evaluate("document.getElementById('linea').dataset.surface")) !== before && (await still());
  });
  // What a compositor may still do to the size comes after it.
  await Bun.sleep(300);
  const rests = look();
  const { width, height } = (await ctlOk("window")) as Size;
  expect(rests).toMatchObject({ size: { width, height }, past: [0, 0] });
  return { looks, rests };
}

describe.if(process.env.LINEA_E2E_WAYLAND === "1")("the window on a Wayland desktop, in the background", () => {
  let lyrics: ReturnType<typeof startLyricsFake>;
  beforeAll(async () => {
    lyrics = startLyricsFake();
    await ctlOk("fake", "--title", THE_CURE.title, "--artist", THE_CURE.artist, "--duration", String(THE_CURE.durationMs), "--position", "15000");
    await ctlOk("wait", "--state", "found", "--timeout", "10000");
    await until(async () => (await evaluate("document.getElementById('linea').dataset.surface")) === "column" && (await still()));
    await preferMotion(evaluate, "full");
  }, HANG);
  afterAll(() => lyrics?.stop());

  test("it_is_a_window_of_the_desktops_x_server_and_leaves_the_corners_to_the_compositor", async () => {
    expect(process.env.WAYLAND_DISPLAY).toBeTruthy();
    expect(onDesktop().shell).toBe("xwayland");
    expect(await evaluate("getComputedStyle(document.documentElement).getPropertyValue('--panel-radius').trim()")).toBe("0px");
  });

  test("a_pixel_of_the_page_is_one_of_the_window_at_a_scale_that_is_not_whole", async () => {
    // (`run-linux.sh` gives the session the letters of a scale of 1.5.)
    const { width, height } = onDesktop().geometry;
    expect(await evaluate("JSON.stringify([innerWidth, innerHeight, devicePixelRatio])")).toBe(JSON.stringify([width, height, 1]));
  });

  test("the_strip_on_a_video_never_goes_there", async () => {
    await until(async () => ((await ctl("state")).output as { browser: { attachBlocked: string | null } | null }).browser?.attachBlocked === "platform");
  });

  // COSMIC puts no window where it asks to be, and takes the asking for the size the window had: two columns by the screen's
  // edge went back to one.
  test("a_window_that_grows_past_the_screens_edge_is_never_asked_to_move", async () => {
    const { rect, geometry } = onDesktop();
    const screen = (JSON.parse(said(["swaymsg", "-t", "get_outputs", "-r"])) as { rect: Size }[])[0].rect;
    try {
      said(["swaymsg", "[class=Linea]", "move", "absolute", "position", String(screen.width - geometry.width), "0"]);
      // The page of the app has to see it there: it is what says how far past the edge the window would go.
      await until(async () => (await placedOnScreen(evaluate)).window.x === screen.width - geometry.width);
      const way = await invoked<{ by: [number, number]; size: Size }>(evaluate, "stretch_window", { content: geometry, to: { ...WIDE_SIZE } });
      expect(way).toMatchObject({ by: [0, 0], size: { width: WIDE_SIZE.width } });
    } finally {
      await invoked(evaluate, "resize_window", { width: geometry.width, height: geometry.height });
      said(["swaymsg", "[class=Linea]", "move", "absolute", "position", String(rect.x), String(rect.y)]);
    }
  }, HANG);

  test("every_form_has_the_size_the_app_gives_it_and_the_frame_goes_with_the_content", async () => {
    const one = onDesktop().geometry;
    expect(past(onDesktop().window!)).toEqual([0, 0]);

    const wide = await change("twoColumns");
    expect(wide.rests.size).toMatchObject({ width: WIDE_SIZE.width });
    const back = await change("oneColumn");
    expect(back.rests.size).toEqual(one);
    const bar = await change("dock");
    expect(bar.rests.size.height).toBeLessThan(100);
    const open = await change("expand");
    expect(open.rests.size).toEqual(one);

    // On its way the window is as big as the bigger of the two, and says what of it is not drawn on: less and less as it
    // grows, more and more as it shrinks.
    const way = (looks: Look[], axis: 0 | 1) => looks.map((look) => look.past[axis]).filter((px, i, all) => px > 0 && px !== all[i - 1]);
    const rises = (steps: number[]) => steps.every((px, i) => i === 0 || px > steps[i - 1]);
    const ways = { wide: way(wide.looks, 0).reverse(), back: way(back.looks, 0), bar: way(bar.looks, 1), open: way(open.looks, 1).reverse() };
    console.log(JSON.stringify(ways));
    for (const steps of Object.values(ways)) {
      expect(steps.length).toBeGreaterThan(3);
      expect(rises(steps)).toBe(true);
    }
  }, 4 * HANG);
});
