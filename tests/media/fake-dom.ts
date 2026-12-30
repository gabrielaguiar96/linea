// A small DOM with a clock of its own, for scripts that run in a page (src-tauri/src/ytmusic/page.js, and the
// fake page it steers): elements, classes, simple selectors, events, the top layer (`popover`) and
// `MutationObserver`. It draws nothing: what is seen is tested in a real browser
// (tests/media/ytmusic-page.browser.test.ts).

type Listener = (event: FakeEvent) => void;

export class FakeEvent {
  detail: unknown;
  bubbles: boolean;
  constructor(public type: string, init: { detail?: unknown; bubbles?: boolean } = {}) {
    this.detail = init.detail;
    this.bubbles = init.bubbles ?? false;
  }
}

export class FakeElement {
  tagName: string;
  id = "";
  textContent = "";
  parent: FakeElement | null = null;
  children: FakeElement[] = [];
  popover: string | null = null;
  style: Record<string, string> & { setProperty: (name: string, value: string) => void };
  private open = false;
  private classes = new Set<string>();
  private listeners = new Map<string, Listener[]>();
  private captures = new Map<string, Listener[]>();
  readonly classList = {
    add: (...names: string[]) => names.forEach((name) => this.classes.add(name)),
    remove: (...names: string[]) => names.forEach((name) => this.classes.delete(name)),
    contains: (name: string) => this.classes.has(name),
    toggle: (name: string, on = !this.classes.has(name)) => (on ? this.classes.add(name) : this.classes.delete(name), on),
  };

  constructor(private dom: FakeDom, tag: string) {
    this.tagName = tag.toUpperCase();
    const style: Record<string, string> = {};
    this.style = Object.assign(style, { setProperty: (name: string, value: string) => void (style[name] = value) }) as FakeElement["style"];
  }

  get className() {
    return [...this.classes].join(" ");
  }
  set className(value: string) {
    this.classes = new Set(value.split(/\s+/).filter(Boolean));
  }
  get isConnected(): boolean {
    return this === this.dom.root || (this.parent?.isConnected ?? false);
  }

  append(...nodes: FakeElement[]) {
    for (const node of nodes) {
      node.remove();
      node.parent = this;
      this.children.push(node);
    }
    if (this.isConnected) this.dom.mutated();
  }
  remove() {
    if (!this.parent) return;
    const was = this.isConnected;
    this.parent.children.splice(this.parent.children.indexOf(this), 1);
    this.parent = null;
    for (const node of [this, ...this.all()]) node.open = false; // out of the document, out of the top layer
    if (was) this.dom.mutated();
  }
  all(): FakeElement[] {
    return this.children.flatMap((child) => [child, ...child.all()]);
  }

