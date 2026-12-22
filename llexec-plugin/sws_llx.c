/*
 * LLXPlugin_SwsBridge: lets SWS read the variables of a LogicLab PLC without a
 * protocol (plan docs/plans/2026-11-23-logiclab-memoria-diretta.md, phases 1 and 2).
 *
 * The plugin lives inside LLExec. It does not use the LLExec API: the
 * addresses come from PLC.sym.xml (DataRelocation="none", measured on the
 * PLX800 on 30-11-2026), and every read goes through process_vm_readv on the
 * own process, so an address that is not mapped gives EFAULT, never a SIGSEGV
 * inside the PLC runtime. Writes (phase 2) are off unless `write=1`.
 *
 * Rules learned on the fault bench (30-11-2026):
 *   - InitializePlugin always returns TRUE: FALSE stops LLExec with status 14;
 *   - nothing here may crash: a SIGSEGV restarts LLExec in a loop.
 *
 * Channel: one AF_UNIX SOCK_SEQPACKET socket in the abstract namespace
 * ("\0sws-llx-0"); SWS runs in a container with Network=host, so it sees the
 * same namespace. Only the uids in `uid=` (default 1000) and root may connect,
 * at most 4 clients at a time: a fifth is refused, the others keep reading.
 *
 * Parameters (the `params` attribute of the <plugin> line), `key=value;...`:
 *   sock=<name>     abstract socket name          (default sws-llx-0)
 *   uid=<n>         uid allowed besides root       (default 1000)
 *   sym=<path>      symbol table of the PLC        (default /data/logiclab/PLC.sym.xml)
 *   write=1         accept WRITE (phase 2, 01-12-2026; default 0: read only)
 *   data=<size>     <data size> of the LLExec configuration     (default 0x100000)
 *   dataret=<size>  <dataret size> of the LLExec configuration  (default 0x1000)
 *
 * Messages, little endian. Every message starts with a header of 8 bytes:
 *   u16 type, u16 reserved, u32 seq (the answer repeats the seq of the request).
 *   1 HELLO      client -> plugin   u32 protocol version
 *   2 WELCOME    plugin -> client   u32 protocol, u32 generation, u8 plc_state, u8 pad[3], u32 pid
 *   3 GET_SYM    client -> plugin   -
 *   4 SYM        plugin -> client   i32 errno (0 = ok), u64 size; the fd of the file in SCM_RIGHTS
 *   5 READ       client -> plugin   u32 count, then count x { u64 address, u32 length }
 *   6 DATA       plugin -> client   i32 status, u32 generation, u8 plc_state, u8 pad[3], u32 bad_index,
 *                                   then the bytes of every range one after the other
 *                                   (status 0 = ok; otherwise errno, bad_index = range that failed)
 *   7 EVENT      plugin -> client   u32 generation, u8 plc_state, u8 pad[3], u32 event (0 = heartbeat)
 *   8 WRITE      client -> plugin   u32 generation, u32 count, then count x { u64 address, u32 length,
 *                                   length bytes } one after the other
 *   9 WRITTEN    plugin -> client   i32 status, u32 generation, u8 plc_state, u8 pad[3], u32 bad_index
 *                                   (status: 0 ok; EPERM writes off; ESTALE other generation or PLC not
 *                                   running; EACCES a range outside DATA and RETAIN; ENOENT the areas are
 *                                   not known; EINVAL a malformed request; otherwise the errno of the write)
 *
 * Writes (phase 2): only with write=1, only while the PLC runs, only with the
 * generation the client read the symbols with, and only inside the areas DATA
 * and RETAIN, which the plugin reads from PLC.sym.xml at each generation:
 * DATA from $$STKPOINTER$$ to $$DATASIZE$$, RETAIN from $$STKPOINTER$$ + data
 * to $$RITDATASIZE$$ (measured on the PLX800 on 01-12-2026). Every range goes
 * through process_vm_writev on the own process. A stop, a download or a
 * restart changes the generation; the notification waits (at most 50 ms) for a
 * write in progress to end, so no write lands after the code changed.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <syslog.h>
#include <time.h>
#include <unistd.h>

/* The minimum of the LLExec plugin ABI (PluginsInterface.h, LLExecDefs.h). */
typedef uint8_t bool_t;
#define DIM_FNAME 32
typedef struct { int type; void *ptrFnz; char fnzName[DIM_FNAME]; } LLEXEC_FUNDEF;
_Static_assert(sizeof(LLEXEC_FUNDEF) == (sizeof(void *) == 8 ? 48 : 40), "LLEXEC_FUNDEF stride");
#define LLFUNCT_SHUTDOWN 4
#define LLFUNCT_RTNOTIFY 8
#define LLFUNCT_INIT_L0 100
#define LLNOTIFY_STARTPLC 1
#define LLNOTIFY_STOPPLC 2
#define LLNOTIFY_FAULT 4
#define LLNOTIFY_STARTRT 6
#define LLNOTIFY_STOPPEDRT 7
#define LLNOTIFY_STOPPINGRT 8
#define LLNOTIFY_PLC_ENDLOAD 10
#define LLNOTIFY_WARMRESTART 11
#define LLNOTIFY_HOTRESTART 12

