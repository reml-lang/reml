/* 立体の描画。深度つきの描画先に描き、窓の描画先へ写す。 */
#include <draw/scene.h>
#include <GLES3/gl3.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#define GL_API(X) \
    X(AttachShader, ATTACHSHADER) X(BindBuffer, BINDBUFFER) \
    X(BindFramebuffer, BINDFRAMEBUFFER) X(BindRenderbuffer, BINDRENDERBUFFER) \
    X(BindVertexArray, BINDVERTEXARRAY) X(BlitFramebuffer, BLITFRAMEBUFFER) \
    X(BufferData, BUFFERDATA) X(CheckFramebufferStatus, CHECKFRAMEBUFFERSTATUS) \
    X(Clear, CLEAR) X(ClearColor, CLEARCOLOR) X(ClearDepthf, CLEARDEPTHF) \
    X(ColorMask, COLORMASK) X(CompileShader, COMPILESHADER) X(CreateProgram, CREATEPROGRAM) \
    X(CreateShader, CREATESHADER) X(DeleteBuffers, DELETEBUFFERS) \
    X(DeleteFramebuffers, DELETEFRAMEBUFFERS) X(DeleteProgram, DELETEPROGRAM) \
    X(DeleteRenderbuffers, DELETERENDERBUFFERS) X(DeleteShader, DELETESHADER) \
    X(DeleteVertexArrays, DELETEVERTEXARRAYS) X(DepthFunc, DEPTHFUNC) X(DepthMask, DEPTHMASK) \
    X(Disable, DISABLE) X(DrawElementsInstanced, DRAWELEMENTSINSTANCED) X(Enable, ENABLE) \
    X(EnableVertexAttribArray, ENABLEVERTEXATTRIBARRAY) \
    X(FramebufferRenderbuffer, FRAMEBUFFERRENDERBUFFER) X(GenBuffers, GENBUFFERS) \
    X(GenFramebuffers, GENFRAMEBUFFERS) X(GenRenderbuffers, GENRENDERBUFFERS) \
    X(GenVertexArrays, GENVERTEXARRAYS) X(GetError, GETERROR) X(GetIntegerv, GETINTEGERV) \
    X(GetProgramiv, GETPROGRAMIV) X(GetUniformLocation, GETUNIFORMLOCATION) \
    X(LinkProgram, LINKPROGRAM) X(PixelStorei, PIXELSTOREI) X(ReadPixels, READPIXELS) \
    X(RenderbufferStorageMultisample, RENDERBUFFERSTORAGEMULTISAMPLE) \
    X(ShaderSource, SHADERSOURCE) X(Uniform1f, UNIFORM1F) X(Uniform1i, UNIFORM1I) \
    X(Uniform3fv, UNIFORM3FV) X(Uniform4fv, UNIFORM4FV) X(UniformMatrix4fv, UNIFORMMATRIX4FV) \
    X(UseProgram, USEPROGRAM) X(VertexAttribDivisor, VERTEXATTRIBDIVISOR) \
    X(VertexAttribPointer, VERTEXATTRIBPOINTER) X(Viewport, VIEWPORT)

typedef struct {
    uint64_t id;
    GLuint array, buffers[3]; /* 頂点、添字、配置 */
} uploaded;

struct dr_space {
#define DECLARE(name, upper) PFNGL##upper##PROC name;
    GL_API(DECLARE)
#undef DECLARE
    GLuint program;
    GLint projection, view, eye, ambient, light_count, light_at, light_color;
    /* [0] は多重標本、[1] は窓へ写す前の1標本。 */
    GLuint frames[2], colors[2], depth;
    uint32_t width, height;
    uploaded *meshes; /* id の昇順 */
    size_t count, capacity;
};