  matches(selector: string): boolean {
    return selector.split(",").some((one) => {
      const parts = one.trim().split(/\s+/);
      if (!this.is(parts.pop()!)) return false;
      let above = this.parent;
      for (const part of parts.reverse()) {
        while (above && !above.is(part)) above = above.parent;
        if (!above) return false;
        above = above.parent;
      }
      return true;
    });
  }
  private is(compound: string): boolean {
    const pieces = compound.match(/:popover-open|[#.]?[\w-]+/g) ?? [];
    if (pieces.join("") !== compound) throw new Error(`fake DOM: selector not supported: ${compound}`);
    return pieces.every((piece) => {
      if (piece === ":popover-open") return this.open;
      if (piece[0] === "#") return this.id === piece.slice(1);
      if (piece[0] === ".") return this.classes.has(piece.slice(1));
      return this.tagName === piece.toUpperCase();
    });
  }
  querySelectorAll(selector: string): FakeElement[] {
    return this.all().filter((el) => el.matches(selector));
  }
  querySelector(selector: string): FakeElement | null {
    return this.querySelectorAll(selector)[0] ?? null;
  }

  showPopover() {
    if (!this.isConnected || this.popover === null || this.open) throw new Error("InvalidStateError");
    this.open = true;
  }
  /** Everything in the document is drawn: this DOM has no styles. */
  getClientRects(): object[] {
    return this.isConnected ? [{}] : [];
  }
  hidePopover() {
    this.open = false;
  }

  /** Read by nobody here: the page's own styles go by it. */
  setAttribute(_name: string, _value: string) {}
  removeAttribute(name: string) {
    if (name !== "popover") throw new Error(`fake DOM: attribute not supported: ${name}`);
    this.popover = null;
    this.open = false;
  }
  scrollIntoView() {
    this.dispatchEvent(new FakeEvent("fake-in-sight"));
  }

  addEventListener(type: string, listener: Listener, capture: unknown = false) {
    const listeners = capture === true ? this.captures : this.listeners;
    listeners.set(type, [...(listeners.get(type) ?? []), listener]);
  }
  /** Those above that capture it hear of it first, whether it bubbles or not. */
  dispatchEvent(event: FakeEvent, bubbled = false) {
    const above: FakeElement[] = [];
    for (let one = this.parent; one && !bubbled; one = one.parent) above.unshift(one);
    for (const one of above) for (const listener of one.captures.get(event.type) ?? []) listener(event);
    for (const listener of this.listeners.get(event.type) ?? []) listener(event);
    if (event.bubbles) this.parent?.dispatchEvent(event, true);
  }
  click() {
    this.dispatchEvent(new FakeEvent("click", { bubbles: true }));
  }
}

const HIDDEN_TIMER_MS = 1_000;

/** Lets every promise already settled run its callbacks. */
const settle = () => new Promise<void>((resolve) => setImmediate(resolve));

export class FakeDom {
  root = new FakeElement(this, "html");
  body = new FakeElement(this, "body");
  now = 1_766_000_000_000;
  /** The page is out of sight: a timer set then takes a second at least. */
  hidden = false;
  private timers: { at: number; every: number | null; run: () => void; id: number }[] = [];
  private lastId = 0;
  private observers: (() => void)[] = [];
  private pending = false;

  constructor() {
    this.root.append(this.body);
  }

  mutated() {
    if (this.pending || !this.observers) return;
    this.pending = true;
    queueMicrotask(() => {
      this.pending = false;
      for (const observer of [...this.observers]) observer();
    });
  }

  /** The globals a page's script runs under. `media`: its timers stand for the network and the video, which go on out
   *  of sight as they do in it. */
  globals(media = false) {
    const dom = this;
    const add = (run: () => void, ms: number, every: number | null) => (this.timers.push({ at: this.now + Math.max(ms || 0, this.hidden && !media ? HIDDEN_TIMER_MS : 0), every, run, id: ++this.lastId }), this.lastId);
    const clear = (id: number) => void (this.timers = this.timers.filter((timer) => timer.id !== id));
    return {
      document: {
        documentElement: this.root,
        body: this.body,
        get hidden() {
          return dom.hidden;
        },
        // Caught on its way down: the test sends it to the root itself.
        addEventListener: (type: string, listener: Listener, capture?: unknown) => this.root.addEventListener(type, listener, capture),
        createElement: (tag: string) => new FakeElement(this, tag),
        getElementById: (id: string) => this.root.querySelector(`#${id}`),
        querySelector: (selector: string) => this.root.querySelector(selector),
        querySelectorAll: (selector: string) => this.root.querySelectorAll(selector),
      },
      setTimeout: (run: () => void, ms: number) => add(run, ms, null),
      setInterval: (run: () => void, ms: number) => add(run, ms, ms),
      clearTimeout: clear,
      clearInterval: clear,
      Date: { now: () => this.now },
      CustomEvent: FakeEvent,
      HTMLElement: class {},
      customElements: { define() {} }, // what an element of the page's own makes is seen in the real browser
      MutationObserver: class {
        constructor(private run: () => void) {}
        observe() {
          dom.observers.push(this.run);
        }
      },
    };
  }

  private busy = new Set<Promise<unknown>>();
  /** Work outside this clock (a body being read): time does not pass until it is done. */
  waitFor<T>(work: Promise<T>): Promise<T> {
    const done = work.catch(() => {}).then(() => settle()).then(() => void this.busy.delete(done));
    this.busy.add(done);
    return work;
  }
  private async rest() {
    await settle();
    while (this.busy.size > 0) {
      await Promise.all(this.busy);
      await settle();
    }
  }

  /** Moves the clock, running what is due on the way, and the promises in between. */
  async advance(ms: number) {
    const end = this.now + ms;
    await this.rest();
    for (;;) {
      const next = this.timers.reduce<(typeof this.timers)[number] | null>((first, timer) => (timer.at <= end && (!first || timer.at < first.at) ? timer : first), null);
      if (!next) break;
      this.now = next.at;
      if (next.every === null) this.timers.splice(this.timers.indexOf(next), 1);
      else next.at += next.every;
      next.run();
      await this.rest();
    }
    this.now = end;
  }
}
