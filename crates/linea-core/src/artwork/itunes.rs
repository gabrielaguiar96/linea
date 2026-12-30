// Origem: lyric-overlay-plus 346c2e17:src-tauri/src/artwork/album_resolver.rs (funções puras, verbatim);
// a ida à rede virou o `ItunesArtwork` com URL base, para ser testada contra um servidor local.
//! iTunes Search: the cover of a song by artist and title. A title with a video label
//! ("(Official Video)") is searched without it; a result by another artist is discarded.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;

use super::ArtworkProvider;
use crate::lyrics::ProviderError;
use crate::track_normalization::is_upload_label;

pub const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
const ITUNES_TIMEOUT: Duration = Duration::from_secs(8);
/// The old resolver used `limit=5`; changing it changes which results the pick sees.
const ITUNES_RESULT_LIMIT: &str = "5";

/// Um resultado da busca, já reduzido aos três campos que decidem a escolha.
/// Público para o teste da função pura montar casos sem tocar na rede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItunesCandidate {
    pub artwork_url_100: String,
    pub track_name: String,
    pub artist_name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ItunesSearchResponse {
    #[serde(default)]
    results: Vec<ItunesSearchResult>,
}

#[derive(Debug, Clone, Deserialize)]
struct ItunesSearchResult {
    #[serde(default, rename = "artworkUrl100")]
    artwork_url100: Option<String>,
    #[serde(default, rename = "trackName")]
    track_name: Option<String>,
    #[serde(default, rename = "artistName")]
    artist_name: Option<String>,
}

/// `AlbumArtResolver.normalize` (:220-226): apara, minúsculas e remove ponto e
/// as duas aspas simples. NÃO colapsa espaços — `track_normalization::
/// normalize_for_match` faz isso e daria outro casamento; a paridade aqui é com
/// o Swift, não com o normalizador do MusicBrainz.
fn normalize(value: &str) -> String {
    // Uma varredura só: o clippy reprova `replace` encadeado, e três passadas
    // sobre a mesma string não compram nada.
    value
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '.' | '\'' | '\u{2019}'))
        .collect()
}

/// Chave de identidade do cache: título e artista normalizados.
///
/// NÃO é o `AlbumArtResolver.artIdentity` (:88-95), e a diferença é deliberada:
/// lá a chave prefere `id:<trackId>` porque serve para casar a resposta com a
/// faixa que está NA TELA; aqui ela só evita repetir a busca, e cada upload da
/// mesma música tem outro videoId — chavear por id gastaria uma requisição por
/// upload. Título vazio não gera chave — não há o que buscar.
pub fn identity_key(title: &str, artist: &str) -> Option<String> {
    let title = normalize(title);
    if title.is_empty() {
        return None;
    }
    Some(format!("{title}|{}", normalize(artist)))
}

/// O título sem o bloco final `(…)`/`[…]` quando ele é rótulo do vídeo (`is_upload_label`, a mesma regra da letra).
/// Nomes legítimos com essas palavras no meio ficam intactos.
pub fn stripped_video_suffix(title: &str) -> String {
    let title = title.trim();
    let label = title.strip_suffix([')', ']']).and_then(|open| {
        let at = open.rfind(['(', '[', ')', ']'])?;
        (open[at..].starts_with(['(', '[']) && is_upload_label(&open[at + 1..])).then_some(at)
    });
    // Um título que é só o rótulo é o nome da música.
    label.map(|at| title[..at].trim()).filter(|head| !head.is_empty()).unwrap_or(title).to_string()
}

/// Índice logo após o `bb` quando `bytes[at]` inicia `/\d+x\d+bb`; senão `None`.
fn size_token_end(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes.get(at) != Some(&b'/') {
        return None;
    }
    let mut index = at + 1;
    let width_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == width_start || bytes.get(index) != Some(&b'x') {
        return None;
    }
    index += 1;
    let height_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == height_start
        || bytes.get(index) != Some(&b'b')
        || bytes.get(index + 1) != Some(&b'b')
    {
        return None;
    }
    Some(index + 2)
}

/// Substitui TODOS os tokens de tamanho por `1200x1200`, como o
/// `stringByReplacingMatches` do Swift. `require_dot` escolhe entre os dois
/// padrões dele: o primeiro engole o sufixo `[^./]*` até um ponto
/// (`/100x100bb-60.jpg` → `/1200x1200bb.jpg`), o segundo é o token nu.
/// `None` quando nada mudou — é o `next != s` que decide qual padrão vale.
fn replace_size_tokens(url: &str, require_dot: bool) -> Option<String> {
    let bytes = url.as_bytes();
    let mut out = String::with_capacity(url.len());
    let mut copied = 0usize;
    let mut index = 0usize;
    let mut changed = false;
    while index < bytes.len() {
        if let Some(after_bb) = size_token_end(bytes, index) {
            let end = if require_dot {
                let mut scan = after_bb;
                while scan < bytes.len() && bytes[scan] != b'.' && bytes[scan] != b'/' {
                    scan += 1;
                }
                if bytes.get(scan) == Some(&b'.') {
                    Some(scan + 1)
                } else {
                    None
                }
            } else {
                Some(after_bb)
            };
            if let Some(end) = end {
                out.push_str(&url[copied..index]);
                out.push_str(if require_dot {
                    "/1200x1200bb."
                } else {
                    "/1200x1200bb"
                });
                copied = end;
                index = end;
                changed = true;
                continue;
            }
        }
        index += 1;
    }
    if !changed {
        return None;
    }
    out.push_str(&url[copied..]);
    Some(out)
}

