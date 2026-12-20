// Offline, local-only bridge for joint_rows.mjs. One line per gray crop.
#include "../../host/vision/emon_vision.h"
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    const char *languages[] = {"es-MX", "en-US"};
    int w, h;
    while (scanf("%d %d", &w, &h) == 2) {
        if (getchar() != '\n' || w < 1 || h < 1 || w > 4096 || h > 512 || w * h > 350000)
            return 1;
        size_t size = (size_t)w * h;
        unsigned char *pixels = malloc(size);
        if (!pixels || fread(pixels, 1, size, stdin) != size) return 1;
        ev_result result = {0};
        char error[256] = {0};
        int status = emon_vision_read(pixels, w, h, 1, w, languages, 2, 0, 0, 0, 0,
                                      &result, error, sizeof error);
        free(pixels);
        if (status) {
            fprintf(stderr, "%s\n", error);
            return 1;
        }
        for (int i = 0; i < result.nlines; ++i) {
            if (i) putchar(' ');
            for (const char *p = result.lines[i].text; *p; ++p)
                putchar(*p == '\n' || *p == '\r' ? ' ' : *p);
        }
        putchar('\n');
        emon_vision_free(&result);
    }
    return ferror(stdin) || ferror(stdout);
}
