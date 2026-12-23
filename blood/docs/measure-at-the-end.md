# Memory and speed: what to try in steps 11 and 12

Build 2b left these open, because all measuring comes at the end. None of it is in the app: no code stays for a saving that isn't shown.
The code for 1 and 2, and the script that took the figures below, are commit `5a4bb6e7` of a local branch,
`blood-2b-memory`. It isn't pushed, and stays until step 12.

## To try
| | What | It goes in if |
| --- | --- | --- |
| 1 | Two pictures a window for the display to swap between, not Blood's three | the peak in a drag falls, and scrolling loses no frame by it |
| 2 | A hidden window gives up its pictures and shows one clear pixel | the hidden board or chat holds less, and pictures of the return show nothing empty or blurred |

## To measure
| | What | Why |
| --- | --- | --- |
| 3 | Start time, and the peaks while starting and in a drag | The trials were worse than Rust in all three |
| 4 | CPU and frames with spinners, in view and hidden | Hidden, both should be nothing |
| 5 | Memory each second while a menu of the menu bar is open for 8 seconds, or a window's edge is dragged | Blood then draws inside macOS's own loop. What its frames leave behind may stay until the menu closes or the user lets go, because `shell_drain` only runs between turns of our loop. A right-click menu isn't affected: nothing of ours draws behind it |
| 6 | `footprint`'s biggest groups, beside those of the Rust board | They say where a difference sits |

## How
[`scripts/measure`](../scripts/measure/README.md) has the rules for a disturbed run and for an empty chair. For memory, also:
- **Open the window at its final size**, and write down the size of every picture the app draws. A window made larger after it opened
  keeps a picture of the old size, which looks like a saving when it goes.
- Count `phys_footprint` of the app and its helpers.
- Start each app once before its first counted run. The first start of a bundle id held about 27 MB more, with two
  `MTLCompilerService` helpers beside it.
- Three runs each, in turns: before, after, and after without each change alone.
- Throw a run away when memory pressure isn't normal or swap moves, too.

Rust's figures so far, from one run (start: the middle of five) of the [board](../spikes/board/README.md) and the [chat](../spikes/screen/README.md) in Rune:

| | In view | Hidden | Peak while starting | Peak in a drag | Start |
| --- | --- | --- | --- | --- | --- |
| Board | 68.3 MB | 48.5 MB | 192.0 MB | 230.0 MB | 152 ms |
| Chat | 216.0 MB with a spinner | 52.7 MB | 221 MB | none | none |

## What is known so far
From 11 minutes on a busy Mac on 22 December 2026. The window was enlarged after it opened, so **none of it is a before or an after**.

**Measured**
- The board in view held 32 MB of window pictures and 13 MB of heap, and 7.8 MB of graphics memory that isn't mapped.
- With the window at rest, two pictures or three made no difference.
- Trimming the scene, emptying the icon store and handing free memory back on hiding gained nothing. Neither did switching off AppKit's
  AutoFill: its helper never came up, with the switch or without. All of that is out again.

**Worked out**
- A picture of 1400 x 900 at 2x takes 19.2 MB, and one of 1090 x 720 takes 12.0.
- Hiding seemed to save 12 MB. That was the leftover picture of the first size, so it was no saving. Without it the hidden board holds
  about 50 MB even with nothing given up, close to Rust's 48.5.

**Guessed**
- The board trial's 71 MB hidden has the same leftover in it.
- The drag peak was 31 MB lower with two pictures. One picture explains 19, and the leftover may be the other 12.
- The chat gave nothing back on hiding, because macOS keeps the picture last shown. The clear pixel is meant for that, and is untried.
