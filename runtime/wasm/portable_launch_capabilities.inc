/* 起動元が書き込む付与を、Remlの実行前に確定する。 */

static u8 *launch_grants;
static usize launch_grants_length;
static bool launch_grants_sealed;

u8 *reml_wasm_prepare_launch_grants_v1(usize length) {
    if (launch_grants_sealed || launch_grants || length == 0 || length > 64u * 1024u * 1024u)
        return (void *)0;
    launch_grants = mem_alloc(length);
    launch_grants_length = length;
    volatile u8 *staging = launch_grants;
    for (usize index = 0; index < length; ++index) staging[index] = 0;
    return launch_grants;
}

void reml_wasm_seal_launch_grants_v1(void) {
    if (launch_grants_sealed) return;
    launch_grants_sealed = true;
    if (!launch_grants) return;
    u8 *staging = launch_grants;
    launch_grants = mem_alloc(launch_grants_length);
    for (usize index = 0; index < launch_grants_length; ++index)
        launch_grants[index] = staging[index];
    mem_free(staging);
}

static bool stage_equals(const u8 *value, usize length, const char *expected) {
    usize index = 0;
    while (index < length && expected[index] != 0) {
        u8 byte = value[index];
        if (byte >= 'A' && byte <= 'Z') byte += 'a' - 'A';
        if (byte != (u8)expected[index]) return false;
        ++index;
    }
    return index == length && expected[index] == 0;
}

static u8 launch_stage(const u8 *value, usize length) {
    if (stage_equals(value, length, "experimental")) return 1;
    if (stage_equals(value, length, "beta")) return 2;
    if (stage_equals(value, length, "stable")) return 3;
    return 0;
}

static bool launch_id_byte(u8 byte, bool first) {
    return (byte >= 'a' && byte <= 'z') ||
        (!first && ((byte >= '0' && byte <= '9') || byte == '_' || byte == '-'));
}

static u8 find_launch_grant(const char *id, usize id_length) {
    usize cursor = 0;
    u8 matched = 0;
    while (cursor < launch_grants_length) {
        usize start = cursor;
        bool first = true;
        while (cursor < launch_grants_length && launch_grants[cursor] != '@') {
            u8 byte = launch_grants[cursor++];
            if (byte == '.' && !first) first = true;
            else if (launch_id_byte(byte, first)) first = false;
            else return 0;
        }
        if (first || cursor == launch_grants_length) return 0;
        usize name_length = cursor++ - start;
        usize stage_start = cursor;
        while (cursor < launch_grants_length && launch_grants[cursor] != ',') ++cursor;
        u8 stage = launch_stage(launch_grants + stage_start, cursor - stage_start);
        if (stage == 0) return 0;
        if (name_length == id_length) {
            usize index = 0;
            while (index < name_length && (u8)id[index] == launch_grants[start + index])
                ++index;
            if (index == name_length && stage > matched) matched = stage;
        }
        if (cursor < launch_grants_length && ++cursor == launch_grants_length) return 0;
    }
    return matched;
}

bool reml_wasm_check_launch_capability_v1(const char *id, const char *required_stage) {
    reml_wasm_seal_launch_grants_v1();
    usize id_length = 0;
    while (id[id_length] != 0) ++id_length;
    usize stage_length = 0;
    while (required_stage[stage_length] != 0) ++stage_length;
    u8 required = launch_stage((const u8 *)required_stage, stage_length);
    u8 actual = find_launch_grant(id, id_length);
    if (required != 0 && actual >= required) return true;
    reml_panic_raise("capability denied", sizeof("capability denied") - 1);
    panic_last->capability_id = id;
    panic_last->required_stage = required;
    panic_last->actual_stage = actual;
    return false;
}
