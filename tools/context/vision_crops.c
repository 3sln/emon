// Local Vision benchmark bridge. One line per grayscale request.
#include "../../host/vision/emon_vision.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    int words = argc == 2 && !strcmp(argv[1], "--words");
    int boxes = argc == 2 && !strcmp(argv[1], "--boxes");
    if (argc != 1 && !words && !boxes) return 1;
    const char *languages[] = {"es-MX", "en-US"};
    int w, h;
    while (scanf("%d %d", &w, &h) == 2) {
        if (getchar() != '\n' || w < 1 || h < 1 || w > 8192 || h > 8192 ||
            (words || boxes ? w * h > 32000000 : w > 4096 || h > 512 || w * h > 350000))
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
            if (words || boxes) {
                for (int j = 0; j < result.lines[i].nwords; ++j) {
                    ev_word word = result.lines[i].words[j];
                    ev_quad q = word.quad;
                    if (boxes) {
                        printf("%d %.3f", i, result.lines[i].confidence);
                        for (int k = 0; k < 4; ++k) printf(" %.2f %.2f", q.x[k], q.y[k]);
                        printf(" %s\t", word.text);
                        continue;
                    }
                    printf("%.2f %.2f %s\t", (q.x[0]+q.x[1]+q.x[2]+q.x[3])/4,
                           (q.y[0]+q.y[1]+q.y[2]+q.y[3])/4, word.text);
                }
                continue;
            }
            if (i) putchar(' ');
            for (const char *p = result.lines[i].text; *p; ++p)
                putchar(*p == '\n' || *p == '\r' ? ' ' : *p);
        }
        putchar('\n');
        emon_vision_free(&result);
    }
    return ferror(stdin) || ferror(stdout);
}
