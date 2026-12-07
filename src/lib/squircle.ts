// Origem: lyric-overlay-plus 346c2e17:src/lib/squircle.ts
/**
 * O canto CONTÍNUO do painel — o `style: .continuous` do SwiftUI, em CSS.
 *
 * GÊMEO EM SWIFT: `RoundedRectangle(cornerRadius: LineaDesign.Layout.panelRadius,
 * style: .continuous)`, usado no `GlassPanel`, no `RootView` e no dock.
 *
 * Por que existe: os dois lados usam o MESMO número (18), e ainda assim a
 * janela web parecia quadrada ao lado da nativa. O número não é o problema — a
 * CURVA é. `border-radius` desenha um arco de círculo, que encontra a aresta
 * num ponto de curvatura descontínua; o `.continuous` da Apple abre bem mais
 * ao longo da borda e chega nela suavemente. Medido na captura da janela: o
 * arco circular fecha em ~15pt, e é essa dureza que o dono chamou de quadrada.
 *
 * `corner-shape: squircle` resolveria numa linha e NÃO existe nesta WKWebView
 * (sondado: `getComputedStyle` devolve vazio). `clip-path: path()` existe, e é
 * por ele que a forma é desenhada.
 *
 * A construção é a de três segmentos (Bézier → arco → Bézier) por canto, a
 * mesma que o Figma usa para o seu "corner smoothing": a curvatura entra
 * gradualmente em vez de saltar de reta para arco. `SMOOTHING = 0.6` é o valor
 * que reproduz o canto do iOS/macOS.
 */

/**
 * Quanto o canto se afasta do arco de círculo. 0 = `border-radius`, 1 = todo Bézier.
 *
 * 0,5 não é gosto: é o valor que faz a curva casar com a janela nativa MEDIDA.
 * Capturando as duas janelas e procurando o primeiro pixel 100% opaco na linha
 * de cima, a nativa fecha em 27pt; `(1 + 0,5) × 18 = 27`. Com o 0,6 do preset
 * do iOS a web fechava em 29pt — mesma família de curva, 2pt de folga.
 */
const SMOOTHING = 0.5;

const rad = (graus: number) => (graus * Math.PI) / 180;

/**
 * Os cinco comprimentos que descrevem um canto, derivados do raio.
 *
 * Só o ramo "raio pequeno perto do lado" está implementado, e de propósito: o
 * painel é no mínimo 380×54 com raio 18, então `raio <= metadeMenorLado / 2`
 * vale sempre. O `Math.min` abaixo é o guarda que mantém isso verdadeiro se
 * alguém encolher a janela — sem ele um raio grande demais desenharia um
 * caminho que se cruza.
 */
function medidasDoCanto(raio: number, metadeMenorLado: number) {
  const r = Math.min(raio, metadeMenorLado / 2);
  // Onde a curva começa, contada a partir do vértice: quanto maior o
  // amaciamento, mais cedo ela sai da reta.
  const p = Math.min((1 + SMOOTHING) * r, metadeMenorLado);
  const beta = 90 * (1 - SMOOTHING);
  const alpha = 45 * SMOOTHING;
  const theta = (90 - beta) / 2;

  // O trecho que continua sendo arco de círculo, no meio do canto.
  const arco = Math.sin(rad(beta / 2)) * r * Math.SQRT2;

  const p3p4 = r * Math.tan(rad(theta / 2));
  const c = p3p4 * Math.cos(rad(alpha));
  const d = c * Math.tan(rad(alpha));
  const b = (p - arco - c - d) / 3;
  const a = 2 * b;

  return { r, p, a, b, c, d, arco };
}

/**
 * O caminho SVG do painel inteiro, para `clip-path: path("…")`.
 *
 * Sentido horário a partir do topo. Cada canto são três comandos relativos:
 * Bézier de entrada, arco, Bézier de saída — espelhados em cada quadrante.
 */
export function squirclePath(largura: number, altura: number, raio: number): string {
  const metade = Math.min(largura, altura) / 2;
  const { r, p, a, b, c, d, arco } = medidasDoCanto(raio, metade);
  const n = (valor: number) => Number(valor.toFixed(3));

  const superiorDireito = `c ${n(a)} 0 ${n(a + b)} 0 ${n(a + b + c)} ${n(d)} a ${n(r)} ${n(r)} 0 0 1 ${n(arco)} ${n(arco)} c ${n(d)} ${n(c)} ${n(d)} ${n(b + c)} ${n(d)} ${n(a + b + c)}`;
  const inferiorDireito = `c 0 ${n(a)} 0 ${n(a + b)} ${n(-d)} ${n(a + b + c)} a ${n(r)} ${n(r)} 0 0 1 ${n(-arco)} ${n(arco)} c ${n(-c)} ${n(d)} ${n(-(b + c))} ${n(d)} ${n(-(a + b + c))} ${n(d)}`;
  const inferiorEsquerdo = `c ${n(-a)} 0 ${n(-(a + b))} 0 ${n(-(a + b + c))} ${n(-d)} a ${n(r)} ${n(r)} 0 0 1 ${n(-arco)} ${n(-arco)} c ${n(-d)} ${n(-c)} ${n(-d)} ${n(-(b + c))} ${n(-d)} ${n(-(a + b + c))}`;
  const superiorEsquerdo = `c 0 ${n(-a)} 0 ${n(-(a + b))} ${n(d)} ${n(-(a + b + c))} a ${n(r)} ${n(r)} 0 0 1 ${n(arco)} ${n(-arco)} c ${n(c)} ${n(-d)} ${n(b + c)} ${n(-d)} ${n(a + b + c)} ${n(-d)}`;

  return [
    `M ${n(p)} 0`,
    `L ${n(largura - p)} 0`,
    superiorDireito,
    `L ${n(largura)} ${n(altura - p)}`,
    inferiorDireito,
    `L ${n(p)} ${n(altura)}`,
    inferiorEsquerdo,
    `L 0 ${n(p)}`,
    superiorEsquerdo,
    "Z",
  ].join(" ");
}
