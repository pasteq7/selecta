//! CUE sheet parsing. Only the single-image layout is supported: one `FILE` holding every track,
//! each track starting at its `INDEX 01`. Sheets that spread tracks over several files are
//! rejected (those files are ordinary tracks already).
use super::*;

pub const MAX_BYTES: u64 = 1024 * 1024;
const MAX_TRACKS: usize = 999;
const FRAMES_PER_SECOND: f64 = 75.;

#[derive(Debug, PartialEq)]
pub struct Sheet {
    /// File name exactly as written in the sheet.
    pub file: String,
    pub title: String,
    pub performer: String,
    pub genre: String,
    pub year: Option<u32>,
    pub tracks: Vec<Track>,
}
#[derive(Debug, PartialEq)]
pub struct Track {
    pub number: u32,
    pub title: String,
    pub performer: String,
    /// Seconds from the start of the image (`INDEX 01`).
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

pub fn parse(bytes: &[u8]) -> Result<Sheet> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("CUE sheet is too large".into());
    }
    let mut sheet = Sheet {
        file: String::new(),
        title: String::new(),
        performer: String::new(),
        genre: String::new(),
        year: None,
        tracks: Vec::new(),
    };
    // (number, title, performer, start); `start` fills in at INDEX 01.
    let mut open: Option<(u32, String, String, Option<f64>)> = None;
    let mut audio = true;
    let close = |open: &mut Option<(u32, String, String, Option<f64>)>,
                 tracks: &mut Vec<Track>|
     -> Result<()> {
        if let Some((number, title, performer, start)) = open.take() {
            let start = start.ok_or("A CUE track has no INDEX 01")?;
            if tracks.len() >= MAX_TRACKS {
                return Err("CUE sheet has too many tracks".into());
            }
            if tracks.last().is_some_and(|t| start <= t.start) {
                return Err("CUE track times must increase".into());
            }
            tracks.push(Track {
                number,
                title,
                performer,
                start,
            });
        }
        Ok(())
    };
    for line in decode(bytes).lines() {
        let (command, args) = words(line);
        match (command.as_str(), args.as_slice()) {
            ("FILE", [name, ..]) => {
                if !sheet.file.is_empty() {
                    return Err("CUE sheets with several files are not supported".into());
                }
                sheet.file = name.clone();
            }
            ("TRACK", [number, kind, ..]) => {
                close(&mut open, &mut sheet.tracks)?;
                audio = kind.eq_ignore_ascii_case("AUDIO");
                let number = number.parse().map_err(|_| "Invalid CUE track number")?;
                if audio {
                    open = Some((number, String::new(), String::new(), None));
                }
            }
            ("TITLE", [value, ..]) => match open.as_mut() {
                Some(t) => t.1 = clean(value),
                None if audio && sheet.tracks.is_empty() => sheet.title = clean(value),
                None => {}
            },
            ("PERFORMER", [value, ..]) => match open.as_mut() {
                Some(t) => t.2 = clean(value),
                None if audio && sheet.tracks.is_empty() => sheet.performer = clean(value),
                None => {}
            },
            ("INDEX", [index, at, ..]) if index == "01" && audio => {
                if let Some(t) = open.as_mut() {
                    t.3 = Some(time(at).ok_or("Invalid CUE time")?);
                }
            }
            ("REM", [key, value, ..]) if open.is_none() && sheet.tracks.is_empty() => {
                match key.to_ascii_uppercase().as_str() {
                    "GENRE" => sheet.genre = clean(value),
                    "DATE" => {
                        sheet.year = value
                            .get(..4)
                            .and_then(|y| y.parse().ok())
                            .filter(|y| (1000..=9999).contains(y));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    close(&mut open, &mut sheet.tracks)?;
    if sheet.file.is_empty() {
        return Err("CUE sheet names no audio file".into());
    }
    if sheet.tracks.is_empty() {
        return Err("CUE sheet has no audio tracks".into());
    }
    Ok(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = "REM GENRE \"Trip Hop\"\r\nREM DATE 1994\r\nPERFORMER \"Generated Band\"\r\nTITLE \"Generated Album\"\r\nFILE \"image.flac\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"First Song\"\r\n    PERFORMER \"Generated Band\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Second, with comma\"\r\n    PERFORMER \"Guest\"\r\n    INDEX 00 03:58:50\r\n    INDEX 01 04:00:37\r\n";

    #[test]
    fn parses_a_single_image_sheet() {
        let sheet = parse(SHEET.as_bytes()).unwrap();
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
        assert_eq!(parse(&bom).unwrap().performer, "Zoë");
        // 0xEB is "ë" in Windows-1252 and not valid UTF-8 here.
        let legacy =
            b"PERFORMER \"Zo\xEB\"\nFILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n";
        assert_eq!(parse(legacy).unwrap().performer, "Zoë");
    }

    #[test]
    fn rejects_sheets_it_cannot_split_safely() {
        let two_files = "FILE \"a.wav\" WAVE\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nFILE \"b.wav\" WAVE\nTRACK 02 AUDIO\nINDEX 01 00:00:00\n";
        assert!(parse(two_files.as_bytes()).is_err());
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
        assert_eq!(parsed.tracks.len(), 1);
    }
}