static const char vertex_source[] =
    "#version 300 es\n"
    "layout(location=0) in vec3 position;\n"
    "layout(location=1) in vec3 normal;\n"
    "layout(location=2) in vec4 row0;\n"
    "layout(location=3) in vec4 row1;\n"
    "layout(location=4) in vec4 row2;\n"
    "layout(location=5) in vec3 tint;\n"
    "layout(location=6) in vec3 finish;\n"
    "uniform mat4 projection;\n"
    "uniform mat4 view;\n"
    "out vec3 at; out vec3 facing;\n"
    "flat out vec3 base; flat out vec3 surface;\n"
    "vec3 linear(vec3 c) {\n"
    "  return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));\n"
    "}\n"
    "void main() {\n"
    "  vec4 p = vec4(position, 1.0);\n"
    "  at = vec3(dot(row0, p), dot(row1, p), dot(row2, p));\n"
    /* 余因子行列で法線を変換する。拡大率が異なっても面に垂直で、逆行列は要らない。 */
    "  facing = vec3(dot(cross(row1.xyz, row2.xyz), normal),\n"
    "                dot(cross(row2.xyz, row0.xyz), normal),\n"
    "                dot(cross(row0.xyz, row1.xyz), normal));\n"
    "  if (dot(row0.xyz, cross(row1.xyz, row2.xyz)) < 0.0) facing = -facing;\n"
    "  base = linear(tint); surface = finish;\n"
    "  gl_Position = projection * (view * vec4(at, 1.0));\n"
    "}\n";

