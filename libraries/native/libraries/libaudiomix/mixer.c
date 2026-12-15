#include "audiomix.h"
#include <miniaudio.h>
#include <math.h>
#include <stdlib.h>

typedef enum { FREE, QUEUED, PLAYING, FINISHED } state;
typedef struct {
    uint64_t start, low, rise, end;
    float from, scale, last;
} duck;
typedef struct { uint64_t frame; uint32_t slot; am_kind kind; } command;
typedef struct {
    ma_audio_buffer_ref buffer;
    ma_sound sound;
    am_cue cue;
    ma_uint32 cache_capacity;
    int generated;
    uint64_t stop, end;
    uint32_t generation;
    state status;
} slot;

struct am_mixer {
    ma_engine engine;
    am_event *events;
    command *commands;
    uint32_t scheduled;
    slot *slots;
    uint32_t *order;
    float *gains;
    duck *ducks;
    uint32_t envelopes;
    uint32_t count, buses, used, head, pending, rate, channels;
    uint64_t frame;
};

static const float silence[2] = {0, 0};

void am_destroy(am_mixer *m)
{
    if (!m) return;
    for (uint32_t i = 0; i < m->count; ++i) {
        ma_sound_uninit(&m->slots[i].sound);
        ma_audio_buffer_ref_uninit(&m->slots[i].buffer);
    }
    ma_engine_uninit(&m->engine);
    free(m->events);
    free(m->commands);
    free(m->order);
    free(m->slots);
    free(m->gains);
    free(m->ducks);
    free(m);
}

am_result am_create(uint32_t rate, uint32_t channels, uint32_t voices, uint32_t buses,
                    am_mixer **out)
{
    if (!out) return AM_INVALID;
    *out = NULL;
    if (!voices || !buses || voices > UINT32_MAX / 4) return AM_INVALID;
    if ((channels != 1 && channels != 2) || (rate != 44100 && rate != 48000)) return AM_UNSUPPORTED;
    am_mixer *m = calloc(1, sizeof(*m));
    if (!m) return AM_NO_MEMORY;
    ma_engine_config cfg = ma_engine_config_init();
    cfg.noDevice = MA_TRUE;
    cfg.channels = channels;
    cfg.sampleRate = rate;
    if (ma_engine_init(&cfg, &m->engine) != MA_SUCCESS) {
        free(m);
        return AM_ENGINE;
    }
    m->channels = channels;
    m->rate = rate;
    m->buses = buses;
    m->gains = calloc(buses, sizeof(*m->gains));
    m->ducks = calloc(buses, sizeof(*m->ducks));
    m->slots = calloc(voices, sizeof(*m->slots));
    m->order = calloc(voices, sizeof(*m->order));
    m->events = calloc(voices * 2, sizeof(*m->events));
    m->commands = calloc(voices * 2, sizeof(*m->commands));
    if (!m->slots || !m->order || !m->gains || !m->ducks || !m->events || !m->commands) {
        am_destroy(m);
        return AM_NO_MEMORY;
    }
    for (uint32_t i = 0; i < buses; ++i) m->gains[i] = m->ducks[i].last = 1;
    for (uint32_t i = 0; i < voices; ++i) {
        slot *s = m->slots + i;
        if (ma_audio_buffer_ref_init(ma_format_f32, channels, silence, 1, &s->buffer) != MA_SUCCESS) {
            am_destroy(m);
            return AM_ENGINE;
        }
        s->buffer.sampleRate = rate;
        if (ma_sound_init_from_data_source(&m->engine, &s->buffer,
                MA_SOUND_FLAG_NO_SPATIALIZATION | MA_SOUND_FLAG_NO_PITCH,
                NULL, &s->sound) != MA_SUCCESS) {
            ma_audio_buffer_ref_uninit(&s->buffer);
            am_destroy(m);
            return AM_ENGINE;
        }
        s->cache_capacity = s->sound.processingCacheCap;
        ++m->count;
    }
    *out = m;
    return AM_OK;
}

/* 各枠の予約は開始・停止各1件。末尾から取り出し、同じ時刻では先着順にする。 */
static void schedule(am_mixer *m, uint32_t i, uint64_t frame, am_kind kind)
{
    uint32_t pos = m->scheduled++;
    while (pos && m->commands[pos - 1].frame <= frame) {
        m->commands[pos] = m->commands[pos - 1];
        --pos;
    }
    m->commands[pos] = (command){frame, i, kind};
}

