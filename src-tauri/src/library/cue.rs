//! CUE sheet parsing. A sheet becomes one `Sheet` per audio file it splits, each track starting
//! at its `INDEX 01` in the file that holds that index (a pregap's `INDEX 00` may sit at the end
//! of the previous file; the gap stays with the previous track, as on a CD player).
//!
//! A sheet with one `FILE` splits it whatever its track count. A sheet with several files (EAC's
//! "multiple files" layouts) splits only the files holding two or more tracks: a file with one
//! track already is that track. Audio before a file's first track is never lost: on track 1 a
//! lead-in of `HIDDEN_MIN` seconds or more is a hidden track of its own, a shorter one plays as
//! the start of the first track.
use super::*;

pub const MAX_BYTES: u64 = 1024 * 1024;
const MAX_TRACKS: usize = 999;
const FRAMES_PER_SECOND: f64 = 75.;
/// A lead-in this long before track 1 is a hidden track (HTOA), not silence.
pub const HIDDEN_MIN: f64 = 10.;

#[derive(Debug, PartialEq)]
pub struct Sheet {
    /// File name exactly as written in the sheet.
    pub file: String,
    pub title: String,
    pub performer: String,
    pub genre: String,
    pub year: Option<u32>,
    pub tracks: Vec<Track>,
    /// Length of a hidden track before track 1 (from the start of the file), if any.
    pub hidden: Option<f64>,
}
impl Sheet {
    /// Library rows this file splits into: its tracks plus a hidden track.
    pub fn rows(&self) -> usize {
        self.tracks.len() + usize::from(self.hidden.is_some())
    }
}
#[derive(Debug, PartialEq)]
pub struct Track {
    pub number: u32,
    pub title: String,
    pub performer: String,
    /// Seconds from the start of the file (`INDEX 01`, or 0 for a short lead-in).
    pub start: f64,
}

fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        // Older sheets are usually Windows-1252; Latin-1 gets every letter right.
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    }
}
/// Splits `COMMAND rest`, and `rest` into words where a quoted word keeps its spaces.
fn words(line: &str) -> (String, Vec<String>) {
    let mut out = Vec::new();
    let mut chars = line.trim().chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut word = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                word.push(c);
            }
            out.push(word);
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                word.push(c);
                chars.next();
            }
            out.push(word);
        }
    }
    if out.is_empty() {
        return (String::new(), out);
    }
    let command = out.remove(0).to_ascii_uppercase();
    (command, out)
}
/// `mm:ss:ff` (75 frames per second) to seconds.
fn time(text: &str) -> Option<f64> {
    let mut parts = text.split(':').map(|p| p.parse::<u32>().ok());
    let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
    (parts.next().is_none() && s < 60 && f < 75)
        .then(|| f64::from(m) * 60. + f64::from(s) + f64::from(f) / FRAMES_PER_SECOND)
}
fn clean(s: &str) -> String {
    text(s)
}

