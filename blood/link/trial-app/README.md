# Link Trial

A small iPhone app that connects to your Mac again and again, 20 seconds each time, and counts how often it got a direct way and how fast that
was. It has none of Clawban in it. You need a relay ([docs/relay.md](../../../docs/relay.md)), Xcode, and `xcodegen`.

1. On the Mac, in a terminal: `blood/link/trial-app/trial.sh mac 203.0.113.7:4500`, with your relay's address. It shows a code. Leave it running.
2. `blood/link/trial-app/trial.sh open`, pick your team under Signing & Capabilities, and run it on your iPhone.
3. Point the iPhone's Camera at the code and open the link. It starts by itself.
4. Leave it for a few minutes on Wi-Fi at home, then on cellular with Wi-Fi off, and on somebody else's Wi-Fi if you can.
5. "Share the results" has the counts for each kind of network.

"Stayed on the relay" isn't a failure: Clawban works that way too, only slower. The Mac must stay awake.
