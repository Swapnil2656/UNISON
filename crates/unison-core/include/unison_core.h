#ifndef UNISON_CORE_H
#define UNISON_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UnisonCore UnisonCore;

UnisonCore* unison_core_new(void);
void unison_core_free(UnisonCore* core);
void unison_core_string_free(char* s);

char* unison_core_capabilities_json(void);
void unison_core_connect_lan(UnisonCore* core, const char* join_input, const char* device_name);
void unison_core_connect_relay(UnisonCore* core, const char* relay_url, const char* code, const char* device_name);
char* unison_core_start_file_host(UnisonCore* core, const char* path, const char* device_name, const char* code, const char* relay_url);
char* unison_core_start_live_host(UnisonCore* core, const char* device_name, const char* code, const char* relay_url, const char* default_title, const char* default_source);
bool unison_core_push_host_audio(UnisonCore* core, const float* samples, size_t float_count);
void unison_core_set_host_now_playing(UnisonCore* core, const char* json);
void unison_core_disconnect(UnisonCore* core);

size_t unison_core_pull_audio(UnisonCore* core, float* out, size_t float_count);
char* unison_core_snapshot_json(UnisonCore* core);
char* unison_core_discover_lan_json(UnisonCore* core, uint64_t timeout_ms);

void unison_core_set_volume(UnisonCore* core, float volume);
void unison_core_set_muted(UnisonCore* core, bool muted);
void unison_core_set_trim_ms(UnisonCore* core, int64_t trim_ms);
void unison_core_set_output_latency_ms(UnisonCore* core, float ms);
void unison_core_set_eq_json(UnisonCore* core, const char* eq_json);

bool unison_core_remote_control(UnisonCore* core, const char* action, uint64_t position_ms);
bool unison_core_queue_add_music(UnisonCore* core, const char* json);
bool unison_core_queue_action(UnisonCore* core, const char* action, const char* id);
bool unison_core_queue_remove(UnisonCore* core, const char* id);
char* unison_core_pop_host_event_json(UnisonCore* core);

#ifdef __cplusplus
}
#endif

#endif /* UNISON_CORE_H */
