// Origem: lyric-overlay-plus 346c2e17:src-tauri/src/artwork/album_resolver.rs (mod tests)
use super::itunes::*;
#[allow(unused_imports)]
use super::*;

mod ported {
    use super::*;

    fn candidate(artwork: &str, track: &str, artist: &str) -> ItunesCandidate {
        ItunesCandidate {
            artwork_url_100: artwork.to_string(),
            track_name: track.to_string(),
            artist_name: artist.to_string(),
        }
    }

    #[test]
    fn stripped_video_suffix_removes_only_a_trailing_video_label() {
        // Cauda de rótulo de vídeo: sai.
        assert_eq!(
            stripped_video_suffix("Smooth Operator (Official Music Video)"),
            "Smooth Operator"
        );
        assert_eq!(
            stripped_video_suffix("Levitating [Official Audio]"),
            "Levitating"
        );
        assert_eq!(
            stripped_video_suffix("Bad Habits (Lyric Video)"),
            "Bad Habits"
        );
        assert_eq!(
            stripped_video_suffix("Bad Habits (Lyric-Video)"),
            "Bad Habits"
        );
        assert_eq!(
            stripped_video_suffix("Bad Habits (LyricVideo)"),
            "Bad Habits"
        );
        assert_eq!(stripped_video_suffix("Nome (Visualizer)"), "Nome");
        assert_eq!(stripped_video_suffix("Nome (Official Video HD)"), "Nome");
        assert_eq!(stripped_video_suffix("Nome (Clipe Oficial)"), "Nome");
        // Another recording, with another cover: "official" does not make it a label.
        assert_eq!(stripped_video_suffix("Nome (Official Remix)"), "Nome (Official Remix)");
        // Só o ÚLTIMO bloco sai; o legítimo antes dele fica.
        assert_eq!(
            stripped_video_suffix("Song (Official) [Audio]"),
            "Song (Official)"
        );
        assert_eq!(
            stripped_video_suffix("Musica (feat. Alguem) [Official Music Video]"),
            "Musica (feat. Alguem)"
        );
        // Cauda que não é rótulo de vídeo: fica inteira.
        assert_eq!(
            stripped_video_suffix("Smooth Operator (Single Version)"),
            "Smooth Operator (Single Version)"
        );
        // Rótulo no MEIO, não no fim: intacto (o `$` do regex).
        assert_eq!(
            stripped_video_suffix("La Fama (Official Video) - Rosalia"),
            "La Fama (Official Video) - Rosalia"
        );
        // Palavra solta não é bloco; "Studio" não contém "audio".
        assert_eq!(
            stripped_video_suffix("Audio Slave - Like a Stone"),
            "Audio Slave - Like a Stone"
        );
        assert_eq!(stripped_video_suffix("Studio Session"), "Studio Session");
        // Bloco sem fechar não casa.
        assert_eq!(stripped_video_suffix("Cancao (Audio"), "Cancao (Audio");
        // Abridor desemparelhado: só o bloco que fecha sai.
        assert_eq!(stripped_video_suffix("A (foo (Official Video)"), "A (foo");
        assert_eq!(stripped_video_suffix("A (Official foo (bar)"), "A (Official foo (bar)");
        // Um fechador antes do abridor corta a varredura — sem casamento.
        assert_eq!(
            stripped_video_suffix("Song (Official Video) extra]"),
            "Song (Official Video) extra]"
        );
        // Cortar deixaria vazio → devolve o título inteiro.
        assert_eq!(
            stripped_video_suffix("(Official Music Video)"),
            "(Official Music Video)"
        );
        // Apara antes de decidir.
        assert_eq!(
            stripped_video_suffix("  Espacos   (Official Video)  "),
            "Espacos"
        );
        assert_eq!(stripped_video_suffix(""), "");
    }

    #[test]
    fn itunes_high_res_url_upgrades_the_100px_thumb_to_1200() {
        assert_eq!(
            itunes_high_res_url(
                "https://is1-ssl.mzstatic.com/image/thumb/Music115/v4/78/15/70/abc/source/100x100bb.jpg"
            )
            .as_deref(),
            Some(
                "https://is1-ssl.mzstatic.com/image/thumb/Music115/v4/78/15/70/abc/source/1200x1200bb.jpg"
            )
        );
        // Sufixo de qualidade some junto com o token (padrão 1 engole `-60`).
        assert_eq!(
            itunes_high_res_url(
                "https://is1-ssl.mzstatic.com/image/thumb/a/source/100x100bb-60.jpg"
            )
            .as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/a/source/1200x1200bb.jpg")
        );
        // Sem ponto depois do token: cai no padrão 2.
        assert_eq!(
            itunes_high_res_url("https://is1-ssl.mzstatic.com/image/thumb/a/source/100x100bb")
                .as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/a/source/1200x1200bb")
        );
        // Qualquer tamanho de origem, e a extensão é preservada.
        assert_eq!(
            itunes_high_res_url("https://is1-ssl.mzstatic.com/image/thumb/a/60x60bb.png")
                .as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200bb.png")
        );
        // Sem token: a URL passa inteira.
        assert_eq!(
            itunes_high_res_url("https://exemplo.com/sem-token.jpg").as_deref(),
            Some("https://exemplo.com/sem-token.jpg")
        );
        // Quase-token não conta.
        assert_eq!(
            itunes_high_res_url("https://exemplo.com/100x100b.jpg").as_deref(),
            Some("https://exemplo.com/100x100b.jpg")
        );
        // O valor vai para o disco: só http(s) sai daqui.
        assert_eq!(itunes_high_res_url("/relativa/100x100bb.jpg"), None);
        assert_eq!(itunes_high_res_url(""), None);
    }