#define PROTOCOL 1
#define MAX_MSG 65536
#define MAX_RANGES 1024
#define MAX_READ (MAX_MSG - 32)

enum { MSG_HELLO = 1, MSG_WELCOME, MSG_GET_SYM, MSG_SYM, MSG_READ, MSG_DATA, MSG_EVENT, MSG_WRITE, MSG_WRITTEN };
enum { PLC_UNKNOWN = 0, PLC_RUNNING = 1, PLC_STOPPED = 2, PLC_STOPPING = 3 };

static char g_sock[64] = "sws-llx-0";
static char g_sym[256] = "/data/logiclab/PLC.sym.xml";
static unsigned g_uid = 1000;
static int g_write = 0;
static uint64_t g_data_size = 0x100000, g_dataret_size = 0x1000;

static atomic_uint g_generation = 1;
static atomic_int g_plc_state = PLC_UNKNOWN;
static atomic_int g_stop = 0;
static atomic_int g_helper_done = 0;   /* the helper thread has returned */
static int g_wake[2] = {-1, -1};     /* the notify callback wakes the helper */
static atomic_int g_in_write = 0;    /* the helper is writing: a notification waits for it */
static pthread_t g_thread;
static atomic_int g_thread_started = 0;

static void logm(int prio, const char *fmt, ...) {
  char buf[256];
  va_list ap; va_start(ap, fmt); vsnprintf(buf, sizeof buf, fmt, ap); va_end(ap);
  syslog(prio, "sws-llx: %s", buf);
  /* The syslog of LLExec does not reach the journal on the PLX800 (measured on
     01-12-2026): a copy goes to a small file in /run, cut at 64 KiB. */
  int fd = open("/run/sws-llx/plugin.log", O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0644);
  if (fd < 0) return;
  struct stat st;
  if (fstat(fd, &st) == 0 && st.st_size > 65536) { if (ftruncate(fd, 0) < 0) { /* ignore */ } }
  struct timespec ts; clock_gettime(CLOCK_REALTIME, &ts);
  char line[320];
  int n = snprintf(line, sizeof line, "%lld.%03ld %d %s\n", (long long)ts.tv_sec, ts.tv_nsec / 1000000, prio, buf);
  if (n > 0) { ssize_t w = write(fd, line, (size_t)(n < (int)sizeof line ? n : (int)sizeof line - 1)); (void)w; }
  close(fd);
}

/* ── parameters ─────────────────────────────────────────────────────────── */

static void parse_params(const char *p) {
  if (!p) return;
  char tmp[512]; strncpy(tmp, p, sizeof tmp - 1); tmp[sizeof tmp - 1] = 0;
  char *save = NULL;
  for (char *kv = strtok_r(tmp, ";", &save); kv; kv = strtok_r(NULL, ";", &save)) {
    char *eq = strchr(kv, '=');
    if (!eq) continue;
    *eq = 0;
    const char *k = kv, *v = eq + 1;
    if (!strcmp(k, "sock")) { strncpy(g_sock, v, sizeof g_sock - 1); }
    else if (!strcmp(k, "sym")) { strncpy(g_sym, v, sizeof g_sym - 1); }
    else if (!strcmp(k, "uid")) { g_uid = (unsigned)strtoul(v, NULL, 10); }
    else if (!strcmp(k, "write")) { g_write = !strcmp(v, "1"); }
    else if (!strcmp(k, "data")) { g_data_size = strtoull(v, NULL, 0); }
    else if (!strcmp(k, "dataret")) { g_dataret_size = strtoull(v, NULL, 0); }
  }
}

