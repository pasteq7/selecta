//! Pure folder- and file-name parsing: disc and bonus folders, album-title cleanup,
//! "03 - Title" track numbers and vinyl positions. No filesystem or database access.

use super::*;

pub(super) fn edition_folder(relative: &str) -> String {
    let mut parts: Vec<_> = relative.split('/').collect();
    if parts.last().is_some_and(|last| {
        disc_number(last).is_some() || (parts.len() > 1 && bonus_designation(&fold(last)))
    }) {
        parts.pop();
    }
    parts.join("/")
}
/// "Bonus", "Bonus Tracks", "Bonus CD 2", "(Bonus Track Version)": a part of the album, not a release.
fn bonus_designation(normalized: &str) -> bool {
    let name = without_codec(normalized.trim()).trim_matches(['(', ')', '[', ']', ' ']);
    let mut words = name
        .split(|c: char| c.is_whitespace() || ['-', '_', ':', '.'].contains(&c))
        .filter(|w| !w.is_empty());
    words.next() == Some("bonus")
        && words.all(|w| {
            [
                "track", "tracks", "disc", "disk", "cd", "cds", "material", "songs", "version",
            ]
            .contains(&w)
                || w.chars().all(|c| c.is_ascii_digit())
        })
}
pub(super) fn folder_disc_number(relative: &str) -> Option<u32> {
    relative.rsplit('/').next().and_then(disc_number)
}
fn without_codec(name: &str) -> &str {
    if name.ends_with([')', ']']) {
        if let Some((base, suffix)) = name.rsplit_once(['(', '[']) {
            if [
                "flac", "mp3", "wav", "ape", "ogg", "opus", "m4a", "aac", "aiff", "wv", "alac",
                "dsd", "dsf", "dff",
            ]
            .contains(&suffix.trim_end_matches([')', ']']))
            {
                return base.trim_end();
            }
        }
    }
    name
}
pub(super) fn disc_number(raw: &str) -> Option<u32> {
    let normalized = fold(raw);
    let name = without_codec(normalized.trim());
    for (at, _) in name.char_indices() {
        if at > 0 && !name[..at].ends_with([' ', '-', '_', ':', '–', '—', '(', '[']) {
            continue;
        }
        if let Some(number) =
            disc_designation(name[at..].trim().trim_matches(['(', ')', '[', ']']), true)
        {
            return Some(number);
        }
    }
    None
}
fn number_prefix(raw: &str) -> Option<(u32, &str)> {
    let end = raw.find(|c: char| !c.is_ascii_digit()).unwrap_or(raw.len());
    if end == 0 {
        // "Disc One"; the word must end there so "Disc Ones" or "CD Tenor" stay titles.
        return [
            "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        ]
        .iter()
        .zip(1..)
        .find_map(|(word, n)| {
            raw.strip_prefix(word)
                .filter(|rest| !rest.starts_with(char::is_alphanumeric))
                .map(|rest| (n, rest))
        });
    }
    Some((
        raw[..end].parse::<u32>().ok().filter(|n| *n > 0)?,
        &raw[end..],
    ))
}
fn disc_designation(name: &str, subtitle: bool) -> Option<u32> {
    let rest = ["volume", "disc", "disk", "cd", "vol"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))?;
    let (number, remainder) = number_prefix(rest.trim_start_matches([' ', '-', '_', '.']))?;
    let mut separated = remainder.starts_with(char::is_whitespace);
    let mut tail = remainder.trim();
    let total = tail
        .strip_prefix("of")
        .filter(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        .or_else(|| tail.strip_prefix('/'));
    if let Some(total) = total {
        let (total, remaining) = number_prefix(total.trim())?;
        if total < number {
            return None;
        }
        separated = remaining.starts_with(char::is_whitespace);
        tail = remaining.trim();
    }
    // "CD 1 [TOCP-71344]": a bracketed catalog/part number belongs to the disc, while
    // "Disc 4 (Deluxe)" stays an edition name.
    let catalog = subtitle
        && separated
        && tail.starts_with(['(', '['])
        && tail.contains(|c: char| c.is_ascii_digit());
    if tail.is_empty()
        || catalog
        || (subtitle
            && (tail.starts_with(['-', '_', ':', '–', '—'])
                || (separated && tail.chars().next().is_some_and(char::is_alphabetic)))
            && !tail.trim_matches([' ', '-', '_', ':', '–', '—']).is_empty())
    {
        Some(number)
    } else {
        None
    }
}
/// Remove only explicit trailing disc or bonus designations, retaining edition subtitles.
pub(super) fn album_title(raw: &str) -> &str {
    let mut title = raw;
    while let Some(shorter) = without_part_suffix(title) {
        title = shorter;
    }
    title
}
fn without_part_suffix(raw: &str) -> Option<&str> {
    const SEPARATORS: [char; 5] = ['-', '–', '—', ',', ':'];
    for (at, _) in raw
        .char_indices()
        .rev()
        .filter(|(_, c)| *c == '(' || *c == '[' || SEPARATORS.contains(c))
    {
        let suffix = raw[at..].trim_start_matches(SEPARATORS).trim_start();
        let normalized = fold(suffix);
        // A subtitle is only unambiguous inside one bracket: "(Disc 2: Live)", not "- Disc 2 - Deluxe".
        let bracketed = normalized.starts_with(['(', '['])
            && normalized.ends_with([')', ']'])
            && normalized[1..].find([')', ']']) == Some(normalized.len() - 2);
        let inner = without_codec(normalized.trim_start_matches(['(', '[']))
            .trim_matches(['(', ')', '[', ']']);
        let part = ["disc", "disk", "cd"]
            .iter()
            .any(|prefix| inner.starts_with(prefix))
            && disc_designation(inner, bracketed).is_some();
        if part || bonus_designation(inner) {
            let title = raw[..at].trim_end_matches([' ', '-', '–', '—', ',', ':']);
            if !title.is_empty() {
                return Some(title);
            }
        }
    }
    None
}
/// "03 - Title", "03. Title", "03_Title", "1-03 Title": the track (and optional disc) number
/// a filename carries when the tags do not. At most three digits, then a separator and a
/// non-empty remainder, so "1979" or "2024 Remaster" are not read as numbers.
pub(super) fn numbered_name(stem: &str) -> Option<(Option<u32>, u32, &str)> {
    fn digits(s: &str) -> Option<(u32, &str)> {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 || n > 3 {
            return None;
        }
        Some((s[..n].parse().ok()?, &s[n..]))
    }
    let sep = |c: char| matches!(c, ' ' | '.' | '-' | '_' | '–' | '—');
    let (first, rest) = digits(stem)?;
    let (disc, track, rest) = match rest.strip_prefix(['-', '.']).and_then(digits) {
        Some((second, after)) if after.starts_with(sep) => (Some(first), second, after),
        _ => (None, first, rest),
    };
    if track == 0 || !rest.starts_with(sep) {
        return None;
    }
    let title = rest.trim_start_matches(sep);
    (!title.is_empty()).then_some((disc.filter(|d| *d > 0), track, title))
}
/// Vinyl positions such as "A1 - Title" or "B2. Title": side letter becomes the disc (A=1,
/// B=2, ...), the number the track on that side.
pub(super) fn vinyl_name(stem: &str) -> Option<(u32, u32, &str)> {
    let mut chars = stem.chars();
    let side = chars.next().filter(char::is_ascii_alphabetic)?;
    let rest = chars.as_str();
    let n = rest.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || n > 2 {
        return None;
    }
    let track: u32 = rest[..n].parse().ok().filter(|t| *t > 0)?;
    let after = &rest[n..];
    let sep = |c: char| matches!(c, ' ' | '.' | '-' | '_' | '–' | '—');
    if !after.starts_with(sep) {
        return None;
    }
    let title = after.trim_start_matches(sep);
    (!title.is_empty()).then_some((
        u32::from(side.to_ascii_uppercase() as u8 - b'A') + 1,
        track,
        title,
    ))
}
