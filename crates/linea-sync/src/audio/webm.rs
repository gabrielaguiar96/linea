//! A minimal WebM (Matroska) reader for one thing: the Opus packets of an audio file such as
//! YouTube format 251. Every read is bounds-checked: malformed or truncated input ends the stream
//! or is an error, never a panic (the release build aborts on panic). symphonia 0.5's Matroska
//! reader panics on some truncated files, so it is not used.
//!
//! Read: the EBML header (skipped), then Segment > Tracks > TrackEntry (TrackNumber, CodecID,
//! CodecPrivate) and Segment > Cluster > SimpleBlock | BlockGroup > Block, with any lacing.
//!
//! [`opus_track`] reads a whole file, in the file's order; [`Reader`] reads a stream as it comes, with
//! the time of each block.

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const CLUSTER: u32 = 0x1F43_B675;
const TIMESTAMP: u32 = 0xE7;
const INFO: u32 = 0x1549_A966;
const TIMESTAMP_SCALE: u32 = 0x2A_D7B1;
const DURATION: u32 = 0x4489;
/// Says the track is encrypted or compressed.
const CONTENT_ENCODINGS: u32 = 0x6D80;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
/// What a Cluster holds (Timestamp, SimpleBlock, BlockGroup, Position, PrevSize, SilentTracks): in a
/// Cluster of unknown size, any other element is the start of the next top-level one.
const CLUSTER_CHILDREN: [u32; 6] = [TIMESTAMP, SIMPLE_BLOCK, BLOCK_GROUP, 0xA7, 0xAB, 0x5854];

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

/// The largest element [`Reader`] waits for: a block of audio is a few hundred bytes.
const MAX_ELEMENT: usize = 1 << 20;

/// What a stream says of itself at its start.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Start {
    /// The `OpusHead`.
    pub head: Vec<u8>,
    /// How long the whole of it is, in ms, when it says.
    pub duration_ms: Option<f64>,
}

/// What [`Reader::push`] found, in order.
#[derive(Debug, PartialEq)]
pub(crate) enum Item {
    /// The start of a stream: also of another one after the first.
    Start(Start),
    /// The Opus packets of one block, which begins at `at_ms`.
    Packets { at_ms: f64, packets: Vec<Vec<u8>> },
}

/// The id and the size of an element (`None`: unknown), and how long they are.
struct Header {
    id: u32,
    size: Option<u64>,
    len: usize,
}

/// The header at the start of `b`; `None` when the rest of it has not come.
fn header(b: &[u8]) -> Result<Option<Header>, &'static str> {
    let Some(first) = b.first() else { return Ok(None) };
    let id_len = first.leading_zeros() as usize + 1;
    if id_len > 4 {
        return Err("not an element");
    }
    let Some(&second) = b.get(id_len) else { return Ok(None) };
    if second == 0 {
        return Err("not an element");
    }
    let Some((size, size_len)) = vint(b, id_len) else { return Ok(None) };
    let id = b.iter().take(id_len).fold(0u32, |id, &byte| (id << 8) | u32::from(byte));
    Ok(Some(Header { id, size: (size != (1u64 << (7 * size_len)) - 1).then_some(size), len: id_len + size_len }))
}

fn float(b: &[u8]) -> Option<f64> {
    match b.len() {
        4 => b.try_into().ok().map(|b| f64::from(f32::from_be_bytes(b))),
        8 => b.try_into().ok().map(f64::from_be_bytes),
        _ => None,
    }
}

/// Reads a WebM stream that comes in pieces cut anywhere, with holes, repeats and new starts, as a page
/// gives it to its media source: a Segment, a Cluster and a BlockGroup are walked into, whatever size
/// they say, and any other element is taken whole. Anything it does not know is an error, and then
/// nothing after it can be read.
#[derive(Debug)]
pub(crate) struct Reader {
    /// The start of an element whose end has not come.
    pending: Vec<u8>,
    /// What is left of an element nobody needs.
    skip: u64,
    /// The EBML header came.
    started: bool,
    /// The number of the Opus track, once the start said it.
    track: Option<u64>,
    /// How many ms a unit of time is.
    unit_ms: f64,
    duration: Option<f64>,
    cluster: u64,
    /// How many bytes were read, and where in them the cluster being read ends: `u64::MAX` when it does
    /// not say.
    read: u64,
    cluster_end: u64,
}

