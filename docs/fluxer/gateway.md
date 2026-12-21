# The Gateway

## One connection per account

Each account has its own connection, its own sequence, its own resume buffer and
its own backoff. A lost line on one account is not an event on another.

## The connection

The discovered Gateway URL keeps its own query, and the connection adds

    v=1&encoding=json&compress=zstd-stream&stream=1

Compression is for the whole connection, Hello included. A decoder is therefore
made once when the socket opens and fed every frame in order: a decoder per frame
would lose the dictionary the next frame depends on. A frame may arrive in
pieces and a piece may carry more than one frame, so the decoder keeps the
partial input and hands out one frame at a time.

A stream belongs to one connection and starts again, magic and dictionary, on
the next, so every socket gets fresh codecs: reading a new stream through the
decoder the last one filled is what shows up as `Data corruption detected` after
a reconnect. The session is untouched by that, which is what a resume names.

## The envelope

Every frame is `{ op, d?, s?, t? }`. Every documented opcode has a number here,
and an opcode this build does not know is kept rather than treated as a protocol
error. Opcode 5 is reserved for the server, and nothing in this crate builds it.

## The session

`Hello` sets the heartbeat interval, and the first heartbeat is jittered into it
so many accounts on one instance do not beat together. A server heartbeat is
acknowledged at once. `Heartbeat ACK` clears the outstanding beat.

**A dispatch is acknowledged only when the tracker has applied it.** `Session::dispatch`
keeps the frame in a bounded replay buffer and returns its sequence; `Session::applied`
records it. The next heartbeat and any resume use that sequence.
