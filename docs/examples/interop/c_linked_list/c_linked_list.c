#include <stddef.h>
#include <stdint.h>

struct Node {
    int32_t value;
    struct Node *next;
};

static struct Node tail = {2, NULL};
static struct Node head = {1, &tail};
static struct Node slot;

struct Node *example_list_head(void) {
    return &head;
}

struct Node *example_list_slot(void) {
    return &slot;
}

struct Node *example_list_end(void) {
    return NULL;
}

int32_t example_list_checksum(const struct Node *current) {
    int32_t result = 0;
    while (current != NULL) {
        result = result * 10 + current->value;
        current = current->next;
    }
    return result;
}
