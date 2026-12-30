/**
 * test_refcount.c - Reference counting test suite.
 *
 * Verifies inc_ref, dec_ref, and the type-specific destructors.
 */

#include "../include/reml_runtime.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <assert.h>

#ifdef DEBUG
#include <stdatomic.h>
#endif

/* ========== Test helpers ========== */

static int test_count = 0;
static int test_passed = 0;

#define TEST(name) \
    do { \
        printf("  [%d] %s ... ", ++test_count, name); \
        fflush(stdout); \
    } while (0)

#define PASS() \
    do { \
        printf("OK\n"); \
        test_passed++; \
    } while (0)

#define FAIL(msg) \
    do { \
        printf("FAILED: %s\n", msg); \
        exit(1); \
    } while (0)

#define ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            FAIL(msg); \
        } \
    } while (0)

/* ========== Test cases ========== */

/**
 * Test 1: Basic inc_ref and dec_ref.
 *
 * Creates an object, increments and decrements its reference count, and
 * checks that releasing the final reference frees it.
 */
void test_basic_inc_dec(void) {
    TEST("基本的な inc_ref / dec_ref");

    // Allocate an object with an initial reference count of one.
    void* obj = mem_alloc(16);
    ASSERT(obj != NULL, "mem_alloc failed");

    reml_object_header_t* header = REML_GET_HEADER(obj);
    ASSERT(header->refcount == 1, "initial refcount should be 1");

    // Increment the count with inc_ref.
    inc_ref(obj);
    ASSERT(header->refcount == 2, "refcount should be 2 after inc_ref");

    // Decrement the count while keeping one reference.
    dec_ref(obj);
    ASSERT(header->refcount == 1, "refcount should be 1 after first dec_ref");

    // The final dec_ref reaches zero and frees the object.
    dec_ref(obj);
    // Assume the release succeeded, since the header is inaccessible after free.

    PASS();
}

/**
 * Test 2: Automatic release at zero references.
 *
 * Verifies that dec_ref frees the memory when the reference count reaches zero.
 * Checks allocation and free counters in debug builds.
 */
void test_auto_free_on_zero(void) {
    TEST("ゼロ到達による自動解放");

#ifdef DEBUG
    // Record the initial counters.
    size_t initial_allocs = reml_debug_get_alloc_count();
    size_t initial_frees = reml_debug_get_free_count();
#endif

    // Allocate an object to release immediately.
    void* obj = mem_alloc(32);
    ASSERT(obj != NULL, "mem_alloc failed");

    reml_set_type_tag(obj, REML_TAG_INT);  // Primitive type with no child objects.

    // The last dec_ref reaches zero and frees the object.
    dec_ref(obj);

#ifdef DEBUG
    // Check that allocations and frees balance.
    size_t final_allocs = reml_debug_get_alloc_count();
    size_t final_frees = reml_debug_get_free_count();
    ASSERT(final_allocs == initial_allocs + 1, "alloc count mismatch");
    ASSERT(final_frees == initial_frees + 1, "free count mismatch");
#endif

    PASS();
}

/**
 * Test 3: Null pointer safety.
 *
 * Verifies that inc_ref(NULL) and dec_ref(NULL) are safe.
 */
void test_null_safety(void) {
    TEST("NULL 安全性");

    // Exercise both operations with a null pointer.
    inc_ref(NULL);  // Expect no crash.
    dec_ref(NULL);  // Expect no crash.

    PASS();
}

/**
 * Test 4: Type-specific destructors for primitives.
 *
 * Primitives (INT, FLOAT, BOOL) have no child objects, so releasing
 * their final reference should free the object directly.
 */
void test_destructor_primitive(void) {
    TEST("型別デストラクタ - プリミティブ型");

    // INT object.
    void* int_obj = mem_alloc(sizeof(int64_t));
    reml_set_type_tag(int_obj, REML_TAG_INT);
    dec_ref(int_obj);  // Release the object.

    // FLOAT object.
    void* float_obj = mem_alloc(sizeof(double));
    reml_set_type_tag(float_obj, REML_TAG_FLOAT);
    dec_ref(float_obj);  // Release the object.

    // BOOL object.
    void* bool_obj = mem_alloc(sizeof(uint8_t));
    reml_set_type_tag(bool_obj, REML_TAG_BOOL);
    dec_ref(bool_obj);  // Release the object.

    PASS();
}

