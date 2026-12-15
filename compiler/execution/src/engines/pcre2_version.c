/* AOTの照会用プログラムとORC実行器で同じPCRE2設定を取得する。 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#ifdef __cplusplus
extern "C" {
#endif

/* 公開の8ビットABI。照会時にもリンク先のライブラリを使う。 */
extern int pcre2_config_8(uint32_t what, void *where);
enum {
    CONFIG_UNICODE = 9,
    CONFIG_UNICODE_VERSION = 10,
    CONFIG_VERSION = 11,
};

static int write_pcre2_config_string(uint32_t what) {
    int size = pcre2_config_8(what, NULL);
    if (size <= 0) {
        return 1;
    }
    char *value = (char *)malloc((size_t)size);
    if (value == NULL) {
        return 1;
    }
    int result = 1;
    if (pcre2_config_8(what, value) == size && value[size - 1] == '\0') {
        result = puts(value) == EOF;
    }
    free(value);
    return result;
}

int reml_write_pcre2_versions(void) {
    uint32_t supports_unicode = 0;
    if (pcre2_config_8(CONFIG_UNICODE, &supports_unicode) != 0 ||
        write_pcre2_config_string(CONFIG_VERSION) != 0) {
        return 1;
    }
    if (supports_unicode != 0) {
        return write_pcre2_config_string(CONFIG_UNICODE_VERSION);
    }
    return puts("") == EOF;
}

#ifdef __cplusplus
}
#else
int main(void) {
    return reml_write_pcre2_versions();
}
#endif
