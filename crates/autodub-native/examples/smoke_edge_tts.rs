use autodub_native::edge_neural_tts::EdgeNeuralTts;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let tts = EdgeNeuralTts::new();
    tts.ensure_started().await.expect("start Edge Neural TTS");
    let voices = tts.available_voices();
    let vi_voices: Vec<_> = voices.iter().filter(|v| v.lang.to_lowercase().starts_with("vi")).collect();
    println!("TotalVoices={} ViVoices={:#?}", voices.len(), vi_voices);

    let finished = tts
        .speak("Xin chào, đây là giọng Hoài My Online trên ứng dụng Auto Dub Translate.", "vi", "auto", 1.05)
        .await
        .expect("speak via Edge Neural");
    println!("EdgeNeuralFinished={finished}");
    tts.shutdown();
}
