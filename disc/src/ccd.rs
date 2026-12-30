//! CloneCD images: `.ccd` (text, INI-like) + `.img` (raw 2352-byte sectors, one after the other from LBA 0).

use crate::{RAW_SECTOR, Result, Segment, Track, TrackKind, format_err};
use std::collections::HashMap;

pub(crate) fn layout(text: &str, img_size: u64) -> Result<(Vec<Segment>, Vec<Track>, u32)> {
    let number = |v: &str| {
        let v = v.trim();
        v.strip_prefix("0x").or(v.strip_prefix("0X")).map_or_else(|| v.parse().ok(), |h| i64::from_str_radix(h, 16).ok())
    };
    // each [Entry n]'s point (track number) and start; each [TRACK n]'s mode
    let mut entries: Vec<HashMap<String, i64>> = Vec::new();
    let mut modes: HashMap<i64, i64> = HashMap::new();
    let (mut in_entry, mut in_track) = (false, None);
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = name.to_ascii_uppercase();
            in_entry = name.starts_with("ENTRY");
            in_track = name.strip_prefix("TRACK").and_then(number);
            if in_entry {
                entries.push(HashMap::new());
            }
        } else if let Some((k, v)) = line.split_once('=') {
            let (k, Some(v)) = (k.trim().to_ascii_uppercase(), number(v)) else { continue };
            if in_entry {
                entries.last_mut().unwrap().insert(k, v);
            } else if let (Some(t), "MODE") = (in_track, k.as_str()) {
                modes.insert(t, v);
            }
        }
    }
    let mut starts: Vec<(i64, i64, i64)> = entries
        .iter()
        .filter_map(|e| Some((*e.get("POINT")?, *e.get("PLBA")?, e.get("CONTROL").copied().unwrap_or(0))))
        .filter(|e| (1..=99).contains(&e.0) && e.1 >= 0)
        .collect();
    starts.sort();
    if starts.is_empty() {
        return format_err("CCD sheet has no tracks");
    }
    let total = (img_size / RAW_SECTOR as u64) as u32;
    let mut tracks = Vec::new();
    for (i, &(n, start, control)) in starts.iter().enumerate() {
        let end = starts.get(i + 1).map_or(total, |s| s.1 as u32);
        if end <= start as u32 || end > total {
            return format_err(format!("track {n} lies outside the .img file"));
        }
        // (sheets of older versions have no [TRACK] parts: bit 2 of Control = data)
        let kind = match modes.get(&n).copied().unwrap_or((control >> 2) & 1) {
            0 => TrackKind::Audio,
            1 => TrackKind::Data,
            m => return format_err(format!("track {n}: unsupported mode {m}")),
        };
        tracks.push(Track { number: n as u8, kind, start: start as u32, length: end - start as u32 });
    }
    Ok((vec![Segment { start: 0, count: total, file: 0, offset: 0, stride: RAW_SECTOR as u32 }], tracks, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_tracks() {
        let text = "[CloneCD]\nVersion=3\n[Entry 0]\nPoint=0xa0\nPLBA=4350\n[Entry 1]\nPoint=0x01\nControl=0x04\nPLBA=0\n[Entry 2]\nPoint=0x02\nControl=0x00\nPLBA=100\n[TRACK 1]\nMODE=1\nINDEX 1=0\n[TRACK 2]\nMODE=0\nINDEX 1=100\n";
        for t in [text.to_string(), text.replace("[TRACK 1]\nMODE=1", "").replace("[TRACK 2]\nMODE=0", "")] {
            let (s, t, total) = layout(&t, 150 * RAW_SECTOR as u64).unwrap();
            assert_eq!((s.len(), total), (1, 150));
            assert_eq!((t[0].kind, t[0].start, t[0].length), (TrackKind::Data, 0, 100));
            assert_eq!((t[1].kind, t[1].start, t[1].length), (TrackKind::Audio, 100, 50));
        }
        assert!(layout(text, 50 * RAW_SECTOR as u64).is_err());
    }
}
