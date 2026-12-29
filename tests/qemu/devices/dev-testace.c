/*
 * intel-hda-ace: QEMU's HD Audio controller with a simulated audio DSP of the
 * newer kind (ACE 1, as in Meteor Lake), for the tests of FreeTNU's microphone
 * driver.
 *
 * Included after dev-testsof.c, whose controller it is. The DSP's registers are
 * elsewhere, it has a power switch for all of it, one for the part with the
 * doorbells and one for its core (whose lamps flicker as the real ones do), and
 * its firmware speaks version 4 of the IPC. The image is taken apart as far as
 * needed to know which number its copiers have. Microphones: 440 Hz, 880 Hz
 * (1320 Hz, 1760 Hz), quiet and with a DC offset.
 *
 * What the driver does wrong is reported on standard error as "sof: ERROR".
 * fail=N makes the first N boots fail, crash=N kills the firmware at its Nth
 * message (once), chip=0x7728 is an Arrow Lake.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#define TYPE_HDA_ACE "intel-hda-ace"
#define BUSY31 0x80000000u
typedef struct { uint32_t reg; bool lit; int64_t at; } AceLamp;
typedef struct { bool there, bound; int state; bool copier; uint32_t node, in[6], out[6]; } AcePipe;
typedef struct HdaAce {
    HdaDsp dsp;
    AceLamp all, part, core;
    uint32_t iddy, tddy, owner, chip, copier, queue[8][2]; int queued;
    AcePipe pipe[4]; uint8_t box[0x1000];
    uint32_t rom, error; int channels;
} HdaAce;
DECLARE_INSTANCE_CHECKER(HdaAce, HDAACE, TYPE_HDA_ACE)

/* A lamp shows the new state at once, then the old one, then the new one */
static bool ace_lit(AceLamp *l)
{
    int64_t t = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) - l->at;
    return t > 50000 && t < 600000 ? !l->lit : l->lit;
}
static void ace_switch(AceLamp *l, bool on) { if (l->lit != on) { l->lit = on; l->at = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL); } }

static void ace_next(HdaAce *a)
{
    HdaDsp *s = &a->dsp;
    if ((s->tdr & BUSY31) || (s->tda & BUSY31) || !a->queued) return;
    s->tdr = a->queue[0][0] | BUSY31; a->tddy = a->queue[0][1]; s->tda |= BUSY31;
    memmove(a->queue, a->queue + 1, sizeof a->queue[0] * --a->queued);
}
static void ace_say(HdaAce *a, uint32_t head, uint32_t more)
{
    if (a->queued == 8) { DERR("the DSP's messages are never taken"); return; }
    a->queue[a->queued][0] = head; a->queue[a->queued++][1] = more; ace_next(a);
}

static void ace_stop(HdaAce *a)
{
    HdaDsp *s = &a->dsp;
    s->state = OFF; s->msgs = 0; s->active = false; s->tdr = s->tda = s->ida = 0; a->queued = 0; a->rom = 0; memset(a->pipe, 0, sizeof a->pipe);
    timer_del(s->rom); timer_del(s->tick);
}

static void ace_rom(void *op)
{
    HdaAce *a = op; HdaDsp *s = op;
    if (s->state == ROM_WAIT) { s->state = ROM_READY; a->rom = 1; timer_mod(s->rom, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 2); return; }
    if (s->state != ROM_READY) return;
    GByteArray *image = dsp_take(s);
    if (!image) { timer_mod(s->rom, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 2); return; }
    int dummy = 0; for (int i = 0; i < 4; i++) dummy += (s->hda.st[i].ctl >> 1) & 1;
    if (!dummy) DERR("no input stream runs while the firmware loads");
    static const uint8_t uuid[16] = { 0x83, 0x0c, 0xa0, 0x9b, 0x12, 0xca, 0x83, 0x4a, 0x94, 0x3c, 0x1f, 0xa2, 0xe8, 0x2f, 0x9d, 0xda };
    const uint8_t *m = image->data; a->copier = ~0u;
    if (image->len > 0x4000 && !memcmp(m, "$CPD", 4) && !memcmp(m + 0x2000, "$AM1", 4))
        for (uint32_t i = 0; i < ldl_le_p(m + 0x2024) && 0x2034 + i * 116 + 116 <= image->len; i++) if (!memcmp(m + 0x2034 + i * 116 + 12, uuid, 16)) a->copier = i;
    g_byte_array_free(image, true);
    if (a->copier == ~0u) { DERR("not a firmware image of this DSP"); a->rom = 0x8000002b; a->error = 43; return; }
    if (s->boots++ < s->fail) { DLOG("boot %d fails on purpose", s->boots); a->error = 44; return; }
    a->rom = 5; s->state = RUNNING; DLOG("firmware running, copiers are module %u", a->copier);
    ace_say(a, 0x1b080000, 0);
}

