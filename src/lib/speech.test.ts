import { describe, expect, it } from "vitest";
import { bytesToBase64, encodeWav16kMono, resampleTo16k, voiceErrorMessage } from "./speech";

describe("offline speech audio", () => {
  it("resamples 48 kHz audio down to 16 kHz and preserves the level", () => {
    const input = new Float32Array(48_000);
    input.fill(0.25);
    const output = resampleTo16k(input, 48_000);
    expect(output.length).toBe(16_000);
    expect(output[0]).toBeCloseTo(0.25, 5);
    expect(output[15_999]).toBeCloseTo(0.25, 5);
  });

  it("resamples 22.05 kHz audio to 16 kHz", () => {
    const input = new Float32Array(22_050);
    input.fill(-0.5);
    const output = resampleTo16k(input, 22_050);
    expect(output.length).toBe(16_000);
    expect(output[8_000]).toBeCloseTo(-0.5, 5);
  });

  it("writes a valid 16 kHz mono PCM16 WAV file", () => {
    const wav = encodeWav16kMono(new Float32Array([0, 0.5, -0.5]));
    expect(wav.length).toBe(44 + 6);
    const view = new DataView(wav.buffer, wav.byteOffset, wav.byteLength);
    expect(String.fromCharCode(...wav.slice(0, 4))).toBe("RIFF");
    expect(String.fromCharCode(...wav.slice(8, 12))).toBe("WAVE");
    expect(view.getUint16(20, true)).toBe(1);
    expect(view.getUint16(22, true)).toBe(1);
    expect(view.getUint32(24, true)).toBe(16_000);
    expect(view.getUint16(34, true)).toBe(16);
    expect(view.getUint32(40, true)).toBe(6);
    expect(view.getInt16(44, true)).toBe(0);
    expect(view.getInt16(46, true)).toBeGreaterThan(16_000);
    expect(view.getInt16(48, true)).toBeLessThan(-16_000);
  });

  it("encodes WAV bytes to base64", () => {
    expect(bytesToBase64(new Uint8Array([82, 73, 70, 70]))).toBe(btoa("RIFF"));
  });

  it("maps microphone permission errors to a readable notice", () => {
    const error = Object.assign(new Error("denied"), { name: "NotAllowedError" });
    expect(voiceErrorMessage(error, "fallback")).toContain("麦克风");
    expect(voiceErrorMessage({ code: "SPEECH_EMPTY", message: "没有识别到语音内容" }, "fallback")).toBe(
      "没有识别到语音内容",
    );
    expect(voiceErrorMessage(undefined, "fallback")).toBe("fallback");
  });
});
