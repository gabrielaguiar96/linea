// The song Linea asked the page for: what every event and every reading makes of it. Pure: no page, no clock and no
// player here, so that each state meets each event in the tables of song.test.ts. page.js reads the player (`see`),
// keeps the state, and does what comes back in `asks`. Numbers and orders of events: docs/spikes/ytmusic/results.md.
//
//   step({ has, song }, event, see, at) -> { has, song, asks }
//   tell(song, at)                      -> the song's part of a snapshot
//
// `has` is the last song the player named, by itself or as what an ad comes with. A song is in one phase:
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

/** `song`, asked for from where it is, playing or not as last wanted. What the player had is kept, to be told apart. */
const askFor = (song, { has, see, at }) => [
  { ...song, phase: "asked", askedAt: at, before: has, adBefore: seen(see), state: UNSTARTED, status: null, ad: null, wrong: null, raised: false, obeyed: false, frame: false, drawn: null },
  [["load", { id: song.id, play: song.play, atS: song.atS }]],
];

const seen = (see) => see.ad && { id: see.id, timeS: see.ad.timeS };
const isSameAd = (was, see) => Boolean(was && was.id === see.id && see.ad.timeS >= was.timeS);

/**
 * Whose is what the player shows: the "song"'s, of the one "before" that the player is still to leave, or the "page"'s,
 * which started it by itself. Of an ad there may be "doubt", and then nobody cuts it: it counts as the song's.
 *
 * `about` is the song an ad comes with. As measured, it never names the ad, and names nothing from the moment the player
 * takes a new id until it has the answer for it; an ad came with it already there. By which id the player goes in an ad
 * was seen only before a song: the song's own.
 */
const whose = (song, event, see, { has, at }) => {
  const agoMs = at - song.askedAt;
  const late = song.phase === "asked" && agoMs < SETTLE_MS;
  if (see.ad) {
    // Of two ads with one id, the one that has played for longer than since the ask was there before it.
    const wasThere = isSameAd(song.adBefore, see) && see.ad.timeS * 1000 >= agoMs;
    const ofBefore = see.about !== null && see.about !== song.id && see.about === song.before;
    if (late && (ofBefore || wasThere)) return "before";
    if (see.about === song.id) return "song";
    if (see.about !== null) return ofBefore ? "doubt" : "page";
    if (see.id === song.id) return "song";
    return see.opening && !(song.ad && song.ad.id === see.id) ? "page" : "doubt";
  }
  if (see.id !== song.id) return late && has === song.before ? "before" : "page";
  // The same song once more shows only by its first event, which is never -1: the run before says that too, as it goes.
  return late && song.before === song.id && event.state !== (song.play ? BUFFERING : CUED) ? "before" : "song";
};

/** The ad over the song. One that never played was not paused by anyone, and each ad is a new one. */
const adOver = (song, see) => see.ad && { ...seen(see), played: see.ad.playing || (isSameAd(song.ad, see) && song.ad.played) };

/** The state to tell. The player's own says nothing of an ad: -1 all through one before the song, 1 after it. Its media
 *  goes on "playing" with nothing to play when the network is gone. With its media `cut` the song goes nowhere, whatever
 *  the player says: it is to come, or it waits. */
const stateOf = (song, see) => {
  if (see.cut) return song.play ? BUFFERING : PAUSED;
  if (!see.ad) return see.state;
  if (see.ad.playing) return see.ad.ready ? PLAYING : BUFFERING;
  return !song.play || (song.ad.played && see.ad.ready) ? PAUSED : UNSTARTED;
};

/** What is wrong, and since when. Nothing is while the page opens a list: Linea is about to load it. */
const amiss = (song, why, see, at) => ({ ...song, wrong: !why || see.opening ? null : song.wrong && song.wrong.why === why ? song.wrong : { why, since: at } });

/** One look at the player when the song is over: until it is asked for again the page may play nothing, but an ad after
 *  the song is the song's. */