static void ace_tick(void *op)
{
    HdaAce *a = op; HdaDsp *s = op; IntelHDAState *d = &s->hda; IntelHDAStream *st = &d->st[s->stream];
    if (!s->active) return;
    for (int f = 0; f < 48 && (st->ctl & 2) && st->bpl; f++) {
        int32_t v[4];
        for (int c = 0; c < a->channels; c++) v[c] = cpu_to_le32((int32_t)((0.02 / (c + 1) * sin(2 * M_PI * 440 * (c + 1) * s->t) + (c & 1 ? -0.03 : 0.05)) * 2147483647.0) & ~0xff);
        s->t += 1.0 / 48000;
        pci_dma_write(&d->pci, st->bpl[st->be].addr + st->bp, v, 4 * a->channels);
        st->bp += 4 * a->channels; st->lpib += 4 * a->channels;
        if (st->bp >= st->bpl[st->be].len) { st->bp = 0; if (++st->be >= st->bentries) { st->be = 0; st->lpib = 0; } }
    }
    s->dpos[s->stream] = st->lpib;
    s->next += 1000000; timer_mod_ns(s->tick, s->next);
}

/* 48 kHz, interleaved; the bytes of a millisecond, 0 if it is none we know */
static uint32_t ace_format(const uint32_t *f)
{
    uint32_t n = f[5] & 0xff, valid = (f[5] >> 8) & 0xff, kind = f[5] >> 16;
    if (f[0] != 48000 || f[4] || (n != 2 && n != 4)) return 0;
    if (f[2] != (n == 2 ? 0xffffff10 : 0xffff3210) || f[3] != (n == 2 ? 1 : 4)) return 0;
    if (!((f[1] == 32 && valid == 32 && kind == 1) || (f[1] == 32 && valid == 24 && kind == 0) || (f[1] == 16 && valid == 16 && kind == 1))) return 0;
    return 48 * n * f[1] / 8;
}

/* the answer: 0, or the number of an error */
#undef BAD
#define BAD(...) do { DERR(__VA_ARGS__); return 9; } while (0)
static int ace_state(HdaAce *a, uint32_t id, uint32_t state)
{
    HdaDsp *s = &a->dsp; AcePipe *p = &a->pipe[id];
    if (id > 3 || !p->there) BAD("no pipeline %u", id);
    if (!p->copier || !p->bound) BAD("pipeline %u is not complete", id);
    bool host = p->node >> 8 == 1; int other = 0;
    for (int i = 0; i < 4; i++) if (i != id && a->pipe[i].there) other = a->pipe[i].state;
    bool dma = s->hda.st[s->stream].ctl & 2;
    switch (state) {
    case 3:
        if (p->state == 4) { if (host && other == 4) BAD("the host's pipeline stops before the microphones'"); s->active = false; timer_del(s->tick); }
        else { if (!host && other != 3) BAD("the microphones' pipeline is made ready before the host's"); if (dma) BAD("the host's DMA runs before the DSP is ready"); }
        break;
    case 4:
        if (p->state != 3) BAD("pipeline %u runs from state %d", id, p->state);
        if (!host && other != 4) BAD("the microphones run before the host's pipeline");
        if (!host) { s->active = true; s->next = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + 1000000; timer_mod_ns(s->tick, s->next); DLOG("microphones on, %d channels", a->channels); }
        break;
    case 2:
        if (p->state == 4) BAD("pipeline %u is reset while it runs", id);
        if (dma) BAD("reset while the host's DMA runs");
        if (host) DLOG("microphones off");
        break;
    default: BAD("state %u", state);
    }
    p->state = state; return 0;
}

