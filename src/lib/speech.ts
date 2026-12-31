export interface RecordedAudio {
  wavBase64: string;
  durationMs: number;
}

export interface VoiceRecorder {
  stop: () => Promise<RecordedAudio | null>;
  cancel: () => void;
}

export interface VoiceRecordingOptions {
  maxDurationMs?: number;
  onAutoStop?: () => void;
}

const TARGET_SAMPLE_RATE = 16_000;
const MAX_RECORDING_MS = 60_000;

type AudioContextConstructor = new () => AudioContext;
type MediaRecorderConstructor = new (stream: MediaStream, options?: MediaRecorderOptions) => MediaRecorder;

function audioContextConstructor(): AudioContextConstructor | null {
  if (typeof window === "undefined") return null;
  const candidate = window as unknown as {
    AudioContext?: AudioContextConstructor;
    webkitAudioContext?: AudioContextConstructor;
  };
  return candidate.AudioContext ?? candidate.webkitAudioContext ?? null;
}

export function speechRecordingSupported(): boolean {
  return (
    typeof navigator !== "undefined" &&
    typeof navigator.mediaDevices?.getUserMedia === "function" &&
    typeof MediaRecorder !== "undefined" &&
    audioContextConstructor() !== null
  );
}

export function resampleTo16k(samples: Float32Array, sampleRate: number): Float32Array {
  if (samples.length === 0 || !Number.isFinite(sampleRate) || sampleRate <= 0) {
    return new Float32Array(0);
  }
  if (Math.round(sampleRate) === TARGET_SAMPLE_RATE) {
    return samples.slice();
  }
  const ratio = sampleRate / TARGET_SAMPLE_RATE;
  const outputLength = Math.max(1, Math.round(samples.length / ratio));
  const output = new Float32Array(outputLength);
  if (ratio > 1) {
    for (let index = 0; index < outputLength; index += 1) {
      const start = Math.floor(index * ratio);
      const end = Math.min(samples.length, Math.max(start + 1, Math.floor((index + 1) * ratio)));
      let sum = 0;
      for (let cursor = start; cursor < end; cursor += 1) sum += samples[cursor];
      output[index] = sum / (end - start);
    }
    return output;
  }
  for (let index = 0; index < outputLength; index += 1) {
    const position = index * ratio;
    const left = Math.floor(position);
    const right = Math.min(samples.length - 1, left + 1);
    const fraction = position - left;
    output[index] = samples[left] + (samples[right] - samples[left]) * fraction;
  }
  return output;
}

export function encodeWav16kMono(samples: Float32Array): Uint8Array {
  const dataBytes = samples.length * 2;
  const buffer = new ArrayBuffer(44 + dataBytes);
  const view = new DataView(buffer);
  const writeText = (offset: number, text: string) => {
    for (let index = 0; index < text.length; index += 1) {
      view.setUint8(offset + index, text.charCodeAt(index));
    }
  };
  writeText(0, "RIFF");
  view.setUint32(4, 36 + dataBytes, true);
  writeText(8, "WAVE");
  writeText(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, TARGET_SAMPLE_RATE, true);
  view.setUint32(28, TARGET_SAMPLE_RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeText(36, "data");
  view.setUint32(40, dataBytes, true);
  for (let index = 0; index < samples.length; index += 1) {
    const clamped = Math.max(-1, Math.min(1, samples[index]));
    const value = clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff;
    view.setInt16(44 + index * 2, Math.round(value), true);
  }
  return new Uint8Array(buffer);
}

export function bytesToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x8000;
  let binary = "";
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    const chunk = bytes.subarray(offset, offset + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}

function preferredRecordingMimeType(): string | undefined {
  if (typeof MediaRecorder === "undefined" || typeof MediaRecorder.isTypeSupported !== "function") {
    return undefined;
  }
  return ["audio/webm;codecs=opus", "audio/ogg;codecs=opus", "audio/mp4"].find((mimeType) =>
    MediaRecorder.isTypeSupported(mimeType),
  );
}

async function decodeRecordedBlob(
  blob: Blob,
  AudioContextClass: AudioContextConstructor,
): Promise<{ samples: Float32Array; sampleRate: number; durationMs: number } | null> {
  const context = new AudioContextClass();
  try {
    const decoded = await context.decodeAudioData(await blob.arrayBuffer());
    if (decoded.numberOfChannels === 0 || decoded.length === 0) return null;
    const samples = new Float32Array(decoded.length);
    for (let channel = 0; channel < decoded.numberOfChannels; channel += 1) {
      const source = decoded.getChannelData(channel);
      for (let index = 0; index < samples.length; index += 1) {
        samples[index] += source[index] / decoded.numberOfChannels;
      }
    }
    return {
      samples,
      sampleRate: decoded.sampleRate,
      durationMs: Math.round(decoded.duration * 1000),
    };
  } finally {
    try {
      await context.close();
    } catch {
    }
  }
}

export function voiceErrorMessage(error: unknown, fallback: string): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error && typeof error === "object") {
    const value = error as { message?: unknown; name?: unknown };
    if (value.name === "NotAllowedError" || value.name === "SecurityError") {
      return "没有麦克风权限，请在系统设置中允许 CodeCauldron 使用麦克风";
    }
    if (value.name === "NotFoundError" || value.name === "DevicesNotFoundError") {
      return "没有检测到可用的麦克风";
    }
    if (typeof value.message === "string" && value.message.trim()) return value.message;
  }
  return fallback;
}