/* ── messages ───────────────────────────────────────────────────────────── */

static void put16(uint8_t *b, uint16_t v) { b[0] = (uint8_t)v; b[1] = (uint8_t)(v >> 8); }
static void put32(uint8_t *b, uint32_t v) { for (int i = 0; i < 4; i++) b[i] = (uint8_t)(v >> (8 * i)); }
static void put64(uint8_t *b, uint64_t v) { for (int i = 0; i < 8; i++) b[i] = (uint8_t)(v >> (8 * i)); }
static uint16_t get16(const uint8_t *b) { return (uint16_t)(b[0] | b[1] << 8); }
static uint32_t get32(const uint8_t *b) { return (uint32_t)b[0] | (uint32_t)b[1] << 8 | (uint32_t)b[2] << 16 | (uint32_t)b[3] << 24; }
static uint64_t get64(const uint8_t *b) { return (uint64_t)get32(b) | (uint64_t)get32(b + 4) << 32; }

static void header(uint8_t *b, uint16_t type, uint32_t seq) { put16(b, type); put16(b + 2, 0); put32(b + 4, seq); }

static int send_all(int fd, const uint8_t *b, size_t n) {
  ssize_t r = send(fd, b, n, MSG_NOSIGNAL | MSG_DONTWAIT);
  return r == (ssize_t)n ? 0 : -1;
}

static int send_event(int fd, uint32_t event) {
  uint8_t b[20];
  header(b, MSG_EVENT, 0);
  put32(b + 8, atomic_load(&g_generation));
  b[12] = (uint8_t)atomic_load(&g_plc_state); b[13] = b[14] = b[15] = 0;
  put32(b + 16, event);
  return send_all(fd, b, sizeof b);
}

static int handle_hello(int fd, uint32_t seq) {
  uint8_t b[24];
  header(b, MSG_WELCOME, seq);
  put32(b + 8, PROTOCOL);
  put32(b + 12, atomic_load(&g_generation));
  b[16] = (uint8_t)atomic_load(&g_plc_state); b[17] = b[18] = b[19] = 0;
  put32(b + 20, (uint32_t)getpid());
  return send_all(fd, b, sizeof b);
}

static int handle_get_sym(int fd, uint32_t seq) {
  uint8_t b[20];
  header(b, MSG_SYM, seq);
  int sym = open(g_sym, O_RDONLY | O_CLOEXEC);
  struct stat st;
  int32_t err = 0; uint64_t size = 0;
  if (sym < 0) err = errno;
  else if (fstat(sym, &st) == 0) size = (uint64_t)st.st_size;
  put32(b + 8, (uint32_t)err); put64(b + 12, size);
  struct iovec iov = {b, sizeof b};
  union { char buf[CMSG_SPACE(sizeof(int))]; struct cmsghdr align; } u;
  struct msghdr m = {0};
  m.msg_iov = &iov; m.msg_iovlen = 1;
  if (sym >= 0) {
    m.msg_control = u.buf; m.msg_controllen = sizeof u.buf;
    struct cmsghdr *c = CMSG_FIRSTHDR(&m);
    c->cmsg_level = SOL_SOCKET; c->cmsg_type = SCM_RIGHTS; c->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(c), &sym, sizeof(int));
  }
  ssize_t r = sendmsg(fd, &m, MSG_NOSIGNAL | MSG_DONTWAIT);
  if (sym >= 0) close(sym);
  return r == (ssize_t)sizeof b ? 0 : -1;
}

static uint8_t g_out[MAX_MSG];

