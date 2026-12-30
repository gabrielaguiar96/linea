//! What the account thinks of the song that plays (`linea_core::player::Rating`): the player says when it lacks it and what
//! the person pressed, and the page asks YouTube Music with its session.
use std::time::Duration;

use linea_core::player::{PlayerState, Rating, RatingButton, RatingRequest, YouTubePlayer, LEAVES_AFTER_MS};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::pairs::{ASKS, ONE_ANSWER};
use super::Engine;
use crate::app_state::AppContext;

/// How long after the press a change is given up: the page itself gives up on its request after 10 s.
const CHANGES_WITHIN: Duration = Duration::from_secs(15);

/// At every tick of a page with an account; without one nothing is asked, and no song has a rating.
pub fn keep(app: &AppHandle, engine: &Engine) {
    let Some(request) = app.state::<AppContext>().player.take_rating_request() else { return };
    let (app, engine) = (app.clone(), engine.clone());
    tauri::async_runtime::spawn(async move {
        let player = app.state::<AppContext>().player.clone();
        let answer = read(&engine, &player, &request).await;
        if answer.is_err() && player.waits_for_rating(request.id) {
            tracing::warn!("the song's rating did not come");
        }
        player.rating(request.id, answer);
    });
}

async fn read(engine: &Engine, player: &YouTubePlayer, request: &RatingRequest) -> Result<Option<Rating>, ()> {
    let call = format!("rating({})", Value::from(request.video_id.as_str()));
    let _turn = engine.describes.lock().await;
    for _ in 0..ASKS {
        if !player.waits_for_rating(request.id) {
            return Err(());
        }
        let Some(one) = engine.answered(&call, ONE_ANSWER).await else { continue };
        // To nobody YouTube Music says of every song that it has none: the session is over, and the page does not know it yet.
        if one["signedIn"] != true {
            if player.waits_for_rating(request.id) {
                player.forget_ratings();
            }
            return Err(());
        }
        return said_of(&one["answer"], &request.video_id);
    }
    Err(())
}

/// The rating in the page's `answer`; `Ok(None)`: YouTube Music takes none of this video. An answer of another video is
/// none: a new document counts its asks from the start, and may take one of this for its own.
fn said_of(answer: &Value, video_id: &str) -> Result<Option<Rating>, ()> {
    if answer["videoId"] != video_id {
        return Err(());
    }
    serde_json::from_value(answer["rating"].clone()).map_err(|_| ())
}

/// The person pressed `button` with `video_id` in front of them. It is shown at once, and here is what came of it: the
/// error is a code, `unknown` or `failed` (`player_rate`). One request, never made again by itself. What plays and was disliked
/// has its time to leave from the press on, whatever YouTube Music takes to answer.
pub async fn change(context: &AppContext, video_id: &str, button: RatingButton) -> Result<PlayerState, &'static str> {
    let player = &context.player;
    let change = player.press_rating(video_id, button).ok_or("unknown")?;
    if player.leaves(&change) {
        let (player, change) = (player.clone(), change.clone());
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(LEAVES_AFTER_MS)).await;
            player.leave_song(&change);
        });
    }
    let makes = async {
        let engine = context.engine.as_ref()?;
        let _turn = engine.rates.lock().await;
        // Another press took its place as it waited for its turn: that one says all there is to say.
        if !player.wants_rating(&change) {
            return None;
        }
        engine.up(true).await.ok().filter(|signed_in| *signed_in)?; // it may have slept
        let call = format!("rate({}, {})", Value::from(video_id), serde_json::to_value(change.rating).ok()?);
        engine.answer(&call).await
    };
    let answer = tokio::time::timeout(CHANGES_WITHIN, makes).await.ok().flatten();
    let made = answer.is_some_and(|answer| said_of(&answer, video_id) == Ok(Some(change.rating)));
    if player.rating_changed(&change, made) {
        tracing::warn!("a song's rating did not change");
        return Err("failed");
    }
    Ok(player.state())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rating_is_of_the_video_it_was_asked_of() {
        for (word, rating) in [("none", Rating::None), ("liked", Rating::Liked), ("disliked", Rating::Disliked)] {
            assert_eq!(said_of(&json!({ "videoId": "a", "rating": word }), "a"), Ok(Some(rating)));
        }
        assert_eq!(said_of(&json!({ "videoId": "a", "rating": null }), "a"), Ok(None), "it takes none");
        for odd in [json!({ "videoId": "b", "rating": "liked" }), json!({ "videoId": "a", "rating": "LIKE" }), json!({ "rating": "liked" }), json!(null), json!({ "contents": {} })] {
            assert_eq!(said_of(&odd, "a"), Err(()), "{odd}");
        }
    }
}
