#include "lsp.h"

#include <libcocoa/watch.h>
#include <processbridge/processbridge.h>
#include <yyjson.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { CHUNK = 16 * 1024, CHUNKS = 8, MESSAGE_LIMIT = 16 * 1024 * 1024, ITEM_LIMIT = 500 };

typedef struct { char *data; size_t length, capacity; } buffer;

struct lsp {
    pb_process *process;
    libcocoa_watch *output_watch, *error_watch, *input_watch;
    lsp_callbacks callbacks;
    buffer in, out;
    size_t sent;            /* Bytes of out already written. */

    bool ready, dead;       /* ready: the server answered initialize. */
    bool open;              /* The server knows the document. */
    bool analysing;         /* A text was sent and diagnostics are awaited. */
    char *uri;              /* NULL without a document. */
    char *pending;          /* Text not yet sent. */
    size_t pending_length;
    int version;
    int next_id, completion_id;
    bool completion_waiting;
    lsp_position completion_at;
    int hover_id;
    bool hover_waiting;
    lsp_position hover_at;
    int definition_id, format_id;
    bool definition_waiting, format_waiting;
    lsp_position definition_at;
    int format_indent;

    int busy;               /* Inside a callback; delays destruction. */
    bool destroyed;
};

static bool append(buffer *into, const char *bytes, size_t length)
{
    if (into->length + length + 1 > into->capacity) {
        size_t capacity = into->capacity ? into->capacity : 4096;
        while (capacity < into->length + length + 1) capacity *= 2;
        char *data = realloc(into->data, capacity);
        if (!data) return false;
        into->data = data;
        into->capacity = capacity;
    }
    memcpy(into->data + into->length, bytes, length);
    into->length += length;
    into->data[into->length] = '\0';
    return true;
}

size_t lsp_byte_of(const char *line, size_t length, uint32_t character)
{
    size_t at = 0;
    for (uint32_t units = 0; at < length && units < character;) {
        units += (unsigned char)line[at] >= 0xf0 ? 2 : 1;
        do ++at; while (at < length && ((unsigned char)line[at] & 0xc0) == 0x80);
    }
    return at;
}

uint32_t lsp_character_of(const char *line, size_t offset)
{
    uint32_t units = 0;
    for (size_t i = 0; i < offset; ++i) {
        const unsigned char byte = (unsigned char)line[i];
        if ((byte & 0xc0) != 0x80) units += byte >= 0xf0 ? 2 : 1;
    }
    return units;
}

/* The byte offset of a position in a whole text, clipped to it. */
static size_t offset_of(const char *text, size_t length, lsp_position position)
{
    size_t at = 0;
    for (uint32_t line = 0; line < position.line; ++line) {
        const char *newline = memchr(text + at, '\n', length - at);
        if (!newline) return length;
        at = (size_t)(newline - text) + 1;
    }
    const char *newline = memchr(text + at, '\n', length - at);
    const size_t end = newline ? (size_t)(newline - text) : length;
    return at + lsp_byte_of(text + at, end - at, position.character);
}

typedef struct { size_t start, end, order; const char *text; } span;

static int by_place(const void *first, const void *second)
{
    const span *a = first, *b = second;
    if (a->start != b->start) return a->start < b->start ? -1 : 1;
    /* Insertions at one place keep the order they were given in. */
    return a->order < b->order ? -1 : 1;
}

char *lsp_apply_edits(const char *text, size_t length, const lsp_edit *edits, size_t count,
                      size_t *out_length)
{
    span *spans = count ? malloc(count * sizeof(*spans)) : NULL;
    if (count && !spans) return NULL;
    size_t size = length;
    for (size_t i = 0; i < count; ++i) {
        spans[i] = (span){offset_of(text, length, edits[i].range.start),
                          offset_of(text, length, edits[i].range.end), i, edits[i].text};
        size += strlen(edits[i].text);
    }
    if (count) qsort(spans, count, sizeof(*spans), by_place);
    char *out = malloc(size + 1);
    size_t at = 0, from = 0;
    for (size_t i = 0; out && i < count; ++i) {
        if (spans[i].start < from || spans[i].end < spans[i].start) {
            free(out);
            out = NULL;
            break;
        }
        memcpy(out + at, text + from, spans[i].start - from);
        at += spans[i].start - from;
        memcpy(out + at, spans[i].text, strlen(spans[i].text));
        at += strlen(spans[i].text);
        from = spans[i].end;
    }
    if (out) {
        memcpy(out + at, text + from, length - from);
        at += length - from;
        out[at] = '\0';
        *out_length = at;
    }
    free(spans);
    return out;
}