static int handle_read(int fd, uint32_t seq, const uint8_t *req, size_t n) {
  const size_t head = 24;
  header(g_out, MSG_DATA, seq);
  put32(g_out + 12, atomic_load(&g_generation));
  g_out[16] = (uint8_t)atomic_load(&g_plc_state); g_out[17] = g_out[18] = g_out[19] = 0;
  int32_t status = 0; uint32_t bad = 0; size_t used = head;
  if (n < 12) { status = EINVAL; goto done; }
  uint32_t count = get32(req + 8);
  if (count > MAX_RANGES || n < 12 + (size_t)count * 12) { status = EINVAL; goto done; }
  for (uint32_t i = 0; i < count; i++) {
    uint64_t addr = get64(req + 12 + i * 12);
    uint32_t len = get32(req + 12 + i * 12 + 8);
    if (len == 0 || used + len > MAX_MSG) { status = len ? E2BIG : EINVAL; bad = i; used = head; break; }
    struct iovec local = {g_out + used, len};
    struct iovec remote = {(void *)(uintptr_t)addr, len};
    /* The own process: a range that is not mapped gives EFAULT, not a crash. */
    ssize_t r = process_vm_readv(getpid(), &local, 1, &remote, 1, 0);
    if (r != (ssize_t)len) { status = r < 0 ? errno : EFAULT; bad = i; used = head; break; }
    used += len;
  }
done:
  put32(g_out + 8, (uint32_t)status);
  put32(g_out + 20, bad);
  return send_all(fd, g_out, used);
}

static double now_s(void);

/* ── writes (phase 2) ───────────────────────────────────────────────────── */

/* The writable areas of the code of generation `g_areas_gen`. */
static uint64_t g_area_lo[2], g_area_hi[2];
static unsigned g_areas_gen = 0;
static int g_areas_ok = 0;
static double g_last_refusal_log = 0;

/* The Addr of `<Var Name="NAME" ... Addr="0x..."` in the symbol file, or 0. */
static uint64_t sym_addr(const char *xml, const char *name) {
  char key[64];
  snprintf(key, sizeof key, "Name=\"%s\"", name);
  const char *p = strstr(xml, key);
  if (!p) return 0;
  const char *end = strchr(p, '>');
  const char *a = strstr(p, "Addr=\"");
  if (!a || (end && a > end)) return 0;
  return strtoull(a + 6, NULL, 0);
}

/* Reads the areas DATA and RETAIN from PLC.sym.xml (in the helper thread). */
static void load_areas(unsigned gen) {
  g_areas_ok = 0;
  g_areas_gen = gen;
  int fd = open(g_sym, O_RDONLY | O_CLOEXEC);
  if (fd < 0) return;
  struct stat st;
  if (fstat(fd, &st) < 0 || st.st_size <= 0 || st.st_size > 64 * 1024 * 1024) { close(fd); return; }
  char *xml = malloc((size_t)st.st_size + 1);
  if (!xml) { close(fd); return; }
  ssize_t got = 0, r;
  while (got < st.st_size && (r = read(fd, xml + got, (size_t)(st.st_size - got))) > 0) got += r;
  close(fd);
  xml[got] = 0;
  uint64_t base = sym_addr(xml, "$$STKPOINTER$$");
  uint64_t data_end = sym_addr(xml, "$$DATASIZE$$");
  uint64_t ret_end = sym_addr(xml, "$$RITDATASIZE$$");
  free(xml);
  if (!base || data_end <= base || data_end > base + g_data_size) {
    logm(LOG_WARNING, "write: the DATA area is not known (base %llx, end %llx)",
         (unsigned long long)base, (unsigned long long)data_end);
    return;
  }
  g_area_lo[0] = base; g_area_hi[0] = data_end;
  g_area_lo[1] = base + g_data_size;
  g_area_hi[1] = (ret_end > g_area_lo[1] && ret_end <= g_area_lo[1] + g_dataret_size) ? ret_end : g_area_lo[1];
  g_areas_ok = 1;
  logm(LOG_INFO, "write: DATA %llx-%llx, RETAIN %llx-%llx (generation %u)",
       (unsigned long long)g_area_lo[0], (unsigned long long)g_area_hi[0],
       (unsigned long long)g_area_lo[1], (unsigned long long)g_area_hi[1], gen);
}

static int in_areas(uint64_t addr, uint32_t len) {
  for (int k = 0; k < 2; k++)
    if (addr >= g_area_lo[k] && addr + len >= addr && addr + len <= g_area_hi[k]) return 1;
  return 0;
}

