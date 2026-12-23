#!/usr/bin/python3 -I
"""Which Apple certificate signs the app, and does the signed app pass what installed copies check?

    signing-identity.py find <name> <team>                  print the SHA-1 of the certificate, for `codesign --sign`
    signing-identity.py check <app> <bundle id> <name> <team>   check the signed app

A keychain can hold several certificates with one name (a renewed one beside the old one), and then `codesign --sign <name>`
stops: "ambiguous". So `find` takes the valid identities with exactly this name whose certificate is of this team, and of
several the one that expires last. It says on stderr which one that is. Only certificates are read, never a private key.

Which of them signs makes no difference to an installed copy. `check` proves that for the app at hand, with what each asks:
  - the Swift app (Sparkle): the designated requirement of the installed copy, which names the certificate, not its hash
  - the Rune app: an Apple Development certificate of the team (`MacTeamPolicy::apple_development` in rune-update)
"""
import pathlib
import re
import ssl
import subprocess
import sys
import time


def die(why):
    sys.exit(f"error: {why}")


def output(*args, text=None):
    """What a command printed, its error stream too: codesign describes a signature there."""
    try:
        done = subprocess.run(args, input=text, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False)
    except FileNotFoundError:
        die(f"{args[0]} not found")
    if done.returncode != 0:
        die(f"{' '.join(args[:2])} failed: {done.stdout.strip()}")
    return done.stdout


def certificates(name):
    """SHA-1 -> (teams, expiry date, the same in seconds) of the certificates in the keychains that mention `name`."""
    found = {}
    listing = output("security", "find-certificate", "-a", "-c", name, "-p")
    for pem in re.findall(r"-----BEGIN CERTIFICATE-----.*?-----END CERTIFICATE-----\n?", listing, re.S):
        about = output("openssl", "x509", "-noout", "-fingerprint", "-sha1", "-enddate", "-subject", "-nameopt", "multiline", text=pem)
        sha1 = re.search(r"^sha1 fingerprint=(.*)$", about, re.M | re.I)
        expiry = re.search(r"^notAfter=(.*)$", about, re.M)
        if not sha1 or not expiry:
            die("openssl didn't describe a certificate")
        teams = re.findall(r"^\s*organizationalUnitName\s*= (.*?)\s*$", about, re.M)
        found[sha1[1].replace(":", "").upper()] = (teams, expiry[1], ssl.cert_time_to_seconds(expiry[1]))
    return found


def find(name, team):
    listing = output("security", "find-identity", "-v", "-p", "codesigning")
    # As a set: a certificate in two keychains is listed twice.
    named = {sha1.upper() for sha1, found in re.findall(r'^\s*\d+\) ([0-9A-Fa-f]{40}) "(.*)"\s*$', listing, re.M) if found == name}
    known = certificates(name) if named else {}
    usable = []
    for sha1 in named:
        if sha1 not in known:
            die(f"the certificate {sha1[:12]}… of \"{name}\" can't be read from the keychain")
        teams, expiry, seconds = known[sha1]
        if teams == [team] and seconds > time.time():
            usable.append((seconds, sha1, expiry))
    if not usable:
        others = f": {len(named)} with that name, of another team or expired" if named else ""
        die(f'no signing identity "{name}" of team {team} in the keychain{others}')
    _, sha1, expiry = max(usable)
    several = f", the last to expire of {len(usable)}" if len(usable) > 1 else ""
    print(f'signing identity: "{name}", SHA-1 {sha1[:12]}…, expires {expiry}{several}', file=sys.stderr)
    print(sha1)


def check(app, bundle_id, name, team):
    for path in [app, *sorted(pathlib.Path(app, "Contents/MacOS").glob("*"))]:
        about = output("codesign", "--display", "--verbose=2", str(path))
        signed_by = re.search(r"^Authority=(.*)$", about, re.M)
        signed_team = re.search(r"^TeamIdentifier=(.*)$", about, re.M)
        what = pathlib.Path(path).name
        if not signed_team or signed_team[1] != team:
            die(f"{what} is signed by team {signed_team and signed_team[1]}, not {team}")
        if not signed_by or signed_by[1] != name:
            die(f'{what} is signed by "{signed_by and signed_by[1]}", not "{name}"')

    intermediate = "certificate 1[field.1.2.840.113635.100.6.2.1]"
    swift = f'identifier "{bundle_id}" and anchor apple generic and certificate leaf[subject.CN] = "{name}" and {intermediate}'
    rune = (f'anchor apple generic and identifier "{bundle_id}" and {intermediate} exists and '
            f'certificate leaf[field.1.2.840.113635.100.6.1.12] exists and certificate leaf[subject.OU] = "{team}"')
    for whose, requirement in [("Swift copies (Sparkle)", f"{swift} exists"), ("Rune copies", rune)]:
        done = subprocess.run(["codesign", "--verify", "--strict", "--deep", f"-R={requirement}", app],
                              capture_output=True, text=True, check=False)
        if done.returncode != 0:
            die(f"{whose} would refuse this app's signature: {done.stderr.strip()}")
    # And what this app will ask of the next one is what the Swift app asked of it.
    own = re.search(r"^(?:# )?designated => (.*)$", output("codesign", "--display", "-r-", app), re.M)
    if not own or own[1] != f"{swift} /* exists */":
        die(f"the app's designated requirement has changed: {own and own[1]}")
    print(f"  signature: team {team}, {name}; the designated requirement is as before, and Swift and Rune copies accept it")


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "find":
        find(*sys.argv[2:])
    elif len(sys.argv) == 6 and sys.argv[1] == "check":
        check(*sys.argv[2:])
    else:
        sys.exit(__doc__)