impl Reader {
    pub(crate) fn new() -> Self {
        Self { pending: Vec::new(), skip: 0, started: false, track: None, unit_ms: 1.0, duration: None, cluster: 0, read: 0, cluster_end: 0 }
    }

    /// The element being read will not end: the next piece begins a new one.
    pub(crate) fn restart(&mut self) {
        self.pending.clear();
        self.skip = 0;
        self.cluster_end = 0;
    }

    /// The cluster being read came whole; `None` when it does not say how long it is.
    pub(crate) fn cluster_ended(&self) -> Option<bool> {
        (self.cluster_end < u64::MAX).then_some(self.read >= self.cluster_end)
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Item>, &'static str> {
        let skipped = usize::try_from(self.skip).unwrap_or(usize::MAX).min(bytes.len());
        self.skip -= skipped as u64;
        self.read += skipped as u64;
        self.pending.extend_from_slice(&bytes[skipped..]);
        let pending = std::mem::take(&mut self.pending);
        let (mut at, mut out) = (0, Vec::new());
        while let Some(header) = header(&pending[at..])? {
            if !self.started && header.id != EBML {
                return Err("not WebM");
            }
            let data = at + header.len;
            if [SEGMENT, CLUSTER, BLOCK_GROUP].contains(&header.id) {
                if header.id == CLUSTER {
                    self.cluster_end = header.size.map_or(u64::MAX, |size| self.read.saturating_add(data as u64).saturating_add(size));
                }
                at = data;
                continue;
            }
            let size = header.size.ok_or("an element of unknown size")?;
            if ![EBML, INFO, TRACKS, TIMESTAMP, SIMPLE_BLOCK, BLOCK].contains(&header.id) {
                let here = usize::try_from(size).unwrap_or(usize::MAX).min(pending.len() - data);
                self.skip = size - here as u64;
                at = data + here;
                continue;
            }
            let size = usize::try_from(size).ok().filter(|&size| size <= MAX_ELEMENT).ok_or("an element too large")?;
            let Some(body) = pending.get(data..data + size) else { break };
            self.element(header.id, body, &mut out)?;
            at = data + size;
        }
        self.read += at as u64;
        self.pending = pending[at..].to_vec();
        Ok(out)
    }

    fn element(&mut self, id: u32, body: &[u8], out: &mut Vec<Item>) -> Result<(), &'static str> {
        match id {
            EBML => *self = Self { started: true, read: self.read, ..Self::new() },
            INFO => {
                for field in children(body, 0, body.len()) {
                    match field.id {
                        TIMESTAMP_SCALE => match uint(data(body, &field)) {
                            0 => return Err("a unit of time of nothing"),
                            ns => self.unit_ms = ns as f64 / 1e6,
                        },
                        DURATION => self.duration = float(data(body, &field)),
                        _ => {}
                    }
                }
            }
            TRACKS => {
                let whole = Element { id, data: 0, end: body.len(), unknown: false };
                let encoded = |entry: &Element| children(body, entry.data, entry.end).any(|field| field.id == CONTENT_ENCODINGS);
                if children(body, 0, body.len()).any(|entry| entry.id == TRACK_ENTRY && encoded(&entry)) {
                    return Err("an encrypted or compressed track");
                }
                let (track, head) = opus_entry(body, &whole).ok_or("no Opus track")?;
                self.track = Some(track);
                let duration_ms = self.duration.map(|d| d * self.unit_ms).filter(|d| d.is_finite() && *d > 0.0);
                out.push(Item::Start(Start { head: head.to_vec(), duration_ms }));
            }
            TIMESTAMP => self.cluster = uint(body),
            _ => {
                let (track, packets) = block_frames(body).ok_or("a block that cannot be read")?;
                if track == self.track.ok_or("audio before the start of its stream")? {
                    let own = vint(body, 0).and_then(|(_, n)| body.get(n..n + 2)).map_or(0, |b| i16::from_be_bytes([b[0], b[1]]));
                    let at_ms = (self.cluster as f64 + f64::from(own)) * self.unit_ms;
                    out.push(Item::Packets { at_ms, packets: packets.into_iter().map(<[u8]>::to_vec).collect() });
                }
            }
        }
        Ok(())
    }
}
