//! Read-only summaries of CD rip logs (Exact Audio Copy and X Lossless Decoder) found beside the
//! audio. Nothing here verifies the logs' own checksums or signatures: their presence is
//! reported, not their validity.
//!
//! EAC writes its log in the interface language. English phrases are read in full; for any
//! language the AccurateRip results are also read from their fixed shape (`[CRC]  (AR v2)`, a
//! second `[CRC]` for a mismatch, "AccurateRip" without a CRC for a missing disc), track sections
//! from a lone "<word> <number>" line and the checksum from its `====` line. Error lines and
//! the read mode are only understood in English, so a translated log with errors and no full
//! AccurateRip match reads as not verified rather than as having problems.
use serde::Serialize;
use std::collections::BTreeMap;

/// Bump when parsing or verdict rules change: folders with logs are re-read on the next scan.
pub const PARSER_VERSION: u32 = 3;
/// Logs larger than this are not rip logs.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Folder verdicts, stored in `folders.rip_status` (higher is worse, so the worst log wins).
/// PROBLEM means the ripper reported read errors; AccurateRip mismatches alone are UNVERIFIED
/// (a different pressing or drive offset explains them as often as damage does).
pub const NONE: u8 = 0;
pub const ACCURATE: u8 = 1;
pub const UNVERIFIED: u8 = 2;
pub const PROBLEM: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    Unknown,
    NotFound,
    Inaccurate,
    Accurate,
}

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RipLog {
    /// File name of the log.
    pub file: String,
    /// "EAC" or "XLD".
    pub ripper: String,
    /// First line of the log (program and version).
    pub version: String,
    pub drive: String,
    /// Secure / paranoia read mode; None when the log does not say.
    pub secure: Option<bool>,
    pub tracks: u32,
    /// Tracks matched in the AccurateRip database.
    pub accurate: u32,
    /// Tracks AccurateRip has no entry for.
    pub not_found: u32,
    /// Tracks whose AccurateRip checksum did not match.
    pub inaccurate: u32,
    /// Tracks with suspicious positions or read/skip/damaged-sector errors.
    pub errors: u32,
    /// The log says errors occurred (also covers range rips without per-track sections).
    pub reported_errors: bool,
    /// Tracks that caused a problem, e.g. "Track 2: AccurateRip mismatch, read errors".
    pub problems: Vec<String>,
    /// A log checksum / signature block is present (not verified).
    pub checksum: bool,
    /// ACCURATE, UNVERIFIED or PROBLEM.
    pub status: u8,
}

fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    }
}

/// `Track 3` / `Track  12` on its own: the start of a per-track section.
fn section(line: &str) -> Option<u32> {
    let rest = line.trim().strip_prefix("Track")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    rest.trim().parse().ok()
}

/// A track section in any language: an unindented line of one word and a track number
/// (`Track  3`, `Titel  3`, `Piste  3`).
fn any_section(line: &str) -> Option<u32> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let mut words = line.split_whitespace();
    let (word, number, None) = (words.next()?, words.next()?, words.next()) else {
        return None;
    };
    if !word.chars().all(char::is_alphabetic) {
        return None;
    }
    number.parse().ok().filter(|n| (1..=99).contains(n))
}

/// An AccurateRip result read from its shape alone, for logs in any language.
fn shape(line: &str) -> Match {
    let crcs = line.matches('[').count();
    if line.contains("(AR v") {
        match crcs {
            0 => Match::Unknown,
            1 => Match::Accurate,
            _ => Match::Inaccurate,
        }
    } else if line.contains("AccurateRip") && crcs == 0 {
        Match::NotFound
    } else {
        Match::Unknown
    }
}

/// A range rip's AccurateRip summary line in any language: `<word> <number> … (AR v2)`.
fn any_summary(line: &str) -> Option<(u32, Match)> {
    if !line.contains("(AR v") {
        return None;
    }
    let mut words = line.split_whitespace();
    let word = words.next()?;
    let number: u32 = words.next()?.parse().ok()?;
    (word.chars().all(char::is_alphabetic) && (1..=99).contains(&number))
        .then(|| (number, shape(line)))
}

