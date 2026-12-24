// The gate's probe, in the page's own world: only what the other world cannot read, the player's own word on what it plays.
(() => {
  const read = () => {
    const player = document.getElementById("movie_player");
    const data = typeof player?.getVideoData === "function" ? player.getVideoData() : null;
    const response = typeof player?.getPlayerResponse === "function" ? player.getPlayerResponse() : null;
    const details = response?.videoDetails;
    const metadata = navigator.mediaSession?.metadata;
    return {
      videoData: data ? { id: data.video_id ?? null, title: data.title ?? null, author: data.author ?? null } : null,
      details: details ? { id: details.videoId ?? null, title: details.title ?? null, author: details.author ?? null, seconds: Number(details.lengthSeconds) || null } : null,
      status: response?.playabilityStatus?.status ?? null,
      adState: typeof player?.getAdState === "function" ? player.getAdState() : null,
      session: metadata ? { title: metadata.title, artist: metadata.artist } : null,
    };
  };
  setInterval(() => window.postMessage({ lineaProbe: read() }, location.origin), 100);
})();