/// Parses a sheet into the files it splits, in sheet order.
pub fn parse(bytes: &[u8]) -> Result<Vec<Sheet>> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("CUE sheet is too large".into());
    }
    let (mut title, mut performer, mut genre, mut year) =
        (String::new(), String::new(), String::new(), None);
    let mut files: Vec<String> = Vec::new();
    // Tracks per file index.
    let mut split: Vec<Vec<Track>> = Vec::new();
    let mut count = 0usize;
    // (number, title, performer, file and time of INDEX 01).
    type Open = (u32, String, String, Option<(usize, f64)>);
    let mut open: Option<Open> = None;
    let mut audio = true;
    let mut seen_track = false;
    let close =
        |open: &mut Option<Open>, split: &mut Vec<Vec<Track>>, count: &mut usize| -> Result<()> {
            if let Some((number, title, performer, at)) = open.take() {
                let (file, start) = at.ok_or("A CUE track has no INDEX 01")?;
                if *count >= MAX_TRACKS {
                    return Err("CUE sheet has too many tracks".into());
                }
                let tracks = &mut split[file];
                if tracks.last().is_some_and(|t| start <= t.start) {
                    return Err("CUE track times must increase".into());
                }
                tracks.push(Track {
                    number,
                    title,
                    performer,
                    start,
                });
                *count += 1;
            }
            Ok(())
        };
    for line in decode(bytes).lines() {
        let (command, args) = words(line);
        match (command.as_str(), args.as_slice()) {
            ("FILE", [name, ..]) => {
                files.push(name.clone());
                split.push(Vec::new());
            }
            ("TRACK", [number, kind, ..]) => {
                close(&mut open, &mut split, &mut count)?;
                seen_track = true;
                audio = kind.eq_ignore_ascii_case("AUDIO");
                let number = number.parse().map_err(|_| "Invalid CUE track number")?;
                if audio {
                    open = Some((number, String::new(), String::new(), None));
                }
            }
            ("TITLE", [value, ..]) => match open.as_mut() {
                Some(t) => t.1 = clean(value),
                None if !seen_track => title = clean(value),
                None => {}
            },
            ("PERFORMER", [value, ..]) => match open.as_mut() {
                Some(t) => t.2 = clean(value),
                None if !seen_track => performer = clean(value),
                None => {}
            },
            ("INDEX", [index, at, ..]) if index == "01" && audio => {
                let file = files
                    .len()
                    .checked_sub(1)
                    .ok_or("CUE track comes before any FILE")?;
                if let Some(t) = open.as_mut() {
                    t.3 = Some((file, time(at).ok_or("Invalid CUE time")?));
                }
            }
            ("REM", [key, value, ..]) if !seen_track => match key.to_ascii_uppercase().as_str() {
                "GENRE" => genre = clean(value),
                "DATE" => {
                    year = value
                        .get(..4)
                        .and_then(|y| y.parse().ok())
                        .filter(|y| (1000..=9999).contains(y));
                }
                _ => {}
            },
            _ => {}
        }
    }
    close(&mut open, &mut split, &mut count)?;
    if files.is_empty() {
        return Err("CUE sheet names no audio file".into());
    }
    let several = files.len() > 1;
    let sheets: Vec<Sheet> = files
        .into_iter()
        .zip(split)
        .filter(|(_, tracks)| !tracks.is_empty() && (!several || tracks.len() >= 2))
        .map(|(file, mut tracks)| {
            let lead = tracks[0].start;
            let mut hidden = None;
            if lead > 0. {
                if tracks[0].number == 1 && lead >= HIDDEN_MIN {
                    hidden = Some(lead);
                } else {
                    tracks[0].start = 0.;
                }
            }
            Sheet {
                file,
                title: title.clone(),
                performer: performer.clone(),
                genre: genre.clone(),
                year,
                tracks,
                hidden,
            }
        })
        .collect();
    if sheets.is_empty() {
        return Err(if count == 0 {
            "CUE sheet has no audio tracks"
        } else {
            "CUE sheet holds one track per file; nothing to split"
        }
        .into());
    }
    Ok(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = "REM GENRE \"Trip Hop\"\r\nREM DATE 1994\r\nPERFORMER \"Generated Band\"\r\nTITLE \"Generated Album\"\r\nFILE \"image.flac\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"First Song\"\r\n    PERFORMER \"Generated Band\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Second, with comma\"\r\n    PERFORMER \"Guest\"\r\n    INDEX 00 03:58:50\r\n    INDEX 01 04:00:37\r\n";

    #[test]
    fn parses_a_single_image_sheet() {
        let mut sheets = parse(SHEET.as_bytes()).unwrap();
        assert_eq!(sheets.len(), 1);
        let sheet = sheets.remove(0);
        assert_eq!(sheet.hidden, None);
        assert_eq!(sheet.rows(), 2);
        assert_eq!(sheet.file, "image.flac");
        assert_eq!(sheet.title, "Generated Album");
        assert_eq!(sheet.performer, "Generated Band");
        assert_eq!((sheet.genre.as_str(), sheet.year), ("Trip Hop", Some(1994)));
        assert_eq!(sheet.tracks.len(), 2);
        assert_eq!(sheet.tracks[0].start, 0.);
        assert_eq!(sheet.tracks[1].title, "Second, with comma");
        assert_eq!(sheet.tracks[1].performer, "Guest");
        // INDEX 01, not the pregap INDEX 00; 37 frames = 37/75 s.
        assert!((sheet.tracks[1].start - (240. + 37. / 75.)).abs() < 1e-9);
    }

    #[test]
    fn decodes_bom_and_legacy_encodings() {
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice(
            "PERFORMER \"Zoë\"\nFILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n"
                .as_bytes(),
        );
        assert_eq!(parse(&bom).unwrap()[0].performer, "Zoë");
        // 0xEB is "ë" in Windows-1252 and not valid UTF-8 here.
        let legacy =
            b"PERFORMER \"Zo\xEB\"\nFILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n";
        assert_eq!(parse(legacy).unwrap()[0].performer, "Zoë");
    }

    #[test]
    fn rejects_sheets_it_cannot_split_safely() {
        // One track per file: those files are tracks already.
        let two_files = "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nFILE \"b.wav\" WAVE\nTRACK 02 AUDIO\nINDEX 01 00:00:00\n";
        assert!(parse(two_files.as_bytes()).is_err());
        let orphan = "TRACK 01 AUDIO\nINDEX 01 00:00:00\n";
        assert!(parse(orphan.as_bytes()).is_err());
        let backwards = "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 03:00:00\nTRACK 02 AUDIO\nINDEX 01 01:00:00\n";
        assert!(parse(backwards.as_bytes()).is_err());
        let no_index = "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nTITLE \"x\"\n";
        assert!(parse(no_index.as_bytes()).is_err());
        let bad_time = "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:99:00\n";
        assert!(parse(bad_time.as_bytes()).is_err());
        assert!(parse(b"TITLE \"only\"\n").is_err());
        assert!(parse(&vec![b'x'; MAX_BYTES as usize + 1]).is_err());
    }

    #[test]
    fn data_tracks_are_ignored() {
        let sheet = "FILE \"a.bin\" BINARY\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nTRACK 02 MODE1/2352\nINDEX 01 05:00:00\n";
        let parsed = parse(sheet.as_bytes()).unwrap();
        assert_eq!(parsed[0].tracks.len(), 1);
    }

    #[test]
    fn several_files_split_only_where_they_hold_several_tracks() {
        // Disc 1 as one image, then two bonus tracks as files of their own; track 3's pregap
        // (INDEX 00) sits at the end of the image, as EAC's "noncompliant" layout writes it.
        let sheet = "TITLE \"Generated Album\"\nFILE \"disc.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 01 03:00:00\n  TRACK 03 AUDIO\n    TITLE \"Three\"\n    INDEX 00 06:00:00\nFILE \"three.flac\" WAVE\n    INDEX 01 00:00:00\nFILE \"four.flac\" WAVE\n  TRACK 04 AUDIO\n    INDEX 01 00:00:00\n";
        let sheets = parse(sheet.as_bytes()).unwrap();
        assert_eq!(sheets.len(), 1, "single-track files stay ordinary tracks");
        assert_eq!(sheets[0].file, "disc.flac");
        assert_eq!(sheets[0].title, "Generated Album");
        let titles: Vec<_> = sheets[0].tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["One", "Two"]);

        let two_images = "FILE \"a.flac\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nTRACK 02 AUDIO\nINDEX 01 02:00:00\nFILE \"b.flac\" WAVE\nTRACK 03 AUDIO\nINDEX 01 00:00:00\nTRACK 04 AUDIO\nINDEX 01 01:00:00\n";
        let sheets = parse(two_images.as_bytes()).unwrap();
        let files: Vec<_> = sheets
            .iter()
            .map(|s| (s.file.as_str(), s.tracks.len()))
            .collect();
        assert_eq!(files, [("a.flac", 2), ("b.flac", 2)]);
        assert_eq!(sheets[1].tracks[0].number, 3);
    }

    #[test]
    fn audio_before_track_one_is_kept() {
        let with_lead = |lead: &str| {
            format!("FILE \"a.flac\" WAVE\nTRACK 01 AUDIO\nINDEX 00 00:00:00\nINDEX 01 {lead}\nTRACK 02 AUDIO\nINDEX 01 05:00:00\n")
        };
        let short = &parse(with_lead("00:02:00").as_bytes()).unwrap()[0];
        assert_eq!((short.tracks[0].start, short.hidden), (0., None));
        let hidden = &parse(with_lead("01:30:00").as_bytes()).unwrap()[0];
        assert_eq!(hidden.hidden, Some(90.));
        assert_eq!(hidden.tracks[0].start, 90.);
        assert_eq!(hidden.rows(), 3);
    }
}