/**
 * Test 5: Closure destructor.
 *
 * Checks that destroying a closure {env*, code_ptr} calls dec_ref on env.
 */
void test_destructor_closure(void) {
    TEST("型別デストラクタ - クロージャ");

    // Create an object to use as the environment.
    void* env = mem_alloc(64);
    reml_set_type_tag(env, REML_TAG_INT);  // Use INT for a simple test value.
    reml_object_header_t* env_header = REML_GET_HEADER(env);
    ASSERT(env_header->refcount == 1, "env initial refcount should be 1");

    // Create the closure object.
    void* closure = reml_closure_new(env, NULL);
    ASSERT(reml_closure_env(closure) == env, "closure env should match");
    ASSERT(reml_closure_code_ptr(closure) == NULL, "closure code_ptr should match");
    ASSERT(env_header->refcount == 2, "env refcount should be 2 after closure new");

    // Release the closure. The environment count drops to one.
    dec_ref(closure);
    ASSERT(env_header->refcount == 1, "env refcount should be 1 after closure dec_ref");

    // Release the environment.
    dec_ref(env);

    PASS();
}

static void* consume_first_argument(void* env, int64_t argc, void** argv) {
    (void)env;
    reml_own_call_arg_v1(argc, argv, 0);
    ASSERT(REML_GET_HEADER(argv[0])->refcount == 2, "argument owner must be held once");
    dec_ref(argv[0]);
    return NULL;
}

static void* borrow_two_arguments(void* env, int64_t argc, void** argv) {
    (void)env;
    ASSERT(argc == 2, "legacy callbacks receive the ordinary argument count");
    ASSERT(REML_GET_HEADER(argv[0])->refcount == 2, "owned argument lives through the borrow");
    return NULL;
}

static void test_owned_closure_arguments(void) {
    TEST("クロージャ引数の移動と借用");
    void* closure = reml_closure_new_with_owned_args_v1(NULL, (void*)consume_first_argument, false, NULL);
    void* legacy = reml_closure_new(NULL, (void*)borrow_two_arguments);
    void* first = reml_box_i64(17);
    void* second = reml_box_i64(23);
    uint8_t owned[] = {1, 1};
    void* argv[] = {first, second, owned};
    inc_ref(first);
    inc_ref(second);
    reml_call_with_owned_args_v1(closure, 2, argv, NULL, true);
    ASSERT(owned[0] == 0, "the generated callback takes the registered owner");
    ASSERT(REML_GET_HEADER(first)->refcount == 1, "taken argument released once");
    ASSERT(REML_GET_HEADER(second)->refcount == 1, "unused argument released once");
    reml_call(closure, 2, argv);
    ASSERT(REML_GET_HEADER(first)->refcount == 1, "ordinary calls still lend their arguments");

    owned[0] = 1;
    owned[1] = 0;
    inc_ref(first);
    reml_call_with_owned_args_v1(legacy, 2, argv, NULL, true);
    ASSERT(REML_GET_HEADER(first)->refcount == 1, "legacy callback returns the borrow");
    ASSERT(REML_GET_HEADER(second)->refcount == 1, "borrowed slot stays with its caller");
    dec_ref(first);
    dec_ref(second);
    dec_ref(legacy);
    dec_ref(closure);
    PASS();
}

