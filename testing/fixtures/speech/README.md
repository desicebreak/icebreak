Two short spoken sentences, for the audio A/B tests (Opus in
`icebreak-discord-voice-net`, echo cancellation in `icebreak-discord-voice`):
2.5 s each, raw signed 16-bit little-endian mono at 48 kHz, no header.
Synthesised with eSpeak NG, so nobody's voice is recorded:

```sh
espeak-ng -v en-us -s 165 -w a.wav "The quick brown fox jumps over the lazy dog, then calls a friend on the radio."
espeak-ng -v en-gb -p 30 -s 150 -w b.wav "Can you hear me now? I think the echo is gone."
sox a.wav -r 48000 -b 16 -e signed -c 1 -L speech-near.s16 trim 0 2.5
sox b.wav -r 48000 -b 16 -e signed -c 1 -L speech-far.s16 trim 0 2.5
```
