//! A minimal WebM (Matroska) reader for one thing: the Opus packets of an audio file such as
//! YouTube format 251. Every read is bounds-checked: malformed or truncated input ends the stream
//! or is an error, never a panic (the release build aborts on panic). symphonia 0.5's Matroska
//! reader panics on some truncated files, so it is not used.
//!
//! Read: the EBML header (skipped), then Segment > Tracks > TrackEntry (TrackNumber, CodecID,
//! CodecPrivate) and Segment > Cluster > SimpleBlock | BlockGroup > Block, with any lacing.

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const CLUSTER: u32 = 0x1F43_B675;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
/// What a Cluster holds (Timestamp, SimpleBlock, BlockGroup, Position, PrevSize, SilentTracks): in a
/// Cluster of unknown size, any other element is the start of the next top-level one.
const CLUSTER_CHILDREN: [u32; 6] = [0xE7, SIMPLE_BLOCK, BLOCK_GROUP, 0xA7, 0xAB, 0x5854];

/// The Opus track of a WebM file: its `OpusHead` and its packets in file order.
#[derive(Debug)]
pub(crate) struct OpusTrack<'a> {
    pub head: &'a [u8],
    pub packets: Vec<&'a [u8]>,
}

/// A variable-length integer at `at`: (value without the length marker, its length in bytes).
/// `None` when it does not fit in `b` or is not valid.
fn vint(b: &[u8], at: usize) -> Option<(u64, usize)> {
    let first = *b.get(at)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 {
        return None;
    }
    let bytes = b.get(at..at.checked_add(len)?)?;
    let mut value = u64::from(first) & (0xFF >> len);
    for &byte in &bytes[1..] {
        value = (value << 8) | u64::from(byte);
    }
    Some((value, len))
}

/// An element: its id (with the length marker, as the spec writes ids) and where its data lies.
/// A size that is unknown, or reaches past `limit` (a file cut short), ends at `limit`.
struct Element {
    id: u32,
    data: usize,
    end: usize,
    unknown: bool,
}

fn element(b: &[u8], at: usize, limit: usize) -> Option<Element> {
    let first = *b.get(at)?;
    let id_len = first.leading_zeros() as usize + 1;
    if id_len > 4 {
        return None;
    }
    let id = b.get(at..at.checked_add(id_len)?)?.iter().fold(0u32, |id, &byte| (id << 8) | u32::from(byte));
    let (size, size_len) = vint(b, at + id_len)?;
    let data = at + id_len + size_len;
    let unknown = size == (1u64 << (7 * size_len)) - 1;
    let end = match usize::try_from(size).ok().and_then(|s| data.checked_add(s)) {
        Some(end) if !unknown => end.min(limit),
        _ => limit,
    };
    (data <= limit).then_some(Element { id, data, end, unknown })
}

/// The data of `e` (always inside `b`: `element` keeps `data <= end <= limit`).
fn data<'a>(b: &'a [u8], e: &Element) -> &'a [u8] {
    b.get(e.data..e.end).unwrap_or_default()
}

/// The elements in `[from, to)`, in order; stops at the first one that cannot be read.
fn children(b: &[u8], from: usize, to: usize) -> impl Iterator<Item = Element> + '_ {
    let mut at = from;
    std::iter::from_fn(move || {
        if at >= to {
            return None;
        }
        let e = element(b, at, to)?;
        at = if e.unknown { to } else { e.end.max(e.data) };
        Some(e)
    })
}

fn uint(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0u64, |v, &byte| (v << 8) | u64::from(byte))
}

/// The frame sizes of a laced block (all but the last), read from `body` after the count byte;
/// returns the sizes and where the frames start.
fn lace_sizes(body: &[u8], lacing: u8, count: usize) -> Option<(Vec<usize>, usize)> {
    let mut at = 1usize;
    let mut sizes = Vec::with_capacity(count);
    match lacing {
        // Xiph: each size is a run of 255s plus a final byte.
        0x02 => {
            for _ in 1..count {
                let mut size = 0usize;
                loop {
                    let byte = *body.get(at)?;
                    at += 1;
                    size = size.checked_add(usize::from(byte))?;
                    if byte != 255 {
                        break;
                    }
                }
                sizes.push(size);
            }
        }
        // EBML: the first size, then signed differences.
        0x06 if count > 1 => {
            let (first, n) = vint(body, at)?;
            at += n;
            let mut size = i64::try_from(first).ok()?;
            sizes.push(usize::try_from(size).ok()?);
            for _ in 2..count {
                let (raw, n) = vint(body, at)?;
                at += n;
                let bias = (1i64 << (7 * n - 1)) - 1;
                size = size.checked_add(i64::try_from(raw).ok()? - bias)?;
                sizes.push(usize::try_from(size).ok()?);
            }
        }
        0x06 => {}
        // Fixed: equal sizes.
        _ => {
            let rest = body.len().checked_sub(at)?;
            if rest % count != 0 {
                return None;
            }
            sizes = vec![rest / count; count - 1];
        }
    }
    Some((sizes, at))
}

