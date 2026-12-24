// The song Linea asked the page for: what every event and every reading makes of it. Pure: no page, no clock and no
// player here, so that each state meets each event in the tables of song.test.ts. page.js reads the player (`see`),
// keeps the state, and does what comes back in `asks`. Numbers and orders of events: docs/spikes/ytmusic/results.md.
//
//   step({ has, song }, event, see, at) -> { has, song, asks }
//   tell(song, at)                      -> the song's part of a snapshot
//
// `has` is the last song the player named with no ad over it. A song is in one phase:
//   "asked"   the player was told, and may still be on what it had
//   "on"      it is in the player, its ads included
//   "lost"    something of the page's is in its place, or nothing
//   "ended"   it came to its end \  the page may play nothing until
//   "failed"  it cannot play     /  the song is asked for again
const [UNSTARTED, ENDED, PLAYING, PAUSED, BUFFERING, CUED] = [-1, 0, 1, 2, 3, 5];
/** How long a command may take to show in the player. */
const SETTLE_MS = 600;
/** How long what is wrong has to stay wrong: a load goes through unstarted on its way. */
const STILL_MS = 200;
const TRIES = 5;
const REFUSED = "ump.spsrejectfailure";

const isOver = (song) => song.phase === "ended" || song.phase === "failed";
const isIdle = (state) => state === UNSTARTED || state === CUED;
const sounds = (see) => see.state === PLAYING || see.state === BUFFERING || Boolean(see.ad && see.ad.playing);

/** `song`, asked for from where it is, playing or not as last wanted. */
const askFor = (song, has, at) => [
  { ...song, phase: "asked", askedAt: at, before: has, state: UNSTARTED, status: null, ad: null, wrong: null, raised: false, opposedAt: null, frame: false, drawn: null },
  [["load", { id: song.id, play: song.play, atS: song.atS }]],
];

/** Whether what is in the player is the song. An ad may go by an id of its own: it is of the song it came over, and
 *  so is the next one with nothing in between; but a new one while the page opens a list is of that list. */
const isOwn = (song, see, has) => see.id === song.id || (see.ad !== null && (see.opening ? song.ad?.id === see.id : song.ad !== null || has === song.id));

/** Whether the player got to the last ask. The same song once more shows only by its first event, which is never -1:
 *  the run before says that too, as it goes. */
const hasLanded = (song, event, at) =>
  song.before !== song.id || event.state === (song.play ? BUFFERING : CUED) || at - song.askedAt >= SETTLE_MS;

/** The ad over the song. One that never played was not paused by anyone, and each ad is a new one. */
const adOver = (song, see) => {
  if (!see.ad) return null;
  const same = song.ad && song.ad.id === see.id && see.ad.timeS >= song.ad.timeS;
  return { id: see.id, timeS: see.ad.timeS, played: see.ad.playing || Boolean(same && song.ad.played) };
};

/** The state to tell. The player's own says nothing of an ad: -1 all through one before the song, 1 after it. */
const stateOf = (song, see) => {
  if (!see.ad) return see.state;
  if (see.ad.playing) return PLAYING;
  return !song.play || (song.ad.played && see.ad.ready) ? PAUSED : UNSTARTED;
};

/** What is wrong, and since when. Nothing is while the page opens a list: Linea is about to load it. */
const doubt = (song, why, see, at) => ({ ...song, wrong: !why || see.opening ? null : song.wrong && song.wrong.why === why ? song.wrong : { why, since: at } });