static void remove_commands(am_mixer *m, uint32_t i, int stop_only)
{
    uint32_t n = 0;
    for (uint32_t j = 0; j < m->scheduled; ++j) {
        command c = m->commands[j];
        if (c.slot != i || (stop_only && c.kind != AM_STOP)) m->commands[n++] = c;
    }
    m->scheduled = n;
}

static am_result validate_cue(const am_mixer *m, am_cue c)
{
    if (!m || !c.pcm || !c.frames || c.bus >= m->buses || c.loop > 1 ||
        !isfinite(c.gain) || c.gain < 0 || !isfinite(c.gain * m->gains[c.bus]) ||
        !isfinite(c.pan) || fabsf(c.pan) > 1 || (m->channels == 1 && c.pan != 0) ||
        c.frames > SIZE_MAX / sizeof(float) / m->channels ||
        c.start == AM_FOREVER || (!c.loop && c.frames >= AM_FOREVER - c.start)) return AM_INVALID;
    return c.start < m->frame ? AM_LATE : AM_OK;
}

am_result am_play(am_mixer *m, am_cue c, am_voice *voice)
{
    if (!voice) return AM_INVALID;
    am_result result = validate_cue(m, c);
    if (result != AM_OK) return result;
    for (uint32_t i = 0; i < m->count; ++i) {
        slot *s = m->slots + i;
        if (s->status != FREE || s->generation == UINT32_MAX) continue;
        s->status = QUEUED;
        s->cue = c;
        s->generated = 0;
        s->sound.processingCacheCap = s->cache_capacity;
        s->stop = AM_FOREVER;
        s->end = c.loop ? AM_FOREVER : c.start + c.frames;
        m->order[m->used++] = i;
        schedule(m, i, c.start, AM_START);
        *voice = (am_voice){i, ++s->generation};
        return AM_OK;
    }
    return AM_CAPACITY;
}

am_result am_play_generated(am_mixer *m, am_cue c, am_voice *voice)
{
    if (c.loop) return AM_INVALID;
    am_result result = am_play(m, c, voice);
    if (result == AM_OK) m->slots[voice->slot].generated = 1;
    return result;
}

/* 1枠に開始と終了の最大2件。終了を取り出すまで枠を再利用しない。 */
static void emit(am_mixer *m, uint32_t i, am_kind kind)
{
    uint32_t at = (m->head + m->pending++) % (2 * m->count);
    m->events[at] = (am_event){{i, m->slots[i].generation}, m->frame, kind};
}

static void finish(am_mixer *m, uint32_t i, am_kind kind)
{
    slot *s = m->slots + i;
    ma_sound_stop(&s->sound);
    /* 0.11.26 の ma_sound は停止・シーク・素材交換後も前の読み置きを保持する。
       単独のミキサースレッドで停止した直後に限り、未消費の PCM を破棄する。 */
    s->sound.processingCacheFramesRemaining = 0;
    ma_audio_buffer_ref_set_data(&s->buffer, silence, 1);
    if (s->status == QUEUED || s->stop != AM_FOREVER) remove_commands(m, i, 0);
    s->status = FINISHED;
    emit(m, i, kind);
}

int am_poll(am_mixer *m, am_event *event)
{
    if (!m || !event || !m->pending) return 0;
    *event = m->events[m->head];
    m->head = (m->head + 1) % (2 * m->count);
    --m->pending;
    if (event->kind != AM_START) {
        uint32_t i = event->voice.slot;
        m->slots[i].status = FREE;
        uint32_t n = 0;
        for (uint32_t j = 0; j < m->used; ++j)
            if (m->order[j] != i) m->order[n++] = m->order[j];
        m->used = n;
    }
    return 1;
}

am_result am_stop(am_mixer *m, am_voice voice, uint64_t frame)
{
    if (!m || voice.slot >= m->count || frame == AM_FOREVER) return AM_INVALID;
    slot *s = m->slots + voice.slot;
    if (s->generation != voice.generation || s->status == FREE || s->status == FINISHED)
        return AM_STALE;
    if (frame < m->frame) return AM_LATE;
    if (frame == m->frame) finish(m, voice.slot, s->status == QUEUED ? AM_CANCEL : AM_STOP);
    else if (frame < s->stop && frame < s->end) {
        if (s->stop != AM_FOREVER) remove_commands(m, voice.slot, 1);
        s->stop = frame;
        schedule(m, voice.slot, frame, AM_STOP);
    }
    return AM_OK;
}

