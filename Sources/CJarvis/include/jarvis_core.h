#ifndef JARVIS_CORE_H
#define JARVIS_CORE_H
#include <stdint.h>
#include <stddef.h>

typedef struct JvSession JvSession;

enum { JV_EV_SCREEN = 1, JV_EV_SPEAK = 2, JV_EV_EXIT = 3, JV_EV_STYLED = 4, JV_EV_CURSOR = 5 };

typedef void (*JvCallback)(void *user, int32_t kind, const char *text);

JvSession *jv_start(const char *command, const char *cwd, JvCallback cb, void *user);
void jv_send(JvSession *s, const char *text, int32_t enter);
void jv_send_raw(JvSession *s, const uint8_t *bytes, size_t len);
void jv_stop(JvSession *s);

#endif