static int handle_write(int fd, uint32_t seq, const uint8_t *req, size_t n) {
  uint8_t b[24];
  header(b, MSG_WRITTEN, seq);
  int32_t status = 0; uint32_t bad = 0;
  unsigned gen = atomic_load(&g_generation);
  if (!g_write) { status = EPERM; goto done; }
  if (n < 16) { status = EINVAL; goto done; }
  uint32_t want = get32(req + 8), count = get32(req + 12);
  if (count == 0 || count > MAX_RANGES) { status = EINVAL; goto done; }
  if (want != gen || atomic_load(&g_plc_state) != PLC_RUNNING) { status = ESTALE; goto done; }
  if (g_areas_gen != gen) load_areas(gen);
  if (!g_areas_ok) { status = ENOENT; goto done; }
  /* Every range is checked before the first byte is written. */
  size_t off = 16;
  for (uint32_t i = 0; i < count; i++) {
    if (off + 12 > n) { status = EINVAL; bad = i; goto done; }
    uint64_t addr = get64(req + off); uint32_t len = get32(req + off + 8);
    if (len == 0 || off + 12 + len > n) { status = EINVAL; bad = i; goto done; }
    if (!in_areas(addr, len)) { status = EACCES; bad = i; goto done; }
    off += 12 + len;
  }
  /* The access section: a notification that changes the generation waits for
     it to end, and a generation changed meanwhile stops it before writing. */
  atomic_store(&g_in_write, 1);
  if (atomic_load(&g_generation) != gen || atomic_load(&g_plc_state) != PLC_RUNNING) {
    atomic_store(&g_in_write, 0);
    status = ESTALE; goto done;
  }
  off = 16;
  for (uint32_t i = 0; i < count; i++) {
    uint64_t addr = get64(req + off); uint32_t len = get32(req + off + 8);
    struct iovec local = {(void *)(req + off + 12), len};
    struct iovec remote = {(void *)(uintptr_t)addr, len};
    ssize_t r = process_vm_writev(getpid(), &local, 1, &remote, 1, 0);
    if (r != (ssize_t)len) { status = r < 0 ? errno : EFAULT; bad = i; break; }
    off += 12 + len;
  }
  atomic_store(&g_in_write, 0);
done:
  if (status != 0) {
    double t = now_s();
    if (t - g_last_refusal_log > 5) {
      g_last_refusal_log = t;
      logm(LOG_WARNING, "write refused: %s (range %u, generation %u)", strerror(status), bad, gen);
    }
  }
  put32(b + 8, (uint32_t)status);
  put32(b + 12, atomic_load(&g_generation));
  b[16] = (uint8_t)atomic_load(&g_plc_state); b[17] = b[18] = b[19] = 0;
  put32(b + 20, bad);
  return send_all(fd, b, sizeof b);
}

/* ── the helper thread ──────────────────────────────────────────────────── */

static int open_listener(void) {
  int s = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
  if (s < 0) return -1;
  struct sockaddr_un a = {0};
  a.sun_family = AF_UNIX;
  size_t len = strlen(g_sock);
  if (len > sizeof a.sun_path - 2) len = sizeof a.sun_path - 2;
  memcpy(a.sun_path + 1, g_sock, len);            /* abstract: sun_path[0] = 0 */
  socklen_t alen = (socklen_t)(offsetof(struct sockaddr_un, sun_path) + 1 + len);
  if (bind(s, (struct sockaddr *)&a, alen) < 0 || listen(s, 2) < 0) { close(s); return -1; }
  return s;
}

static int peer_allowed(int fd) {
  struct ucred cr; socklen_t l = sizeof cr;
  if (getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &cr, &l) < 0) return 0;
  return cr.uid == 0 || cr.uid == g_uid;
}

static double now_s(void) {
  struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t);
  return (double)t.tv_sec + (double)t.tv_nsec / 1e9;
}

static uint8_t g_in[MAX_MSG];

#define MAX_CLIENTS 4