am_result am_change_loops(am_mixer *m, const am_exit *exits, uint32_t leaving,
                          const am_cue *cues, am_voice *out, uint32_t entering)
{
    if (!m || (leaving && !exits) || (entering && (!cues || !out))) return AM_INVALID;
    if (leaving > m->count || entering > m->count) return AM_CAPACITY;
    for (uint32_t i = 0; i < leaving; ++i) {
        am_voice v = exits[i].voice;
        if (v.slot >= m->count || exits[i].fade >= AM_FOREVER - m->frame) return AM_INVALID;
        const slot *s = m->slots + v.slot;
        if (s->generation != v.generation || (s->status != PLAYING && s->status != QUEUED) ||
            !s->cue.loop || s->cue.fade || s->stop != AM_FOREVER) return AM_STALE;
        for (uint32_t j = 0; j < i; ++j)
            if (exits[j].voice.slot == v.slot) return AM_INVALID;
    }
    for (uint32_t i = 0; i < entering; ++i) {
        if (!cues[i].loop || cues[i].fade || cues[i].start != m->frame) return AM_INVALID;
        am_result result = validate_cue(m, cues[i]);
        if (result != AM_OK) return result;
    }
    /* 退出しても終端通知を回収するまで枠は使用中。再利用できる枠だけ数える。 */
    uint32_t available = 0;
    for (uint32_t i = 0; i < m->count; ++i)
        if (m->slots[i].status == FREE && m->slots[i].generation != UINT32_MAX) ++available;
    if (entering > available) return AM_CAPACITY;
    for (uint32_t i = 0; i < leaving; ++i) {
        am_voice v = exits[i].voice;
        slot *s = m->slots + v.slot;
        uint64_t fade = s->status == PLAYING ? exits[i].fade : 0;
        if (fade) ma_sound_set_fade_in_pcm_frames(&s->sound, 1, 0, fade);
        am_stop(m, v, m->frame + fade);
    }
    for (uint32_t i = 0; i < entering; ++i) am_play(m, cues[i], out + i);
    return AM_OK;
}

void am_stop_all(am_mixer *m)
{
    if (!m) return;
    for (uint32_t j = 0; j < m->used; ++j) {
        uint32_t i = m->order[j];
        state st = m->slots[i].status;
        if (st == QUEUED || st == PLAYING) finish(m, i, st == QUEUED ? AM_CANCEL : AM_STOP);
    }
}

static float scale_at(const duck *d, uint64_t frame)
{
    if (frame >= d->end) return 1;
    if (frame < d->low)
        return d->from + (d->scale - d->from) * ((double)(frame - d->start) / (d->low - d->start));
    if (frame < d->rise) return d->scale;
    return d->scale + (1 - d->scale) * ((double)(frame - d->rise) / (d->end - d->rise));
}

am_result am_duck(am_mixer *m, uint32_t bus, float scale, uint32_t attack,
                  uint32_t hold, uint32_t release)
{
    uint64_t length = (uint64_t)attack + hold + release;
    if (!m || bus >= m->buses || !isfinite(scale) || scale < 0 || scale > 1 ||
        !length || length >= AM_FOREVER - m->frame) return AM_INVALID;
    duck *d = m->ducks + bus;
    float current = scale_at(d, m->frame);
    if (!d->end) ++m->envelopes;
    /* 同じ深さを再指定したときは下降を引き延ばさず、保持期間を延長する。 */
    uint64_t low = m->frame + attack;
    if (d->scale == scale && m->frame < d->rise && d->low < low)
        low = d->low > m->frame ? d->low : m->frame;
    *d = (duck){m->frame, low, low + hold, low + hold + release, current, scale, d->last};
    return AM_OK;
}

static void apply_gain(am_mixer *m, uint32_t bus, float gain)
{
    for (uint32_t j = 0; j < m->used; ++j) {
        slot *s = m->slots + m->order[j];
        if (s->status == PLAYING && s->cue.bus == bus)
            ma_sound_set_volume(&s->sound, gain * s->cue.gain);
    }
}

am_result am_bus_gain(am_mixer *m, uint32_t bus, float gain)
{
    if (!m || bus >= m->buses || !isfinite(gain) || gain < 0) return AM_INVALID;
    for (uint32_t j = 0; j < m->used; ++j) {
        slot *s = m->slots + m->order[j];
        if (s->cue.bus == bus && !isfinite(s->cue.gain * gain)) return AM_INVALID;
    }
    m->gains[bus] = gain;
    apply_gain(m, bus, gain * m->ducks[bus].last);
    return AM_OK;
}

