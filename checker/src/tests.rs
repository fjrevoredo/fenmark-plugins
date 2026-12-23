use super::*;
use tempfile::TempDir;

const HEADER: &str = "// @id: demo\n// @name: Demo\n// @type: import\n// @extensions: txt\n\
    // @version: 1.0.0\n// @author: Ada\n// @description: Text\n\
    // @homepage: https://example.com\n// @min_app_version: 0.11.0\n";
const BODY: &str = "fn parse(c) { if c == \"bad\" { throw \"Wrong file\"; } \
    [#{ date: \"2026-01-02\", title: c, text: \"<p>x</p><script>y</script>\" }] }";

/// A valid plugin folder with one sample.
fn plugin() -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("demo");
    fs::create_dir_all(folder.join("samples/basic")).unwrap();
    put(&folder, "demo.rhai", &format!("{HEADER}{BODY}"));
    put(&folder, "README.md", "# Demo");
    put(&folder, "samples/basic/input.txt", "Title");
    check_plugin(&folder, true).unwrap();
    (root, folder)
}

fn put(folder: &Path, name: &str, text: &str) {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The error after one file of a valid plugin got this text.
fn error_with(name: &str, text: &str) -> String {
    let (_root, folder) = plugin();
    put(&folder, name, text);
    check_plugin(&folder, false).unwrap_err()
}

fn assert_error(name: &str, text: &str, expected: &str) {
    let error = error_with(name, text);
    assert!(error.contains(expected), "'{expected}' is not in: {error}");
}

#[test]
fn a_valid_plugin_passes_and_its_result_is_the_stored_html() {
    let (_root, folder) = plugin();
    assert_eq!(check_plugin(&folder, false), Ok(1));
    let expected = read(&folder.join("samples/basic/expected.json")).unwrap();
    let entries: Vec<SampleEntry> = serde_json::from_str(&expected).unwrap();
    assert_eq!(entries[0].title, "Title");
    assert_eq!(entries[0].text, "<p>x</p>");
}

#[test]
fn every_header_key_is_required() {
    for line in HEADER.lines() {
        let source = format!("{HEADER}{BODY}").replace(&format!("{line}\n"), "");
        let key = line.split([' ', ':']).nth(1).unwrap();
        assert_error("demo.rhai", &source, key);
    }
}

#[test]
fn a_bad_header_or_script_is_refused() {
    let script = format!("{HEADER}{BODY}");
    for (from, to, expected) in [
        ("@id: demo", "@id: other", "folder name"),
        ("version: 0.11.0", "version: 0.10.1", "0.11.0 or later"),
        ("version: 0.11.0", "version: 0.10.100", "0.11.0 or later"),
        ("version: 0.11.0", "version: 9.0.0", "needs Fenmark 9.0.0"),
        (
            "extensions: txt",
            "extensions: txt, ../evil",
            "'/evil' is not",
        ),
        ("extensions: txt", "extensions: txt, *", "'*' is not"),
        ("\nfn", "\n// comment\rfn", "carriage return"),
        ("title: c", "title: \"\u{e0041}\"", "U+E0041"),
        ("title: c", "title: \"\u{3164}\"", "U+3164"),
        ("fn parse", "fn other", "no function 'parse'"),
        ("fn parse(c) {", "fn parse(c) { eval(c);", "has an error"),
        ("title: c", "title: \"\u{202e}\"", "U+202E"),
        ("2026-01-02", "2026-02-30", "invalid date"),
    ] {
        assert!(script.contains(from), "{from}");
        assert_error("demo.rhai", &script.replace(from, to), expected);
    }
}

#[test]
fn unexpected_and_missing_files_are_refused() {
    assert_error("other.rhai", "", "unexpected file 'other.rhai'");
    assert_error("samples/basic/notes.md", "", "unexpected file 'notes.md'");
    assert_error("samples/loose.txt", "", "not a folder");
    assert_error("samples/Basic Case/input.txt", "", "for the folder name");
    assert_error("README.md", " ", "README.md is empty");
    for (name, expected) in [
        ("README.md", "README.md"),
        ("demo.rhai", "demo.rhai"),
        ("samples/basic/input.txt", "no input.txt"),
        ("samples/basic/expected.json", "Actual result:\n[\n"),
    ] {
        let (_root, folder) = plugin();
        fs::remove_file(folder.join(name)).unwrap();
        let error = check_plugin(&folder, false).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn a_different_result_is_refused() {
    assert_error("samples/basic/expected.json", "[]\n", "not equal");
}

#[test]
fn a_sample_can_expect_an_error() {
    let (_root, folder) = plugin();
    put(&folder, "samples/bad/input.txt", "bad");
    put(&folder, "samples/bad/expected-error.txt", "Wrong file\n");
    assert_eq!(check_plugin(&folder, false), Ok(2));

    put(&folder, "samples/bad/expected-error.txt", "Other");
    let error = check_plugin(&folder, false).unwrap_err();
    assert!(error.contains("another error"), "{error}");

    put(&folder, "samples/bad/input.txt", "good");
    let error = check_plugin(&folder, false).unwrap_err();
    assert!(error.contains("succeeded"), "{error}");

    // A plugin with only failing samples shows nothing that works.
    put(&folder, "samples/bad/input.txt", "bad");
    put(&folder, "samples/bad/expected-error.txt", "Wrong file");
    fs::remove_dir_all(folder.join("samples/basic")).unwrap();
    let error = check_plugin(&folder, false).unwrap_err();
    assert!(error.contains("at least one sample"), "{error}");
}

#[test]
fn entries_that_the_app_does_not_store_are_left_out() {
    let (_root, folder) = plugin();
    let script = format!("{HEADER}{BODY}").replace("<p>x</p>", "");
    put(&folder, "demo.rhai", &script);
    put(&folder, "samples/basic/input.txt", "");
    put(&folder, "samples/basic/expected.json", "[]\n");
    assert_eq!(check_plugin(&folder, false), Ok(1));
}

#[test]
fn windows_line_ends_are_accepted() {
    let (_root, folder) = plugin();
    let script = format!("{HEADER}{BODY}").replace('\n', "\r\n");
    put(&folder, "demo.rhai", &script);
    assert_eq!(check_plugin(&folder, false), Ok(1));
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_refused() {
    let (root, folder) = plugin();
    let link = root.path().join("link");
    std::os::unix::fs::symlink(&folder, &link).unwrap();
    let error = check_plugin(&link, false).unwrap_err();
    assert!(error.contains("'link' is not a folder"), "{error}");

    fs::remove_file(folder.join("README.md")).unwrap();
    std::os::unix::fs::symlink(folder.join("demo.rhai"), folder.join("README.md")).unwrap();
    let error = check_plugin(&folder, false).unwrap_err();
    assert!(error.contains("not a normal file"), "{error}");
}