/* The bytes of the name character at `at`, or 0 when there is none. ASCII
 * letters, digits and `_`, and any non-ASCII character except the spaces,
 * punctuation and symbols that Japanese text puts between words. */
static size_t name_char(const char *line, size_t length, size_t at)
{
    const unsigned char first = (unsigned char)line[at];
    if (first < 0x80) {
        return (first == '_' || (first >= 'a' && first <= 'z') || (first >= 'A' && first <= 'Z') ||
                (first >= '0' && first <= '9')) ? 1 : 0;
    }
    size_t size = first >= 0xf0 ? 4 : first >= 0xe0 ? 3 : first >= 0xc0 ? 2 : 0;
    if (!size || at + size > length) return 0;
    uint32_t code = first & (0xffu >> (size + 1));
    for (size_t i = 1; i < size; ++i) {
        const unsigned char next = (unsigned char)line[at + i];
        if ((next & 0xc0) != 0x80) return 0;
        code = code << 6 | (next & 0x3f);
    }
    const bool separator = (code >= 0x80 && code <= 0xbf && code != 0xaa && code != 0xb5 && code != 0xba) ||
                           code == 0xd7 || code == 0xf7 || (code >= 0x2000 && code <= 0x2bff) ||
                           (code >= 0x3000 && code <= 0x3004) || (code >= 0x3008 && code <= 0x3020) ||
                           code == 0x3030 || code == 0x30fb || (code >= 0xfe30 && code <= 0xfe6f) ||
                           (code >= 0xff00 && code <= 0xff0f) || (code >= 0xff1a && code <= 0xff20) ||
                           (code >= 0xff3b && code <= 0xff40 && code != 0xff3f) ||
                           (code >= 0xff5b && code <= 0xff65);
    return separator ? 0 : size;
}

/* The start of the name character that ends at `end`, or `end` when none does. */
static size_t name_before(const char *line, size_t length, size_t end)
{
    size_t from = end;
    while (from && end - from < 4 && ((unsigned char)line[from - 1] & 0xc0) == 0x80) --from;
    if (!from) return end;
    --from;
    return name_char(line, length, from) == end - from ? from : end;
}

bool lsp_name_at(const char *line, size_t length, size_t offset, size_t *start, size_t *end)
{
    if (offset > length) return false;
    while (offset < length && ((unsigned char)line[offset] & 0xc0) == 0x80) --offset;
    if (offset == length || !name_char(line, length, offset)) {
        const size_t before = offset ? name_before(line, length, offset) : offset;
        if (before == offset) return false;
        offset = before;
    }
    size_t from = offset, to = offset;
    for (size_t before; from && (before = name_before(line, length, from)) != from;) from = before;
    for (size_t size; to < length && (size = name_char(line, length, to));) to += size;
    *start = from;
    *end = to;
    return true;
}

static bool whole_name(const char *line, size_t length, size_t at, const char *name, size_t name_length)
{
    return name_length && at + name_length <= length && !memcmp(line + at, name, name_length) &&
           (!at || name_before(line, length, at) == at) &&
           (at + name_length == length || !name_char(line, length, at + name_length));
}

size_t lsp_find_name(const char *line, size_t length, const char *name, size_t name_length,
                     uint32_t character)
{
    const size_t converted = lsp_byte_of(line, length, character);
    if (whole_name(line, length, converted, name, name_length)) return converted;
    for (size_t at = 0; at < length; ++at) {
        if (whole_name(line, length, at, name, name_length)) return at;
    }
    return SIZE_MAX;
}