/// `Track  1  accurately ripped …` (EAC summary) or `Track 01 : OK (…)` (XLD summary).
fn summary(line: &str) -> Option<(u32, String)> {
    let rest = line.trim().strip_prefix("Track")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let number = rest[..digits].parse().ok()?;
    let status = rest[digits..].trim_start().trim_start_matches(':').trim();
    (!status.is_empty()).then(|| (number, status.to_lowercase()))
}

fn classify(text: &str) -> Match {
    if text.contains("cannot be verified")
        || text.contains("not ripped accurately")
        || text.contains("may not be accurate")
        || text.starts_with("ng")
    {
        Match::Inaccurate
    } else if text.contains("not present") || text.starts_with("not found") {
        Match::NotFound
    } else if text.contains("accurately ripped") || text.starts_with("ok") {
        Match::Accurate
    } else {
        Match::Unknown
    }
}

/// A count after the last ':' that is above zero (XLD statistics lines).
fn positive_count(text: &str) -> bool {
    text.rsplit(':')
        .next()
        .and_then(|n| n.trim().parse::<u64>().ok())
        .is_some_and(|n| n > 0)
}

/// Summarises one log, or None when it is not an EAC or XLD rip log.
pub fn parse(file: &str, bytes: &[u8]) -> Option<RipLog> {
    let text = decode(bytes);
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    let first = lines.clone().map(str::trim).find(|l| !l.is_empty())?;
    let ripper = if first.contains("Exact Audio Copy") || first.starts_with("EAC ") {
        "EAC"
    } else if first.contains("X Lossless Decoder") {
        "XLD"
    } else {
        return None;
    };
    let mut log = RipLog {
        file: file.into(),
        ripper: ripper.into(),
        version: first.chars().take(120).collect(),
        ..Default::default()
    };
    // XLD logs are English only and name AccurateRip in lines that are not results.
    let eac_shape = |line: &str| {
        if ripper == "EAC" {
            shape(line)
        } else {
            Match::Unknown
        }
    };
    let mut matches: BTreeMap<u32, Match> = BTreeMap::new();
    let mut errors: BTreeMap<u32, bool> = BTreeMap::new();
    let mut current: Option<u32> = None;
    for line in lines.by_ref() {
        let lower = line.trim().to_lowercase();
        if lower.is_empty() {
            continue;
        }
        let value = || line.split_once(':').map_or("", |(_, v)| v.trim());
        if lower.starts_with("used drive") || (log.drive.is_empty() && line.contains("Adapter:")) {
            log.drive = value()
                .split("Adapter:")
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(120)
                .collect();
            continue;
        }
        if lower.starts_with("read mode") || lower.starts_with("ripper mode") {
            let mode = value().to_lowercase();
            log.secure = Some(mode.contains("secure") || mode.contains("paranoia"));
            continue;
        }
        if lower.contains("log checksum")
            || lower.contains("begin xld signature")
            || (ripper == "EAC" && lower.starts_with("====") && lower.len() > 40)
        {
            log.checksum = true;
            continue;
        }
        if lower.contains("there were errors") {
            log.reported_errors = true;
            current = None;
            continue;
        }
        // Whole-log result lines end the last track's section; an XLD "->" result line belongs
        // to the track section it sits in and is a whole-log result only outside one.
        let whole_log = lower.starts_with("all tracks")
            || lower.starts_with("no errors occurred")
            || lower.starts_with("none of the tracks")
            || lower.starts_with("some tracks")
            || lower.starts_with("end of status report")
            || lower.starts_with("accuraterip summary");
        if whole_log || (lower.starts_with("->") && current.is_none()) {
            current = None;
            continue;
        }
        if let Some(n) = section(line).or_else(|| any_section(line)) {
            current = Some(n);
            matches.entry(n).or_insert(Match::Unknown);
            continue;
        }
        if let Some((n, status)) = summary(line) {
            let m = matches.entry(n).or_insert(Match::Unknown);
            *m = (*m).max(classify(&status).max(eac_shape(line)));
            continue;
        }
        if let Some((n, found)) = any_summary(line) {
            let m = matches.entry(n).or_insert(Match::Unknown);
            *m = (*m).max(found);
            continue;
        }
        let Some(n) = current else {
            continue;
        };
        let m = matches.entry(n).or_insert(Match::Unknown);
        *m = (*m).max(classify(lower.trim_start_matches("->")).max(eac_shape(line)));
        let bad = lower.starts_with("suspicious position")
            || ((lower.starts_with("read error")
                || lower.starts_with("skipped (treated as error)")
                || lower.starts_with("damaged sector count")
                || lower.starts_with("inconsistency in error sectors"))
                && positive_count(&lower));
        if bad {
            errors.insert(n, true);
        }
    }
    log.tracks = matches.len() as u32;
    for m in matches.values() {
        match m {
            Match::Accurate => log.accurate += 1,
            Match::NotFound => log.not_found += 1,
            Match::Inaccurate => log.inaccurate += 1,
            Match::Unknown => {}
        }
    }
    log.errors = errors.len() as u32;
    for (n, m) in &matches {
        let mut reasons = Vec::new();
        if *m == Match::Inaccurate {
            reasons.push("AccurateRip mismatch");
        }
        if errors.contains_key(n) {
            reasons.push("read errors");
        }
        if !reasons.is_empty() {
            log.problems
                .push(format!("Track {n}: {}", reasons.join(", ")));
        }
    }
    log.status = if log.errors > 0 || log.reported_errors {
        PROBLEM
    } else if log.tracks > 0 && log.accurate == log.tracks {
        ACCURATE
    } else {
        UNVERIFIED
    };
    Some(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EAC: &str = "Exact Audio Copy V1.6 from 23. October 2020\r
\r
EAC extraction logfile from 1. January 2021, 12:00\r
\r
Generated Artist / Generated Album\r
\r
Used drive  : GENERATED DRIVE   Adapter: 1  ID: 0\r
\r
Read mode               : Secure\r
\r
Track  1\r
\r
     Filename C:\\Rips\\01.wav\r
     Track quality 100.0 %\r
     Accurately ripped (confidence 5)  [ABCDEF12]  (AR v2)\r
     Copy OK\r
\r
Track  2\r
\r
     Filename C:\\Rips\\02.wav\r
     Accurately ripped (confidence 4)  [12345678]  (AR v2)\r
     Copy OK\r
\r
All tracks accurately ripped\r
\r
No errors occurred\r
\r
End of status report\r
\r
==== Log checksum 0123456789ABCDEF ====\r
";

    fn utf16(text: &str) -> Vec<u8> {
        let mut out = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            out.extend(unit.to_le_bytes());
        }
        out
    }

    #[test]
    fn clean_eac_log_in_utf16_is_accurate() {
        let log = parse("rip.log", &utf16(EAC)).unwrap();
        assert_eq!(log.ripper, "EAC");
        assert_eq!(log.drive, "GENERATED DRIVE");
        assert_eq!(log.secure, Some(true));
        assert_eq!((log.tracks, log.accurate, log.errors), (2, 2, 0));
        assert!(log.checksum && !log.reported_errors);
        assert_eq!(log.status, ACCURATE);
    }

    #[test]
    fn eac_errors_and_unverified_tracks_are_problems() {
        let text = EAC
            .replace(
                "     Accurately ripped (confidence 4)  [12345678]  (AR v2)\r\n",
                "     Suspicious position 0:02:20\r\n     Cannot be verified as accurate (confidence 3)  [1], AccurateRip returned [2]  (AR v2)\r\n",
            )
            .replace("All tracks accurately ripped", "Some tracks could not be verified as accurate")
            .replace("No errors occurred", "There were errors");
        let log = parse("rip.log", text.as_bytes()).unwrap();
        assert_eq!(
            (log.tracks, log.accurate, log.inaccurate, log.errors),
            (2, 1, 1, 1)
        );
        assert!(log.reported_errors);
        assert_eq!(log.problems, ["Track 2: AccurateRip mismatch, read errors"]);
        assert_eq!(log.status, PROBLEM);
    }

    #[test]
    fn accuraterip_mismatch_alone_is_not_a_problem() {
        let text = EAC.replace(
            "Accurately ripped (confidence 4)  [12345678]  (AR v2)",
            "Cannot be verified as accurate (confidence 3)  [1], AccurateRip returned [2]  (AR v2)",
        );
        let log = parse("rip.log", text.as_bytes()).unwrap();
        assert_eq!((log.inaccurate, log.errors), (1, 0));
        assert_eq!(log.problems, ["Track 2: AccurateRip mismatch"]);
        assert_eq!(log.status, UNVERIFIED);
    }

    #[test]
    fn tracks_missing_from_accuraterip_are_unverified() {
        let text = EAC
            .replace(
                "     Accurately ripped (confidence 4)  [12345678]  (AR v2)\r\n",
                "     Track not present in AccurateRip database\r\n",
            )
            .replace(
                "Read mode               : Secure",
                "Read mode               : Burst",
            );
        let log = parse("rip.log", text.as_bytes()).unwrap();
        assert_eq!((log.accurate, log.not_found), (1, 1));
        assert_eq!(log.secure, Some(false));
        assert_eq!(log.status, UNVERIFIED);
    }

    #[test]
    fn eac_range_rip_uses_its_accuraterip_summary() {
        let text = "Exact Audio Copy V1.6 from 23. October 2020\n\nRange status and errors\n\nSelected range\n\n     Copy OK\n\nAccurateRip summary\n\nTrack  1  accurately ripped (confidence 5)  [A]  (AR v2)\nTrack  2  not present in database\n\nNo errors occurred\n";
        let log = parse("range.log", text.as_bytes()).unwrap();
        assert_eq!((log.tracks, log.accurate, log.not_found), (2, 1, 1));
        assert_eq!(log.status, UNVERIFIED);
    }

    const XLD: &str = "X Lossless Decoder version 20230627 (156.0)

XLD extraction logfile from 2021-01-01 12:00:00 +0000

Used drive : GENERATED XLD DRIVE (revision 1.00)
Ripper mode             : XLD Secure Ripper

AccurateRip Summary (DiscID: 000-000-000)
    Track 01 : OK (A1, v1+v2, confidence 5/5)
    Track 02 : OK (A2, v2, confidence 3/3)
        ->All tracks accurately ripped.

All Tracks
    Statistics
        Read error                           : 0

Track 01
    Filename : /rips/01.flac
    AccurateRip v1 signature : 0
        ->Accurately ripped (v1+v2, confidence 5/5)
    Statistics
        Read error                           : 0
        Skipped (treated as error)           : 0
        Damaged sector count                 : 0

Track 02
    Filename : /rips/02.flac
    AccurateRip v2 signature : 0
        ->Accurately ripped (v2, confidence 3/3)
    Statistics
        Read error                           : 0
        Damaged sector count                 : 0

No errors occurred
End of status report

-----BEGIN XLD SIGNATURE-----
X
-----END XLD SIGNATURE-----
";

    #[test]
    fn clean_xld_log_is_accurate() {
        let log = parse("rip.log", XLD.as_bytes()).unwrap();
        assert_eq!(log.ripper, "XLD");
        assert_eq!(log.secure, Some(true));
        assert_eq!((log.tracks, log.accurate, log.errors), (2, 2, 0));
        assert!(log.checksum);
        assert_eq!(log.status, ACCURATE);
    }

    #[test]
    fn xld_read_errors_and_mismatches_are_problems() {
        let text = XLD
            .replace("    Track 02 : OK (A2, v2, confidence 3/3)", "    Track 02 : NG")
            .replacen(
                "        ->Accurately ripped (v2, confidence 3/3)\n    Statistics\n        Read error                           : 0",
                "        ->Rip may not be accurate.\n    Statistics\n        Read error                           : 3",
                1,
            );
        let log = parse("rip.log", text.as_bytes()).unwrap();
        assert_eq!((log.accurate, log.inaccurate, log.errors), (1, 1, 1));
        assert_eq!(log.status, PROBLEM);
    }

    /// The English log with every phrase replaced by made-up words, as a translated EAC writes it.
    fn translated(text: &str) -> String {
        [
            (
                "Exact Audio Copy V1.6 from 23. October 2020",
                "Exact Audio Copy V1.6 vom 23. Oktober 2020",
            ),
            ("EAC extraction logfile from", "EAC Zorblatt vom"),
            ("Used drive  :", "Gebruikt loopwerk  :"),
            (
                "Read mode               : Secure",
                "Lesemodus               : Sicher",
            ),
            ("Track  ", "Titel  "),
            ("Filename", "Dateiname"),
            ("Track quality", "Titelqualitaet"),
            (
                "Accurately ripped (confidence",
                "Genau gerippt (Zuverlaessigkeit",
            ),
            (
                "Cannot be verified as accurate (confidence",
                "Unpruefbar (Zuverlaessigkeit",
            ),
            ("AccurateRip returned", "AccurateRip lieferte"),
            (
                "Track not present in AccurateRip database",
                "Titel fehlt in der AccurateRip-Datenbank",
            ),
            ("Copy OK", "Kopie OK"),
            ("All tracks accurately ripped", "Alle Titel genau gerippt"),
            ("No errors occurred", "Keine Fehler aufgetreten"),
            ("End of status report", "Ende des Statusberichts"),
            ("Log checksum", "Log-Pruefsumme"),
        ]
        .iter()
        .fold(text.to_owned(), |t, (en, other)| t.replace(en, other))
    }

    #[test]
    fn translated_eac_log_reads_accuraterip_results() {
        let text = translated(EAC);
        assert!(!text.contains("Track"), "every English phrase replaced");
        let log = parse("rip.log", &utf16(&text)).unwrap();
        assert_eq!(log.ripper, "EAC");
        assert_eq!(log.drive, "GENERATED DRIVE");
        assert_eq!((log.tracks, log.accurate, log.errors), (2, 2, 0));
        assert!(log.checksum);
        assert_eq!(log.status, ACCURATE);

        let mismatch = translated(&EAC.replace(
            "Accurately ripped (confidence 4)  [12345678]  (AR v2)",
            "Cannot be verified as accurate (confidence 3)  [1], AccurateRip returned [2]  (AR v2)",
        ));
        let log = parse("rip.log", mismatch.as_bytes()).unwrap();
        assert_eq!((log.accurate, log.inaccurate), (1, 1));
        assert_eq!(log.status, UNVERIFIED);

        let missing = translated(&EAC.replace(
            "     Accurately ripped (confidence 4)  [12345678]  (AR v2)\r\n",
            "     Track not present in AccurateRip database\r\n",
        ));
        let log = parse("rip.log", missing.as_bytes()).unwrap();
        assert_eq!((log.accurate, log.not_found), (1, 1));
        assert_eq!(log.status, UNVERIFIED);
    }

    #[test]
    fn translated_range_rip_reads_its_summary() {
        let text = "Exact Audio Copy V1.6 vom 23. Oktober 2020\n\nBereich\n\n     Kopie OK\n\nAccurateRip-Zusammenfassung\n\nTitel  1  genau gerippt (Zuverlaessigkeit 5)  [A]  (AR v2)\nTitel  2  unpruefbar (Zuverlaessigkeit 2)  [B], AccurateRip lieferte [C]  (AR v2)\n";
        let log = parse("range.log", text.as_bytes()).unwrap();
        assert_eq!((log.tracks, log.accurate, log.inaccurate), (2, 1, 1));
    }

    #[test]
    fn other_text_files_are_not_rip_logs() {
        assert!(parse("notes.log", b"Some other program log\nTrack 1\n").is_none());
        assert!(parse("empty.log", b"").is_none());
    }
}
