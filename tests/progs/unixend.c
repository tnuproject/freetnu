/* unixend: what is left of a local connection when the other side is gone.
 * Expected values are Linux's. tests/qemu/clocks.txt runs it too. */
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
static int bad, pipes;
static const char *kind = "stream";
static void on(int s) { (void)s; pipes++; }
static void is(const char *what, long got, long want) {
    if (got != want) { bad++; printf("BAD %s (%s): %ld, expected %ld\n", what, kind, got, want); }
}
#define CALL(x) ({ errno = 0; long r_ = (x); r_ < 0 ? -(long)errno : r_; })
int main(void) {
    char b[64]; int s[2];
    signal(SIGPIPE, on);
    for (int k = 0; k < 2; k++) {
        int type = k ? SOCK_SEQPACKET : SOCK_STREAM; if (k) kind = "seqpacket";
        /* closed with everything read */
        is("pair", socketpair(AF_UNIX, type, 0, s), 0);
        is("write", write(s[1], "abc", 3), 3);
        close(s[1]);
        is("send to the gone", CALL(send(s[0], "x", 1, MSG_NOSIGNAL)), -EPIPE);
        is("no signal", pipes, 0);
        is("write to the gone", CALL(write(s[0], "x", 1)), -EPIPE);
        is("SIGPIPE", pipes, 1); pipes = 0;
        is("what was sent before", CALL(recv(s[0], b, sizeof b, 0)), 3);
        is("then the end", CALL(recv(s[0], b, sizeof b, 0)), 0);
        is("and again", CALL(recv(s[0], b, sizeof b, 0)), 0);
        struct sockaddr_un a; socklen_t l = sizeof a;
        is("its name", CALL(getpeername(s[0], (void *)&a, &l)), 0);
        struct pollfd p = { s[0], POLLIN | POLLOUT, 0 };
        poll(&p, 1, 0); is("poll", p.revents & (POLLHUP | POLLIN), POLLHUP | POLLIN);
        close(s[0]);
        /* closed with something unread */
        socketpair(AF_UNIX, type, 0, s);
        is("write", write(s[0], "abc", 3), 3);
        close(s[1]);
        is("reset", CALL(recv(s[0], b, sizeof b, 0)), -ECONNRESET);
        is("once", CALL(recv(s[0], b, sizeof b, 0)), 0);
        close(s[0]);
        /* shut down for writing: the other direction goes on */
        socketpair(AF_UNIX, type, 0, s);
        shutdown(s[1], SHUT_WR);
        is("end", CALL(recv(s[0], b, sizeof b, 0)), 0);
        is("other way", CALL(send(s[0], "hi", 2, MSG_NOSIGNAL)), 2);
        is("arrives", CALL(recv(s[1], b, sizeof b, 0)), 2);
        is("write after shutdown", CALL(send(s[1], "x", 1, MSG_NOSIGNAL)), -EPIPE);
        close(s[0]); close(s[1]);
        int u = socket(AF_UNIX, type, 0);
        is("never connected", CALL(send(u, "x", 1, MSG_NOSIGNAL)), -ENOTCONN);
        close(u);
        /* a server that goes away before it took the connection */
        struct sockaddr_un at = { AF_UNIX, "\0unixend" };
        int l1 = socket(AF_UNIX, type, 0), c = socket(AF_UNIX, type, 0);
        is("bind", CALL(bind(l1, (void *)&at, sizeof at)), 0); listen(l1, 4);
        is("connect", CALL(connect(c, (void *)&at, sizeof at)), 0);
        close(l1);
        is("server gone", CALL(recv(c, b, sizeof b, 0)), -ECONNRESET);
        is("and closed", CALL(recv(c, b, sizeof b, 0)), 0);
        is("refused", CALL(connect(l1 = socket(AF_UNIX, type, 0), (void *)&at, sizeof at)), -ECONNREFUSED);
        close(c); close(l1);
    }
    socketpair(AF_UNIX, SOCK_DGRAM, 0, s); close(s[1]);
    is("datagram to the gone", CALL(send(s[0], "x", 1, MSG_NOSIGNAL)), -ECONNREFUSED);
    puts(bad ? "UNIXEND-BAD" : "UNIXEND-OK");
    return bad;
}
