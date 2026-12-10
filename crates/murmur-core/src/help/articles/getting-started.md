# Getting started

Murmur turns your voice into text in any app. Press [[Ctrl+Shift+Space]] or
double-tap [[Right Ctrl]], speak, and the words appear wherever your cursor
is. Everything runs on your machine.

## Dictate with the hotkey

1. Press [[Ctrl+Shift+Space]] ([[Super+Shift+Space]] on macOS) to start a session.
2. Speak. The floating pill shows the current state as you go.
3. Press the hotkey again to stop, or just pause and let it auto-stop.

## Double-tap to start and stop

You can also start and stop without a key combo by double-tapping a single
key: [[Right Ctrl]] on Windows, either [[Ctrl]] on macOS and Linux. Set this
under Settings as the Activation Key.

> **Tip:** Right Ctrl never types a character and is almost never part of a
> shortcut, so a double-tap cannot collide with copy or paste.

## Push to talk vs toggle

| Mode | What it does |
| --- | --- |
| **Toggle** (default) | One press or double-tap starts recording, the next stops it |
| **Hold** (push to talk) | Recording lasts only while you hold the key |

Choose between them under Settings as the Activation mode.

## Change your hotkey

1. Open Settings and find Hotkey.
2. Click into the field and press your desired key combination.
3. Save.

> **Tip:** If a hotkey fails to register, another app is usually already
> using it, so pick a different combination. Avoid Ctrl plus a single
> letter, which collides with common app shortcuts.

## Where your text goes

Text is delivered to the window that was focused when you started the
session, so switching windows mid sentence does not send your words to the
wrong place. By default Murmur types the characters directly, which never
touches your clipboard.

## Auto-stop and timeouts

A session ends on its own after a short silence once you have spoken, and a
whole session ends after a longer stretch of total inactivity (60 seconds by
default). During shorter pauses the session stays live: the pill dims to a
"waiting" look and wakes again the moment you resume speaking.

> **Tip:** Set Session Timeout to 0 to keep listening until you stop it
> yourself, which is useful for hands-free dictation.

## The application menu

The main window has a menu bar (on macOS it sits in the system menu bar).
It is the quickest map of what Murmur can do:

| Menu | What you find there |
| --- | --- |
| **File** | Settings ([[Ctrl+Comma]]) and Quit ([[Ctrl+Q]]) |
| **Dictation** | Start or stop dictation, Command Mode, Code Mode, Copy Last Transcript, and start or stop a meeting |
| **Edit** | The standard undo, redo, cut, copy, paste, and select all |
| **View** | Jump to any view with [[Ctrl+1]] through [[Ctrl+5]], and toggle the floating pill |
| **Help** | The built-in Help Center ([[F1]]), the project page, and reporting a problem |

On macOS, Settings, About, and Quit live in the Murmur application menu
instead of File, following platform convention. Menu shortcuts work while
a Murmur window is focused; the global dictation hotkey works everywhere.

## The tray menu

Murmur lives in the system tray, so the main window can stay closed while
you work. Left-click the tray icon to open the main window, or right-click
it for the menu:

| Item | What it does |
| --- | --- |
| **Start / Stop dictation** | Same toggle as the hotkey; the label follows the current state |
| **Copy Last Transcript** | Puts your most recent phrase on the clipboard |
| **Show** | Opens the main window |
| **Settings** | Opens the main window straight to the Settings view |
| **Toggle Widget** | Shows or hides the floating pill |
| **Quit** | Exits Murmur |

The menu also shows the version you are running, and Copy Last Transcript
stays greyed out until you have dictated something. While a meeting is
recording, the dictation item reads "Dictation paused (meeting active)"
because the two modes cannot run at once.

> **Tip:** If dictation landed in the wrong window, use Copy Last
> Transcript and paste the text where it was meant to go.

## First-run setup

The first time you open Murmur, a short onboarding walks you through the
hotkey, a microphone test, and a few tips. The default model downloads once
in the background, and the mic test shows your words on screen without
typing them anywhere.