static int ace_message(HdaAce *a, uint32_t head, uint32_t more)
{
    HdaDsp *s = &a->dsp; uint32_t type = (head >> 24) & 31, id = (head >> 16) & 0xff, module = head & 0xffff;
    const uint8_t *m = a->box;
    if (head & (1u << 29)) BAD("an answer to nothing (%08x)", head);
    if (!(head & (1u << 30))) switch (type) {
    case 17: if (id > 3 || a->pipe[id].there) BAD("pipeline %u exists, or is one too many", id); if (!(head & 0x7ff) || more) BAD("pipeline of %u pages, %x", head & 0x7ff, more); memset(&a->pipe[id], 0, sizeof(AcePipe)); a->pipe[id].there = true; return 0;
    case 18: if (id > 3 || !a->pipe[id].there) BAD("no pipeline %u", id); if (a->pipe[id].state > 2 || a->pipe[id].bound) BAD("pipeline %u goes in state %d, connected %d", id, a->pipe[id].state, a->pipe[id].bound); a->pipe[id].there = false; return 0;
    case 19: {
        if (more != 1) return ace_state(a, id, head & 0xffff);
        if (id || W(0) < 1 || W(0) > 4) BAD("state of %u pipelines (%08x)", W(0), head);
        for (uint32_t i = 0; i < W(0); i++) { int r = ace_state(a, W(4 + 4 * i), head & 0xffff); if (r) return r; }
        return 0; }
    default: BAD("unknown message %08x", head);
    }
    if (module != a->copier) BAD("module %u is no copier (that is %u)", module, a->copier);
    if (type == 5 || type == 6) {
        uint32_t to = (more >> 16) & 0xff; bool on = type == 5;
        if ((more & 0xffff) != a->copier || more >> 24) BAD("connection to %08x", more);
        if (id > 3 || to > 3 || !a->pipe[id].copier || !a->pipe[to].copier) BAD("connection %u -> %u", id, to);
        if (a->pipe[id].bound == on || a->pipe[to].bound == on) BAD("connected %d already", on);
        if (!on && (a->pipe[id].state > 2 || a->pipe[to].state > 2)) BAD("disconnected while in use");
        if (a->pipe[id].node >> 8 != 11 || a->pipe[to].node >> 8 != 1) BAD("connection from node %x to %x", a->pipe[id].node, a->pipe[to].node);
        if (memcmp(a->pipe[id].out, a->pipe[to].in, 24)) BAD("the two ends of a connection have different formats");
        a->pipe[id].bound = a->pipe[to].bound = on; return 0;
    }
    if (type) BAD("unknown message %08x to a module", head);
    uint32_t words = more & 0xffff, in = (more >> 16) & 0xff, extra = W(76), node = W(68);
    if (more >> 24) BAD("core or domain in %08x", more);
    if (in > 3 || !a->pipe[in].there || a->pipe[in].copier) BAD("copier for pipeline %u", in);
    if (id != in) BAD("copier %u in pipeline %u", id, in); /* (the numbers this test keeps track of) */
    if (words != 20 + extra || words > 1024) BAD("%u words, of which %u are for the hardware", words, extra);
    AcePipe *p = &a->pipe[in];
    for (int i = 0; i < 6; i++) { p->in[i] = W(16 + 4 * i); p->out[i] = W(40 + 4 * i); }
    uint32_t bi = ace_format(p->in), bo = ace_format(p->out);
    if (!bi || !bo) BAD("formats %x/%x/%x -> %x/%x/%x", p->in[0], p->in[1], p->in[5], p->out[0], p->out[1], p->out[5]);
    if (!W(0) || W(0) > 100000 || W(4) != bi || W(8) != bo || W(12) != 1) BAD("copier: %u cycles, %u bytes in, %u out, %u pages", W(0), W(4), W(8), W(12));
    if (W(64)) BAD("features %x", W(64));
    if (W(72) != 4 * bo) BAD("a buffer of %u bytes", W(72));
    p->node = node;
    if (node >> 8 == 11) {
        if (node & 0xff) BAD("microphones %u (the others have 16 kHz)", node & 0xff);
        /* (nhlt.py writes the format into what the hardware is to be set up with) */
        for (uint32_t i = 0; i < extra; i++) if (W(80 + 4 * i) != (0xb1000000 | (p->in[5] & 0xff) << 20 | ((p->in[5] >> 8) & 0xff) << 12 | i)) BAD("setup of the microphones: word %u is %08x", i, W(80 + 4 * i));
        if (extra != 200) BAD("setup of the microphones: %u words", extra);
        DLOG("microphones: %u channels, %u of %u bits, %u cycles", p->in[5] & 0xff, (p->in[5] >> 8) & 0xff, p->in[1], W(0));
    } else if (node >> 8 == 1) {
        int n = node & 0xff; IntelHDAStream *st = &s->hda.st[n & 3]; a->channels = p->out[5] & 0xff;
        if (extra) BAD("the host's copier has %u words for the hardware", extra);
        if (n > 3 || ((st->ctl >> 20) & 15) != n + 1) BAD("input %d has tag %u", n, (st->ctl >> 20) & 15);
        if (!(s->ppctl & (1u << n))) BAD("input %d is not decoupled", n);
        if (!st->cbl || st->fmt != (0x40 | (a->channels - 1))) BAD("input of %u bytes, format %x", st->cbl, st->fmt);
        if (p->out[1] != 32) BAD("the host gets %u bits", p->out[1]);
        s->stream = n; s->dpos[n] = 0;
    } else BAD("copier at node %x", node);
    p->copier = true; return 0;
}

