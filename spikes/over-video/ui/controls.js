// The controls, the same ones wherever they are drawn: Linea's own page (today, A) or the video's page (B, as an
// initialization script). `lineaControls(host, how)`: `around` leaves the video its place and fills the rest (today);
// `over` is only the pieces, over the video, with a shade under them.
window.lineaControls = (host, how) => {
  const root = host.attachShadow({ mode: "open" });
  root.innerHTML = `<style>
    :host { all: initial; position: fixed; inset: 0; font: 500 13px system-ui, sans-serif; color: #fff; user-select: none; -webkit-user-select: none; }
    .all { position: absolute; inset: 0; border-radius: 18px; overflow: hidden; }
    .bg { position: absolute; inset: 0; background: linear-gradient(#27324f, #141a2b); transition: opacity .3s; }
    /* Never 0: WebKit throws away what it drew of it, and the first frame it is back in has holes (measured on macOS). */
    .over .bg { opacity: .002; }
    .shade { position: absolute; left: 0; right: 0; pointer-events: none; opacity: 0; }
    .over .shade { opacity: 1; }
    .shade.top { top: 0; height: 96px; background: linear-gradient(rgba(0,0,0,.6), transparent); }
    .shade.bottom { bottom: 0; height: 320px; background: linear-gradient(transparent, rgba(0,0,0,.45) 35%, rgba(0,0,0,.8)); }
    .strip { position: absolute; top: 0; left: 0; right: 0; height: 48px; display: flex; align-items: center; justify-content: space-between; padding: 0 10px; }
    button { all: unset; width: 30px; height: 30px; display: grid; place-items: center; border-radius: 7px; font-size: 15px; }
    button:focus-visible { outline: 2px solid #5b7cfa; }
    input { all: unset; width: 150px; height: 28px; padding: 0 10px; border-radius: 14px; background: rgba(0,0,0,.45); }
    .lines { position: absolute; left: 24px; right: 24px; bottom: 160px; height: 104px; overflow: hidden; font-weight: 750; font-size: 30px; line-height: 1.3; text-shadow: 0 1px 8px rgba(0,0,0,.6); }
    .lines div { height: 52px; white-space: nowrap; transition: opacity .5s; }
    .block { position: absolute; left: 20px; right: 20px; bottom: 18px; }
    .title { font-weight: 700; font-size: 15px; } .artist { opacity: .65; font-size: 15px; }
    .bar { height: 4px; border-radius: 2px; margin: 12px 0 6px; background: rgba(255,255,255,.25); overflow: hidden; }
    .fill { height: 4px; background: #fff; transform-origin: 0 0; }
    .times { display: flex; justify-content: space-between; font-size: 11px; opacity: .65; }
    .row { display: flex; align-items: center; justify-content: center; gap: 26px; position: relative; margin-top: 8px; }
    .row .play { width: 44px; height: 44px; font-size: 24px; border-radius: 22px; background: rgba(255,255,255,.18); }
    .volume { position: absolute; right: 0; } .queue { position: absolute; left: 0; }
  </style>
  <div class="all ${how}"><div class="bg"></div><div class="shade top"></div><div class="shade bottom"></div>
    <div class="strip" data-tauri-drag-region><span><button data-name="close">✕</button></span><input data-name="search" placeholder="Buscar"><span style="display:flex"><button data-name="form">▭</button><button data-name="mode">♫</button></span></div>
    <div class="lines"></div>
    <div class="block"><div class="title">Canção de teste</div><div class="artist">Linea</div>
      <div class="bar" data-name="progress"><div class="fill"></div></div><div class="times"><span class="at">0:00</span><span>3:20</span></div>
      <div class="row"><button class="queue" data-name="queue">≡</button><button data-name="previous">⏮</button><button class="play" data-name="play">⏸</button><button data-name="next">⏭</button><button class="volume" data-name="volume">🔊</button></div>
    </div></div>`;
  const $ = (one) => root.querySelector(one);
  const words = ["A primeira linha da canção", "A segunda vem logo depois", "E a terceira fica no lugar", "Até a quarta fechar o verso"];
  const lines = $(".lines");
  let line = -1;
  const began = performance.now();
  const ticks = { last: began, longest: 0, count: 0 };
  // As Linea's own page does with a song on: the played part at every frame (`src/lib/ticker.ts`), a line that turns with a slide.
  const frame = (now) => {
    ticks.longest = Math.max(ticks.longest, now - ticks.last);
    ticks.last = now;
    ticks.count += 1;
    const s = (now - began) / 1000;
    $(".fill").style.transform = `scaleX(${(s % 200) / 200})`;
    const at = `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
    if ($(".at").textContent !== at) $(".at").textContent = at;
    if (Math.floor(s / 3) !== line) {
      line = Math.floor(s / 3);
      lines.innerHTML = `<div>${words[line % 4]}</div><div style="opacity:.45">${words[(line + 1) % 4]}</div>`;
      for (const one of lines.children) one.animate([{ transform: "translateY(52px)" }, { transform: "none" }], { duration: 500, easing: "cubic-bezier(.2,.8,.2,1)" });
    }
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  const all = $(".all");
  let drawn = true;
  return {
    root,
    ticks: () => ({ ...ticks }),
    forget: () => Object.assign(ticks, { longest: 0, count: 0 }),
    over: (yes, slow = true) => {
      $(".bg").style.transition = slow ? "opacity .3s" : "none";
      all.classList.toggle("over", yes);
      all.classList.toggle("around", !yes);
      drawn = false;
      requestAnimationFrame(() => requestAnimationFrame(() => (drawn = true)));
    },
    /** What `over` last changed was drawn. */
    drawn: () => drawn,
    /** What of the controls is under a point of the page. */
    at: (x, y) => {
      const one = root.elementFromPoint(x, y);
      return one ? one.closest("[data-name]")?.dataset.name ?? (one.closest("[data-tauri-drag-region]") ? "drag" : "nothing") : null;
    },
    focus: () => $("input").focus(),
    focused: () => ({ page: document.hasFocus(), on: root.activeElement?.dataset.name ?? null }),
  };
};
