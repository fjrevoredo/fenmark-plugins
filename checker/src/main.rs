//! Checks every plugin in `plugins/` with the loader and the sandbox of Fenmark.
//!
//! `cargo run` checks. `cargo run -- --update` writes the expected results of the samples.

use mini_diarium_core::db::{
    create_database_auto, insert_entry_with_images, DatabaseConnection, DiaryEntry,
};
use mini_diarium_core::export::{run_export, ExportJournal, ExportRequest};
use mini_diarium_core::import::{collect_entries, EntrySink, ImportReader};
use mini_diarium_core::job::JobControl;
use mini_diarium_core::plugin::rhai_loader::{build_registry, validate_script};
use mini_diarium_core::plugin::{
    ExportPlugin, ImportPlugin, PluginDetails, PluginInfo, PluginKind, PluginRegistry,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};

/// The Fenmark version that the pinned `mini-diarium-core` belongs to.
const APP_VERSION: &str = "0.11.0";

/// The highest version number before 0.11.0. These versions do not have all sandbox fixes and do
/// not clean imported HTML, so no plugin of the catalog may accept them.
const LAST_UNSAFE_VERSION: &str = "0.10.4294967295";

const EXPECTED_ERROR: &str = "expected-error.txt";

type Check<T = ()> = Result<T, String>;