static uint64_t ace_read(void *op, hwaddr at, unsigned size)
{
    HdaAce *a = op; HdaDsp *s = op; uint32_t v = 0;
    if ((at & ~3) == 0x1000) { v = a->all.reg | (uint32_t)ace_lit(&a->all) << 24; goto out; }
    if (!a->all.lit) { DERR("read of %x while the DSP is off", (unsigned)at); return ~0u; }
    if (at >= 0x180000 && at < 0x189000) { if (at >= 0x188000) memcpy(&v, a->box + at - 0x188000, size); return v; }
    if (at >= 0x73000 && at < 0x74000 && !a->part.lit) { DERR("read of %x before that part has power", (unsigned)at); return ~0u; }
    switch (at & ~3) {
    case 0x1d18: v = a->part.reg; break; case 0x1d1c: v = ace_lit(&a->part); break;
    case 0x178d04: v = a->core.reg | (uint32_t)ace_lit(&a->core) << 8; break;
    case 0x73200: v = s->tdr; break; case 0x73204: v = s->tda; break; case 0x73210: v = s->idr; break; case 0x73214: v = s->ida; break; case 0x73228: v = s->cctl; break;
    case 0x73300: v = a->tddy; break; case 0x73380: v = a->iddy; break;
    case 0x163200: v = a->rom; break; case 0x163204: v = a->error; break;
    default: DERR("read of register %x", (unsigned)at);
    }
out:
    return v >> (8 * (at & 3));
}

