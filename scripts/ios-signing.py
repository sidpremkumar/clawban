"""Make sure the build Mac can sign Clawban for iPhone for the App Store. Idempotent; prints no credentials.

1. Registers the bundle ID com.sidpremkumar.clawban.ios with Apple (once).
2. Installs a current "Clawban iOS App Store" provisioning profile, creating or renewing it through the
   App Store Connect API when the installed one is missing or expires within 14 days.
3. Checks that the App Store Connect app record exists (someone makes it by hand in App Store Connect;
   the API can't). Skip this with --signing-only.

Xcode's automatic signing can't use an API key to make profiles for a new bundle, so release builds sign
manually with this profile and the "Apple Distribution" identity in the login keychain.

Usage (with the App Store Connect key env exported, see scripts/testflight.sh):
  python3 -I scripts/ios-signing.py [--signing-only]
Exit codes: 0 ready, 1 error, 3 no App Store Connect app record yet.
"""
import base64
import datetime
import json
import os
import plistlib
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

BUNDLE_ID = "com.sidpremkumar.clawban.ios"
BUNDLE_NAME = "Clawban iOS"
PROFILE_NAME = "Clawban iOS App Store"
IDENTITY = "Apple Distribution"
PROFILES_DIR = Path.home() / "Library/Developer/Xcode/UserData/Provisioning Profiles"
RENEW_BEFORE = datetime.timedelta(days=14)
KEY_ID, ISSUER, KEY_PATH = (os.environ[k] for k in ("DONZO_ASC_KEY_ID", "DONZO_ASC_ISSUER_ID", "DONZO_ASC_KEY_PATH"))


def b64(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).decode().rstrip("=")


def token() -> str:
    now = int(time.time())
    head = b64(json.dumps({"alg": "ES256", "kid": KEY_ID, "typ": "JWT"}).encode())
    body = b64(json.dumps({"iss": ISSUER, "iat": now, "exp": now + 300, "aud": "appstoreconnect-v1"}).encode())
    der = subprocess.run(["openssl", "dgst", "-sha256", "-sign", KEY_PATH], input=f"{head}.{body}".encode(),
                         capture_output=True, check=True).stdout
    # DER SEQUENCE { INTEGER r, INTEGER s } to the fixed-width pair JWT wants.
    r_len = der[3]
    r, s = der[4:4 + r_len], der[6 + r_len:6 + r_len + der[5 + r_len]]
    return f"{head}.{body}." + b64(b"".join(v.lstrip(b"\0").rjust(32, b"\0") for v in (r, s)))


