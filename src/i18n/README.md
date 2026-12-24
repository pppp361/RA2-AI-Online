# Translating RA2 AI Online 1.0

This fork of VERA 0.4.9 keeps its interface text in this folder, with one file per language.
`vera20k.en.ini` is the English text, and the other files are translations of it.

You only need a text editor and the game. You don't need to program or build anything.

## Translate a language

### 1. Get the file

- **A new language:** download the
  [English file](vera20k.en.ini)
  and rename it to `vera20k.<code>.ini` with your language's code: `vi` for Vietnamese,
  `fr` for French, `pt-BR` for Brazilian Portuguese.
- **A language that already exists:** download the newest copy of its file from this folder.

### 2. Translate it

Open the file in a plain text editor, such as Notepad, and save it as UTF-8.
Put your language's own name after `Name=`, then change the text after each `=`.
For example, in German:

```ini
[Language]
Name=Deutsch

[Strings]
VERA:ChooseMap=Karte wählen
VERA:LobbyInGameRooms[one]={count} in einem Raum
VERA:LobbyInGameRooms[other]={count} in Räumen
```

| You see | What to do |
| --- | --- |
| The text before the `=` | Leave it exactly as it is. |
| `{count}`, `{name}` and others in `{ }` | Keep them. The game fills them in. You can move them to suit the sentence. |
| `\n` | This starts a new line. Keep it. |
| A line starting with `;` | A note for you. The game doesn't show it. A `;` in the middle of your text is shown as normal. |
| `[one]`, `[few]`, `[other]` after a label | The text for different numbers. Vietnamese, Chinese and Thai only need `[other]`, so delete the others. German needs `[one]` and `[other]`. Russian needs `[one]`, `[few]`, `[many]` and `[other]`. Step 4 tells you what yours needs. |

Keep text about as long as the English. Buttons have little room, and lines whose
label ends in `Help` must fit on one line.

VERA20k already includes fonts for most scripts, and right-to-left text works, so you
don't need to do anything for those.

### 3. Try it in the game

Put your file in the active settings folder alongside `VERA.INI`. The Windows
player package keeps user data under `%LOCALAPPDATA%\RA2AI\1.0`.

Start the game and pick your language under **Options**, **General**, **Language**. Restart the game
each time you change the file.

You can test a half-finished file. Lines you haven't translated yet show in English.

### 4. See what's left

Each time the game starts, it writes a list of what your file is missing to its log,
`logs/ra2.log`. Look at the end of that file. If the last start added no list, your
file is complete.

The `logs` folder is inside the settings folder.

### 5. Contribute your translation

Open a pull request with the updated file in this directory. Follow the
[contributing guide](../../CONTRIBUTING.md) and include the language code and
the screens you checked. Remove your local override before reviewing a new build
so you see the bundled translation.

## Movie subtitles and names on the sidebar

Two more files can sit next to your language file, with your language's code in their
names. Both are optional, and the game reads them from the same folder.

- **`vera20k.<code>.subtitles.txt`** holds the subtitles for the game's movies. Copy the
  game's own `subtitlemd.txt`, translate the text in it, and save it as UTF-16 with a
  byte order mark, as the game's file is saved.
- **`vera20k.<code>.cameos`** holds the names drawn on the sidebar's pictures, which are
  part of each picture. Draw your names on copies of the game's 60x48 cameos, then
  make this file with `python -m tools.language_assets cameos`; the top of
  [its script](../../tools/language_assets.py) explains how. The file keeps only the
  difference from the game's own name rows, so it holds none of the game's art.

Vietnamese has both. They and the letters in `vera20k.vi.letters` come from the language
pack credited at the top of [its language file](vera20k.vi.ini).

## Language files in the portable package

The standard Windows build embeds the `vera20k.<code>.ini` files from this
directory. Translation overrides in the settings folder take precedence. The
[build script](../i18n_build.rs) lists the files at build time. Keep
`VERA20K_LANGUAGE_FOLDER` unset when building the portable package.

## Keep a language up to date

Compare the English and translated files from the same release. Check that new
labels fit the menu, that placeholders match and that terms are consistent
across the game, launcher and player guide.

## If you change the English text

For developers. Whenever you change `vera20k.en.ini`, change every other language file
in the same pull request:

- **A new line:** add it to every file. The tests fail if a language is missing it.
- **New wording for a line:** change that line in every file. No test catches this, so
  check it yourself.

`vera20k --check-language <file>` lists what a file is missing, and the exact file format
is explained at the top of [`mod.rs`](mod.rs).

## Other text

- **The original game's text**, such as unit names and missions, comes from the player's
  game files. A language file can replace it using the game's own labels, such as
  `NAME:MTNK=` or `GUI:Ok=`. Preserve the original `%s` and `%d` placeholders.
- See the [project overview](../../README.md) and [documentation index](../../docs/index.md)
  for player-facing terminology.
