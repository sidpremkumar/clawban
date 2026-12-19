"""Wait for a Clawban iOS build to finish processing on TestFlight. Read-only; prints no credentials.

Usage (with the App Store Connect key env exported, see scripts/testflight.sh):
  python3 -I scripts/testflight-status.py <build-number>
    Exits 0 when the build is ready for testers, 1 if Apple rejected it, 2 if it is still processing after 20 minutes.
  python3 -I scripts/testflight-status.py --next-version <major.minor>
    Prints the version for the next upload: <major.minor>.<n+1>, where n is the highest patch already uploaded
    for that major.minor ("1.0" counts as 1.0.0), or <major.minor>.0 when there is none.
"""
import base64
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BUNDLE_ID = "com.sidpremkumar.clawban.ios"
KEY_ID, ISSUER, KEY_PATH = (os.environ[k] for k in ("DONZO_ASC_KEY_ID", "DONZO_ASC_ISSUER_ID", "DONZO_ASC_KEY_PATH"))


def b64(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).decode().rstrip("=")


def token() -> str:
    now = int(time.time())
    head = b64(json.dumps({"alg": "ES256", "kid": KEY_ID, "typ": "JWT"}).encode())
    body = b64(json.dumps({"iss": ISSUER, "iat": now, "exp": now + 300, "aud": "appstoreconnect-v1"}).encode())
    der = subprocess.run(["openssl", "dgst", "-sha256", "-sign", KEY_PATH], input=f"{head}.{body}".encode(),
                         capture_output=True, check=True).stdout
    r_len = der[3]
    r, s = der[4:4 + r_len], der[6 + r_len:6 + r_len + der[5 + r_len]]
    return f"{head}.{body}." + b64(b"".join(v.lstrip(b"\0").rjust(32, b"\0") for v in (r, s)))


def get(path: str, **query: str) -> dict:
    url = f"https://api.appstoreconnect.apple.com/v1/{path}?{urllib.parse.urlencode(query)}"
    request = urllib.request.Request(url, headers={"Authorization": f"Bearer {token()}"})
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def next_version(base: str) -> str:
    app = get("apps", **{"filter[bundleId]": BUNDLE_ID})["data"][0]["id"]
    versions = [v["attributes"]["version"] for v in
                get("preReleaseVersions", **{"filter[app]": app, "limit": "200"})["data"]]
    patches = []
    for version in versions:
        parts = version.split(".")
        if ".".join(parts[:2]) == base and len(parts) <= 3:
            patches.append(int(parts[2]) if len(parts) == 3 else 0)
    return f"{base}.{max(patches) + 1}" if patches else f"{base}.0"


def main() -> int:
    if sys.argv[1] == "--next-version":
        print(next_version(sys.argv[2]))
        return 0
    build = sys.argv[1]
    apps = get("apps", **{"filter[bundleId]": BUNDLE_ID})["data"]
    if not apps:
        print(f"TestFlight: no App Store Connect app for {BUNDLE_ID}", file=sys.stderr)
        return 1
    app = apps[0]["id"]
    deadline = time.time() + 20 * 60
    while True:
        try:
            found = get("builds", **{"filter[app]": app, "filter[version]": build})["data"]
            state = found[0]["attributes"]["processingState"] if found else "not listed yet"
            if state == "VALID":
                detail = get(f"builds/{found[0]['id']}/buildBetaDetail")["data"]["attributes"]
                version = get(f"builds/{found[0]['id']}/preReleaseVersion")["data"]["attributes"]["version"]
                state = detail["internalBuildState"]
                if state in ("IN_BETA_TESTING", "READY_FOR_BETA_TESTING"):
                    print(f"TestFlight: {version} ({build}) {state}")
                    return 0
        except (urllib.error.URLError, TimeoutError) as error:
            state = f"check failed: {error}"
        if state in ("FAILED", "INVALID", "MISSING_EXPORT_COMPLIANCE", "PROCESSING_EXCEPTION"):
            print(f"TestFlight: build {build} {state}", file=sys.stderr)
            return 1
        if time.time() > deadline:
            print(f"TestFlight: build {build} still not ready after 20 minutes ({state})", file=sys.stderr)
            return 2
        time.sleep(20)


sys.exit(main())
