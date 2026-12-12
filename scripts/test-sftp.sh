#!/usr/bin/env bash
# Runs the SFTP integration tests against a throwaway sshd container.
# Two daemons: port 2201 with a shell and unzip, port 2202 SFTP-only with another host key.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
name=smw-sftp-test-$$
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT

ssh-keygen -q -t ed25519 -N '' -f "$work/id"
pass=$(head -c 12 /dev/urandom | base64 | tr -d '/+=')
cat > "$work/Dockerfile" <<'D'
FROM alpine:3
RUN apk add --no-cache openssh unzip && adduser -D -s /bin/sh smw \
 && ssh-keygen -q -t ed25519 -N '' -f /etc/ssh/key_a && ssh-keygen -q -t ed25519 -N '' -f /etc/ssh/key_b
COPY id.pub /home/smw/.ssh/authorized_keys
RUN chown -R smw:smw /home/smw/.ssh && chmod 700 /home/smw/.ssh && chmod 600 /home/smw/.ssh/authorized_keys \
 && for d in a b c; do r=/home/smw/server/$d; mkdir -p $r/Engine/Binaries/Linux $r/FactoryGame/Mods/HandMade \
 && touch $r/FactoryServer.sh && echo mine > $r/FactoryGame/Mods/HandMade/file.txt \
 && echo '{"Changelist":520140}' > $r/Engine/Binaries/Linux/FactoryServer-Linux-Shipping.version; done \
 && chown -R smw:smw /home/smw/server
CMD sh -c 'echo "smw:$SMW_PASS" | chpasswd 2>/dev/null; \
 /usr/sbin/sshd -p 2202 -h /etc/ssh/key_b -o PasswordAuthentication=yes -o "ForceCommand=internal-sftp" -o "Subsystem=sftp internal-sftp"; \
 exec /usr/sbin/sshd -D -e -p 2201 -h /etc/ssh/key_a -o PasswordAuthentication=yes'
D
cp "$work/id.pub" "$work/id.pub.tmp" && mv "$work/id.pub.tmp" "$work/id.pub"
docker build -q -t smw-sftp-test "$work" >/dev/null
docker run -d --rm --name "$name" -e SMW_PASS="$pass" -p 127.0.0.1:2201:2201 -p 127.0.0.1:2202:2202 smw-sftp-test >/dev/null
for _ in $(seq 30); do (exec 3<>/dev/tcp/127.0.0.1/2201) 2>/dev/null && break; sleep 0.3; done

SMW_SFTP_SHELL=127.0.0.1:2201 SMW_SFTP_ONLY=127.0.0.1:2202 SMW_SFTP_USER=smw SMW_SFTP_PASS="$pass" \
SMW_SFTP_KEY="$work/id" SMW_SFTP_ROOT=/home/smw/server \
  cargo test -p smw-core --test sftp -- --ignored --test-threads=1 "$@"
