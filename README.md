# Brain Atlas

Brain Atlas is a desktop app I wrote to look at my own notes. It reads a folder of markdown files and draws every `[[wikilink]]` as an edge in a graph. It also searches the whole folder while I type. It is a single native program written in Rust with egui, and nothing runs in a browser.

![The example vault as a graph, with recently updated pages in the side panel](assets/overview.png)

## What it does

Each page is a dot, coloured by the folder it lives in. Pages in the same top-level folder pull toward each other, so the folders show up as clusters. A link to a page that does not exist stays on the graph as a hollow red node. That is how I find the notes I meant to write and never did.

The search box lists the pages that contain every word I type. Each result shows the line of the page that matched, with the words marked, so I often get the answer without opening anything. Opening a page renders it in the side panel with its links out and its backlinks underneath. With nothing open, the panel lists pages by their `updated` date.

When a file changes, the app reads the folder again within about two seconds. Nodes stay where they were.

## Try it

The repository has an example vault in `examples/vault/`, with 50 pages of notes about a small home lab. All of it is made up.

```sh
cargo run --release -- examples/vault
```

Type `nightly` into the search box, or click the `atlas` node. One link in the example is broken on purpose, so there is a red Missing node to look at.

## First run

Started without a folder, it opens a setup screen. Drop your notes folder on the window, or paste its path and press Enter. That is the whole setup.

![The setup screen](assets/setup.png)

The choice is saved in a one-line text file:

- Windows: `%APPDATA%\brain-atlas\vault.txt`
- Linux: `$XDG_CONFIG_HOME/brain-atlas/vault.txt`, or `~/.config/brain-atlas/vault.txt` when that variable is unset

To look around before you pick a folder, click **Try the example vault**. The example from `examples/vault/` is built into the program, so this also works from a download. Each click writes a fresh copy to an `example` folder next to `vault.txt` and opens it. Without a settings folder, the copy goes to the temp folder. The example is never saved as your folder.

The first time an atlas opens, a short tour points at the search box, the graph, the side panel and the folder path. Enter goes to the next stop, and Esc skips the rest. Once you finish or skip it, an empty `tour-done` file next to `vault.txt` keeps it from starting again. Runs with `--select`, `--query` or `--screenshot` never start it. To see it again, press `?` and click **Take the tour**.

![The first stop of the tour, on the example vault](assets/tour.png)

Next to `vault.txt` there is also a `views` folder, with a small text file for each vault, named by a hash of the vault's path. It remembers which chips are off, whether Index links are on, and the colour of each folder, so a vault opens the way you left it. The example vault gets a file of its own. A run with `--screenshot` neither reads nor writes these files, so a screenshot shows the vault as it is.

To switch to another folder later, click the folder path at the right end of the status bar. If the path is too long to fit, hover over it to see the full path. If the saved folder has moved, the setup screen comes back and says why.

For scripts and shortcuts there is a `VAULT_DIR` argument and a `BRAIN_ATLAS_VAULT` environment variable. The argument wins over the variable, and both win over the saved file. Neither one changes the saved file.

Any folder of markdown with `[[wikilinks]]` works. A vault's colours come from its own top-level folders, as the next section explains.

## What a vault looks like

A vault is a folder of `.md` files, nested as deep as you like. Folders whose names start with a dot, such as `.git` or `.obsidian`, are skipped.

The first folder in a page's path gives the page its colour and its chip in the top bar. Each top-level folder that holds pages gets a colour of its own from a fixed palette, handed out in name order the first time the vault opens. After that a folder keeps its colour, from one run to the next: a new folder takes the first colour that no other folder has, and a folder that goes away frees its colour. A file at the top level is Meta, and a link that points at no file becomes a Missing node. When a vault has more than 13 top-level folders, the 13 with the most pages keep a colour of their own and the pages of the rest are Other.

Frontmatter is optional. It is the block between a first line of `---` and the next `---` line. The app reads flat `key: value` lines and ignores every other key, `type` included:

| Key | What it does |
|---|---|
| `tags` | shown as chips on the page, and searched. `[a, b]` or one bare word |
| `aliases` | other names that a link may use, in the same list form |
| `updated` | a `YYYY-MM-DD` date, which orders the recent list |
| `review` | a number of days, shown as "review every N d" |
| `verify` | a command that checks the page is still true, shown with a copy button |

Wikilinks come in these forms, and can be combined:

- `[[name]]` links to the page whose file is `name.md`, in any folder, as long as only one page has that name.
- `[[folder/name]]` links by path from the vault root.
- `[[name|label]]` reads as `label` in the rendered page. Inside a table, write `[[name\|label]]`, because a bare `|` would end the cell.
- `[[name#heading]]` links to the page. The heading part is dropped.

A target is looked up as a path first, then as a unique file name, then as a unique alias, and then all three again without regard to case. A `.md` suffix in the target is fine. Anything inside a code block or inline code is not a link.

A page's title is its first `# ` heading. Without one, the title is the file name. The summary that shows in lists and in the hover card is the first paragraph that is not a heading or code, as plain text, with a leading `Answers:` removed. Most of my pages have no heading and start with one sentence that says what the page answers, which makes a good summary.

Links from the top-level `index.md` are hidden until you switch on `Index links`. An index links to everything, and those links pull the whole graph into one knot.

## Download