    #[test]
    fn itunes_search_term_puts_the_artist_first_and_cleans_the_title() {
        assert_eq!(
            itunes_search_term("Smooth Operator", "Sade").as_deref(),
            Some("Sade Smooth Operator")
        );
        assert_eq!(
            itunes_search_term("Smooth Operator (Official Music Video)", "  Sade  ").as_deref(),
            Some("Sade Smooth Operator")
        );
        // Sem artista, só o título.
        assert_eq!(
            itunes_search_term("Smooth Operator", "").as_deref(),
            Some("Smooth Operator")
        );
        // Sem título não há busca.
        assert_eq!(itunes_search_term("   ", "Sade"), None);
    }

    #[test]
    fn pick_best_itunes_result_prefers_the_exact_title_and_artist() {
        let results = vec![
            candidate(
                "https://is1-ssl.mzstatic.com/image/thumb/B/source/100x100bb.jpg",
                "Smooth Operator (Single Version)",
                "Sade",
            ),
            candidate(
                "https://is1-ssl.mzstatic.com/image/thumb/A/source/100x100bb.jpg",
                "Smooth Operator",
                "Sade",
            ),
        ];
        // 100 (título igual) + 50 (artista igual) = 150 vence 40 + 50 = 90.
        assert_eq!(
            pick_best_itunes_result(&results, "Smooth Operator", "Sade").as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/A/source/1200x1200bb.jpg")
        );
    }

    #[test]
    fn pick_best_itunes_result_prefers_the_exact_artist_over_a_contained_one() {
        // Mesmos 100 de título nos dois: só o peso do artista decide, e o
        // primeiro da lista é o mais fraco (o empate manteria H).
        let results = vec![
            candidate(
                "https://is1-ssl.mzstatic.com/image/thumb/H/source/100x100bb.jpg",
                "Smooth Operator",
                "Sade Adu",
            ),
            candidate(
                "https://is1-ssl.mzstatic.com/image/thumb/I/source/100x100bb.jpg",
                "Smooth Operator",
                "Sade",
            ),
        ];
        // 100 + 50 = 150 vence 100 + 20 = 120.
        assert_eq!(
            pick_best_itunes_result(&results, "Smooth Operator", "Sade").as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/I/source/1200x1200bb.jpg")
        );
    }

    #[test]
    fn pick_best_itunes_result_discards_a_foreign_artist() {
        // Bug do dono 2026-08-24: título igual, artista sem relação → descarta.
        let results = vec![candidate(
            "https://is1-ssl.mzstatic.com/image/thumb/C/source/100x100bb.jpg",
            "Smooth Operator",
            "Karaoke Universe",
        )];
        assert_eq!(
            pick_best_itunes_result(&results, "Smooth Operator", "Sade"),
            None
        );
        // Sem artista conhecido a guarda não roda e o título basta.
        assert_eq!(
            pick_best_itunes_result(&results, "Smooth Operator", "").as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/C/source/1200x1200bb.jpg")
        );
    }

    #[test]
    fn pick_best_itunes_result_rejects_titles_that_do_not_relate() {
        let results = vec![candidate(
            "https://is1-ssl.mzstatic.com/image/thumb/D/source/100x100bb.jpg",
            "Your Love Is King",
            "Sade",
        )];
        assert_eq!(
            pick_best_itunes_result(&results, "Smooth Operator", "Sade"),
            None
        );
        // Sem título procurado não há escolha possível.
        assert_eq!(pick_best_itunes_result(&results, "   ", "Sade"), None);
    }

    #[test]
    fn pick_best_itunes_result_never_scores_an_empty_field() {
        // Em Rust `contains("")` é verdadeiro: sem as guardas, estes dois
        // pontuariam aqui e seriam descartados no Swift.
        let sem_titulo = vec![candidate(
            "https://is1-ssl.mzstatic.com/image/thumb/E/source/100x100bb.jpg",
            "",
            "Sade",
        )];
        assert_eq!(
            pick_best_itunes_result(&sem_titulo, "Smooth Operator", "Sade"),
            None
        );

        let sem_artista = vec![candidate(
            "https://is1-ssl.mzstatic.com/image/thumb/F/source/100x100bb.jpg",
            "Smooth Operator",
            "",
        )];
        assert_eq!(
            pick_best_itunes_result(&sem_artista, "Smooth Operator", "Sade"),
            None
        );
    }

    #[test]
    fn pick_best_itunes_result_normalizes_dots_and_apostrophes() {
        // `normalize` do Swift: some com ponto, aspa reta e aspa curva.
        let results = vec![candidate(
            "https://is1-ssl.mzstatic.com/image/thumb/G/source/100x100bb.jpg",
            "Dont Stop the Music",
            "Feat Alguem",
        )];
        assert_eq!(
            pick_best_itunes_result(&results, "Don’t Stop the Music", "feat. Alguem").as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/G/source/1200x1200bb.jpg")
        );
    }

    #[test]
    fn identity_key_is_stable_across_case_and_padding() {
        assert_eq!(
            identity_key("  Smooth Operator ", "Sade").as_deref(),
            Some("smooth operator|sade")
        );
        assert_eq!(
            identity_key("SMOOTH OPERATOR", "SADE").as_deref(),
            Some("smooth operator|sade")
        );
        assert_eq!(
            identity_key("Smooth Operator", "").as_deref(),
            Some("smooth operator|")
        );
        assert_eq!(identity_key("  ", "Sade"), None);
    }
}
