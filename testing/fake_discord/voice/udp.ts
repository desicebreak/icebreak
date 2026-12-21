// The voice server's UDP socket.
import { args } from "../base/config.ts";
import {
  callAudio,
  discovery,
  discoveryOff,
  received,
  receivedAudio,
  receivedRtx,
  voicePrimes,
} from "./voice_types.ts";
import { callCameras, cameraWatchers } from "./cameras.ts";
import { peers, viewerKeys, watchers } from "./streaming.ts";
import { openRtp, receiveAudio, receiveCallAudio, receiveRtx, receiveVideo } from "./rtp.ts";

export const udp = await Bun.udpSocket({
  hostname: args.host,
  socket: {
    error(socketOrError, error) {
      // Bun can report an ICMP error after a viewer closes its UDP port.
      // Bun 1.4.4 passes the error as the only argument.
      const failure = (error ?? socketOrError) as Error & { code?: string; syscall?: string };
      if (failure.code !== "ECONNREFUSED" || failure.syscall !== "recv") throw failure;
    },
    data(socket, data, port, address) {
      if (data.length < 8) voicePrimes.push(data.toString("hex"));
      if (data.length === 74 && data.readUInt16BE(0) === 1) voicePrimes.push("discovery");
      // IP discovery: type 1, length 70, SSRC, then the answer fills in the address.
      if (discoveryOff && data.length === 74 && data.readUInt16BE(0) === 1) return;
      if (data.length !== 74 || data.readUInt16BE(0) !== 1) {
        if (data.length > 12 && (data[0]! & 0xc0) === 0x80 && !(data[1]! >= 192 && data[1]! <= 223)) {
          const ssrc = data.readUInt32BE(8);
          const sound = receivedAudio.get(ssrc);
          const resent = receivedRtx.get(ssrc);
          const call = callAudio.get(ssrc);
          if (call) receiveCallAudio(call, ssrc, data);
          else if (sound) receiveAudio(sound, data);
          else if (resent) receiveRtx(resent, data);
          else receiveVideo(data);
        }
        // A streamer's RTCP sender report, from its video or audio SSRC.
        if (data.length >= 8 && data[1] === 200) {
          const sender = data.readUInt32BE(4);
          const stream = received.get(sender) ?? callCameras.get(sender) ?? receivedAudio.get(sender);
          const report = stream && openRtp(data, stream.key, true);
          if (stream && report && report.length >= 28) {
            if (received.has(sender) || callCameras.has(sender)) {
              stream.senderReports++;
              stream.reportedPackets = report.readUInt32BE(20);
            } else {
              stream.audioSenderReports++;
            }
          }
        }
        // RTCP feedback with a picture loss indication, from a viewer's SSRC.
        // A call's names the camera after the sender, encrypted.
        const watcherOf = () => {
          const sender = data.readUInt32BE(4);
          const key = viewerKeys.get(sender);
          const plain = !watchers.has(sender) && key ? openRtp(data, key, true) : undefined;
          return watchers.get(sender) ?? (plain && plain.length >= 12 ? cameraWatchers.get(`${sender}:${plain.readUInt32BE(8)}`) : undefined);
        };
        if (data.length >= 8 && data[1] === 206 && (data[0]! & 0x1f) === 1) {
          const watcher = watcherOf();
          if (watcher) watcher.keyframeRequests++;
        }
        // A viewer's generic NACK: the packets it asks for again.
        const asking = data.length >= 8 && data[1] === 205 && (data[0]! & 0x1f) === 1 ? watcherOf() : undefined;
        const viewer = asking && viewerKeys.get(data.readUInt32BE(4));
        const nack = asking && viewer && openRtp(data, viewer, true);
        if (asking && nack) {
          asking.repairs.nacks++;
          for (let at = 12; at + 4 <= nack.length; at += 4) {
            const first = nack.readUInt16BE(at);
            const mask = nack.readUInt16BE(at + 2);
            asking.resend?.(first);
            for (let bit = 0; bit < 16; bit++) if (mask & (1 << bit)) asking.resend?.((first + bit + 1) & 0xffff);
          }
        }
        const reporting = data.length >= 8 && data[1] === 201 ? watchers.get(data.readUInt32BE(4)) : undefined;
        if (reporting) reporting.repairs.receiverReports++;
        return;
      }
      if (discovery.drop > 0) {
        discovery.drop--;
        discovery.dropped++;
        return;
      }
      discovery.answered++;
      peers.set(data.readUInt32BE(4), { address, port });
      const answer = Buffer.alloc(74);
      answer.writeUInt16BE(2, 0);
      answer.writeUInt16BE(70, 2);
      answer.writeUInt32BE(data.readUInt32BE(4), 4);
      answer.write(address, 8, "ascii");
      answer.writeUInt16BE(port, 72);
      socket.send(answer, port, address);
    },
  },
});