static void test_typed_closure_entry(void) {
    TEST("値をそのまま受け取る入口");
    void* environment = reml_box_i64(17);
    reml_closure_t* typed = (reml_closure_t*)reml_closure_new_with_typed_entry_v1(
        environment, (void*)borrow_two_arguments, (void*)consume_first_argument, UINT64_C(0x9999999999999999)
    );
    reml_closure_t* uniform = (reml_closure_t*)reml_closure_new(environment, (void*)borrow_two_arguments);
    ASSERT(typed->code_ptr == (void*)borrow_two_arguments, "the uniform entry is kept");
    ASSERT(typed->typed_entry == (void*)consume_first_argument, "the typed entry is stored");
    ASSERT(typed->typed_signature == UINT64_C(0x9999999999999999), "all 64 bits are stored");
    ASSERT(uniform->typed_entry == NULL && uniform->typed_signature == 0, "other closures have no typed entry");
    ASSERT(REML_GET_HEADER(environment)->refcount == 3, "both closures retain the environment");
    dec_ref(typed);
    dec_ref(uniform);
    ASSERT(REML_GET_HEADER(environment)->refcount == 1, "destruction releases the environment");
    dec_ref(environment);
    PASS();
}

/**
 * Test 6: Leak check.
 *
 * Checks debug allocation and free counters for leaks.
 */
void test_no_leaks(void) {
    TEST("リークゼロ検証");

#ifdef DEBUG
    // Record the initial counters.
    size_t initial_allocs = reml_debug_get_alloc_count();
    size_t initial_frees = reml_debug_get_free_count();

    // Allocate and release several objects.
    for (int i = 0; i < 10; i++) {
        void* obj = mem_alloc(128);
        reml_set_type_tag(obj, REML_TAG_INT);
        dec_ref(obj);
    }

    // Check that allocations and frees balance.
    size_t final_allocs = reml_debug_get_alloc_count();
    size_t final_frees = reml_debug_get_free_count();
    ASSERT(final_allocs == initial_allocs + 10, "alloc count mismatch");
    ASSERT(final_frees == initial_frees + 10, "free count mismatch");

    printf("(allocs=%zu, frees=%zu, leaked=%zu) ",
           final_allocs, final_frees, final_allocs - final_frees);
#else
    printf("(DEBUG mode not enabled, skipping leak check) ");
#endif

    PASS();
}

/**
 * Test 7: ADT destructor.
 *
 * Checks that destroying an ADT {tag, payload} calls dec_ref on the payload.
 */
void test_destructor_adt(void) {
    TEST("型別デストラクタ - ADT");

    // Create the payload object.
    void* payload = mem_alloc(32);
    reml_set_type_tag(payload, REML_TAG_INT);
    reml_object_header_t* payload_header = REML_GET_HEADER(payload);
    ASSERT(payload_header->refcount == 1, "payload initial refcount should be 1");

    // Create the ADT object.
    typedef struct {
        int32_t tag;
        void* payload;
    } adt_t;
    adt_t* adt = (adt_t*)mem_alloc(sizeof(adt_t));
    reml_set_type_tag(adt, REML_TAG_ADT);

    // Set the payload and retain it with inc_ref.
    adt->tag = 42;
    adt->payload = payload;
    inc_ref(payload);  // Retain the payload reference owned by the ADT.
    ASSERT(payload_header->refcount == 2, "payload refcount should be 2 after inc_ref");

    // Release the ADT. The payload reference count drops to one.
    dec_ref(adt);
    ASSERT(payload_header->refcount == 1, "payload refcount should be 1 after ADT dec_ref");

    // Release the payload.
    dec_ref(payload);

    PASS();
}

/**
 * Test 8: Tuple, Record, and Array destructors.
 *
 * Checks that these destructors decrement the reference counts of their children.
 */
