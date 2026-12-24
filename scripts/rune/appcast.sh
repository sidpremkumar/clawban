#!/bin/bash
# Print the appcast that offers one build to copies of the Swift app, which update through Sparkle.
# Usage: scripts/rune/appcast.sh <version> <build> <zip url> <what sign_update printed> <notes html file>
set -euo pipefail
case "$4" in *edSignature*length*) ;; *) echo "error: no Sparkle signature" >&2; exit 1 ;; esac
cat <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Clawban</title>
    <item>
      <title>Clawban $1</title>
      <pubDate>$(LC_ALL=C date -u "+%a, %d %b %Y %H:%M:%S +0000")</pubDate>
      <sparkle:version>$2</sparkle:version>
      <sparkle:shortVersionString>$1</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>15.0</sparkle:minimumSystemVersion>
      <sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
      <description><![CDATA[$(cat "$5")]]></description>
      <enclosure url="$3" type="application/octet-stream" $4 />
    </item>
  </channel>
</rss>
XML
