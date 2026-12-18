use autodub_core::{
    merge_cues, parse_caption_body, youtube::fetch_youtube_captions, FreeTranslator, TranslatorEngine,
};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "https://www.youtube.com/watch?v=EvHRQhMX7_w".to_string());
    let target_lang = std::env::args().nth(2).unwrap_or_else(|| "vi".to_string());

    println!("Fetching captions for {url} -> {target_lang}...");
    let fetched = fetch_youtube_captions(&url, &target_lang).await.expect("fetch captions");
    let cues = parse_caption_body(&fetched.raw_text).expect("parse captions");
    let segments = merge_cues(&cues, fetched.already_target_lang);

    println!(
        "Title: {} | VideoId: {} | SrcLang: {} | AlreadyTarget: {} | Cues: {} | Merged: {}",
        fetched.title,
        fetched.video_id,
        fetched.language_code,
        fetched.already_target_lang,
        cues.len(),
        segments.len()
    );

    if let Some(first) = segments.first() {
        println!("Sample SRC[0]: {}", first.text_src);
        if !fetched.already_target_lang {
            let tr = FreeTranslator::new();
            let out = tr
                .translate_batch(&[first.text_src.clone()], &fetched.language_code, &target_lang)
                .await
                .expect("translate sample");
            println!("Sample TR[0]: {}", out[0]);
        }
    }
}