void test_destructor_tuple_record_array(void) {
    TEST("型別デストラクタ - Tuple/Record/Array");

    // Tuple
    void* tuple_elem1 = mem_alloc(sizeof(int64_t));
    void* tuple_elem2 = mem_alloc(sizeof(int64_t));
    reml_set_type_tag(tuple_elem1, REML_TAG_INT);
    reml_set_type_tag(tuple_elem2, REML_TAG_INT);
    reml_object_header_t* tuple_elem1_header = REML_GET_HEADER(tuple_elem1);
    reml_object_header_t* tuple_elem2_header = REML_GET_HEADER(tuple_elem2);
    inc_ref(tuple_elem1);
    inc_ref(tuple_elem2);
    ASSERT(tuple_elem1_header->refcount == 2, "tuple elem1 refcount should be 2");
    ASSERT(tuple_elem2_header->refcount == 2, "tuple elem2 refcount should be 2");

    reml_tuple_t* tuple = (reml_tuple_t*)mem_alloc(sizeof(reml_tuple_t));
    reml_set_type_tag(tuple, REML_TAG_TUPLE);
    tuple->len = 2;
    tuple->items = (void**)calloc((size_t)tuple->len, sizeof(void*));
    ASSERT(tuple->items != NULL, "tuple items alloc failed");
    tuple->items[0] = tuple_elem1;
    tuple->items[1] = tuple_elem2;
    dec_ref(tuple);

    ASSERT(tuple_elem1_header->refcount == 1, "tuple elem1 refcount should be 1");
    ASSERT(tuple_elem2_header->refcount == 1, "tuple elem2 refcount should be 1");
    dec_ref(tuple_elem1);
    dec_ref(tuple_elem2);

    // Record
    void* record_value1 = mem_alloc(sizeof(int64_t));
    void* record_value2 = mem_alloc(sizeof(int64_t));
    reml_set_type_tag(record_value1, REML_TAG_INT);
    reml_set_type_tag(record_value2, REML_TAG_INT);
    reml_object_header_t* record_value1_header = REML_GET_HEADER(record_value1);
    reml_object_header_t* record_value2_header = REML_GET_HEADER(record_value2);
    inc_ref(record_value1);
    inc_ref(record_value2);
    ASSERT(record_value1_header->refcount == 2, "record value1 refcount should be 2");
    ASSERT(record_value2_header->refcount == 2, "record value2 refcount should be 2");

    reml_record_t* record = (reml_record_t*)mem_alloc(sizeof(reml_record_t));
    reml_set_type_tag(record, REML_TAG_RECORD);
    record->field_count = 2;
    record->values = (void**)calloc((size_t)record->field_count, sizeof(void*));
    ASSERT(record->values != NULL, "record values alloc failed");
    record->values[0] = record_value1;
    record->values[1] = record_value2;
    dec_ref(record);

    ASSERT(record_value1_header->refcount == 1, "record value1 refcount should be 1");
    ASSERT(record_value2_header->refcount == 1, "record value2 refcount should be 1");
    dec_ref(record_value1);
    dec_ref(record_value2);

    // Array
    void* array_elem1 = mem_alloc(sizeof(int64_t));
    void* array_elem2 = mem_alloc(sizeof(int64_t));
    reml_set_type_tag(array_elem1, REML_TAG_INT);
    reml_set_type_tag(array_elem2, REML_TAG_INT);
    reml_object_header_t* array_elem1_header = REML_GET_HEADER(array_elem1);
    reml_object_header_t* array_elem2_header = REML_GET_HEADER(array_elem2);
    inc_ref(array_elem1);
    inc_ref(array_elem2);
    ASSERT(array_elem1_header->refcount == 2, "array elem1 refcount should be 2");
    ASSERT(array_elem2_header->refcount == 2, "array elem2 refcount should be 2");

    reml_array_t* array = (reml_array_t*)mem_alloc(sizeof(reml_array_t));
    reml_set_type_tag(array, REML_TAG_ARRAY);
    array->len = 2;
    array->items = (void**)calloc((size_t)array->len, sizeof(void*));
    ASSERT(array->items != NULL, "array items alloc failed");
    array->items[0] = array_elem1;
    array->items[1] = array_elem2;
    dec_ref(array);

    ASSERT(array_elem1_header->refcount == 1, "array elem1 refcount should be 1");
    ASSERT(array_elem2_header->refcount == 1, "array elem2 refcount should be 1");
    dec_ref(array_elem1);
    dec_ref(array_elem2);

    PASS();
}

/**
 * Test 9: Repeated inc_ref and dec_ref.
 *
 * Calls inc_ref and dec_ref several times on the same object and
 * checks that the reference count stays correct.
 */