static char *file_uri(const char *path)
{
    static const char hex[] = "0123456789ABCDEF";
    char *uri = malloc(strlen(path) * 3 + 8);
    if (!uri) return NULL;
    memcpy(uri, "file://", 7);
    size_t at = 7;
    for (const unsigned char *in = (const unsigned char *)path; *in; ++in) {
        const bool plain = (*in >= 'a' && *in <= 'z') || (*in >= 'A' && *in <= 'Z') ||
                           (*in >= '0' && *in <= '9') || strchr("-._~/", *in);
        if (plain) {
            uri[at++] = (char)*in;
        } else {
            uri[at++] = '%';
            uri[at++] = hex[*in >> 4];
            uri[at++] = hex[*in & 15];
        }
    }
    uri[at] = '\0';
    return uri;
}

static void release(lsp *client)
{
    if (!client->destroyed || client->busy) return;
    free(client->in.data);
    free(client->out.data);
    free(client->uri);
    free(client->pending);
    free(client);
}

static void shut(lsp *client)
{
    client->dead = true;
    libcocoa_watch_cancel(client->output_watch);
    libcocoa_watch_cancel(client->error_watch);
    libcocoa_watch_cancel(client->input_watch);
    client->output_watch = client->error_watch = client->input_watch = NULL;
    pb_destroy(client->process);
    client->process = NULL;
}

static void stop(lsp *client, const char *reason)
{
    if (client->dead) return;
    shut(client);
    if (client->callbacks.stopped) {
        ++client->busy;
        client->callbacks.stopped(client->callbacks.context, reason);
        --client->busy;
    }
}

static void write_out(void *context);

/* Writes what the pipe accepts and watches it for the rest. */
static void flush(lsp *client)
{
    while (!client->dead && client->sent < client->out.length) {
        size_t count = 0;
        const pb_result result = pb_write(client->process, client->out.data + client->sent,
                                          client->out.length - client->sent, &count);
        if (result == PB_OK && count) {
            client->sent += count;
        } else if (result == PB_OK || result == PB_AGAIN) {
            if (!client->input_watch) {
                client->input_watch = libcocoa_watch_writable(pb_input_descriptor(client->process),
                                                              write_out, client);
            }
            return;
        } else {
            stop(client, "言語サーバーへ書き込めません");
            return;
        }
    }
    client->out.length = client->sent = 0;
    libcocoa_watch_cancel(client->input_watch);
    client->input_watch = NULL;
}

static void write_out(void *context)
{
    lsp *client = context;
    flush(client);
    release(client);
}

/* Takes ownership of the document, whose root is the message. */
static void send(lsp *client, yyjson_mut_doc *message)
{
    size_t length = 0;
    char *body = message ? yyjson_mut_write(message, 0, &length) : NULL;
    yyjson_mut_doc_free(message);
    if (!body || client->dead) {
        free(body);
        return;
    }
    char header[64];
    const int size = snprintf(header, sizeof(header), "Content-Length: %zu\r\n\r\n", length);
    /* Drop what was written before queueing more. */
    if (client->sent) {
        memmove(client->out.data, client->out.data + client->sent, client->out.length - client->sent);
        client->out.length -= client->sent;
        client->sent = 0;
    }
    if (append(&client->out, header, (size_t)size) && append(&client->out, body, length)) flush(client);
    else stop(client, "メモリが足りません");
    free(body);
}

/* A request when id is positive, otherwise a notification. */
static yyjson_mut_doc *message(const char *method, int id, yyjson_mut_val **params)
{
    yyjson_mut_doc *doc = yyjson_mut_doc_new(NULL);
    if (!doc) return NULL;
    yyjson_mut_val *root = yyjson_mut_obj(doc);
    yyjson_mut_doc_set_root(doc, root);
    yyjson_mut_obj_add_str(doc, root, "jsonrpc", "2.0");
    if (id > 0) yyjson_mut_obj_add_int(doc, root, "id", id);
    yyjson_mut_obj_add_str(doc, root, "method", method);
    *params = yyjson_mut_obj(doc);
    yyjson_mut_obj_add_val(doc, root, "params", *params);
    return doc;
}

static yyjson_mut_val *child(yyjson_mut_doc *doc, yyjson_mut_val *object, const char *key)
{
    yyjson_mut_val *value = yyjson_mut_obj(doc);
    yyjson_mut_obj_add_val(doc, object, key, value);
    return value;
}