static const char fragment_source[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "in vec3 at; in vec3 facing;\n"
    "flat in vec3 base; flat in vec3 surface;\n"
    "uniform vec3 eye; uniform float ambient; uniform int light_count;\n"
    "uniform vec4 light_at[8]; uniform vec3 light_color[8];\n"
    "out vec4 result;\n"
    "vec3 encoded(vec3 c) {\n"
    "  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));\n"
    "}\n"
    "void main() {\n"
    "  vec3 lit = base * (ambient + surface.x);\n"
    "  if (surface.x < 1.0 && dot(facing, facing) > 0.0) {\n"
    "    vec3 n = normalize(facing);\n"
    "    vec3 v = normalize(eye - at);\n"
    "    if (dot(n, v) < 0.0) n = -n;\n"
    "    for (int i = 0; i < light_count; ++i) {\n"
    "      vec3 l = light_at[i].xyz;\n"
    "      float reach = 1.0;\n"
    "      if (light_at[i].w > 0.5) {\n"
    "        l -= at;\n"
    "        float d2 = max(dot(l, l), 1e-4);\n"
    "        reach = 1.0 / (12.566370614 * d2);\n"
    "      }\n"
    "      l = normalize(l);\n"
    "      float d = dot(n, l);\n"
    "      if (d > 0.0) {\n"
    "        float s = surface.y * pow(max(dot(n, normalize(l + v)), 0.0), surface.z);\n"
    "        lit += light_color[i] * reach * (base * d + s);\n"
    "      }\n"
    "    }\n"
    "  }\n"
    "  result = vec4(encoded(clamp(lit, 0.0, 1.0)), 1.0);\n"
    "}\n";

static GLuint shader(dr_space *s, GLenum kind, const char *source)
{
    GLuint id = s->CreateShader(kind);
    if (!id) return 0;
    s->ShaderSource(id, 1, &source, NULL);
    s->CompileShader(id);
    return id;
}

static bool build_program(dr_space *s)
{
    GLuint vertex = shader(s, GL_VERTEX_SHADER, vertex_source);
    GLuint fragment = shader(s, GL_FRAGMENT_SHADER, fragment_source);
    s->program = s->CreateProgram();
    GLint linked = GL_FALSE;
    if (vertex && fragment && s->program) {
        s->AttachShader(s->program, vertex);
        s->AttachShader(s->program, fragment);
        s->LinkProgram(s->program);
        s->GetProgramiv(s->program, GL_LINK_STATUS, &linked);
    }
    s->DeleteShader(vertex);
    s->DeleteShader(fragment);
    if (!linked) return false;
#define UNIFORM(field) s->field = s->GetUniformLocation(s->program, #field)
    UNIFORM(projection); UNIFORM(view); UNIFORM(eye); UNIFORM(ambient);
    UNIFORM(light_count); UNIFORM(light_at); UNIFORM(light_color);
#undef UNIFORM
    return true;
}

dr_space *dr_space_create(dr_gl_proc (*lookup)(void *, const char *), void *device)
{
    dr_space *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
#define LOAD(name, upper) \
    if (!(s->name = (PFNGL##upper##PROC)lookup(device, "gl" #name))) goto fail;
    GL_API(LOAD)
#undef LOAD
    if (build_program(s)) return s;
    s->DeleteProgram(s->program);
fail:
    free(s);
    return NULL;
}

static void delete_frames(dr_space *s)
{
    s->DeleteFramebuffers(2, s->frames);
    s->DeleteRenderbuffers(2, s->colors);
    s->DeleteRenderbuffers(1, &s->depth);
    memset(s->frames, 0, sizeof(s->frames));
    memset(s->colors, 0, sizeof(s->colors));
    s->depth = 0;
    s->width = s->height = 0;
}

static bool resize(dr_space *s, uint32_t width, uint32_t height)
{
    if (s->width == width && s->height == height) return true;
    delete_frames(s);
    GLint limit = 0, samples = 0;
    s->GetIntegerv(GL_MAX_RENDERBUFFER_SIZE, &limit);
    s->GetIntegerv(GL_MAX_SAMPLES, &samples);
    if (samples > 4) samples = 4;
    if (width > (uint32_t)limit || height > (uint32_t)limit) return false;
    s->GenFramebuffers(2, s->frames);
    s->GenRenderbuffers(2, s->colors);
    s->GenRenderbuffers(1, &s->depth);
    for (int i = 0; i < 2; ++i) {
        s->BindFramebuffer(GL_FRAMEBUFFER, s->frames[i]);
        s->BindRenderbuffer(GL_RENDERBUFFER, s->colors[i]);
        s->RenderbufferStorageMultisample(GL_RENDERBUFFER, i ? 0 : samples, GL_RGBA8,
                                          (GLsizei)width, (GLsizei)height);
        s->FramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, s->colors[i]);
        if (!i) {
            s->BindRenderbuffer(GL_RENDERBUFFER, s->depth);
            s->RenderbufferStorageMultisample(GL_RENDERBUFFER, samples, GL_DEPTH_COMPONENT24,
                                              (GLsizei)width, (GLsizei)height);
            s->FramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_RENDERBUFFER, s->depth);
        }
        if (s->CheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE) {
            delete_frames(s);
            return false;
        }
    }
    s->width = width;
    s->height = height;
    return true;
}

static size_t find(const dr_space *s, uint64_t id)
{
    size_t low = 0, high = s->count;
    while (low < high) {
        size_t middle = low + (high - low) / 2;
        if (s->meshes[middle].id < id) low = middle + 1;
        else high = middle;
    }
    return low;
}

static void delete_mesh(dr_space *s, const uploaded *mesh)
{
    s->DeleteVertexArrays(1, &mesh->array);
    s->DeleteBuffers(3, mesh->buffers);
}

void dr_space_forget(dr_space *s, const uint64_t *ids, uint32_t count)
{
    if (!s) return;
    for (uint32_t i = 0; i < count; ++i) {
        size_t at = find(s, ids[i]);
        if (at == s->count || s->meshes[at].id != ids[i]) continue;
        delete_mesh(s, &s->meshes[at]);
        memmove(&s->meshes[at], &s->meshes[at + 1], (--s->count - at) * sizeof(*s->meshes));
    }
}

static void attribute(dr_space *s, GLuint at, GLint size, GLsizei stride, size_t offset, GLuint every)
{
    s->EnableVertexAttribArray(at);
    s->VertexAttribPointer(at, size, GL_FLOAT, GL_FALSE, stride * (GLsizei)sizeof(float),
                           (const void *)(offset * sizeof(float)));
    s->VertexAttribDivisor(at, every);
}

static const uploaded *upload(dr_space *s, const dr_mesh *mesh, uint32_t *uploads)
{
    size_t at = find(s, mesh->id);
    if (at < s->count && s->meshes[at].id == mesh->id) return &s->meshes[at];
    if (s->count == s->capacity) {
        size_t capacity = s->capacity ? s->capacity * 2 : 16;
        uploaded *grown = realloc(s->meshes, capacity * sizeof(*grown));
        if (!grown) return NULL;
        s->meshes = grown;
        s->capacity = capacity;
    }
    uploaded made = {.id = mesh->id};
    s->GenVertexArrays(1, &made.array);
    s->GenBuffers(3, made.buffers);
    s->BindVertexArray(made.array);
    s->BindBuffer(GL_ARRAY_BUFFER, made.buffers[0]);
    s->BufferData(GL_ARRAY_BUFFER, (GLsizeiptr)mesh->vertex_count * DR_VERTEX_FLOATS * (GLsizeiptr)sizeof(float),
                  mesh->vertices, GL_STATIC_DRAW);
    attribute(s, 0, 3, DR_VERTEX_FLOATS, 0, 0);
    attribute(s, 1, 3, DR_VERTEX_FLOATS, 3, 0);
    s->BindBuffer(GL_ELEMENT_ARRAY_BUFFER, made.buffers[1]);
    s->BufferData(GL_ELEMENT_ARRAY_BUFFER, (GLsizeiptr)mesh->index_count * (GLsizeiptr)sizeof(uint32_t),
                  mesh->indices, GL_STATIC_DRAW);
    s->BindBuffer(GL_ARRAY_BUFFER, made.buffers[2]);
    for (GLuint i = 0; i < 3; ++i) attribute(s, 2 + i, 4, DR_INSTANCE_FLOATS, i * 4, 1);
    attribute(s, 5, 3, DR_INSTANCE_FLOATS, 12, 1);
    attribute(s, 6, 3, DR_INSTANCE_FLOATS, 15, 1);
    memmove(&s->meshes[at + 1], &s->meshes[at], (s->count++ - at) * sizeof(*s->meshes));
    s->meshes[at] = made;
    ++*uploads;
    return &s->meshes[at];
}

static void set_camera(dr_space *s, const dr_scene *scene, float aspect)
{
    const float *v = scene->view;
    const float f = 1.0f / tanf(scene->fov_y / 2), near = scene->near_plane, far = scene->far_plane;
    const float projection[16] = {f / aspect, 0, 0, 0, 0, f, 0, 0,
        0, 0, (far + near) / (near - far), 2 * far * near / (near - far), 0, 0, -1, 0};
    /* 視点は回転の転置に平行移動を掛けて戻す。 */
    const float eye[3] = {-(v[0] * v[3] + v[4] * v[7] + v[8] * v[11]),
        -(v[1] * v[3] + v[5] * v[7] + v[9] * v[11]), -(v[2] * v[3] + v[6] * v[7] + v[10] * v[11])};
    s->UniformMatrix4fv(s->projection, 1, GL_TRUE, projection);
    s->UniformMatrix4fv(s->view, 1, GL_TRUE, v);
    s->Uniform3fv(s->eye, 1, eye);
    s->Uniform1f(s->ambient, scene->ambient);
}

static void set_lights(dr_space *s, const dr_scene *scene)
{
    float at[DR_MAX_LIGHTS * 4], color[DR_MAX_LIGHTS * 3];
    for (uint32_t i = 0; i < scene->light_count; ++i) {
        const float *light = scene->lights + i * DR_LIGHT_FLOATS;
        memcpy(at + i * 4, light, 3 * sizeof(float));
        memcpy(color + i * 3, light + 3, 3 * sizeof(float));
        at[i * 4 + 3] = light[6];
    }
    s->Uniform1i(s->light_count, (GLint)scene->light_count);
    if (!scene->light_count) return;
    s->Uniform4fv(s->light_at, (GLsizei)scene->light_count, at);
    s->Uniform3fv(s->light_color, (GLsizei)scene->light_count, color);
}

static void blit(dr_space *s, GLuint from, GLuint to)
{
    const GLint w = (GLint)s->width, h = (GLint)s->height;
    s->BindFramebuffer(GL_READ_FRAMEBUFFER, from);
    s->BindFramebuffer(GL_DRAW_FRAMEBUFFER, to);
    s->BlitFramebuffer(0, 0, w, h, 0, 0, w, h, GL_COLOR_BUFFER_BIT, GL_NEAREST);
}

bool dr_space_draw(dr_space *s, dr_scene *scene, uint32_t width, uint32_t height)
{
    scene->uploads = 0;
    if (!s || !width || !height || scene->light_count > DR_MAX_LIGHTS) return false;
    while (s->GetError() != GL_NO_ERROR) { }
    if (!resize(s, width, height)) return false;
    s->BindFramebuffer(GL_FRAMEBUFFER, s->frames[0]);
    s->Viewport(0, 0, (GLsizei)width, (GLsizei)height);
    s->Disable(GL_SCISSOR_TEST);
    s->Disable(GL_BLEND);
    s->Disable(GL_CULL_FACE);
    s->Disable(GL_STENCIL_TEST);
    s->Enable(GL_DEPTH_TEST);
    s->DepthFunc(GL_LESS);
    s->DepthMask(GL_TRUE);
    s->ColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
    s->ClearColor(scene->background[0], scene->background[1], scene->background[2], 1);
    s->ClearDepthf(1);
    s->Clear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    s->UseProgram(s->program);
    set_camera(s, scene, (float)width / (float)height);
    set_lights(s, scene);
    for (uint32_t i = 0; i < scene->mesh_count; ++i) {
        const dr_mesh *mesh = &scene->meshes[i];
        const uploaded *ready = upload(s, mesh, &scene->uploads);
        if (!ready) return false;
        s->BindVertexArray(ready->array);
        s->BindBuffer(GL_ARRAY_BUFFER, ready->buffers[2]);
        s->BufferData(GL_ARRAY_BUFFER, (GLsizeiptr)mesh->instance_count * DR_INSTANCE_FLOATS *
                      (GLsizeiptr)sizeof(float), mesh->instances, GL_STREAM_DRAW);
        s->DrawElementsInstanced(GL_TRIANGLES, (GLsizei)mesh->index_count, GL_UNSIGNED_INT, NULL,
                                 (GLsizei)mesh->instance_count);
    }
    s->BindVertexArray(0);
    /* 窓の描画先は形式が異なることがあり、多重標本から直接は写せない。 */
    blit(s, s->frames[0], s->frames[1]);
    blit(s, s->frames[1], 0);
    s->BindFramebuffer(GL_FRAMEBUFFER, 0);
    s->Disable(GL_DEPTH_TEST);
    return s->GetError() == GL_NO_ERROR;
}

bool dr_space_read(dr_space *s, uint32_t width, uint32_t height, uint8_t *rgba)
{
    if (!s) return false;
    while (s->GetError() != GL_NO_ERROR) { }
    s->BindFramebuffer(GL_FRAMEBUFFER, 0);
    s->BindBuffer(GL_PIXEL_PACK_BUFFER, 0);
    s->PixelStorei(GL_PACK_ALIGNMENT, 4);
    s->PixelStorei(GL_PACK_ROW_LENGTH, 0);
    for (uint32_t y = 0; y < height; ++y)
        s->ReadPixels(0, (GLint)(height - 1 - y), (GLsizei)width, 1, GL_RGBA, GL_UNSIGNED_BYTE,
                      rgba + (size_t)y * width * 4);
    return s->GetError() == GL_NO_ERROR;
}

void dr_space_destroy(dr_space *s, bool context_valid)
{
    if (!s) return;
    if (context_valid) {
        for (size_t i = 0; i < s->count; ++i) delete_mesh(s, &s->meshes[i]);
        delete_frames(s);
        s->DeleteProgram(s->program);
    }
    free(s->meshes);
    free(s);
}