void test_multiple_inc_dec(void) {
    TEST("複数回の inc_ref / dec_ref");

    void* obj = mem_alloc(16);
    reml_set_type_tag(obj, REML_TAG_INT);
    reml_object_header_t* header = REML_GET_HEADER(obj);

    // The initial reference count is one.
    ASSERT(header->refcount == 1, "initial refcount should be 1");

    // Retain three times.
    inc_ref(obj);
    inc_ref(obj);
    inc_ref(obj);
    ASSERT(header->refcount == 4, "refcount should be 4 after 3 inc_ref");

    // Release two references while keeping the object alive.
    dec_ref(obj);
    dec_ref(obj);
    ASSERT(header->refcount == 2, "refcount should be 2 after 2 dec_ref");

    // Release the remaining references with dec_ref.
    dec_ref(obj);
    dec_ref(obj);

    PASS();
}

/**
 * Test 10: String destructor releases owned buffers.
 *
 * Checks that the string destructor frees a buffer registered with
 * reml_string_register_owned_data.
 */
void test_destructor_string_owned_buffer(void) {
    TEST("型別デストラクタ - String（所有バッファ解放）");

#ifdef DEBUG
    size_t initial_allocs = reml_debug_get_alloc_count();
    size_t initial_frees = reml_debug_get_free_count();
#endif

    char* data = (char*)mem_alloc(8);
    ASSERT(data != NULL, "string buffer allocation failed");
    memcpy(data, "owned", 6);
    reml_string_register_owned_data(data);

    reml_string_t value = {data, 5};
    void* boxed = reml_box_string(value);
    ASSERT(boxed != NULL, "reml_box_string failed");
    dec_ref(boxed);

#ifdef DEBUG
    size_t final_allocs = reml_debug_get_alloc_count();
    size_t final_frees = reml_debug_get_free_count();
    ASSERT(final_allocs == initial_allocs + 2, "string owned alloc count mismatch");
    ASSERT(final_frees == initial_frees + 2, "string owned free count mismatch");
#endif

    PASS();
}

/**
 * Test 11: String destructor frees a shared buffer once.
 *
 * Checks that releasing two string objects that reference the same data
 * frees the buffer exactly once.
 */
void test_destructor_string_shared_buffer_no_double_free(void) {
    TEST("型別デストラクタ - String（共有バッファ二重解放防止）");

#ifdef DEBUG
    size_t initial_allocs = reml_debug_get_alloc_count();
    size_t initial_frees = reml_debug_get_free_count();
#endif

    char* data = (char*)mem_alloc(8);
    ASSERT(data != NULL, "string shared buffer allocation failed");
    memcpy(data, "share", 6);
    reml_string_register_owned_data(data);

    reml_string_t value = {data, 5};
    void* boxed_a = reml_box_string(value);
    void* boxed_b = reml_box_string(value);
    ASSERT(boxed_a != NULL && boxed_b != NULL, "shared boxed string allocation failed");

    dec_ref(boxed_a);
    dec_ref(boxed_b);

#ifdef DEBUG
    size_t final_allocs = reml_debug_get_alloc_count();
    size_t final_frees = reml_debug_get_free_count();
    ASSERT(final_allocs == initial_allocs + 3, "string shared alloc count mismatch");
    ASSERT(final_frees == initial_frees + 3, "string shared free count mismatch");
#endif

    PASS();
}

/* ========== Test 12: a long List is released without recursion ========== */

void test_destructor_long_list(void) {
    TEST("test_destructor_long_list");

    enum { COUNT = 1000000 };
    reml_list_node_t* list = NULL;
    for (int i = 0; i < COUNT; i++) {
        reml_list_node_t* node = (reml_list_node_t*)mem_alloc(sizeof(reml_list_node_t));
        reml_set_type_tag(node, REML_TAG_LIST);
        node->head = NULL;
        node->tail = list;
        list = node;
    }
    reml_list_node_t* shared = list->tail;
    inc_ref(shared);
    dec_ref(list);
    ASSERT(reml_get_type_tag(shared) == REML_TAG_LIST, "shared tail must survive");
    ASSERT(shared->tail != NULL, "shared tail must keep its nodes");
    dec_ref(shared);

    PASS();
}

/* ========== Test 13: shared objects keep their count ========== */

