#ifndef AUTODUB_FFI_H
#define AUTODUB_FFI_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Frees any string allocated by autodub_* functions. */
void autodub_free_string(char *ptr);

/** Returns version string. Caller must free with autodub_free_string. */
char *autodub_version(void);

/** Returns JSON array of supported dubbing languages. Caller must free with autodub_free_string. */
char *autodub_supported_languages_json(void);

/** Extracts YouTube video ID from URL, or "" if invalid. Caller must free. */
char *autodub_extract_video_id(const char *url);

/** Resolves YouTube video ID by title + channel + duration_ms via YouTube search, or "". Caller must free. */
char *autodub_resolve_video_id_by_metadata(
    const char *title,
    const char *channel,
    uint64_t duration_ms
);

/** Fetches YouTube captions, merges cues, checks same-language skip, returns JSON. Caller must free. */
char *autodub_load_video_session_json(
    const char *video_id_or_url,
    const char *target_lang,
    float base_rate
);

/** Translates JSON string array from src_lang to target_lang, returns JSON. Caller must free. */
char *autodub_translate_batch_json(
    const char *inputs_json,
    const char *src_lang,
    const char *target_lang
);

/** Estimates steady speech rate over the first 30s of translated segments. */
float autodub_calibrate_rate(
    const char *segments_json,
    uint64_t anchor_ms,
    const char *target_lang,
    float base_rate
);

/** Computes next PlaybackDirective JSON or "" when none is due. Caller must free. */
char *autodub_next_directive_json(
    const char *segments_json,
    uint64_t pos_ms,
    int64_t last_spoken_idx,
    float fixed_rate,
    float duck_volume
);

/** Initializes GA4 analytics in storage_dir, emits app_launch, returns client_id. Caller must free. */
char *autodub_analytics_init(
    const char *storage_dir,
    const char *platform,
    const char *app_version,
    const char *target_lang,
    const char *voice_engine
);

/** Updates GA4 user properties (pass "" to keep unchanged). */
void autodub_analytics_set_user_props(
    const char *target_lang,
    const char *voice_engine,
    const char *plan_tier
);

/** Sends a non-blocking GA4 analytics event with optional JSON params object. */
void autodub_analytics_track(
    const char *event_name,
    const char *params_json
);

#ifdef __cplusplus
}
#endif

#endif /* AUTODUB_FFI_H */
