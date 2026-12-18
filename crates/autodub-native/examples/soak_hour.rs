use std::time::{Duration, Instant};

use autodub_core::{
    calibrate_video_speech_rate, merge_cues, next_playback_directive_fixed, parse_caption_body,
    youtube::fetch_youtube_captions, FreeTranslator, TranslatorEngine,
};
use autodub_native::{
    detect_browser_media, detect_playback_fast, edge_neural_tts::EdgeNeuralTts,
    piper_tts::is_piper_vi_installed, tts_engine::NativeTtsPlayer,
};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "https://www.youtube.com/watch?v=nykWeCdMgAI".to_string());
    let target_lang = std::env::args().nth(2).unwrap_or_else(|| "vi".to_string());

    println!("=== 1-HOUR VIDEO SOAK & STABILITY TEST ===");
    println!("Target video: {url} -> {target_lang}");

    let t0 = Instant::now();
    let fetched = fetch_youtube_captions(&url, &target_lang)
        .await
        .expect("Failed to fetch YouTube captions");
    let fetch_ms = t0.elapsed().as_millis();
    let cues = parse_caption_body(&fetched.raw_text).expect("Failed to parse captions");
    let mut segments = merge_cues(&cues, fetched.already_target_lang);
    let total_segs = segments.len();
    let duration_ms = segments.last().map(|s| s.end_ms).unwrap_or(0);
    let duration_min = (duration_ms as f64) / 60_000.0;

    println!(
        "[1] Loaded: '{}' ({}) | src={} | cues={} -> merged={} | duration={:.1} min | fetch={}ms",
        fetched.title, fetched.video_id, fetched.language_code, cues.len(), total_segs, duration_min, fetch_ms
    );
    assert!(total_segs >= 200, "Expected long lecture with >=200 segments, got {total_segs}");
    assert!(duration_ms >= 45 * 60_000, "Expected >=45min video, got {duration_min:.1} min");

    // Step 2: Translate EVERY segment across the entire 1-hour timeline using the daemon's 10-seg batch size
    let translator = FreeTranslator::new();
    translator.prewarm().await;

    let mut batch_count = 0usize;
    let mut batch_failures = 0usize;
    let mut max_batch_ms = 0u128;
    let mut total_tr_ms = 0u128;
    let mut translated_ok = 0usize;

    let tr_wall = Instant::now();
    let mut idx = 0usize;
    while idx < total_segs {
        let end = (idx + 10).min(total_segs);
        let inputs: Vec<String> = segments[idx..end].iter().map(|s| s.text_src.clone()).collect();
        let bt = Instant::now();
        let mut res = translator
            .translate_batch(&inputs, &fetched.language_code, &target_lang)
            .await;
        if res.is_err() {
            tokio::time::sleep(Duration::from_millis(250)).await;
            res = translator
                .translate_batch(&inputs, &fetched.language_code, &target_lang)
                .await;
        }
        let elapsed = bt.elapsed().as_millis();
        total_tr_ms += elapsed;
        max_batch_ms = max_batch_ms.max(elapsed);
        batch_count += 1;

        match res {
            Ok(lines) => {
                for (i, line) in lines.into_iter().enumerate() {
                    if !line.trim().is_empty() {
                        segments[idx + i].text_translated = Some(line);
                        translated_ok += 1;
                    }
                }
            }
            Err(e) => {
                batch_failures += 1;
                println!("  WARN batch {idx}..{end} failed: {e}");
            }
        }
        if batch_count % 15 == 0 || end == total_segs {
            let at_min = segments[end - 1].end_ms as f64 / 60_000.0;
            println!(
                "  Progress: {end}/{total_segs} segs ({at_min:.1} min) | batches={batch_count} | fails={batch_failures} | last={elapsed}ms"
            );
        }
        idx = end;
    }

    let avg_batch_ms = if batch_count > 0 {
        total_tr_ms / batch_count as u128
    } else {
        0
    };
    println!(
        "[2] Full 1h translation done in {:.1}s: {translated_ok}/{total_segs} segments ok | batches={batch_count} | failures={batch_failures} | avg={avg_batch_ms}ms | max={max_batch_ms}ms",
        tr_wall.elapsed().as_secs_f64()
    );

    // Step 3: Pace calibration & full 60+ minute timeline playback simulation (50ms steps)
    let locked_rate = calibrate_video_speech_rate(&segments, 0, &target_lang, 1.2);
    let mut pos_ms: u64 = 0;
    let mut last_spoken_idx: Option<usize> = None;
    let mut speak_until_ms: u64 = 0;
    let mut spoken_count = 0usize;
    let mut sub_visible_ticks = 0usize;
    let mut total_ticks = 0usize;
    let mut max_gap_without_dir_ms = 0u64;
    let mut last_dir_ms = 0u64;

    while pos_ms <= duration_ms {
        total_ticks += 1;
        if segments
            .iter()
            .any(|s| pos_ms >= s.start_ms && pos_ms <= s.end_ms + 350 && s.text_translated.is_some())
        {
            sub_visible_ticks += 1;
        }
        if pos_ms >= speak_until_ms {
            if let Some(dir) = next_playback_directive_fixed(&segments, pos_ms, last_spoken_idx, locked_rate, 0.2) {
                last_spoken_idx = Some(dir.segment_index);
                spoken_count += 1;
                max_gap_without_dir_ms = max_gap_without_dir_ms.max(pos_ms.saturating_sub(last_dir_ms));
                last_dir_ms = pos_ms;
                let seg = &segments[dir.segment_index];
                let dur = (seg.end_ms.saturating_sub(pos_ms)).clamp(800, 5000);
                speak_until_ms = pos_ms + ((dur as f32 / locked_rate).round() as u64).max(700);
            }
        }
        pos_ms += 100;
    }

    println!(
        "[3] 1h Scheduler simulation: locked_rate={locked_rate:.2}x | spoken={spoken_count}/{total_segs} | sub_ticks={sub_visible_ticks}/{total_ticks} | max_dialogue_gap={:.1}s",
        (max_gap_without_dir_ms as f64) / 1000.0
    );

    // Step 4: Verify TTS synthesis / pre-fetch across time checkpoints (0m, 15m, 30m, 45m, 58m)
    let player = NativeTtsPlayer::new();
    let checkpoints = [0.0_f64, 15.0, 30.0, 45.0, 58.0];
    let mut tts_ok = 0usize;
    let vp = if is_piper_vi_installed() { "os_tts" } else { "google_tts" };
    for m in checkpoints {
        let target_ms = (m * 60_000.0) as u64;
        if let Some(seg) = segments.iter().find(|s| s.start_ms >= target_ms && s.text_translated.is_some()) {
            let key = format!("soak:{target_lang}:{}", seg.id);
            let txt = seg.text_translated.clone().unwrap();
            let t_pf = Instant::now();
            assert!(player.try_mark_prefetch_inflight(&key));
            player.prefetch_segment(key.clone(), txt, target_lang.clone(), vp.to_string(), locked_rate).await;
            let cached = player.has_cached(&key);
            if cached {
                tts_ok += 1;
            }
            println!("  TTS checkpoint @{m:.0}m (seg {}): cached={cached} ({}ms, tier={vp})", seg.id, t_pf.elapsed().as_millis());
        }
    }

    // Verify Edge Neural worker start/speak readiness cleanly if msedge.exe exists
    let edge = EdgeNeuralTts::new();
    let edge_ok = edge.ensure_started().await.is_ok();
    println!("[4] Edge Neural readiness: {edge_ok} (voices={}) | TTS checkpoints ok={tts_ok}/{}", edge.available_voices().len(), checkpoints.len());
    edge.shutdown();

    // Step 5: Repeated live UIA & Fast detection stability check (10 iterations)
    let mut fast_max = 0u128;
    let mut full_max = 0u128;
    for i in 0..10 {
        let tf = Instant::now();
        let _ = detect_playback_fast();
        fast_max = fast_max.max(tf.elapsed().as_millis());
        if i % 5 == 0 {
            let tu = Instant::now();
            let _ = detect_browser_media();
            full_max = full_max.max(tu.elapsed().as_millis());
        }
    }
    println!("[5] Live OS monitor latency (10 ticks): detect_playback_fast max={fast_max}ms | detect_browser_media max={full_max}ms");

    assert_eq!(batch_failures, 0, "Zero batch translation failures expected across 1h video");
    assert!(translated_ok * 100 >= total_segs * 98, "Expected >=98% translation coverage");
    assert!(spoken_count > total_segs / 2, "Expected active narration across timeline");
    assert_eq!(tts_ok, checkpoints.len(), "All TTS checkpoints should synthesize cleanly");
    println!("=== SOAK TEST PASSED 100% ===");
}