/* Compiled code takes these objects without inc_ref and still drops them. */
void test_permanent_objects_keep_their_count(void) {
    TEST("test_permanent_objects_keep_their_count");

    void* slot = NULL;
    void* objects[] = {
        reml_box_i64_shared(0), reml_box_i64_shared(255), reml_box_bool(0), reml_box_bool(1),
        reml_adt_nullary_shared(0),
        reml_adt_nullary_variant_init(&slot, 3, "Sample.Empty", 12),
    };
    ASSERT(objects[2] == reml_box_bool(0) && objects[3] == reml_box_bool(7), "bool must be shared");
    for (size_t index = 0; index < sizeof(objects) / sizeof(objects[0]); index++) {
        reml_object_header_t* header = REML_GET_HEADER(objects[index]);
        ASSERT(header->refcount == REML_PERMANENT_REFS, "shared count must start as permanent");
        for (int round = 0; round < 1000; round++) {
            dec_ref(objects[index]);
        }
        inc_ref(objects[index]);
        ASSERT(header->refcount == REML_PERMANENT_REFS, "shared count must not change");
    }
    ASSERT(reml_unbox_bool(objects[2]) == 0 && reml_unbox_bool(objects[3]) == 1, "bool value");
    ASSERT(reml_unbox_i64(objects[1]) == 255, "integer value");

    PASS();
}

/* ========== Test: C structure records ========== */

void test_c_struct_record(void) {
    TEST("C structure record");

    const uint64_t alignments[] = {1, 2, 4, 8, 16, 64};
    for (size_t i = 0; i < sizeof(alignments) / sizeof(alignments[0]); i++) {
        for (uint64_t size = 1; size <= 200; size += 13) {
            void* fields[2] = {mem_alloc(sizeof(int64_t)), NULL};
            reml_set_type_tag(fields[0], REML_TAG_INT);
            reml_object_header_t* field = REML_GET_HEADER(fields[0]);
            void* value = reml_c_struct_record_from_v1(2, fields, size, alignments[i]);
            ASSERT(field->refcount == 2, "record should retain its field");

            reml_record_t* record = (reml_record_t*)value;
            ASSERT(record->field_count == 2 && record->values[0] == fields[0] &&
                   record->values[1] == NULL, "record should keep its fields in order");
            unsigned char* bytes = reml_c_struct_storage_v1(value);
            ASSERT((uintptr_t)bytes % alignments[i] == 0, "storage should be aligned");
            for (uint64_t at = 0; at < size; at++) {
                ASSERT(bytes[at] == 0, "storage should start zeroed");
                bytes[at] = 0xff;
            }
            ASSERT(record->values[0] == fields[0] && record->values[1] == NULL,
                   "storage should not overlap the fields");

            dec_ref(value);
            ASSERT(field->refcount == 1, "destroyed record should release its field");
            dec_ref(fields[0]);
        }
    }
    void* empty = reml_c_struct_record_from_v1(0, NULL, 8, 8);
    dec_ref(empty);
    PASS();
}

/* ========== Main ========== */

int main(void) {
    printf("Running refcount tests...\n\n");

    test_basic_inc_dec();
    test_auto_free_on_zero();
    test_null_safety();
    test_destructor_primitive();
    test_destructor_closure();
    test_owned_closure_arguments();
    test_typed_closure_entry();
    test_no_leaks();
    test_destructor_adt();
    test_destructor_tuple_record_array();
    test_c_struct_record();
    test_multiple_inc_dec();
    test_destructor_string_owned_buffer();
    test_destructor_string_shared_buffer_no_double_free();
    test_permanent_objects_keep_their_count();
#ifndef DEBUG
    // The DEBUG runtime logs every reference count change.
    test_destructor_long_list();
#endif

    printf("\n========================================\n");
    printf("All %d tests passed!\n", test_passed);
    printf("========================================\n");

#ifdef DEBUG
    printf("\n");
    reml_debug_print_alloc_stats();
    extern void reml_debug_print_refcount_stats(void);
    reml_debug_print_refcount_stats();
#endif

    return 0;
}
