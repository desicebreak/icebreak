"""Wait until the local stack's LiveKit takes a join, not just a connection.

LiveKit's port opens, and its health check answers, before a join gets
through: a test that joins at once can find its first seconds of media
missing. This creates a room through LiveKit's room API, joins it over the
signal WebSocket until the join response comes, and deletes the room.
Only the standard library, and the stack's test-only key.
"""

import base64
import hashlib
import hmac
import json
import os
import socket
import time
import urllib.request
import uuid

HOST, PORT = "localhost", 17880
KEY, SECRET = "icebreak-test", "icebreak-test-secret-do-not-deploy"


def token(identity, grants):
    def part(value):
        return base64.urlsafe_b64encode(json.dumps(value).encode()).rstrip(b"=")

    now = int(time.time())
    claims = {"iss": KEY, "sub": identity, "nbf": now - 5, "exp": now + 300, "video": grants}
    signed = part({"alg": "HS256", "typ": "JWT"}) + b"." + part(claims)
    signature = hmac.new(SECRET.encode(), signed, hashlib.sha256).digest()
    return (signed + b"." + base64.urlsafe_b64encode(signature).rstrip(b"=")).decode()


def rooms(method, body):
    request = urllib.request.Request(
        f"http://{HOST}:{PORT}/twirp/livekit.RoomService/{method}",
        data=json.dumps(body).encode(),
        headers={"Content-Type": "application/json",
                 "Authorization": "Bearer " + token("probe", {"roomCreate": True})},
        method="POST")
    with urllib.request.urlopen(request, timeout=5):
        pass


def joins(room):
    """Whether the signal connection's first message is a join response."""
    access = token("probe", {"room": room, "roomJoin": True})
    with socket.create_connection((HOST, PORT), timeout=5) as connection:
        key = base64.b64encode(os.urandom(16)).decode()
        connection.sendall((
            f"GET /rtc?access_token={access}&auto_subscribe=1&protocol=15&sdk=rust HTTP/1.1\r\n"
            f"Host: {HOST}:{PORT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        reply = b""
        while b"\r\n\r\n" not in reply:
            chunk = connection.recv(4096)
            if not chunk:
                return False
            reply += chunk
        if not reply.startswith(b"HTTP/1.1 101"):
            return False
        frame = reply.split(b"\r\n\r\n", 1)[1]
        while len(frame) < 3:
            chunk = connection.recv(4096)
            if not chunk:
                return False
            frame += chunk
        # A binary frame whose payload starts with SignalResponse's field 1,
        # `join`, as a length-delimited protobuf field.
        length = frame[1] & 0x7F
        start = 2 + {126: 2, 127: 8}.get(length, 0)
        while len(frame) <= start:
            frame += connection.recv(4096)
        return frame[0] & 0x0F == 0x2 and frame[start] == 0x0A


def wait(within=90):
    deadline = time.monotonic() + within
    last = "no answer"
    while time.monotonic() < deadline:
        room = f"icebreak-ready-{uuid.uuid4().hex[:8]}"
        try:
            rooms("CreateRoom", {"name": room})
            try:
                if joins(room):
                    return
                last = "the join got no join response"
            finally:
                rooms("DeleteRoom", {"room": room})
        except OSError as error:
            last = str(error)
        time.sleep(1)
    raise SystemExit(f"LiveKit didn't take a join within {within} s ({last}); is scripts/test-stack up running?")


if __name__ == "__main__":
    wait()
    print("LiveKit takes a join.")