/* Sends the text that is waiting, opening the document if needed. */
static void send_text(lsp *client)
{
    if (!client->ready || !client->uri || !client->pending) return;
    yyjson_mut_val *params;
    yyjson_mut_doc *doc = message(client->open ? "textDocument/didChange" : "textDocument/didOpen", 0, &params);
    if (!doc) return;
    yyjson_mut_val *target = child(doc, params, "textDocument");
    yyjson_mut_obj_add_str(doc, target, "uri", client->uri);
    yyjson_mut_obj_add_int(doc, target, "version", ++client->version);
    if (client->open) {
        yyjson_mut_val *changes = yyjson_mut_arr(doc);
        yyjson_mut_obj_add_val(doc, params, "contentChanges", changes);
        yyjson_mut_val *change = yyjson_mut_arr_add_obj(doc, changes);
        yyjson_mut_obj_add_strncpy(doc, change, "text", client->pending, client->pending_length);
    } else {
        yyjson_mut_obj_add_str(doc, target, "languageId", "reml");
        yyjson_mut_obj_add_strncpy(doc, target, "text", client->pending, client->pending_length);
    }
    client->open = true;
    client->analysing = true;
    free(client->pending);
    client->pending = NULL;
    send(client, doc);
}

/* Sends a request about the open document, after the latest text. Returns its
 * id, or zero when it cannot be sent yet. */
static int ask(lsp *client, const char *method, const lsp_position *at, int indent)
{
    send_text(client); /* The request refers to the latest text. */
    if (!client->open) return 0;
    yyjson_mut_val *params;
    const int id = ++client->next_id;
    yyjson_mut_doc *doc = message(method, id, &params);
    if (!doc) return 0;
    yyjson_mut_obj_add_str(doc, child(doc, params, "textDocument"), "uri", client->uri);
    if (at) {
        yyjson_mut_val *position = child(doc, params, "position");
        yyjson_mut_obj_add_uint(doc, position, "line", at->line);
        yyjson_mut_obj_add_uint(doc, position, "character", at->character);
    } else {
        yyjson_mut_val *options = child(doc, params, "options");
        yyjson_mut_obj_add_int(doc, options, "tabSize", indent);
        yyjson_mut_obj_add_bool(doc, options, "insertSpaces", true);
    }
    send(client, doc);
    return id;
}

/* Sends the requests that are waiting for the server to be ready. */
static void send_requests(lsp *client)
{
    if (!client->ready || !client->uri) return;
    if (client->completion_waiting) {
        client->completion_id = ask(client, "textDocument/completion", &client->completion_at, 0);
        client->completion_waiting = !client->completion_id;
    }
    if (client->hover_waiting) {
        client->hover_id = ask(client, "textDocument/hover", &client->hover_at, 0);
        client->hover_waiting = !client->hover_id;
    }
    if (client->definition_waiting) {
        client->definition_id = ask(client, "textDocument/definition", &client->definition_at, 0);
        client->definition_waiting = !client->definition_id;
    }
    if (client->format_waiting) {
        client->format_id = ask(client, "textDocument/formatting", NULL, client->format_indent);
        client->format_waiting = !client->format_id;
    }
}

static bool read_position(yyjson_val *value, lsp_position *out)
{
    yyjson_val *line = yyjson_obj_get(value, "line"), *character = yyjson_obj_get(value, "character");
    if (!yyjson_is_uint(line) || !yyjson_is_uint(character)) return false;
    *out = (lsp_position){(uint32_t)yyjson_get_uint(line), (uint32_t)yyjson_get_uint(character)};
    return true;
}

static bool read_range(yyjson_val *value, lsp_range *out)
{
    return read_position(yyjson_obj_get(value, "start"), &out->start) &&
           read_position(yyjson_obj_get(value, "end"), &out->end);
}

