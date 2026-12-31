use cc_core::error::{CcError, CcResult};
use serde::Serialize;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const MAX_WAV_BYTES: usize = 8 * 1024 * 1024;
const MAX_DURATION_SECONDS: f64 = 60.0;
const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(120);
const MODEL_FILENAME: &str = "ggml-small-q5_1.bin";
const SIMPLIFIED_CHINESE_PROMPT: &str = "以下是普通话的句子，请使用简体中文。";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechResult {
    pub text: String,
    pub language: Option<String>,
    pub duration_ms: u64,
    pub engine: String,
}

#[derive(Debug, Clone, Copy)]
struct WavInfo {
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    data_bytes: u32,
}

impl WavInfo {
    fn duration_ms(self) -> u64 {
        let bytes_per_second = self.sample_rate as f64 * self.channels as f64 * (self.bits_per_sample as f64 / 8.0);
        if bytes_per_second <= 0.0 {
            return 0;
        }
        (self.data_bytes as f64 / bytes_per_second * 1000.0).round() as u64
    }
}

#[tauri::command]
pub async fn transcribe_audio(app: AppHandle, wav_base64: String) -> CcResult<SpeechResult> {
    let resource_dirs = speech_resource_dirs(&app);
    tauri::async_runtime::spawn_blocking(move || transcribe_audio_impl(&wav_base64, &resource_dirs))
        .await
        .map_err(|error| CcError::new("TASK_FAILED", format!("语音识别任务失败: {error}")))?
}

fn speech_resource_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        dirs.push(dir.join("speech"));
        dirs.push(dir.join("resources").join("speech"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("speech"));
            dirs.push(parent.join("resources").join("speech"));
        }
    }
    if let Ok(custom) = std::env::var("CODECAULDRON_SPEECH_DIR") {
        if !custom.trim().is_empty() {
            dirs.push(PathBuf::from(custom));
        }
    }
    dirs.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("speech"),
    );
    dirs
}

fn find_whisper_binary(dirs: &[PathBuf]) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["whisper-cli.exe"]
    } else {
        &["whisper-cli"]
    };
    dirs.iter()
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

fn find_model(dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        let preferred = dir.join(MODEL_FILENAME);
        if preferred.is_file() {
            return Some(preferred);
        }
    }
    for dir in dirs {
        let mut candidates: Vec<PathBuf> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("ggml-") && name.ends_with(".bin"))
            })
            .collect();
        candidates.sort();
        if let Some(found) = candidates.into_iter().next() {
            return Some(found);
        }
    }
    None
}

fn decode_base64_wav(input: &str) -> CcResult<Vec<u8>> {
    let trimmed = input.trim();
    let payload = trimmed
        .strip_prefix("data:audio/wav;base64,")
        .or_else(|| trimmed.strip_prefix("data:audio/wave;base64,"))
        .unwrap_or(trimmed);
    if payload.is_empty() {
        return Err(CcError::validation("没有可识别的录音数据"));
    }
    if payload.len() > MAX_WAV_BYTES * 2 {
        return Err(CcError::validation("录音数据过大"));
    }
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .map_err(|error| CcError::validation(format!("录音数据解码失败: {error}")))?;
    if bytes.len() > MAX_WAV_BYTES {
        return Err(CcError::validation("录音数据过大"));
    }
    Ok(bytes)
}

fn parse_wav_header(bytes: &[u8]) -> CcResult<WavInfo> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(CcError::validation("录音不是有效的 WAV 文件"));
    }
    let mut offset = 12usize;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data_bytes: Option<u32> = None;
    while offset + 8 <= bytes.len() {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        let body_start = offset + 8;
        let body_end = body_start.saturating_add(chunk_size as usize);
        if body_end > bytes.len() {
            return Err(CcError::validation("录音 WAV 数据不完整"));
        }
        if chunk_id == b"fmt " && chunk_size >= 16 {
            let audio_format = u16::from_le_bytes([bytes[body_start], bytes[body_start + 1]]);
            let channels = u16::from_le_bytes([bytes[body_start + 2], bytes[body_start + 3]]);
            let sample_rate = u32::from_le_bytes([
                bytes[body_start + 4],
                bytes[body_start + 5],
                bytes[body_start + 6],
                bytes[body_start + 7],
            ]);
            let bits_per_sample =
                u16::from_le_bytes([bytes[body_start + 14], bytes[body_start + 15]]);
            format = Some((audio_format, channels, sample_rate, bits_per_sample));
        } else if chunk_id == b"data" {
            data_bytes = Some(chunk_size);
        }
        offset = body_end + (chunk_size as usize % 2);
    }
    let (audio_format, channels, sample_rate, bits_per_sample) =
        format.ok_or_else(|| CcError::validation("录音缺少 WAV 格式头"))?;
    if audio_format != 1 {
        return Err(CcError::validation("录音必须是未压缩 PCM 格式"));
    }
    if channels != 1 || bits_per_sample != 16 || sample_rate != 16_000 {
        return Err(CcError::validation(
            "录音必须是 16 kHz 单声道 16 位 PCM",
        ));
    }
    let data_bytes = data_bytes.ok_or_else(|| CcError::validation("录音缺少音频数据"))?;
    if data_bytes == 0 {
        return Err(CcError::validation("录音内容为空"));
    }
    let info = WavInfo {
        sample_rate,
        channels,
        bits_per_sample,
        data_bytes,
    };
    if info.duration_ms() < 150 {
        return Err(CcError::validation("录音太短，请按住多说几个字"));
    }
    if info.duration_ms() as f64 / 1000.0 > MAX_DURATION_SECONDS + 0.5 {
        return Err(CcError::validation("单次录音不能超过 60 秒"));
    }
    Ok(info)
}

