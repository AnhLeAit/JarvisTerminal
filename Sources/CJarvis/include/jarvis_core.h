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
void jv_paste(JvSession *s, const char *text);
/* Thư mục hiện tại trong terminal; NULL nếu không biết. Giải phóng bằng jv_free. */
char *jv_cwd(JvSession *s);
/* Chương trình phía trước: JSON {"cwd","program","shell"}; NULL nếu không biết. Giải phóng bằng jv_free. */
char *jv_foreground(JvSession *s);
/* Lăn chuột: chương trình đang bắt chuột thì gửi `count` nấc lăn vào nó (lên nếu up != 0) và trả 1; không thì 0. */
int32_t jv_wheel(JvSession *s, int32_t up, int32_t count);
void jv_resize(JvSession *s, uint16_t cols);
void jv_resize_rows(JvSession *s, uint16_t cols, uint16_t rows);
void jv_stop(JvSession *s);

/* "Bộ não" dùng chung (core/src/brain): chuỗi trả về phải giải phóng bằng jv_free; NULL = không có. */
void jv_free(char *p);
char *jv_fold(const char *text);
int32_t jv_sounds_like(const char *word, const char *key, int32_t min_common);
char *jv_wake_split(const char *text);
char *jv_wake_split_with(const char *text, const char *extra_json);
char *jv_route(const char *ctx_json, const char *text);
char *jv_is_direct(const char *ctx_json, const char *text);
char *jv_barge(const char *text);
char *jv_clean_lines(const char *text, int32_t keep_auto, int32_t vi);
char *jv_screen_tail(const char *screen, int32_t n, int32_t vi);
char *jv_status_tail(const char *screen, int32_t n, int32_t vi);
int32_t jv_cli_busy(const char *screen);
char *jv_cli_question(const char *screen, int32_t vi);
char *jv_answer(const char *question, int32_t yes);
int32_t jv_is_border(const char *line);
int32_t jv_key_bytes(const char *id, uint8_t *buf, size_t cap);
char *jv_key_label(const uint8_t *bytes, size_t len);
char *jv_send_text(const char *text);
char *jv_catalog(void);

#endif