I put x64 downloads for Windows and Linux on the [releases page](https://github.com/YouKnowChatta/brain-atlas/releases). On Windows, unzip the file anywhere and run `brain-atlas.exe`. The exe is not signed, so Windows warns about an unknown publisher the first time you start it.

On Linux, unpack the `.tar.gz` and run `./brain-atlas` from the folder where you unpacked it. Arrows and other symbols need `noto-fonts`. The release also has a `SHA256SUMS.txt` file for both downloads.

## Build and run

You need Rust 1.95 or newer.

### Windows

```powershell
cargo build --release
.\target\release\brain-atlas.exe             # the saved folder, or the setup screen
.\target\release\brain-atlas.exe D:\notes    # this folder
```

The release build is a GUI program, so a double-click opens no console window. When it runs from a terminal, `--check`, `--help` and errors still print there.

The window opens against the right edge of the primary monitor, top-aligned, at 1600x1000 or smaller if that does not fit above the taskbar. I keep my editor on the left half of the screen, and this puts the atlas next to it.

### Linux

On Arch:

```sh
sudo pacman -S --needed rust base-devel noto-fonts
cargo build --release
./target/release/brain-atlas
```

The build includes both X11 and Wayland support. Install `noto-fonts` for arrows and other symbols in the controls and page text. On Linux the window manager decides where the window opens.

### Tests

`cargo test` runs everything. Most tests read a small fixture vault in `tests/fixtures/vault/`, and the UI tests run headless. On Linux the UI tests need `noto-fonts`.

## Keys

| Key | Does |
|---|---|
| `Ctrl K`, `Ctrl F` or `/` | focus the search box. `/` and `F` work unless a text field has focus |
| `Up`, `Down`, `Enter` | move through the results and open one |
| `Ctrl Enter` | open the selected page's file in the app your system uses for it |
| `Esc` | clear the search, then close the page, then close the list |
| `F` | fit the whole graph in view |
| `Alt Left`, `Alt Right`, mouse back and forward buttons | go back and forward through the pages you opened |
| drag the background | pan |
| mouse wheel | zoom at the cursor |
| drag a node | move it. It stays where you drop it |
| click a node, or empty space | select it, or clear the selection |
| Shift-click a chip | show only that group. Show all restores every group |
| click the unresolved or unlinked count | list broken links or unlinked pages. Click a row to open its page |
| `?` | show this list of keys. `?` works unless a text field has focus |

The chips in the top bar hide or show the pages of one folder, or the Meta, Other or Missing pages, in the graph and in the search results. Use **Show all** in the status bar to restore hidden groups without changing the search. Each vault remembers which chips are off and whether Index links are on. The `?` button at the right end of the status bar opens the same list of keys, and the **Open file** button next to a page's path does what `Ctrl Enter` does. Beside it, **Copy link** copies the shortest `[[wikilink]]` that leads to the page: `[[name]]`, or `[[folder/name]]` when the name alone would lead somewhere else.

## Command line

```
brain-atlas [VAULT_DIR] [--select <page>] [--query <text>] [--check] [--screenshot <png>]
```

| Argument | Does |
|---|---|
| `VAULT_DIR` | the folder to open. Without it: `BRAIN_ATLAS_VAULT`, then the saved folder, then the setup screen |
| `--select <page>` | open with that page selected and the camera on it. A path such as `system/atlas`, a file name or an alias |
| `--query <text>` | open with that search active |
| `--check` | open no window. Print `pages=<n> links=<n> index_links=<n> unresolved=<n> orphans=<n>`, then one `unresolved: <from> -> <target>` line per broken link |
| `--screenshot <png>` | open the window, wait for the layout to settle, save the frame as a PNG and exit |
| `-h`, `--help` | print the usage |

For the example vault, `--check` prints this:

```
pages=50 links=152 index_links=49 unresolved=1 orphans=3
unresolved: now -> doorbell
```

`pages` leaves out Missing nodes. `links` leaves out the links from `index.md`, which `index_links` counts. `orphans` counts pages with no link in or out other than an index link. Click **unlinked** in the status bar to see each path beside a summary of the page. The count covers the whole vault, even when some folders are hidden. `--check` exits with 1 when the folder cannot be read, and with 2 and the usage text when no folder was given in any of the three ways.

## Search and the page panel

A search for `nightly` in the example vault. The graph highlights every match. The list shows previews for the first 40 results. **Clear** removes the search and leaves the open page and folder filters in place.

![Search results for nightly, each with its matching line](assets/search.png)

Try `nightly snapshot`. The `atlas` result highlights both words on the line about `tank/photos`. Each preview shows the line that matches the most distinct search words. If several lines tie, you see the first one.

A page opened from the graph. **Back** and **Forward** return to pages where you left off during this session. **Close note** returns to the list. Below the page are the pages it links to and the pages that link to it.

![The nimbus page with its links out and backlinks](assets/page.png)

With a search active, an open page lists its own matching lines above the body.

![The atlas page with four lines matching snapshot](assets/matches.png)

## Status and limits

I built this on Windows 11 and use it there. On Arch Linux I ran the tests and `--check`, and took a screenshot under a virtual X11 display. I have not used it on a Linux desktop or tried it on Wayland.

Measured on one desktop with a 112-page vault, the release exe is about 6 MB. Start to first frame takes about a quarter of a second, with a median of 253 ms over 5 runs. A search takes 0.17 to 0.44 ms per keystroke.

Some limits I know about:

- It only reads. There is no editing, and it never writes into the vault.
- The frontmatter reader understands flat `key: value` lines and nothing nested.
- On Linux, **Open file** hands the path to `xdg-open`. I have not tried that on a Linux desktop.
- There is no folder dialog on the setup screen. You drop the folder or paste its path.
- Window placement only happens on Windows.
- Dates show exactly as written, with no "3 days ago", because the app does not know your time zone.

## License

MIT. See [LICENSE](LICENSE).
