# Fenmark plugins

Reviewed import and export plugins for [Fenmark](https://github.com/fjrevoredo/mini-diarium), a local-only encrypted journal.

Each plugin is one `.rhai` file that you can read. Every new plugin and every update is reviewed as source code before it is merged. This lowers the risk, but it is not a guarantee.

## Plugins

| Plugin | Type | Purpose |
|---|---|---|
| [Plain Text Timeline](plugins/plain-text-timeline) | Export | One text file with all entries |
| [toolittle Tagebuch (RTF)](plugins/toolittle-tagebuch-rtf) | Import | The German RTF export of toolittle Tagebuch |

## Install a plugin

You need Fenmark 0.11.0 or later.

1. Open the folder of the plugin, open its `.rhai` file, and click **Download raw file**.
2. In Fenmark, open **Preferences → Plugins** and click **Install from file…**.
3. Select the file, check the details, and click **Install**.

Fenmark never connects to this repository and cannot tell you about updates. To update, compare the version here with the version in **Preferences → Plugins**, and install the new file.

**An export plugin reads every entry that you export.** An import plugin reads only the file that you select. More: [Fenmark security](https://github.com/fjrevoredo/mini-diarium/blob/master/SECURITY.md#plugins).

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md). Report a harmful plugin as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