/// `AlbumArtResolver.itunesHighResURL` (:112-131): a miniatura de 100 px que a
/// API devolve vira a arte de 1200 px.
///
/// Diferença deliberada do Swift: ele aceita qualquer coisa que `URL(string:)`
/// engula; aqui o valor vai para o DISCO e depois para `artwork_data_url`, que
/// só sabe buscar http(s) — uma string relativa gravada seria capa em branco.
pub fn itunes_high_res_url(artwork_url_100: &str) -> Option<String> {
    let upgraded = replace_size_tokens(artwork_url_100, true)
        .or_else(|| replace_size_tokens(artwork_url_100, false))
        .unwrap_or_else(|| artwork_url_100.to_string());
    let upgraded = upgraded.trim();
    if upgraded.starts_with("http://") || upgraded.starts_with("https://") {
        Some(upgraded.to_string())
    } else {
        None
    }
}

/// O `term` da busca (`resolveITunesCover`, :177-180): artista primeiro, título
/// depois, e o título SEM o sufixo de vídeo — bug do dono 2026-08-24, "… (Official
/// Music Video)" devolve 0 resultados. `None` quando não sobra título.
pub fn itunes_search_term(title: &str, artist: &str) -> Option<String> {
    let title = stripped_video_suffix(title);
    if title.is_empty() {
        return None;
    }
    let artist = artist.trim();
    let mut parts: Vec<&str> = Vec::new();
    if !artist.is_empty() {
        parts.push(artist);
    }
    parts.push(title.as_str());
    Some(parts.join(" "))
}

/// `AlbumArtResolver.pickBestItunesResult` (:133-171). Pesos EXATOS do Swift:
/// título igual 100, título contido 40; artista igual 50, artista contido 20.
///
/// O descarte por artista é o coração da regra (bug do dono 2026-08-24,
/// "artwork errado"): com artista conhecido, um resultado de título igual mas de
/// OUTRO artista (cover, instrumental, tema de anime) é jogado fora — melhor
/// nenhuma capa do que a capa de outra gravação.
///
/// Campo vazio nunca casa: em Swift `"abc".contains("")` é falso e em Rust é
/// verdadeiro, então um `trackName`/`artistName` ausente pontuaria aqui e seria
/// descartado lá. As guardas de vazio restauram a paridade.
pub fn pick_best_itunes_result(
    results: &[ItunesCandidate],
    title: &str,
    artist: &str,
) -> Option<String> {
    let want_title = normalize(title);
    let want_artist = normalize(artist);
    if want_title.is_empty() {
        return None;
    }

    let mut best: Option<(i32, String)> = None;
    for result in results {
        let Some(high_res) = itunes_high_res_url(&result.artwork_url_100) else {
            continue;
        };
        let candidate_title = normalize(&result.track_name);
        let candidate_artist = normalize(&result.artist_name);
        if candidate_title.is_empty() {
            continue;
        }

        let mut score = 0i32;
        if candidate_title == want_title {
            score += 100;
        } else if candidate_title.contains(&want_title) || want_title.contains(&candidate_title) {
            score += 40;
        } else {
            continue;
        }

        if !want_artist.is_empty() {
            let mut artist_matched = false;
            if candidate_artist == want_artist {
                score += 50;
                artist_matched = true;
            } else if !candidate_artist.is_empty()
                && (candidate_artist.contains(&want_artist)
                    || want_artist.contains(&candidate_artist))
            {
                score += 20;
                artist_matched = true;
            }
            if !artist_matched {
                continue;
            }
        }

        if best.as_ref().map(|(top, _)| score > *top).unwrap_or(true) {
            best = Some((score, high_res));
        }
    }
    best.map(|(_, url)| url)
}

fn candidates_from_payload(payload: ItunesSearchResponse) -> Vec<ItunesCandidate> {
    payload
        .results
        .into_iter()
        .filter_map(|result| {
            Some(ItunesCandidate {
                artwork_url_100: result.artwork_url100?,
                track_name: result.track_name.unwrap_or_default(),
                artist_name: result.artist_name.unwrap_or_default(),
            })
        })
        .collect()
}

/// Made at the first search: the catalog itself is made while the app opens.
fn itunes_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| crate::http::client_builder().user_agent("Linea/0.1.0").timeout(ITUNES_TIMEOUT).build().expect("the iTunes client builds"))
}

/// The iTunes catalog at `base_url` (production by default). Definitive answers (a cover, or no
/// match) are kept for the process; a failed lookup is not, so it can be tried again.
pub struct ItunesArtwork {
    base_url: String,
    known: Mutex<HashMap<String, Option<String>>>,
}

impl ItunesArtwork {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self { base_url: base_url.into(), known: Mutex::default() }
    }
}

impl Default for ItunesArtwork {
    fn default() -> Self {
        Self::with_base_url(ITUNES_SEARCH_URL)
    }
}

#[async_trait]
impl ArtworkProvider for ItunesArtwork {
    async fn cover(&self, title: &str, artist: &str) -> Result<Option<String>, ProviderError> {
        // The song a source reports, read out of a video's title and channel when it is one.
        let (title, artist) = super::cover_identity(title, artist);
        let (title, artist) = (title.as_str(), artist.as_str());
        let Some(key) = identity_key(title, artist) else { return Ok(None) };
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned();
        if let Some(known) = known {
            return Ok(known);
        }
        let Some(term) = itunes_search_term(title, artist) else { return Ok(None) };
        let response = itunes_client()
            .get(&self.base_url)
            .query(&[("term", term.as_str()), ("entity", "song"), ("limit", ITUNES_RESULT_LIMIT)])
            .send()
            .await?
            .error_for_status()?;
        let payload = crate::http::read_json::<ItunesSearchResponse>(response).await?;
        let best = pick_best_itunes_result(&candidates_from_payload(payload), title, artist.trim());
        self.known.lock().unwrap_or_else(|e| e.into_inner()).insert(key, best.clone());
        Ok(best)
    }
}