/// An entry in `input.json` of an export sample and in `expected.json` of an import sample.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SampleEntry {
    date: String,
    title: String,
    text: String,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let update = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => false,
        ["--update"] => true,
        _ => {
            eprintln!("Usage: cargo run [-- --update]");
            return ExitCode::FAILURE;
        }
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins");
    let mut failed = false;
    let folders = match list(&root) {
        Ok(folders) if !folders.is_empty() => folders,
        Ok(_) => {
            eprintln!("No plugins found");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    for folder in folders {
        match check_plugin(&folder, update) {
            Ok(samples) => println!("ok    {} ({samples} samples)", name_of(&folder)),
            Err(e) => {
                failed = true;
                eprintln!("FAIL  {}: {e}", name_of(&folder));
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Checks one plugin folder and returns the number of its samples.
///
/// Folder names are unique and equal to `@id`, so each `@id` is unique too.
fn check_plugin(folder: &Path, update: bool) -> Check<usize> {
    require_folder(folder)?;
    let id = name_of(folder);
    let script_name = format!("{id}.rhai");
    for path in list(folder)? {
        match name_of(&path).as_str() {
            "README.md" => require_file(&path)?,
            "samples" => require_folder(&path)?,
            name if name == script_name => require_file(&path)?,
            other => return Err(format!("unexpected file '{other}'")),
        }
    }
    let readme = read(&folder.join("README.md"))?;
    if readme.trim().is_empty() {
        return Err("README.md is empty".into());
    }
    let source = read(&folder.join(&script_name))?;
    let plugin = check_script(&source, &id)?;

    // The registry gives access to the plugin in the same way as in the app.
    let install = tempfile::tempdir().map_err(|e| e.to_string())?;
    write(&install.path().join(&script_name), &source)?;
    let registry = build_registry(install.path(), APP_VERSION);
    if let Some(failure) = registry.failures().first() {
        return Err(failure.reason.to_string());
    }

    let samples = list(&folder.join("samples"))?;
    let mut successes = 0;
    for sample in &samples {
        let is_success = check_sample(sample, &plugin, &registry, update)
            .map_err(|e| format!("sample '{}': {e}", name_of(sample)))?;
        successes += usize::from(is_success);
    }
    if successes == 0 {
        return Err("at least one sample must have an expected result".into());
    }
    Ok(samples.len())
}

fn check_script(source: &str, folder_name: &str) -> Check<PluginDetails> {
    // The script language ends a comment at a single carriage return, but editors and the code
    // view of GitHub do not all show a new line there.
    if source.replace("\r\n", "\n").contains('\r') {
        return Err("the script has a carriage return without a line feed".into());
    }
    if let Some(c) = source.chars().find(|c| is_hidden(*c)) {
        return Err(format!(
            "the script has the invisible character U+{:04X}. Write it as an escape",
            c as u32
        ));
    }
    let valid = validate_script(source, folder_name, APP_VERSION).map_err(|e| e.to_string())?;
    let info = &valid.plugin.info;
    for (key, missing) in [
        ("id", !valid.has_declared_id),
        ("extensions", info.file_extensions.is_empty()),
        ("version", info.version.is_none()),
        ("author", info.author.is_none()),
        ("description", info.description.is_none()),
        ("homepage", info.homepage.is_none()),
        ("min_app_version", info.min_app_version.is_none()),
    ] {
        if missing {
            return Err(format!("the header has no @{key}"));
        }
    }
    if let Some(bad) = info.file_extensions.iter().find(|e| !is_simple_name(e)) {
        return Err(format!(
            "the extension '{bad}' is not valid. Use lowercase letters, digits and hyphens"
        ));
    }
    if info.id != format!("rhai:{folder_name}") {
        return Err("the folder name and @id are different".into());
    }
    if validate_script(source, folder_name, LAST_UNSAFE_VERSION).is_ok() {
        return Err("@min_app_version must be 0.11.0 or later".into());
    }
    Ok(valid.plugin)
}

/// Lowercase letters, digits and hyphens: safe in a file name on every system.
fn is_simple_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Characters that make a script look different from what it does: controls, text direction,
/// zero width, and blanks that are not a space. The app marks the same characters in its script
/// view (`src/lib/untrusted-text.ts`).
fn is_hidden(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
            | '\u{fe00}'..='\u{fe0d}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Returns whether the sample expects a result, and not an error.
fn check_sample(
    sample: &Path,
    plugin: &PluginDetails,
    registry: &PluginRegistry,
    update: bool,
) -> Check<bool> {
    require_folder(sample)?;
    if !is_simple_name(&name_of(sample)) {
        return Err("use lowercase letters, digits and hyphens for the folder name".into());
    }
    let extensions = &plugin.info.file_extensions;
    let (input_names, expected_names) = match plugin.kind {
        PluginKind::Import => (with_stem("input", extensions), vec!["expected.json".into()]),
        PluginKind::Export => (vec!["input.json".into()], with_stem("expected", extensions)),
    };
    let (mut input, mut expected, mut expected_error) = (None, None, None);
    for path in list(sample)? {
        require_file(&path)?;
        let name = name_of(&path);
        let slot = if input_names.contains(&name) {
            &mut input
        } else if expected_names.contains(&name) {
            &mut expected
        } else if name == EXPECTED_ERROR {
            &mut expected_error
        } else {
            return Err(format!("unexpected file '{name}'"));
        };
        if slot.replace(path).is_some() {
            return Err("more than one input or expected file".into());
        }
    }
    let input = input.ok_or_else(|| format!("no {}", input_names.join(" or ")))?;
    let result = run(plugin, registry, &read(&input)?)?;

    if let Some(path) = expected_error {
        if expected.is_some() {
            return Err(format!("{EXPECTED_ERROR} and an expected result"));
        }
        let part = read(&path)?;
        if part.trim().is_empty() {
            return Err(format!("{EXPECTED_ERROR} is empty"));
        }
        return match result {
            Ok(_) => Err("an error was expected, but the plugin succeeded".into()),
            Err(e) if e.contains(part.trim()) => Ok(false),
            Err(e) => Err(format!("another error was expected. Actual error: {e}")),
        };
    }

    let actual = result?;
    if update {
        let path = expected.unwrap_or_else(|| sample.join(&expected_names[0]));
        write(&path, &actual)?;
        return Ok(true);
    }
    let expected = expected.ok_or_else(|| {
        let names = expected_names.join(" or ");
        format!("no {names}. Actual result:\n{actual}")
    })?;
    if read(&expected)? != actual {
        return Err(format!(
            "the result is not equal to {}. Actual result:\n{actual}",
            name_of(&expected)
        ));
    }
    Ok(true)
}

/// Runs the plugin. The outer error is a mistake in the sample, the inner one is the plugin's.
fn run(plugin: &PluginDetails, registry: &PluginRegistry, input: &str) -> Check<Check<String>> {
    let id = &plugin.info.id;
    match plugin.kind {
        PluginKind::Import => {
            let importer = registry.find_importer(id).ok_or("not loaded")?;
            // The import path of the app: it cleans each entry and drops the empty ones.
            let entries = collect_entries(importer.as_ref(), ImportReader::from_bytes(input));
            Ok(entries.map(|entries| {
                let entries: Vec<_> = entries.into_iter().map(SampleEntry::from).collect();
                let json = serde_json::to_string_pretty(&entries).expect("strings only");
                json + "\n"
            }))
        }
        PluginKind::Export => {
            let exporter = registry.find_exporter(id).ok_or("not loaded")?;
            let entries: Vec<SampleEntry> =
                serde_json::from_str(input).map_err(|e| format!("input.json: {e}"))?;
            // The same check as for an import: the input must be entries that Fenmark can store.
            let given = Given(entries.into_iter().map(DiaryEntry::from).collect());
            let entries = collect_entries(&given, ImportReader::from_bytes(""))?;
            export(exporter.as_ref(), &entries)
        }
    }
}

/// An importer that gives fixed entries.
struct Given(Vec<DiaryEntry>);

impl ImportPlugin for Given {
    fn info(&self) -> PluginInfo {
        PluginInfo::default()
    }

    fn import(&self, _input: ImportReader, sink: EntrySink) -> Result<(), String> {
        self.0.iter().try_for_each(|entry| sink.add(entry.clone()))
    }
}

/// The journal of an export sample.
struct SampleJournal(Mutex<DatabaseConnection>);

impl ExportJournal for SampleJournal {
    fn with_journal(
        &self,
        step: &mut dyn FnMut(&DatabaseConnection) -> Result<(), String>,
    ) -> Result<(), String> {
        step(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn check_destination(&self, _path: &Path) -> Result<(), String> {
        Ok(())
    }
}

/// Exports the entries from a temporary journal, like the app. The outer error is a problem of
/// the checker, the inner one is the plugin's.
fn export(exporter: &dyn ExportPlugin, entries: &[DiaryEntry]) -> Check<Check<String>> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let db = create_database_auto(dir.path().join("sample.db"), &[0; 32])?;
    for entry in entries {
        insert_entry_with_images(&db, entry)?;
    }
    let file = dir.path().join("export");
    let request = ExportRequest {
        file: &file,
        date_from: None,
        date_to: None,
    };
    let journal = Arc::new(SampleJournal(Mutex::new(db)));
    match run_export(exporter, &request, journal, Arc::new(JobControl::default())) {
        Ok(_) => read(&file).map(Ok),
        Err(e) => Ok(Err(e)),
    }
}

impl From<DiaryEntry> for SampleEntry {
    fn from(entry: DiaryEntry) -> Self {
        Self {
            date: entry.date,
            title: entry.title,
            text: entry.text,
        }
    }
}

impl From<SampleEntry> for DiaryEntry {
    fn from(entry: SampleEntry) -> Self {
        let time = format!("{}T12:00:00Z", entry.date);
        Self {
            id: 0,
            date: entry.date,
            title: entry.title,
            text: entry.text,
            word_count: 0, // prepare_entries counts the words
            date_created: time.clone(),
            date_updated: time,
            metadata: None,
            locked: false,
        }
    }
}

fn with_stem(stem: &str, extensions: &[String]) -> Vec<String> {
    extensions.iter().map(|e| format!("{stem}.{e}")).collect()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The content of a folder, sorted by name.
fn list(folder: &Path) -> Check<Vec<PathBuf>> {
    let in_folder = |e: std::io::Error| format!("folder '{}': {e}", name_of(folder));
    let mut paths = fs::read_dir(folder)
        .map_err(in_folder)?
        .map(|item| item.map(|item| item.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(in_folder)?;
    paths.sort();
    Ok(paths)
}

/// Refuses symbolic links, which could point to a file outside the plugin.
fn require_file(path: &Path) -> Check {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(()),
        _ => Err(format!("'{}' is not a normal file", name_of(path))),
    }
}

fn require_folder(path: &Path) -> Check {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(()),
        _ => Err(format!("'{}' is not a folder", name_of(path))),
    }
}

fn read(path: &Path) -> Check<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", name_of(path)))
}

fn write(path: &Path, text: &str) -> Check {
    fs::write(path, text).map_err(|e| format!("{}: {e}", name_of(path)))
}

#[cfg(test)]
mod tests;