export async function startVoiceRecording(options: VoiceRecordingOptions = {}): Promise<VoiceRecorder> {
  const AudioContextClass = audioContextConstructor();
  const RecorderClass =
    typeof MediaRecorder === "undefined"
      ? null
      : (MediaRecorder as unknown as MediaRecorderConstructor);
  if (
    !AudioContextClass ||
    !RecorderClass ||
    typeof navigator === "undefined" ||
    !navigator.mediaDevices?.getUserMedia
  ) {
    throw new Error("当前环境不支持麦克风录音");
  }
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: {
      channelCount: 1,
      echoCancellation: true,
      noiseSuppression: true,
      autoGainControl: true,
    },
  });

  let mediaRecorder: MediaRecorder;
  try {
    const mimeType = preferredRecordingMimeType();
    mediaRecorder = mimeType
      ? new RecorderClass(stream, { mimeType })
      : new RecorderClass(stream);
  } catch (error) {
    stream.getTracks().forEach((track) => track.stop());
    throw error;
  }

  const chunks: Blob[] = [];
  let settled = false;
  let resolveStopped: (blob: Blob) => void = () => undefined;
  let rejectStopped: (error: unknown) => void = () => undefined;
  const stopped = new Promise<Blob>((resolve, reject) => {
    resolveStopped = resolve;
    rejectStopped = reject;
  });
  void stopped.catch(() => undefined);
  const finishStop = (blob: Blob) => {
    if (settled) return;
    settled = true;
    resolveStopped(blob);
  };

  mediaRecorder.ondataavailable = (event) => {
    if (event.data.size > 0) chunks.push(event.data);
  };
  mediaRecorder.onerror = (event) => {
    if (settled) return;
    settled = true;
    const recorderError = (event as Event & { error?: unknown }).error;
    rejectStopped(recorderError ?? new Error("录音失败"));
  };
  mediaRecorder.onstop = () => {
    finishStop(new Blob(chunks, { type: mediaRecorder.mimeType || "audio/webm" }));
  };

  try {
    mediaRecorder.start(250);
  } catch (error) {
    stream.getTracks().forEach((track) => track.stop());
    throw error;
  }

  let finished = false;
  let cancelled = false;
  const release = () => {
    stream.getTracks().forEach((track) => track.stop());
  };
  const maxDurationMs = Math.min(options.maxDurationMs ?? MAX_RECORDING_MS, MAX_RECORDING_MS);
  const autoStopTimer = setTimeout(() => {
    if (!finished && !cancelled) options.onAutoStop?.();
  }, maxDurationMs);

  return {
    stop: async () => {
      if (finished) return null;
      finished = true;
      clearTimeout(autoStopTimer);
      try {
        if (mediaRecorder.state === "inactive") {
          finishStop(new Blob(chunks, { type: mediaRecorder.mimeType || "audio/webm" }));
        } else {
          mediaRecorder.stop();
        }
        const blob = await stopped;
        if (cancelled || blob.size === 0) return null;
        const decoded = await decodeRecordedBlob(blob, AudioContextClass);
        if (!decoded) return null;
        const resampled = resampleTo16k(decoded.samples, decoded.sampleRate);
        const wav = encodeWav16kMono(resampled);
        return {
          wavBase64: bytesToBase64(wav),
          durationMs: decoded.durationMs,
        };
      } finally {
        release();
      }
    },
    cancel: () => {
      if (finished) return;
      cancelled = true;
      finished = true;
      clearTimeout(autoStopTimer);
      try {
        if (mediaRecorder.state !== "inactive") mediaRecorder.stop();
      } catch {
      }
      finishStop(new Blob());
      release();
    },
  };
}