static void receive_diagnostics(lsp *client, yyjson_val *params)
{
    const char *uri = yyjson_get_str(yyjson_obj_get(params, "uri"));
    if (!uri || !client->uri || strcmp(uri, client->uri)) return;
    yyjson_val *version = yyjson_obj_get(params, "version");
    if (version && yyjson_get_int(version) != client->version) return;
    client->analysing = false;
    if (client->pending) { /* Already out of date. */
        send_text(client);
        return;
    }
    yyjson_val *list = yyjson_obj_get(params, "diagnostics");
    const size_t size = yyjson_arr_size(list);
    lsp_diagnostic *out = size ? calloc(size, sizeof(*out)) : NULL;
    if (size && !out) return;
    size_t count = 0, index, total;
    yyjson_val *item;
    yyjson_arr_foreach(list, index, total, item) {
        lsp_diagnostic *next = &out[count];
        next->message = yyjson_get_str(yyjson_obj_get(item, "message"));
        yyjson_val *severity = yyjson_obj_get(item, "severity");
        next->severity = severity ? yyjson_get_int(severity) : 1;
        if (next->message && read_range(yyjson_obj_get(item, "range"), &next->range)) ++count;
    }
    ++client->busy;
    client->callbacks.diagnostics(client->callbacks.context, out, count);
    --client->busy;
    free(out);
}

static void receive_completion(lsp *client, yyjson_val *result)
{
    yyjson_val *list = yyjson_is_arr(result) ? result : yyjson_obj_get(result, "items");
    size_t size = yyjson_arr_size(list);
    if (size > ITEM_LIMIT) size = ITEM_LIMIT;
    lsp_item *items = calloc(size ? size : 1, sizeof(*items));
    if (!items) return;
    size_t count = 0, index, total;
    yyjson_val *value;
    yyjson_arr_foreach(list, index, total, value) {
        if (count == size) break;
        lsp_item *item = &items[count];
        item->label = yyjson_get_str(yyjson_obj_get(value, "label"));
        if (!item->label) continue;
        item->filter = yyjson_get_str(yyjson_obj_get(value, "filterText"));
        if (!item->filter) item->filter = item->label;
        yyjson_val *edit = yyjson_obj_get(value, "textEdit");
        item->text = yyjson_get_str(yyjson_obj_get(edit, "newText"));
        item->has_range = item->text && read_range(yyjson_obj_get(edit, "range"), &item->range);
        if (!item->text) item->text = yyjson_get_str(yyjson_obj_get(value, "insertText"));
        if (!item->text) item->text = item->label;
        yyjson_val *extra = yyjson_obj_get(value, "additionalTextEdits"), *entry;
        const size_t extras = yyjson_arr_size(extra);
        lsp_edit *edits = extras ? calloc(extras, sizeof(*edits)) : NULL;
        if (edits) {
            size_t i, n, used = 0;
            yyjson_arr_foreach(extra, i, n, entry) {
                edits[used].text = yyjson_get_str(yyjson_obj_get(entry, "newText"));
                if (edits[used].text && read_range(yyjson_obj_get(entry, "range"), &edits[used].range)) ++used;
            }
            item->extra = edits;
            item->extra_count = used;
        }
        ++count;
    }
    ++client->busy;
    client->callbacks.completion(client->callbacks.context, items, count);
    --client->busy;
    for (size_t i = 0; i < count; ++i) free((void *)items[i].extra);
    free(items);
}

static void receive_definition(lsp *client, yyjson_val *result)
{
    /* One location, or a list whose first is taken. */
    yyjson_val *location = yyjson_is_arr(result) ? yyjson_arr_get_first(result) : result;
    const char *uri = yyjson_get_str(yyjson_obj_get(location, "uri"));
    lsp_range range;
    const bool here = uri && client->uri && !strcmp(uri, client->uri) &&
                      read_range(yyjson_obj_get(location, "range"), &range);
    ++client->busy;
    client->callbacks.definition(client->callbacks.context, here ? &range : NULL);
    --client->busy;
}

static void receive_formatting(lsp *client, yyjson_val *result)
{
    const size_t size = yyjson_arr_size(result);
    lsp_edit *edits = size ? calloc(size, sizeof(*edits)) : NULL;
    bool answered = yyjson_is_arr(result) || yyjson_is_null(result);
    size_t count = 0, index, total;
    yyjson_val *value;
    yyjson_arr_foreach(result, index, total, value) {
        if (!edits) break;
        edits[count].text = yyjson_get_str(yyjson_obj_get(value, "newText"));
        if (edits[count].text && read_range(yyjson_obj_get(value, "range"), &edits[count].range)) ++count;
    }
    if (count != size) answered = false; /* A part of the edits is no use. */
    ++client->busy;
    client->callbacks.formatting(client->callbacks.context, edits, answered ? count : 0, answered);
    --client->busy;
    free(edits);
}

