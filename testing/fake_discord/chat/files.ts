// Uploaded and generated files, and how attachments are put on the wire.

export type File = {
  id: string;
  channel: string;
  filename: string;
  contentType: string;
  data: Uint8Array;
  width?: number;
  height?: number;
  /** Draws the image at a requested size, as Discord's media proxy does. */
  draw?: (width: number, height: number) => Uint8Array;
  /** A voice message's recording: how long it plays, and its loudness. */
  voice?: { seconds: number; waveform: Uint8Array };
  /** Its alt text. */
  description?: string;
};

export const files = new Map<string, File>();

export const scaled = new Map<string, Uint8Array>();

export function addFile(file: File): File {
  files.set(`${file.channel}/${file.id}/${file.filename}`, file);
  return file;
}

export function wireAttachment(file: File, origin: string) {
  const path = `attachments/${file.channel}/${file.id}/${encodeURIComponent(file.filename)}`;
  return {
    id: file.id,
    filename: file.filename,
    size: file.data.length,
    url: `${origin}/${path}`,
    proxy_url: `${origin}/media/${path}`,
    content_type: file.contentType,
    ...(file.description ? { description: file.description } : {}),
    ...(file.width ? { width: file.width, height: file.height } : {}),
    ...(file.voice
      ? { duration_secs: file.voice.seconds, waveform: Buffer.from(file.voice.waveform).toString("base64") }
      : {}),
  };
}

/** A PNG's, GIF's or AVIF's size, as Discord gives an image attachment's. */
export function imageSize(data: Uint8Array): { width: number; height: number } | undefined {
  const view = new DataView(data.buffer, data.byteOffset);
  if (data.length >= 24 && data[0] === 137 && data[1] === 80) {
    return { width: view.getUint32(16), height: view.getUint32(20) };
  }
  if (data.length >= 10 && new TextDecoder().decode(data.subarray(0, 3)) === "GIF") {
    return { width: view.getUint16(6, true), height: view.getUint16(8, true) };
  }
  // An AVIF says its size in its `ispe` box, after a version and flags.
  const ispe = Buffer.from(data.subarray(0, 4096)).indexOf("ispe");
  if (ispe > 0 && data.length >= ispe + 16) {
    return { width: view.getUint32(ispe + 8), height: view.getUint32(ispe + 12) };
  }
  return undefined;
}

export function contentType(filename: string): string {
  const extension = filename.split(".").pop()?.toLowerCase() ?? "";
  const types: Record<string, string> = {
    png: "image/png",
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    gif: "image/gif",
    webp: "image/webp",
    avif: "image/avif",
    mp4: "video/mp4",
    webm: "video/webm",
    mov: "video/quicktime",
    mp3: "audio/mpeg",
    ogg: "audio/ogg",
    wav: "audio/wav",
    txt: "text/plain; charset=utf-8",
  };
  return types[extension] ?? "application/octet-stream";
}
