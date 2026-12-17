// Local echo for the Mac cookie measurement: localhost:P/frame.html frames 127.0.0.1:P/echo.
const port = Number(process.argv[2]);
const log = (o: unknown) => console.log(JSON.stringify(o));
const names = (r: Request) => (r.headers.get("cookie") ?? "").split(";").map((p) => p.split("=")[0].trim()).filter(Boolean);
const html = (body: string, extra?: Headers) => {
  const h = extra ?? new Headers();
  h.set("content-type", "text/html; charset=utf-8");
  h.set("cache-control", "no-store");
  return new Response(`<!doctype html><meta charset="utf-8"><body>${body}</body>`, { headers: h });
};
Bun.serve({
  hostname: "127.0.0.1",
  port,
  fetch(r) {
    const u = new URL(r.url);
    log({ host: u.host, path: u.pathname, q: u.search, cookies: names(r) });
    if (u.pathname === "/first") {
      const h = new Headers();
      h.append("set-cookie", "F_PLAIN=1; Path=/; Max-Age=3600");
      h.append("set-cookie", "F_NONE=1; Path=/; Max-Age=3600; SameSite=None");
      h.append("set-cookie", "F_NONESEC=1; Path=/; Max-Age=3600; SameSite=None; Secure");
      return html(`<script>document.cookie="FJ_PLAIN=1; path=/; max-age=3600"; document.cookie="FJ_NONESEC=1; path=/; max-age=3600; samesite=none; secure";</script>first`, h);
    }
    if (u.pathname === "/frame.html") return html(`<iframe src="http://127.0.0.1:${port}/echo"></iframe>`);
    if (u.pathname === "/echo") {
      const h = new Headers();
      h.append("set-cookie", "H_PLAIN=1; Path=/; Max-Age=3600");
      h.append("set-cookie", "H_NONE=1; Path=/; Max-Age=3600; SameSite=None");
      h.append("set-cookie", "H_NONESEC=1; Path=/; Max-Age=3600; SameSite=None; Secure");
      return html(`<script>
        document.cookie="J_PLAIN=1; path=/; max-age=3600";
        document.cookie="J_NONE=1; path=/; max-age=3600; samesite=none";
        document.cookie="J_NONESEC=1; path=/; max-age=3600; samesite=none; secure";
        const i = new Image(); i.src = "/echo-back?seen=" + encodeURIComponent(document.cookie.split(";").map(p => p.split("=")[0].trim()).join(",")); document.body.append(i);
      </script>`, h);
    }
    if (u.pathname === "/echo-back") return new Response("", { status: 204 });
    return new Response("nf", { status: 404 });
  },
});
