// Origem: lyric-overlay-plus 346c2e17:src/lib/squircle.test.ts
import { describe, expect, test } from "bun:test";

import { squirclePath } from "./squircle";

/**
 * O canto contínuo não se prova "olhando se ficou bonito": o defeito que o dono
 * relatou (janela quadrada ao lado da nativa) é justamente uma curva que parece
 * certa no número e errada no olho. O que estes testes fixam é a PROPRIEDADE que
 * separa o `.continuous` do `border-radius`: a curva sai da reta bem mais longe
 * do vértice do que o raio sozinho mandaria.
 */
describe("squirclePath", () => {
  const RAIO = 18;

  test("a curva começa mais longe do vértice que o raio — é isso que amacia o canto", () => {
    const d = squirclePath(600, 600, RAIO);
    // `M <p> 0`: onde a aresta de cima termina e o canto começa.
    const p = Number(/^M ([\d.]+) 0/.exec(d)?.[1]);
    expect(p).toBeGreaterThan(RAIO);
    // Um arco de círculo sairia da reta exatamente em `raio`; o canto contínuo
    // sai em (1 + amaciamento) · raio. Mais que o dobro seria outra forma.
    expect(p).toBeLessThanOrEqual(2 * RAIO);
  });

  test("fecha o caminho e usa os quatro cantos", () => {
    const d = squirclePath(600, 600, RAIO);
    expect(d.endsWith("Z")).toBe(true);
    // Um arco por canto.
    expect(d.match(/ a /g)).toHaveLength(4);
    // Dois Béziers por canto, entrada e saída.
    expect(d.match(/ c /g)).toHaveLength(8);
  });

  test("não gera NaN em nenhuma medida", () => {
    for (const [largura, altura] of [
      [600, 600],
      [380, 54],
      [820, 560],
      [420, 56],
    ]) {
      expect(squirclePath(largura, altura, RAIO)).not.toContain("NaN");
    }
  });

  test("uma janela mais estreita que o raio não desenha caminho cruzado", () => {
    // O dock tem 54 de altura; sem o guarda, `p` passaria de metade do lado e o
    // caminho se dobraria sobre si mesmo.
    const d = squirclePath(420, 20, RAIO);
    const p = Number(/^M ([\d.]+) 0/.exec(d)?.[1]);
    expect(p).toBeLessThanOrEqual(10);
    expect(d).not.toContain("NaN");
  });

  test("acompanha o tamanho da janela nas arestas, não nos cantos", () => {
    const estreita = squirclePath(400, 600, RAIO);
    const larga = squirclePath(800, 600, RAIO);
    // O canto é o MESMO nos dois; só a reta do meio cresce.
    const cantoEstreito = estreita.slice(estreita.indexOf("c"));
    const cantoLargo = larga.slice(larga.indexOf("c"));
    expect(cantoEstreito.slice(0, 40)).toBe(cantoLargo.slice(0, 40));
    expect(larga).toContain("L 800");
  });
});
