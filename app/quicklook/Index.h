#include <stdint.h>
#include <stddef.h>

typedef struct JSONIndex JSONIndex;
typedef struct {
    uint32_t next, start, end, key_start, key_end;
} PreviewRange;
JSONIndex *preview_open(const uint8_t *bytes, size_t count);
PreviewRange preview_range(const JSONIndex *document, uint32_t id);
void preview_close(JSONIndex *document);