/** One look at the player while the song is wanted there. */
const look = (was, event, see, has, at) => {
  const own = isOwn(was, see, has);
  if (!own || (was.phase === "asked" && !hasLanded(was, event, at))) {
    // On its way the player may still name what it had; anything else there is the page's.
    const lost = !own && (was.phase !== "asked" || has !== was.before || at - was.askedAt >= SETTLE_MS);
    const away = { ...was, phase: lost ? "lost" : "asked", state: UNSTARTED, ad: null, opposedAt: null, frame: false, drawn: null };
    return [doubt(away, own ? null : see.id ? "replaced" : was.play ? "stopped" : null, see, at), lost && sounds(see) ? [["stop"]] : []];
  }
  let song = { ...was, phase: "on", ad: adOver(was, see), raised: was.raised || event.error === true };
  song.state = stateOf(song, see);
  if (see.id === song.id) {
    const { title, author, rate } = see;
    Object.assign(song, { title: title ?? song.title, author: author ?? song.author, durationS: see.durationS || song.durationS, rate });
  }
  if (see.about === song.id) song.clip = see.clip;

  const broken = !see.ad && (see.code !== null || song.raised) && isIdle(see.state);
  if (broken && see.code !== REFUSED && see.status !== null && see.status !== "OK") {
    return [{ ...song, phase: "failed", state: UNSTARTED, status: see.status, failures: song.failures + 1, wrong: null, frame: false }, [["stop"]]];
  }
  if (!see.ad && see.state === ENDED) {
    return [{ ...song, phase: "ended", ends: song.ends + 1, atS: song.durationS ?? song.atS, wrong: null, frame: false }, [["stop"]]];
  }

  // The player reads 0 on its way to where the song starts, and before an ad.
  if (see.timeS > 0 || (!see.ad && (see.state === PLAYING || see.state === PAUSED))) {
    if (!see.ad && see.state === PLAYING && see.timeS > song.atS) song.tries = 0;
    song.atS = see.timeS;
  }
  // Paused or played in the player itself, or by the system's keys: once it lasts, it is what the person wants.
  const opposed = song.state === PLAYING ? !song.play : song.state === PAUSED && song.play;
  song.opposedAt = opposed ? (song.opposedAt ?? at) : null;
  if (opposed && at - song.opposedAt >= SETTLE_MS) Object.assign(song, { play: !song.play, opposedAt: null });
  // The first new frame: the video has drawn some since the song was first seen playing.
  if (awaitsFrame(song) && see.frames !== null) {
    if (song.drawn === null || see.frames < song.drawn) song.drawn = see.frames; // a new stream counts from 0
    else if (see.frames > song.drawn) song.frame = true;
  }
  const stopped = song.play && (see.ad ? song.state === UNSTARTED && see.ad.ready : isIdle(see.state));
  return [doubt(song, broken ? "refused" : stopped ? "stopped" : null, see, at), []];
};

/** Whether the song plays with its first new frame still to come. */
const awaitsFrame = (song) => song !== null && song.phase === "on" && song.state === PLAYING && !song.ad && !song.frame && song.clip !== false;

/** Why the song has to be asked for again now. */
const due = (song, at) => (song.wrong && at - song.askedAt >= SETTLE_MS && at - song.wrong.since >= STILL_MS ? song.wrong.why : null);

/** Linea's own commands, on the song as the player has it. All that loads or plays is here, and nowhere else. */
const COMMANDS = {
  load: (_, { id, play, atS, loadId }, has, at) =>
    askFor({ id, loadId, play, atS, ends: 0, failures: 0, tries: 0, title: null, author: null, durationS: null, clip: null, rate: 1 }, has, at),
  again: (song, { loadId }, has, at) => (song.loadId === loadId && due(song, at) ? askFor({ ...song, tries: song.tries + 1 }, has, at) : [song, []]),
  play: (song, _, has, at) => {
    const wanted = { ...song, play: true, tries: 0, opposedAt: null, wrong: null };
    if (song.phase !== "on") return askFor({ ...wanted, atS: song.phase === "ended" ? 0 : song.atS }, has, at);
    return [{ ...wanted, askedAt: at, ad: song.ad && { ...song.ad, played: false } }, [["play"]]];
  },
  pause: (song, _, has, at) => {
    const wanted = { ...song, play: false, opposedAt: null };
    if (isOver(song)) return [wanted, []];
    return song.phase === "on" ? [{ ...wanted, wrong: null }, [["pause"]]] : askFor(wanted, has, at);
  },
  seek: (song, { atS }, has, at) => {
    if (song.ad) return [song, []]; // an ad is never skipped
    if (song.phase === "failed") return [{ ...song, atS }, []]; // only a play, or a load, tries it again
    return song.phase === "on" ? [{ ...song, atS }, [["seek", atS]]] : askFor({ ...song, atS }, has, at);
  },
  stop: () => [null, [["stop"]]],
};

/**
 * `event` is a command (`{ load: {…} }`, `{ play: {} }`…), the player's own word (`{ state }`, `{ error: true }`) or a
 * reading (`{}`). `see` is what the player shows: `{ id, state, timeS, durationS, rate, title, author, code, status,
 * about, clip, frames, ad: null | { playing, ready, timeS }, opening }`.
 */
const step = (was, event, see, at) => {
  const has = see.ad || !see.id ? was.has : see.id;
  let [song, asks] = !was.song || isOver(was.song) ? [was.song, sounds(see) ? [["stop"]] : []] : look(was.song, event, see, has, at);
  const [name] = Object.keys(event);
  if (!(name in COMMANDS) || !(song || name === "load")) return { has, song, asks };
  const [next, own] = COMMANDS[name](song, event[name], has, at);
  return { has, song: next, asks: own.length > 0 ? own : asks };
};

const tell = (song, at) => {
  if (!song) return { song: null, again: null, gaveUp: null };
  const { loadId, id, state, atS, durationS, rate, ends, failures, status, title, author, clip, frame } = song;
  const why = due(song, at);
  return {
    song: { loadId, videoId: id, state, ad: song.ad !== null, timeS: atS, durationS, rate, ends, failures, status, title, author, clip, frame },
    again: song.tries < TRIES ? why : null,
    gaveUp: song.tries >= TRIES ? why : null,
  };
};
