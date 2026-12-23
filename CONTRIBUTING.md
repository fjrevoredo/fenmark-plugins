# Contributing

A plugin belongs here if it imports or exports journal entries, is free, and works without a network connection. For the script contract, the helper functions and the sandbox limits, read the [plugin guide](https://github.com/fjrevoredo/mini-diarium/blob/master/docs/user-plugins/USER_PLUGIN_GUIDE.md).

## License terms

- All content of this repository has the [MIT license](LICENSE).
- When you open a pull request, you agree that your contribution has this license, and you confirm that you have the right to submit it. You keep your copyright.
- If you use code of another project, its license must permit this. Name the project and its license in a comment of the script.

## Add a plugin

Make one folder. Its name is the `@id` of the plugin: lowercase letters, digits and hyphens.

```
plugins/my-plugin/
  my-plugin.rhai
  README.md
  samples/
    basic/
      input.txt        what the plugin reads
      expected.json    what must come out
```

No other files are permitted. For the names of the sample folders, use lowercase letters, digits and hyphens.

**Header.** All of these lines are required:

```
// @id: my-plugin
// @name: My Plugin
// @type: import
// @extensions: txt
// @version: 1.0.0
// @author: Your name or pseudonym
// @description: One sentence.
// @homepage: https://github.com/fjrevoredo/fenmark-plugins/tree/main/plugins/my-plugin
// @min_app_version: 0.11.0
```

`@min_app_version` must be 0.11.0 or later, because older versions do not have all sandbox protections.

**README.** Tell the user which app and which layout the plugin supports, what is lost, and what you tested it with (a real export or only invented files).

**Samples.** You need at least one sample with a result. The text must be invented: never submit real diary text, not even your own.

| Type | Input | Expected result |
|---|---|---|
| Import | `input.<extension>` | `expected.json`: the entries that Fenmark stores, after it cleaned the HTML and removed empty entries |
| Export | `input.json`: a list of entries with `date`, `title` and `text` | `expected.<extension>` |

To show that the plugin refuses a bad file, add a sample with `expected-error.txt` in place of the expected result. It contains a part of the error message.

Also add your plugin to the table in the main [README](README.md).

## Run the checks

You need [Rust](https://rustup.rs). The first run downloads and compiles Fenmark's plugin loader, so it takes some minutes.

```
cargo run                  # check all plugins
cargo run -- --update      # write the expected results, then read them
```

The checks also run on each pull request. If you cannot install Rust, open the pull request without the expected result: the failed check shows the actual result.

## Update a plugin

Change the script, increase `@version`, and update the samples. An update gets the same review as a new plugin.

## Review checklists

The maintainer approves a pull request only when each point is true. The checks cannot find these problems.

**All plugins**

- The code is readable: no encoded text, no misleading names, no unused code.
- The script does what its description and README say, and nothing more.
- The samples show the important cases and contain only invented text.
- `@version` is higher than in the merged version, if there is one.
- `@name` and `@author` do not imitate another plugin or person.
- The error messages do not contain more journal text than necessary.

**Import plugins**

- The script creates only clean HTML and escapes `&`, `<` and `>` in plain text.
- Dates come from the file. A date that cannot be read stops the import. It is not guessed or skipped silently.
- The script adds no links and no text that is not in the file, except notes about content that it leaves out.
- The README tells the user about content that is lost.

**Export plugins**

These plugins read the journal, so be strict.

- The script adds nothing to the output that can send data when a person opens the file: no remote images, styles or fonts, scripts, forms, redirects, or links that contain journal text.
- In HTML output, text from entries is escaped or stays valid HTML.
- In CSV and other spreadsheet formats, text that starts with `=`, `+`, `-`, `@`, a tab or a carriage return cannot run as a formula.

## For the maintainer

- The default branch is protected by [`.github/ruleset.json`](.github/ruleset.json). To apply it to a new repository: `gh api repos/OWNER/REPO/rulesets --input .github/ruleset.json`.
- GitHub does not let you approve your own pull request, so the ruleset lets an admin bypass it when merging a pull request. The bypass skips the checks too: merge only when they are green.
- Runs for external contributors wait for your approval. Before you approve one, look at the changed files: a plugin must change only its folder in `plugins/` and the table in `README.md`. A change to `checker/`, `.github/` or the Cargo files runs new code.
- To test against a newer Fenmark, change `rev` in `checker/Cargo.toml` and `APP_VERSION` in `checker/src/main.rs` together.
