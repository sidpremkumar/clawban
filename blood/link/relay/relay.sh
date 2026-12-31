#!/bin/bash
# Puts the relay on an EC2 instance, or looks after it there, through AWS Systems Manager: no SSH and no open port 22.
#
#     blood/link/relay/relay.sh install INSTANCE REGION     puts it there, or a newer one, and starts it
#     blood/link/relay/relay.sh status  INSTANCE REGION     whether it runs, and its last lines
#     blood/link/relay/relay.sh remove  INSTANCE REGION     stops it and takes its files away; the instance stays
#     blood/link/relay/relay.sh check   ADDRESS[:PORT]      asks it from here, as the apps do
#
# It uses the AWS command line as it is signed in: AWS_PROFILE says which account. docs/relay.md has the rest.
set -euo pipefail
cd "$(dirname "$0")"
die() { echo "relay: $*" >&2; exit 1; }
usage() { sed -n '4,7s/^# *//p' relay.sh >&2; exit 2; }

# Runs lines of shell as root on the instance, waits, and shows what they said.
there() {
    local instance=$1 region=$2 lines=$3 id status
    id=$(aws ssm send-command --region "$region" --instance-ids "$instance" --document-name AWS-RunShellScript --comment "Clawban relay" \
        --parameters "$(python3 -c 'import json, sys; print(json.dumps({"commands": sys.argv[1].splitlines(), "executionTimeout": ["120"]}))' "$lines")" \
        --query Command.CommandId --output text) || die "SSM didn't take the command. Is the instance running, with an instance profile that has AmazonSSMManagedInstanceCore?"
    aws ssm wait command-executed --region "$region" --instance-id "$instance" --command-id "$id" 2>/dev/null || true
    status=$(aws ssm get-command-invocation --region "$region" --instance-id "$instance" --command-id "$id" --query Status --output text)
    aws ssm get-command-invocation --region "$region" --instance-id "$instance" --command-id "$id" --query '[StandardOutputContent, StandardErrorContent]' --output text
    [ "$status" = Success ] || die "it ended with $status"
}

what=${1:-}
case "$what" in install | status | remove) [[ $# = 3 && "$2" =~ ^i-[0-9a-f]+$ && "$3" =~ ^[a-z]+(-[a-z]+)+-[0-9]+$ ]] || usage ;; esac
case "$what" in
    install)
        there "$2" "$3" "set -e
command -v python3 >/dev/null || { echo 'this instance has no python3' >&2; exit 1; }
if ss -Hlun 'sport = :4500' | grep -q . && ! systemctl is-active --quiet clawban-relay; then echo 'something else uses UDP port 4500 here: BetterRDP'\''s relay perhaps, which Clawban can use as it is' >&2; exit 1; fi
mkdir -p /opt/clawban-relay
echo $(base64 < relay.py | tr -d '\n') | base64 -d > /opt/clawban-relay/relay.py.new
echo $(base64 < clawban-relay.service | tr -d '\n') | base64 -d > /etc/systemd/system/clawban-relay.service
python3 -c 'import ast; ast.parse(open(\"/opt/clawban-relay/relay.py.new\").read())'
mv /opt/clawban-relay/relay.py.new /opt/clawban-relay/relay.py
chmod 755 /opt/clawban-relay /opt/clawban-relay/relay.py
systemctl daemon-reload
systemctl enable clawban-relay
systemctl restart clawban-relay
sleep 1
systemctl is-active clawban-relay" ;;
    status) there "$2" "$3" "systemctl is-active clawban-relay || true
journalctl -u clawban-relay -n 20 --no-pager -o short-iso" ;;
    remove) there "$2" "$3" "systemctl disable --now clawban-relay || true
rm -f /etc/systemd/system/clawban-relay.service /opt/clawban-relay/relay.py
rmdir /opt/clawban-relay 2>/dev/null || true
systemctl daemon-reload
echo removed" ;;
    check)
        [ $# = 2 ] || usage
        python3 - "$2" <<'PY'
import os, socket, sys, time
host, _, port = sys.argv[1].partition(":")
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(1.5)
token, trips = os.urandom(16), []
for _ in range(5):
    at = time.monotonic()
    s.sendto(b"\x52\x50" + token, (host, int(port or 4500)))
    try:
        if s.recvfrom(100)[0] == b"\x52\x50" + token + b"\0": trips.append((time.monotonic() - at) * 1000)
    except socket.timeout: pass
if not trips: sys.exit("no answer: look at the security group (UDP 4500 from anywhere) and at `relay.sh status`")
print(f"it answers: {len(trips)} of 5, {min(trips):.0f} ms at best")
PY
        ;;
    *) usage ;;
esac