uint64_t am_position(const am_mixer *m)
{
    return m ? m->frame : 0;
}

static am_result start(am_mixer *m, uint32_t i)
{
    slot *s = m->slots + i;
    am_cue c = s->cue;
    ma_audio_buffer_ref_set_data(&s->buffer, c.pcm, c.frames);
    ma_sound_set_looping(&s->sound, c.loop);
    ma_sound_set_volume(&s->sound, c.gain * m->gains[c.bus] * m->ducks[c.bus].last);
    ma_sound_set_pan(&s->sound, c.pan);
    ma_sound_set_fade_in_pcm_frames(&s->sound, 1, c.fade ? 0 : 1, c.fade);
    if (ma_sound_start(&s->sound) != MA_SUCCESS) return AM_ENGINE;
    s->status = PLAYING;
    emit(m, i, AM_START);
    return AM_OK;
}

/* 右端では直前の標本で尽きた素材だけを終了する。予約操作の時刻は半開区間。 */
am_result am_render(am_mixer *m, float *output, uint32_t frames)
{
    if (!m || (!output && frames) || frames >= AM_FOREVER - m->frame ||
        frames > SIZE_MAX / sizeof(float) / m->channels) return AM_INVALID;
    uint64_t end = m->frame + frames;
    for (;;) {
        for (uint32_t j = 0; j < m->used; ++j) {
            uint32_t i = m->order[j];
            slot *s = m->slots + i;
            if (s->status == PLAYING && s->end == m->frame) finish(m, i, AM_END);
        }
        if (m->frame == end) return AM_OK;
        while (m->scheduled && m->commands[m->scheduled - 1].frame == m->frame) {
            command c = m->commands[--m->scheduled];
            if (c.kind == AM_START) {
                if (start(m, c.slot) != AM_OK) return AM_ENGINE;
            } else {
                slot *s = m->slots + c.slot;
                s->stop = AM_FOREVER;
                finish(m, c.slot, s->status == QUEUED ? AM_CANCEL : AM_STOP);
            }
        }
        uint64_t next = end;
        for (uint32_t bus = 0; m->envelopes && bus < m->buses; ++bus) {
            duck *d = m->ducks + bus;
            if (!d->end) continue;
            float scale = scale_at(d, m->frame);
            if (d->last != scale) apply_gain(m, bus, m->gains[bus] * scale);
            d->last = scale;
            if (m->frame >= d->end) {
                d->end = 0;
                --m->envelopes;
            } else if (m->frame >= d->low && m->frame < d->rise) {
                if (d->rise < next) next = d->rise;
            } else next = m->frame + 1;
        }
        if (m->scheduled && m->commands[m->scheduled - 1].frame < next)
            next = m->commands[m->scheduled - 1].frame;
        for (uint32_t j = 0; j < m->used; ++j) {
            slot *s = m->slots + m->order[j];
            if (s->status == PLAYING && s->end < next) next = s->end;
        }
        /* 0.11.26 は要求より先まで加工用キャッシュへ読み込む。生成音だけは
           今回書き終えた区間内で読み切れる量に抑えて次回の操作を反映する。 */
        for (uint32_t j = 0; j < m->used; ++j) {
            slot *s = m->slots + m->order[j];
            if (s->status == PLAYING && s->generated && next - m->frame > s->cache_capacity)
                next = m->frame + s->cache_capacity;
        }
        ma_uint64 read = 0, count = next - m->frame;
        for (uint32_t j = 0; j < m->used; ++j) {
            slot *s = m->slots + m->order[j];
            if (s->status == PLAYING && s->generated)
                s->sound.processingCacheCap = (ma_uint32)count;
        }
        if (ma_engine_read_pcm_frames(&m->engine, output, count, &read) != MA_SUCCESS ||
            read != count) return AM_ENGINE;
        output += count * m->channels;
        m->frame = next;
    }
}

am_result am_render_wav(am_mixer *m, uint32_t frames, float *scratch, size_t capacity,
                        uint8_t *dst, size_t bytes, uint64_t *clipped)
{
    if (!m || !dst || !clipped || (!scratch && frames)) return AM_INVALID;
    am_format format = {m->rate, m->channels, frames};
    size_t size;
    am_result r = am_wav_size(format, &size);
    if (r != AM_OK) return r;
    if (bytes < size || capacity / m->channels < frames) return AM_CAPACITY;
    r = am_render(m, scratch, frames);
    return r == AM_OK ? am_wav_write(format, scratch, dst, bytes, clipped) : r;
}