def api(method: str, path: str, query: dict | None = None, body: dict | None = None) -> dict:
    url = f"https://api.appstoreconnect.apple.com/v1/{path}"
    if query:
        url += "?" + urllib.parse.urlencode(query)
    data = json.dumps(body).encode() if body is not None else None
    request = urllib.request.Request(url, data=data, method=method, headers={
        "Authorization": f"Bearer {token()}", "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            raw = response.read()
    except urllib.error.HTTPError as error:
        detail = error.read().decode(errors="replace")
        sys.exit(f"ios-signing: {method} {path} failed ({error.code}): {detail}")
    return json.loads(raw) if raw else {}


def installed_profile() -> dict | None:
    """The newest installed profile named PROFILE_NAME, if any."""
    best = None
    for path in PROFILES_DIR.glob("*.mobileprovision"):
        decoded = subprocess.run(["security", "cms", "-D", "-i", str(path)], capture_output=True).stdout
        try:
            profile = plistlib.loads(decoded)
        except Exception:
            continue
        if profile.get("Name") == PROFILE_NAME and (best is None or profile["ExpirationDate"] > best["ExpirationDate"]):
            best = profile
    return best


def local_cert_serials() -> set[str]:
    pem = subprocess.run(["security", "find-certificate", "-a", "-c", IDENTITY, "-p"],
                         capture_output=True, text=True).stdout
    serials = set()
    for block in pem.split("-----END CERTIFICATE-----"):
        if "BEGIN CERTIFICATE" not in block:
            continue
        out = subprocess.run(["openssl", "x509", "-noout", "-serial"], input=block + "-----END CERTIFICATE-----\n",
                             capture_output=True, text=True).stdout
        if "=" in out:
            serials.add(out.strip().split("=", 1)[1].upper().lstrip("0"))
    return serials


def ensure_bundle_id() -> str:
    found = [b for b in api("GET", "bundleIds", {"filter[identifier]": BUNDLE_ID})["data"]
             if b["attributes"]["identifier"] == BUNDLE_ID]
    if found:
        return found[0]["id"]
    print(f"ios-signing: registering bundle ID {BUNDLE_ID}")
    return api("POST", "bundleIds", body={"data": {"type": "bundleIds", "attributes": {
        "identifier": BUNDLE_ID, "name": BUNDLE_NAME, "platform": "IOS"}}})["data"]["id"]


def distribution_cert_id() -> str:
    serials = local_cert_serials()
    if not serials:
        sys.exit(f'ios-signing: no "{IDENTITY}" certificate in the login keychain')
    certs = api("GET", "certificates", {"filter[certificateType]": "DISTRIBUTION,IOS_DISTRIBUTION", "limit": "200"})
    for cert in certs["data"]:
        if cert["attributes"]["serialNumber"].upper().lstrip("0") in serials:
            return cert["id"]
    sys.exit(f'ios-signing: none of the keychain\'s "{IDENTITY}" certificates is on the Apple Developer account')


def ensure_profile(bundle_id: str) -> None:
    now = datetime.datetime.now(datetime.timezone.utc)
    current = installed_profile()
    if current and current["ExpirationDate"].replace(tzinfo=datetime.timezone.utc) - now > RENEW_BEFORE:
        return
    cert_id = distribution_cert_id()
    content = None
    for profile in api("GET", "profiles", {"filter[name]": PROFILE_NAME})["data"]:
        attrs = profile["attributes"]
        expires = datetime.datetime.fromisoformat(attrs["expirationDate"].replace("Z", "+00:00"))
        if attrs["profileState"] == "ACTIVE" and expires - now > RENEW_BEFORE and content is None:
            content = attrs["profileContent"]
        else:
            api("DELETE", f"profiles/{profile['id']}")
    if content is None:
        print(f'ios-signing: creating profile "{PROFILE_NAME}"')
        content = api("POST", "profiles", body={"data": {
            "type": "profiles",
            "attributes": {"name": PROFILE_NAME, "profileType": "IOS_APP_STORE"},
            "relationships": {
                "bundleId": {"data": {"type": "bundleIds", "id": bundle_id}},
                "certificates": {"data": [{"type": "certificates", "id": cert_id}]},
            }}})["data"]["attributes"]["profileContent"]
    raw = base64.b64decode(content)
    uuid = plistlib.loads(subprocess.run(["security", "cms", "-D"], input=raw, capture_output=True,
                                         check=True).stdout)["UUID"]
    PROFILES_DIR.mkdir(parents=True, exist_ok=True)
    (PROFILES_DIR / f"{uuid}.mobileprovision").write_bytes(raw)
    print(f'ios-signing: installed "{PROFILE_NAME}" ({uuid})')


def main() -> int:
    bundle_id = ensure_bundle_id()
    ensure_profile(bundle_id)
    if "--signing-only" not in sys.argv:
        apps = api("GET", "apps", {"filter[bundleId]": BUNDLE_ID})["data"]
        if not apps:
            print(f"ios-signing: no App Store Connect app for {BUNDLE_ID} yet. Create it in App Store Connect "
                  "(Apps → + → New App, pick this bundle ID), then re-run.", file=sys.stderr)
            return 3
    return 0


sys.exit(main())
