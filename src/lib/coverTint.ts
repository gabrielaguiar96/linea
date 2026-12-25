// Origem: lyric-overlay-plus 346c2e17:src/lib/coverTint.ts
/**
 * A espera para ler uma capa por canvas. A tinta da borda que este arquivo tirava da capa (o vidro, o
 * degradê da superfície) saiu com o redesenho: o fundo de toda janela é o `Backdrop`, e o véu dele é
 * medido pelo `veil.ts`, o único leitor de capa, que usa esta espera.
 */

/**
 * Espera a capa poder ser LIDA por canvas, não só carregada.
 *
 * No WKWebView o `load` de uma capa JPEG chega antes de ela ser desenhável: o
 * canvas lê TRANSPARENTE no `load`, via `createImageBitmap` também, e numa
 * execução fria até logo depois do `decode()` — medido em 2026-09-30 com a
 * capa de "Dirty Wings". O Chromium do rig não tem isso, então o rig nunca
 * viu. Amostrar ali dava lente 0 e cor de vidro tirada de pixels vazios.
 *
 * `setTimeout`, e NÃO `requestAnimationFrame`: o rAF não dispara com a janela
 * oculta. Esgotadas as tentativas, segue assim mesmo — o pior caso é o de
 * antes.
 */
export async function waitUntilReadable(image: HTMLImageElement, attempts = 10): Promise<void> {
  await image.decode().catch(() => undefined);
  const canvas = document.createElement("canvas");
  canvas.width = 2;
  canvas.height = 2;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) return;
  for (let i = 0; i < attempts; i++) {
    try {
      context.clearRect(0, 0, 2, 2);
      context.drawImage(image, 0, 0, 2, 2);
      const { data } = context.getImageData(0, 0, 2, 2);
      if (data[3] > 0 || data[7] > 0 || data[11] > 0 || data[15] > 0) return;
    } catch {
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}
