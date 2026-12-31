# Gori

Gori is a small Vietnamese Telex input method for macOS, written in Rust. It is made for people who
mix Vietnamese and English in the same sentence: you type both without switching.

It runs in the menu bar and shows `V` (Vietnamese), `E` (English), or `!` while it waits for the
Accessibility permission. The menu can also start Gori at login.

## Hotkeys

| Keys | What it does |
| --- | --- |
| Command+Shift, pressed and released together | Switches between Vietnamese and English |
| Option alone, or Option+Z | Swaps the last word between Vietnamese and the keys you typed |

A short sound plays after each switch, and the menu bar letter changes shape into the new one.

Command+Shift does nothing while a password field or another app has secure input on. Use the menu
instead. Both Option shortcuts work in Vietnamese mode only. Press and release Option quickly, with no other
key or click.

## English words

Gori checks each word against Vietnamese spelling and a list of common English words.

| You type | You get | Why |
| --- | --- | --- |
| `what` | what | It cannot become a Vietnamese word, so it stays as typed |
| `chayj test xong` | chạy test xong | `test` could be "tét", but it is on the English list |
| `it is too` | it is too | `too` stays English after an English word |
| `too` | tô | On its own, `too` is Vietnamese |
| `cos there` | có thể | `there`, `these` and `this` are Vietnamese after a Vietnamese word |
| `themee` | theme | The second `e` removes the mark, so the word stays English |
| `gorri` | gori | The second `r` removes the mark that the first one added |
| `current` | current | English words with a double letter keep both letters |
| `bosss` | boss | The third `s` adds the second letter, for when you see `bos` and want `boss` |

A word on the English list may look Vietnamese while you type it. It changes back when you press space,
type punctuation, or leave the word with a click, an arrow key or a shortcut. If Gori picks the wrong
form, press Option right after the word.

## When Vietnamese stops working

Gori writes what happens to its keyboard access in `~/Library/Logs/Gori.log`: when an app turns secure
input on or off, when macOS turns the event tap off, when the permission changes, and each switch
between `V` and `E` with the number of key presses seen since the last one. It never writes what you
type.

## Updates

Choose **Check for Updates…** in the menu. Gori downloads the latest release from GitHub, checks that it
is signed with the Gori certificate, and asks before it replaces itself and restarts. A bar moves under
the menu bar letter while Gori checks, installs and restarts, then a check mark shows for two seconds.
Vietnamese typing is off during the restart, which can take a few seconds. Gori never goes online unless
you choose this item. The log above also gets a line for each check, each update and the reason when one
fails.

Releases are built for Apple silicon. They are signed with the same certificate, so macOS keeps the
Accessibility permission after an update. An app that you built without the certificate may lose it
after its first update. If the title stays `!`, remove Gori from the Accessibility list and add it again.

## Build and install

You need macOS 13 or later and Rust.

1. Run `scripts/bundle.sh`. It builds `target/Gori.app`.
2. Quit OpenKey if it is running. Two input methods would both edit your text.
3. Copy `target/Gori.app` to `/Applications` and open it.
4. Allow Gori in System Settings > Privacy & Security > Accessibility. The menu bar title changes from
   `!` to `V`, with no restart.

   Since macOS 27.3 the list is named System & App Protection Override. Choose **Override System
   Protections** when macOS asks. With **Choose Apps**, Gori cannot type and the title stays `!`.

Without the release certificate in your keychain, the script signs the app ad hoc, so macOS may treat a
rebuilt copy as a different app. If the title stays `!` after a rebuild, remove Gori from that list and
add it again.