fn is_non_speech_tag(segment: &str) -> bool {
    let trimmed = segment.trim();
    if trimmed.is_empty() || trimmed.chars().all(|ch| matches!(ch, '♪' | '♫' | ' ')) {
        return true;
    }
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .or_else(|| {
            trimmed
                .strip_prefix('(')
                .and_then(|value| value.strip_suffix(')'))
        })
        .or_else(|| {
            trimmed
                .strip_prefix('（')
                .and_then(|value| value.strip_suffix('）'))
        })
        .or_else(|| {
            trimmed
                .strip_prefix('【')
                .and_then(|value| value.strip_suffix('】'))
        });
    let Some(inner) = inner else {
        return false;
    };
    let normalized = inner.trim().to_lowercase();
    if normalized.is_empty() {
        return true;
    }
    [
        "music",
        "sound",
        "noise",
        "silence",
        "blank_audio",
        "applause",
        "laughter",
        "音乐",
        "声音",
        "噪音",
        "静音",
        "掌声",
        "笑声",
    ]
    .iter()
    .any(|marker| normalized.contains(marker))
}

fn clean_transcription(raw: &str) -> String {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !is_non_speech_tag(line))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn transcribe_audio_impl(wav_base64: &str, resource_dirs: &[PathBuf]) -> CcResult<SpeechResult> {
    let bytes = decode_base64_wav(wav_base64)?;
    let info = parse_wav_header(&bytes)?;

    let binary = find_whisper_binary(resource_dirs).ok_or_else(|| {
        CcError::new("SPEECH_UNAVAILABLE", "离线语音引擎缺失，请重新安装 CodeCauldron")
    })?;
    let model = find_model(resource_dirs).ok_or_else(|| {
        CcError::new("SPEECH_UNAVAILABLE", "离线语音模型缺失，请重新安装 CodeCauldron")
    })?;

    let workspace = tempfile::Builder::new()
        .prefix("cc-speech-")
        .tempdir()
        .map_err(|error| CcError::io("无法创建语音临时目录", error))?;
    let input_path = workspace.path().join("input.wav");
    let output_prefix = workspace.path().join("result");
    let log_path = workspace.path().join("whisper.log");
    fs::write(&input_path, &bytes).map_err(|error| CcError::io("无法写入录音文件", error))?;

    let mut command = Command::new(&binary);
    command
        .arg("-m")
        .arg(&model)
        .arg("-f")
        .arg(&input_path)
        .arg("-l")
        .arg("auto")
        .arg("--prompt")
        .arg(SIMPLIFIED_CHINESE_PROMPT)
        .arg("-otxt")
        .arg("-oj")
        .arg("-of")
        .arg(&output_prefix)
        .arg("-nt")
        .arg("-np")
        .arg("-t")
        .arg("4")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    let log_file = File::create(&log_path).map_err(|error| CcError::io("无法创建识别日志", error))?;
    command.stderr(Stdio::from(log_file));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command
        .spawn()
        .map_err(|error| CcError::io("无法启动离线语音引擎", error))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > TRANSCRIBE_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CcError::new("SPEECH_TIMEOUT", "语音识别超时，请缩短录音后重试"));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(error) => {
                let _ = child.kill();
                return Err(CcError::io("等待语音识别失败", error));
            }
        }
    };
    if !status.success() {
        let mut log_text = String::new();
        if let Ok(mut file) = File::open(&log_path) {
            let _ = file.read_to_string(&mut log_text);
        }
        let tail: String = log_text
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(CcError::new(
            "SPEECH_FAILED",
            format!(
                "离线语音识别失败（退出码 {}）{}",
                status.code().unwrap_or(-1),
                if tail.is_empty() { String::new() } else { format!(": {tail}") }
            ),
        ));
    }

    let text_path = output_prefix.with_extension("txt");
    let json_path = output_prefix.with_extension("json");
    let mut text = fs::read_to_string(&text_path)
        .map_err(|error| CcError::io("读取语音识别结果失败", error))?
        .replace('\u{feff}', "");
    let mut language: Option<String> = None;
    if let Ok(json_text) = fs::read_to_string(&json_path)
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&json_text)
    {
        if text.trim().is_empty()
            && let Some(segments) = value.get("transcription").and_then(|item| item.as_array())
        {
            text = segments
                .iter()
                .filter_map(|segment| segment.get("text").and_then(|part| part.as_str()))
                .collect::<Vec<_>>()
                .join("");
        }
        language = value
            .get("result")
            .and_then(|result| result.get("language"))
            .and_then(|item| item.as_str())
            .map(str::to_string);
    }
    let text = clean_transcription(&text);
    if text.is_empty() {
        return Err(CcError::new(
            "SPEECH_EMPTY",
            "没有识别到语音内容，请靠近麦克风再试一次",
        ));
    }
    Ok(SpeechResult {
        text,
        language,
        duration_ms: info.duration_ms(),
        engine: "whisper.cpp 1.9.6 / small-q5_1".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm_wav(duration_ms: u32) -> Vec<u8> {
        let sample_rate = 16_000u32;
        let samples = sample_rate * duration_ms / 1000;
        let data_len = samples * 2;
        let mut wav = Vec::with_capacity(44 + data_len as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.extend(std::iter::repeat_n(0u8, data_len as usize));
        wav
    }

    #[test]
    fn accepts_16khz_mono_pcm16_wav_with_or_without_data_uri_prefix() {
        let wav = pcm_wav(1_000);
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&wav);
        let decoded = decode_base64_wav(&encoded).expect("plain base64 decodes");
        let info = parse_wav_header(&decoded).expect("wav header is valid");
        assert_eq!(info.duration_ms(), 1_000);
        let prefixed = decode_base64_wav(&format!("data:audio/wav;base64,{encoded}"))
            .expect("data uri prefix decodes");
        assert_eq!(prefixed, wav);
    }

    #[test]
    fn rejects_stereo_wav_and_oversized_recordings() {
        let mut wav = pcm_wav(1_000);
        wav[22] = 2;
        let error = parse_wav_header(&wav).expect_err("stereo must be rejected");
        assert_eq!(error.code, "VALIDATION_ERROR");

        let long = pcm_wav(61_500);
        let error = parse_wav_header(&long).expect_err("over 60s must be rejected");
        assert_eq!(error.code, "VALIDATION_ERROR");
    }

    #[test]
    fn rejects_empty_or_corrupt_audio() {
        assert!(parse_wav_header(b"not a wav").is_err());
        assert!(decode_base64_wav("   ").is_err());
        assert!(decode_base64_wav("!!!!").is_err());
        let silent = pcm_wav(100);
        assert!(parse_wav_header(&silent).is_err());
    }

    #[test]
    fn removes_whisper_non_speech_captions_without_dropping_real_requests() {
        assert_eq!(clean_transcription("[Sounds of the train]\n"), "");
        assert_eq!(clean_transcription("(music)\n[BLANK_AUDIO]"), "");
        assert_eq!(
            clean_transcription("[Music]\n美化登录页面，修复接口报错。\n(掌声)"),
            "美化登录页面，修复接口报错。"
        );
        assert_eq!(
            clean_transcription("[API] 返回 504，帮我修复"),
            "[API] 返回 504，帮我修复"
        );
    }

    #[test]
    #[ignore = "needs CC_SPEECH_TEST_WAV pointing at a real 16 kHz mono PCM16 speech WAV"]
    fn transcribes_real_speech_with_bundled_whisper() {
        use base64::Engine as _;
        let path = std::env::var("CC_SPEECH_TEST_WAV").expect("set CC_SPEECH_TEST_WAV");
        let bytes = fs::read(&path).expect("read test wav");
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("speech")];
        let result = transcribe_audio_impl(&encoded, &dirs).expect("transcription succeeds");
        assert!(!result.text.trim().is_empty());
        eprintln!(
            "text={} language={:?} duration_ms={} engine={}",
            result.text, result.language, result.duration_ms, result.engine
        );
    }
}