static void ace_write(void *op, hwaddr at, uint64_t val, unsigned size)
{
    HdaAce *a = op; HdaDsp *s = op; uint32_t v = val;
    if (size != 4) { DERR("%u byte write to %x", size, (unsigned)at); return; }
    if (at == 0x1000) {
        bool on = v >> 16 & 1; if (!on && a->core.lit) DERR("the DSP goes off before its core");
        a->all.reg = v & 0x10000; ace_switch(&a->all, on); if (!on) { ace_stop(a); a->part = a->core = (AceLamp){}; } return;
    }
    if (!a->all.lit) { DERR("write to %x while the DSP is off", (unsigned)at); return; }
    if (at >= 0x73000 && at < 0x74000 && !a->part.lit) { DERR("write to %x before that part has power", (unsigned)at); return; }
    if (at >= 0x188000 && at < 0x189000) { stl_le_p(a->box + at - 0x188000, v); return; }
    switch (at) {
    case 0x1d18: a->part.reg = v & 1; ace_switch(&a->part, v & 1); break;
    case 0x178d04: {
        bool was = a->core.lit, on = v & 1; a->core.reg = v & 0x3000001; ace_switch(&a->core, on);
        if (was && !on) ace_stop(a);
        if (!was && on) {
            if (!a->part.lit) DERR("the core starts before the part with the doorbells has power");
            if ((v >> 24 & 3) != 2) DERR("the core does not belong to the host (%08x)", v);
            if (!(s->idr & BUSY31) || (s->idr & 0x01004000) != 0x01004000) { DERR("the core starts without a ROM command (%08x)", s->idr); return; }
            s->tag = ((s->idr >> 9) & 31) + 1; s->idr &= ~BUSY31; s->ida |= BUSY31; s->state = ROM_WAIT; a->rom = a->error = 0;
            timer_mod(s->rom, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 3);
        }
        break; }
    case 0x73200: if (v & BUSY31) s->tdr &= ~BUSY31; break;
    case 0x73204: if (!(v & BUSY31) && (s->tda & BUSY31)) { if (s->tdr & BUSY31) DERR("done with a message that is not taken"); s->tda &= ~BUSY31; ace_next(a); } break;
    case 0x73380: a->iddy = v; break;
    case 0x73210:
        s->idr = v; if (s->state != RUNNING || !(v & BUSY31)) break;
        if (s->ida & BUSY31) DERR("a message before the last one was taken");
        if (s->tdr & BUSY31) DERR("a message of the DSP was never taken");
        s->msgs++; s->idr &= ~BUSY31; s->ida |= BUSY31;
        if (s->crash && s->msgs == s->crash) { s->crash = 0; DLOG("firmware crashes on purpose"); s->state = DEAD; s->active = false; timer_del(s->tick); ace_say(a, 0x1b0a0000, 0); break; }
        int r = ace_message(a, v & ~BUSY31, a->iddy);
        /* (now and then it has something else to say first) */
        if (s->msgs % 3 == 0) ace_say(a, 0x1b060000, 0);
        ace_say(a, (v & 0x5f000000) | 1u << 29 | r, 0); break;
    case 0x73214: if (v & BUSY31) s->ida &= ~BUSY31; break;
    case 0x73228: s->cctl = v; break;
    default: DERR("write %08x to register %x", v, (unsigned)at);
    }
}
static const MemoryRegionOps ace_ops = { .read = ace_read, .write = ace_write, .endianness = DEVICE_LITTLE_ENDIAN, .impl = { .min_access_size = 1, .max_access_size = 4 } };

static void ace_realize(PCIDevice *pci, Error **errp)
{
    dsp_realize_as(pci, errp, &ace_ops, 0x200000, ace_rom, ace_tick); if (*errp) return;
    pci_config_set_device_id(pci->config, HDAACE(pci)->chip); HDAACE(pci)->channels = 2;
}
static const Property ace_props[] = { DEFINE_PROP_UINT32("chip", HdaAce, chip, 0x7e28) };
static void ace_class_init(ObjectClass *klass, const void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass); PCIDeviceClass *k = PCI_DEVICE_CLASS(klass);
    k->realize = ace_realize; k->device_id = 0x7e28;
    dc->desc = "HD Audio with a simulated DSP of the newer kind and digital microphones"; device_class_set_props(dc, ace_props);
}
static const TypeInfo ace_info = { .name = TYPE_HDA_ACE, .parent = TYPE_HDA_DSP, .instance_size = sizeof(HdaAce), .class_init = ace_class_init };
static void ace_register(void) { type_register_static(&ace_info); }
type_init(ace_register)
