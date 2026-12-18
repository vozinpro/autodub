use std::time::Instant;

use autodub_core::{
    merge_cues, parse_caption_body, youtube::fetch_youtube_captions, FreeTranslator, TranslatorEngine,
};
use autodub_native::{
    detect_browser_media, detect_playback_fast, edge_neural_tts::EdgeNeuralTts,
};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if std::env::args().any(|a| a == "--detect-only") {
        for i in 0..3 {
            let full = tokio::task::spawn_blocking(detect_browser_media).await.unwrap();
            let fast = tokio::task::spawn_blocking(detect_playback_fast).await.unwrap();
            println!("=== ITER {i} ===\nFULL: {full:#?}\nFAST: {fast:#?}");
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        return;
    }
    println!("=== AUTO DUB PIPELINE BENCHMARK (OPTIMIZED) ===");

    let t = Instant::now();
    let full = detect_browser_media();
    println!(
        "[1a] detect_browser_media (UIA+SMTC+WASAPI): {} ms (detected={}, on_desktop={}, browser={})",
        t.elapsed().as_millis(),
        full.detected,
        full.on_current_desktop,
        full.browser_name
    );

    let t = Instant::now();
    let _fast1 = detect_playback_fast();
    println!("[1b] detect_playback_fast (1st cold SMTC): {} ms", t.elapsed().as_millis());

    let t = Instant::now();
    let _fast2 = detect_playback_fast();
    println!("[1c] detect_playback_fast (2nd cached SMTC): {} ms", t.elapsed().as_millis());

    let url = "https://www.youtube.com/watch?v=EvHRQhMX7_w";
    let t = Instant::now();
    let fetched = fetch_youtube_captions(url, "vi").await.expect("fetch cold");
    println!("[2a] fetch_youtube_captions (cold key): {} ms", t.elapsed().as_millis());

    let t = Instant::now();
    let _fetched2 = fetch_youtube_captions(url, "vi").await.expect("fetch warm");
    println!("[2b] fetch_youtube_captions (cached key): {} ms", t.elapsed().as_millis());

    let t = Instant::now();
    let cues = parse_caption_body(&fetched.raw_text).expect("parse");
    let segments = merge_cues(&cues, false);
    println!("[2c] parse + merge_cues ({} cues -> {} segs): {} ms", cues.len(), segments.len(), t.elapsed().as_millis());

    let translator = FreeTranslator::new();
    let t = Instant::now();
    translator.prewarm().await;
    println!("[3a] translator.prewarm() (background at app launch): {} ms", t.elapsed().as_millis());

    let b1: Vec<String> = segments[0..2].iter().map(|s| s.text_src.clone()).collect();
    let b2: Vec<String> = segments[2..6].iter().map(|s| s.text_src.clone()).collect();

    let t = Instant::now();
    let r1 = translator.translate_batch(&b1, &fetched.language_code, "vi").await;
    println!("[3b] translate_batch (2 segs, prewarmed): {} ms | ok={}", t.elapsed().as_millis(), r1.is_ok());

    let t = Instant::now();
    let r2 = translator.translate_batch(&b2, &fetched.language_code, "vi").await;
    println!("[3c] translate_batch (4 segs, prewarmed): {} ms | ok={}", t.elapsed().as_millis(), r2.is_ok());

    let edge = EdgeNeuralTts::new();
    let t = Instant::now();
    let init_res = edge.ensure_started().await;
    println!("[4a] EdgeNeuralTts startup (background at app launch): {} ms | ok={:?}", t.elapsed().as_millis(), init_res);

    if init_res.is_ok() {
        let sample = r1.as_ref().ok().and_then(|v| v.first()).cloned().unwrap_or_else(|| "Xin chào.".into());
        let t = Instant::now();
        let sp = edge.speak(&sample, "vi", "auto", 1.05).await;
        println!("[4b] EdgeNeuralTts speak (end-to-end audio): {} ms | res={:?}", t.elapsed().as_millis(), sp);
    }

    edge.shutdown();
}