static void receive(lsp *client, const char *body, size_t length)
{
    yyjson_doc *doc = yyjson_read(body, length, 0);
    if (!doc) {
        stop(client, "言語サーバーの応答を読めません");
        return;
    }
    yyjson_val *root = yyjson_doc_get_root(doc);
    const char *method = yyjson_get_str(yyjson_obj_get(root, "method"));
    yyjson_val *id = yyjson_obj_get(root, "id");
    if (method && id) { /* A request from the server, which we do not support. */
        yyjson_mut_doc *reply = yyjson_mut_doc_new(NULL);
        if (reply) {
            yyjson_mut_val *top = yyjson_mut_obj(reply);
            yyjson_mut_doc_set_root(reply, top);
            yyjson_mut_obj_add_str(reply, top, "jsonrpc", "2.0");
            if (yyjson_is_str(id)) yyjson_mut_obj_add_strcpy(reply, top, "id", yyjson_get_str(id));
            else yyjson_mut_obj_add_int(reply, top, "id", yyjson_get_int(id));
            yyjson_mut_val *error = child(reply, top, "error");
            yyjson_mut_obj_add_int(reply, error, "code", -32601);
            yyjson_mut_obj_add_str(reply, error, "message", "not supported");
            send(client, reply);
        }
    } else if (method) {
        if (!strcmp(method, "textDocument/publishDiagnostics")) {
            receive_diagnostics(client, yyjson_obj_get(root, "params"));
        }
    } else if (yyjson_is_int(id) && yyjson_get_int(id) == 1 && !client->ready) {
        client->ready = true;
        yyjson_mut_val *params;
        send(client, message("initialized", 0, &params));
        send_text(client);
        send_requests(client);
    } else if (yyjson_is_int(id) && yyjson_get_int(id) == client->completion_id) {
        receive_completion(client, yyjson_obj_get(root, "result"));
    } else if (client->hover_id && yyjson_is_int(id) && yyjson_get_int(id) == client->hover_id) {
        client->hover_id = 0;
        yyjson_val *contents = yyjson_obj_get(yyjson_obj_get(root, "result"), "contents");
        const char *text = yyjson_get_str(yyjson_is_str(contents) ? contents : yyjson_obj_get(contents, "value"));
        if (client->callbacks.hover) client->callbacks.hover(client->callbacks.context, text);
    } else if (yyjson_is_int(id) && yyjson_get_int(id) == client->definition_id) {
        client->definition_id = 0;
        receive_definition(client, yyjson_obj_get(root, "result"));
    } else if (yyjson_is_int(id) && yyjson_get_int(id) == client->format_id) {
        client->format_id = 0;
        receive_formatting(client, yyjson_obj_get(root, "result"));
    }
    yyjson_doc_free(doc);
}

/* Handles every complete message in the input buffer. */
static void process(lsp *client)
{
    size_t used = 0;
    while (!client->dead && !client->destroyed) {
        const char *start = client->in.data + used;
        const char *blank = used < client->in.length ? strstr(start, "\r\n\r\n") : NULL;
        if (!blank) break;
        const char *field = strstr(start, "Content-Length:");
        const unsigned long size = field && field < blank ? strtoul(field + 15, NULL, 10) : 0;
        if (!size || size > MESSAGE_LIMIT) {
            stop(client, "言語サーバーの応答の形式が不正です");
            return;
        }
        const size_t body = (size_t)(blank + 4 - client->in.data);
        if (client->in.length - body < size) break;
        used = body + size;
        receive(client, client->in.data + body, size);
    }
    if (used && used <= client->in.length) {
        memmove(client->in.data, client->in.data + used, client->in.length - used);
        client->in.length -= used;
        client->in.data[client->in.length] = '\0';
    }
}

static void readable(void *context)
{
    lsp *client = context;
    ++client->busy;
    for (int i = 0; i < CHUNKS && !client->dead && !client->destroyed; ++i) {
        char chunk[CHUNK];
        size_t count;
        const pb_result result = pb_read(client->process, PB_STDOUT, chunk, sizeof(chunk), &count);
        if (result == PB_AGAIN) break;
        if (result != PB_OK || !append(&client->in, chunk, count)) {
            stop(client, "言語サーバーが終了しました");
            break;
        }
        process(client);
    }
    --client->busy;
    release(client);
}