/// The track number and the frames of a Block or SimpleBlock.
fn block_frames(b: &[u8]) -> Option<(u64, Vec<&[u8]>)> {
    let (track, len) = vint(b, 0)?;
    let flags = *b.get(len + 2)?;
    let body = b.get(len + 3..)?;
    let lacing = flags & 0x06;
    if lacing == 0 {
        return Some((track, vec![body]));
    }
    let count = usize::from(*body.first()?) + 1;
    let (sizes, mut at) = lace_sizes(body, lacing, count)?;
    let mut frames = Vec::with_capacity(count);
    for size in sizes {
        frames.push(body.get(at..at.checked_add(size)?)?);
        at += size;
    }
    frames.push(body.get(at..)?);
    Some((track, frames))
}

/// The Opus track (`A_OPUS`) of a TrackEntry list: its number and `OpusHead`.
fn opus_entry<'a>(b: &'a [u8], tracks: &Element) -> Option<(u64, &'a [u8])> {
    children(b, tracks.data, tracks.end).filter(|e| e.id == TRACK_ENTRY).find_map(|entry| {
        let (mut number, mut codec, mut private) = (None, None, None);
        for field in children(b, entry.data, entry.end) {
            match field.id {
                TRACK_NUMBER => number = Some(uint(data(b, &field))),
                CODEC_ID => codec = Some(data(b, &field)),
                CODEC_PRIVATE => private = Some(data(b, &field)),
                _ => {}
            }
        }
        match (number, codec, private) {
            (Some(number), Some(b"A_OPUS"), Some(private)) => Some((number, private)),
            _ => None,
        }
    })
}

/// The frames of a Cluster, as (track, frame), and where it ends (for a Cluster of unknown size,
/// the first element that is not one of its children).
fn cluster_frames<'a>(b: &'a [u8], cluster: &Element, out: &mut Vec<(u64, &'a [u8])>) -> usize {
    let mut at = cluster.data;
    while at < cluster.end {
        let Some(child) = element(b, at, cluster.end) else { return cluster.end };
        if cluster.unknown && !CLUSTER_CHILDREN.contains(&child.id) {
            return at;
        }
        at = if child.unknown { cluster.end } else { child.end.max(child.data) };
        let blocks: Vec<&[u8]> = match child.id {
            SIMPLE_BLOCK => vec![data(b, &child)],
            BLOCK_GROUP => children(b, child.data, child.end).filter(|e| e.id == BLOCK).map(|e| data(b, &e)).collect(),
            _ => Vec::new(),
        };
        for block in blocks {
            // A block cut short by the end of the file has no readable header: the stream ends.
            let Some((track, frames)) = block_frames(block) else { return cluster.end };
            out.extend(frames.into_iter().map(|frame| (track, frame)));
        }
    }
    cluster.end
}

/// The Opus track of `b`: its `OpusHead` (CodecPrivate) and its packets. A file cut short gives
/// the packets before the cut; a file without an Opus track or packets is an error.
pub(crate) fn opus_track(b: &[u8]) -> Result<OpusTrack<'_>, &'static str> {
    let segment = children(b, 0, b.len()).find(|e| e.id != EBML).filter(|e| e.id == SEGMENT).ok_or("no Segment")?;
    let mut opus: Option<(u64, &[u8])> = None;
    let mut frames: Vec<(u64, &[u8])> = Vec::new();
    let mut at = segment.data;
    while at < segment.end {
        let Some(top) = element(b, at, segment.end) else { break };
        let mut next = if top.unknown { segment.end } else { top.end.max(top.data) };
        match top.id {
            TRACKS if opus.is_none() => opus = opus_entry(b, &top),
            CLUSTER => {
                let stop = cluster_frames(b, &top, &mut frames);
                if top.unknown {
                    next = stop.max(top.data);
                }
            }
            _ => {}
        }
        at = next;
    }
    let (track, head) = opus.ok_or("no Opus track")?;
    let packets: Vec<&[u8]> = frames.into_iter().filter(|(t, _)| *t == track).map(|(_, f)| f).collect();
    if packets.is_empty() {
        return Err("no Opus packets");
    }
    Ok(OpusTrack { head, packets })
}