const lookAfter = (was, event, see, now) => {
  const ad = see.ad && whose(was, event, see, now) !== "page" ? adOver(was, see) : null;
  return [{ ...was, ad }, !ad && sounds(see) ? [["stop"]] : []];
};

/** One look at the player while the song is wanted there. */
const look = (was, event, see, now) => {
  const { at } = now;
  const of = whose(was, event, see, now);
  if (of === "before" || of === "page") {
    const lost = of === "page";
    const away = { ...was, phase: lost ? "lost" : "asked", state: UNSTARTED, ad: null, opposedAt: null, frame: false, drawn: null };
    const why = see.ad ? (lost ? "replaced" : null) : see.id === was.id ? null : see.id ? "replaced" : was.play ? "stopped" : null;
    return [amiss(away, why, see, at), lost && sounds(see) ? [["stop"]] : []];
  }
  const sure = of === "song";
  // Once the song was there, what was before it is as any other: if it comes back, the page brought it.
  let song = { ...was, phase: "on", before: sure ? null : was.before, ad: adOver(was, see) };
  song.state = stateOf(song, see);
  const goes = !see.ad && !see.cut && (see.state === PLAYING || see.state === PAUSED);
  song.raised = !goes && (was.raised || (event.error === true && !see.ad)); // of an ad it says nothing of the song
  if (see.id === song.id) {
    const { title, author, rate } = see;
    Object.assign(song, { title: title ?? song.title, author: author ?? song.author, durationS: see.durationS || song.durationS, rate });
  }
  if (see.about === song.id) song.clip = see.clip;
  if (see.id === song.id && !see.ad) song.picture = see.picture ?? song.picture;

  const broken = !see.ad && (see.code !== null || song.raised) && isIdle(see.state);
  if (broken && see.code !== REFUSED && see.status !== null && see.status !== "OK") {
    return [{ ...song, phase: "failed", state: UNSTARTED, status: see.status, failures: song.failures + 1, wrong: null, frame: false }, [["stop"]]];
  }
  if (!see.ad && see.state === ENDED) {
    return [{ ...song, phase: "ended", ends: song.ends + 1, atS: song.durationS ?? song.atS, wrong: null, frame: false }, [["stop"]]];
  }

  // On its way the player reads 0, or where it was before; and before an ad 0. So does media that was cut.
  if (goes || (see.ad && !see.cut && sure && see.timeS > 0)) {
    if (see.state === PLAYING && see.timeS > song.atS) song.tries = 0;
    song.atS = see.timeS;
  }
  // Paused or played in the player itself, or by the system's keys: once it lasts, it is what the person wants. But first
  // the player has to have done as last told, and a song that comes after its ad was told nothing yet; and a paused one
  // that a list being opened starts with is played by the page.
  const obeys = song.play ? song.state === PLAYING : song.state === PAUSED || song.state === CUED;
  song.obeyed = obeys || (was.obeyed && !(was.ad && !see.ad) && !(see.opening && !song.play));
  const opposed = song.obeyed && (song.state === PLAYING ? !song.play : song.state === PAUSED && song.play);
  song.opposedAt = opposed ? (song.opposedAt ?? at) : null;
  if (opposed && at - song.opposedAt >= SETTLE_MS) Object.assign(song, { play: !song.play, opposedAt: null });
  // The first new frame: the video has drawn some since the song was first seen playing.
  if (awaitsFrame(song) && see.frames !== null) {
    if (song.drawn === null || see.frames < song.drawn) song.drawn = see.frames; // a new stream counts from 0
    else if (see.frames > song.drawn) song.frame = true;
  }
  const stopped = song.play && (see.ad ? sure && song.state === UNSTARTED && see.ad.ready : isIdle(see.state));
  const holds = !song.play && !song.obeyed && goes;
  return [amiss(song, broken ? "refused" : stopped ? "stopped" : null, see, at), holds ? [["pause"]] : []];
};

/** Whether the song plays with its first new frame still to come. */
const awaitsFrame = (song) => song !== null && song.phase === "on" && song.state === PLAYING && !song.ad && !song.frame && song.clip !== false;