static void *helper(void *arg) {
  (void)arg;
  prctl(PR_SET_NAME, "sws-llx");
  sigset_t all; sigfillset(&all); pthread_sigmask(SIG_BLOCK, &all, NULL);
  if (nice(10) < 0) { /* not important */ }
  int lst = -1;
  int cli[MAX_CLIENTS];
  for (int i = 0; i < MAX_CLIENTS; i++) cli[i] = -1;
  double next_try = 0, next_beat = 0;
  while (!atomic_load(&g_stop)) {
    if (lst < 0 && now_s() >= next_try) {
      lst = open_listener();
      if (lst < 0) { logm(LOG_WARNING, "cannot open @%s: %s", g_sock, strerror(errno)); next_try = now_s() + 5; }
      else logm(LOG_INFO, "listening on @%s", g_sock);
    }
    struct pollfd p[2 + MAX_CLIENTS]; int slot[2 + MAX_CLIENTS]; int np = 0;
    p[np].fd = g_wake[0]; p[np].events = POLLIN; slot[np++] = -1;
    if (lst >= 0) { p[np].fd = lst; p[np].events = POLLIN; slot[np++] = -2; }
    for (int i = 0; i < MAX_CLIENTS; i++)
      if (cli[i] >= 0) { p[np].fd = cli[i]; p[np].events = POLLIN; slot[np++] = i; }
    int r = poll(p, (nfds_t)np, 250);
    if (r < 0) {                                   /* never leave the loop for an error */
      if (errno != EINTR) { logm(LOG_WARNING, "poll: %s", strerror(errno)); usleep(100000); }
      continue;
    }
    double t = now_s();
    for (int k = 0; k < np && r > 0; k++) {
      if (!p[k].revents) continue;
      if (slot[k] == -1) {
        uint32_t ev;
        while (read(g_wake[0], &ev, sizeof ev) == (ssize_t)sizeof ev) {
          if (ev) logm(LOG_INFO, "notify %u (generation %u)", ev, (unsigned)atomic_load(&g_generation));
          for (int i = 0; i < MAX_CLIENTS; i++)
            if (cli[i] >= 0 && send_event(cli[i], ev) < 0) { close(cli[i]); cli[i] = -1; }
        }
      } else if (slot[k] == -2) {
        int c = accept4(lst, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
        if (c < 0) continue;
        if (!peer_allowed(c)) { close(c); logm(LOG_WARNING, "client refused (uid)"); continue; }
        int free_slot = -1;
        for (int i = 0; i < MAX_CLIENTS; i++) if (cli[i] < 0) { free_slot = i; break; }
        /* Full: the new client is refused; the ones that read keep reading. */
        if (free_slot < 0) { close(c); logm(LOG_WARNING, "client refused (%d clients already)", MAX_CLIENTS); continue; }
        cli[free_slot] = c;
      } else {
        int i = slot[k];
        ssize_t n = recv(cli[i], g_in, sizeof g_in, MSG_DONTWAIT);
        if (n <= 0) { if (n == 0 || (errno != EAGAIN && errno != EINTR)) { close(cli[i]); cli[i] = -1; } continue; }
        if (n < 8) continue;
        uint16_t type = get16(g_in); uint32_t seq = get32(g_in + 4);
        int rc = 0;
        if (type == MSG_HELLO) rc = handle_hello(cli[i], seq);
        else if (type == MSG_GET_SYM) rc = handle_get_sym(cli[i], seq);
        else if (type == MSG_READ) rc = handle_read(cli[i], seq, g_in, (size_t)n);
        else if (type == MSG_WRITE) rc = handle_write(cli[i], seq, g_in, (size_t)n);
        if (rc < 0) { close(cli[i]); cli[i] = -1; }
      }
    }
    if (t >= next_beat) {
      for (int i = 0; i < MAX_CLIENTS; i++)
        if (cli[i] >= 0 && send_event(cli[i], 0) < 0) { close(cli[i]); cli[i] = -1; }
      next_beat = t + 1.0;
    }
  }
  for (int i = 0; i < MAX_CLIENTS; i++) if (cli[i] >= 0) close(cli[i]);
  if (lst >= 0) close(lst);
  logm(LOG_INFO, "helper stopped");
  atomic_store(&g_helper_done, 1);
  return NULL;
}

/* ── LLExec callbacks ───────────────────────────────────────────────────── */

static void wake(uint32_t ev) {
  if (g_wake[1] >= 0) { ssize_t r = write(g_wake[1], &ev, sizeof ev); (void)r; }
}

/* Measured on 01-12-2026: after the download of a different project the
   socket was gone and LLExec kept running. INIT_L0 can come again in the same
   process, so it starts a new helper when the old one has stopped. */
static bool_t init_l0(void) {
  if (atomic_load(&g_thread_started)) {
    if (!atomic_load(&g_helper_done)) return 1;   /* the helper runs: nothing to do */
    pthread_join(g_thread, NULL);
    atomic_store(&g_thread_started, 0);
  }
  for (int i = 0; i < 2; i++) if (g_wake[i] >= 0) { close(g_wake[i]); g_wake[i] = -1; }
  atomic_store(&g_stop, 0);
  atomic_store(&g_helper_done, 0);
  if (pipe2(g_wake, O_CLOEXEC | O_NONBLOCK) < 0) { logm(LOG_ERR, "pipe: %s", strerror(errno)); return 1; }
  logm(LOG_INFO, "INIT_L0: starting the helper");
  pthread_attr_t a; pthread_attr_init(&a);
  pthread_attr_setinheritsched(&a, PTHREAD_EXPLICIT_SCHED);
  pthread_attr_setschedpolicy(&a, SCHED_OTHER);
  struct sched_param sp = {0}; pthread_attr_setschedparam(&a, &sp);
  if (pthread_create(&g_thread, &a, helper, NULL) == 0) atomic_store(&g_thread_started, 1);
  else logm(LOG_ERR, "cannot start the helper thread");
  pthread_attr_destroy(&a);
  return 1;                                        /* never stop LLExec */
}

/* Waits (at most 50 ms) for a write in progress to end: called after the
   generation changed, in the thread of LLExec, only at a stop, a download or
   a restart. The helper checks the generation after it marks the write, so
   one of the two always sees the other. */
static void wait_write(void) {
  for (int i = 0; i < 50 && atomic_load(&g_in_write); i++) {
    struct timespec ms = {0, 1000000};
    nanosleep(&ms, NULL);
  }
}

static void notify(uint16_t rt, uint32_t ev) {
  if (rt != 0 && rt != 0xFFFF) return;
  switch (ev) {
    case LLNOTIFY_STARTPLC: atomic_store(&g_plc_state, PLC_RUNNING); break;
    /* A stop changes the generation too (phase 2): a download starts with a
       stop, and no write may use the addresses of the code that goes away. */
    case LLNOTIFY_STOPPLC: case LLNOTIFY_FAULT:
      atomic_store(&g_plc_state, PLC_STOPPED); atomic_fetch_add(&g_generation, 1); wait_write(); break;
    case LLNOTIFY_STOPPINGRT: case LLNOTIFY_STOPPEDRT:
      atomic_store(&g_plc_state, PLC_STOPPING); atomic_fetch_add(&g_generation, 1); wait_write(); break;
    case LLNOTIFY_PLC_ENDLOAD: case LLNOTIFY_WARMRESTART: case LLNOTIFY_HOTRESTART: case LLNOTIFY_STARTRT:
      atomic_fetch_add(&g_generation, 1); wait_write(); break;
    default: break;
  }
  wake(ev);                                         /* non-blocking: never stops the PLC thread */
}

static void stop_helper(void) {
  if (!atomic_load(&g_thread_started)) return;
  atomic_store(&g_stop, 1);
  wake(0);
  pthread_join(g_thread, NULL);
  atomic_store(&g_thread_started, 0);
}

/* SHUTDOWN does not stop the helper: LLExec can go on in the same process
   (a new project), and the clients would lose the channel until a restart.
   The helper stops only in DestroyPlugin, before the library goes away. */
static void shutdown_fn(void) {
  logm(LOG_INFO, "SHUTDOWN");
  atomic_store(&g_plc_state, PLC_STOPPING);
  atomic_fetch_add(&g_generation, 1);
  wait_write();
  wake(LLNOTIFY_STOPPEDRT);
}

static LLEXEC_FUNDEF g_defs[] = {
  {LLFUNCT_INIT_L0, (void *)init_l0, "SwsBridge_InitL0"},
  {LLFUNCT_RTNOTIFY, (void *)notify, "SwsBridge_Notify"},
  {LLFUNCT_SHUTDOWN, (void *)shutdown_fn, "SwsBridge_Shutdown"},
};

#define EXPORT __attribute__((visibility("default")))

EXPORT bool_t InitializePlugin(const void *api, const char *params) {
  (void)api;
  parse_params(params);
  logm(LOG_INFO, "loaded (socket @%s, uid %u, symbols %s, writes %s)", g_sock, g_uid, g_sym, g_write ? "on" : "off");
  return 1;
}
EXPORT void DestroyPlugin(void) { logm(LOG_INFO, "DestroyPlugin"); stop_helper(); }
EXPORT bool_t GetFunctionDefs(int *num, LLEXEC_FUNDEF **defs) {
  *num = (int)(sizeof g_defs / sizeof g_defs[0]); *defs = g_defs; return 1;
}
EXPORT bool_t GetDataBlockDefs(int *num, void **defs) { *num = 0; *defs = NULL; return 1; }
