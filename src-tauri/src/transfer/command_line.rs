//! Windows quoting is parsed before URL substitution. No shell interprets the URL.
use super::*;
pub fn parse(raw: &str) -> Result<Vec<String>> {
    if raw.trim().is_empty() || raw.len() > 16384 || raw.chars().any(|c| c.is_control()) {
        return Err("Enter one command line, up to 16 KiB".into());
    }
    let raw: Vec<u16> = raw.trim().encode_utf16().chain(Some(0)).collect();
    let mut count = 0;
    unsafe {
        let argv = windows_sys::Win32::UI::Shell::CommandLineToArgvW(raw.as_ptr(), &mut count);
        if argv.is_null() {
            return Err(err(std::io::Error::last_os_error()));
        }
        let mut result = Vec::new();
        for i in 0..count {
            let word = *argv.add(i as usize);
            let mut n = 0;
            while *word.add(n) != 0 {
                n += 1;
            }
            result.push(String::from_utf16_lossy(std::slice::from_raw_parts(
                word, n,
            )));
        }
        windows_sys::Win32::Foundation::LocalFree(argv.cast());
        if result.is_empty()
            || result[0].trim().is_empty()
            || result.len() > 129
            || result[0].contains('{')
        {
            return Err("Use an executable followed by at most 128 arguments".into());
        }
        Ok(result)
    }
}
pub fn resolve(raw: &str) -> Result<PathBuf> {
    let path = Path::new(raw);
    if path.is_absolute() {
        return programs::executable(path);
    }
    if raw.contains(['\\', '/', ':']) {
        return Err("Use a full executable path or a program name on PATH".into());
    }
    let name = if path.extension().is_none() {
        format!("{raw}.exe")
    } else {
        raw.to_owned()
    };
    for directory in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        if !directory.is_absolute() {
            continue;
        }
        let candidate = directory.join(&name);
        if candidate.is_file() {
            return programs::executable(&candidate);
        }
    }
    Err(format!(
        "Program not found on PATH: {raw}. Use its full quoted .exe path."
    ))
}
pub fn quote(raw: &str) -> String {
    if !raw.is_empty() && !raw.chars().any(|c| c.is_whitespace() || c == '"') {
        return raw.into();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in raw.chars() {
        if c == '\\' {
            slashes += 1;
        } else {
            if c == '"' {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
            } else {
                out.extend(std::iter::repeat_n('\\', slashes));
            }
            slashes = 0;
            out.push(c);
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandDraft {
    pub id: Option<u64>,
    pub label: String,
    pub command_line: String,
    pub directory_choice: Option<u64>,
    pub selected_root: bool,
    pub root_id: Option<i64>,
    pub auto_open: bool,
}
impl Service {
    pub fn save_command(&self, draft: CommandDraft) -> Result<Program> {
        let mut words = parse(&draft.command_line)?;
        let executable = resolve(&words.remove(0))?;
        let choice = self.choice(executable, "executable")?.0;
        self.save_program(ProgramDraft {
            id: draft.id,
            label: draft.label,
            executable_choice: Some(choice),
            arguments: words,
            directory_choice: draft.directory_choice,
            selected_root: draft.selected_root,
            root_id: draft.root_id,
            auto_open: draft.auto_open,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_command_line_round_trip_and_literal_url() {
        let values = [
            "program.exe",
            "",
            "two words",
            "C:\\path with spaces\\",
            "quoted\"value",
            "{url}",
            "--option1",
        ];
        let line = values
            .iter()
            .map(|s| quote(s))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(parse(&line).unwrap(), values);
        let address = "https://example.invalid/a?first=1&literal=$value";
        let parsed = parse("program.exe {url} --option1 \"two words\"").unwrap();
        assert_eq!(
            programs::arguments(&parsed[1..], address),
            [address, "--option1", "two words"]
        );
        assert!(parse("\nprogram.exe").is_err());
        assert!(parse("").is_err());
        assert!(resolve("cmd.exe").is_err());
    }
}