/** How long an ask is given. Stopped is also what a load is on its way, for longer on a slow computer, and asking again
 *  starts it all over: each ask is given twice the time of the one before. */
const patience = ({ wrong, tries }) => SETTLE_MS * (wrong.why === "stopped" ? 2 ** Math.min(tries, 3) : 1);

/** Why the song has to be asked for again now. */
const due = (song, at) => (song.wrong && at - song.askedAt >= patience(song) && at - song.wrong.since >= STILL_MS ? song.wrong.why : null);

/** Linea's own commands, on the song as the player has it. All that loads or plays is here, and nowhere else. */
const COMMANDS = {
  load: (_, { id, play, atS, loadId }, now) =>
    askFor({ id, loadId, play, atS, ends: 0, failures: 0, tries: 0, title: null, author: null, durationS: null, clip: null, picture: null, rate: 1 }, now),
  again: (song, { loadId }, now) => (song.loadId === loadId && due(song, now.at) ? askFor({ ...song, tries: song.tries + 1 }, now) : [song, []]),
  /** What it had is gone, and nobody's fault (output.rs): the same song from where it was. One on its way comes by itself. */
  renew: (song, _, now) => (song.phase === "on" ? askFor(song, now) : [song, []]),
  play: (song, _, now) => {
    const wanted = { ...song, play: true, tries: 0, obeyed: false };
    if (song.phase !== "on") return askFor({ ...wanted, atS: song.phase === "ended" ? 0 : song.atS }, now);
    return [{ ...wanted, askedAt: now.at, ad: song.ad && { ...song.ad, played: false } }, [["play"]]];
  },
  pause: (song, _, now) => {
    const wanted = { ...song, play: false, obeyed: false };
    if (isOver(song)) return [wanted, song.ad ? [["pause"]] : []];
    return song.phase === "on" ? [wanted, [["pause"]]] : askFor(wanted, now);
  },
  seek: (song, { atS }, now) => {
    if (song.ad) return [song, []]; // an ad is never skipped
    if (song.phase === "failed") return [{ ...song, atS }, []]; // only a play, or a load, tries it again
    // The player's own seek plays a song that only waits there: it is put to wait at the new place.
    const waits = !song.play && isIdle(song.state);
    return song.phase === "on" && !waits ? [{ ...song, atS }, [["seek", atS]]] : askFor({ ...song, atS }, now);
  },
  stop: () => [null, [["stop"]]],
};

/**
 * `event` is a command (`{ load: {…} }`, `{ play: {} }`…), the player's own word (`{ state }`, `{ error: true }`) or a
 * reading (`{}`). `see` is what the player shows: `{ id, state, timeS, durationS, rate, title, author, code, status,
 * about, clip, picture, frames, cut, ad: null | { playing, ready, timeS }, opening }`. `cut`: its media ended in an error of its own.
 */
const step = (was, event, see, at) => {
  const has = (see.ad ? see.about : see.id) || was.has;
  const now = { has, see, at };
  let [song, asks] = !was.song ? [null, sounds(see) ? [["stop"]] : []] : (isOver(was.song) ? lookAfter : look)(was.song, event, see, now);
  const [name] = Object.keys(event);
  if (!(name in COMMANDS) || !(song || name === "load")) return { has, song, asks };
  const [next, own] = COMMANDS[name](song, event[name], now);
  return { has, song: next, asks: own.length > 0 ? own : asks };
};

const tell = (song, at) => {
  if (!song) return { song: null, again: null, gaveUp: null };
  const { loadId, id, state, atS, durationS, rate, ends, failures, status, title, author, clip, picture, frame } = song;
  const why = due(song, at);
  return {
    song: { loadId, videoId: id, state, ad: song.ad !== null, timeS: atS, durationS, rate, ends, failures, status, title, author, clip, picture, frame },
    again: song.tries < TRIES ? why : null,
    gaveUp: song.tries >= TRIES ? why : null,
  };
};
