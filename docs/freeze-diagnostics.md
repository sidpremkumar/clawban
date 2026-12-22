# When Clawban freezes

Clawban watches its own main thread. If the main thread stays blocked for more than 2 seconds, Clawban records:

- how long the main thread was blocked,
- the main thread's call stack.

It records again at 10 s and 30 s. If the stack moves between reports, the app is stuck in a loop. If it stays the same, the app is waiting on something. When the main thread responds again, Clawban logs how long the hang lasted.

The reports go to `~/Library/Application Support/Clawban/logs/hangs.log`, which is kept under about 1 MB. The previous file is kept as `hangs.log.1`. Help → Diagnostics shows them.

The log has no card text, tokens or keys. It holds only times and places in the code.

## Steps to send someone whose Clawban freezes

Please do these while Clawban is frozen, before you force-quit it:

1. Open Terminal. Run this command and wait about 10 seconds until it finishes:

   ```bash
   sample clawban 10 -file ~/Desktop/clawban-sample.txt
   ```

2. Then force-quit Clawban as usual.
3. Collect Clawban's own logs:

   ```bash
   ditto -c -k --keepParent ~/Library/Application\ Support/Clawban/logs ~/Desktop/clawban-logs.zip
   ```

   ```bash
   ls ~/Library/Logs/DiagnosticReports /Library/Logs/DiagnosticReports | grep -i clawban
   ```

   The last command lists any hang reports macOS wrote when you force-quit (files ending in `.hang`, `.spin` or `.ips`). Copy those to the Desktop too. You can also find them in Console → Diagnostic Reports.

4. Send back:
   - `clawban-sample.txt`, the most useful file,
   - `clawban-logs.zip` (it holds `hangs.log`), and any `.hang`/`.ips` files,
   - the Clawban version (Clawban → About Clawban), your Mac model and macOS version,
   - roughly how many boards and cards you have, and what you were doing when it froze.

If Clawban is already gone, steps 3 and 4 still help: `hangs.log` keeps the earlier reports.

## Reading a report

`hangs.log` entries look like this:

```
2026-12-15T20:46:33.120Z [com.sidpremkumar.clawban 0.1.600 (202612151200)] Main thread blocked for 2.2 s
   0  libsystem_kernel.dylib +0x4308  __semwait_signal +8
   ...
   3  clawban +0x264dd4  clawban::shell::state::AppState::settle +216
```

Each frame shows its number, the image, the offset into it and the nearest symbol. Release builds keep their symbols, so Clawban frames are named. If a frame shows only an offset, use the build with the version in brackets: `atos -o Clawban.app/Contents/MacOS/clawban -l 0x100000000 <0x100000000 + offset>`.