/* The server's log is not shown, but has to be drained. */
static void drain_errors(void *context)
{
    lsp *client = context;
    char chunk[CHUNK];
    size_t count;
    if (pb_read(client->process, PB_STDERR, chunk, sizeof(chunk), &count) == PB_END) {
        libcocoa_watch_cancel(client->error_watch);
        client->error_watch = NULL;
    }
}

lsp *lsp_start(const char *const *argv, const char *directory, const lsp_callbacks *callbacks,
               int *os_error)
{
    lsp *client = calloc(1, sizeof(*client));
    if (!client) return NULL;
    const pb_options options = {.argv = argv, .directory = directory, .open_input = true};
    if (pb_start(&options, &client->process, os_error) != PB_OK) {
        free(client);
        return NULL;
    }
    client->callbacks = *callbacks;
    client->output_watch = libcocoa_watch_readable(pb_descriptor(client->process, PB_STDOUT), readable, client);
    client->error_watch = libcocoa_watch_readable(pb_descriptor(client->process, PB_STDERR), drain_errors, client);

    yyjson_mut_val *params;
    client->next_id = 1;
    yyjson_mut_doc *doc = message("initialize", 1, &params);
    if (doc) {
        yyjson_mut_obj_add_null(doc, params, "processId");
        yyjson_mut_obj_add_null(doc, params, "rootUri");
        child(doc, params, "capabilities");
    }
    send(client, doc);
    return client;
}

void lsp_destroy(lsp *client)
{
    if (!client || client->destroyed) return;
    client->destroyed = true;
    if (!client->dead) shut(client);
    release(client);
}

bool lsp_alive(const lsp *client) { return client && !client->dead; }

static void keep_text(lsp *client, const char *text, size_t length)
{
    char *copy = malloc(length ? length : 1);
    if (!copy) return;
    memcpy(copy, text, length);
    free(client->pending);
    client->pending = copy;
    client->pending_length = length;
}

void lsp_close_document(lsp *client)
{
    if (!client) return;
    if (client->open && !client->dead) {
        yyjson_mut_val *params;
        yyjson_mut_doc *doc = message("textDocument/didClose", 0, &params);
        if (doc) yyjson_mut_obj_add_strcpy(doc, child(doc, params, "textDocument"), "uri", client->uri);
        send(client, doc);
    }
    free(client->uri);
    free(client->pending);
    client->uri = client->pending = NULL;
    client->open = client->analysing = client->completion_waiting = false;
    client->completion_id = client->definition_id = client->format_id = 0;
    client->hover_id = 0;
    client->hover_waiting = false;
    client->definition_waiting = client->format_waiting = false;
}

void lsp_open(lsp *client, const char *path, const char *text, size_t length)
{
    if (!client || client->dead) return;
    lsp_close_document(client);
    client->uri = file_uri(path);
    if (!client->uri) return;
    keep_text(client, text, length);
    send_text(client);
}

void lsp_change(lsp *client, const char *text, size_t length)
{
    if (!client || client->dead || !client->uri) return;
    client->hover_id = 0;
    client->hover_waiting = false;
    keep_text(client, text, length);
    if (!client->analysing) send_text(client);
}

void lsp_complete(lsp *client, lsp_position position)
{
    if (!client || client->dead || !client->uri) return;
    client->completion_at = position;
    client->completion_waiting = true;
    send_requests(client);
}

void lsp_hover(lsp *client, lsp_position position)
{
    if (!client || client->dead || !client->uri) return;
    client->hover_at = position;
    client->hover_waiting = true;
    client->hover_id = 0;
    send_requests(client);
}

void lsp_define(lsp *client, lsp_position position)
{
    if (!client || client->dead || !client->uri) return;
    client->definition_at = position;
    client->definition_waiting = true;
    send_requests(client);
}

void lsp_format(lsp *client, int indent)
{
    if (!client || client->dead || !client->uri) return;
    client->format_indent = indent;
    client->format_waiting = true;
    send_requests(client);
}
