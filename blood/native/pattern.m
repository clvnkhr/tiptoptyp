// ICU is in the system SDK on both architectures. Use its UTF-8 UText
// provider so every range crossing into Blood remains a byte range.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#include <unicode/uregex.h>
#include <unicode/utext.h>

static URegularExpression *build(const uint8_t *pattern, size_t len) {
    UErrorCode status = U_ZERO_ERROR;
    UText text = UTEXT_INITIALIZER;
    utext_openUTF8(&text, (const char *)pattern, len, &status);
    URegularExpression *re = uregex_openUText(&text, 0, NULL, &status);
    utext_close(&text);
    if (!re) return NULL;
    uregex_setTimeLimit(re, 3, &status);
    uregex_setStackLimit(re, 256 * 1024, &status);
    if (U_SUCCESS(status)) return re;
    uregex_close(re);
    return NULL;
}

// Only fixed expressions from the grammar book are shared. A match with
// a document-dependent delimiter has key zero and lives for one call.
typedef struct {
    URegularExpression *re;
    size_t size;
    uint8_t *bytes;
} Pattern;

static URegularExpression *compiled(uint64_t key, const uint8_t *pattern, size_t len) {
    enum { capacity = 768, keys = 4096 };
    static Pattern patterns[keys];
    static uint16_t order[capacity];
    static size_t next;
    if (!key) return build(pattern, len);
    if (key >= keys) return NULL;
    Pattern *entry = &patterns[key];
    if (entry->re) {
        if (entry->size == len && !memcmp(entry->bytes, pattern, len)) return entry->re;
        return NULL;
    }
    URegularExpression *re = build(pattern, len);
    if (!re) return NULL;
    uint8_t *copy = malloc(len);
    if (!copy) { uregex_close(re); return NULL; }
    memcpy(copy, pattern, len);
    Pattern *old = &patterns[order[next]];
    if (old->re) {
        uregex_close(old->re);
        free(old->bytes);
        *old = (Pattern){0};
    }
    order[next] = (uint16_t)key;
    next = (next + 1) % capacity;
    *entry = (Pattern){ re, len, copy };
    return re;
}

// 0 misses, 1 matches, 2 signals an error or work limit. Missing captures
// use an offset one past the end of the string, distinct from an empty match.
uint64_t ttt_regex(uint64_t key, const uint8_t *pattern, size_t size,
                   const uint8_t *line, size_t len, uint64_t start,
                   uint64_t *out, size_t count) {
    if (!pthread_main_np() || !pattern || !size || size > 65536 ||
        len > 32768 || (!line && len) || start > len ||
        (start < len && (line[start] & 0xc0) == 0x80) ||
        !out || count < 2 || count > 32 || count % 2) return 2;
    URegularExpression *re = compiled(key, pattern, size);
    if (!re) return 2;
    UErrorCode status = U_ZERO_ERROR;
    UText text = UTEXT_INITIALIZER;
    utext_openUTF8(&text, line ? (const char *)line : "", len, &status);
    uregex_setUText(re, &text, &status);
    UBool found = uregex_find64(re, start, &status);
    if (found && U_SUCCESS(status)) {
        int groups = count == 2 ? 0 : uregex_groupCount(re, &status);
        for (int i = 0; i < (int)count / 2; i++) {
            int64_t left = i <= groups ? uregex_start64(re, i, &status) : -1;
            int64_t right = left < 0 ? -1 : uregex_end64(re, i, &status);
            out[i*2] = left < 0 ? len + 1 : (uint64_t)left;
            out[i*2+1] = right < 0 ? len + 1 : (uint64_t)right;
        }
    }
    // The matcher's input is borrowed and must be released before returning.
    if (key) {
        static const UChar empty[] = { 0 };
        UErrorCode reset = U_ZERO_ERROR;
        uregex_setText(re, empty, 0, &reset);
    } else {
        uregex_close(re);
    }
    utext_close(&text);
    return U_FAILURE(status) ? 2 : found ? 1 : 0;
}
