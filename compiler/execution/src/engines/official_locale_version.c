/* AOTが使うRustランタイムから公式ロケールのデータ識別値を読む。 */
#include <stdint.h>
#include <stdio.h>

typedef struct {
    const uint8_t *data;
    int64_t length;
} reml_string_t;

extern reml_string_t reml_official_locale_data_version_v1(void);
extern void reml_string_release(reml_string_t value);

int main(void) {
    reml_string_t version = reml_official_locale_data_version_v1();
    if (version.data == NULL || version.length <= 0) {
        reml_string_release(version);
        return 1;
    }
    size_t length = (size_t)version.length;
    int result = fwrite(version.data, 1, length, stdout) == length && putchar('\n') != EOF ? 0 : 1;
    reml_string_release(version);
    return result;
}
